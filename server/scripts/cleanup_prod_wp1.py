#!/usr/bin/env python3
"""Clean up throwaway data created by smoke_prod_wp1.py."""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

UUID_RE = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
EMAIL_RE = re.compile(r"^wp1-[abcd]-[a-z0-9]{10}@gmail\.com$")
HOST = os.environ.get("ZAKCHAT_SSH_HOST", "ubuntu@82.156.99.214")
KEY = os.environ.get("ZAKCHAT_SSH_KEY", str(Path.home() / ".ssh/usaco-cert"))
DB = os.environ.get("ZAKCHAT_DB_CONTAINER", "zakchat-db-1")


def ssh(cmd, stdin=None):
    return subprocess.run(
        ["ssh", "-i", KEY, "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=no", HOST, cmd],
        input=stdin,
        capture_output=True,
    )


def q(v):
    if not UUID_RE.match(v):
        raise SystemExit(f"invalid uuid: {v}")
    return f"'{v}'"


def uuid_list(ids):
    if not ids:
        return ""
    return ",".join(q(x) for x in ids)


def main():
    raw = Path(sys.argv[1]).read_text(errors="replace") if len(sys.argv) > 1 else os.environ.get("SMOKE_OUT", "")
    m = re.search(r"TEST_IDS (\{.*\})", raw)
    if not m:
        raise SystemExit("TEST_IDS json not found")
    data = json.loads(m.group(1))
    emails = data.get("emails") or []
    for e in emails:
        if not EMAIL_RE.match(e):
            raise SystemExit(f"invalid smoke email: {e}")
    user_ids = data.get("user_ids") or []
    vc_ids = data.get("vc_ids") or []
    groups = data.get("group_ids") or []
    convs = data.get("conversation_ids") or []
    all_users = user_ids + vc_ids
    us = uuid_list(all_users) or "NULL"
    cs = uuid_list(convs)
    gs = uuid_list(groups)
    emails_sql = ",".join(f"'{e}'" for e in emails) or "NULL"

    stmts = []
    if gs:
        stmts += [
            f"DELETE FROM group_announcement_acks WHERE user_id IN ({us}) OR announcement_id IN (SELECT id FROM group_announcements WHERE group_id IN ({gs}));",
            f"DELETE FROM group_announcements WHERE group_id IN ({gs}) OR published_by IN ({us});",
            f"DELETE FROM group_join_requests WHERE group_id IN ({gs}) OR user_id IN ({us}) OR reviewed_by IN ({us});",
        ]
    else:
        stmts += [
            f"DELETE FROM group_announcement_acks WHERE user_id IN ({us});",
            f"DELETE FROM group_announcements WHERE published_by IN ({us});",
            f"DELETE FROM group_join_requests WHERE user_id IN ({us}) OR reviewed_by IN ({us});",
        ]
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
        f"DELETE FROM vc_runs WHERE contact_id IN ({us})" + (f" OR conversation_id IN ({cs});" if cs else ";"),
        f"DELETE FROM vc_audit_logs WHERE contact_id IN ({us}) OR actor_id IN ({us});",
        f"DELETE FROM vc_persona_distill_jobs WHERE contact_id IN ({us}) OR owner_id IN ({us});",
        f"DELETE FROM persona_distillations WHERE contact_id IN ({us});",
        f"DELETE FROM memories WHERE contact_id IN ({us}) OR created_by IN ({us});",
        f"DELETE FROM virtual_contact_policies WHERE contact_id IN ({us}) OR friend_user_id IN ({us});",
        f"DELETE FROM virtual_contacts WHERE user_id IN ({us});",
    ]
    msg_cond = [f"sender_id IN ({us})", f"actor_id IN ({us})"]
    if cs:
        msg_cond.append(f"conversation_id IN ({cs})")
    msg_where = " OR ".join(msg_cond)
    stmts += [
        f"UPDATE messages SET reply_to_message_id = NULL WHERE {msg_where};",
        f"DELETE FROM message_attachments WHERE message_id IN (SELECT id FROM messages WHERE {msg_where});",
        f"DELETE FROM messages WHERE {msg_where};",
    ]
    if cs:
        stmts += [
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
        f"DELETE FROM attachments WHERE uploader_id IN ({us});",
        f"DELETE FROM sync_events WHERE user_id IN ({us});",
        f"DELETE FROM user_ai_settings WHERE user_id IN ({us});",
        f"DELETE FROM users WHERE id IN ({us});",
        f"DELETE FROM email_codes WHERE email IN ({emails_sql});",
    ]
    sql = "BEGIN;\n" + "\n".join(stmts) + "\nCOMMIT;\n"
    r = ssh(f"sudo -n docker exec -i {DB} psql -U postgres -d zakchat -v ON_ERROR_STOP=1", sql.encode())
    print(r.stdout.decode()[-1500:])
    if r.returncode != 0:
        print(r.stderr.decode()[-2000:])
        raise SystemExit(r.returncode)
    verify = (
        f"SELECT 'users='||count(*) FROM users WHERE id IN ({us});"
        f"SELECT 'groups='||count(*) FROM groups WHERE id IN ({gs or 'NULL'});"
        f"SELECT 'announcements='||count(*) FROM group_announcements WHERE group_id IN ({gs or 'NULL'}) OR published_by IN ({us});"
        f"SELECT 'join_requests='||count(*) FROM group_join_requests WHERE group_id IN ({gs or 'NULL'}) OR user_id IN ({us});"
        f"SELECT 'convs='||count(*) FROM conversations WHERE id IN ({cs or 'NULL'});"
        f"SELECT 'messages='||count(*) FROM messages WHERE {msg_where};"
        f"SELECT 'virtual_contacts='||count(*) FROM virtual_contacts WHERE user_id IN ({us});"
        f"SELECT 'sync_events='||count(*) FROM sync_events WHERE user_id IN ({us});"
        f"SELECT 'email_codes='||count(*) FROM email_codes WHERE email IN ({emails_sql});"
    )
    rv = ssh(f"sudo -n docker exec -i {DB} psql -U postgres -d zakchat -At", verify.encode())
    out = rv.stdout.decode().strip()
    print(out)
    bad = [line for line in out.splitlines() if not line.endswith("=0")]
    if rv.returncode != 0 or bad:
        print(rv.stderr.decode()[-1000:])
        raise SystemExit(f"residual rows remain: {bad}")
    print(f"CLEANUP_OK {data.get('suffix','')}")


if __name__ == "__main__":
    main()
