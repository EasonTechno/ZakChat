#!/usr/bin/env python3
"""ZakChat P3 邮箱验证码 / 找回密码 契约测试（无第三方依赖）。

用法：
  API_BASE=http://127.0.0.1:8080 python3 app/scripts/p3_email_code_contract_test.py

如需验证完整成功链路（服务端会真实发送验证码邮件），提供邮箱收到的验证码：
  REGISTER_EMAIL=newuser@qq.com REGISTER_CODE=123456 \
  RESET_EMAIL=newuser@qq.com RESET_CODE=654321 \
  API_BASE=http://127.0.0.1:8080 python3 app/scripts/p3_email_code_contract_test.py

覆盖契约：
  - POST /api/v1/auth/email-code {email, purpose: register|reset_password}
      -> 202 {sent, expires_in, resend_after}
  - POST /api/v1/auth/register {email, password, display_name?, device, code}
      -> 错误 code_invalid / code_expired / code_too_many_attempts（或 validation_error）
  - POST /api/v1/auth/password/forgot {email}     -> 2xx
  - POST /api/v1/auth/password/reset {email, code, new_password}
      -> 错误 code_invalid / code_expired / code_too_many_attempts；成功后可新密码登录、旧密码失败
"""
import json
import os
import sys
import time
import urllib.error
import urllib.request
import uuid

BASE = os.environ.get("API_BASE", "http://127.0.0.1:8080").rstrip("/")
DEVICE = {
    "device_id": "dev-contract-" + uuid.uuid4().hex[:8],
    "platform": "android",
    "name": "Contract Test",
    "app_version": "0.2.0",
}
CODE_ERRORS = {"code_invalid", "code_expired", "code_too_many_attempts"}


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
            return resp.status, parsed, dict(resp.headers)
    except urllib.error.HTTPError as err:
        raw = err.read()
        try:
            parsed = json.loads(raw)
        except Exception:
            parsed = raw.decode(errors="replace")
        return err.code, parsed, dict(err.headers)


def err_code(body):
    if isinstance(body, dict) and isinstance(body.get("error"), dict):
        return body["error"].get("code")
    return None


def expect(cond, msg, extra=None):
    if not cond:
        print("FAIL:", msg, extra if extra is not None else "")
        sys.exit(1)
    print("PASS:", msg)


def main():
    suffix = os.environ.get("SUFFIX", str(int(time.time())))
    email = os.environ.get("REGISTER_EMAIL") or f"p3code{suffix}@qq.com"
    reset_email = os.environ.get("RESET_EMAIL") or email
    password = "password123"
    new_password = os.environ.get("NEW_PASSWORD", "newpassword456")

    # 1) email-code: register purpose → 202 {sent, expires_in, resend_after}
    status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": email, "purpose": "register"})
    if status == 429:
        # 重发冷却命中也是契约允许的（rate_limited），换一个邮箱再验证 202 结构
        email = f"p3code{suffix}b@qq.com"
        status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": email, "purpose": "register"})
    expect(status == 202, "POST /auth/email-code(register) -> 202", (status, body))
    expect(isinstance(body, dict) and "sent" in body and "expires_in" in body and "resend_after" in body,
           "email-code response has sent/expires_in/resend_after", body)

    # 2) email-code: reset_password purpose → 202
    status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": reset_email, "purpose": "reset_password"})
    expect(status in (202, 429), "POST /auth/email-code(reset_password) -> 202/429", (status, body))

    # 3) email-code: 非法域名/格式应返回 400 email_domain_not_allowed 或 422 validation_error
    status, body, _ = call("POST", "/api/v1/auth/email-code", body={"email": "x@not-allowed.example", "purpose": "register"})
    expect(status in (400, 422) and err_code(body) in ("email_domain_not_allowed", "validation_error"),
           "email-code rejects disallowed domain/invalid email", (status, body))

    # 4) register 无 code / 错误 code → code_invalid / code_expired（或 validation_error）
    status, body, _ = call("POST", "/api/v1/auth/register", body={
        "email": email, "password": password, "display_name": "Code Test", "device": DEVICE,
    })
    expect(status in (400, 422) and err_code(body) in (CODE_ERRORS | {"validation_error"}),
           "register without code rejected", (status, body))

    status, body, _ = call("POST", "/api/v1/auth/register", body={
        "email": email, "password": password, "display_name": "Code Test", "device": DEVICE, "code": "000000",
    })
    expect(status in (400, 422) and err_code(body) in CODE_ERRORS,
           "register with wrong code -> code_invalid/code_expired/code_too_many_attempts", (status, body))

    # 5) password/forgot → 2xx（不泄露账号是否存在）
    status, body, _ = call("POST", "/api/v1/auth/password/forgot", body={"email": reset_email})
    expect(200 <= status < 300, "POST /auth/password/forgot -> 2xx", (status, body))

    # 6) password/reset 错误验证码 → code_invalid / code_expired（或 validation_error）
    status, body, _ = call("POST", "/api/v1/auth/password/reset", body={
        "email": reset_email, "code": "000000", "new_password": new_password,
    })
    expect(status in (400, 422) and err_code(body) in (CODE_ERRORS | {"validation_error"}),
           "password/reset with wrong code rejected", (status, body))

    # 7) 完整成功链路（需要真实邮箱验证码）
    register_code = os.environ.get("REGISTER_CODE", "").strip()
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
        print("SKIP: register success path (set REGISTER_EMAIL + REGISTER_CODE to run)")

    reset_code = os.environ.get("RESET_CODE", "").strip()
    if reset_code:
        status, body, _ = call("POST", "/api/v1/auth/password/reset", body={
            "email": reset_email, "code": reset_code, "new_password": new_password,
        })
        expect(200 <= status < 300, "password/reset with real code -> 2xx", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/login", body={
            "email": reset_email, "password": password, "device": DEVICE,
        })
        expect(status == 401 and err_code(body) == "invalid_credentials", "old password rejected", (status, body))
        status, body, _ = call("POST", "/api/v1/auth/login", body={
            "email": reset_email, "password": new_password, "device": DEVICE,
        })
        expect(status == 200 and body.get("access_token"), "login with new password -> 200", (status, body))
    else:
        print("SKIP: password reset success path (set RESET_EMAIL + RESET_CODE to run)")

    print("ALL EMAIL-CODE / PASSWORD-RESET CONTRACT CHECKS PASSED")


if __name__ == "__main__":
    main()
