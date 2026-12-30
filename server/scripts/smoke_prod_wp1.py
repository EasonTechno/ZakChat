#!/usr/bin/env python3
"""WP-1 local real-infra smoke (real PostgreSQL + Redis, stub engine).

Covers: owner transfer (P0), mention_all, mute_all, system messages,
announcements/acks, group search/join/approval/welcome, devices/session kick,
password token_version revocation, account deletion.
"""
import hashlib
import json
import os
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

BASE = (os.environ.get("API_BASE") or "https://82.156.99.214").rstrip("/") + "/api/v1"
CODE = "123456"
PASSWORD = f"SmokeWp1-{uuid.uuid4().hex[:12]}!"
NEW_PASSWORD = f"SmokeWp1New-{uuid.uuid4().hex[:12]}!"
SSH_HOST = os.environ.get("ZAKCHAT_SSH_HOST", "ubuntu@82.156.99.214")
SSH_KEY = os.environ.get("ZAKCHAT_SSH_KEY", os.path.expanduser("~/.ssh/usaco-cert"))
TIDS = {"suffix": None, "emails": [], "user_ids": [], "vc_ids": [], "group_ids": [], "conversation_ids": []}


def dump_ids():
    print("TEST_IDS " + json.dumps(TIDS), flush=True)


def ssh(cmd, stdin=None):
    return subprocess.run(["ssh", "-i", SSH_KEY, "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=no", SSH_HOST, cmd], input=stdin, capture_output=True)


def seed_codes(emails):
    code_hash = hashlib.sha256(CODE.encode()).hexdigest()
    values = ",".join(f"('{e}','register','{code_hash}', now() + interval '1 hour')" for e in emails)
    sql = "BEGIN;\nINSERT INTO email_codes (email, purpose, code_hash, expires_at) VALUES " + values + ";\nCOMMIT;\n"
    r = ssh("sudo -n docker exec -i zakchat-db-1 psql -U postgres -d zakchat -v ON_ERROR_STOP=1", sql.encode())
    if r.returncode != 0:
        print(r.stdout.decode()[-1000:]); print(r.stderr.decode()[-1000:])
        raise SystemExit("seed_codes failed")
    print(f"SEEDED email_codes={len(emails)}", flush=True)
CHECK = 0


def req(method, path, token=None, body=None, headers=None):
    url = path if path.startswith("http") else BASE + path
    data = None
    hdrs = {"Accept": "application/json"}
    if body is not None:
        data = json.dumps(body).encode()
        hdrs["Content-Type"] = "application/json"
    if token:
        hdrs["Authorization"] = "Bearer " + token
    if headers:
        hdrs.update(headers)
    r = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    try:
        with urllib.request.urlopen(r, timeout=10) as resp:
            raw = resp.read()
            return resp.status, (json.loads(raw) if raw else None)
    except urllib.error.HTTPError as e:
        raw = e.read()
        try:
            payload = json.loads(raw) if raw else None
        except Exception:
            payload = raw.decode(errors="replace")
        return e.code, payload


def ok(cond, msg, extra=None):
    global CHECK
    if not cond:
        print("FAIL:", msg, extra if extra is not None else "")
        dump_ids()
        sys.exit(1)
    CHECK += 1
    print("ok", CHECK, msg)


def register(email, device_id, ip, ua, display=None):
    st, b = req(
        "POST",
        "/auth/register",
        body={
            "email": email,
            "password": PASSWORD,
            "display_name": display or email.split("@")[0],
            "code": CODE,
            "device": {
                "device_id": device_id,
                "platform": "android",
                "name": "Smoke Device",
                "app_version": "1.0.0",
            },
        },
        headers={"X-Forwarded-For": ip, "User-Agent": ua},
    )
    ok(st == 201, f"register {email}", (st, b))
    TIDS["emails"].append(email)
    TIDS["user_ids"].append(b["user"]["id"])
    return {
        "id": b["user"]["id"],
        "token": b["access_token"],
        "refresh": b["refresh_token"],
        "device_id": device_id,
        "email": email,
    }


def err(st, body, status, code, msg):
    ok(
        st == status and body and body.get("error", {}).get("code") == code,
        f"{msg} -> {status} {code}",
        (st, body),
    )
    return body["error"]


def send(token, conv_id, content, mention_all=False):
    return req(
        "POST",
        f"/conversations/{conv_id}/messages",
        token,
        {
            "client_msg_id": str(uuid.uuid4()),
            "content_type": "text",
            "content": content,
            "mention_all": mention_all,
        },
    )


def history(token, conv_id):
    st, b = req("GET", f"/conversations/{conv_id}/messages?limit=100", token)
    ok(st == 200, "fetch history", (st, b))
    return b["items"]


def events(items):
    return [m["meta"].get("event") for m in items if m.get("content_type") == "system"]


def main():
    suffix = uuid.uuid4().hex[:10]
    TIDS["suffix"] = suffix
    emails = {k: f"wp1-{k}-{suffix}@gmail.com" for k in ("a", "b", "c", "d")}
    seed_codes(list(emails.values()))
    alice = register(emails["a"], f"wp1-alice-{suffix}", "203.0.113.10", "SmokeUA/1.0", "Alice")
    bob = register(emails["b"], f"wp1-bob-{suffix}", "203.0.113.11", "SmokeUA/1.1", "Bob")
    carol = register(emails["c"], f"wp1-carol-{suffix}", "203.0.113.12", "SmokeUA/1.2", "Carol")
    dave = register(emails["d"], f"wp1-dave-{suffix}", "203.0.113.13", "SmokeUA/1.3", "Dave")

    # --- Devices: second login records IP/UA + session id, kick by session id ---
    st, login2 = req(
        "POST",
        "/auth/login",
        body={
            "identifier": alice["email"],
            "password": PASSWORD,
            "device": {
                "device_id": f"wp1-alice2-{suffix}",
                "platform": "android",
                "name": "Second Device",
                "app_version": "1.0.1",
            },
        },
        headers={"X-Forwarded-For": "198.51.100.7", "User-Agent": "SmokeUA/2.0"},
    )
    ok(st == 200, "login second device", (st, login2))
    token2 = login2["access_token"]
    st, devices = req("GET", "/me/devices", alice["token"])
    ok(st == 200 and len(devices["items"]) == 2, "list devices returns 2", (st, devices))
    cur = [d for d in devices["items"] if d["current"]]
    ok(len(cur) == 1 and cur[0]["device_id"] == alice["device_id"], "current device marked")
    ok(isinstance(cur[0]["ip"], str) and len(cur[0]["ip"]) > 0 and cur[0]["user_agent"] == "SmokeUA/1.0", "register IP/UA recorded", cur[0])
    d2 = [d for d in devices["items"] if d["device_id"] == f"wp1-alice2-{suffix}"][0]
    ok(isinstance(d2["ip"], str) and len(d2["ip"]) > 0 and d2["user_agent"] == "SmokeUA/2.0", "login IP/UA recorded", d2)
    ok(isinstance(d2["session_id"], str) and d2["is_active"], "session id + active", d2)
    st, b = req("DELETE", f"/me/devices/{d2['session_id']}", alice["token"])
    ok(st == 204, "kick device by session_id", (st, b))
    st, b = req("GET", "/me", token2)
    err(st, b, 401, "unauthorized", "kicked access token rejected")
    st, devices_all = req("GET", "/me/devices?include_revoked=true", alice["token"])
    ok(len(devices_all["items"]) == 2, "include_revoked lists 2")
    revoked = [d for d in devices_all["items"] if not d["is_active"]]
    ok(len(revoked) == 1 and revoked[0]["device_id"] == f"wp1-alice2-{suffix}", "kicked device marked inactive")

    # --- Group create + owner transfer (P0 PG unique index) ---
    st, group = req(
        "POST",
        "/groups",
        alice["token"],
        {"name": f"WP1 Group {suffix}", "member_ids": [bob["id"], carol["id"]]},
    )
    ok(st == 201, "create group", (st, group))
    gid = group["id"]
    conv = group["conversation_id"]
    TIDS["group_ids"].append(gid)
    TIDS["conversation_ids"].append(conv)
    ok(len(group["group_no"]) == 9 and group["group_no"].isdigit(), "group_no 9 digits", group["group_no"])
    st, b = req("PATCH", f"/groups/{gid}/members/{carol['id']}", bob["token"], {"role": "owner"})
    err(st, b, 403, "forbidden", "non-owner transfer forbidden")
    st, b = req("PATCH", f"/groups/{gid}/members/{bob['id']}", alice["token"], {"role": "owner"})
    ok(st == 200 and b["role"] == "owner", "owner transfer (PG atomic)", (st, b))
    st, g = req("GET", f"/groups/{gid}", alice["token"])
    ok(g["owner_id"] == bob["id"] and g["my_role"] == "admin", "old owner now admin", g)
    st, members = req("GET", f"/groups/{gid}/members", bob["token"])
    owners = [m for m in members["items"] if m["role"] == "owner"]
    ok(len(owners) == 1 and owners[0]["user"]["id"] == bob["id"], "exactly one owner", members)
    items = history(bob["token"], conv)
    ok("group_created" in events(items) and "group_owner_transferred" in events(items), "transfer system message", events(items))

    # --- mention_all ---
    st, b = send(carol["token"], conv, "carol mention all", mention_all=True)
    err(st, b, 403, "mention_all_forbidden", "member mention_all forbidden")
    st, b = send(bob["token"], conv, "all hands notice", mention_all=True)
    ok(st == 201 and b["mention_all"] is True, "owner mention_all ok", (st, b))
    msg_id = b["id"]
    items = history(carol["token"], conv)
    view = [m for m in items if m["id"] == msg_id][0]
    ok(view["mention_all"] is True, "history exposes mention_all")
    st, b = req("DELETE", f"/conversations/{conv}/messages/{msg_id}", bob["token"])
    ok(st == 200 and b["deleted"] is True and b["mention_all"] is False, "recall clears mention_all", (st, b))
    # impersonation mention_all forbidden (register a VC)
    st, vc = req("POST", "/virtual-contacts", alice["token"], {"display_name": "Mochi", "persona": "test"})
    ok(st == 201, "create virtual contact", (st, vc))
    vc_id = vc["user"]["id"]
    TIDS["vc_ids"].append(vc_id)
    st, b = req("POST", f"/groups/{gid}/members", bob["token"], {"user_ids": [vc_id]})
    ok(st == 200 and vc_id in b["added"], "add virtual contact to group", (st, b))
    req("PATCH", f"/groups/{gid}/members/{alice['id']}", bob["token"], {"group_nickname": "OldOwner"})
    st, b = req(
        "POST",
        f"/virtual-contacts/{vc_id}/impersonate",
        alice["token"],
        {
            "client_msg_id": str(uuid.uuid4()),
            "conversation_id": conv,
            "content_type": "text",
            "content": "@all",
            "mention_all": True,
        },
    )
    err(st, b, 403, "mention_all_forbidden", "impersonation mention_all forbidden")

    # --- mute_all ---
    st, b = req("PATCH", f"/groups/{gid}", carol["token"], {"mute_all": True})
    err(st, b, 403, "forbidden", "member cannot mute_all")
    st, b = req("PATCH", f"/groups/{gid}", bob["token"], {"mute_all": True})
    ok(st == 200 and b["mute_all"] is True, "owner enables mute_all", (st, b))
    st, b = send(carol["token"], conv, "blocked")
    e = err(st, b, 403, "muted", "member blocked by mute_all")
    ok(e["message"] == "全员禁言中", "mute_all message", e)
    st, b = send(alice["token"], conv, "admin exempt")
    ok(st == 201, "admin exempt from mute_all", (st, b))
    st, b = req("GET", f"/conversations/{conv}", carol["token"])
    ok(b["can_send"] is False, "can_send false under mute_all", b)
    st, b = req("POST", f"/groups/{gid}/members", bob["token"], {"user_ids": [dave["id"]]})
    ok(st == 200, "add dave during mute_all", (st, b))
    st, b = send(dave["token"], conv, "new member muted")
    err(st, b, 403, "muted", "new member subject to mute_all")
    st, b = req(
        "POST",
        f"/virtual-contacts/{vc_id}/impersonate",
        alice["token"],
        {
            "client_msg_id": str(uuid.uuid4()),
            "conversation_id": conv,
            "content_type": "text",
            "content": "hi from vc",
        },
    )
    err(st, b, 403, "muted", "virtual contact impersonation blocked under mute_all")
    st, b = req("POST", f"/groups/{gid}/mute-all", bob["token"], {"mute_all_until": "2030-01-01T00:00:00Z"})
    ok(st == 200 and b["mute_all"] is True and b["mute_all_until"].startswith("2030-01-01"), "timed mute-all", (st, b))
    st, b = req("PATCH", f"/groups/{gid}", bob["token"], {"mute_all_until": None})
    ok(st == 200 and b["mute_all"] is False and b["mute_all_until"] is None, "clear mute-all", (st, b))
    st, b = send(carol["token"], conv, "free again")
    ok(st == 201, "member can send after unmute", (st, b))

    # --- announcements + acks ---
    st, b = req(
        "PATCH",
        f"/groups/{gid}",
        bob["token"],
        {"name": f"WP1 Group {suffix} 2", "announcement": "v1 notice", "join_mode": "approval", "searchable": True, "welcome": "welcome to wp1"},
    )
    ok(st == 200 and b["announcement_acked"] is True and b["announcement_id"], "publish announcement v1", (st, b))
    ann1 = b["announcement_id"]
    ok(b["join_mode"] == "approval" and b["is_public"] is True and b["welcome"] == "welcome to wp1", "group settings applied", b)
    st, b = req("GET", f"/groups/{gid}", carol["token"])
    ok(b["announcement_acked"] is False, "member announcement unread", b)
    st, b = req("GET", f"/groups/{gid}/announcements", carol["token"])
    ok(st == 200 and len(b["items"]) == 1 and b["items"][0]["version"] == 1, "announcement history v1", (st, b))
    ok(b["items"][0]["acked_count"] == 1 and b["items"][0]["member_count"] == 5, "acked counts", b["items"][0])
    st, b = req("POST", f"/groups/{gid}/announcements/{ann1}/ack", carol["token"])
    ok(st == 200 and b["acked"] is True and b["acked_count"] == 2, "carol ack", (st, b))
    st, b = req("POST", f"/groups/{gid}/announcements/{ann1}/ack", carol["token"])
    ok(st == 200 and b["acked_count"] == 2, "ack idempotent", (st, b))
    st, b = req("GET", f"/groups/{gid}/announcements/{ann1}/acks", bob["token"])
    ok(st == 200 and b["member_count"] == 5 and b["acked_count"] == 2 and len(b["items"]) == 5, "ack stats", (st, b))
    st, b = req("GET", f"/groups/{gid}/announcements/{ann1}/acks", carol["token"])
    err(st, b, 403, "forbidden", "member cannot view ack stats")
    st, b = req("PATCH", f"/groups/{gid}", bob["token"], {"announcement": "v2 notice"})
    ann2 = b["announcement_id"]
    ok(ann2 and ann2 != ann1 and b["announcement_acked"] is True, "announcement v2", (st, b))
    st, b = req("GET", f"/groups/{gid}/announcements", dave["token"])
    ok(len(b["items"]) == 2 and b["items"][0]["version"] == 2 and b["items"][1]["version"] == 1, "history newest first", b)

    # --- search / join / approval / welcome ---
    st, b = req("DELETE", f"/groups/{gid}/members/{dave['id']}", bob["token"])
    ok(st == 204, "remove dave before join flow", (st, b))
    st, b = req("GET", f"/groups/search?q={urllib.parse.quote('WP1 Group ' + suffix)}", dave["token"])
    ok(st == 200 and any(i["id"] == gid for i in b["items"]), "group search by name", (st, b))
    st, b = req("GET", f"/groups/search?q={group['group_no']}", dave["token"])
    ok(st == 200 and any(i["id"] == gid for i in b["items"]), "group search by group_no", (st, b))
    st, b = req("POST", f"/groups/{gid}/join", dave["token"], {"message": "let me in"})
    ok(st == 201 and b["status"] == "pending" and b["join_request"]["message"] == "let me in", "approval join pending", (st, b))
    req_id = b["join_request"]["id"]
    st, b = req("POST", f"/groups/{gid}/join", dave["token"], {"message": "again"})
    ok(st == 200 and b["join_request"]["id"] == req_id, "join idempotent pending", (st, b))
    st, b = req("GET", f"/groups/{gid}/join-requests", carol["token"])
    err(st, b, 403, "forbidden", "member cannot list join requests")
    st, b = req("GET", f"/groups/{gid}/join-requests?status=pending", bob["token"])
    ok(st == 200 and len(b["items"]) == 1 and b["items"][0]["id"] == req_id, "pending request listed", (st, b))
    st, b = req("POST", f"/groups/{gid}/join-requests/{req_id}/approve", bob["token"])
    ok(st == 200 and b["status"] == "approved" and b["reviewed_by"] == bob["id"], "approve join request", (st, b))
    st, b = send(dave["token"], conv, "dave is in")
    ok(st == 201, "approved applicant can send", (st, b))
    items = history(dave["token"], conv)
    welcomes = [m for m in items if m["meta"].get("event") == "group_welcome"]
    ok(len(welcomes) == 1 and welcomes[0]["content"] == "welcome to wp1" and welcomes[0]["source"] == "system", "welcome system message", welcomes)
    ok("group_member_joined" in events(items), "joined system message present")

    # open join
    st, open_g = req(
        "POST",
        "/groups",
        alice["token"],
        {"name": f"WP1 Open {suffix}", "member_ids": [], "join_mode": "open", "welcome": "hi open"},
    )
    ok(st == 201 and open_g["join_mode"] == "open", "create open group", (st, open_g))
    TIDS["group_ids"].append(open_g["id"])
    TIDS["conversation_ids"].append(open_g["conversation_id"])
    st, b = req("POST", f"/groups/{open_g['id']}/join", dave["token"])
    ok(st == 201 and b["status"] == "joined" and b["joined"] is True and b["group"]["my_role"] == "member", "open join", (st, b))
    st, b = req("POST", f"/groups/{open_g['id']}/join", dave["token"])
    ok(st == 200 and b["status"] == "already_member", "open join idempotent", (st, b))

    # --- password change -> token_version immediate revocation ---
    st, b = req(
        "PUT",
        "/me/password",
        alice["token"],
        {"old_password": PASSWORD, "new_password": NEW_PASSWORD},
    )
    ok(st == 204, "change password", (st, b))
    st, b = req("GET", "/me", alice["token"])
    err(st, b, 401, "token_revoked", "old access rejected after password change")
    st, b = req(
        "POST",
        "/auth/refresh",
        body={"refresh_token": alice["refresh"], "device_id": alice["device_id"]},
    )
    ok(st == 200, "current device refresh works after password change", (st, b))
    alice["token"] = b["access_token"]

    # --- account deletion ---
    st, b = req("DELETE", "/me/account", dave["token"])
    ok(st == 204, "delete account", (st, b))
    st, b = req("GET", "/me", dave["token"])
    err(st, b, 401, "token_revoked", "deleted account old access rejected")
    st, b = req(
        "POST",
        "/auth/login",
        body={
            "identifier": dave["email"],
            "password": PASSWORD,
            "device": {"device_id": f"wp1-dave-x-{suffix}", "platform": "android", "name": "X", "app_version": "1"},
        },
    )
    err(st, b, 403, "account_disabled", "deleted account login blocked")

    # neutral wording scan on all system messages in group history
    items = history(bob["token"], conv)
    bad = ["虚拟联系人", "AI", "代发", "机器人", "自动回复", "角色"]
    for m in items:
        if m["content_type"] == "system":
            for term in bad:
                ok(term not in (m["content"] or ""), f"neutral system msg ({term})", m["content"])
    ok("group_name_changed" in events(items), "name change event present")
    ok("group_announcement_changed" in events(items), "announcement event present")
    ok("group_mute_all_enabled" in events(items) and "group_mute_all_disabled" in events(items), "mute_all events present")

    print(f"PROD_WP1_SMOKE_OK checks={CHECK}")
    dump_ids()


if __name__ == "__main__":
    main()
