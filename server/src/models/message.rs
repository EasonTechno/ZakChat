use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::models::attachment::MessageAttachmentView;
use crate::models::user::UserSummary;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "message_source", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum MessageSource {
    User,
    Impersonation,
    Ai,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, sqlx::Type)]
#[sqlx(type_name = "message_content_type", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum MessageContentType {
    Text,
    Image,
    File,
    System,
}

#[derive(Debug, Clone, FromRow)]
pub struct Message {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub group_id: Option<Uuid>,
    pub seq: i64,
    pub client_msg_id: Uuid,
    pub sender_id: Option<Uuid>,
    pub source: MessageSource,
    pub actor_id: Option<Uuid>,
    pub content_type: MessageContentType,
    pub content: Option<String>,
    pub reply_to_message_id: Option<Uuid>,
    pub mention_user_ids: Vec<Uuid>,
    /// `@全体成员`: true only for eligible group owner/admin messages (never
    /// system/impersonation/AI). Unlike explicit mentions, it is not part of
    /// `mention_user_ids` and does not trigger virtual contacts directly.
    pub mention_all: bool,
    pub meta: serde_json::Value,
    pub edited_at: Option<DateTime<Utc>>,
    pub deleted_at: Option<DateTime<Utc>>,
    /// `recall` (time-limited sender/creator recall) or `delete` (sender/group
    /// owner/admin delete). `None` while not deleted (and for legacy rows).
    pub delete_kind: Option<String>,
    pub deleted_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageView {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub group_id: Option<Uuid>,
    pub seq: i64,
    pub client_msg_id: Uuid,
    pub sender: Option<UserSummary>,
    /// Live group nickname of the sender (`group_members.group_nickname`) for
    /// group messages; `None` for direct messages, system messages and
    /// senders without a group nickname.
    pub sender_group_nickname: Option<String>,
    pub sender_id: Option<Uuid>,
    pub source: MessageSource,
    pub actor_id: Option<Uuid>,
    pub content_type: MessageContentType,
    pub content: Option<String>,
    pub attachments: Vec<MessageAttachmentView>,
    pub reply_to_message_id: Option<Uuid>,
    pub mentions: Vec<Uuid>,
    pub mention_all: bool,
    pub meta: serde_json::Value,
    pub edited_at: Option<DateTime<Utc>>,
    pub deleted: bool,
    pub deleted_at: Option<DateTime<Utc>>,
    pub delete_kind: Option<String>,
    pub deleted_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageListResponse {
    pub items: Vec<MessageView>,
    pub next_before_seq: Option<i64>,
    pub next_after_seq: Option<i64>,
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SendMessageRequest {
    pub client_msg_id: Uuid,
    pub content_type: MessageContentType,
    pub content: Option<String>,
    #[serde(default)]
    pub attachment_ids: Vec<Uuid>,
    pub reply_to_message_id: Option<Uuid>,
    #[serde(default)]
    pub mentions: Vec<Uuid>,
    /// `@全体成员` (group conversations only; owner/admin only).
    #[serde(default)]
    pub mention_all: bool,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ListMessagesQuery {
    pub before_seq: Option<i64>,
    pub after_seq: Option<i64>,
    pub limit: Option<i64>,
}
