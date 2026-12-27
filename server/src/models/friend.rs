use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::models::user::UserSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "friendship_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum FriendshipStatus {
    Pending,
    Accepted,
    Rejected,
}

#[derive(Debug, Clone, FromRow)]
pub struct Friendship {
    pub id: Uuid,
    pub requester_id: Uuid,
    pub addressee_id: Uuid,
    pub status: FriendshipStatus,
    pub message: Option<String>,
    pub auto_accepted: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub responded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendshipView {
    pub id: Uuid,
    pub status: FriendshipStatus,
    pub auto_accepted: bool,
    pub requester: UserSummary,
    pub addressee: UserSummary,
    pub message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub responded_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendshipListResponse {
    pub items: Vec<FriendshipView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendItem {
    pub user: UserSummary,
    pub is_virtual: bool,
    pub friend_since: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendListResponse {
    pub items: Vec<FriendItem>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FriendStatusResponse {
    pub user_id: Uuid,
    pub relationship: crate::models::user::Relationship,
    pub friendship_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateFriendRequest {
    pub user_id: Option<Uuid>,
    /// Canonical ZakID field; legacy `rain_id` is accepted as a deserialize alias.
    #[serde(default, alias = "rain_id")]
    pub zak_id: Option<String>,
    pub message: Option<String>,
}
