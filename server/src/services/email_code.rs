//! Email verification codes for registration and password reset.
//!
//! - 6-digit numeric codes generated with `rand::thread_rng` (CSPRNG).
//! - Only SHA-256 hashes are stored (`email_codes.code_hash`).
//! - TTL 10 minutes, single use, max 5 verification attempts.
//! - Sending limits: same email 60s cooldown, max 10/hour per email, optional
//!   per-IP hourly limit (from `X-Forwarded-For` / `X-Real-IP`).
//! - For `reset_password`, unknown/virtual/deleted emails get the same 202
//!   response and a stored decoy code row (so cooldown/hourly limits behave
//!   identically), but no email is sent — preventing account enumeration.

use chrono::{Duration, Utc};
use rand::Rng;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::email_code::{EmailCode, EmailCodePurpose};
use crate::services::auth::sha256_hex;
use crate::services::mail::{verification_email, EmailSendError};
use crate::state::AppState;
use crate::validation::{email_domain, normalize_email, validate_password};

pub const CODE_TTL_SECS: i64 = 600;
pub const RESEND_COOLDOWN_SECS: i64 = 60;
pub const MAX_CODES_PER_HOUR: i64 = 10;
pub const MAX_CODES_PER_IP_HOUR: i64 = 30;
pub const MAX_ATTEMPTS: i32 = 5;

#[derive(Debug, Clone, Deserialize)]
pub struct SendEmailCodeRequest {
    pub email: String,
    pub purpose: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EmailCodeResponse {
    pub sent: bool,
    pub expires_in: u64,
    pub resend_after: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ForgotPasswordRequest {
    pub email: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ResetPasswordRequest {
    pub email: String,
    pub code: String,
    pub new_password: String,
}

fn code_invalid() -> AppError {
    AppError::bad_request_code("code_invalid", "验证码错误或无效")
}

fn code_expired() -> AppError {
    AppError::bad_request_code("code_expired", "验证码已过期，请重新获取")
}

fn code_too_many_attempts() -> AppError {
    AppError::bad_request_code("code_too_many_attempts", "验证码尝试次数过多，请重新获取")
}

fn generate_code() -> String {
    format!("{:06}", rand::thread_rng().gen_range(0..1_000_000u32))
}

pub async fn send_email_code(
    state: &AppState,
    req: SendEmailCodeRequest,
    ip: Option<String>,
) -> AppResult<EmailCodeResponse> {
    send_email_code_at(state, req, ip, Utc::now()).await
}

pub async fn send_email_code_at(
    state: &AppState,
    req: SendEmailCodeRequest,
    ip: Option<String>,
    now: chrono::DateTime<Utc>,
) -> AppResult<EmailCodeResponse> {
    let email = normalize_email(&req.email)?;
    let purpose = EmailCodePurpose::parse(&req.purpose).ok_or_else(|| {
        AppError::validation("purpose", "purpose 必须是 register 或 reset_password")
    })?;
    if !state.config.mail_enabled {
        return Err(AppError::unavailable_code(
            "mail_disabled",
            "邮箱验证码服务未启用",
        ));
    }

    let deliverable = match purpose {
        EmailCodePurpose::Register => {
            let domain = email_domain(&email);
            if !state
                .config
                .auth_email_domains
                .iter()
                .any(|allowed| allowed == domain)
            {
                return Err(AppError::bad_request_code(
                    "email_domain_not_allowed",
                    format!(
                        "仅支持主流邮箱域名（{}）",
                        state.config.auth_email_domains.join("、")
                    ),
                ));
            }
            if state.repos.users.find_by_email(&email).await?.is_some() {
                return Err(AppError::conflict("email_taken", "邮箱已被注册"));
            }
            true
        }
        EmailCodePurpose::ResetPassword => match state.repos.users.find_by_email(&email).await? {
            Some(user) => !user.is_virtual && user.deleted_at.is_none(),
            None => false,
        },
    };

    check_send_rate_limits(state, &email, ip.as_deref(), now).await?;

    let code = generate_code();
    let record = EmailCode {
        id: Uuid::new_v4(),
        email: email.clone(),
        purpose,
        code_hash: sha256_hex(&code),
        expires_at: now + Duration::seconds(CODE_TTL_SECS),
        attempts: 0,
        consumed_at: None,
        ip: ip.clone(),
        created_at: now,
    };
    let saved = state.repos.email_codes.create_code(record).await?;
    if deliverable {
        let message = verification_email(&email, purpose, &code, (CODE_TTL_SECS / 60) as u64);
        if let Err(err) = state.email_sender.send(&message).await {
            // Invalidate the undelivered code and keep rate-limit accounting.
            let _ = state.repos.email_codes.consume_code(saved.id, now).await;
            return Err(map_send_error(err));
        }
    }
    Ok(EmailCodeResponse {
        sent: true,
        expires_in: CODE_TTL_SECS as u64,
        resend_after: RESEND_COOLDOWN_SECS as u64,
    })
}

pub async fn forgot_password(
    state: &AppState,
    req: ForgotPasswordRequest,
    ip: Option<String>,
) -> AppResult<EmailCodeResponse> {
    let email = normalize_email(&req.email)?;
    send_email_code(
        state,
        SendEmailCodeRequest {
            email,
            purpose: EmailCodePurpose::ResetPassword.as_str().to_string(),
        },
        ip,
    )
    .await
}

async fn check_send_rate_limits(
    state: &AppState,
    email: &str,
    ip: Option<&str>,
    now: chrono::DateTime<Utc>,
) -> AppResult<()> {
    if let Some(latest) = state.repos.email_codes.latest_code_for_email(email).await? {
        let elapsed = (now - latest.created_at).num_seconds();
        if elapsed < RESEND_COOLDOWN_SECS {
            let retry_after = (RESEND_COOLDOWN_SECS - elapsed).max(1) as u64;
            return Err(AppError::rate_limited(
                retry_after,
                "验证码发送过于频繁，请稍后重试",
            ));
        }
    }
    let since_hour = now - Duration::hours(1);
    let recent = state
        .repos
        .email_codes
        .list_codes_since(email, since_hour)
        .await?;
    if recent.len() as i64 >= MAX_CODES_PER_HOUR {
        let oldest = recent[0].created_at;
        let retry_after = (3600 - (now - oldest).num_seconds()).max(1) as u64;
        return Err(AppError::rate_limited(
            retry_after,
            "该邮箱每小时验证码发送次数已达上限",
        ));
    }
    if let Some(ip) = ip {
        let count = state
            .repos
            .email_codes
            .count_codes_for_ip_since(ip, since_hour)
            .await?;
        if count >= MAX_CODES_PER_IP_HOUR {
            return Err(AppError::rate_limited(
                3600,
                "当前 IP 请求过于频繁，请稍后重试",
            ));
        }
    }
    Ok(())
}

fn map_send_error(err: EmailSendError) -> AppError {
    match err {
        EmailSendError::NotConfigured(message) => {
            AppError::unavailable_code("mail_not_configured", message)
        }
        other => {
            tracing::warn!(error = %other, "verification email send failed");
            AppError::unavailable_code("mail_send_failed", "验证码邮件发送失败，请稍后重试")
        }
    }
}

/// Verifies and consumes the latest code for `(email, purpose)`.
pub async fn verify_email_code(
    state: &AppState,
    email: &str,
    purpose: EmailCodePurpose,
    code: &str,
) -> AppResult<()> {
    verify_email_code_at(state, email, purpose, code, Utc::now()).await
}

pub async fn verify_email_code_at(
    state: &AppState,
    email: &str,
    purpose: EmailCodePurpose,
    code: &str,
    now: chrono::DateTime<Utc>,
) -> AppResult<()> {
    let email = normalize_email(email)?;
    let code = code.trim();
    if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
        return Err(code_invalid());
    }
    let Some(record) = state
        .repos
        .email_codes
        .find_latest_code(&email, purpose)
        .await?
    else {
        return Err(code_invalid());
    };
    if record.consumed_at.is_some() {
        return Err(code_invalid());
    }
    if record.expires_at <= now {
        return Err(code_expired());
    }
    if record.attempts >= MAX_ATTEMPTS {
        return Err(code_too_many_attempts());
    }
    if record.code_hash != sha256_hex(code) {
        state
            .repos
            .email_codes
            .increment_code_attempts(record.id)
            .await?;
        return Err(code_invalid());
    }
    if !state.repos.email_codes.consume_code(record.id, now).await? {
        return Err(code_invalid());
    }
    Ok(())
}

pub async fn reset_password(state: &AppState, req: ResetPasswordRequest) -> AppResult<()> {
    let email = normalize_email(&req.email)?;
    validate_password(&req.new_password)?;
    let Some(user) = state.repos.users.find_by_email(&email).await? else {
        return Err(code_invalid());
    };
    if user.is_virtual {
        return Err(AppError::forbidden(
            "virtual_login_forbidden",
            "虚拟联系人账号不能重置密码",
        ));
    }
    if user.deleted_at.is_some() {
        return Err(AppError::forbidden("account_disabled", "账号已注销或禁用"));
    }
    verify_email_code(state, &email, EmailCodePurpose::ResetPassword, &req.code).await?;
    let now = Utc::now();
    let hash = crate::auth::password::hash_password(req.new_password).await?;
    state
        .repos
        .users
        .update_password_hash(user.id, hash, now)
        .await?;
    state
        .repos
        .users
        .revoke_all_sessions(user.id, "password_reset", now)
        .await?;
    Ok(())
}
