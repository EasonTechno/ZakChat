#!/usr/bin/env python3
"""Production smoke for 0.1.7: BYOK config/test semantics (base_url normalization,
invalid_api_key vs provider_http_400, OpenCode session header), public avatar
content/cache, and impersonation -> global memory source=impersonation.

Run against the public HTTPS origin after seeding email_codes for the two
throwaway test emails (MAIL_ENABLED=true):

  SMOKE_SUFFIX=<hex> API_BASE=https://82.156.99.214 python3 smoke_prod_017.py
"""
import json
import os
import sys
import urllib.error
import urllib.request
import uuid

BASE = os.environ.get("API_BASE", "https://82.156.99.214").rstrip("/")
SUFFIX = os.environ.get("SMOKE_SUFFIX") or uuid.uuid4().hex[:10]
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


def hdr(headers, name):
    for k, v in headers.items():
        if k.lower() == name.lower():
            return v
    return None


def req_json(method, path, token, body, expected):
    s, b, _ = call(method, path, token, body)
    expect(s == expected, f"{method} {path} -> {expected}", (s, b))
    return b


def register(email, name):
    s, b, _ = call("POST", "/api/v1/auth/register", body={
        "email": email, "password": "Smoke017Pass123!", "display_name": name,
        "code": CODE,
        "device": {"device_id": f"smoke017-{SUFFIX}-{name}", "platform": "android",
                   "name": "Smoke 017", "app_version": "0.1.7"},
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


def main():
    owner_email = f"smoke017-owner-{SUFFIX}@gmail.com"
    other_email = f"smoke017-other-{SUFFIX}@gmail.com"
    a = register(owner_email, "Smoke017 Owner")
    b = register(other_email, "Smoke017 Other")
    ta, tb = a["access_token"], b["access_token"]
    ida, idb = a["user"]["id"], b["user"]["id"]
    fake_key = f"sk-smoke017-fake-invalid-{SUFFIX}"

    # ---- friends + conversation for avatar DTO checks ----
    fr = req_json("POST", "/api/v1/friends/requests", ta, {"user_id": idb}, 201)
    req_json("POST", f"/api/v1/friends/requests/{fr['id']}/accept", tb, None, 200)
    conv = req_json("POST", "/api/v1/conversations", ta, {"type": "direct", "peer_user_id": idb}, 201)
    cid = conv["id"]

    # ---- avatar: stable URL, public content, cache headers, DTO consistency ----
    av = upload_ready(ta, "avatar", "smoke017-avatar.png", PNG, "image/png")
    me = req_json("PATCH", "/api/v1/me", ta, {"avatar_attachment_id": av["id"]}, 200)
    av_url = me["avatar_url"]
    expect(av_url == av["url"] and av_url.startswith(BASE + "/api/v1/media/")
           and "/content?token=" in av_url and me.get("avatar_url_expires_at") is None,
           "avatar stable url", me)
    uview = req_json("GET", f"/api/v1/users/{ida}", tb, None, 200)
    expect(uview["avatar_url"] == av_url, "public profile avatar url", uview)
    friends = req_json("GET", "/api/v1/friends", tb, None, 200)
    owner_friend = next((x for x in friends["items"] if x["user"]["id"] == ida), None)
    expect(owner_friend is not None and owner_friend["user"]["avatar_url"] == av_url,
           "friends avatar url", owner_friend)
    convs = req_json("GET", "/api/v1/conversations", tb, None, 200)
    direct = next((x for x in convs["items"] if x["id"] == cid), None)
    expect(direct is not None and direct["peer"]["avatar_url"] == av_url,
           "conversation peer avatar url", direct)
    # Public avatar fetch (no token / no Authorization) with public cache headers.
    s, body, hdrs = call("GET", av_url, raw=True)
    expect(s == 200 and body == PNG, "avatar url anonymous 200", (s, len(body)))
    expect(hdr(hdrs, "Content-Type") == "image/png", "avatar content-type", hdrs)
    cc = hdr(hdrs, "Cache-Control") or ""
    expect("public" in cc and "max-age=604800" in cc, "avatar cache-control", cc)
    etag = hdr(hdrs, "ETag")
    expect(etag, "avatar etag", hdrs)
    s, body, _ = call("GET", f"/api/v1/media/{av['id']}/content", raw=True)
    expect(s == 200 and body == PNG, "avatar tokenless public content 200", s)
    s, body, _ = call("GET", av_url, raw=True, headers={"If-None-Match": etag})
    expect(s == 304 and body == b"", "avatar etag 304", s)
    print("PASS avatar stable URL + public content + headers + DTOs")

    # ---- AI config: base_url normalization + explicit error taxonomy ----
    norm_cases = [
        ("deepseek", "https://api.deepseek.com", "https://api.deepseek.com/v1"),
        ("deepseek", "https://api.deepseek.com/v1/", "https://api.deepseek.com/v1"),
        ("deepseek", "https://api.deepseek.com/v1/chat/completions", "https://api.deepseek.com/v1"),
        ("openai", "https://api.openai.com", "https://api.openai.com/v1"),
        ("anthropic", "https://api.anthropic.com/v1/messages", "https://api.anthropic.com/v1"),
        ("custom", "https://opencode.ai/inference/go", "https://opencode.ai/inference/go/v1"),
    ]
    for idx, (provider, raw, expected) in enumerate(norm_cases):
        body = {"provider": provider, "base_url": raw, "model": "smoke-model"}
        if idx == 0:
            body["api_key"] = fake_key
        saved = req_json("PUT", "/api/v1/me/ai-config", ta, body, 200)
        expect(saved["base_url"] == expected, f"normalize {raw}", saved)
    # Field-level validation on bad base_url.
    s, bad, _ = call("PUT", "/api/v1/me/ai-config", ta,
                     {"provider": "custom", "base_url": "ftp://example.com", "model": "m"})
    expect(s == 422 and bad["error"]["code"] == "validation_error"
           and bad["error"]["details"]["field"] == "base_url", "base_url validation", (s, bad))
    expect(fake_key not in json.dumps(bad), "no key leak in validation", bad)

    # Real DeepSeek-compatible upstream with fake key -> invalid_api_key (not 400).
    for raw in ["https://api.deepseek.com", "https://api.deepseek.com/v1/chat/completions"]:
        req_json("PUT", "/api/v1/me/ai-config", ta,
                 {"provider": "deepseek", "base_url": raw, "model": "deepseek-chat"}, 200)
        s, res, _ = call("POST", "/api/v1/me/ai-config/test", ta, {})
        expect(s == 200 and res["ok"] is False, f"deepseek test fake key {raw}", (s, res))
        expect(res.get("code") == "invalid_api_key" and res.get("upstream_status") == 401,
               f"deepseek invalid_api_key {raw}", res)
        expect(fake_key not in json.dumps(res), "no key leak in test result", res)
        expect("API Key" in (res.get("message") or ""), "friendly message", res)
    # OpenCode Go: base normalized + session header -> 401 invalid_api_key, not 400.
    oc = req_json("PUT", "/api/v1/me/ai-config", ta,
                  {"provider": "custom", "base_url": "https://opencode.ai/inference/go",
                   "model": "deepseek-v4.1-flash-fast"}, 200)
    expect(oc["base_url"] == "https://opencode.ai/inference/go/v1", "opencode normalized", oc)
    s, res, _ = call("POST", "/api/v1/me/ai-config/test", ta, {})
    expect(s == 200 and res["ok"] is False, "opencode test", (s, res))
    expect(res.get("code") == "invalid_api_key" and res.get("upstream_status") == 401,
           "opencode fake key -> invalid_api_key (not 400 MissingSessionID)", res)
    expect(fake_key not in json.dumps(res) and "MissingSessionID" not in json.dumps(res),
           "opencode error clean", res)
    # Anthropic base without /v1 -> /v1/messages with x-api-key.
    req_json("PUT", "/api/v1/me/ai-config", ta,
             {"provider": "anthropic", "base_url": "https://api.anthropic.com",
              "model": "claude-sonnet-4-5"}, 200)
    s, res, _ = call("POST", "/api/v1/me/ai-config/test", ta, {})
    expect(s == 200 and res["ok"] is False and res.get("code") == "invalid_api_key"
           and res.get("upstream_status") in (401, 403), "anthropic fake key semantic", res)
    print("PASS AI base_url normalization + explicit invalid_api_key/validation errors")
    req_json("DELETE", "/api/v1/me/ai-config", ta, None, 204)

    # ---- impersonation memory (no AI key configured) ----
    vc = req_json("POST", "/api/v1/virtual-contacts", ta, {
        "display_name": "Smoke017 VC", "persona": "测试人格：简洁直接。",
        "bio": "smoke vc", "policy": {"auto_reply": False, "allow_tools": False},
    }, 201)
    vc_id = vc["user"]["id"]
    owner_conv = req_json("POST", "/api/v1/conversations", ta,
                          {"type": "direct", "peer_user_id": vc_id}, 201)
    oc_id = owner_conv["id"]
    imp = req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", ta, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": oc_id,
        "content_type": "text", "content": "smoke017 impersonation memory line",
    }, 201)
    expect(imp["source"] == "impersonation", "impersonation message source", imp)
    mems = req_json("GET", f"/api/v1/virtual-contacts/{vc_id}/memories?source=impersonation", ta, None, 200)
    hit = next((m for m in mems["items"] if m["content"] == "smoke017 impersonation memory line"), None)
    expect(hit is not None and hit["source"] == "impersonation" and hit["contact_id"] == vc_id,
           "impersonation memory recorded without BYOK", mems)
    expect(hit.get("source_message_id") == imp["id"], "memory source_message_id", hit)
    # Only owner can read memories.
    s, err, _ = call("GET", f"/api/v1/virtual-contacts/{vc_id}/memories", tb)
    expect(s == 403 and err["error"]["code"] == "not_virtual_owner",
           "friend memory access forbidden", (s, err))
    print("PASS impersonation -> global memory source=impersonation + owner-only")

    print("TEST_IDS " + json.dumps({
        "suffix": SUFFIX,
        "emails": [owner_email, other_email],
        "user_ids": [ida, idb],
        "vc_id": vc_id,
        "attachment_ids": [av["id"]],
        "conversation_ids": [cid, oc_id],
    }))
    print("SMOKE_PROD_017_OK")


if __name__ == "__main__":
    main()
