#!/usr/bin/env python3
"""Production smoke for 0.1.10: AI suggestion canvas contract (degrade/validation)
+ persona distillation failure classification (`network_error` / `error_message` /
provider+model persisted) + optional mock-BYOK success path (no real key).

Never uses the owner's key or a paid model. It registers a throwaway user
(email code seeded over SSH into `email_codes` with a throwaway code, removed
in finally), configures an unreachable custom base_url for the failure path,
and (when SMOKE_MOCK_LLM_BASE is set) a temporary mock endpoint for a real
distillation success through the worker's egress network.

Run from a workstation with SSH access to production:

  API_BASE=https://82.156.99.214 python3 scripts/smoke_prod_010.py
  # optional mock success path:
  API_BASE=https://82.156.99.214 SMOKE_MOCK_LLM_BASE=http://172.25.0.1:18099/v1 \
    python3 scripts/smoke_prod_010.py

Requires an explicit API_BASE. Always prints TEST_IDS json (also on failure)
and cleans up its own DB rows/email codes before exiting.
"""
import hashlib
import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request
import uuid
from pathlib import Path

BASE = (os.environ.get("API_BASE") or "").rstrip("/")
SUFFIX = os.environ.get("SMOKE_SUFFIX") or uuid.uuid4().hex[:10]
PASSWORD = f"Smoke010-{uuid.uuid4().hex[:14]}!"
CODE = "123456"
MOCK_BASE = (os.environ.get("SMOKE_MOCK_LLM_BASE") or "").rstrip("/")
SSH_HOST = os.environ.get("ZAKCHAT_SSH_HOST", "ubuntu@82.156.99.214")
SSH_KEY = os.environ.get("ZAKCHAT_SSH_KEY", str(Path.home() / ".ssh/usaco-cert"))
DB = os.environ.get("ZAKCHAT_DB_CONTAINER", "zakchat-db-1")
UUID_RE = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")


def call(method, path, token=None, body=None, timeout=45):
    url = BASE + path if path.startswith("/") else path
    hdrs = {}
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
            return r.status, (json.loads(b) if b else None)
    except urllib.error.HTTPError as e:
        b = e.read()
        try:
            return e.code, (json.loads(b) if b else None)
        except Exception:
            return e.code, b.decode("utf-8", "replace")


def expect(cond, msg, extra=None):
    if not cond:
        print("FAIL:", msg, extra if extra is not None else "", flush=True)
        raise SystemExit(1)


def req_json(method, path, token, body, expected):
    s, b = call(method, path, token, body)
    expect(s == expected, f"{method} {path} -> {expected}", (s, b))
    return b


def ssh_psql(sql, tuples_only=False):
    cmd = [
        "ssh", "-i", SSH_KEY, "-o", "StrictHostKeyChecking=no", "-o", "ConnectTimeout=15",
        SSH_HOST,
        f"sudo docker exec -i {DB} psql -U postgres -d zakchat -v ON_ERROR_STOP=1 "
        + ("-At " if tuples_only else "")
        + "-q",
    ]
    r = subprocess.run(cmd, input=sql.encode(), capture_output=True)
    if r.returncode != 0:
        print(r.stderr.decode()[-2000:], flush=True)
        raise SystemExit(f"psql failed: {r.returncode}")
    return r.stdout.decode()


def q_uuid(x):
    if not UUID_RE.match(x):
        raise SystemExit(f"invalid uuid: {x}")
    return f"'{x}'"


def seed_email_code(email):
    code_hash = hashlib.sha256(CODE.encode()).hexdigest()
    sql = (
        "BEGIN;\n"
        f"DELETE FROM email_codes WHERE email = '{email}';\n"
        "INSERT INTO email_codes (email, purpose, code_hash, expires_at) "
        f"VALUES ('{email}', 'register', '{code_hash}', now() + interval '10 minutes');\n"
        "COMMIT;\n"
    )
    ssh_psql(sql)


def cleanup(ids):
    users = [u for u in [ids.get("user_id"), ids.get("vc_id")] if u]
    convs = [c for c in [ids.get("conv_id")] if c]
    for x in users + convs:
        q_uuid(x)
    us = ",".join(q_uuid(x) for x in users) or "NULL"
    cs = ",".join(q_uuid(x) for x in convs) or "NULL"
    email = ids.get("email", "")
    stmts = [
        f"DELETE FROM vc_triggers WHERE contact_id IN ({us}) OR sender_id IN ({us})"
        + (f" OR trigger_message_id IN (SELECT id FROM messages WHERE conversation_id IN ({cs}));" if convs else ";"),
        f"DELETE FROM vc_run_events WHERE run_id IN (SELECT id FROM vc_runs WHERE contact_id IN ({us}) OR conversation_id IN ({cs}));",
        f"DELETE FROM sandbox_logs WHERE contact_id IN ({us});",
        f"DELETE FROM sandbox_sessions WHERE contact_id IN ({us});",
        f"DELETE FROM vc_runs WHERE contact_id IN ({us}) OR conversation_id IN ({cs});",
        f"DELETE FROM vc_audit_logs WHERE contact_id IN ({us}) OR actor_id IN ({us});",
        f"DELETE FROM vc_persona_distill_jobs WHERE contact_id IN ({us}) OR owner_id IN ({us});",
        f"DELETE FROM persona_distillations WHERE contact_id IN ({us});",
        f"DELETE FROM memories WHERE contact_id IN ({us}) OR created_by IN ({us});",
        f"DELETE FROM virtual_contact_policies WHERE contact_id IN ({us}) OR friend_user_id IN ({us});",
        f"DELETE FROM virtual_contacts WHERE user_id IN ({us});",
        f"UPDATE messages SET reply_to_message_id = NULL WHERE conversation_id IN ({cs});",
        f"DELETE FROM message_attachments WHERE message_id IN (SELECT id FROM messages WHERE conversation_id IN ({cs}));",
        f"DELETE FROM messages WHERE conversation_id IN ({cs}) OR sender_id IN ({us}) OR actor_id IN ({us});",
        f"DELETE FROM conversation_members WHERE conversation_id IN ({cs}) OR user_id IN ({us});",
        f"UPDATE conversations SET last_message_id = NULL WHERE id IN ({cs});",
        f"DELETE FROM conversations WHERE id IN ({cs});",
        f"DELETE FROM friendships WHERE requester_id IN ({us}) OR addressee_id IN ({us});",
        f"DELETE FROM attachments WHERE uploader_id IN ({us});",
        f"DELETE FROM user_ai_settings WHERE user_id IN ({us});",
        f"DELETE FROM users WHERE id IN ({us});",
    ]
    if email:
        if not re.match(r"^smoke010-[a-z0-9]+@gmail\.com$", email):
            raise SystemExit(f"invalid smoke email: {email}")
        stmts.append(f"DELETE FROM email_codes WHERE email = '{email}';")
    sql = "BEGIN;\n" + "\n".join(stmts) + "\nCOMMIT;\n"
    ssh_psql(sql)
    verify = (
        f"SELECT 'users='||count(*) FROM users WHERE id IN ({us});"
        f"SELECT 'convs='||count(*) FROM conversations WHERE id IN ({cs});"
        f"SELECT 'distills='||count(*) FROM persona_distillations WHERE contact_id IN ({us});"
    )
    out = ssh_psql(verify, tuples_only=True).strip()
    bad = [line for line in out.splitlines() if line and not line.endswith("=0")]
    if bad:
        raise SystemExit(f"residual rows remain: {bad}")
    print("CLEANUP_OK", out.replace("\n", " "), flush=True)


def poll_distillation(token, vc_id, distill_id, want_status, timeout=25):
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        s, body = call(
            "GET", f"/api/v1/virtual-contacts/{vc_id}/persona/distillations/{distill_id}", token
        )
        expect(s == 200, "poll distillation 200", (s, body))
        last = body
        if body.get("status") == want_status:
            return body
        if body.get("status") in ("failed", "succeeded"):
            return body
        time.sleep(0.5)
    return last


cleanup_ids = {"ids": {}}


def _run():
    email = f"smoke010-{SUFFIX}@gmail.com"
    ids = {"suffix": SUFFIX, "email": email}
    cleanup_ids["ids"] = ids
    # 0) public health
    s, health = call("GET", "/healthz")
    expect(s == 200 and isinstance(health, dict), "GET /healthz 200", (s, health))
    # 1) register throwaway user (code seeded over SSH)
    seed_email_code(email)
    s, reg = call("POST", "/api/v1/auth/register", body={
        "email": email, "password": PASSWORD, "display_name": "Smoke010 User",
        "code": CODE,
        "device": {"device_id": f"smoke010-{SUFFIX}", "platform": "android",
                   "name": "Smoke 010", "app_version": "0.1.10"},
    })
    expect(s == 201, "register throwaway user", (s, reg))
    token = reg["access_token"]
    ids["user_id"] = reg["user"]["id"]

    # 2) AI suggestions canvas contract (no key -> explicit degrade, no fabricated cards)
    no_key = req_json("POST", "/api/v1/ai/suggestions", token, {}, 200)
    expect(no_key.get("status") == "ai_not_configured" and no_key.get("degraded") is True,
           "no-key suggestions degrade", no_key)
    expect(no_key.get("cards") == [] and no_key.get("items") == [], "no fabricated cards", no_key)
    expect(no_key.get("error_code") == "ai_not_configured", "no-key error_code", no_key)
    s, bad_mode = call("POST", "/api/v1/ai/suggestions", token, {"mode": "wat"})
    expect(s == 422 and bad_mode["error"]["code"] == "validation_error"
           and bad_mode["error"]["details"]["field"] == "mode", "bad mode 422", (s, bad_mode))
    s, bad_id = call("POST", "/api/v1/ai/suggestions", token,
                     {"mode": "replace", "replace_card_id": "Bad ID!"})
    expect(s == 422 and bad_id["error"]["code"] == "validation_error"
           and bad_id["error"]["details"]["field"] == "replace_card_id",
           "bad replace_card_id 422", (s, bad_id))
    print("PASS suggestions degrade/validation contract", flush=True)

    # 3) Unreachable custom BYOK -> explicit network_error (connection refused) in API process
    fake_key = f"sk-smoke010-fake-{SUFFIX}"
    req_json("PUT", "/api/v1/me/ai-config", token, {
        "provider": "custom", "base_url": "http://127.0.0.1:1/v1",
        "model": "smoke-no-model", "api_key": fake_key,
    }, 200)
    failed = req_json("POST", "/api/v1/ai/suggestions", token, {"mode": "refresh"}, 200)
    expect(failed.get("status") == "ai_error" and failed.get("degraded") is True,
           "unreachable BYOK degrades to ai_error", failed)
    expect(failed.get("error_code") == "network_error", "suggestions error_code network_error", failed)
    expect(failed.get("cards") == [] and failed.get("items") == [], "degrade has empty cards/items", failed)
    msg = failed.get("message") or ""
    expect("network_error" in msg and "连接失败" in msg, "network_error message is specific", msg)
    expect(fake_key not in json.dumps(failed), "no key leak in suggestions degrade", failed)
    print("PASS unreachable BYOK -> network_error with specific message", flush=True)

    # 4) Virtual contact + 3 impersonation samples + manual distillation through worker
    vc = req_json("POST", "/api/v1/virtual-contacts", token, {
        "display_name": "Smoke010 VC", "persona": "测试人格：简洁直接。", "bio": "smoke010 vc",
        "policy": {"auto_reply": False, "allow_tools": False},
    }, 201)
    vc_id = vc["user"]["id"]
    ids["vc_id"] = vc_id
    s, conv = call("POST", "/api/v1/conversations", token, {
        "type": "direct", "peer_user_id": vc_id,
    })
    expect(s in (200, 201) and conv.get("id"), "open direct conversation with VC", (s, conv))
    conv_id = conv["id"]
    ids["conv_id"] = conv_id
    for text in ["smoke010 sample one", "smoke010 sample two", "smoke010 sample three"]:
        req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/impersonate", token, {
            "client_msg_id": str(uuid.uuid4()), "conversation_id": conv_id,
            "content_type": "text", "content": text,
        }, 201)
    task = req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/persona/distillations", token,
                    {"mode": "preview"}, 202)
    done = poll_distillation(token, vc_id, task["id"], "failed")
    expect(done.get("status") == "failed", "worker processes distillation -> failed", done)
    expect(done.get("error_code") == "network_error", "distillation error_code network_error", done)
    emsg = done.get("error_message") or ""
    expect("network_error" in emsg, "distillation error_message mapped", done)
    expect(done.get("provider") == "custom" and done.get("model") == "smoke-no-model",
           "failed distillation persists provider/model", done)
    expect(done.get("attempt_count") == 1 and done.get("persona") is None,
           "failed distillation has no persona / 1 attempt", done)
    expect(fake_key not in json.dumps(done), "no key leak in distillation", done)
    print("PASS distillation worker failure taxonomy + error_message + provider/model", flush=True)

    # 5) Optional: mock BYOK on the worker's egress network -> real success path
    if MOCK_BASE:
        req_json("PUT", "/api/v1/me/ai-config", token, {
            "provider": "custom", "base_url": MOCK_BASE,
            "model": "smoke-mock-model", "api_key": f"sk-smoke010-mock-{SUFFIX}",
        }, 200)
        task2 = req_json("POST", f"/api/v1/virtual-contacts/{vc_id}/persona/distillations", token,
                         {"mode": "preview", "force": True}, 202)
        done2 = poll_distillation(token, vc_id, task2["id"], "succeeded")
        expect(done2.get("status") == "succeeded", "mock BYOK distillation succeeds", done2)
        expect(done2.get("error_code") is None and done2.get("error_message") is None,
               "succeeded distillation clears error fields", done2)
        persona = done2.get("persona") or {}
        expect(persona.get("summary") == "smoke010 mock persona",
               "distilled persona summary from mock", persona)
        expect(done2.get("provider") == "custom" and done2.get("model") == "smoke-mock-model",
               "succeeded distillation provider/model", done2)
        print("PASS mock BYOK distillation success through worker egress", flush=True)


def main():
    if not BASE:
        print("FAIL: API_BASE must be set explicitly, e.g. API_BASE=https://82.156.99.214", flush=True)
        sys.exit(2)
    ok = False
    try:
        _run()
        ok = True
    except SystemExit as exc:
        if exc.code not in (0, None):
            raise
    finally:
        print("TEST_IDS " + json.dumps(cleanup_ids["ids"]), flush=True)
        try:
            if cleanup_ids["ids"].get("user_id"):
                cleanup(cleanup_ids["ids"])
        except SystemExit as exc:
            print("CLEANUP_FAILED", exc, flush=True)
            ok = False
        print("SMOKE_PROD_010_OK" if ok else "SMOKE_PROD_010_FAILED", flush=True)
    if not ok:
        sys.exit(1)


if __name__ == "__main__":
    main()
