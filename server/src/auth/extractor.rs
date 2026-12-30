//! Bearer access-token extractor. Also verifies the token's device is active.

use std::sync::Arc;

use axum::extract::FromRequestParts;
use axum::http::header::AUTHORIZATION;
use axum::http::request::Parts;
use axum::http::HeaderMap;
use uuid::Uuid;

use crate::auth::jwt::AccessClaims;
use crate::error::{AppError, AppResult};
use crate::models::user::User;
use crate::state::AppState;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user: User,
    pub device_id: String,
}

impl AuthUser {
    pub fn id(&self) -> Uuid {
        self.user.id
    }
}

impl FromRequestParts<Arc<AppState>> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer_token(&parts.headers).ok_or_else(AppError::unauthorized)?;
        authenticate_token(state, &token).await
    }
}

pub async fn authenticate_token(state: &Arc<AppState>, token: &str) -> AppResult<AuthUser> {
    let claims: AccessClaims = state.jwt.decode_access(token)?;
    let user = state
        .repos
        .users
        .find_user(claims.sub)
        .await?
        .ok_or_else(AppError::unauthorized)?;
    if user.is_virtual {
        return Err(AppError::unauthorized());
    }
    if claims.ver != user.token_version {
        return Err(AppError::unauthorized_code(
            "token_revoked",
            "登录状态已失效，请重新登录",
        ));
    }
    if user.deleted_at.is_some() {
        return Err(AppError::forbidden("account_disabled", "账号已注销或禁用"));
    }
    let device = state.repos.users.find_device(user.id, &claims.did).await?;
    match device {
        Some(d) if d.revoked_at.is_none() => {}
        _ => return Err(AppError::unauthorized()),
    }
    Ok(AuthUser {
        user,
        device_id: claims.did,
    })
}

pub fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?.trim();
    let (scheme, token) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = token.trim();
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}
