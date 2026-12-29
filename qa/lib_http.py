#!/usr/bin/env python3
"""ZakChat QA 公共 HTTP 工具（仅 Python 标准库）。

用途：`qa/smoke_a_leg.py`、`qa/smoke_b_leg.py` 与后续 WP 验收脚本共用。
约束：
- 不写死任何真实密钥/生产密码；测试账号与数据由每次运行随机生成；
- 默认只允许本地/测试环境（`QA_BASE_URL` 默认 http://127.0.0.1:8080）；
- 对生产 82.156.99.214 默认拒绝运行，必须显式设置 `QA_ALLOW_PROD=1` 并有意识地承担清理责任。
"""
from __future__ import annotations

import hashlib
import json
import os
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

PROD_HOSTS = {"82.156.99.214"}
DEFAULT_PASSWORD = "QaPassw0rd!2026"


def base_url() -> str:
    raw = os.environ.get("QA_BASE_URL", "http://127.0.0.1:8080").rstrip("/")
    host = urllib.parse.urlparse(raw).hostname or ""
    if host in PROD_HOSTS and os.environ.get("QA_ALLOW_PROD") != "1":
        raise SystemExit(
            "QA 安全保护：拒绝默认写入生产环境 %s。请改用 dev/staging 的 QA_BASE_URL；"
            "确需对生产只读/专用测试账号执行时显式设置 QA_ALLOW_PROD=1 并自行清理。" % raw
        )
    return raw


def suffix() -> str:
    return os.environ.get("QA_SUFFIX") or (time.strftime("%m%d%H%M") + uuid.uuid4().hex[:5])


def call(method, path, token=None, body=None, raw=False, headers=None, timeout=30, base=None):
    """返回 (status, payload, headers)。网络错误 status=0、payload={"error": str}。"""
    base = base or base_url()
    url = base + path if path.startswith("/") else path
    hdrs = dict(headers or {})
    data = None
    if body is not None:
        data = json.dumps(body).encode("utf-8")
        hdrs.setdefault("Content-Type", "application/json")
    if token:
        hdrs["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, headers=hdrs, method=method)
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            payload = resp.read()
            low = {k.lower(): v for k, v in resp.headers.items()}
            if raw:
                return resp.status, payload, low
            if not payload:
                return resp.status, None, low
            ctype = (resp.headers.get("Content-Type") or "").lower()
            if "json" in ctype:
                return resp.status, json.loads(payload.decode("utf-8")), low
            return resp.status, payload, low
    except urllib.error.HTTPError as e:
        payload = e.read()
        try:
            parsed = json.loads(payload.decode("utf-8")) if payload else None
        except Exception:
            parsed = payload.decode("utf-8", errors="replace")
        return e.code, parsed, {k.lower(): v for k, v in e.headers.items()}
    except Exception as e:  # 网络/超时
        return 0, {"error": f"{type(e).__name__}: {e}"}, {}


def put_raw(url, data: bytes, headers=None, timeout=60):
    hdrs = dict(headers or {})
    req = urllib.request.Request(url, data=data, headers=hdrs, method="PUT")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return resp.status, {k.lower(): v for k, v in resp.headers.items()}
    except urllib.error.HTTPError as e:
        return e.code, {k.lower(): v for k, v in e.headers.items()}
    except Exception as e:
        return 0, {"error": str(e)}


def get_raw(url, headers=None, timeout=30):
    req = urllib.request.Request(url, headers=dict(headers or {}), method="GET")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return resp.status, resp.read(), {k.lower(): v for k, v in resp.headers.items()}
    except urllib.error.HTTPError as e:
        payload = e.read()
        return e.code, payload, {k.lower(): v for k, v in e.headers.items()}
    except Exception as e:
        return 0, str(e).encode(), {}


def err_code(payload):
    if isinstance(payload, dict):
        err = payload.get("error")
        if isinstance(err, dict):
            return err.get("code")
    return None


class Reporter:
    """统一 PASS/FAIL/SKIP/PENDING 记录器。

    `pending=True` 表示该断言对应尚未合入的 WP 缺口：当前失败记为 PENDING（不计入退出码），
    `--strict` / `QA_STRICT=1`（WP 交付 Gate）时按 FAIL 计。
    """

    def __init__(self, name: str):
        self.name = name
        self.strict = "--strict" in sys.argv or os.environ.get("QA_STRICT") == "1"
        self.results = []

    def check(self, cond, name, detail=None, pending=False):
        if cond:
            status = "PASS"
        elif pending and not self.strict:
            status = "PENDING"
        else:
            status = "FAIL"
        self.results.append((status, name, detail))
        line = f"[{status}] {name}"
        if status != "PASS" and detail is not None:
            text = json.dumps(detail, ensure_ascii=False) if not isinstance(detail, str) else detail
            line += f" :: {text[:500]}"
        print(line)
        return bool(cond)

    def skip(self, name, reason=""):
        self.results.append(("SKIP", name, reason))
        print(f"[SKIP] {name}" + (f" :: {reason}" if reason else ""))

    def summary(self):
        counts = {}
        for status, _, _ in self.results:
            counts[status] = counts.get(status, 0) + 1
        print(
            f"\n== {self.name}: PASS={counts.get('PASS',0)} FAIL={counts.get('FAIL',0)} "
            f"PENDING={counts.get('PENDING',0)} SKIP={counts.get('SKIP',0)} "
            f"strict={'on' if self.strict else 'off'}"
        )
        return 0 if counts.get("FAIL", 0) == 0 else 1


def device_input(device_id: str):
    return {"device_id": device_id, "platform": "android", "name": "QA Worker", "app_version": "0.1.7"}


def register(base, username, display_name, password=DEFAULT_PASSWORD, email=None, code=None, device_id=None):
    device_id = device_id or f"qa-{username}-{suffix()}"
    body = {"password": password, "display_name": display_name, "device": device_input(device_id)}
    if email:
        body["email"] = email
        if code:
            body["code"] = code
    else:
        body["username"] = username
    status, payload, headers = call("POST", "/api/v1/auth/register", body=body, base=base)
    return status, payload, headers, device_id


def login(base, identifier, password=DEFAULT_PASSWORD, device_id=None):
    device_id = device_id or f"qa-login-{suffix()}"
    body = {"identifier": identifier, "password": password, "device": device_input(device_id)}
    status, payload, headers = call("POST", "/api/v1/auth/login", body=body, base=base)
    return status, payload, headers, device_id


# 1x1 PNG（仅用于上传/展示链路，不含任何用户数据）
PNG_1X1 = bytes.fromhex(
    "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489"
    "0000000d49444154789c6360000000020001e221bc330000000049454e44ae426082"
)


def upload_media(base, token, purpose, filename, mime_type, data: bytes, width=None, height=None):
    """完整上传链路：申请 → 预签名 PUT → complete。返回 (ok, attachment_dict_or_error)。"""
    sha = hashlib.sha256(data).hexdigest()
    status, payload, _ = call(
        "POST",
        "/api/v1/media/uploads",
        token=token,
        body={
            "purpose": purpose,
            "filename": filename,
            "mime_type": mime_type,
            "size_bytes": len(data),
            "sha256": sha,
        },
        base=base,
    )
    if status not in (200, 201) or not isinstance(payload, dict):
        return False, {"stage": "create_upload", "status": status, "payload": payload}
    headers = {}
    for h in payload.get("headers") or []:
        headers[h.get("name")] = h.get("value")
    headers.setdefault("Content-Type", mime_type)
    put_status, _ = put_raw(payload["upload_url"], data, headers=headers)
    if put_status not in (200, 201, 204):
        return False, {"stage": "put", "status": put_status, "upload_url": payload.get("upload_url")}
    complete_body = {"sha256": sha}
    if width is not None:
        complete_body["width"] = width
    if height is not None:
        complete_body["height"] = height
    status, att, _ = call(
        "POST",
        f"/api/v1/media/uploads/{payload['attachment_id']}/complete",
        token=token,
        body=complete_body,
        base=base,
    )
    if status not in (200, 201) or not isinstance(att, dict):
        return False, {"stage": "complete", "status": status, "payload": att}
    att.setdefault("id", payload["attachment_id"])
    return True, att


def new_uuid():
    return str(uuid.uuid4())
