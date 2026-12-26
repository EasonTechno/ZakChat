//! Auth: register, login, refresh rotation with reuse detection, logout, IM token.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::auth::password::{hash_password, verify_password};
use crate::error::{AppError, AppResult};
use crate::models::user::{
    Device, DeviceInput, DeviceView, ImCredentials, Relationship, Session, User, UserView,
};
use crate::services::user::build_user_view;
use crate::state::AppState;
use crate::validation::{
    validate_device_id, validate_display_name, validate_password, validate_username,
};

#[derive(Debug, Clone, Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    pub display_name: String,
    pub device: DeviceInput,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LoginRequest {
    pub identifier: String,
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
    pub user: UserView,
    pub im: ImCredentials,
    pub device: DeviceView,
}

pub fn sha256_hex(input: &str) -> String {
    hex::encode(Sha256::digest(input.as_bytes()))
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
    now: DateTime<Utc>,
) -> AppResult<TokenPairResponse> {
    let device = state.repos.users.upsert_device(device).await?;
    let (access_token, _jti, access_exp) =
        state.jwt.issue_access(user.id, &device.device_id, now)?;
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
        ip: None,
        user_agent: None,
    };
    state.repos.users.create_session(session).await?;
    let user_view = build_user_view(state, user, Relationship::SelfUser).await?;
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

async fn generate_rain_id(state: &AppState, username: &str) -> AppResult<String> {
    if (4..=24).contains(&username.len())
        && state.repos.users.find_by_rain_id(username).await?.is_none()
    {
        return Ok(username.to_string());
    }
    for _ in 0..8 {
        let suffix = hex::encode(rand::random::<[u8; 5]>());
        let candidate = format!("u_{suffix}");
        if state
            .repos
            .users
            .find_by_rain_id(&candidate)
            .await?
            .is_none()
        {
            return Ok(candidate);
        }
    }
    Err(AppError::internal(anyhow::anyhow!(
        "failed to allocate rain_id"
    )))
}

pub async fn register(state: &AppState, req: RegisterRequest) -> AppResult<TokenPairResponse> {
    let username = validate_username(&req.username)?;
    validate_password(&req.password)?;
    let display_name = validate_display_name(&req.display_name)?;
    validate_device_id(&req.device.device_id)?;
    if state
        .repos
        .users
        .find_by_username(&username)
        .await?
        .is_some()
    {
        return Err(AppError::conflict("username_taken", "用户名已被占用"));
    }
    let rain_id = generate_rain_id(state, &username).await?;
    let password_hash = hash_password(req.password).await?;
    let now = Utc::now();
    let user = User {
        id: Uuid::new_v4(),
        rain_id,
        username: Some(username),
        email: None,
        password_hash: Some(password_hash),
        display_name,
        avatar_attachment_id: None,
        bio: String::new(),
        is_virtual: false,
        owner_id: None,
        is_elite: state.config.register_grants_elite,
        last_active_at: Some(now),
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let created = state.repos.users.create_user(user).await?;
    let device = build_device(created.id, &req.device, now)?;
    issue_pair(state, &created, device, Uuid::new_v4(), now).await
}

pub async fn login(state: &AppState, req: LoginRequest) -> AppResult<TokenPairResponse> {
    let now = Utc::now();
    let identifier = req.identifier.trim();
    if identifier.is_empty() || req.password.is_empty() {
        return Err(AppError::unauthorized_code(
            "invalid_credentials",
            "账号或密码错误",
        ));
    }
    let mut user = state.repos.users.find_by_username(identifier).await?;
    if user.is_none() {
        user = state.repos.users.find_by_rain_id(identifier).await?;
    }
    let Some(user) = user else {
        return Err(AppError::unauthorized_code(
            "invalid_credentials",
            "账号或密码错误",
        ));
    };
    if user.is_virtual {
        return Err(AppError::forbidden(
            "virtual_login_forbidden",
            "虚拟联系人账号不能登录",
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
    issue_pair(state, &user, device, Uuid::new_v4(), now).await
}

pub async fn refresh(state: &AppState, req: RefreshRequest) -> AppResult<TokenPairResponse> {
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
            "虚拟联系人账号不能登录",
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
    let response = issue_pair(state, &user, device, session.family_id, now).await?;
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
