#!/usr/bin/env python3
"""A 腿（真人用户完整流程）HTTP 冒烟 / 验收探针。

覆盖：healthz → 邮箱验证码接口探测 → 注册/登录/刷新 → 资料+头像 → 好友申请/接受 →
私聊文本/图片/文件/幂等/分页/回复/撤回/删除/已读 → 群聊建群/改公告/拉人/群昵称/禁言/解散 →
朋友圈发布/可见性/点赞/评论 → 同步 bootstrap/events → AI 设置（BYOK 假 key 失败路径）→ 应用内更新元数据。

用法：
  QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_a_leg.py
  # 可选：QA_USE_EMAIL=1 QA_EMAIL_CODE=123456（MAIL_ENABLED=false 时不需要 code）
  # 严格 Gate（把未合入 WP 缺口的 PENDING 视为 FAIL）：--strict 或 QA_STRICT=1
  # 脚本不会写生产（82.156.99.214）除非显式 QA_ALLOW_PROD=1。
"""
from __future__ import annotations

import json
import os
import sys
import time
import urllib.parse

from lib_http import (
    PNG_1X1,
    Reporter,
    base_url,
    call,
    device_input,
    err_code,
    get_raw,
    login,
    new_uuid,
    register,
    suffix,
    upload_media,
)


def main() -> int:
    if "--help" in sys.argv or "-h" in sys.argv:
        print(__doc__)
        return 0
    r = Reporter("A-leg HTTP smoke")
    base = base_url()
    sfx = suffix()
    use_email = os.environ.get("QA_USE_EMAIL") == "1"
    email_code = os.environ.get("QA_EMAIL_CODE")
    pwd = os.environ.get("QA_PASSWORD", "QaPassw0rd!2026")

    print(f"QA_BASE_URL={base}  suffix={sfx}  register_mode={'email' if use_email else 'username'}")

    # ---------- 1. 健康检查 ----------
    print("\n-- 1 健康检查")
    st, body, _ = call("GET", "/healthz", base=base)
    r.check(st == 200 and isinstance(body, dict) and body.get("status") == "ok", "healthz 200 ok", (st, body))
    st, body, _ = call("GET", "/readyz", base=base)
    r.check(st in (200, 503), "readyz 返回 200/503（依赖状态）", (st, body))

    # ---------- 2. 邮箱验证码 / 忘记密码接口探测 ----------
    print("\n-- 2 邮箱验证码 / 忘记密码")
    probe_email = f"qa_probe_{sfx}@gmail.com"
    st, body, _ = call(
        "POST", "/api/v1/auth/email-code", body={"email": probe_email, "purpose": "register"}
    )
    r.check(
        st in (202, 503, 429),
        "POST /auth/email-code 可用（MAIL_ENABLED=false 时 503 mail_disabled 视为兼容）",
        (st, body),
    )
    if st == 202:
        r.check(isinstance(body, dict) and body.get("expires_in") == 600 and body.get("resend_after") == 60,
                "email-code 返回 expires_in=600 / resend_after=60", body)
    st, body, _ = call("POST", "/api/v1/auth/password/forgot", body={"email": f"nobody_{sfx}@gmail.com"})
    r.check(st in (202, 503), "POST /auth/password/forgot 恒 202 防枚举（或 503 mail_disabled）", (st, body))

    # ---------- 3. 注册 / 登录 / 刷新 / 资料 ----------
    print("\n-- 3 账号、资料与头像")
    name_a, name_b, name_c = f"qa_a_{sfx}", f"qa_b_{sfx}", f"qa_c_{sfx}"
    if use_email and not email_code:
        r.skip("邮箱验证码注册", "QA_USE_EMAIL=1 需要同时提供 QA_EMAIL_CODE（MAIL_ENABLED=true 时）")
        return r.summary()

    def reg(username: str, display: str):
        if use_email:
            return register(base, username, display, password=pwd, email=f"{username}@gmail.com", code=email_code)
        return register(base, username, display, password=pwd)

    st, a_reg, _, dev_a = reg(name_a, f"QA Alice {sfx}")
    if st != 201:
        r.check(False, "注册 A", (st, a_reg))
        return r.summary()
    r.check(st == 201 and isinstance(a_reg.get("user"), dict) and a_reg["user"]["zak_id"], "注册 A 成功", st)
    st_b, b_reg, _, dev_b = reg(name_b, f"QA Bob {sfx}")
    st_c, c_reg, _, dev_c = reg(name_c, f"QA Carol {sfx}")
    r.check(st_b == 201 and st_c == 201, "注册 B/C 成功", (st_b, st_c))
    if st_b != 201 or st_c != 201:
        return r.summary()

    aid, bid, cid = a_reg["user"]["id"], b_reg["user"]["id"], c_reg["user"]["id"]
    a_user, b_user, c_user = name_a, name_b, name_c
    if use_email:
        a_user, b_user, c_user = f"{name_a}@gmail.com", f"{name_b}@gmail.com", f"{name_c}@gmail.com"
    ta, tb, tc = a_reg["access_token"], b_reg["access_token"], c_reg["access_token"]
    a_refresh, a_device = a_reg["refresh_token"], dev_a

    # 登录 + 错误密码
    st, lg, _, _ = login(base, a_user, pwd)
    r.check(st == 200 and lg.get("access_token"), "POST /auth/login 成功", (st, err_code(lg)))
    st, bad, _, _ = login(base, a_user, "WrongPassword!999")
    r.check(st == 401 and err_code(bad) == "invalid_credentials", "错误密码 401 invalid_credentials", (st, err_code(bad)))
    if st == 200:
        pass

    # refresh 轮换
    st, rf, _ = call(
        "POST", "/api/v1/auth/refresh", body={"refresh_token": a_refresh, "device_id": a_device}
    )
    r.check(st == 200 and rf.get("access_token") and rf.get("refresh_token") != a_refresh, "refresh 轮换成功", (st, err_code(rf)))
    if st == 200:
        ta = rf["access_token"]

    # 资料 + 头像
    st, me, _ = call("GET", "/api/v1/me", token=ta)
    r.check(st == 200 and isinstance(me, dict) and me.get("zak_id"), "GET /me 返回自身资料", (st, err_code(me)))
    ok_avatar, avatar = upload_media(base, ta, "avatar", "qa-avatar.png", "image/png", PNG_1X1, 1, 1)
    r.check(ok_avatar, "头像附件上传（upload → PUT → complete）", avatar)
    avatar_id = avatar.get("id") if ok_avatar else None
    st, me2, _ = call(
        "PATCH",
        "/api/v1/me",
        token=ta,
        body={"display_name": f"QA Alice {sfx}", "bio": "QA profile bio", **({"avatar_attachment_id": avatar_id} if avatar_id else {})},
    )
    r.check(st == 200 and me2.get("profile_completed") is True, "PATCH /me 完成资料（profile_completed=true）", (st, me2))

    # ---------- 4. 好友关系 ----------
    print("\n-- 4 好友申请 / 接受 / 列表")
    st, fr, _ = call("POST", "/api/v1/friends/requests", token=ta, body={"user_id": bid, "message": "qa hello"})
    r.check(st == 201 and fr.get("status") == "pending", "A 向 B 发好友申请 201 pending", (st, fr if st != 201 else fr.get("status")))
    st_st, fr2, _ = call("POST", "/api/v1/friends/requests", token=ta, body={"user_id": bid})
    r.check(st_st == 409 and err_code(fr2) == "already_friends", "重复好友申请 409 already_friends", (st_st, err_code(fr2)))
    st, ok, _ = call("POST", f"/api/v1/friends/requests/{fr['id']}/accept", token=tb)
    r.check(st == 200 and ok.get("status") == "accepted", "B 接受好友申请", (st, err_code(ok)))
    st, fl, _ = call("GET", "/api/v1/friends", token=ta)
    r.check(st == 200 and any(x.get("user", {}).get("id") == bid for x in (fl or {}).get("items", [])), "A 好友列表包含 B", (st,))
    st, fs, _ = call("GET", f"/api/v1/friends/status?user_id={bid}", token=ta)
    r.check(st == 200 and fs.get("relationship") == "friend", "好友关系 status=friend", (st, fs))
    # WP-1 REL-01 备注 API 探测（预期路径 PATCH /friends/{user_id} {remark}）
    st, rm, _ = call("PATCH", f"/api/v1/friends/{bid}", token=ta, body={"remark": "QA 备注"})
    r.check(st in (200, 204), "WP-1 REL-01 好友备注 API PATCH /friends/{id}", (st, err_code(rm)), pending=True)

    # ---------- 5. 会话与消息 ----------
    print("\n-- 5 会话 / 消息 / 分页 / 撤回 / 删除")
    st, conv, _ = call("POST", "/api/v1/conversations", token=ta, body={"type": "direct", "peer_user_id": bid})
    r.check(st in (200, 201) and conv.get("id"), "创建/获取直接会话", (st, err_code(conv)))
    st2, conv2, _ = call("POST", "/api/v1/conversations", token=ta, body={"type": "direct", "peer_user_id": bid})
    r.check(st2 == 200 and conv2.get("id") == conv.get("id"), "直接会话幂等", (st2,))
    cid_ab = conv["id"]

    ckey = new_uuid()
    st, m1, _ = call(
        "POST", f"/api/v1/conversations/{cid_ab}/messages", token=ta,
        body={"client_msg_id": ckey, "content_type": "text", "content": "hello qa from A"},
    )
    r.check(st == 201 and m1.get("seq", 0) > 0, "发送文本消息 201 + seq", (st, err_code(m1)))
    st, m1_dup, _ = call(
        "POST", f"/api/v1/conversations/{cid_ab}/messages", token=ta,
        body={"client_msg_id": ckey, "content_type": "text", "content": "hello qa from A"},
    )
    r.check(st == 200 and m1_dup.get("id") == m1.get("id"), "同 client_msg_id 幂等 200 同 id", (st,))
    seqs = [m1.get("seq", 0)]
    for i in range(3):
        st, mx, _ = call(
            "POST", f"/api/v1/conversations/{cid_ab}/messages", token=tb if i % 2 == 0 else ta,
            body={"client_msg_id": new_uuid(), "content_type": "text", "content": f"qa msg {i}"},
        )
        if st == 201:
            seqs.append(mx.get("seq", 0))
    r.check(len(seqs) == 4 and len(set(seqs)) == 4, "连续消息 seq 唯一递增", seqs)

    # 分页
    st, page, _ = call("GET", f"/api/v1/conversations/{cid_ab}/messages?limit=2", token=tb)
    items = (page or {}).get("items", [])
    r.check(st == 200 and len(items) == 2 and page.get("has_more") is True, "历史分页 limit=2 has_more", (st, len(items), page.get("has_more") if isinstance(page, dict) else None))
    if len(items) == 2:
        oldest = items[-1]["seq"]
        st, page2, _ = call("GET", f"/api/v1/conversations/{cid_ab}/messages?before_seq={items[0]['seq']}&limit=2", token=tb)
        items2 = (page2 or {}).get("items", [])
        r.check(st == 200 and all(x["seq"] < items[0]["seq"] for x in items2), "before_seq 返回更早消息无重复", (st, [x["seq"] for x in items2]))

    # 引用回复
    st, rep, _ = call(
        "POST", f"/api/v1/conversations/{cid_ab}/messages", token=tb,
        body={"client_msg_id": new_uuid(), "content_type": "text", "content": "reply to m1", "reply_to_message_id": m1["id"]},
    )
    r.check(st == 201 and rep.get("reply_to_message_id") == m1["id"], "引用回复", (st, err_code(rep)))

    # 已读
    st, rd, _ = call("POST", f"/api/v1/conversations/{cid_ab}/read", token=tb, body={"seq": rep.get("seq", 1)})
    r.check(st in (200, 204), "标记已读", (st, err_code(rd)))
    st, rs, _ = call("GET", f"/api/v1/conversations/{cid_ab}/read-state", token=tb)
    r.check(st == 200 and "items" in (rs or {}), "read-state", (st,))

    # 图片 + 文件
    ok_img, img = upload_media(base, ta, "chat_image", "qa.png", "image/png", PNG_1X1, 1, 1)
    r.check(ok_img, "chat_image 上传", img)
    if ok_img:
        st, mimg, _ = call(
            "POST", f"/api/v1/conversations/{cid_ab}/messages", token=ta,
            body={"client_msg_id": new_uuid(), "content_type": "image", "attachment_ids": [img["id"]]},
        )
        r.check(st == 201 and mimg.get("attachments"), "发送图片消息", (st, err_code(mimg)))
        if st == 201:
            url = mimg["attachments"][0].get("url", "")
            st_g, data, hdr = get_raw(url)
            r.check(st_g == 200 and data[:8] == b"\x89PNG\r\n\x1a\n", "图片稳定 URL 可直接下载（token）", (st_g, hdr.get("content-type")))
            # 撤回含图消息后旧 URL 应失效（P0 MSG-09 / CONV-07，WP-1 修复）
            st_r, rec, _ = call("DELETE", f"/api/v1/conversations/{cid_ab}/messages/{mimg['id']}", token=ta)
            r.check(st_r == 200 and rec.get("deleted") is True and rec.get("attachments") == [], "撤回图片消息返回墓碑", (st_r, err_code(rec)))
            st_g2, _, _ = get_raw(url)
            r.check(st_g2 in (401, 403, 404), "撤回后旧稳定 URL 必须 401/403/404（CONV-07/MSG-09）", st_g2, pending=True)

    ok_file, fatt = upload_media(base, ta, "chat_file", "qa-note.txt", "text/plain", b"qa file body\n", None, None)
    r.check(ok_file, "chat_file 上传", fatt)
    if ok_file:
        st, mfile, _ = call(
            "POST", f"/api/v1/conversations/{cid_ab}/messages", token=ta,
            body={"client_msg_id": new_uuid(), "content_type": "file", "attachment_ids": [fatt["id"]]},
        )
        r.check(st == 201 and mfile.get("attachments"), "发送文件消息", (st, err_code(mfile)))
        if st == 201:
            st_g, data, _ = get_raw(mfile["attachments"][0]["url"])
            r.check(st_g == 200 and data == b"qa file body\n", "文件稳定 URL 可下载", st_g)

    # 删除（无时限）
    st, mdel_txt, _ = call(
        "POST", f"/api/v1/conversations/{cid_ab}/messages", token=ta,
        body={"client_msg_id": new_uuid(), "content_type": "text", "content": "to delete"},
    )
    if st == 201:
        st, tomb, _ = call("POST", f"/api/v1/conversations/{cid_ab}/messages/{mdel_txt['id']}/delete", token=ta)
        r.check(st == 200 and tomb.get("deleted") is True and tomb.get("delete_kind") == "delete", "删除消息（无时限）墓碑 delete_kind=delete", (st, err_code(tomb)))

    # 搜索 API 探测（WP-1 MSG-01，契约以 WP-1 openapi 为准；此处探测常见路径）
    st, srch, _ = call("GET", f"/api/v1/conversations/{cid_ab}/messages/search?q=hello", token=ta)
    r.check(st == 200, "WP-1 MSG-01 会话内消息搜索 API", (st, err_code(srch)), pending=True)
    st, gsrch, _ = call("GET", "/api/v1/messages/search?q=hello", token=ta)
    r.check(st == 200, "WP-1 MSG-01 全局消息搜索 API", (st, err_code(gsrch)), pending=True)

    # ---------- 6. 群聊 ----------
    print("\n-- 6 群聊")
    st, grp, _ = call("POST", "/api/v1/groups", token=ta, body={"name": f"QA Group {sfx}", "member_ids": [bid]})
    r.check(st == 201 and grp.get("id") and grp.get("conversation_id"), "建群（A owner + B）", (st, err_code(grp)))
    gid, gconv = (grp.get("id"), grp.get("conversation_id")) if st == 201 else (None, None)
    if gid:
        st, gd, _ = call("GET", f"/api/v1/groups/{gid}", token=ta)
        r.check(st == 200 and gd.get("name") == f"QA Group {sfx}", "群详情", (st,))
        st, gu, _ = call("PATCH", f"/api/v1/groups/{gid}", token=ta, body={"announcement": "QA 群公告", "name": f"QA Group2 {sfx}"})
        r.check(st == 200 and (gu or {}).get("announcement") == "QA 群公告", "owner 改群名/群公告", (st, err_code(gu)))
        st, ga, _ = call("POST", f"/api/v1/groups/{gid}/members", token=ta, body={"user_ids": [cid]})
        r.check(st == 200 and cid in (ga or {}).get("added", []), "拉 C 入群", (st, err_code(ga)))
        # 群昵称（0.1.7 服务端已支持）
        st, gn, _ = call("PATCH", f"/api/v1/groups/{gid}/members/{bid}", token=tb, body={"group_nickname": "QA Bob 群昵称"})
        r.check(st == 200, "成员改群昵称（服务端能力）", (st, err_code(gn)))
        # 群头像上传 + PATCH
        st, gmsg, _ = call(
            "POST", f"/api/v1/conversations/{gconv}/messages", token=ta,
            body={"client_msg_id": new_uuid(), "content_type": "text", "content": "qa group hello", "mentions": [bid]},
        )
        r.check(st == 201 and bid in gmsg.get("mentions", []), "群消息 + @B mentions", (st, err_code(gmsg)))
        # 禁言 C 1 小时
        future = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() + 3600))
        st, mu, _ = call("PATCH", f"/api/v1/groups/{gid}/members/{cid}", token=ta, body={"muted_until": future})
        r.check(st == 200, "owner 禁言 C（muted_until）", (st, err_code(mu)))
        st, mlocked, _ = call(
            "POST", f"/api/v1/conversations/{gconv}/messages", token=tc,
            body={"client_msg_id": new_uuid(), "content_type": "text", "content": "am i muted?"},
        )
        r.check(st == 403 and err_code(mlocked) == "muted", "被禁言发送 403 muted", (st, err_code(mlocked)))
        # 解禁（置 null；0.1.7 服务端 double-option 缺陷，WP-1 GRP-02）
        st, unm, _ = call("PATCH", f"/api/v1/groups/{gid}/members/{cid}", token=ta, body={"muted_until": None})
        r.check(st == 200, "WP-1 GRP-02 解除禁言（muted_until=null）", (st, err_code(unm)), pending=True)
        # @全体 / 全员禁言（契约待 WP-1 冻结）
        r.skip("WP-1 GRP-01 @全体成员", "契约待 WP-1 冻结到 docs/openapi.yaml 后启用断言")
        r.skip("WP-1 GRP-02 全员禁言", "契约待 WP-1 冻结到 docs/openapi.yaml 后启用断言")
        st, gl, _ = call("POST", f"/api/v1/groups/{gid}/leave", token=tc)
        r.check(st in (200, 204), "成员退群", (st, err_code(gl)))
        st, dis, _ = call("DELETE", f"/api/v1/groups/{gid}", token=ta)
        r.check(st in (200, 204), "owner 解散群", (st, err_code(dis)))
        st, gs, _ = call(
            "POST", f"/api/v1/conversations/{gconv}/messages", token=ta,
            body={"client_msg_id": new_uuid(), "content_type": "text", "content": "after dissolve"},
        )
        r.check(st == 403 and err_code(gs) == "group_dissolved", "解散后发消息 403 group_dissolved", (st, err_code(gs)))

    # ---------- 7. 朋友圈 ----------
    print("\n-- 7 朋友圈")
    ok_mimg, mimg = upload_media(base, ta, "moment_image", "qa-moment.png", "image/png", PNG_1X1, 1, 1)
    r.check(ok_mimg, "moment_image 上传", mimg)
    media = [{"attachment_id": mimg["id"], "width": 1, "height": 1}] if ok_mimg else []
    st, mom, _ = call(
        "POST", "/api/v1/moments", token=ta,
        body={"content": "QA friends moment", "media": media, "visibility": "friends"},
    )
    r.check(st == 201 and mom.get("id"), "发布朋友圈（friends + 1 图）", (st, err_code(mom)))
    mid = mom.get("id") if st == 201 else None
    if mid:
        st, feed_b, _ = call("GET", "/api/v1/moments/feed?limit=50", token=tb)
        r.check(st == 200 and any(x.get("id") == mid for x in (feed_b or {}).get("items", [])), "好友 B 可见 friends 动态", (st,))
        st, feed_c, _ = call("GET", "/api/v1/moments/feed?limit=50", token=tc)
        r.check(st == 200 and not any(x.get("id") == mid for x in (feed_c or {}).get("items", [])), "非好友 C 不可见 friends 动态", (st,))
        st, lk, _ = call("PUT", f"/api/v1/moments/{mid}/like", token=tb)
        r.check(st == 200 and lk.get("liked_by_me") is True, "B 点赞", (st, err_code(lk)))
        st, lk2, _ = call("PUT", f"/api/v1/moments/{mid}/like", token=tb)
        r.check(st == 200 and lk2.get("like_count") == lk.get("like_count"), "重复点赞幂等计数", (st,))
        st, likes, _ = call("GET", f"/api/v1/moments/{mid}/likes", token=ta)
        r.check(st == 200 and any(x.get("user", x).get("id") == bid for x in (likes or {}).get("items", [])), "点赞列表含 B", (st,))
        st, cm, _ = call("POST", f"/api/v1/moments/{mid}/comments", token=tb, body={"content": "QA comment"})
        r.check(st == 201 and cm.get("id"), "B 评论", (st, err_code(cm)))
        if st == 201:
            st, reply, _ = call("POST", f"/api/v1/moments/{mid}/comments", token=ta, body={"content": "QA reply", "reply_to_comment_id": cm["id"]})
            r.check(st == 201 and reply.get("reply_to_comment_id") == cm["id"], "A 回复评论", (st, err_code(reply)))
            # 非作者 C 删除 B 的评论应 403（若 C 可见前提外；服务端应鉴权）
            st, cf, _ = call("DELETE", f"/api/v1/moments/{mid}/comments/{cm['id']}", token=tc)
            r.check(st in (403, 404), "无关用户删除评论被拒绝", (st, err_code(cf)), pending=True)
        st, ul, _ = call("DELETE", f"/api/v1/moments/{mid}/like", token=tb)
        r.check(st == 200 and ul.get("liked_by_me") is False, "取消点赞", (st, err_code(ul)))
        st, dm, _ = call("DELETE", f"/api/v1/moments/{mid}", token=ta)
        r.check(st in (200, 204), "删除动态", (st, err_code(dm)))
        st, feed_after, _ = call("GET", "/api/v1/moments/feed?limit=50", token=tb)
        r.check(st == 200 and not any(x.get("id") == mid for x in (feed_after or {}).get("items", [])), "删除后 feed 不可见", (st,))

    # ---------- 8. 同步 ----------
    print("\n-- 8 同步")
    st, boot, _ = call("GET", "/api/v1/sync/bootstrap", token=tb)
    r.check(st == 200 and isinstance(boot, dict) and boot.get("cursor", 0) >= 0, "sync bootstrap 返回 cursor", (st, list(boot.keys()) if isinstance(boot, dict) else None))
    if st == 200:
        cur = max(0, boot.get("cursor", 0))
        st, ev, _ = call("GET", f"/api/v1/sync/events?cursor={cur}&limit=200", token=tb)
        r.check(st == 200 and "items" in (ev or {}), "sync events 增量拉取", (st, err_code(ev)))

    # ---------- 9. AI 设置（BYOK）/ 智能建议 ----------
    print("\n-- 9 AI 设置（假 key 不可达路径，不调用真实模型）")
    st, cfg0, _ = call("GET", "/api/v1/me/ai-config", token=ta)
    r.check(st == 200 and cfg0.get("configured") is False, "初始 AI 配置未配置", (st,))
    st, sug0, _ = call("POST", "/api/v1/ai/suggestions", token=ta, body={})
    r.check(
        st == 200 and sug0.get("degraded") is True and sug0.get("items") == [] and sug0.get("status") == "ai_not_configured",
        "无 key 智能建议明确降级（不造假数据）", (st, sug0),
    )
    r.check(
        isinstance(sug0, dict) and isinstance(sug0.get("cards"), list),
        "0.1.8 智能建议 cards 字段存在（自由创作卡片）", (st, list(sug0.keys()) if isinstance(sug0, dict) else None), pending=True,
    )
    st, putcfg, _ = call(
        "PUT", "/api/v1/me/ai-config", token=ta,
        body={"provider": "custom", "base_url": "http://127.0.0.1:1/v1", "model": "qa-probe", "api_key": "qa-fake-key-0000"},
    )
    if st == 503 and err_code(putcfg) == "ai_config_secret_not_configured":
        r.skip("BYOK 保存/测试/降级链路", "服务端未配置 AI_CONFIG_SECRET（预期用于无 AI 测试环境）")
    else:
        r.check(st == 200 and putcfg.get("has_key") is True and "qa-fake-key" not in json.dumps(putcfg), "BYOK 保存且 key 掩码返回", (st, err_code(putcfg)))
        if st == 200:
            st, test, _ = call("POST", "/api/v1/me/ai-config/test", token=ta)
            r.check(st == 200 and test.get("ok") is False and test.get("code") and "qa-fake-key" not in json.dumps(test), "BYOK 测试失败友好错误、不泄露 key", (st, test))
            st, sug1, _ = call("POST", "/api/v1/ai/suggestions", token=ta, body={"refresh": True})
            r.check(st == 200 and sug1.get("degraded") is True and sug1.get("items") == [], "上游失败智能建议降级 ai_error", (st, sug1))
            st, _, _ = call("DELETE", "/api/v1/me/ai-config", token=ta)
            r.check(st == 204, "删除 BYOK 配置 204", st)

    # ---------- 10. 应用内更新 ----------
    print("\n-- 10 应用内更新（/app/latest）")
    st, rel, hdr = call("GET", "/api/v1/app/latest")
    if st == 200 and isinstance(rel, dict):
        r.check(
            all(k in rel for k in ("versionName", "versionCode", "apk_url", "sha256", "size")),
            "/app/latest 返回完整元数据",
            rel,
        )
        r.check("max-age" in (hdr.get("cache-control") or ""), "latest 响应带 Cache-Control", hdr.get("cache-control"))
        st_head, _, hdr_head = get_raw(base + "/api/v1/app/latest")
        r.check(st_head == 200, "latest 可匿名访问", st_head)
    elif st == 404:
        r.skip("/app/latest 应用内更新", "未发布 APK（dev/本地环境 404 正常）")
    else:
        r.check(False, "/app/latest 返回异常", (st, rel))

    # ---------- 11. 越权 / 安全基础 ----------
    print("\n-- 11 越权探针")
    st, unauth, _ = call("GET", f"/api/v1/conversations/{cid_ab}/messages")
    r.check(st == 401, "未登录读消息 401", (st, err_code(unauth)))
    st, forbidden, _ = call("GET", f"/api/v1/conversations/{cid_ab}/messages", token=tc)
    r.check(st == 403 and err_code(forbidden) == "not_in_conversation", "非成员读会话 403 not_in_conversation", (st, err_code(forbidden)))
    st, self_add, _ = call("POST", "/api/v1/friends/requests", token=ta, body={"user_id": aid})
    r.check(st == 422, "加自己为好友 422", (st, err_code(self_add)), pending=True)

    print("\nQA_TEST_IDS=" + json.dumps({
        "suffix": sfx,
        "a": {"username": name_a, "id": aid, "device_id": dev_a},
        "b": {"username": name_b, "id": bid, "device_id": dev_b},
        "c": {"username": name_c, "id": cid, "device_id": dev_c},
        "conversation": cid_ab,
    }, ensure_ascii=False))
    return r.summary()


if __name__ == "__main__":
    sys.exit(main())
