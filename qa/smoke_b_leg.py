#!/usr/bin/env python3
"""B 腿（虚拟联系人 + 代发/POV）HTTP 冒烟 / 验收探针。

覆盖：创建虚拟联系人（含随机昵称/头像/4 位口令不对应服务端）→ 好友申请审批/自动通过 →
单聊消息 → 代发 text/image/file（直连 POV 会话）→ 群聊代发 text/image/file → POV 好友/会话/申请 →
记忆来源 manual/impersonation/ai → 人格蒸馏（样本不足 / 无 key 显式失败）→ 控制面 403 矩阵 →
工作区列表/下载/删除 → 墓碑。

用法：
  QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_b_leg.py
  # 可选：QA_TEST_SANDBOX=1（仅在测试环境确认可启动真实沙箱时验证 workspace 写入/下载）
  # 可选：--strict / QA_STRICT=1（把未合入 WP 缺口的 PENDING 视为 FAIL）
"""
from __future__ import annotations

import json
import sys
import time

from lib_http import (
    PNG_1X1,
    Reporter,
    base_url,
    call,
    err_code,
    get_raw,
    new_uuid,
    register,
    suffix,
    upload_media,
)


def main() -> int:
    if "--help" in sys.argv or "-h" in sys.argv:
        print(__doc__)
        return 0
    r = Reporter("B-leg HTTP smoke (virtual contact / impersonation)")
    base = base_url()
    sfx = suffix()
    pwd = "QaPassw0rd!2026"

    def reg(username, display):
        st, payload, _, dev = register(base, username, display, password=pwd)
        if st != 201:
            print(f"[FATAL] register {username} failed: {st} {payload}")
            raise SystemExit(1)
        return payload, dev

    owner, owner_dev = reg(f"qa_own_{sfx}", f"QA Owner {sfx}")
    bob, bob_dev = reg(f"qa_b_{sfx}", f"QA Bob {sfx}")
    carol, carol_dev = reg(f"qa_c_{sfx}", f"QA Carol {sfx}")
    dave, dave_dev = reg(f"qa_d_{sfx}", f"QA Dave {sfx}")
    to, tb, tc, td = owner["access_token"], bob["access_token"], carol["access_token"], dave["access_token"]
    oid, bid, cid, did = owner["user"]["id"], bob["user"]["id"], carol["user"]["id"], dave["user"]["id"]
    print(f"QA_BASE_URL={base}  suffix={sfx}  owner={oid}")

    # ---------- 1. 创建虚拟联系人 ----------
    print("\n-- 1 创建虚拟联系人（任意已登录用户；无 Elite 门槛）")
    ok_av, vc_avatar = upload_media(base, to, "avatar", "qa-vc-avatar.png", "image/png", PNG_1X1, 1, 1)
    r.check(ok_av, "虚拟联系人头像附件上传（avatar）", vc_avatar)
    body = {
        "display_name": f"QA 角色 {sfx}",
        "persona": "你是 QA 测试用角色，回答简洁自然。",
        "bio": "QA 角色简介",
        "tagline": "QA tagline",
        "greeting": "QA greeting",
        "policy": {"auto_reply": True, "allow_tools": True, "auto_accept_friends": False},
    }
    if ok_av:
        body["avatar_attachment_id"] = vc_avatar["id"]
    st, vc, _ = call("POST", "/api/v1/virtual-contacts", token=to, body=body)
    r.check(st == 201 and isinstance(vc, dict) and vc.get("user"), "创建虚拟联系人 201", (st, err_code(vc)))
    if st != 201:
        return r.summary()
    vid = vc["user"]["id"]
    r.check(vc.get("is_owner") is True and vc.get("owner_id") == oid, "返回 owner 视图（is_owner/owner_id）", vc.get("is_owner"))
    st, vc_pub, _ = call("GET", f"/api/v1/virtual-contacts/{vid}", token=tb)
    r.check(
        st == 200 and vc_pub.get("is_owner") is False and vc_pub.get("persona") is None and vc_pub.get("policy") is None,
        "非创建者读取资料不暴露 persona/策略",
        (st, {k: vc_pub.get(k) for k in ("is_owner", "persona", "policy")} if isinstance(vc_pub, dict) else None),
    )
    st, usr, _ = call("GET", f"/api/v1/users/{vid}", token=tb)
    r.check(st == 200 and usr.get("is_virtual") is True and usr.get("zak_id"), "公开资料 is_virtual=true 且与真人结构一致", (st, usr.get("is_virtual") if isinstance(usr, dict) else None))
    # 虚拟联系人不可登录（J01-B / 0.1.8 文案中性化 optional）
    st, vlogin, _ = call(
        "POST", "/api/v1/auth/login",
        body={"identifier": vc["user"].get("zak_id"), "password": pwd,
              "device": {"device_id": f"qa-vc-login-{sfx}", "platform": "android", "name": "QA VC Login", "app_version": "0.1.7"}},
    )
    r.check(st == 403 and err_code(vlogin) == "virtual_login_forbidden", "虚拟联系人不可登录 403 virtual_login_forbidden", (st, err_code(vlogin)))

    # ---------- 2. 好友申请审批 / 自动通过 ----------
    print("\n-- 2 好友申请审批（默认 pending）与 auto_accept_friends")
    st, req, _ = call("POST", "/api/v1/friends/requests", token=tb, body={"user_id": vid, "message": "QA 加好友"})
    r.check(st == 201 and req.get("status") == "pending" and req.get("auto_accepted") is False, "B 申请加虚拟联系人默认 pending", (st, err_code(req)))
    st, dup, _ = call("POST", "/api/v1/friends/requests", token=tb, body={"user_id": vid})
    r.check(st == 409 and err_code(dup) == "already_friends", "重复申请 409 already_friends", (st, err_code(dup)))
    st, pend, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/friend-requests?direction=incoming&status=pending", token=to)
    req_id = None
    if st == 200:
        for item in pend.get("items", []):
            if item.get("id") == req.get("id") or (item.get("requester") or {}).get("id") == bid:
                req_id = item.get("id")
                break
    r.check(st == 200 and req_id is not None, "创建者审批队列可见该申请", (st, pend))
    if req_id:
        st, acc, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/friend-requests/{req_id}/accept", token=to)
        r.check(st == 200 and acc.get("status") == "accepted", "创建者通过好友申请", (st, err_code(acc)))
    # C 的申请：拒绝
    st, req_c, _ = call("POST", "/api/v1/friends/requests", token=tc, body={"user_id": vid})
    if st == 201:
        st, rej, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/friend-requests/{req_c['id']}/reject", token=to)
        r.check(st == 200 and rej.get("status") == "rejected", "创建者拒绝好友申请", (st, err_code(rej)))
    # 默认策略 auto_accept_friends=true 后 C 自动通过
    st, pol, _ = call("PUT", f"/api/v1/virtual-contacts/{vid}/policies/default", token=to,
                      body={"auto_reply": True, "allow_tools": True, "auto_accept_friends": True})
    r.check(st == 200 and (pol or {}).get("default", {}).get("auto_accept_friends") is True, "设置默认策略 auto_accept_friends=true", (st, err_code(pol)))
    st, req_c2, _ = call("POST", "/api/v1/friends/requests", token=tc, body={"user_id": vid})
    r.check(st == 200 and req_c2.get("status") == "accepted" and req_c2.get("auto_accepted") is True, "auto_accept_friends=true 自动通过 200", (st, err_code(req_c2)))
    # 按好友覆盖策略 + 清理
    st, ov, _ = call("PUT", f"/api/v1/virtual-contacts/{vid}/policies/friends/{bid}", token=to,
                     body={"auto_reply": False, "allow_tools": None})
    r.check(st == 200, "按好友覆盖策略（B auto_reply=false）", (st, err_code(ov)))
    st, pov_pol, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/policies", token=to)
    r.check(st == 200 and any(x.get("friend_user_id") == bid for x in (pov_pol or {}).get("overrides", [])), "策略列表含按好友覆盖", (st,))
    st, _, _ = call("DELETE", f"/api/v1/virtual-contacts/{vid}/policies/friends/{bid}", token=to)
    r.check(st in (200, 204), "移除按好友覆盖", st)
    # 恢复默认 auto_accept false 以免干扰后续（B/C 已是好友，不影响）
    call("PUT", f"/api/v1/virtual-contacts/{vid}/policies/default", token=to,
         body={"auto_reply": True, "allow_tools": True, "auto_accept_friends": False})

    # ---------- 3. 单聊（B ↔ 虚拟联系人）与代发 ----------
    print("\n-- 3 单聊 + 代发 text/image/file（直连 POV 会话，owner 非会话成员）")
    st, conv, _ = call("POST", "/api/v1/conversations", token=tb, body={"type": "direct", "peer_user_id": vid})
    r.check(st in (200, 201) and conv.get("id"), "B 与虚拟联系人直接会话", (st, err_code(conv)))
    if st not in (200, 201):
        return r.summary()
    bvc_cid = conv["id"]
    st, m_b, _ = call("POST", f"/api/v1/conversations/{bvc_cid}/messages", token=tb,
                      body={"client_msg_id": new_uuid(), "content_type": "text", "content": "qa 你好"})
    r.check(st == 201 and m_b.get("source") == "user", "B 向虚拟联系人发文本消息", (st, err_code(m_b)))

    # 代发文本（幂等）
    imp_key = new_uuid()
    st, imp1, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                       body={"client_msg_id": imp_key, "conversation_id": bvc_cid, "content_type": "text", "content": "QA 代发文本 1"})
    r.check(
        st == 201 and imp1.get("sender_id") == vid and imp1.get("source") == "impersonation" and imp1.get("actor_id") == oid,
        "代发文本 sender=vc / source=impersonation / actor=owner",
        (st, err_code(imp1)),
    )
    st, imp1_dup, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                           body={"client_msg_id": imp_key, "conversation_id": bvc_cid, "content_type": "text", "content": "QA 代发文本 1"})
    r.check(st == 200 and imp1_dup.get("id") == imp1.get("id"), "代发幂等 200 同消息 id", (st,))

    # 代发图片 / 文件
    ok_ci, cimg = upload_media(base, to, "chat_image", "qa-imp.png", "image/png", PNG_1X1, 1, 1)
    r.check(ok_ci, "owner 上传 chat_image（代发用）", cimg)
    if ok_ci:
        st, imp_img, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                              body={"client_msg_id": new_uuid(), "conversation_id": bvc_cid, "content_type": "image", "content": "QA 代发图片", "attachment_ids": [cimg["id"]]})
        r.check(st == 201 and imp_img.get("content_type") == "image" and imp_img.get("attachments"), "代发图片消息（0.1.7 服务端已支持；客户端 VC-02 待放开）", (st, err_code(imp_img)))
        if st == 201:
            url = imp_img["attachments"][0]["url"]
            st_g, data, hdr = get_raw(url)
            r.check(st_g == 200 and data[:8] == b"\x89PNG\r\n\x1a\n", "B 可下载代发图片（稳定 URL）", (st_g, hdr.get("content-type")))
    ok_cf, cfile = upload_media(base, to, "chat_file", "qa-imp.txt", "text/plain", b"qa impersonated file\n", None, None)
    r.check(ok_cf, "owner 上传 chat_file（代发用）", cfile)
    if ok_cf:
        st, imp_file, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                               body={"client_msg_id": new_uuid(), "conversation_id": bvc_cid, "content_type": "file", "attachment_ids": [cfile["id"]]})
        r.check(st == 201 and imp_file.get("content_type") == "file" and imp_file.get("attachments"), "代发文件消息", (st, err_code(imp_file)))
        if st == 201:
            st_g, data, _ = get_raw(imp_file["attachments"][0]["url"])
            r.check(st_g == 200 and data == b"qa impersonated file\n", "B 可下载代发文件", st_g)

    # B 历史含代发消息且同 id/seq
    st, hist_b, _ = call("GET", f"/api/v1/conversations/{bvc_cid}/messages?limit=50", token=tb)
    hb = (hist_b or {}).get("items", [])
    r.check(st == 200 and any(x.get("id") == imp1.get("id") and x.get("source") == "impersonation" for x in hb), "B 历史可见代发消息（同 id）", (st,))

    # 多写 4 条代发文本以覆盖蒸馏样本（≥3）
    for i in range(2, 6):
        call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
             body={"client_msg_id": new_uuid(), "conversation_id": bvc_cid, "content_type": "text", "content": f"QA 代发文本 {i}"})

    # ---------- 4. 群聊代发 ----------
    print("\n-- 4 群聊代发（文字/图片/文件 + 权限边界）")
    st, grp, _ = call("POST", "/api/v1/groups", token=to, body={"name": f"QA VC Group {sfx}", "member_ids": [bid, vid]})
    r.check(st == 201 and grp.get("id"), "建群（owner+B+虚拟联系人）", (st, err_code(grp)))
    if st == 201:
        gid, gconv = grp["id"], grp["conversation_id"]
        st, g_imp_t, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                              body={"client_msg_id": new_uuid(), "conversation_id": gconv, "content_type": "text", "content": "QA 群代发文本"})
        r.check(st == 201 and g_imp_t.get("group_id") == gid and g_imp_t.get("source") == "impersonation", "群聊代发文本（0.1.8 规则：创建者也在群）", (st, err_code(g_imp_t)), pending=False)
        if st == 201 and ok_ci:
            st, g_imp_i, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                                  body={"client_msg_id": new_uuid(), "conversation_id": gconv, "content_type": "image", "attachment_ids": [cimg["id"]]})
            r.check(st == 201 and g_imp_i.get("attachments"), "群聊代发图片", (st, err_code(g_imp_i)))
        if st == 201 and ok_cf:
            st, g_imp_f, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                                  body={"client_msg_id": new_uuid(), "conversation_id": gconv, "content_type": "file", "attachment_ids": [cfile["id"]]})
            r.check(st == 201 and g_imp_f.get("attachments"), "群聊代发文件", (st, err_code(g_imp_f)))
        st, gh, _ = call("GET", f"/api/v1/conversations/{gconv}/messages?limit=50", token=tb)
        r.check(st == 200 and any(x.get("source") == "impersonation" for x in (gh or {}).get("items", [])), "群成员 B 看到代发消息", (st,))
        # 群代发规则：群聊时创建者必须也在群内（0.1.8）
        st, grp_b, _ = call("POST", "/api/v1/groups", token=tb, body={"name": f"QA Group B-only {sfx}", "member_ids": [vid]})
        if st == 201:
            st, neg, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                              body={"client_msg_id": new_uuid(), "conversation_id": grp_b["conversation_id"], "content_type": "text", "content": "owner not in group"})
            r.check(st == 403 and err_code(neg) == "not_in_conversation", "WP-1 0.1.8 群聊代发要求创建者在群内 403 not_in_conversation", (st, err_code(neg)), pending=True)
        # 非创建者代发被拒
        st, neg2, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=tb,
                           body={"client_msg_id": new_uuid(), "conversation_id": gconv, "content_type": "text", "content": "hijack"})
        r.check(st == 403 and err_code(neg2) == "not_virtual_owner", "非创建者代发 403 not_virtual_owner", (st, err_code(neg2)))
        st, gsys, _ = call("GET", f"/api/v1/conversations/{gconv}/messages?limit=50", token=to)
        # 文案中性化（0.1.8）：普通系统消息/错误文案不含“虚拟联系人”
        contents = " ".join((x.get("content") or "") for x in (gsys or {}).get("items", []) if x.get("source") == "system")
        r.check("虚拟联系人" not in contents, "0.1.8 群系统消息无「虚拟联系人」专属文案", contents[:120], pending=True)

        # 群禁言对代发的影响（WP-1 GRP-02 / OD-08：虚拟联系人被禁言时应拦截代发）
        future = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + 3600))
        call("PATCH", f"/api/v1/groups/{gid}/members/{vid}", token=to, body={"muted_until": future})
        st, muted_imp, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
                                body={"client_msg_id": new_uuid(), "conversation_id": gconv, "content_type": "text", "content": "muted impersonation"})
        r.check(st == 403 and err_code(muted_imp) == "muted", "WP-1 GRP-02 虚拟联系人被禁言时代发被拦截 403 muted", (st, err_code(muted_imp)), pending=True)
    else:
        gid = gconv = None

    # ---------- 5. POV ----------
    print("\n-- 5 POV（好友/会话/申请）")
    st, pf, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/pov/friends", token=to)
    r.check(st == 200 and any((x.get("user") or {}).get("id") == bid for x in (pf or {}).get("items", [])), "POV 好友含 B", (st,))
    st, pc, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/pov/conversations", token=to)
    r.check(st == 200 and any(x.get("id") == bvc_cid for x in (pc or {}).get("items", [])), "POV 会话含 B↔VC 直连会话", (st,))
    st, pstart, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/pov/conversations", token=to, body={"user_id": bid})
    r.check(st in (200, 201) and pstart.get("id") == bvc_cid, "POV 发起/打开会话幂等", (st, err_code(pstart)))
    st, preq, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/pov/friends/requests", token=to, body={"user_id": did, "message": "QA pov 你好"})
    r.check(st == 201 and preq.get("status") == "pending", "POV 以虚拟联系人身份发好友申请 201 pending", (st, err_code(preq)))
    st, dreq, _ = call("GET", "/api/v1/friends/requests?direction=incoming&status=pending", token=td)
    r.check(st == 200 and any((x.get("requester") or {}).get("id") == vid for x in (dreq or {}).get("items", [])), "D 收到来自虚拟联系人的申请", (st,))

    # ---------- 6. 记忆来源 ----------
    print("\n-- 6 记忆来源 manual / impersonation / ai")
    st, mems, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/memories?source=impersonation&limit=50", token=to)
    imp_mems = (mems or {}).get("items", [])
    r.check(st == 200 and len(imp_mems) > 0 and all(x.get("source") == "impersonation" for x in imp_mems), "代发文本自动落 impersonation 记忆", (st, len(imp_mems)))
    st, mm, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/memories", token=to, body={"content": f"QA manual memory {sfx}", "importance": 4})
    r.check(st == 201 and mm.get("source") == "manual", "手动新增记忆 source=manual", (st, err_code(mm)))
    st, mems_manual, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/memories?source=manual&limit=50", token=to)
    r.check(st == 200 and any(x.get("content") == f"QA manual memory {sfx}" for x in (mems_manual or {}).get("items", [])), "记忆按来源筛选 manual", (st,))
    if mm.get("id"):
        st, _, _ = call("DELETE", f"/api/v1/virtual-contacts/{vid}/memories/{mm['id']}", token=to)
        r.check(st in (200, 204), "删除单条记忆", st)
    st, clr, _ = call("DELETE", f"/api/v1/virtual-contacts/{vid}/memories?source=impersonation", token=to)
    r.check(st == 200 and isinstance((clr or {}).get("deleted_count"), int), "按来源清空记忆（impersonation）", (st, clr))
    st, after_clear, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/memories?source=impersonation", token=to)
    r.check(st == 200 and len((after_clear or {}).get("items", [])) == 0, "清空后 impersonation 记忆为空", (st,))

    # ---------- 7. 人格蒸馏 ----------
    print("\n-- 7 人格蒸馏（样本不足 / 无 key 显式失败）")
    st, dis, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/persona/distillations", token=to, body={"mode": "preview"})
    r.check(st == 422 and (dis or {}).get("error", {}).get("details", {}).get("reason") == "insufficient_impersonation_samples", "样本不足 422 insufficient_impersonation_samples", (st, err_code(dis)))
    # 补足 3 条代发文本（之前被清空的是记忆，不影响 messages 语料）
    for i in range(3):
        call("POST", f"/api/v1/virtual-contacts/{vid}/impersonate", token=to,
             body={"client_msg_id": new_uuid(), "conversation_id": bvc_cid, "content_type": "text", "content": f"QA 蒸馏样本 {i}"})
    st, job, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/persona/distillations", token=to, body={"mode": "preview"})
    r.check(st == 202 and (job or {}).get("status") in ("pending", "running"), "发起蒸馏 202", (st, err_code(job)))
    if st == 202:
        jid = job["id"]
        final = job
        for _ in range(40):
            time.sleep(0.25)
            st, cur, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/persona/distillations/{jid}", token=to)
            if st == 200:
                final = cur
                if cur.get("status") in ("succeeded", "failed"):
                    break
        # 未配置 BYOK 时任务应显式失败（ai_not_configured），不产出假人格；若环境已配置 key 则只校验终态存在
        if final.get("status") == "failed":
            r.check(final.get("error_code") == "ai_not_configured" and final.get("result_persona") is None,
                    "无 BYOK 时蒸馏显式失败 ai_not_configured 且不产出假人格", final.get("error_code"))
        elif final.get("status") == "succeeded":
            r.skip("蒸馏无 key 失败断言", "环境存在可用 BYOK 配置，任务成功（按人工/LLM 路径验收）")
        else:
            r.check(False, "蒸馏任务终态", final)
    st, dis_list, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/persona/distillations?limit=20", token=to)
    r.check(st == 200 and isinstance((dis_list or {}).get("items"), list), "蒸馏历史列表", (st,))

    # ---------- 8. 控制面 403 矩阵 ----------
    print("\n-- 8 非创建者 403 not_virtual_owner 矩阵")
    checks = [
        ("GET", f"/api/v1/virtual-contacts/{vid}/policies", None),
        ("GET", f"/api/v1/virtual-contacts/{vid}/memories", None),
        ("GET", f"/api/v1/virtual-contacts/{vid}/runs", None),
        ("GET", f"/api/v1/virtual-contacts/{vid}/sandbox", None),
        ("GET", f"/api/v1/virtual-contacts/{vid}/workspace", None),
        ("GET", f"/api/v1/virtual-contacts/{vid}/friend-requests", None),
        ("GET", f"/api/v1/virtual-contacts/{vid}/pov/friends", None),
        ("GET", f"/api/v1/virtual-contacts/{vid}/pov/conversations", None),
        ("PATCH", f"/api/v1/virtual-contacts/{vid}", {"bio": "hijack"}),
        ("PUT", f"/api/v1/virtual-contacts/{vid}/policies/default", {"auto_reply": True, "allow_tools": True, "auto_accept_friends": True}),
        ("POST", f"/api/v1/virtual-contacts/{vid}/persona/distillations", {"mode": "preview"}),
    ]
    for method, path, payload in checks:
        st, b, hdr = call(method, path, token=tb, body=payload)
        r.check(
            st == 403 and err_code(b) == "not_virtual_owner" and (b.get("error") or {}).get("request_id") == hdr.get("x-request-id"),
            f"非创建者 {method} {path.replace('/api/v1/virtual-contacts/' + vid, '…')} 403 not_virtual_owner",
            (st, err_code(b)),
        )

    # ---------- 9. 工作区（双手） ----------
    print("\n-- 9 工作区（列表/下载/删除）")
    st, ws, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/workspace?recursive=true", token=to)
    r.check(st == 200 and "entries" in (ws or {}) and "quota_bytes" in (ws or {}), "owner 列出工作区与配额", (st, err_code(ws)))
    if st == 200:
        import os
        if os.environ.get("QA_TEST_SANDBOX") == "1":
            st, sb, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/sandbox/start", token=to)
            if st == 200:
                st, ex, _ = call("POST", f"/api/v1/virtual-contacts/{vid}/sandbox/exec", token=to,
                                 body={"command": "echo qa-workspace > /workspace/qa-ws.txt && cat /workspace/qa-ws.txt", "timeout_ms": 10000})
                r.check(st == 200 and ex.get("exit_code") == 0 and "qa-workspace" in (ex.get("stdout") or ""), "沙箱 exec 写 /workspace", (st, ex))
                st, wl, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/workspace?recursive=true", token=to)
                r.check(st == 200 and any(e.get("path") == "qa-ws.txt" or e.get("name") == "qa-ws.txt" or str(e).find("qa-ws.txt") >= 0 for e in (wl or {}).get("entries", [])), "工作区列表含 qa-ws.txt", (st, wl))
                st, data, hdr = get_raw(base + f"/api/v1/virtual-contacts/{vid}/workspace/file?path=qa-ws.txt", headers={"Authorization": "Bearer " + to})
                r.check(st == 200 and data.strip() == b"qa-workspace", "下载工作区文件", (st, hdr.get("content-type")))
                st, dl, _ = call("DELETE", f"/api/v1/virtual-contacts/{vid}/workspace?path=qa-ws.txt", token=to)
                r.check(st == 200, "删除工作区文件（默认软删 .trash）", (st, err_code(dl)))
                call("POST", f"/api/v1/virtual-contacts/{vid}/sandbox/stop", token=to)
            elif st == 503:
                r.skip("沙箱工作区写入/下载", "sandbox_unavailable（SANDBOX_RUNNER 非 docker/local）")
            else:
                r.check(False, "沙箱启动", (st, sb))
        else:
            r.skip("沙箱工作区写入/下载", "设置 QA_TEST_SANDBOX=1 在测试环境验证（真实 Docker/local 沙箱）")
        # 工作区路径越界校验（应 422/400）
        st, badp, _ = call("GET", f"/api/v1/virtual-contacts/{vid}/workspace?path=../", token=to)
        r.check(st in (400, 403, 422), "工作区路径越界被拒绝", (st, err_code(badp)))

    # ---------- 10. AI 媒体 / 建议卡片（0.1.8 能力探测） ----------
    print("\n-- 10 0.1.8 能力探测（AI 媒体/群代发/卡片）")
    st, sug_owner, _ = call("POST", "/api/v1/ai/suggestions", token=to, body={})
    r.check(isinstance(sug_owner, dict) and isinstance(sug_owner.get("cards"), list), "0.1.8 智能建议响应含 cards 字段", (st, list(sug_owner.keys()) if isinstance(sug_owner, dict) else None), pending=True)
    r.skip("AI 媒体消息（VC-04：AI 回复图片/文件）", "需要真实 BYOK 模型与 workspace_send_file 工具；由 WP-1 集成测试 vc_media_flow + 人工 J26 验收")
    r.skip("AI 自动回复（J26）", "B 腿 smoke 不等待模型回复；按 qa/smoke_b_leg.py 消息链路 + 手动/集成测试验收")

    # ---------- 11. 墓碑 ----------
    print("\n-- 11 删除虚拟联系人（墓碑）")
    st, _, _ = call("DELETE", f"/api/v1/virtual-contacts/{vid}", token=to)
    r.check(st in (200, 204), "owner 删除虚拟联系人", st)
    st, usr2, _ = call("GET", f"/api/v1/users/{vid}", token=tb)
    r.check(st == 200 and (usr2 or {}).get("deleted_at") is not None, "墓碑用户 deleted_at 非空", (st, (usr2 or {}).get("deleted_at") if isinstance(usr2, dict) else None))
    st, tomb, _ = call("POST", f"/api/v1/conversations/{bvc_cid}/messages", token=tb,
                       body={"client_msg_id": new_uuid(), "content_type": "text", "content": "hello?"})
    r.check(st == 409 and err_code(tomb) == "virtual_contact_deleted", "墓碑后发送 409 virtual_contact_deleted", (st, err_code(tomb)))
    err_text = (tomb or {}).get("error", {}).get("message", "") if isinstance(tomb, dict) else ""
    r.check("虚拟联系人" not in err_text, "0.1.8 错误文案中性化（不含「虚拟联系人」）", err_text[:120], pending=True)
    st, hist, _ = call("GET", f"/api/v1/conversations/{bvc_cid}/messages?limit=50", token=tb)
    r.check(st == 200 and any(x.get("source") == "impersonation" for x in (hist or {}).get("items", [])), "墓碑后历史仍可读（含代发消息）", (st,))
    st, fr_tomb, _ = call("POST", "/api/v1/friends/requests", token=td, body={"user_id": vid})
    r.check(st == 409 and err_code(fr_tomb) == "virtual_contact_deleted", "墓碑后加好友 409 virtual_contact_deleted", (st, err_code(fr_tomb)))

    print("\nQA_TEST_IDS=" + json.dumps({
        "suffix": sfx, "owner_id": oid, "virtual_id": vid, "bob_id": bid,
        "direct_conversation": bvc_cid, "group_id": gid if gid else None,
    }, ensure_ascii=False))
    return r.summary()


if __name__ == "__main__":
    sys.exit(main())
