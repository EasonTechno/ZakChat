use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "device_platform", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum DevicePlatform {
    Android,
    Ios,
    Web,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "push_provider", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum PushProvider {
    None,
    Fcm,
    Huawei,
    Xiaomi,
    Oppo,
    Vivo,
    Honor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relationship {
    None,
    Friend,
    PendingIn,
    PendingOut,
    #[serde(rename = "self")]
    SelfUser,
}

/// Row of `users`. Never serialized directly (contains credential fields).
#[derive(Debug, Clone, FromRow)]
pub struct User {
    pub id: Uuid,
    pub zak_id: String,
    pub username: Option<String>,
    pub email: Option<String>,
    pub password_hash: Option<String>,
    pub display_name: String,
    pub avatar_attachment_id: Option<Uuid>,
    /// Optional directly-set avatar URL (`PATCH /me avatar_url`); the signed
    /// attachment URL takes precedence when an avatar attachment is set.
    pub avatar_url: Option<String>,
    pub bio: String,
    pub is_virtual: bool,
    pub owner_id: Option<Uuid>,
    pub is_elite: bool,
    /// Bumped on password change/reset and account deletion; access tokens
    /// carry `ver` and are rejected as soon as it no longer matches.
    /// `default` keeps raw partial `SELECT`s (friends/likes/group members/VC)
    /// decodable when they do not project this column.
    #[sqlx(default)]
    pub token_version: i64,
    pub last_active_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl User {
    pub fn is_active(&self) -> bool {
        self.deleted_at.is_none()
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct Device {
    pub user_id: Uuid,
    pub device_id: String,
    pub platform: DevicePlatform,
    pub name: String,
    pub app_version: String,
    pub im_user_id: Option<String>,
    pub push_provider: PushProvider,
    pub push_token: Option<String>,
    pub push_enabled: bool,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow)]
pub struct Session {
    pub id: Uuid,
    pub user_id: Uuid,
    pub device_id: String,
    pub family_id: Uuid,
    pub refresh_token_hash: String,
    pub issued_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub rotated_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub revoked_reason: Option<String>,
    pub replaced_by: Option<Uuid>,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInput {
    pub device_id: String,
    #[serde(default = "default_platform")]
    pub platform: DevicePlatform,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default = "default_push_provider")]
    pub push_provider: PushProvider,
    pub push_token: Option<String>,
}

fn default_platform() -> DevicePlatform {
    DevicePlatform::Android
}

fn default_push_provider() -> PushProvider {
    PushProvider::None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserSummary {
    pub id: Uuid,
    pub zak_id: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub avatar_url_expires_at: Option<DateTime<Utc>>,
    pub bio: String,
    pub is_virtual: bool,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserView {
    #[serde(flatten)]
    pub summary: UserSummary,
    pub is_elite: bool,
    pub relationship: Relationship,
    pub created_at: DateTime<Utc>,
}

/// Self/owner view returned by `/auth/register`, `/auth/login`,
/// `/auth/refresh` and `/me` — adds private `email` and `profile_completed`
/// without exposing them on public user endpoints.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelfUserView {
    #[serde(flatten)]
    pub user: UserView,
    pub email: Option<String>,
    /// `display_name` non-empty AND effective `avatar_url` non-empty.
    pub profile_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeView {
    #[serde(flatten)]
    pub user: SelfUserView,
    pub unread_total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceView {
    pub device_id: String,
    pub platform: DevicePlatform,
    pub name: String,
    pub app_version: String,
    pub push_provider: PushProvider,
    pub push_enabled: bool,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

impl From<&Device> for DeviceView {
    fn from(d: &Device) -> Self {
        Self {
            device_id: d.device_id.clone(),
            platform: d.platform,
            name: d.name.clone(),
            app_version: d.app_version.clone(),
            push_provider: d.push_provider,
            push_enabled: d.push_enabled,
            last_seen_at: d.last_seen_at,
            created_at: d.created_at,
            revoked_at: d.revoked_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImCredentials {
    pub im_user_id: String,
    pub token: String,
    pub host: String,
    pub tcp_port: u16,
    pub use_tls: bool,
    pub expires_at: DateTime<Utc>,
}

/// One login session row shown by `GET /api/v1/me/devices`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceSessionView {
    pub session_id: Option<Uuid>,
    pub device_id: String,
    /// True when `device_id` matches the device of the calling access token.
    pub current: bool,
    pub platform: DevicePlatform,
    pub name: String,
    pub app_version: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub last_seen_at: Option<DateTime<Utc>>,
    pub issued_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub revoked_at: Option<DateTime<Utc>>,
    /// Whether this device + session is currently usable for authentication.
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceSessionListResponse {
    pub items: Vec<DeviceSessionView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserListResponse {
    pub items: Vec<UserView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}
