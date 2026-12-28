#!/usr/bin/env python3
"""Production smoke for virtual-contact "hands" (workspace tools + persona + logs).

Run in two phases around the temporary smoke agent CLI switch:

  PHASE=prepare API_BASE=http://127.0.0.1:19080 STATE_FILE=/tmp/zakchat-hands-smoke.json \
    python3 smoke_hands_prod.py
  # switch worker to PI_CLI_COMMAND=/opt/pi/smoke-agent-cli, wait healthy
  PHASE=smoke API_BASE=http://127.0.0.1:19080 STATE_FILE=/tmp/zakchat-hands-smoke.json \
    python3 smoke_hands_prod.py

`prepare` registers two throwaway users (requires pre-inserted email_codes rows
when MAIL_ENABLED=true), creates a test virtual contact and conversation, checks
owner-only access, starts the sandbox and runs the security-baseline exec checks.
`smoke` sends creator task instructions, waits for the persona reply, verifies
run events / sandbox logs / workspace files / path-escape rejection and
`allow_tools=false`, then deletes the test virtual contact (sandbox + workspace
removed). The printed owner/other/vc ids are used for the final DB cleanup step.
"""

import json
import os
import sys
import time
import urllib.error
import urllib.request
import uuid

BASE = os.environ.get("API_BASE", "http://127.0.0.1:19080").rstrip("/")
STATE_FILE = os.environ.get("STATE_FILE", "/tmp/zakchat-hands-smoke.json")
PHASE = os.environ.get("PHASE", "prepare")


def call(method, path, token=None, body=None, raw=False, timeout=30):
    url = BASE + path
    data = None
    headers = {}
    if body is not None:
        data = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            payload = resp.read()
            if raw:
                return resp.status, payload, dict(resp.headers)
            parsed = json.loads(payload) if payload else None
            return resp.status, parsed, dict(resp.headers)
    except urllib.error.HTTPError as err:
        payload = err.read()
        if raw:
            return err.code, payload, dict(err.headers)
        try:
            parsed = json.loads(payload) if payload else None
        except Exception:  # noqa: BLE001
            parsed = payload.decode("utf-8", "replace")
        return err.code, parsed, dict(err.headers)


def expect(cond, message, extra=None):
    if not cond:
        print("FAIL:", message, extra if extra is not None else "", flush=True)
        sys.exit(1)


def req_json(method, path, token, body, expected):
    status, parsed, _ = call(method, path, token, body)
    expect(status == expected, f"{method} {path} -> {expected}", (status, parsed))
    return parsed


def register(email, display_name, code, device_id):
    status, body, _ = call(
        "POST",
        "/api/v1/auth/register",
        body={
            "email": email,
            "password": "HandsSmokePass123!",
            "display_name": display_name,
            "code": code,
            "device": {
                "device_id": device_id,
                "platform": "android",
                "name": "Hands Smoke",
                "app_version": "0.1.4",
            },
        },
    )
    expect(status == 201, f"register {email}", (status, body))
    return body


def wait_ai_reply(token, conv_id, after_count, timeout=30.0):
    deadline = time.time() + timeout
    while time.time() < deadline:
        status, body, _ = call(
            "GET", f"/api/v1/conversations/{conv_id}/messages?limit=50", token
        )
        if status == 200:
            items = body.get("items") or []
            ai = [m for m in items if m.get("source") == "ai"]
            if len(ai) > after_count:
                return ai[0], body
        time.sleep(0.5)
    expect(False, "timed out waiting for AI reply")


def sandbox_exec(token, vc_id, command, timeout_ms=5000):
    return req_json(
        "POST",
        f"/api/v1/virtual-contacts/{vc_id}/sandbox/exec",
        token,
        {"command": command, "timeout_ms": timeout_ms},
        200,
    )


def phase_prepare():
    suffix = os.environ.get("SMOKE_SUFFIX") or uuid.uuid4().hex[:10]
    owner_email = f"hands-smoke-owner-{suffix}@gmail.com"
    other_email = f"hands-smoke-other-{suffix}@gmail.com"
    owner = register(
        owner_email,
        "Hands Smoke Owner",
        os.environ.get("SMOKE_CODE_OWNER", "123456"),
        f"hands-smoke-owner-{suffix}",
    )
    other = register(
        other_email,
        "Hands Smoke Other",
        os.environ.get("SMOKE_CODE_OTHER", "123456"),
        f"hands-smoke-other-{suffix}",
    )
    owner_token = owner["access_token"]
    other_token = other["access_token"]
    owner_id = owner["user"]["id"]
    other_id = other["user"]["id"]

    vc = req_json(
        "POST",
        "/api/v1/virtual-contacts",
        owner_token,
        {
            "display_name": "小柚",
            "persona": "你是小柚，一个活泼细心的助手，说话简洁友好。",
            "bio": "hands smoke test contact",
        },
        201,
    )
    vc_id = vc["user"]["id"]
    status, conv, _ = call(
        "POST",
        "/api/v1/conversations",
        owner_token,
        {"type": "direct", "peer_user_id": vc_id},
    )
    expect(status in (200, 201), "start direct conversation", (status, conv))
    conv_id = conv["id"]

    # Owner-only control plane (workspace panel) enforced for non-owner.
    status, body, _ = call(
        "GET", f"/api/v1/virtual-contacts/{vc_id}/workspace", other_token
    )
    expect(
        status == 403 and body.get("error", {}).get("code") == "not_virtual_owner",
        "non-owner workspace access must be 403 not_virtual_owner",
        (status, body),
    )
    status, body, _ = call(
        "GET",
        f"/api/v1/virtual-contacts/{vc_id}/workspace/file?path=notes/x.txt",
        other_token,
    )
    expect(
        status == 403 and body.get("error", {}).get("code") == "not_virtual_owner",
        "non-owner workspace download must be 403 not_virtual_owner",
        (status, body),
    )

    # Start sandbox + security baseline inside the real container.
    started = req_json(
        "POST", f"/api/v1/virtual-contacts/{vc_id}/sandbox/start", owner_token, None, 200
    )
    expect(started.get("status") == "running", "sandbox running", started)
    first = sandbox_exec(
        owner_token,
        vc_id,
        "id; pwd; (touch /etc/zakchat-probe 2>&1 || true); echo PROBE_DONE",
        5000,
    )
    out = first.get("stdout", "")
    expect("uid=10001" in out, "sandbox uid must be 10001", first)
    expect("/workspace" in out, "sandbox cwd must be /workspace", first)
    expect("Read-only file system" in out, "rootfs must be read-only", first)
    net = sandbox_exec(
        owner_token,
        vc_id,
        "curl -sS --max-time 3 http://example.com >/dev/null 2>&1; echo CURL_RC=$?",
        8000,
    )
    expect(
        "CURL_RC=0" not in net.get("stdout", ""),
        "sandbox must not reach public internet",
        net,
    )
    env_out = sandbox_exec(
        owner_token,
        vc_id,
        "env; echo ---; tr '\\0' '\\n' < /proc/1/environ",
        5000,
    )
    env_text = env_out.get("stdout", "")
    for forbidden in [
        "DATABASE_URL",
        "JWT_SECRET",
        "SANDBOX_JWT_SECRET",
        "INTERNAL_TOKEN",
        "AI_CONFIG_SECRET",
        "RESEND_API_KEY",
        "S3_SECRET_ACCESS_KEY",
        "LLM_API_KEY",
        "SANDBOX_TOKEN=",
    ]:
        expect(
            forbidden not in env_text,
            f"sandbox env leaked {forbidden}",
            env_text[:500],
        )
    timed = sandbox_exec(owner_token, vc_id, "sleep 5", 1000)
    expect(
        timed.get("timed_out") is True and timed.get("exit_code") == 124,
        "exec timeout returns 124/timed_out",
        timed,
    )
    # Workspace persistence across container rebuild (host directory bind).
    sandbox_exec(owner_token, vc_id, "echo persist-marker > /workspace/keep.txt", 5000)
    restarted = req_json(
        "POST", f"/api/v1/virtual-contacts/{vc_id}/sandbox/restart", owner_token, None, 200
    )
    expect(restarted.get("status") == "running", "sandbox restarted", restarted)
    kept = sandbox_exec(owner_token, vc_id, "cat /workspace/keep.txt", 5000)
    expect(
        "persist-marker" in kept.get("stdout", ""),
        "workspace file persists across container rebuild",
        kept,
    )

    state = {
        "suffix": suffix,
        "owner_id": owner_id,
        "owner_email": owner_email,
        "owner_token": owner_token,
        "other_id": other_id,
        "other_email": other_email,
        "vc_id": vc_id,
        "conv_id": conv_id,
        "sandbox_session_id": restarted.get("session_id"),
    }
    with open(STATE_FILE, "w") as fh:
        json.dump(state, fh)
    print(
        "PREPARE_OK",
        json.dumps(
            {k: state[k] for k in ("owner_id", "other_id", "vc_id", "conv_id")}
        ),
    )


def phase_smoke():
    with open(STATE_FILE) as fh:
        state = json.load(fh)
    token = state["owner_token"]
    vc_id = state["vc_id"]
    conv_id = state["conv_id"]
    base = f"/api/v1/virtual-contacts/{vc_id}"

    # Baseline AI message count so re-running smoke on the same state works.
    _, hist, _ = call("GET", f"/api/v1/conversations/{conv_id}/messages?limit=50", token)
    baseline_ai = (
        len([m for m in (hist.get("items") or []) if m.get("source") == "ai"])
        if isinstance(hist, dict)
        else 0
    )
    # Creator task instruction -> smoke agent CLI performs workspace tool calls.
    status, sent, _ = call(
        "POST",
        f"/api/v1/conversations/{conv_id}/messages",
        token,
        {
            "client_msg_id": str(uuid.uuid4()),
            "content_type": "text",
            "content": "帮我在工作区创建 notes/todo.md 并整理好",
        },
    )
    expect(status == 201, "send creator task message", (status, sent))
    reply, _ = wait_ai_reply(token, conv_id, baseline_ai, timeout=30.0)
    expect(reply.get("sender_id") == vc_id, "reply sender is virtual contact", reply)
    content = reply.get("content") or ""
    expect(
        "notes/todo.md" in content and "回收站" in content,
        "persona final reply references workspace result",
        reply,
    )

    runs = req_json("GET", f"{base}/runs", token, None, 200)
    run = (runs.get("items") or [None])[0]
    expect(run is not None, "run exists", runs)
    expect(run.get("status") == "succeeded", "run succeeded", run)
    run_id = run["id"]
    events = req_json(
        "GET", f"{base}/runs/{run_id}/events?limit=200", token, None, 200
    )
    items = events.get("items") or []
    kinds = [e["kind"] for e in items]
    for kind in (
        "thought",
        "llm_request",
        "llm_response",
        "tool_call",
        "tool_result",
        "final",
    ):
        expect(kind in kinds, f"run event kind {kind} present", kinds)
    tool_calls = [
        (e["payload"].get("id"), e["payload"].get("tool"), e["payload"].get("args"))
        for e in items
        if e["kind"] == "tool_call"
    ]
    tools = [t[1] for t in tool_calls]
    for expected_tool in (
        "workspace_list",
        "workspace_mkdir",
        "workspace_write",
        "workspace_read",
        "workspace_edit",
        "workspace_move",
        "workspace_search",
        "workspace_stat",
        "workspace_delete",
    ):
        expect(expected_tool in tools, f"tool call {expected_tool} present", tools)
    escape_ids = [
        cid
        for cid, tool, args in tool_calls
        if tool == "workspace_read" and (args or {}).get("path") == "../etc/passwd"
    ]
    expect(escape_ids, "smoke CLI attempted a path escape tool call", tool_calls)
    escape_results = [
        e
        for e in items
        if e["kind"] == "tool_result" and e["payload"].get("id") in escape_ids
    ]
    expect(
        bool(escape_results)
        and escape_results[0]["payload"].get("ok") is False
        and "path_escape" in str(escape_results[0]["payload"].get("output")),
        "path escape rejected with path_escape",
        escape_results,
    )
    serialized = json.dumps(events)
    expect("sk-" not in serialized, "no provider key in run events", "")
    expect("SANDBOX_TOKEN" not in serialized, "no sandbox token in run events", "")

    logs = req_json(
        "GET", f"{base}/sandbox/logs?stream=pi&limit=300", token, None, 200
    )
    log_text = "\n".join(l.get("content", "") for l in logs.get("items") or [])
    expect(
        "workspace_write" in log_text and "tool_call" in log_text,
        "sandbox_logs(stream=pi) mirrors tool_call events",
        log_text[:500],
    )
    expect(
        "workspace_delete" in log_text and "tool_result" in log_text,
        "sandbox_logs(stream=pi) mirrors tool_result events",
        log_text[:500],
    )

    # Owner workspace panel: list + download + soft delete + path-escape rejection.
    listing = req_json("GET", f"{base}/workspace?recursive=true", token, None, 200)
    paths = [e["path"] for e in listing.get("entries") or []]
    expect("notes/users.json" in paths, "workspace listing shows generated json", paths)
    expect(listing.get("usage_bytes", 0) > 0, "workspace usage > 0", listing)
    expect(
        listing.get("quota_bytes") == 268435456,
        "workspace quota default 256MiB",
        listing,
    )
    status, content_bytes, _ = call(
        "GET", f"{base}/workspace/file?path=notes/users.json", token, raw=True
    )
    expect(
        status == 200 and b"Alice" in content_bytes,
        "workspace file download",
        (status, content_bytes[:200]),
    )
    status, body, _ = call(
        "GET", f"{base}/workspace/file?path=../etc/passwd", token
    )
    expect(
        status == 422 and body.get("error", {}).get("code") == "validation_error",
        "panel path escape rejected",
        (status, body),
    )
    deleted_entry = req_json(
        "DELETE", f"{base}/workspace?path=notes/users.json", token, None, 200
    )
    expect(
        deleted_entry.get("ok") is True
        and deleted_entry["output"].get("trashed") is True,
        "panel soft delete",
        deleted_entry,
    )

    # allow_tools=false: policy update -> smoke CLI replies without any tool calls.
    req_json(
        "PUT",
        f"{base}/policies/default",
        token,
        {"auto_reply": True, "allow_tools": False},
        200,
    )
    status, sent2, _ = call(
        "POST",
        f"/api/v1/conversations/{conv_id}/messages",
        token,
        {
            "client_msg_id": str(uuid.uuid4()),
            "content_type": "text",
            "content": "再帮我写个文件吧",
        },
    )
    expect(status == 201, "send allow_tools=false message", (status, sent2))
    reply2, _ = wait_ai_reply(token, conv_id, baseline_ai + 1, timeout=30.0)
    expect(
        "工具是关着的" in (reply2.get("content") or ""),
        "allow_tools=false reply is text-only",
        reply2,
    )
    runs2 = req_json("GET", f"{base}/runs", token, None, 200)
    run2 = (runs2.get("items") or [None])[0]
    events2 = req_json(
        "GET", f"{base}/runs/{run2['id']}/events?limit=200", token, None, 200
    )
    expect(
        all(
            e["kind"] not in ("tool_call", "tool_result")
            for e in events2.get("items") or []
        ),
        "allow_tools=false has no tool events",
        events2,
    )

    # Delete test virtual contact -> sandbox container + workspace removed.
    status, _, _ = call("DELETE", base, token)
    expect(status == 204, "delete test virtual contact", status)
    status, sandbox_after, _ = call("GET", f"{base}/sandbox", token)
    if status == 200:
        expect(
            sandbox_after.get("status") == "removed",
            "deleted contact sandbox is removed",
            sandbox_after,
        )
    print("SMOKE_OK", json.dumps({"vc_id": vc_id, "run_id": run_id}))


if __name__ == "__main__":
    if PHASE == "prepare":
        phase_prepare()
    elif PHASE == "smoke":
        phase_smoke()
    else:
        print("unknown PHASE", PHASE)
        sys.exit(2)
