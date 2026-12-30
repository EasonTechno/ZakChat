use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::models::conversation::ConversationView;
use crate::models::friend::FriendItem;
use crate::models::user::{DeviceView, MeView};
use crate::models::virtual_contact::VirtualContactView;

pub const SYNC_EVENT_KINDS: &[&str] = &[
    "message.new",
    "message.updated",
    "message.deleted",
    "conversation.updated",
    "conversation.removed",
    "conversation.read",
    "friend.requested",
    "friend.accepted",
    "friend.rejected",
    "friend.removed",
    "group.updated",
    "group.dissolved",
    "group.member.joined",
    "group.member.left",
    "group.member.updated",
    "group.announcement.updated",
    "group.announcement.acked",
    "group.join_request.created",
    "group.join_request.approved",
    "group.join_request.rejected",
    "moment.new",
    "moment.deleted",
    "moment.liked",
    "moment.unliked",
    "moment.comment.created",
    "moment.comment.deleted",
    "virtual_contact.updated",
    "virtual_contact.deleted",
    "virtual_contact.policy_updated",
    "virtual_contact.memory.updated",
    "virtual_contact.run.updated",
    "virtual_contact.sandbox.updated",
    "sync.reset",
];

pub fn is_valid_sync_kind(kind: &str) -> bool {
    SYNC_EVENT_KINDS.contains(&kind)
}

#[derive(Debug, Clone, FromRow)]
pub struct SyncEvent {
    pub id: i64,
    pub user_id: Uuid,
    pub kind: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub conversation_id: Option<Uuid>,
    pub payload: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncEventView {
    pub id: i64,
    pub kind: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub conversation_id: Option<Uuid>,
    pub payload: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

impl From<&SyncEvent> for SyncEventView {
    fn from(e: &SyncEvent) -> Self {
        Self {
            id: e.id,
            kind: e.kind.clone(),
            entity_type: e.entity_type.clone(),
            entity_id: e.entity_id,
            conversation_id: e.conversation_id,
            payload: e.payload.clone(),
            created_at: e.created_at,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncEventsResponse {
    pub items: Vec<SyncEventView>,
    pub next_cursor: i64,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapResponse {
    pub cursor: i64,
    pub me: MeView,
    pub devices: Vec<DeviceView>,
    pub friends: Vec<FriendItem>,
    pub conversations: Vec<ConversationView>,
    pub owned_virtual_contacts: Vec<VirtualContactView>,
    pub server_time: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SyncEventsQuery {
    pub cursor: Option<i64>,
    pub limit: Option<i64>,
}

/// Input for creating a sync event row.
#[derive(Debug, Clone)]
pub struct NewSyncEvent {
    pub user_ids: Vec<Uuid>,
    pub kind: String,
    pub entity_type: String,
    pub entity_id: Option<Uuid>,
    pub conversation_id: Option<Uuid>,
    pub payload: serde_json::Value,
}
