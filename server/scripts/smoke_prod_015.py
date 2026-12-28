#!/usr/bin/env python3
"""Production smoke for 0.1.5: message delete/recall, stable media proxy,
moments/avatar media, and in-app update (GET /app/latest + APK download).

Run from a workstation against the public HTTPS origin after seeding email_codes
for the two throwaway test emails (MAIL_ENABLED=true):

  SMOKE_SUFFIX=<hex> API_BASE=https://82.156.99.214 python3 smoke_prod_015.py

Prints TEST_IDS json for the DB/MinIO cleanup step; never touches real users.
"""
import hashlib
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


def call(method, path, token=None, body=None, raw=False, headers=None, timeout=30):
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
        "email": email, "password": "Smoke015Pass123!", "display_name": name,
        "code": CODE,
        "device": {"device_id": f"smoke015-{SUFFIX}-{name}", "platform": "android",
                   "name": "Smoke 015", "app_version": "0.1.5"},
    })
    expect(s == 201, f"register {email}", (s, b))
    return b


def cursor_of(token):
    boot = req_json("GET", "/api/v1/sync/bootstrap", token, None, 200)
    return boot["cursor"]


def sync_has(token, cursor, kind, entity_id, action=None):
    s, b, _ = call("GET", f"/api/v1/sync/events?cursor={cursor}&limit=500", token)
    expect(s == 200 and isinstance(b, dict), "sync events", (s, b))
    for ev in b.get("items", []):
        if ev.get("kind") == kind and ev.get("entity_id") == entity_id:
            if action is None or ev.get("payload", {}).get("action") == action:
                return ev
    return None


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
    owner_email = f"smoke015-owner-{SUFFIX}@gmail.com"
    other_email = f"smoke015-other-{SUFFIX}@gmail.com"
    a = register(owner_email, "Smoke015 Owner")
    b = register(other_email, "Smoke015 Other")
    ta, tb = a["access_token"], b["access_token"]
    ida, idb = a["user"]["id"], b["user"]["id"]

    # --- friends + conversation
    fr = req_json("POST", "/api/v1/friends/requests", ta, {"user_id": idb}, 201)
    req_json("POST", f"/api/v1/friends/requests/{fr['id']}/accept", tb, None, 200)
    conv = req_json("POST", "/api/v1/conversations", ta, {"type": "direct", "peer_user_id": idb}, 201)
    cid = conv["id"]

    # --- recall (time-limited tombstone) + sync/preview
    bob_cursor = cursor_of(tb)
    alice_cursor = cursor_of(ta)
    m1 = req_json("POST", f"/api/v1/conversations/{cid}/messages", ta, {
        "client_msg_id": str(uuid.uuid4()), "content_type": "text", "content": "recall me"}, 201)
    rec = req_json("DELETE", f"/api/v1/conversations/{cid}/messages/{m1['id']}", ta, None, 200)
    expect(rec["deleted"] and rec["content"] is None and rec.get("delete_kind") == "recall"
           and rec.get("deleted_by") == ida, "recall tombstone", rec)
    rec2 = req_json("DELETE", f"/api/v1/conversations/{cid}/messages/{m1['id']}", ta, None, 200)
    expect(rec2["deleted_at"] == rec["deleted_at"], "recall idempotent", rec2)
    bob_hist = req_json("GET", f"/api/v1/conversations/{cid}/messages?limit=10", tb, None, 200)
    expect(bob_hist["items"][0]["id"] == m1["id"] and bob_hist["items"][0]["deleted"] is True
           and bob_hist["items"][0]["delete_kind"] == "recall"
           and bob_hist["items"][0]["content"] is None, "peer sees recalled tombstone", bob_hist)
    bob_conv = req_json("GET", f"/api/v1/conversations/{cid}", tb, None, 200)
    expect(bob_conv["last_message"]["deleted"] is True
           and bob_conv["last_message"]["delete_kind"] == "recall"
           and bob_conv["last_message"]["content_preview"] is None, "preview updated on recall", bob_conv)
    ev = sync_has(tb, bob_cursor, "message.deleted", m1["id"], "recall")
    expect(ev is not None and ev["payload"]["actor_id"] == ida, "peer sync event for recall", ev)
    ev_a = sync_has(ta, alice_cursor, "message.deleted", m1["id"], "recall")
    expect(ev_a is not None, "sender multi-device sync event for recall", ev_a)

    # --- delete (any time, sender only) + idempotency + peer event
    m2 = req_json("POST", f"/api/v1/conversations/{cid}/messages", ta, {
        "client_msg_id": str(uuid.uuid4()), "content_type": "text", "content": "delete me"}, 201)
    s, err, _ = call("POST", f"/api/v1/conversations/{cid}/messages/{m2['id']}/delete", tb)
    expect(s == 403 and err["error"]["code"] == "forbidden", "peer cannot delete", (s, err))
    bob_cursor2 = cursor_of(tb)
    dele = req_json("POST", f"/api/v1/conversations/{cid}/messages/{m2['id']}/delete", ta, None, 200)
    expect(dele["deleted"] and dele["content"] is None and dele.get("delete_kind") == "delete"
           and dele.get("deleted_by") == ida, "delete tombstone", dele)
    dele2 = req_json("POST", f"/api/v1/conversations/{cid}/messages/{m2['id']}/delete", ta, None, 200)
    expect(dele2["deleted_at"] == dele["deleted_at"], "delete idempotent", dele2)
    hist2 = req_json("GET", f"/api/v1/conversations/{cid}/messages?limit=10", tb, None, 200)
    expect(hist2["items"][0]["id"] == m2["id"] and hist2["items"][0]["delete_kind"] == "delete",
           "peer sees deleted tombstone", hist2)
    conv2 = req_json("GET", f"/api/v1/conversations/{cid}", tb, None, 200)
    expect(conv2["last_message"]["deleted"] is True
           and conv2["last_message"]["delete_kind"] == "delete", "preview updated on delete", conv2)
    ev2 = sync_has(tb, bob_cursor2, "message.deleted", m2["id"], "delete")
    expect(ev2 is not None and ev2["payload"]["actor_id"] == ida, "peer sync event for delete", ev2)
    print("PASS recall/delete tombstone + sync + preview")

    # --- stable media content URL (chat image)
    img = upload_ready(ta, "chat_image", "smoke015.png", PNG, "image/png")
    att_id, att_url = img["id"], img["url"]
    expect(att_url.startswith(BASE + "/api/v1/media/") and "/content?token=" in att_url
           and img.get("url_expires_at") is None, "stable content url", img)
    for attempt in (1, 2):
        s, body, hdrs = call("GET", att_url, raw=True)
        expect(s == 200 and body == PNG, f"content fetch #{attempt}", (s, len(body)))
        ct = hdrs.get("Content-Type") or hdrs.get("content-type")
        cc = hdrs.get("Cache-Control") or hdrs.get("cache-control")
        expect(ct == "image/png" and cc and "max-age=604800" in cc, "content headers", hdrs)
    etag = hdrs.get("ETag") or hdrs.get("etag")
    s, body, _ = call("GET", att_url, raw=True, headers={"If-None-Match": etag})
    expect(s == 304 and body == b"", "ETag 304", s)
    # anonymous without token denied
    s, _, _ = call("GET", f"/api/v1/media/{att_id}/content", raw=True)
    expect(s == 401, "anonymous content 401", s)
    # send image message; URL in DTO equals stable URL
    msg_img = req_json("POST", f"/api/v1/conversations/{cid}/messages", ta, {
        "client_msg_id": str(uuid.uuid4()), "content_type": "image", "attachment_ids": [att_id]}, 201)
    expect(msg_img["attachments"][0]["url"] == att_url
           and msg_img["attachments"][0]["url_expires_at"] is None, "message DTO stable url", msg_img)
    # conversation member can read via Bearer without token
    s, body, _ = call("GET", f"/api/v1/media/{att_id}/content", token=tb, raw=True)
    expect(s == 200 and body == PNG, "member bearer content 200", s)
    # unlinked private attachment cannot be read by another authenticated user
    loose = upload_ready(ta, "moment_image", "loose.png", PNG, "image/png")
    s, _, _ = call("GET", f"/api/v1/media/{loose['id']}/content", token=tb, raw=True)
    expect(s == 403, "private unlinked attachment denied to other user", s)
    print("PASS stable media content proxy + auth + headers")

    # --- moments + avatar
    mom = req_json("POST", "/api/v1/moments", ta, {
        "content": "smoke015 moment", "visibility": "friends",
        "media": [{"attachment_id": loose["id"]}]}, 201)
    expect(mom["media"][0]["url"] == loose["url"], "moment DTO stable url", mom)
    feed = req_json("GET", "/api/v1/moments/feed", tb, None, 200)
    item = next((m for m in feed["items"] if m["id"] == mom["id"]), None)
    expect(item is not None and item["media"][0]["url"] == loose["url"]
           and item["media"][0]["url_expires_at"] is None, "feed returns stable non-expiring url", item)
    s, body, _ = call("GET", f"/api/v1/media/{loose['id']}/content", token=tb, raw=True)
    expect(s == 200 and body == PNG, "friend can read moment media with bearer", s)
    s, body, _ = call("GET", loose["url"], raw=True)
    expect(s == 200 and body == PNG, "friends moment media via stable token", s)
    av = upload_ready(ta, "avatar", "smoke015-avatar.png", PNG, "image/png")
    me = req_json("PATCH", "/api/v1/me", ta, {"avatar_attachment_id": av["id"]}, 200)
    expect(me["avatar_url"] == av["url"] and me["avatar_url_expires_at"] is None, "avatar stable url", me)
    uview = req_json("GET", f"/api/v1/users/{ida}", tb, None, 200)
    expect(uview["avatar_url"] == av["url"], "public profile avatar stable url", uview)
    s, body, _ = call("GET", f"/api/v1/media/{av['id']}/content", token=tb, raw=True)
    expect(s == 200 and body == PNG, "avatar readable by any signed-in user", s)
    print("PASS moments + avatar stable media URLs")

    # --- in-app update metadata + APK download
    s, latest, hdrs = call("GET", "/api/v1/app/latest")
    expect(s == 200 and isinstance(latest, dict), "app latest 200", (s, latest))
    for field in ("versionName", "versionCode", "apk_url", "sha256", "size", "notes", "published_at"):
        expect(field in latest and latest[field] not in (None, ""), f"app latest field {field}", latest)
    expect(latest["apk_url"].startswith(BASE + "/downloads/zakchat/latest.apk"),
           "apk_url stable same-origin", latest)
    cc = hdrs.get("Cache-Control") or hdrs.get("cache-control")
    etag = hdrs.get("ETag") or hdrs.get("etag")
    expect(cc and "max-age=" in cc and etag, "app latest cache headers", hdrs)
    s, _, _ = call("GET", BASE + "/api/v1/app/latest", headers={"If-None-Match": etag})
    expect(s == 304, "app latest 304", s)
    s, _, ah = call("HEAD", latest["apk_url"], raw=True)
    expect(s == 200, "APK HEAD 200", s)
    ct = ah.get("Content-Type") or ah.get("content-type")
    cl = ah.get("Content-Length") or ah.get("content-length")
    expect(ct == "application/vnd.android.package-archive", "APK content-type", ct)
    expect(cl and int(cl) == int(latest["size"]), "APK content-length matches metadata", (cl, latest["size"]))
    s, head_bytes, rh = call("GET", latest["apk_url"], raw=True, headers={"Range": "bytes=0-99"})
    expect(s == 206 and len(head_bytes) == 100, "APK Range 206", (s, len(head_bytes)))
    s, apk_bytes, _ = call("GET", latest["apk_url"], raw=True, timeout=120)
    expect(s == 200, "APK GET 200", s)
    expect(len(apk_bytes) == int(latest["size"]), "APK size matches metadata", len(apk_bytes))
    expect(hashlib.sha256(apk_bytes).hexdigest() == latest["sha256"], "APK sha256 matches metadata")
    print("PASS app/latest metadata + APK download/HEAD/Range/sha256")

    cleanup = {
        "suffix": SUFFIX,
        "emails": [owner_email, other_email],
        "user_ids": [ida, idb],
        "attachment_ids": [att_id, loose["id"], av["id"]],
        "conversation_id": cid,
        "apk_sha256": latest["sha256"],
    }
    print("TEST_IDS " + json.dumps(cleanup))
    print("SMOKE_PROD_015_OK")


if __name__ == "__main__":
    main()
