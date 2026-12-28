#!/usr/bin/env python3
"""Remove throwaway production-smoke data created by smoke_hands_prod.py.

Reads the state file written by `PHASE=prepare`, validates ids/emails, then runs
a single transactional psql cleanup against the production `zakchat` database
container (`zakchat-db-1`). Only rows tied to the smoke owner/other/vc/conversation
are deleted. Run as root on the production host:

  sudo python3 cleanup-hands-smoke.py /tmp/zakchat-hands-smoke.json
"""

import json
import re
import subprocess
import sys

UUID_RE = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")
EMAIL_RE = re.compile(r"^[a-z0-9][a-z0-9+._-]{1,60}@(gmail|qq|163|126|foxmail)\.com$")


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit("usage: cleanup-hands-smoke.py <state.json>")
    state = json.load(open(sys.argv[1]))
    ids = {k: state[k] for k in ("owner_id", "other_id", "vc_id", "conv_id")}
    for key, value in ids.items():
        if not UUID_RE.match(str(value)):
            sys.exit(f"invalid {key}")
    for key in ("owner_email", "other_email"):
        if not EMAIL_RE.match(str(state.get(key, ""))):
            sys.exit(f"invalid {key}")
    owner = ids["owner_id"]
    other = ids["other_id"]
    vc = ids["vc_id"]
    conv = ids["conv_id"]
    owner_email = state["owner_email"]
    other_email = state["other_email"]
    sql = f"""
BEGIN;
DELETE FROM vc_triggers WHERE contact_id = '{vc}' OR sender_id IN ('{owner}','{other}')
  OR trigger_message_id IN (SELECT id FROM messages WHERE conversation_id = '{conv}');
DELETE FROM vc_run_events WHERE run_id IN (SELECT id FROM vc_runs WHERE contact_id = '{vc}');
DELETE FROM sandbox_logs WHERE contact_id = '{vc}';
DELETE FROM sandbox_sessions WHERE contact_id = '{vc}';
DELETE FROM vc_runs WHERE contact_id = '{vc}';
DELETE FROM vc_audit_logs WHERE contact_id = '{vc}' OR actor_id IN ('{owner}','{other}');
DELETE FROM vc_persona_distill_jobs WHERE contact_id = '{vc}' OR owner_id IN ('{owner}','{other}');
DELETE FROM persona_distillations WHERE contact_id = '{vc}';
DELETE FROM memories WHERE contact_id = '{vc}' OR created_by IN ('{owner}','{other}');
DELETE FROM virtual_contact_policies WHERE contact_id = '{vc}' OR friend_user_id IN ('{owner}','{other}');
DELETE FROM virtual_contacts WHERE user_id = '{vc}';
DELETE FROM message_attachments WHERE message_id IN (SELECT id FROM messages WHERE conversation_id = '{conv}');
DELETE FROM messages WHERE conversation_id = '{conv}' OR sender_id IN ('{vc}','{owner}','{other}');
DELETE FROM conversation_members WHERE conversation_id = '{conv}' OR user_id IN ('{vc}','{owner}','{other}');
DELETE FROM conversations WHERE id = '{conv}';
DELETE FROM friendships WHERE requester_id IN ('{vc}','{owner}','{other}')
  OR addressee_id IN ('{vc}','{owner}','{other}');
DELETE FROM users WHERE id = '{vc}';
DELETE FROM users WHERE id IN ('{owner}','{other}');
DELETE FROM email_codes WHERE email IN ('{owner_email}','{other_email}');
COMMIT;
"""
    subprocess.run(
        [
            "docker",
            "exec",
            "-i",
            "zakchat-db-1",
            "psql",
            "-U",
            "postgres",
            "-d",
            "zakchat",
            "-v",
            "ON_ERROR_STOP=1",
        ],
        input=sql.encode(),
        check=True,
    )
    print("CLEANUP_OK", json.dumps({"vc_id": vc, "owner_id": owner, "other_id": other}))


if __name__ == "__main__":
    main()
