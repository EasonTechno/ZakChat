//! Auth: register, login, refresh rotation with reuse detection, logout, IM token.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::password::{hash_password, verify_password};
use crate::error::{AppError, AppResult};
use crate::models::user::{
    Device, DeviceInput, DeviceView, ImCredentials, SelfUserView, Session, User,
};
use crate::services::user::build_self_user_view;
use crate::state::AppState;
use crate::validation::{
    email_domain, normalize_email, validate_device_id, validate_display_name, validate_password,
    validate_username,
};

#[derive(Debug, Clone, Deserialize)]
pub struct RegisterRequest {
    /// Email-first registration (mainstream domain allowlist, lowercase
    /// normalized). At least one of `email` / legacy `username` is required.
    #[serde(default)]
    pub email: Option<String>,
    /// Legacy username registration (kept for backward compatibility).
    #[serde(default)]
    pub username: Option<String>,
    pub password: String,
    /// Optional; legacy username-only registration still requires it.
    #[serde(default)]
    pub display_name: Option<String>,
    /// 6-digit email verification code; required when `MAIL_ENABLED=true`.
    #[serde(default)]
    pub code: Option<String>,
    pub device: DeviceInput,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoginRequest {
    /// Email, username, or zak_id (kept for legacy clients).
    #[serde(default)]
    pub identifier: Option<String>,
    /// Email shorthand accepted in addition to `identifier`.
    #[serde(default)]
    pub email: Option<String>,
    /// Username shorthand accepted in addition to `identifier`.
    #[serde(default)]
    pub username: Option<String>,
    pub password: String,
    pub device: DeviceInput,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RefreshRequest {
    pub refresh_token: String,
    pub device_id: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct LogoutRequest {
    pub refresh_token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImTokenResponse {
    pub im: ImCredentials,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenPairResponse {
    pub access_token: String,
    pub refresh_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub refresh_expires_in: i64,
    pub user: SelfUserView,
    pub im: ImCredentials,
    pub device: DeviceView,
}

pub fn sha256_hex(input: &str) -> String {
    hex::encode(Sha256::digest(input.as_bytes()))
}

/// Caller network metadata captured on register/login/refresh and stored on
/// the created `sessions` row for `GET /api/v1/me/devices`.
#[derive(Debug, Clone, Default)]
pub struct ClientContext {
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

impl ClientContext {
    /// Builds the context from reverse-proxy headers (`X-Forwarded-For` first
    /// hop, then `X-Real-IP`) and `User-Agent` (truncated to 512 chars).
    pub fn from_headers(headers: &axum::http::HeaderMap) -> Self {
        let raw_ip = headers
            .get("x-forwarded-for")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(',').next())
            .or_else(|| headers.get("x-real-ip").and_then(|v| v.to_str().ok()));
        let ip = raw_ip
            .and_then(|raw| raw.trim().parse::<std::net::IpAddr>().ok())
            .map(|ip| ip.to_string());
        let user_agent = headers
            .get(axum::http::header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(512).collect::<String>());
        Self { ip, user_agent }
    }
}

pub fn im_user_id(user_id: Uuid, device_id: &str) -> String {
    format!("u{}d{}", user_id.simple(), &sha256_hex(device_id)[..12])
}

fn generate_refresh_token() -> String {
    let bytes: [u8; 32] = rand::random();
    hex::encode(bytes)
}

fn build_device(user_id: Uuid, input: &DeviceInput, now: DateTime<Utc>) -> AppResult<Device> {
    validate_device_id(&input.device_id)?;
    if input.name.chars().count() > 64 || input.app_version.chars().count() > 32 {
        return Err(AppError::validation("device", "设备名称或版本过长"));
    }
    Ok(Device {
        user_id,
        device_id: input.device_id.clone(),
        platform: input.platform,
        name: input.name.clone(),
        app_version: input.app_version.clone(),
        im_user_id: Some(im_user_id(user_id, &input.device_id)),
        push_provider: input.push_provider,
        push_token: input.push_token.clone(),
        push_enabled: input.push_token.is_some(),
        last_seen_at: Some(now),
        created_at: now,
        updated_at: now,
        revoked_at: None,
    })
}

async fn issue_pair(
    state: &AppState,
    user: &User,
    device: Device,
    family_id: Uuid,
    client: &ClientContext,
    now: DateTime<Utc>,
) -> AppResult<TokenPairResponse> {
    let device = state.repos.users.upsert_device(device).await?;
    let (access_token, _jti, access_exp) =
        state
            .jwt
            .issue_access(user.id, &device.device_id, user.token_version, now)?;
    let im_id = device
        .im_user_id
        .clone()
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("device im_user_id missing")))?;
    let (im_token, im_exp) = state
        .jwt
        .issue_im(user.id, &device.device_id, &im_id, now)?;
    let raw_refresh = generate_refresh_token();
    let session = Session {
        id: Uuid::new_v4(),
        user_id: user.id,
        device_id: device.device_id.clone(),
        family_id,
        refresh_token_hash: sha256_hex(&raw_refresh),
        issued_at: now,
        expires_at: now + chrono::Duration::seconds(state.config.refresh_token_ttl_secs),
        rotated_at: None,
        revoked_at: None,
        revoked_reason: None,
        replaced_by: None,
        ip: client.ip.clone(),
        user_agent: client.user_agent.clone(),
    };
    state.repos.users.create_session(session).await?;
    let user_view = build_self_user_view(state, user).await?;
    let im = ImCredentials {
        im_user_id: im_id,
        token: im_token,
        host: state.config.im_host.clone(),
        tcp_port: state.config.im_tcp_port,
        use_tls: state.config.im_use_tls,
        expires_at: im_exp,
    };
    Ok(TokenPairResponse {
        access_token,
        refresh_token: raw_refresh,
        token_type: "Bearer".to_string(),
        expires_in: (access_exp - now).num_seconds(),
        refresh_expires_in: state.config.refresh_token_ttl_secs,
        user: user_view,
        im,
        device: DeviceView::from(&device),
    })
}

async fn generate_zak_id(state: &AppState, preferred: Option<&str>) -> AppResult<String> {
    if let Some(raw) = preferred {
        let candidate: String = raw
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == '_')
            .take(24)
            .collect();
        if (4..=24).contains(&candidate.len())
            && state
                .repos
                .users
                .find_by_zak_id(&candidate)
                .await?
                .is_none()
        {
            return Ok(candidate);
        }
    }
    for _ in 0..8 {
        let suffix = hex::encode(rand::random::<[u8; 5]>());
        let candidate = format!("u_{suffix}");
        if state
            .repos
            .users
            .find_by_zak_id(&candidate)
            .await?
            .is_none()
        {
            return Ok(candidate);
        }
    }
    Err(AppError::internal(anyhow::anyhow!(
        "failed to allocate zak_id"
    )))
}

pub async fn register(
    state: &AppState,
    req: RegisterRequest,
    client: &ClientContext,
) -> AppResult<TokenPairResponse> {
    let email_input = req
        .email
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let username_input = req
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if email_input.is_none() && username_input.is_none() {
        return Err(AppError::validation("email", "email 或 username 必填"));
    }
    validate_password(&req.password)?;
    validate_device_id(&req.device.device_id)?;

    let email = match email_input {
        Some(raw) => {
            let email = normalize_email(raw)?;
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
            Some(email)
        }
        None => None,
    };

    let username = match username_input {
        Some(raw) => {
            let username = validate_username(raw)?;
            if state
                .repos
                .users
                .find_by_username(&username)
                .await?
                .is_some()
            {
                return Err(AppError::conflict("username_taken", "用户名已被占用"));
            }
            Some(username)
        }
        None => None,
    };

    let display_name = match req.display_name.as_deref() {
        Some(raw) if raw.trim().is_empty() && email.is_some() => String::new(),
        Some(raw) => validate_display_name(raw)?,
        None if email.is_some() => String::new(),
        None => {
            return Err(AppError::validation(
                "display_name",
                "display_name 长度必须在 1-32 之间",
            ));
        }
    };

    if let Some(email) = &email {
        if state.repos.users.find_by_email(email).await?.is_some() {
            return Err(AppError::conflict("email_taken", "邮箱已被注册"));
        }
    }
    if state.config.mail_enabled {
        let Some(email) = email.as_deref() else {
            return Err(AppError::validation(
                "email",
                "开启邮箱验证时仅支持邮箱注册",
            ));
        };
        let code = req
            .code
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .ok_or_else(|| AppError::bad_request_code("code_required", "邮箱验证码必填"))?;
        crate::services::email_code::verify_email_code(
            state,
            email,
            crate::models::email_code::EmailCodePurpose::Register,
            code,
        )
        .await?;
    }

    let zak_seed = username.clone().or_else(|| {
        email
            .as_ref()
            .and_then(|e| e.split_once('@'))
            .map(|(local, _)| local.to_string())
    });
    let zak_id = generate_zak_id(state, zak_seed.as_deref()).await?;
    let password_hash = hash_password(req.password).await?;
    let now = Utc::now();
    let user = User {
        id: Uuid::new_v4(),
        zak_id,
        username,
        email,
        password_hash: Some(password_hash),
        display_name,
        avatar_attachment_id: None,
        avatar_url: None,
        bio: String::new(),
        is_virtual: false,
        owner_id: None,
        is_elite: state.config.register_grants_elite,
        token_version: 0,
        last_active_at: Some(now),
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let created = state.repos.users.create_user(user).await?;
    let device = build_device(created.id, &req.device, now)?;
    issue_pair(state, &created, device, Uuid::new_v4(), client, now).await
}

pub async fn login(
    state: &AppState,
    req: LoginRequest,
    client: &ClientContext,
) -> AppResult<TokenPairResponse> {
    let now = Utc::now();
    let raw_identifier = req
        .identifier
        .as_deref()
        .or(req.email.as_deref())
        .or(req.username.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(raw_identifier) = raw_identifier else {
        return Err(AppError::unauthorized_code(
            "invalid_credentials",
            "账号或密码错误",
        ));
    };
    if req.password.is_empty() {
        return Err(AppError::unauthorized_code(
            "invalid_credentials",
            "账号或密码错误",
        ));
    }
    let normalized = raw_identifier.to_ascii_lowercase();
    let user = if normalized.contains('@') {
        state.repos.users.find_by_email(&normalized).await?
    } else {
        match state.repos.users.find_by_username(&normalized).await? {
            Some(user) => Some(user),
            None => state.repos.users.find_by_zak_id(&normalized).await?,
        }
    };
    let Some(user) = user else {
        return Err(AppError::unauthorized_code(
            "invalid_credentials",
            "账号或密码错误",
        ));
    };
    if user.is_virtual {
        return Err(AppError::forbidden(
            "virtual_login_forbidden",
            "该账号不能登录",
        ));
    }
    if user.deleted_at.is_some() {
        return Err(AppError::forbidden("account_disabled", "账号已注销或禁用"));
    }
    let Some(hash) = user.password_hash.clone() else {
        return Err(AppError::unauthorized_code(
            "invalid_credentials",
            "账号或密码错误",
        ));
    };
    if !verify_password(req.password, hash).await? {
        return Err(AppError::unauthorized_code(
            "invalid_credentials",
            "账号或密码错误",
        ));
    }
    state.repos.users.touch_last_active(user.id, now).await?;
    let device = build_device(user.id, &req.device, now)?;
    issue_pair(state, &user, device, Uuid::new_v4(), client, now).await
}

pub async fn refresh(
    state: &AppState,
    req: RefreshRequest,
    client: &ClientContext,
) -> AppResult<TokenPairResponse> {
    let now = Utc::now();
    let hash = sha256_hex(req.refresh_token.trim());
    let Some(session) = state.repos.users.find_session_by_hash(&hash).await? else {
        return Err(AppError::unauthorized_code(
            "refresh_token_invalid",
            "refresh token 无效",
        ));
    };
    if session.rotated_at.is_some() {
        // Reuse of an already rotated token: revoke the whole family.
        let _ = state
            .repos
            .users
            .revoke_session_family(session.family_id, "reuse_detected", now)
            .await?;
        return Err(AppError::unauthorized_code(
            "refresh_token_reused",
            "refresh token 已被重用",
        ));
    }
    if session.revoked_at.is_some()
        || session.expires_at <= now
        || session.device_id != req.device_id
    {
        return Err(AppError::unauthorized_code(
            "refresh_token_invalid",
            "refresh token 无效",
        ));
    }
    let Some(user) = state.repos.users.find_user(session.user_id).await? else {
        return Err(AppError::unauthorized_code(
            "refresh_token_invalid",
            "refresh token 无效",
        ));
    };
    if user.is_virtual {
        return Err(AppError::forbidden(
            "virtual_login_forbidden",
            "该账号不能登录",
        ));
    }
    if user.deleted_at.is_some() {
        return Err(AppError::forbidden("account_disabled", "账号已注销或禁用"));
    }
    let Some(mut device) = state
        .repos
        .users
        .find_device(user.id, &session.device_id)
        .await?
    else {
        return Err(AppError::unauthorized_code(
            "refresh_token_invalid",
            "设备不存在",
        ));
    };
    if device.revoked_at.is_some() {
        return Err(AppError::unauthorized_code(
            "refresh_token_invalid",
            "设备已移除",
        ));
    }
    let _ = state
        .repos
        .users
        .revoke_session(session.id, "rotated", now)
        .await?;
    device.last_seen_at = Some(now);
    device.updated_at = now;
    let new_session_id = Uuid::new_v4();
    let response = issue_pair(state, &user, device, session.family_id, client, now).await?;
    // Record rotation: find the newly created session by hash.
    let new_hash = sha256_hex(&response.refresh_token);
    if let Some(new_session) = state.repos.users.find_session_by_hash(&new_hash).await? {
        let _ = state
            .repos
            .users
            .mark_session_rotated(session.id, new_session.id, now)
            .await?;
        let _ = new_session_id;
    }
    Ok(response)
}

pub async fn logout(
    state: &AppState,
    caller: &User,
    device_id: &str,
    req: LogoutRequest,
) -> AppResult<()> {
    let now = Utc::now();
    let target_device = match req
        .refresh_token
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        Some(raw) => {
            if let Some(session) = state
                .repos
                .users
                .find_session_by_hash(&sha256_hex(raw))
                .await?
            {
                if session.user_id != caller.id {
                    return Ok(());
                }
                let _ = state
                    .repos
                    .users
                    .revoke_session(session.id, "logout", now)
                    .await?;
                session.device_id
            } else {
                return Ok(());
            }
        }
        None => device_id.to_string(),
    };
    state
        .repos
        .users
        .revoke_device_sessions(caller.id, &target_device, "logout", now)
        .await?;
    state
        .repos
        .users
        .revoke_device(caller.id, &target_device, now)
        .await?;
    Ok(())
}

pub async fn issue_im_token(
    state: &AppState,
    caller: &User,
    device_id: &str,
) -> AppResult<ImTokenResponse> {
    let Some(device) = state.repos.users.find_device(caller.id, device_id).await? else {
        return Err(AppError::unauthorized());
    };
    if device.revoked_at.is_some() {
        return Err(AppError::unauthorized());
    }
    let im_id = device
        .im_user_id
        .clone()
        .ok_or_else(AppError::unauthorized)?;
    let now = Utc::now();
    let (im_token, im_exp) = state.jwt.issue_im(caller.id, device_id, &im_id, now)?;
    Ok(ImTokenResponse {
        im: ImCredentials {
            im_user_id: im_id,
            token: im_token,
            host: state.config.im_host.clone(),
            tcp_port: state.config.im_tcp_port,
            use_tls: state.config.im_use_tls,
            expires_at: im_exp,
        },
    })
}
