use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::models::group::{GroupRole, GroupSummary};
use crate::models::message::{MessageContentType, MessageSource};
use crate::models::user::UserSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "conversation_type", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum ConversationType {
    Direct,
    Group,
}

#[derive(Debug, Clone, FromRow)]
pub struct Conversation {
    pub id: Uuid,
    pub conversation_type: ConversationType,
    pub group_id: Option<Uuid>,
    pub direct_key: Option<String>,
    pub last_seq: i64,
    pub last_message_id: Option<Uuid>,
    pub last_message_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow)]
pub struct ConversationMember {
    pub conversation_id: Uuid,
    pub user_id: Uuid,
    pub role: GroupRole,
    pub last_read_seq: i64,
    pub cleared_before_seq: i64,
    pub is_pinned: bool,
    pub is_muted: bool,
    pub joined_at: DateTime<Utc>,
    pub left_at: Option<DateTime<Utc>>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastMessagePreview {
    pub id: Uuid,
    pub seq: i64,
    pub sender_id: Option<Uuid>,
    pub sender_display_name: Option<String>,
    pub content_type: MessageContentType,
    pub source: MessageSource,
    pub content_preview: Option<String>,
    pub mention_all: bool,
    pub deleted: bool,
    pub delete_kind: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationView {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub conversation_type: ConversationType,
    pub peer: Option<UserSummary>,
    pub group: Option<GroupSummary>,
    pub last_seq: i64,
    pub last_read_seq: i64,
    pub cleared_before_seq: i64,
    pub unread_count: i64,
    pub is_pinned: bool,
    pub is_muted: bool,
    pub last_message: Option<LastMessagePreview>,
    pub last_message_at: Option<DateTime<Utc>>,
    pub can_send: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationListResponse {
    pub items: Vec<ConversationView>,
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateConversationRequest {
    #[serde(rename = "type")]
    pub conversation_type: ConversationType,
    pub peer_user_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateConversationRequest {
    pub is_pinned: Option<bool>,
    pub is_muted: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReadRequest {
    pub seq: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadStateMember {
    pub user_id: Uuid,
    pub last_read_seq: i64,
    pub left_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadStateResponse {
    pub conversation_id: Uuid,
    pub last_seq: i64,
    pub members: Vec<ReadStateMember>,
}
