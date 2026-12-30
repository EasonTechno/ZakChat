use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::models::user::UserSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "group_role", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum GroupRole {
    Owner,
    Admin,
    Member,
}

impl GroupRole {
    pub fn rank(&self) -> u8 {
        match self {
            GroupRole::Owner => 0,
            GroupRole::Admin => 1,
            GroupRole::Member => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "vc_group_reply_mode", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum GroupReplyMode {
    MentionOnly,
    All,
}

#[derive(Debug, Clone, FromRow)]
pub struct Group {
    pub id: Uuid,
    pub name: String,
    pub avatar_attachment_id: Option<Uuid>,
    pub owner_id: Uuid,
    pub announcement: String,
    pub max_members: i32,
    pub member_count: i32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, FromRow)]
pub struct GroupMember {
    pub group_id: Uuid,
    pub user_id: Uuid,
    pub role: GroupRole,
    pub group_nickname: Option<String>,
    pub invited_by: Option<Uuid>,
    pub joined_at: DateTime<Utc>,
    pub left_at: Option<DateTime<Utc>>,
    pub muted_until: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupView {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub name: String,
    pub avatar_url: Option<String>,
    pub owner_id: Uuid,
    pub announcement: String,
    pub max_members: i32,
    pub member_count: i32,
    pub my_role: GroupRole,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupSummary {
    pub id: Uuid,
    pub name: String,
    pub avatar_url: Option<String>,
    pub member_count: i32,
    pub owner_id: Uuid,
    pub deleted_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupListResponse {
    pub items: Vec<GroupView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupMemberView {
    pub group_id: Uuid,
    pub user: UserSummary,
    pub role: GroupRole,
    pub group_nickname: Option<String>,
    pub muted_until: Option<DateTime<Utc>>,
    pub joined_at: DateTime<Utc>,
    pub left_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupMemberListResponse {
    pub items: Vec<GroupMemberView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddGroupMembersRequest {
    pub user_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddGroupMembersResponse {
    pub group_id: Uuid,
    pub added: Vec<Uuid>,
    pub skipped: Vec<Uuid>,
    pub member_count: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateGroupRequest {
    pub name: String,
    pub member_ids: Vec<Uuid>,
    pub avatar_attachment_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateGroupRequest {
    pub name: Option<String>,
    pub avatar_attachment_id: Option<Uuid>,
    pub announcement: Option<String>,
}

fn double_option<'de, D, T>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(de).map(Some)
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateGroupMemberRequest {
    pub role: Option<GroupRole>,
    pub group_nickname: Option<String>,
    /// `None` = field omitted; `Some(None)` = explicit `null` (lift mute);
    /// `Some(Some(ts))` = set mute until `ts`.
    #[serde(default, deserialize_with = "double_option")]
    pub muted_until: Option<Option<DateTime<Utc>>>,
}
