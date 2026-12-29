#!/usr/bin/env python3
"""Clean up throwaway data created by smoke_prod_018.py (DB rows + MinIO objects).

Usage (from a workstation with SSH access to the production host):

  SMOKE_SUFFIX=<hex> API_BASE=https://82.156.99.214 python3 scripts/smoke_prod_018.py | tee /tmp/smoke018.out
  python3 scripts/cleanup_prod_018.py /tmp/smoke018.out

Reads the `TEST_IDS {...}` line from the smoke output (or a JSON file),
validates ids/emails, runs a single transaction against the production
`zakchat` DB container over SSH, removes the smoke users' MinIO prefixes with
`minio/mc`, and prints remaining-row counts (expected all 0).

Environment overrides: ZAKCHAT_SSH_HOST (ubuntu@82.156.99.214),
ZAKCHAT_SSH_KEY (~/.ssh/usaco-cert), ZAKCHAT_DB_CONTAINER (zakchat-db-1),
ZAKCHAT_APP_DIR (/opt/zakchat), ZAKCHAT_S3_BUCKET (zakchat-media),
ZAKCHAT_MC_IMAGE (minio/mc:RELEASE.2025-08-13T08-35-41Z),
ZAKCHAT_DOCKER_NETWORK (zakchat_private).
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from typing import List, Optional

UUID_RE = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
EMAIL_RE = re.compile(r"^smoke018-(owner|other)-[a-z0-9]+@gmail\.com$")
HOST = os.environ.get("ZAKCHAT_SSH_HOST", "ubuntu@82.156.99.214")
KEY = os.environ.get("ZAKCHAT_SSH_KEY", str(Path.home() / ".ssh/usaco-cert"))
DB = os.environ.get("ZAKCHAT_DB_CONTAINER", "zakchat-db-1")
APP_DIR = os.environ.get("ZAKCHAT_APP_DIR", "/opt/zakchat")
BUCKET = os.environ.get("ZAKCHAT_S3_BUCKET", "zakchat-media")
MC_IMAGE = os.environ.get("ZAKCHAT_MC_IMAGE", "minio/mc:RELEASE.2025-08-13T08-35-41Z")
NETWORK = os.environ.get("ZAKCHAT_DOCKER_NETWORK", "zakchat_private")


def ssh(cmd: str, stdin: Optional[bytes] = None) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["ssh", "-i", KEY, "-o", "StrictHostKeyChecking=no", HOST, cmd],
        input=stdin,
        capture_output=True,
    )


def q(v: str) -> str:
    if not UUID_RE.match(v):
        raise SystemExit(f"invalid uuid: {v}")
    return f"'{v}'"


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("usage: cleanup_prod_018.py <smoke-output-or-ids.json>")
    raw = Path(sys.argv[1]).read_text()
    data = None
    try:
        data = json.loads(raw)
    except Exception:
        m = re.search(r"TEST_IDS (\{.*\})", raw)
        if m:
            data = json.loads(m.group(1))
    if not isinstance(data, dict):
        raise SystemExit("TEST_IDS json not found")
    emails = data.get("emails") or []
    for e in emails:
        if not EMAIL_RE.match(e):
            raise SystemExit(f"invalid smoke email: {e}")
    user_ids = data.get("user_ids") or []
    vc_ids = data.get("vc_ids") or []
    groups = data.get("group_ids") or []
    convs = data.get("conversation_ids") or []
    atts = data.get("attachment_ids") or []
    all_users = user_ids + vc_ids
    for x in all_users + groups + convs + atts:
        q(x)
    us = ",".join(q(x) for x in all_users)
    cs = ",".join(q(x) for x in convs)
    gs = ",".join(q(x) for x in groups)
    ats = ",".join(q(x) for x in atts)
    emails_sql = ",".join(f"'{e}'" for e in emails)
    stmts: List[str] = []
    if cs:
        stmts += [
            f"DELETE FROM vc_triggers WHERE contact_id IN ({us}) OR sender_id IN ({us}) OR trigger_message_id IN (SELECT id FROM messages WHERE conversation_id IN ({cs}));",
            f"DELETE FROM vc_run_events WHERE run_id IN (SELECT id FROM vc_runs WHERE contact_id IN ({us}) OR conversation_id IN ({cs}));",
        ]
    else:
        stmts += [
            f"DELETE FROM vc_triggers WHERE contact_id IN ({us}) OR sender_id IN ({us});",
            f"DELETE FROM vc_run_events WHERE run_id IN (SELECT id FROM vc_runs WHERE contact_id IN ({us}));",
        ]
    stmts += [
        f"DELETE FROM sandbox_logs WHERE contact_id IN ({us});",
        f"DELETE FROM sandbox_sessions WHERE contact_id IN ({us});",
        f"DELETE FROM vc_runs WHERE contact_id IN ({us})"
        + (f" OR conversation_id IN ({cs});" if cs else ";"),
        f"DELETE FROM vc_audit_logs WHERE contact_id IN ({us}) OR actor_id IN ({us});",
        f"DELETE FROM vc_persona_distill_jobs WHERE contact_id IN ({us}) OR owner_id IN ({us});",
        f"DELETE FROM persona_distillations WHERE contact_id IN ({us});",
        f"DELETE FROM memories WHERE contact_id IN ({us}) OR created_by IN ({us});",
        f"DELETE FROM virtual_contact_policies WHERE contact_id IN ({us}) OR friend_user_id IN ({us});",
        f"DELETE FROM virtual_contacts WHERE user_id IN ({us});",
    ]
    if cs:
        stmts += [
            f"UPDATE messages SET reply_to_message_id = NULL WHERE conversation_id IN ({cs});",
            f"DELETE FROM message_attachments WHERE message_id IN (SELECT id FROM messages WHERE conversation_id IN ({cs}))"
            + (f" OR attachment_id IN ({ats});" if ats else ";"),
            f"DELETE FROM messages WHERE conversation_id IN ({cs}) OR sender_id IN ({us}) OR actor_id IN ({us});",
            f"DELETE FROM conversation_members WHERE conversation_id IN ({cs}) OR user_id IN ({us});",
            f"UPDATE conversations SET last_message_id = NULL WHERE id IN ({cs});",
        ]
    if gs:
        stmts.append(f"DELETE FROM group_members WHERE group_id IN ({gs}) OR user_id IN ({us});")
    if cs or gs:
        cond = []
        if cs:
            cond.append(f"id IN ({cs})")
        if gs:
            cond.append(f"group_id IN ({gs})")
        stmts.append(f"DELETE FROM conversations WHERE {' OR '.join(cond)};")
    if gs:
        stmts.append(f"DELETE FROM groups WHERE id IN ({gs});")
    stmts += [
        f"DELETE FROM friendships WHERE requester_id IN ({us}) OR addressee_id IN ({us});",
        (f"DELETE FROM attachments WHERE id IN ({ats});" if ats else "SELECT 1;"),
        f"DELETE FROM attachments WHERE uploader_id IN ({us});",
        f"DELETE FROM user_ai_settings WHERE user_id IN ({us});",
        f"DELETE FROM users WHERE id IN ({us});",
        (f"DELETE FROM email_codes WHERE email IN ({emails_sql});" if emails_sql else "SELECT 1;"),
    ]
    sql = "BEGIN;\n" + "\n".join(stmts) + "\nCOMMIT;\n"
    r = ssh(f"sudo docker exec -i {DB} psql -U postgres -d zakchat -v ON_ERROR_STOP=1", sql.encode())
    print(r.stdout.decode()[-2000:])
    if r.returncode != 0:
        print(r.stderr.decode()[-2000:])
        raise SystemExit(r.returncode)

    # Remove MinIO objects owned by the throwaway users.
    for uid in all_users:
        rm = ssh(
            f"sudo docker run --rm --network {NETWORK} --env-file {APP_DIR}/mc.env "
            f"--entrypoint mc {MC_IMAGE} rm --recursive --force zc/{BUCKET}/u/{uid}/"
        )
        out = (rm.stdout.decode() + rm.stderr.decode()).strip()
        if out:
            print(f"MINIO {uid}: {out.splitlines()[-1]}")

    # Verify zero residual rows.
    g_us = ",".join(q(x) for x in groups) or "NULL"
    c_us = ",".join(q(x) for x in convs) or "NULL"
    a_us = ",".join(q(x) for x in atts) or "NULL"
    verify = (
        f"SELECT 'users='||count(*) FROM users WHERE id IN ({us});"
        f"SELECT 'groups='||count(*) FROM groups WHERE id IN ({g_us});"
        f"SELECT 'convs='||count(*) FROM conversations WHERE id IN ({c_us});"
        f"SELECT 'attachments='||count(*) FROM attachments WHERE id IN ({a_us});"
    )
    rv = ssh(f"sudo docker exec -i {DB} psql -U postgres -d zakchat -At", verify.encode())
    out = rv.stdout.decode().strip()
    print(out)
    bad = [line for line in out.splitlines() if not line.endswith("=0")]
    if rv.returncode != 0 or bad:
        print(rv.stderr.decode()[-1000:])
        raise SystemExit(f"residual rows remain: {bad}")
    if data.get("suffix"):
        # Remove one-off smoke email_codes if any remain (already covered above).
        pass
    print(f"CLEANUP_OK {data.get('suffix', '')}")


if __name__ == "__main__":
    main()
