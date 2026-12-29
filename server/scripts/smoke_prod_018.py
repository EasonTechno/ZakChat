#!/usr/bin/env python3
"""Production smoke for 0.1.8: AI suggestion cards contract (no-key/failure
degrade paths, validation, no fabricated cards), group-chat impersonation for
text/image/file with downloads, group membership rules, and direct POV
impersonation.

Never calls a real paid model: the AI config check uses an unreachable local
custom base_url (`http://127.0.0.1:1/v1`) so only the explicit failure path is
exercised. Run against the public HTTPS origin after seeding email_codes for
the two throwaway test emails (MAIL_ENABLED=true):

  SMOKE_SUFFIX=<hex> API_BASE=https://82.156.99.214 python3 smoke_prod_018.py

Requires an explicit API_BASE. Uses a per-run random password and always
prints TEST_IDS json (also on failure) for `cleanup_prod_018.py`; never touches
real users.
"""
import json
import os
import sys
import urllib.error
import urllib.request
import uuid

BASE = (os.environ.get("API_BASE") or "").rstrip("/")
SUFFIX = os.environ.get("SMOKE_SUFFIX") or uuid.uuid4().hex[:10]
PASSWORD = f"Smoke018-{uuid.uuid4().hex[:14]}!"
CODE = os.environ.get("SMOKE_CODE", "123456")
PNG = bytes.fromhex(
    "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489"
    "0000000d49444154789c6360000000020001e221bc330000000049454e44ae426082"
)


def call(method, path, token=None, body=None, raw=False, headers=None, timeout=45):
    url = BASE + path if path.startswith("/") else path
    hdrs = dict(headers or {})
    data = None
    if body is not None:
        data = json.dumps(body).encode()
        hdrs["Content-Type"] = "application/json"
    if token:
        hdrs["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            b = r.read()
            if raw:
                return r.status, b, dict(r.headers)
            return r.status, (json.loads(b) if b else None), dict(r.headers)
    except urllib.error.HTTPError as e:
        b = e.read()
        if raw:
            return e.code, b, dict(e.headers)
        try:
            return e.code, (json.loads(b) if b else None), dict(e.headers)
        except Exception:
            return e.code, b.decode("utf-8", "replace"), dict(e.headers)


def expect(cond, msg, extra=None):
    if not cond:
        print("FAIL:", msg, extra if extra is not None else "", flush=True)
        sys.exit(1)


def req_json(method, path, token, body, expected):
    s, b, _ = call(method, path, token, body)
    expect(s == expected, f"{method} {path} -> {expected}", (s, b))
    return b


def register(email, name):
    s, b, _ = call("POST", "/api/v1/auth/register", body={
        "email": email, "password": PASSWORD, "display_name": name,
        "code": CODE,
        "device": {"device_id": f"smoke018-{SUFFIX}-{name}", "platform": "android",
                   "name": "Smoke 018", "app_version": "0.1.8"},
    })
    expect(s == 201, f"register {email}", (s, b))
    return b


def upload_ready(token, purpose, filename, data, mime):
    s, up, _ = call("POST", "/api/v1/media/uploads", token, {
        "purpose": purpose, "filename": filename, "mime_type": mime, "size_bytes": len(data),
    })
    expect(s == 201, "create upload", (s, up))
    req = urllib.request.Request(up["upload_url"], data=data, method="PUT",
                                 headers={h["name"]: h["value"] for h in up["headers"]})
    with urllib.request.urlopen(req, timeout=20) as r:
        expect(r.status == 200, "PUT upload to MinIO", r.status)
    comp = req_json("POST", f"/api/v1/media/uploads/{up['attachment_id']}/complete", token,
                    {"width": 1, "height": 1}, 200)
    expect(comp["status"] == "ready" and comp["url"], "complete upload", comp)
    return comp


def _run(cleanup):
    owner_email = f"smoke018-owner-{SUFFIX}@gmail.com"
    other_email = f"smoke018-other-{SUFFIX}@gmail.com"
    a = register(owner_email, "Smoke018 Owner")
    b = register(other_email, "Smoke018 Other")
    ta, tb = a["access_token"], b["access_token"]
    ida, idb = a["user"]["id"], b["user"]["id"]
    cleanup["emails"] = [owner_email, other_email]
    cleanup["user_ids"] = [ida, idb]

    # ---- AI suggestion cards: no-key degrade + validation + failure path ----
    # New response shape is present even when degraded; never fabricates cards.
    no_key = req_json("POST", "/api/v1/ai/suggestions", ta, {}, 200)
    expect(no_key.get("status") == "ai_not_configured" and no_key.get("degraded") is True,
           "no-key cards degrade status", no_key)
    expect(no_key.get("cards") == [] and no_key.get("items") == [],
           "no-key cards/items must be empty (never fabricate)", no_key)
    expect(no_key.get("error_code") == "ai_not_configured"
           and isinstance(no_key.get("generated_at"), str)
           and "cached" in no_key and "replaced_card_id" in no_key,
           "cards response contract keys", no_key)
    # Legacy request fields remain accepted and still degrade without a key.
    legacy = req_json("POST", "/api/v1/ai/suggestions", ta,
                      {"refresh": True, "context": "旧客户端兼容"}, 200)
    expect(legacy.get("status") == "ai_not_configured" and legacy.get("cards") == []
           and legacy.get("items") == [], "legacy request degrades cleanly", legacy)
    # Validation (does not call any model).
    s, bad_mode, _ = call("POST", "/api/v1/ai/suggestions", ta, {"mode": "wat"})
    expect(s == 422 and bad_mode["error"]["code"] == "validation_error"
           and bad_mode["error"]["details"]["field"] == "mode", "bad mode 422", (s, bad_mode))
    s, bad_id, _ = call("POST", "/api/v1/ai/suggestions", ta,
                        {"mode": "replace", "replace_card_id": "Bad ID!"})
    expect(s == 422 and bad_id["error"]["code"] == "validation_error"
           and bad_id["error"]["details"]["field"] == "replace_card_id",
           "bad replace_card_id 422", (s, bad_id))

    # Unreachable local custom base URL with a fake key -> explicit ai_error
    # degrade (no paid model call), cards/items empty.
    fake_key = f"sk-smoke018-fake-{SUFFIX}"
    req_json("PUT", "/api/v1/me/ai-config", ta, {
        "provider": "custom", "base_url": "http://127.0.0.1:1/v1",
        "model": "smoke-no-model", "api_key": fake_key,
    }, 200)
    failed = req_json("POST", "/api/v1/ai/suggestions", ta, {"mode": "refresh"}, 200)
    expect(failed.get("status") == "ai_error" and failed.get("degraded") is True,
           "failure path degrades to ai_error", failed)
    expect(failed.get("cards") == [] and failed.get("items") == [],
           "failure path must not fabricate cards", failed)
    expect(failed.get("error_code") in (
        "network_error", "network_timeout", "invalid_response",
        "provider_http_error", "rate_limited",
    ), "failure error_code taxonomy", failed)
    expect(fake_key not in json.dumps(failed), "no key leak in degrade", failed)
    replaced = req_json("POST", "/api/v1/ai/suggestions", ta,
                        {"mode": "replace", "replace_card_id": "missing"}, 200)
    expect(replaced.get("status") == "ai_error" and replaced.get("cards") == []
           and replaced.get("replaced_card_id") is None,
           "replace fallback mismatch degrades without fake card", replaced)
    req_json("DELETE", "/api/v1/me/ai-config", ta, None, 204)
    print("PASS AI cards contract: no-key/failure degrade, validation, no fabrication")

    # ---- VC + group impersonation (text / image / file) ----
    vc = req_json("POST", "/api/v1/virtual-contacts", ta, {
        "display_name": "Smoke018 VC", "persona": "测试人格：简洁直接。",
        "bio": "smoke vc", "policy": {"auto_reply": False, "allow_tools": False},
    }, 201)
    vc_id = vc["user"]["id"]
    cleanup["vc_ids"].append(vc_id)

    group = req_json("POST", "/api/v1/groups", ta, {
        "name": "Smoke018 Group", "member_ids": [idb, vc_id],
    }, 201)
    group_id = group["id"]
    group_conv = group["conversation_id"]
    cleanup["group_ids"].append(group_id)
    cleanup["conversation_ids"].append(group_conv)

    # OD-08: muted virtual contact cannot be impersonated; null lifts mute.
    mute = req_json("PATCH", f"/api/v1/groups/{group_id}/members/{vc_id}", ta,
                    {"muted_until": "2030-01-01T00:00:00Z"}, 200)
    expect(mute.get("muted_until") == "2030-01-01T00:00:00Z", "contact muted", mute)
    s, err, _ = call("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", ta, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": group_conv,
        "content_type": "text", "content": "muted must fail",
    })
    expect(s == 403 and err["error"]["code"] == "muted",
           "muted contact impersonation -> 403 muted", (s, err))
    unmute = req_json("PATCH", f"/api/v1/groups/{group_id}/members/{vc_id}", ta,
                      {"muted_until": None}, 200)
    expect(unmute.get("muted_until") is None, "null lifts mute", unmute)

    img = upload_ready(ta, "chat_image", "smoke018.png", PNG, "image/png")
    file_data = b"smoke018 file payload\n"
    fdoc = upload_ready(ta, "chat_file", "smoke018.txt", file_data, "text/plain")
    cleanup["attachment_ids"].extend([img["id"], fdoc["id"]])

    imp_text = req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", ta, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": group_conv,
        "content_type": "text", "content": "smoke018 group text",
    }, 201)
    expect(imp_text["sender_id"] == vc_id and imp_text["source"] == "impersonation"
           and imp_text["actor_id"] == ida and imp_text["group_id"] == group_id
           and imp_text["meta"]["impersonated_by"] == ida,
           "group text impersonation fields", imp_text)

    imp_img = req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", ta, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": group_conv,
        "content_type": "image", "content": "smoke018 group image",
        "attachment_ids": [img["id"]],
    }, 201)
    expect(imp_img["content_type"] == "image" and imp_img["sender_id"] == vc_id
           and imp_img["source"] == "impersonation" and imp_img["group_id"] == group_id
           and imp_img["attachments"][0]["id"] == img["id"]
           and imp_img["attachments"][0]["purpose"] == "chat_image",
           "group image impersonation fields", imp_img)

    imp_file = req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", ta, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": group_conv,
        "content_type": "file", "attachment_ids": [fdoc["id"]],
    }, 201)
    expect(imp_file["content_type"] == "file" and imp_file["sender_id"] == vc_id
           and imp_file["source"] == "impersonation" and imp_file["group_id"] == group_id
           and imp_file["attachments"][0]["id"] == fdoc["id"]
           and imp_file["attachments"][0]["purpose"] == "chat_file",
           "group file impersonation fields", imp_file)

    # Group member sees all three with impersonation source; downloads succeed.
    hist = req_json("GET", f"/api/v1/conversations/{group_conv}/messages", tb, None, 200)
    imp_items = [m for m in hist["items"] if m["source"] == "impersonation"]
    expect(len(imp_items) == 3, "group member sees 3 impersonated messages", hist)
    for m in imp_items:
        expect(m["sender_id"] == vc_id and m["group_id"] == group_id
               and m["actor_id"] == ida, "impersonated history fields", m)
    img_url = imp_img["attachments"][0]["url"]
    file_url = imp_file["attachments"][0]["url"]
    s, body, _ = call("GET", img_url, tb, raw=True)
    expect(s == 200 and body == PNG, "group member downloads impersonated image", (s, len(body)))
    s, body, _ = call("GET", file_url, tb, raw=True)
    expect(s == 200 and body == file_data,
           "group member downloads impersonated file", (s, len(body)))

    # Non-owner cannot impersonate.
    s, err, _ = call("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", tb, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": group_conv,
        "content_type": "text", "content": "not allowed",
    })
    expect(s == 403 and err["error"]["code"] == "not_virtual_owner",
           "non-owner group impersonation forbidden", (s, err))

    # Creator must be in the group: other creates a group with owner + VC, then
    # removes owner; owner can no longer impersonate there.
    group2 = req_json("POST", "/api/v1/groups", tb, {
        "name": "Smoke018 Other Group", "member_ids": [ida, vc_id],
    }, 201)
    cleanup["group_ids"].append(group2["id"])
    cleanup["conversation_ids"].append(group2["conversation_id"])
    s, _, _ = call("DELETE", f"/api/v1/groups/{group2['id']}/members/{ida}", tb)
    expect(s in (200, 204), "friend removes owner from group", s)
    s, err, _ = call("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", ta, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": group2["conversation_id"],
        "content_type": "text", "content": "creator left group",
    })
    expect(s == 403 and err["error"]["code"] == "not_in_conversation",
           "creator not in group -> 403 not_in_conversation", (s, err))

    # Real non-member POV: other becomes friend with the VC, opens a direct
    # conversation (member = other + VC, creator owner is NOT a member), and
    # the creator can still impersonate there.
    fr = req_json("POST", "/api/v1/friends/requests", tb, {"user_id": vc_id}, 201)
    req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/friend-requests/{fr['id']}/accept",
             ta, None, 200)
    s, pov, _ = call("POST", "/api/v1/conversations", tb, {
        "type": "direct", "peer_user_id": vc_id,
    })
    expect(s in (200, 201) and pov.get("id"), "open POV direct conversation", (s, pov))
    cleanup["conversation_ids"].append(pov["id"])
    s, err, _ = call("GET", f"/api/v1/conversations/{pov['id']}", ta)
    expect(s == 403 and err["error"]["code"] == "not_in_conversation",
           "creator is not a member of the POV conversation", (s, err))
    imp_pov = req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", ta, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": pov["id"],
        "content_type": "text", "content": "smoke018 private pov",
    }, 201)
    expect(imp_pov["source"] == "impersonation" and imp_pov["sender_id"] == vc_id,
           "private POV impersonation still works (creator non-member)", imp_pov)
    print("PASS group impersonation text/image/file + member download + creator/group permissions")

    try:
        call("DELETE", f"/api/v1/virtual-contacts/{vc_id}", ta)
    except Exception:
        pass


def main():
    if not BASE:
        print("FAIL: API_BASE must be set explicitly, e.g. API_BASE=https://82.156.99.214", flush=True)
        sys.exit(2)
    cleanup = {"suffix": SUFFIX, "emails": [], "user_ids": [], "group_ids": [],
               "conversation_ids": [], "attachment_ids": [], "vc_ids": []}
    ok = False
    try:
        _run(cleanup)
        ok = True
    except SystemExit as exc:
        if exc.code not in (0, None):
            raise
    finally:
        # Always emit TEST_IDS even on failure so cleanup_prod_018.py can remove
        # throwaway accounts/groups/attachments deterministically.
        print("TEST_IDS " + json.dumps(cleanup), flush=True)
        if ok:
            print("SMOKE_PROD_018_OK", flush=True)
        else:
            print("SMOKE_PROD_018_FAILED", flush=True)


if __name__ == "__main__":
    main()
