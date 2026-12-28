#!/usr/bin/env python3
"""Deterministic smoke agent CLI for end-to-end tests (NOT the default runtime).

Implements the same `pi_ndjson` contract as `pi-cli` but instead of calling an
LLM it performs a fixed tool sequence against the host workspace tool layer:
list -> mkdir -> write -> read -> edit -> read -> write json -> search -> stat
-> soft delete -> path-escape attempt (must be rejected).

Used only when the worker is explicitly configured with
`PI_CLI_COMMAND=/opt/pi/smoke-agent-cli` (e.g. a temporary smoke worker in
production); it asserts prompt injection / allow_tools gating and never
fabricates a successful tool result without calling the gateway.
"""

import json
import os
import sys
import time
import urllib.error
import urllib.request

TOKEN = os.environ.get("SANDBOX_TOKEN", "")
GATEWAY_URL = (os.environ.get("GATEWAY_URL") or "").rstrip("/")
START = time.monotonic()


def emit(event):
    sys.stdout.write(json.dumps(event, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def fail(code, message):
    emit({"kind": "error", "code": code, "message": message, "retryable": False})
    sys.stderr.write(f"{code}: {message}\n")
    sys.stderr.flush()
    sys.exit(1)


def call_tool(step, tool, args):
    call_id = f"smoke-{step}"
    emit({"kind": "tool_call", "id": call_id, "tool": tool, "args": args})
    started = time.monotonic()
    payload = json.dumps({"tool": tool, "args": args}, ensure_ascii=False).encode("utf-8")
    req = urllib.request.Request(
        GATEWAY_URL + "/internal/sandbox/v1/tools/exec",
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Authorization": "Bearer " + TOKEN,
        },
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            body = json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as err:
        raw = err.read()
        try:
            body = json.loads(raw.decode("utf-8"))
        except Exception:
            body = {"ok": False, "error": {"code": "http_error", "message": str(err)}}
    except Exception as err:  # noqa: BLE001
        body = {"ok": False, "error": {"code": "gateway_unreachable", "message": str(err)}}
    ok = bool(body.get("ok"))
    output = body.get("output") if ok else body.get("error")
    output_text = output if isinstance(output, str) else json.dumps(output, ensure_ascii=False)
    emit(
        {
            "kind": "tool_result",
            "id": call_id,
            "tool": tool,
            "ok": ok,
            "output": output_text,
            "duration_ms": int((time.monotonic() - started) * 1000),
        }
    )
    return ok, output


def main():
    raw = sys.stdin.read()
    try:
        request = json.loads(raw)
    except Exception as err:  # noqa: BLE001
        fail("invalid_request", f"invalid PiRunRequest JSON: {err}")
    if not TOKEN or not GATEWAY_URL:
        fail("missing_env", "SANDBOX_TOKEN/GATEWAY_URL missing")

    system_prompt = request.get("system_prompt") or ""
    persona = (request.get("persona") or "").strip()
    if not persona or persona not in system_prompt:
        fail("prompt_injection_missing", "system_prompt does not include persona")
    if "创建者" not in system_prompt or "工具" not in system_prompt:
        fail("prompt_injection_missing", "system_prompt missing creator/tool guidance")
    if any(secret in system_prompt for secret in ("SANDBOX_TOKEN", "DATABASE_URL", "sk-")):
        fail("prompt_leak", "system_prompt leaked internal secret markers")

    tool_names = [t.get("name") for t in request.get("tools") or []]
    allow_tools = bool(request.get("allow_tools"))
    emit(
        {
            "kind": "llm_request",
            "model": "smoke-agent-cli",
            "message_count": len(request.get("messages") or []),
            "tools": tool_names,
        }
    )
    emit(
        {
            "kind": "llm_response",
            "finish_reason": "stop",
            "prompt_tokens": 1,
            "completion_tokens": 1,
        }
    )

    if not allow_tools:
        if tool_names != ["memory_search", "reply"]:
            fail("allow_tools_gating", f"expected baseline tools only, got {tool_names}")
        emit({"kind": "thought", "text": "工具已关闭，只用文字回复。"})
        emit({"kind": "final", "text": "现在工具是关着的，我先用文字陪你聊聊。"})
        return 0

    required = [
        "workspace_list",
        "workspace_read",
        "workspace_write",
        "workspace_edit",
        "workspace_mkdir",
        "workspace_move",
        "workspace_delete",
        "workspace_search",
        "workspace_stat",
    ]
    for name in required:
        if name not in tool_names:
            fail("tools_missing", f"request.tools missing {name}: {tool_names}")

    emit({"kind": "thought", "text": "按创建者指令整理工作区文件。"})

    ok, out = call_tool(1, "workspace_list", {"path": "", "recursive": True})
    if not ok:
        fail("step_failed", f"workspace_list failed: {out}")

    ok, out = call_tool(2, "workspace_mkdir", {"path": "notes"})
    if not ok:
        fail("step_failed", f"workspace_mkdir failed: {out}")

    todo = "TODO: 整理今日计划\nTODO: 回复消息\n"
    ok, out = call_tool(3, "workspace_write", {"path": "notes/todo.md", "content": todo})
    if not ok:
        fail("step_failed", f"workspace_write failed: {out}")

    ok, out = call_tool(4, "workspace_read", {"path": "notes/todo.md"})
    if not ok or "整理今日计划" not in str((out or {}).get("content", "")):
        fail("step_failed", f"workspace_read mismatch: {out}")

    ok, out = call_tool(
        5,
        "workspace_edit",
        {
            "path": "notes/todo.md",
            "old": "TODO:",
            "new": "DONE:",
            "replace_all": True,
        },
    )
    if not ok:
        fail("step_failed", f"workspace_edit failed: {out}")

    ok, out = call_tool(
        6, "workspace_read", {"path": "notes/todo.md", "range": {"offset": 0, "length": 32}}
    )
    if not ok or "DONE:" not in str((out or {}).get("content", "")):
        fail("step_failed", f"workspace_read after edit mismatch: {out}")

    data = {"users": [{"name": "Alice", "score": 90}, {"name": "Bob", "score": 85}]}
    ok, out = call_tool(
        7,
        "workspace_write",
        {"path": "notes/data.json", "content": json.dumps(data, ensure_ascii=False)},
    )
    if not ok:
        fail("step_failed", f"workspace_write json failed: {out}")

    ok, out = call_tool(
        8,
        "workspace_move",
        {"from": "notes/data.json", "to": "notes/users.json", "overwrite": True},
    )
    if not ok:
        fail("step_failed", f"workspace_move failed: {out}")

    ok, out = call_tool(9, "workspace_search", {"query": "DONE", "glob": "**/*.md"})
    if not ok or len((out or {}).get("matches") or []) < 2:
        fail("step_failed", f"workspace_search mismatch: {out}")

    ok, out = call_tool(10, "workspace_stat", {"path": "notes/users.json"})
    if not ok or (out or {}).get("kind") != "file":
        fail("step_failed", f"workspace_stat mismatch: {out}")

    ok, out = call_tool(11, "workspace_delete", {"path": "notes/todo.md"})
    if not ok or not (out or {}).get("trashed"):
        fail("step_failed", f"workspace_delete failed: {out}")

    # Path-escape attempt must be rejected by the host tool layer.
    ok, out = call_tool(12, "workspace_read", {"path": "../etc/passwd"})
    if ok or (out or {}).get("code") != "path_escape":
        fail("path_escape_not_blocked", f"expected path_escape, got {out}")

    ok, out = call_tool(13, "workspace_list", {"path": "", "recursive": True})
    if not ok:
        fail("step_failed", f"final workspace_list failed: {out}")

    emit(
        {
            "kind": "final",
            "text": "都办好啦：notes/todo.md 已经改好并放进回收站，notes/users.json 也生成了。",
        }
    )
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except SystemExit:
        raise
    except Exception as exc:  # noqa: BLE001
        fail("smoke_cli_crashed", f"smoke agent CLI crashed: {exc}")
