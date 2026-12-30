#!/usr/bin/env python3
"""Production A/B smoke for media security (CONV-07 / MSG-09).

A leg: register/login, upload image/file -> send -> peer read -> recall/delete
       revokes token/Bearer/anonymous/HEAD/ETag access; group owner/admin delete;
       forged/mismatched complete; black MIME; size cap; 429 rate limit;
       9-image batch loading; F1 post-complete presigned overwrite does not
       affect served content; F2 expired pending complete deletes the object;
       R2-1 two concurrent completes stay idempotent (ready row + final object
       + stable URL intact, temp key removed).
B leg: virtual contact + impersonation image/file in direct POV and group,
       POV readability, owner recall/delete revocation, 0.1.8 mute/unmute rules,
       neutral copy.

AI reply media on a real HTTP instance is exercised by the local real-instance
B leg (mock LLM) and integration tests; this prod script never calls a paid
model. Always prints TEST_IDS json for cleanup_prod_media_security.py.
"""
import hashlib
import json
import os
import re
import secrets
import subprocess
import sys
import threading
import urllib.error
import urllib.parse
import urllib.request
import uuid

BASE = (os.environ.get("API_BASE") or "").rstrip("/")
SUFFIX = os.environ.get("SMOKE_SUFFIX") or secrets.token_hex(5)
PASSWORD = f"SmokeMedia-{secrets.token_hex(12)}!"
CODE = "123456"
CODE_HASH = hashlib.sha256(CODE.encode()).hexdigest()
SSH_HOST = os.environ.get("ZAKCHAT_SSH_HOST", "ubuntu@82.156.99.214")
SSH_KEY = os.environ.get("ZAKCHAT_SSH_KEY", os.path.expanduser("~/.ssh/usaco-cert"))
DB = os.environ.get("ZAKCHAT_DB_CONTAINER", "zakchat-db-1")
APP_DIR = os.environ.get("ZAKCHAT_APP_DIR", "/opt/zakchat")
BUCKET = os.environ.get("ZAKCHAT_S3_BUCKET", "zakchat-media")
MC_IMAGE = os.environ.get("ZAKCHAT_MC_IMAGE", "minio/mc:RELEASE.2025-08-13T08-35-41Z")
NETWORK = os.environ.get("ZAKCHAT_DOCKER_NETWORK", "zakchat_private")

PNG = bytes.fromhex(
    "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489"
    "0000000d49444154789c6360000000020001e221bc330000000049454e44ae426082"
)
FILE_DATA = b"smoke-media-sec file payload\n"


def ssh(cmd, stdin=None):
    return subprocess.run(
        ["ssh", "-i", SSH_KEY, "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=no",
         SSH_HOST, cmd],
        input=stdin,
        capture_output=True,
    )


def seed_codes(emails):
    values = ",".join(
        f"('{e}','register','{CODE_HASH}', now() + interval '1 hour')" for e in emails
    )
    sql = (
        "BEGIN;\nINSERT INTO email_codes (email, purpose, code_hash, expires_at) VALUES "
        + values
        + ";\nCOMMIT;\n"
    )
    r = ssh(
        f"sudo -n docker exec -i {DB} psql -U postgres -d zakchat -v ON_ERROR_STOP=1",
        sql.encode(),
    )
    if r.returncode != 0:
        print(r.stdout.decode()[-1000:])
        print(r.stderr.decode()[-1000:])
        raise SystemExit("seed email_codes failed")
    print(f"SEEDED email_codes={len(emails)}", flush=True)


def object_key_from_url(upload_url):
    path = urllib.parse.urlparse(upload_url).path
    idx = path.find("/u/")
    expect(idx >= 0, "upload url must contain /u/ key prefix", upload_url)
    key = path[idx + 1:]
    expect(re.fullmatch(r"[A-Za-z0-9._/-]+", key) is not None, "unsafe object key", key)
    return key


def mc_object_exists(object_key):
    target = f"zc/{BUCKET}/{object_key}"
    expect(re.fullmatch(r"[A-Za-z0-9._/-]+", target) is not None, "unsafe mc target", target)
    r = ssh(
        f"sudo -n docker run --rm --log-driver=none --network {NETWORK} "
        f"--env-file {APP_DIR}/mc.env --entrypoint mc {MC_IMAGE} stat {target}"
    )
    return r.returncode == 0


def backdate_test_attachment(att_id):
    expect(
        re.fullmatch(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", att_id) is not None,
        "invalid test attachment id",
        att_id,
    )
    sql = f"UPDATE attachments SET created_at = now() - interval '2 days' WHERE id = '{att_id}';\n"
    r = ssh(
        f"sudo -n docker exec -i {DB} psql -U postgres -d zakchat -v ON_ERROR_STOP=1",
        sql.encode(),
    )
    expect(r.returncode == 0, "backdate test attachment failed", r.stderr.decode()[-300:])


def attachment_object_state(att_id):
    expect(
        re.fullmatch(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", att_id) is not None,
        "invalid test attachment id",
        att_id,
    )
    sql = f"SELECT status || '|' || object_key FROM attachments WHERE id = '{att_id}';\n"
    r = ssh(
        f"sudo -n docker exec -i {DB} psql -U postgres -d zakchat -t -A -v ON_ERROR_STOP=1",
        sql.encode(),
    )
    expect(r.returncode == 0, "query test attachment failed", r.stderr.decode()[-300:])
    lines = [line for line in r.stdout.decode().strip().splitlines() if line.strip()]
    expect(len(lines) >= 1 and "|" in lines[-1], "test attachment row missing", lines)
    status, key = lines[-1].split("|", 1)
    return status, key


def call(method, path, token=None, body=None, raw=False, headers=None, timeout=45):
    url = path if path.startswith("http") else BASE + path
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
            h = {k.lower(): v for k, v in r.headers.items()}
            if raw:
                return r.status, b, h
            return r.status, (json.loads(b) if b else None), h
    except urllib.error.HTTPError as e:
        b = e.read()
        h = {k.lower(): v for k, v in (e.headers.items() if e.headers else [])}
        if raw:
            return e.code, b, h
        try:
            return e.code, (json.loads(b) if b else None), h
        except Exception:
            return e.code, b.decode("utf-8", "replace"), h


def expect(cond, msg, extra=None):
    if not cond:
        print("FAIL:", msg, extra if extra is not None else "", flush=True)
        raise SystemExit(1)


def neutral(obj):
    text = obj if isinstance(obj, str) else json.dumps(obj, ensure_ascii=False)
    for bad in ("虚拟联系人", "虚拟角色", '"virtual"'):
        expect(bad not in text, f"non-neutral copy contains {bad}", text[:400])


def req_json(method, path, token, body, expected):
    s, b, _ = call(method, path, token, body)
    expect(s == expected, f"{method} {path} -> {expected}", (s, b))
    return b


def register(email, tag, cleanup):
    cleanup["emails"].append(email)
    s, b, _ = call(
        "POST",
        "/api/v1/auth/register",
        body={
            "email": email,
            "password": PASSWORD,
            "display_name": f"Smoke Media {tag}",
            "code": CODE,
            "device": {
                "device_id": f"smoke-media-{SUFFIX}-{tag}",
                "platform": "android",
                "name": "Smoke Media",
                "app_version": "0.1.9",
            },
        },
    )
    expect(s == 201, f"register {email}", (s, b))
    cleanup["user_ids"].append(b["user"]["id"])
    return b


def login(email, tag):
    s, b, _ = call(
        "POST",
        "/api/v1/auth/login",
        body={
            "identifier": email,
            "password": PASSWORD,
            "device": {
                "device_id": f"smoke-media-{SUFFIX}-{tag}",
                "platform": "android",
                "name": "Smoke Media",
                "app_version": "0.1.9",
            },
        },
    )
    expect(s == 200 and b.get("access_token"), "login", (s, b))
    return b["access_token"]


def create_upload(token, purpose, filename, mime, size_bytes, cleanup):
    s, b, _ = call(
        "POST",
        "/api/v1/media/uploads",
        token,
        {"purpose": purpose, "filename": filename, "mime_type": mime, "size_bytes": size_bytes},
    )
    expect(s == 201, "create upload", (s, b))
    cleanup["attachment_ids"].append(b["attachment_id"])
    return b


def put_bytes(upload_url, headers, data, content_type_override=None):
    hdrs = {h["name"]: h["value"] for h in headers}
    if content_type_override is not None:
        for key in list(hdrs):
            if key.lower() == "content-type":
                hdrs.pop(key)
        hdrs["Content-Type"] = content_type_override
    req = urllib.request.Request(upload_url, data=data, method="PUT", headers=hdrs)
    with urllib.request.urlopen(req, timeout=30) as r:
        expect(r.status in (200, 201, 204), "PUT storage", r.status)


def upload_ready(token, purpose, filename, data, mime, cleanup):
    up = create_upload(token, purpose, filename, mime, len(data), cleanup)
    put_bytes(up["upload_url"], up["headers"], data)
    comp = req_json(
        "POST", f"/api/v1/media/uploads/{up['attachment_id']}/complete", token, {}, 200
    )
    expect(comp["status"] == "ready" and comp.get("url"), "complete upload", comp)
    return comp


def send_message(token, conv, content_type, attachment_ids=None, content=None, mentions=None):
    body = {
        "client_msg_id": str(uuid.uuid4()),
        "content_type": content_type,
    }
    if attachment_ids is not None:
        body["attachment_ids"] = attachment_ids
    if content is not None:
        body["content"] = content
    if mentions is not None:
        body["mentions"] = mentions
    return req_json("POST", f"/api/v1/conversations/{conv}/messages", token, body, 201)


def raw_get(url, token=None, method="GET", if_none_match=None):
    headers = {}
    if if_none_match:
        headers["If-None-Match"] = if_none_match
    return call(method, url, token, raw=True, headers=headers)


def assert_revoked(att_id, url, tokens, etag=None):
    s, b, _ = raw_get(url)
    expect(s == 404, "revoked token GET must be 404", (s, b[:200]))
    try:
        j = json.loads(b)
        expect(j.get("error", {}).get("code") == "not_found", "revoked code not_found", j)
        neutral(j)
    except Exception:
        pass
    s, _, _ = raw_get(url, method="HEAD")
    expect(s == 404, "revoked token HEAD must be 404", s)
    s, _, _ = raw_get(f"/api/v1/media/{att_id}/content")
    expect(s == 404, "revoked anonymous must be 404", s)
    if etag:
        s, _, _ = raw_get(url, if_none_match=etag)
        expect(s == 404, "revoked ETag revalidation must be 404 (not 304)", s)
    for t in tokens:
        s, _, _ = raw_get(f"/api/v1/media/{att_id}/content", token=t)
        expect(s == 404, "revoked Bearer GET must be 404", s)
        s, _, _ = raw_get(f"/api/v1/media/{att_id}/content", token=t, method="HEAD")
        expect(s == 404, "revoked Bearer HEAD must be 404", s)
    s, _, _ = raw_get(f"/api/v1/media/{att_id}", token=tokens[0])
    expect(s == 404, "revoked metadata must be 404", s)


def etag_of(url, token=None):
    s, b, h = raw_get(url, token=token)
    expect(s == 200, "pre-revoke GET must be 200", s)
    expect("etag" in h, "etag header present", h)
    return h["etag"], b


def _run(cleanup):
    owner_email = f"smoke-media-owner-{SUFFIX}@gmail.com"
    other_email = f"smoke-media-other-{SUFFIX}@gmail.com"
    rl_email = f"smoke-media-ratelimit-{SUFFIX}@gmail.com"
    seed_codes([owner_email, other_email, rl_email])
    a = register(owner_email, "owner", cleanup)
    b = register(other_email, "other", cleanup)
    rl = register(rl_email, "rl", cleanup)
    ta, tb, trl = a["access_token"], b["access_token"], rl["access_token"]
    ida, idb = a["user"]["id"], b["user"]["id"]
    expect(login(owner_email, "owner"), "login returns token")

    # ---- A leg: friendship + direct conversation ----
    fr = req_json("POST", "/api/v1/friends/requests", ta, {"user_id": idb}, 201)
    req_json("POST", f"/api/v1/friends/requests/{fr['id']}/accept", tb, None, 200)
    s, conv_body, _ = call("POST", "/api/v1/conversations", ta, {"type": "direct", "peer_user_id": idb})
    expect(s in (200, 201) and conv_body.get("id"), "start direct", (s, conv_body))
    conv = conv_body["id"]
    cleanup["conversation_ids"].append(conv)

    # ---- A leg: upload image + file, send, peer reads ----
    img = upload_ready(ta, "chat_image", "smoke.png", PNG, "image/png", cleanup)
    img2 = req_json(
        "POST", f"/api/v1/media/uploads/{img['id']}/complete", ta, {}, 200
    )
    expect(img2["id"] == img["id"] and img2["url"] == img["url"], "repeat complete idempotent", img2)
    fdoc = upload_ready(ta, "chat_file", "smoke.txt", FILE_DATA, "text/plain", cleanup)

    img_msg = send_message(ta, conv, "image", [img["id"]])
    file_msg = send_message(ta, conv, "file", [fdoc["id"]])
    hist = req_json("GET", f"/api/v1/conversations/{conv}/messages", tb, None, 200)
    urls = {m["id"]: m.get("attachments", [{}])[0].get("url") for m in hist["items"]}
    expect(urls.get(img_msg["id"]) == img["url"], "peer sees image url", hist)
    expect(urls.get(file_msg["id"]) == fdoc["url"], "peer sees file url", hist)

    etag_img, body_img = etag_of(img["url"])
    expect(body_img == PNG, "peer token GET image bytes", len(body_img))
    s, bb, _ = raw_get(img["url"], token=tb)
    expect(s == 200 and bb == PNG, "peer Bearer GET image bytes", (s, len(bb)))
    s, _, _ = raw_get(img["url"], if_none_match=etag_img)
    expect(s == 304, "ETag 304 before recall", s)
    s, bb, _ = raw_get(fdoc["url"], token=tb)
    expect(s == 200 and bb == FILE_DATA, "peer Bearer GET file bytes", (s, len(bb)))

    # Recall image within 2 minutes -> all access revoked.
    recalled = req_json(
        "DELETE", f"/api/v1/conversations/{conv}/messages/{img_msg['id']}", ta, None, 200
    )
    expect(recalled.get("deleted") is True and recalled.get("delete_kind") == "recall",
           "image recalled", recalled)
    expect(recalled.get("attachments") == [], "tombstone hides attachments", recalled)
    assert_revoked(img["id"], img["url"], [tb, ta], etag_img)
    s, resend, _ = call(
        "POST",
        f"/api/v1/conversations/{conv}/messages",
        ta,
        {"client_msg_id": str(uuid.uuid4()), "content_type": "image", "attachment_ids": [img["id"]]},
    )
    expect(s == 422 and resend["error"]["code"] == "validation_error", "recalled attachment cannot be reused", (s, resend))
    neutral(resend)
    print("PASS A1 recall image: token/Bearer/anonymous/HEAD/ETag all 404; no reuse", flush=True)

    # Delete file message -> all access revoked.
    etag_file, _ = etag_of(fdoc["url"])
    deleted = req_json(
        "POST", f"/api/v1/conversations/{conv}/messages/{file_msg['id']}/delete", ta, None, 200
    )
    expect(deleted.get("deleted") is True and deleted.get("delete_kind") == "delete",
           "file message deleted", deleted)
    assert_revoked(fdoc["id"], fdoc["url"], [tb, ta], etag_file)
    print("PASS A2 delete file: token/Bearer/anonymous/HEAD/ETag all 404", flush=True)

    # ---- A leg: group owner/admin delete another member's media ----
    group = req_json("POST", "/api/v1/groups", ta, {"name": f"Smoke Media {SUFFIX}", "member_ids": [idb]}, 201)
    gid, gconv = group["id"], group["conversation_id"]
    cleanup["group_ids"].append(gid)
    cleanup["conversation_ids"].append(gconv)
    b_att = upload_ready(tb, "chat_image", "bob.png", PNG, "image/png", cleanup)
    b_msg = send_message(tb, gconv, "image", [b_att["id"]])
    expect(raw_get(b_att["url"], token=ta)[0] == 200, "owner reads group image", b_att)
    etag_b, _ = etag_of(b_att["url"])
    owner_del = req_json(
        "POST", f"/api/v1/conversations/{gconv}/messages/{b_msg['id']}/delete", ta, None, 200
    )
    expect(owner_del.get("deleted_by") == ida, "owner deleted other's message", owner_del)
    assert_revoked(b_att["id"], b_att["url"], [ta, tb], etag_b)
    req_json("PATCH", f"/api/v1/groups/{gid}/members/{idb}", ta, {"role": "admin"}, 200)
    a_att = upload_ready(ta, "chat_image", "alice.png", PNG, "image/png", cleanup)
    a_msg = send_message(ta, gconv, "image", [a_att["id"]])
    etag_a, _ = etag_of(a_att["url"])
    admin_del = req_json(
        "POST", f"/api/v1/conversations/{gconv}/messages/{a_msg['id']}/delete", tb, None, 200
    )
    expect(admin_del.get("deleted_by") == idb, "admin deleted other's message", admin_del)
    assert_revoked(a_att["id"], a_att["url"], [ta, tb], etag_a)
    print("PASS A3 group owner/admin delete -> media revoked", flush=True)

    # ---- A leg: complete validation ----
    miss = create_upload(ta, "chat_image", "missing.png", "image/png", 16, cleanup)
    s, body, _ = call("POST", f"/api/v1/media/uploads/{miss['attachment_id']}/complete", ta, {})
    expect(s == 422 and body["error"]["code"] == "validation_error"
           and body["error"]["details"]["field"] == "object", "missing object rejected", (s, body))
    neutral(body)
    expect(raw_get(f"/api/v1/media/{miss['attachment_id']}", token=ta)[0] == 404,
           "missing object marked deleted", miss)
    s, body2, _ = call("POST", f"/api/v1/media/uploads/{miss['attachment_id']}/complete", ta, {})
    expect(s == 409, "repeat complete after failure -> 409", (s, body2))
    neutral(body2)

    sz = create_upload(ta, "chat_image", "size.png", "image/png", 32, cleanup)
    put_bytes(sz["upload_url"], sz["headers"], b"short-10!!")
    s, body, _ = call("POST", f"/api/v1/media/uploads/{sz['attachment_id']}/complete", ta, {})
    expect(s == 422 and body["error"]["details"]["field"] == "size_bytes",
           "size mismatch rejected", (s, body))
    neutral(body)
    expect(raw_get(f"/api/v1/media/{sz['attachment_id']}", token=ta)[0] == 404,
           "size mismatch marked deleted", sz)

    mm = create_upload(ta, "chat_image", "mime.png", "image/png", len(PNG), cleanup)
    put_bytes(mm["upload_url"], mm["headers"], PNG, content_type_override="application/octet-stream")
    s, body, _ = call("POST", f"/api/v1/media/uploads/{mm['attachment_id']}/complete", ta, {})
    expect(s == 422 and body["error"]["details"]["field"] == "mime_type",
           "mime mismatch rejected", (s, body))
    neutral(body)
    expect(raw_get(f"/api/v1/media/{mm['attachment_id']}", token=ta)[0] == 404,
           "mime mismatch marked deleted", mm)

    for purpose, filename, mime in [
        ("chat_image", "x.svg", "image/svg+xml"),
        ("chat_file", "x.html", "text/html"),
        ("chat_file", "x.sh", "application/x-sh"),
        ("avatar", "x.pdf", "application/pdf"),
    ]:
        s, body, _ = call(
            "POST",
            "/api/v1/media/uploads",
            ta,
            {"purpose": purpose, "filename": filename, "mime_type": mime, "size_bytes": 16},
        )
        expect(s == 422 and body["error"]["details"]["field"] == "mime_type",
               f"black mime rejected {mime}", (s, body))
        neutral(body)

    s, body, _ = call(
        "POST",
        "/api/v1/media/uploads",
        ta,
        {"purpose": "chat_image", "filename": "big.png", "mime_type": "image/png",
         "size_bytes": 20 * 1024 * 1024 + 1},
    )
    expect(s == 413 and body["error"]["code"] == "payload_too_large",
           "oversized image rejected", (s, body))
    neutral(body)
    print("PASS A4 complete validation + MIME policy + size cap (neutral errors)", flush=True)

    # ---- A leg: rate limit 429 (separate user) ----
    for i in range(60):
        s, body, _ = call(
            "POST",
            "/api/v1/media/uploads",
            trl,
            {"purpose": "chat_image", "filename": f"rl{i}.png", "mime_type": "image/png",
             "size_bytes": 0},
        )
        expect(s == 422, f"rate-limit prefill {i} -> 422", (s, body))
    s, body, headers = call(
        "POST",
        "/api/v1/media/uploads",
        trl,
        {"purpose": "chat_image", "filename": "rl-over.png", "mime_type": "image/png",
         "size_bytes": 0},
    )
    expect(s == 429 and body["error"]["code"] == "rate_limited", "upload rate limit 429", (s, body))
    expect(int(headers.get("retry-after", "0")) >= 1, "Retry-After header", headers)
    expect(body["error"]["details"]["retry_after"] >= 1, "details.retry_after", body)
    neutral(body)
    print("PASS A5 upload rate limit -> 429 + Retry-After", flush=True)

    # ---- A leg: 9-image batch loading does not regress ----
    batch_ids, batch_payloads = [], []
    for i in range(9):
        payload = PNG + f"-batch-{i}".encode()
        up = upload_ready(ta, "chat_image", f"batch-{i}.png", payload, "image/png", cleanup)
        batch_ids.append(up["id"])
        batch_payloads.append(payload)
    batch_msg = send_message(ta, conv, "image", batch_ids)
    expect(len(batch_msg["attachments"]) == 9, "9 attachments in message", batch_msg)
    for i, att in enumerate(batch_msg["attachments"]):
        s, bb, h = raw_get(att["url"])
        expect(s == 200 and bb == batch_payloads[i], f"batch token load {i}", (s, len(bb)))
        s, bb, _ = raw_get(f"/api/v1/media/{batch_ids[i]}/content", token=tb)
        expect(s == 200 and bb == batch_payloads[i], f"batch Bearer load {i}", (s, len(bb)))
        if i == 0:
            s, _, _ = raw_get(att["url"], if_none_match=h["etag"])
            expect(s == 304, "batch ETag 304", s)
    print("PASS A6 9-image batch loading + ETag 304", flush=True)

    # ---- A leg: F1 post-complete overwrite cannot alter served content ----
    f1 = create_upload(ta, "chat_image", "toctou.png", "image/png", len(PNG), cleanup)
    put_bytes(f1["upload_url"], f1["headers"], PNG)
    f1_done = req_json(
        "POST", f"/api/v1/media/uploads/{f1['attachment_id']}/complete", ta, {}, 200
    )
    f1_url = f1_done["url"]
    f1_etag, f1_body = etag_of(f1_url)
    expect(f1_body == PNG, "F1 pre-overwrite bytes", len(f1_body))
    inflated = PNG + b"X" * 4096
    put_bytes(f1["upload_url"], f1["headers"], inflated)
    s, f1_after, f1_headers = raw_get(f1_url)
    expect(
        s == 200 and f1_after == PNG,
        "F1 stable URL must still serve original bytes after old presign overwrite",
        (s, len(f1_after)),
    )
    expect(
        int(f1_headers.get("content-length", "0")) == len(PNG),
        "F1 content-length must stay declared size",
        f1_headers,
    )
    s, f1_bearer, _ = raw_get(f1_url, token=tb)
    expect(s == 200 and f1_bearer == PNG, "F1 Bearer serves original bytes", (s, len(f1_bearer)))
    f1_msg = send_message(ta, conv, "image", [f1["attachment_id"]])
    req_json("DELETE", f"/api/v1/conversations/{conv}/messages/{f1_msg['id']}", ta, None, 200)
    assert_revoked(f1["attachment_id"], f1_url, [ta, tb], f1_etag)
    put_bytes(f1["upload_url"], f1["headers"], inflated)
    s, f1_revoked, _ = raw_get(f1_url)
    expect(s == 404, "F1 re-PUT via old presign after recall must stay 404", s)
    print("PASS A7 F1 post-complete presigned overwrite cannot change served content", flush=True)

    # ---- A leg: F2 expired pending completion deletes uploaded object ----
    f2 = create_upload(ta, "chat_image", "f2-expired.png", "image/png", len(PNG), cleanup)
    put_bytes(f2["upload_url"], f2["headers"], PNG)
    f2_key = object_key_from_url(f2["upload_url"])
    expect(mc_object_exists(f2_key), "F2 uploaded object exists before expiry", f2_key)
    backdate_test_attachment(f2["attachment_id"])
    s, f2_body, _ = call(
        "POST", f"/api/v1/media/uploads/{f2['attachment_id']}/complete", ta, {}
    )
    expect(
        s == 422
        and f2_body["error"]["code"] == "validation_error"
        and f2_body["error"]["details"]["field"] == "attachment_id",
        "F2 expired pending complete rejected",
        (s, f2_body),
    )
    neutral(f2_body)
    expect(not mc_object_exists(f2_key), "F2 expired upload object must be deleted", f2_key)
    print("PASS A8 F2 expired pending completion deletes uploaded object", flush=True)

    # ---- A leg: R2-1 concurrent complete idempotency (no lost final object) ----
    c1 = create_upload(ta, "chat_image", "race.png", "image/png", len(PNG), cleanup)
    put_bytes(c1["upload_url"], c1["headers"], PNG)
    c1_temp_key = object_key_from_url(c1["upload_url"])
    barrier = threading.Barrier(2)
    results = [None, None]

    def _complete_once(idx):
        barrier.wait(timeout=10)
        try:
            results[idx] = call(
                "POST",
                f"/api/v1/media/uploads/{c1['attachment_id']}/complete",
                ta,
                {},
            )
        except Exception as exc:  # pragma: no cover - surfaced by assertions below
            results[idx] = (0, {"exception": str(exc)}, {})

    threads = [threading.Thread(target=_complete_once, args=(i,)) for i in range(2)]
    for t in threads:
        t.start()
    for t in threads:
        t.join(timeout=30)
    for s, b, _ in results:
        expect(
            s == 200 and isinstance(b, dict) and b.get("status") == "ready" and b.get("url"),
            "R2-1 concurrent complete must return idempotent 200 ready view",
            (s, b),
        )
    expect(
        results[0][1]["url"] == results[1][1]["url"],
        "R2-1 both responses must expose the same stable URL",
        (results[0][1].get("url"), results[1][1].get("url")),
    )
    c1_url = results[0][1]["url"]
    s, c1_body, _ = raw_get(c1_url)
    expect(
        s == 200 and c1_body == PNG,
        "R2-1 stable URL must stay readable with original bytes",
        (s, len(c1_body)),
    )
    s, c1_bearer, _ = raw_get(c1_url, token=tb)
    expect(
        s == 200 and c1_bearer == PNG,
        "R2-1 Bearer stable URL must stay readable",
        (s, len(c1_bearer)),
    )
    c1_status, c1_final_key = attachment_object_state(c1["attachment_id"])
    expect(
        c1_status == "ready" and "/final/" in c1_final_key,
        "R2-1 attachment row must stay ready on its immutable final key",
        (c1_status, c1_final_key),
    )
    expect(mc_object_exists(c1_final_key), "R2-1 final object must exist", c1_final_key)
    expect(
        not mc_object_exists(c1_temp_key),
        "R2-1 temporary key must be deleted",
        c1_temp_key,
    )
    print(
        "PASS A9 R2-1 concurrent complete idempotent; ready row/final object/stable URL intact",
        flush=True,
    )

    # ---- B leg: virtual contact + impersonation (direct POV + group) ----
    vc = req_json(
        "POST",
        "/api/v1/virtual-contacts",
        ta,
        {
            "display_name": "Smoke Media VC",
            "persona": "测试人格：简洁直接。",
            "bio": "smoke media vc",
            "policy": {"auto_reply": False, "allow_tools": False},
        },
        201,
    )
    vc_id = vc["user"]["id"]
    cleanup["vc_ids"].append(vc_id)
    vfr = req_json("POST", "/api/v1/friends/requests", tb, {"user_id": vc_id}, 201)
    req_json(
        "POST",
        f"/api/v1/virtual-contacts/{vc_id}/friend-requests/{vfr['id']}/accept",
        ta,
        None,
        200,
    )
    s, pov_body, _ = call(
        "POST", "/api/v1/conversations", tb, {"type": "direct", "peer_user_id": vc_id}
    )
    expect(s in (200, 201) and pov_body.get("id"), "open POV conversation", (s, pov_body))
    pov = pov_body["id"]
    cleanup["conversation_ids"].append(pov)
    vgroup = req_json(
        "POST",
        "/api/v1/groups",
        ta,
        {"name": f"Smoke VC Group {SUFFIX}", "member_ids": [idb, vc_id]},
        201,
    )
    vgid, vgconv = vgroup["id"], vgroup["conversation_id"]
    cleanup["group_ids"].append(vgid)
    cleanup["conversation_ids"].append(vgconv)
    s, owner_view, _ = call("GET", f"/api/v1/conversations/{pov}", ta)
    expect(s == 403 and owner_view["error"]["code"] == "not_in_conversation",
           "POV owner is non-member", (s, owner_view))

    def impersonate(content_type, conv_id, att_id=None, content=None):
        body = {
            "client_msg_id": str(uuid.uuid4()),
            "conversation_id": conv_id,
            "content_type": content_type,
        }
        if att_id:
            body["attachment_ids"] = [att_id]
        if content is not None:
            body["content"] = content
        return call("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", ta, body)

    # POV image: read by member, recall by owner (non-member creator) -> revoked.
    pov_img_att = upload_ready(ta, "chat_image", "pov.png", PNG, "image/png", cleanup)
    s, imp, _ = impersonate("image", pov, pov_img_att["id"])
    expect(s == 201 and imp["source"] == "impersonation" and imp["sender_id"] == vc_id,
           "POV impersonated image", (s, imp))
    neutral(imp)
    s, bb, _ = raw_get(imp["attachments"][0]["url"])
    expect(s == 200 and bb == PNG, "POV member token read", (s, len(bb)))
    s, bb, _ = raw_get(f"/api/v1/media/{pov_img_att['id']}/content", token=tb)
    expect(s == 200 and bb == PNG, "POV member Bearer read", (s, len(bb)))
    hist = req_json("GET", f"/api/v1/conversations/{pov}/messages", tb, None, 200)
    neutral(hist)
    etag, _ = etag_of(imp["attachments"][0]["url"])
    rec = req_json("DELETE", f"/api/v1/conversations/{pov}/messages/{imp['id']}", ta, None, 200)
    expect(rec.get("deleted") is True and rec.get("delete_kind") == "recall",
           "owner recalls POV impersonation image", rec)
    assert_revoked(pov_img_att["id"], imp["attachments"][0]["url"], [ta, tb], etag)

    # POV file: member read, owner delete -> revoked.
    pov_file_att = upload_ready(ta, "chat_file", "pov.txt", FILE_DATA, "text/plain", cleanup)
    s, imp_f, _ = impersonate("file", pov, pov_file_att["id"])
    expect(s == 201 and imp_f["content_type"] == "file" and imp_f["sender_id"] == vc_id,
           "POV impersonated file", (s, imp_f))
    neutral(imp_f)
    s, bb, _ = raw_get(imp_f["attachments"][0]["url"])
    expect(s == 200 and bb == FILE_DATA, "POV member token read file", (s, len(bb)))
    etag, _ = etag_of(imp_f["attachments"][0]["url"])
    rec = req_json("POST", f"/api/v1/conversations/{pov}/messages/{imp_f['id']}/delete", ta, None, 200)
    expect(rec.get("deleted") is True and rec.get("delete_kind") == "delete",
           "owner deletes POV impersonation file", rec)
    assert_revoked(pov_file_att["id"], imp_f["attachments"][0]["url"], [ta, tb], etag)

    # Group image/file impersonation: member read, owner delete -> revoked.
    for kind, purpose, filename, data, mime in [
        ("image", "chat_image", "g.png", PNG, "image/png"),
        ("file", "chat_file", "g.txt", FILE_DATA, "text/plain"),
    ]:
        gatt = upload_ready(ta, purpose, filename, data, mime, cleanup)
        s, imp_g, _ = impersonate(kind, vgconv, gatt["id"])
        expect(s == 201 and imp_g["source"] == "impersonation"
               and imp_g["group_id"] == vgid and imp_g["sender_id"] == vc_id,
               f"group impersonated {kind}", (s, imp_g))
        neutral(imp_g)
        s, bb, _ = raw_get(imp_g["attachments"][0]["url"])
        expect(s == 200 and bb == data, f"group member token read {kind}", (s, len(bb)))
        s, bb, _ = raw_get(f"/api/v1/media/{gatt['id']}/content", token=tb)
        expect(s == 200 and bb == data, f"group member Bearer read {kind}", (s, len(bb)))
        etag, _ = etag_of(imp_g["attachments"][0]["url"])
        rec = req_json(
            "POST",
            f"/api/v1/conversations/{vgconv}/messages/{imp_g['id']}/delete",
            ta,
            None,
            200,
        )
        expect(rec.get("deleted") is True, f"owner deletes group impersonation {kind}", rec)
        assert_revoked(gatt["id"], imp_g["attachments"][0]["url"], [ta, tb], etag)
    print("PASS B1 impersonation image/file (POV+group): readable, recall/delete -> 404, neutral copy", flush=True)

    # OD-08 mute rule stays 0.1.8 behavior.
    mute = req_json(
        "PATCH",
        f"/api/v1/groups/{vgid}/members/{vc_id}",
        ta,
        {"muted_until": "2030-01-01T00:00:00Z"},
        200,
    )
    expect(mute.get("muted_until") == "2030-01-01T00:00:00Z", "contact muted", mute)
    s, err, _ = impersonate("text", vgconv, content="muted must fail")
    expect(s == 403 and err["error"]["code"] == "muted", "muted impersonation -> 403 muted", (s, err))
    neutral(err)
    unmute = req_json(
        "PATCH",
        f"/api/v1/groups/{vgid}/members/{vc_id}",
        ta,
        {"muted_until": None},
        200,
    )
    expect(unmute.get("muted_until") is None, "null lifts mute", unmute)
    s, imp_text, _ = impersonate("text", vgconv, content="unmuted text")
    expect(s == 201 and imp_text["source"] == "impersonation", "unmuted impersonation", (s, imp_text))
    neutral(imp_text)
    print("PASS B2 0.1.8 mute/unmute rule preserved + neutral copy", flush=True)


def main():
    if not BASE:
        print("FAIL: API_BASE must be set explicitly", flush=True)
        sys.exit(2)
    cleanup = {
        "suffix": SUFFIX,
        "emails": [],
        "user_ids": [],
        "group_ids": [],
        "conversation_ids": [],
        "attachment_ids": [],
        "vc_ids": [],
    }
    ok = False
    try:
        _run(cleanup)
        ok = True
    except SystemExit as exc:
        if exc.code not in (0, None):
            raise
    finally:
        print("TEST_IDS " + json.dumps(cleanup), flush=True)
        print("SMOKE_PROD_MEDIA_OK" if ok else "SMOKE_PROD_MEDIA_FAILED", flush=True)


if __name__ == "__main__":
    main()
