#!/usr/bin/env python3
"""ZakChat P3 邮箱验证码 / 找回密码 契约测试（无第三方依赖）。

用法（MAIL_ENABLED=false 或 true 均可自动适配）：
  API_BASE=http://127.0.0.1:8080 python3 app/scripts/p3_email_code_contract_test.py

如需验证完整成功链路（验证码会真实/经 mock Resend 发送），提供对应邮箱收到的验证码：
  REGISTER_EMAIL=newuser@qq.com REGISTER_CODE=123456 \
  RESET_EMAIL=newuser@qq.com RESET_CODE=654321 \
  API_BASE=http://127.0.0.1:8080 python3 app/scripts/p3_email_code_contract_test.py

可选：
  TEST_CODE_ATTEMPTS=1  额外验证 5 次错误尝试后返回 code_too_many_attempts（会多发一封验证码邮件）

覆盖契约（docs/openapi.yaml）：
  - POST /api/v1/auth/email-code {email, purpose: register|reset_password}
      -> 202 {sent, expires_in, resend_after}；60s 冷却 429 rate_limited + Retry-After + details.retry_after
  - MAIL_ENABLED=true: POST /api/v1/auth/register 必须带 code（code_required / code_invalid / code_expired /
      code_too_many_attempts）；重复邮箱 409 email_taken
  - MAIL_ENABLED=false: email-code/forgot 返回 503 mail_disabled，注册无需 code（兼容模式）
  - POST /api/v1/auth/password/forgot {email} -> 202（防枚举）
  - POST /api/v1/auth/password/reset {email, code, new_password} -> 204；成功后旧密码失败、新密码可登录
"""
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request
import uuid

BASE = os.environ.get("API_BASE", "http://127.0.0.1:8080").rstrip("/")
# 可选：本地 mock Resend 日志路径（每行 {"path","authorization","body":{to,from,subject,html,text}}），
# 设置后脚本会自动从最近一封邮件中提取 6 位验证码跑通成功链路，并校验 Resend 请求字段。
MOCK_MAIL_LOG = os.environ.get("MOCK_MAIL_LOG", "")
DEVICE = {
    "device_id": "dev-contract-" + uuid.uuid4().hex[:8],
    "platform": "android",
    "name": "Contract Test",
    "app_version": "0.2.0",
}
CODE_ERRORS = {"code_invalid", "code_expired", "code_too_many_attempts"}
PASS_COUNT = 0
SKIP_COUNT = 0


def call(method, path, token=None, body=None):
    data = json.dumps(body).encode() if body is not None else None
    headers = {"Accept": "application/json"}
    if body is not None:
        headers["Content-Type"] = "application/json"
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(BASE + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=20) as resp:
            raw = resp.read()
            parsed = None
            if raw:
                try:
                    parsed = json.loads(raw)
                except Exception:
                    parsed = raw.decode(errors="replace")
            return resp.status, parsed, {k.lower(): v for k, v in resp.headers.items()}
    except urllib.error.HTTPError as err:
        raw = err.read()
        try:
            parsed = json.loads(raw)
        except Exception:
            parsed = raw.decode(errors="replace")
        return err.code, parsed, {k.lower(): v for k, v in err.headers.items()}


def err_code(body):
    if isinstance(body, dict) and isinstance(body.get("error"), dict):
        return body["error"].get("code")
    return None


def err_details(body):
    if isinstance(body, dict) and isinstance(body.get("error"), dict):
        return body["error"].get("details") or {}
    return {}


def expect(cond, msg, extra=None):
    global PASS_COUNT
    if not cond:
        print("FAIL:", msg, extra if extra is not None else "")
        sys.exit(1)
    PASS_COUNT += 1
    print("PASS:", msg)


def skip(msg):
    global SKIP_COUNT
    SKIP_COUNT += 1
    print("SKIP:", msg)


def mock_wait_code(email, timeout=6.0):
    """从本地 mock Resend 日志等待并提取发给 email 的最新 6 位验证码；返回 (record, code)。"""
    deadline = time.time() + timeout
    while time.time() < deadline:
        lines = []
        try:
            with open(MOCK_MAIL_LOG, "r", encoding="utf-8") as fh:
                lines = [ln for ln in fh.read().splitlines() if ln.strip()]
        except FileNotFoundError:
            lines = []
        for line in reversed(lines):
            try:
                rec = json.loads(line)
            except Exception:
                continue
            body = rec.get("body") or {}
            to = body.get("to")
            to_text = ",".join(to) if isinstance(to, list) else str(to or "")
            if email.lower() not in to_text.lower():
                continue
            text = body.get("text") or ""
            html = body.get("html") or ""
            m = re.search(r"(?<!\d)(\d{6})(?!\d)", text) or re.search(r"(?<!\d)(\d{6})(?!\d)", html)
            if m:
                return rec, m.group(1)
        time.sleep(0.2)
    return None, None


def main():
    suffix = os.environ.get("SUFFIX", str(int(time.time())))
    email = os.environ.get("REGISTER_EMAIL") or f"p3code{suffix}@qq.com"
    password = "password123"
    new_password = os.environ.get("NEW_PASSWORD", "newpassword456")
    reset_probe = f"p3resetprobe{suffix}@qq.com"
    forgot_probe = f"p3forgotprobe{suffix}@qq.com"
    attempts_email = f"p3attempts{suffix}@qq.com"

    # 0) 探测 MAIL_ENABLED：email-code(register) 返回 202 或 503 mail_disabled
    status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": email, "purpose": "register"})
    mail_enabled = not (status == 503 and err_code(body) == "mail_disabled")

    if not mail_enabled:
        print("INFO: server MAIL_ENABLED=false (mail_disabled mode)")
        status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": email, "purpose": "reset_password"})
        expect(status == 503 and err_code(body) == "mail_disabled", "email-code(reset_password) -> 503 mail_disabled", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/password/forgot", body={"email": forgot_probe})
        expect(status == 503 and err_code(body) == "mail_disabled", "password/forgot -> 503 mail_disabled", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/register", body={
            "email": email, "password": password, "display_name": "Code Test", "device": DEVICE,
        })
        expect(status == 201 and body.get("access_token"), "register without code -> 201 (MAIL_ENABLED=false)", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/password/reset", body={
            "email": email, "code": "000000", "new_password": new_password,
        })
        expect(status == 400 and err_code(body) in CODE_ERRORS, "password/reset wrong code -> code_invalid/code_expired", (status, body))
        print(f"ALL EMAIL-CODE CONTRACT CHECKS PASSED (mail disabled mode; passed={PASS_COUNT}, skipped={SKIP_COUNT})")
        return

    # 1) MAIL_ENABLED=true：email-code(register) → 202 {sent, expires_in, resend_after}
    expect(status == 202, "POST /auth/email-code(register) -> 202", (status, body))
    expect(isinstance(body, dict) and body.get("sent") in (True, False) and body.get("expires_in") == 600 and body.get("resend_after") == 60,
           "email-code response {sent, expires_in=600, resend_after=60}", body)

    register_code = os.environ.get("REGISTER_CODE", "").strip()
    if MOCK_MAIL_LOG and not register_code:
        rec, mail_code = mock_wait_code(email)
        expect(rec is not None and mail_code is not None, "mock Resend received register verification email", (email, rec is not None))
        mail_body = rec.get("body") or {}
        expect(rec.get("path") == "/emails" and str(rec.get("authorization") or "").startswith("Bearer "),
               "Resend request path=/emails + Bearer key", (rec.get("path"), rec.get("authorization")))
        expect(bool(mail_body.get("to")) and bool(mail_body.get("from")) and bool(mail_body.get("subject"))
               and bool(mail_body.get("html")) and bool(mail_body.get("text")) and mail_code in (mail_body.get("text") or ""),
               "Resend payload has to/from/subject/html/text + 6-digit code", (mail_body.get("subject"), mail_body.get("from")))
        register_code = mail_code

    # 2) 同邮箱 60s 冷却 → 429 rate_limited + Retry-After + details.retry_after
    status, body, headers = call("POST", "/api/v1/auth/email-code", body={"email": email, "purpose": "register"})
    expect(status == 429 and err_code(body) == "rate_limited", "email-code cooldown -> 429 rate_limited", (status, body))
    retry_header = headers.get("retry-after")
    retry_detail = err_details(body).get("retry_after")
    expect(retry_header is not None and retry_detail is not None,
           "rate_limited carries Retry-After header + details.retry_after", (retry_header, retry_detail, body))

    # 3) 非白名单域名 → 400 email_domain_not_allowed
    status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": "x@not-allowed.example", "purpose": "register"})
    expect(status == 400 and err_code(body) == "email_domain_not_allowed",
           "email-code rejects disallowed domain -> email_domain_not_allowed", (status, body))

    # 4) reset_password 防枚举：未注册邮箱也 202 且字段一致
    status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": reset_probe, "purpose": "reset_password"})
    expect(status == 202 and body.get("sent") is True and body.get("expires_in") == 600,
           "email-code(reset_password) unregistered -> 202 anti-enumeration", (status, body))

    # 5) password/forgot → 202 防枚举
    status, body, _ = call("POST", "/api/v1/auth/password/forgot", body={"email": forgot_probe})
    expect(status == 202 and body.get("sent") is True and body.get("resend_after") == 60,
           "POST /auth/password/forgot -> 202 anti-enumeration", (status, body))

    # 6) register 无 code → 400 code_required；错误 code → code_invalid
    status, body, _ = call("POST", "/api/v1/auth/register", body={
        "email": email, "password": password, "display_name": "Code Test", "device": DEVICE,
    })
    expect(status == 400 and err_code(body) == "code_required", "register without code -> 400 code_required", (status, body))

    status, body, _ = call("POST", "/api/v1/auth/register", body={
        "email": email, "password": password, "display_name": "Code Test", "device": DEVICE, "code": "000000",
    })
    expect(status == 400 and err_code(body) in CODE_ERRORS,
           "register wrong code -> code_invalid/code_expired/code_too_many_attempts", (status, body))

    # 7) 可选：5 次错误尝试后 code_too_many_attempts
    if os.environ.get("TEST_CODE_ATTEMPTS") == "1":
        status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": attempts_email, "purpose": "register"})
        expect(status == 202, "email-code for attempts test -> 202", (status, body))
        last = None
        for _ in range(5):
            status, body, _ = call("POST", "/api/v1/auth/register", body={
                "email": attempts_email, "password": password, "display_name": "Attempts", "device": DEVICE, "code": "000000",
            })
            last = (status, err_code(body))
            expect(status == 400 and err_code(body) == "code_invalid", "attempt wrong code -> code_invalid", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/register", body={
            "email": attempts_email, "password": password, "display_name": "Attempts", "device": DEVICE, "code": "000000",
        })
        expect(status == 400 and err_code(body) == "code_too_many_attempts",
               "6th attempt -> code_too_many_attempts", (status, body))
    else:
        skip("code_too_many_attempts (set TEST_CODE_ATTEMPTS=1 to run)")

    # 8) 重置密码：未知邮箱/错误验证码 → code_invalid / code_expired
    status, body, _ = call("POST", "/api/v1/auth/password/reset", body={
        "email": reset_probe, "code": "000000", "new_password": new_password,
    })
    expect(status == 400 and err_code(body) in CODE_ERRORS,
           "password/reset wrong code -> code_invalid/code_expired", (status, body))

    # 9) 完整成功链路（真实邮箱验证码或本地 mock Resend 日志自动提取）
    if register_code:
        status, body, _ = call("POST", "/api/v1/auth/register", body={
            "email": email, "password": password, "display_name": "Code Test",
            "device": DEVICE, "code": register_code,
        })
        expect(status == 201 and body.get("access_token") and body["user"].get("email") == email.lower(),
               "register with real code -> 201 TokenPair", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/register", body={
            "email": email, "password": password, "display_name": "Code Test",
            "device": DEVICE, "code": register_code,
        })
        expect(status == 409 and err_code(body) == "email_taken", "duplicate register -> 409 email_taken", (status, body))
    else:
        skip("register success path (set REGISTER_EMAIL + REGISTER_CODE to run)")

    reset_email = os.environ.get("RESET_EMAIL", "").strip()
    reset_code = os.environ.get("RESET_CODE", "").strip()
    if MOCK_MAIL_LOG and reset_email and not reset_code:
        status, body, _ = call("POST", "/api/v1/auth/password/forgot", body={"email": reset_email})
        if status == 202:
            rec, mail_code = mock_wait_code(reset_email)
            expect(rec is not None and mail_code is not None, "mock Resend received reset verification email", (reset_email, rec is not None))
            reset_code = mail_code
        else:
            print("INFO: forgot for RESET_EMAIL returned", status, body)
    if reset_email and reset_code:
        status, body, _ = call("POST", "/api/v1/auth/password/reset", body={
            "email": reset_email, "code": reset_code, "new_password": new_password,
        })
        expect(status == 204, "password/reset with real code -> 204", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/login", body={
            "email": reset_email, "password": password, "device": DEVICE,
        })
        expect(status == 401 and err_code(body) == "invalid_credentials", "old password rejected after reset", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/login", body={
            "email": reset_email, "password": new_password, "device": DEVICE,
        })
        expect(status == 200 and body.get("access_token"), "login with new password -> 200", (status, body))
    else:
        skip("password reset success path (set RESET_EMAIL + RESET_CODE to run)")

    print(f"ALL EMAIL-CODE / PASSWORD-RESET CONTRACT CHECKS PASSED (mail enabled mode; passed={PASS_COUNT}, skipped={SKIP_COUNT})")


if __name__ == "__main__":
    main()
