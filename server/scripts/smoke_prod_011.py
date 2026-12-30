#!/usr/bin/env python3
"""Production smoke for 0.1.11: `auto_distill` virtual-contact policy switch.

Verifies (never uses the owner key or a paid model):
- default policy has `auto_distill=false` and is owner-only (non-owner 403);
- with auto_distill=false, impersonation messages still write memories but
  create no `vc_persona_distill_jobs` row and no auto distillation;
- manual `POST .../persona/distillations` always works (worker processes it;
  without BYOK it fails explicitly `ai_not_configured`, no fake persona);
- after PUT default policy `auto_distill=true`, a new impersonation creates a
  debounced auto job and the worker produces a `trigger_source=auto` row;
- turning the switch off cancels a pending debounced auto job;
- cleanup leaves zero throwaway rows.

Run from a workstation with SSH access to production:

  API_BASE=https://82.156.99.214 python3 scripts/smoke_prod_011.py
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
PASSWORD = f"Smoke011-{uuid.uuid4().hex[:14]}!"
CODE = "123456"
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
    users = [u for u in [ids.get("user_id"), ids.get("other_user_id"), ids.get("vc_id")] if u]
    convs = [c for c in [ids.get("conv_id")] if c]
    for x in users + convs:
        q_uuid(x)
    us = ",".join(q_uuid(x) for x in users) or "NULL"
    cs = ",".join(q_uuid(x) for x in convs) or "NULL"
    emails = ids.get("emails") or []
    for e in emails:
        if not re.match(r"^smoke011-(owner|other)-[a-z0-9]+@gmail\.com$", e):
            raise SystemExit(f"invalid smoke email: {e}")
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
    if emails:
        in_list = ",".join(f"'{e}'" for e in emails)
        stmts.append(f"DELETE FROM email_codes WHERE email IN ({in_list});")
    sql = "BEGIN;\n" + "\n".join(stmts) + "\nCOMMIT;\n"
    ssh_psql(sql)
    verify = (
        f"SELECT 'users='||count(*) FROM users WHERE id IN ({us});"
        f"SELECT 'convs='||count(*) FROM conversations WHERE id IN ({cs});"
        f"SELECT 'distills='||count(*) FROM persona_distillations WHERE contact_id IN ({us});"
        f"SELECT 'jobs='||count(*) FROM vc_persona_distill_jobs WHERE contact_id IN ({us});"
    )
    out = ssh_psql(verify, tuples_only=True).strip()
    bad = [line for line in out.splitlines() if line and not line.endswith("=0")]
    if bad:
        raise SystemExit(f"residual rows remain: {bad}")
    print("CLEANUP_OK", out.replace("\n", " "), flush=True)


def db_counts(vc_id):
    q = q_uuid(vc_id)
    out = ssh_psql(
        f"SELECT (SELECT count(*) FROM vc_persona_distill_jobs WHERE contact_id={q})"
        f"||','||(SELECT count(*) FROM persona_distillations WHERE contact_id={q});",
        tuples_only=True,
    ).strip()
    jobs, distills = out.split(",")
    return int(jobs), int(distills)


def poll_distillations(token, vc_id, predicate, timeout=35):
    deadline = time.time() + timeout
    last = []
    while time.time() < deadline:
        s, body = call("GET", f"/api/v1/virtual-contacts/{vc_id}/persona/distillations", token)
        expect(s == 200, "list distillations 200", (s, body))
        last = body.get("items") or []
        if predicate(last):
            return last
        time.sleep(0.5)
    return last


def poll_distillation_status(token, vc_id, distill_id, timeout=20):
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        s, body = call("GET", f"/api/v1/virtual-contacts/{vc_id}/persona/distillations/{distill_id}", token)
        expect(s == 200, "get distillation 200", (s, body))
        last = body
        if body.get("status") in ("failed", "succeeded"):
            return body
        time.sleep(0.5)
    return last


cleanup_ids = {"ids": {}}


def _run():
    ids = cleanup_ids["ids"]
    owner_email = f"smoke011-owner-{SUFFIX}@gmail.com"
    other_email = f"smoke011-other-{SUFFIX}@gmail.com"
    ids["emails"] = [owner_email, other_email]

    s, health = call("GET", "/healthz")
    expect(s == 200 and isinstance(health, dict), "GET /healthz 200", (s, health))

    seed_email_code(owner_email)
    seed_email_code(other_email)
    users = []
    for email, name in ((owner_email, "Smoke011 Owner"), (other_email, "Smoke011 Other")):
        s, reg = call("POST", "/api/v1/auth/register", body={
            "email": email, "password": PASSWORD, "display_name": name, "code": CODE,
            "device": {"device_id": f"smoke011-{SUFFIX}-{name[-5:]}", "platform": "android",
                       "name": "Smoke 011", "app_version": "0.1.11"},
        })
        expect(s == 201, f"register {email}", (s, reg))
        users.append(reg)
    owner, other = users
    token = owner["access_token"]
    ids["user_id"] = owner["user"]["id"]
    ids["other_user_id"] = other["user"]["id"]

    vc = req_json("POST", "/api/v1/virtual-contacts", token, {
        "display_name": "Smoke011 VC", "persona": "测试人格：简洁直接。", "bio": "smoke011 vc",
        "policy": {"auto_reply": False, "allow_tools": False},
    }, 201)
    vc_id = vc["user"]["id"]
    ids["vc_id"] = vc_id
    base = f"/api/v1/virtual-contacts/{vc_id}"

    # 1) Default auto_distill=false; owner-only access.
    policies = req_json("GET", f"{base}/policies", token, None, 200)
    expect(policies["default"]["auto_distill"] is False, "default auto_distill=false", policies)
    expect(policies["default"]["auto_reply"] is False, "explicit policy applied", policies)
    s, forbidden = call("GET", f"{base}/policies", other["access_token"])
    expect(s == 403 and forbidden["error"]["code"] == "not_virtual_owner", "non-owner GET policies 403", (s, forbidden))
    s, forbidden = call("PUT", f"{base}/policies/default", other["access_token"], {
        "auto_reply": True, "allow_tools": True, "auto_accept_friends": False, "auto_distill": True,
    })
    expect(s == 403 and forbidden["error"]["code"] == "not_virtual_owner", "non-owner PUT policy 403", (s, forbidden))
    print("PASS policy default auto_distill=false + owner-only", flush=True)

    # 2) auto_distill=false: memories written, no auto job, manual still works.
    s, conv = call("POST", "/api/v1/conversations", token, {"type": "direct", "peer_user_id": vc_id})
    expect(s in (200, 201) and conv.get("id"), "open direct conversation", (s, conv))
    conv_id = conv["id"]
    ids["conv_id"] = conv_id
    for text in ["smoke011 sample one", "smoke011 sample two", "smoke011 sample three"]:
        req_json("POST", f"{base}/impersonate", token, {
            "client_msg_id": str(uuid.uuid4()), "conversation_id": conv_id,
            "content_type": "text", "content": text,
        }, 201)
    memories = req_json("GET", f"{base}/memories?source=impersonation", token, None, 200)
    expect(len(memories.get("items") or []) >= 3, "impersonation memories still written", memories)
    jobs, distills = db_counts(vc_id)
    expect(jobs == 0 and distills == 0, "auto_distill=false: no job / no distillation", (jobs, distills))

    manual = req_json("POST", f"{base}/persona/distillations", token, {"mode": "preview"}, 202)
    manual_done = poll_distillation_status(token, vc_id, manual["id"])
    expect(manual_done.get("trigger_source") == "manual", "manual trigger source", manual_done)
    expect(manual_done.get("status") == "failed" and manual_done.get("error_code") == "ai_not_configured",
           "manual distillation processed (no BYOK -> explicit ai_not_configured)", manual_done)
    expect(bool(manual_done.get("error_message")), "manual failure has error_message", manual_done)
    print("PASS auto_distill=false: memories kept, no auto job, manual still works", flush=True)

    # 3) Turn on: PUT default policy auto_distill=true; new message schedules auto job.
    enabled = req_json("PUT", f"{base}/policies/default", token, {
        "auto_reply": False, "allow_tools": False, "auto_accept_friends": False, "auto_distill": True,
    }, 200)
    expect(enabled["default"]["auto_distill"] is True, "PUT policies enables auto_distill", enabled)
    reread = req_json("GET", f"{base}/policies", token, None, 200)
    expect(reread["default"]["auto_distill"] is True, "GET reflects auto_distill=true", reread)

    req_json("POST", f"{base}/impersonate", token, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": conv_id,
        "content_type": "text", "content": "smoke011 sample four",
    }, 201)
    jobs, _ = db_counts(vc_id)
    expect(jobs == 1, "auto_distill=true enqueues one debounced job", jobs)
    items = poll_distillations(
        token, vc_id, lambda rows: any(r.get("trigger_source") == "auto" for r in rows), timeout=40
    )
    auto_items = [r for r in items if r.get("trigger_source") == "auto"]
    expect(len(auto_items) == 1, "worker creates one auto distillation", items)
    expect(auto_items[0].get("status") == "failed" and auto_items[0].get("error_code") == "ai_not_configured",
           "auto distillation processed (no BYOK -> explicit ai_not_configured)", auto_items[0])
    expect(auto_items[0].get("mode") == "apply", "auto distillation mode=apply", auto_items[0])
    print("PASS auto_distill=true: debounced auto job + worker auto distillation", flush=True)

    # 4) Turn off cancels a pending debounced auto job.
    before_jobs, before_distills = db_counts(vc_id)
    req_json("POST", f"{base}/impersonate", token, {
        "client_msg_id": str(uuid.uuid4()), "conversation_id": conv_id,
        "content_type": "text", "content": "smoke011 sample five",
    }, 201)
    jobs, _ = db_counts(vc_id)
    expect(jobs == 1, "new message while enabled queues a pending job", jobs)
    disabled = req_json("PUT", f"{base}/policies/default", token, {
        "auto_reply": False, "allow_tools": False, "auto_accept_friends": False, "auto_distill": False,
    }, 200)
    expect(disabled["default"]["auto_distill"] is False, "PUT policies disables auto_distill", disabled)
    jobs, distills = db_counts(vc_id)
    expect(jobs == 0, "turning auto_distill off cancels pending job", jobs)
    expect(distills == before_distills, "no extra auto distillation after disable", (before_distills, distills))
    print("PASS auto_distill=false again: pending debounced job cancelled", flush=True)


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
        print("SMOKE_PROD_011_OK" if ok else "SMOKE_PROD_011_FAILED", flush=True)
    if not ok:
        sys.exit(1)


if __name__ == "__main__":
    main()
