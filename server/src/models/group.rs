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

    pub fn is_manager(&self) -> bool {
        matches!(self, GroupRole::Owner | GroupRole::Admin)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "vc_group_reply_mode", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum GroupReplyMode {
    MentionOnly,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "group_join_mode", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum GroupJoinMode {
    InviteOnly,
    Approval,
    Open,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "group_join_request_status", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum GroupJoinRequestStatus {
    Pending,
    Approved,
    Rejected,
}

#[derive(Debug, Clone, FromRow)]
pub struct Group {
    pub id: Uuid,
    pub name: String,
    pub avatar_attachment_id: Option<Uuid>,
    pub owner_id: Uuid,
    pub announcement: String,
    pub announcement_updated_at: Option<DateTime<Utc>>,
    pub max_members: i32,
    pub member_count: i32,
    pub group_no: String,
    pub join_mode: GroupJoinMode,
    pub searchable: bool,
    pub welcome: String,
    /// Indefinite/toggle flag: active while `mute_all` is true and
    /// `mute_all_until` is either `None` (no expiry) or in the future.
    pub mute_all: bool,
    pub mute_all_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Group {
    /// Whether the group-wide mute is currently in effect at `now`.
    pub fn mute_all_active(&self, now: DateTime<Utc>) -> bool {
        self.mute_all && self.mute_all_until.map(|t| t > now).unwrap_or(true)
    }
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
    pub announcement_id: Option<Uuid>,
    pub announcement_updated_at: Option<DateTime<Utc>>,
    /// True when the group has no announcement or the caller has acked the
    /// latest announcement version.
    pub announcement_acked: bool,
    pub max_members: i32,
    pub member_count: i32,
    pub my_role: GroupRole,
    pub group_no: String,
    pub join_mode: GroupJoinMode,
    /// Whether the group is publicly discoverable via `GET /groups/search`.
    /// Mirrors `searchable` (kept as `is_public` per the group UI contract).
    pub is_public: bool,
    pub searchable: bool,
    pub welcome: String,
    /// Effective full-group mute at response time.
    pub mute_all: bool,
    pub mute_all_until: Option<DateTime<Utc>>,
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
    pub group_no: String,
    pub join_mode: GroupJoinMode,
    pub is_public: bool,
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
    /// Effective mute state at response time (individual mute OR full-group
    /// mute for regular members; owner/admin are exempt from full-group mute).
    pub is_muted: bool,
    pub invited_by: Option<Uuid>,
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
    #[serde(default)]
    pub join_mode: Option<GroupJoinMode>,
    #[serde(default)]
    pub searchable: Option<bool>,
    #[serde(default)]
    pub is_public: Option<bool>,
    #[serde(default)]
    pub welcome: Option<String>,
}

fn double_option<'de, D, T>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(de).map(Some)
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateGroupRequest {
    pub name: Option<String>,
    /// `Some(Some(id))` = set avatar, `Some(None)` = clear avatar, `None` =
    /// unchanged.
    #[serde(default, deserialize_with = "double_option")]
    pub avatar_attachment_id: Option<Option<Uuid>>,
    pub announcement: Option<String>,
    /// `Some(Some(ts))` = enable full-group mute until `ts` (future) or disable
    /// (past); `Some(None)` = disable; `None` = unchanged.
    #[serde(default, deserialize_with = "double_option")]
    pub mute_all_until: Option<Option<DateTime<Utc>>>,
    /// Convenience toggle: `true` enables full-group mute (indefinitely unless
    /// `mute_all_until` is also given), `false` disables it.
    pub mute_all: Option<bool>,
    pub join_mode: Option<GroupJoinMode>,
    pub searchable: Option<bool>,
    /// Alias for `searchable` (group UI contract uses `is_public`).
    pub is_public: Option<bool>,
    pub welcome: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct MuteAllRequest {
    pub mute_all: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    pub mute_all_until: Option<Option<DateTime<Utc>>>,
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

// ---------------------------------------------------------------------------
// Group search
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupSearchItem {
    pub id: Uuid,
    pub group_no: String,
    pub name: String,
    pub avatar_url: Option<String>,
    pub member_count: i32,
    pub max_members: i32,
    pub join_mode: GroupJoinMode,
    pub is_public: bool,
    pub owner_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupSearchResponse {
    pub items: Vec<GroupSearchItem>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

// ---------------------------------------------------------------------------
// Join requests
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, FromRow)]
pub struct GroupJoinRequest {
    pub id: Uuid,
    pub group_id: Uuid,
    pub user_id: Uuid,
    pub status: GroupJoinRequestStatus,
    pub message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub reviewed_by: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupJoinRequestView {
    pub id: Uuid,
    pub group_id: Uuid,
    pub user: UserSummary,
    pub status: GroupJoinRequestStatus,
    pub message: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub reviewed_by: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupJoinRequestListResponse {
    pub items: Vec<GroupJoinRequestView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct JoinGroupRequest {
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupJoinResponse {
    pub group_id: Uuid,
    /// `joined` (open join), `pending` (approval requested) or
    /// `already_member` (idempotent repeat).
    pub status: String,
    pub joined: bool,
    pub join_request: Option<GroupJoinRequestView>,
    pub group: Option<GroupView>,
}

// ---------------------------------------------------------------------------
// Announcements
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, FromRow)]
pub struct GroupAnnouncement {
    pub id: Uuid,
    pub group_id: Uuid,
    pub version: i32,
    pub content: String,
    pub published_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupAnnouncementView {
    pub id: Uuid,
    pub group_id: Uuid,
    pub version: i32,
    pub content: String,
    pub published_by: Option<UserSummary>,
    pub published_by_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub acked: bool,
    pub acked_at: Option<DateTime<Utc>>,
    pub acked_count: i64,
    pub member_count: i64,
    pub unacked_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupAnnouncementListResponse {
    pub items: Vec<GroupAnnouncementView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupAnnouncementAckResponse {
    pub announcement_id: Uuid,
    pub group_id: Uuid,
    pub user_id: Uuid,
    pub acked: bool,
    pub acked_at: DateTime<Utc>,
    pub acked_count: i64,
    pub member_count: i64,
    pub unacked_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupAnnouncementAckMember {
    pub user: UserSummary,
    pub acked: bool,
    pub acked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupAnnouncementAcksResponse {
    pub announcement_id: Uuid,
    pub group_id: Uuid,
    pub member_count: i64,
    pub acked_count: i64,
    pub unacked_count: i64,
    pub items: Vec<GroupAnnouncementAckMember>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}
