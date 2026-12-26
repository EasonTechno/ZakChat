//! Me, profile, password, devices and user lookup.

use chrono::Utc;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::password::{hash_password, verify_password};
use crate::error::{AppError, AppResult};
use crate::models::attachment::{AttachmentPurpose, AttachmentStatus};
use crate::models::sync::NewSyncEvent;
use crate::models::user::{
    Device, DeviceView, MeView, Relationship, SelfUserView, User, UserListResponse, UserView,
};
use crate::models::user::{DevicePlatform, PushProvider};
use crate::services::{make_sync_event, publish_realtime, relationship_with, user_summary};
use crate::state::AppState;
use crate::validation::{
    validate_avatar_url, validate_bio, validate_display_name, validate_password,
};

fn double_option<'de, D, T>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(de).map(Some)
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateMeRequest {
    pub display_name: Option<String>,
    pub bio: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub avatar_attachment_id: Option<Option<Uuid>>,
    /// Direct avatar URL (`http`/`https`). Mutually exclusive with
    /// `avatar_attachment_id`; `null` clears the avatar entirely.
    #[serde(default, deserialize_with = "double_option")]
    pub avatar_url: Option<Option<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChangePasswordRequest {
    pub old_password: String,
    pub new_password: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct UpdateDeviceRequest {
    pub name: Option<String>,
    pub app_version: Option<String>,
    pub push_provider: Option<PushProvider>,
    pub push_token: Option<Option<String>>,
    pub push_enabled: Option<bool>,
}

pub async fn build_user_view(
    state: &AppState,
    user: &User,
    relationship: Relationship,
) -> AppResult<UserView> {
    let summary = user_summary(state, user).await?;
    Ok(UserView {
        summary,
        is_elite: user.is_elite,
        relationship,
        created_at: user.created_at,
    })
}

/// Self view for `/me` and auth token responses: includes `email` and
/// `profile_completed` (display_name non-empty AND effective avatar_url non-empty).
pub async fn build_self_user_view(state: &AppState, user: &User) -> AppResult<SelfUserView> {
    let user_view = build_user_view(state, user, Relationship::SelfUser).await?;
    let profile_completed = !user_view.summary.display_name.trim().is_empty()
        && user_view
            .summary
            .avatar_url
            .as_deref()
            .map(|u| !u.trim().is_empty())
            .unwrap_or(false);
    Ok(SelfUserView {
        user: user_view,
        email: user.email.clone(),
        profile_completed,
    })
}

pub async fn build_me_view(state: &AppState, caller: &User) -> AppResult<MeView> {
    let user = build_self_user_view(state, caller).await?;
    let unread_total = state.repos.messages.count_all_unread(caller.id).await?;
    Ok(MeView { user, unread_total })
}

pub async fn get_me(state: &AppState, caller: &User) -> AppResult<MeView> {
    build_me_view(state, caller).await
}

pub async fn update_me(state: &AppState, caller: &User, req: UpdateMeRequest) -> AppResult<MeView> {
    let display_name = match req.display_name {
        Some(v) => validate_display_name(&v)?,
        None => caller.display_name.clone(),
    };
    let bio = match req.bio {
        Some(v) => validate_bio(&v)?,
        None => caller.bio.clone(),
    };
    if req.avatar_attachment_id.is_some() && req.avatar_url.is_some() {
        return Err(AppError::validation(
            "avatar_url",
            "avatar_attachment_id 与 avatar_url 只能提供一个",
        ));
    }
    let (avatar_attachment_id, avatar_url) =
        if let Some(attachment_opt) = req.avatar_attachment_id {
            match attachment_opt {
                Some(id) => {
                    let att = state.repos.attachments.find(id).await?.ok_or_else(|| {
                        AppError::validation("avatar_attachment_id", "附件不存在")
                    })?;
                    if att.uploader_id != caller.id
                        || att.purpose != AttachmentPurpose::Avatar
                        || att.status != AttachmentStatus::Ready
                    {
                        return Err(AppError::validation(
                            "avatar_attachment_id",
                            "头像必须是本人已上传完成的 avatar 附件",
                        ));
                    }
                    (Some(id), None)
                }
                None => (None, None),
            }
        } else if let Some(url_opt) = req.avatar_url {
            match url_opt {
                Some(raw) => {
                    let url = validate_avatar_url(&raw)?;
                    if url.is_empty() {
                        (None, None)
                    } else {
                        (None, Some(url))
                    }
                }
                None => (None, None),
            }
        } else {
            (caller.avatar_attachment_id, caller.avatar_url.clone())
        };
    let updated = state
        .repos
        .users
        .update_profile(
            caller.id,
            display_name,
            bio,
            avatar_attachment_id,
            avatar_url,
            Utc::now(),
        )
        .await?
        .ok_or_else(AppError::unauthorized)?;
    build_me_view(state, &updated).await
}

pub async fn change_password(
    state: &AppState,
    caller: &User,
    device_id: &str,
    req: ChangePasswordRequest,
) -> AppResult<()> {
    validate_password(&req.new_password)?;
    let Some(hash) = caller.password_hash.clone() else {
        return Err(AppError::forbidden("forbidden", "该账号不支持修改密码"));
    };
    if !verify_password(req.old_password, hash).await? {
        return Err(AppError::validation("old_password", "旧密码不正确"));
    }
    let new_hash = hash_password(req.new_password).await?;
    let now = Utc::now();
    state
        .repos
        .users
        .update_password_hash(caller.id, new_hash, now)
        .await?;
    let devices = state.repos.users.list_devices(caller.id, true).await?;
    state
        .repos
        .users
        .revoke_other_device_sessions(caller.id, device_id, "password_changed", now)
        .await?;
    // Kick other devices offline at the MobileIMSDK sidecar (best-effort;
    // session revocation already makes REST tokens unusable).
    for device in devices {
        if device.device_id == device_id || device.revoked_at.is_some() {
            continue;
        }
        if let Some(im_user_id) = device.im_user_id.as_deref() {
            if let Err(err) = state.realtime.kick(im_user_id, 2).await {
                tracing::warn!(error = %err, im_user_id = %im_user_id, "failed to kick device after password change");
            }
        }
    }
    Ok(())
}

pub async fn list_devices(
    state: &AppState,
    caller: &User,
    active_only: bool,
) -> AppResult<Vec<DeviceView>> {
    let devices = state
        .repos
        .users
        .list_devices(caller.id, active_only)
        .await?;
    Ok(devices.iter().map(DeviceView::from).collect())
}

pub async fn update_device(
    state: &AppState,
    caller: &User,
    device_id: &str,
    req: UpdateDeviceRequest,
) -> AppResult<DeviceView> {
    let Some(mut device) = state.repos.users.find_device(caller.id, device_id).await? else {
        return Err(AppError::not_found());
    };
    if device.revoked_at.is_some() {
        return Err(AppError::not_found());
    }
    if let Some(name) = req.name {
        if name.chars().count() > 64 {
            return Err(AppError::validation("name", "name 不能超过 64 字符"));
        }
        device.name = name;
    }
    if let Some(v) = req.app_version {
        if v.chars().count() > 32 {
            return Err(AppError::validation(
                "app_version",
                "app_version 不能超过 32 字符",
            ));
        }
        device.app_version = v;
    }
    if let Some(p) = req.push_provider {
        device.push_provider = p;
    }
    if let Some(token) = req.push_token {
        device.push_token = token;
        device.push_enabled = device.push_token.is_some();
    }
    if let Some(enabled) = req.push_enabled {
        device.push_enabled = enabled && device.push_token.is_some();
    }
    device.updated_at = Utc::now();
    let saved = state
        .repos
        .users
        .update_device(device)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok(DeviceView::from(&saved))
}

pub async fn delete_device(state: &AppState, caller: &User, device_id: &str) -> AppResult<()> {
    let Some(device) = state.repos.users.find_device(caller.id, device_id).await? else {
        return Err(AppError::not_found());
    };
    let now = Utc::now();
    state
        .repos
        .users
        .revoke_device_sessions(caller.id, device_id, "device_removed", now)
        .await?;
    state
        .repos
        .users
        .revoke_device(caller.id, device_id, now)
        .await?;
    if let Some(im_user_id) = device.im_user_id.as_deref() {
        if let Err(err) = state.realtime.kick(im_user_id, 2).await {
            tracing::warn!(error = %err, im_user_id = %im_user_id, "failed to kick removed device at sidecar");
        }
    }
    Ok(())
}

pub async fn get_user(state: &AppState, caller: &User, user_id: Uuid) -> AppResult<UserView> {
    let user = state
        .repos
        .users
        .find_user(user_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let (relationship, _) = relationship_with(state, caller.id, user_id).await?;
    build_user_view(state, &user, relationship).await
}

pub async fn get_user_by_rain_id(
    state: &AppState,
    caller: &User,
    rain_id: &str,
) -> AppResult<UserView> {
    let user = state
        .repos
        .users
        .find_by_rain_id(rain_id)
        .await?
        .filter(|u| u.deleted_at.is_none())
        .ok_or_else(AppError::not_found)?;
    let (relationship, _) = relationship_with(state, caller.id, user.id).await?;
    build_user_view(state, &user, relationship).await
}

pub async fn search_users(
    state: &AppState,
    caller: &User,
    q: &str,
    limit: i64,
    offset: i64,
) -> AppResult<UserListResponse> {
    if q.trim().is_empty() {
        return Err(AppError::validation("q", "q 不能为空"));
    }
    let (users, has_more) = state.repos.users.search_users(q, limit, offset).await?;
    let mut items = Vec::with_capacity(users.len());
    for user in &users {
        let (relationship, _) = relationship_with(state, caller.id, user.id).await?;
        items.push(build_user_view(state, user, relationship).await?);
    }
    Ok(UserListResponse {
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

/// Used when a friend request is accepted: create (or reuse) the direct conversation and
/// emit `friend.accepted` sync events to both users.
pub async fn emit_friend_sync(
    state: &AppState,
    user_ids: Vec<Uuid>,
    kind: &str,
    friendship: &crate::models::friend::FriendshipView,
) -> AppResult<()> {
    let now = Utc::now();
    let payload = serde_json::json!({ "friendship": friendship });
    let event = make_sync_event(user_ids.clone(), kind, "user", None, None, payload.clone());
    state.repos.sync.append_events(&[event], now).await?;
    publish_realtime(state, &user_ids, kind, payload, now).await;
    Ok(())
}

#[allow(dead_code)]
fn _device_types(_: DevicePlatform) {}

#[allow(dead_code)]
fn _new_sync_type(_: NewSyncEvent, _: Device) {}
