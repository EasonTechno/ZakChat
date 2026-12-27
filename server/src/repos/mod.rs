//! Repository layer: `pg` (PostgreSQL) for production, `memory` for tests.

pub mod memory;
pub mod pg;
mod traits;

use std::sync::Arc;

pub use traits::{
    AttachmentRepo, ConversationRepo, EmailCodeRepo, FriendshipRepo, GroupBundle, MessageRepo,
    MomentRepo, NewAuditLog, NewMessageBundle, NewMomentBundle, NewSandboxLog,
    NewVirtualContactBundle, SyncRepo, UserAiSettingsRepo, UserRepo, VirtualContactRepo,
};

#[derive(Clone)]
pub struct Repos {
    pub users: Arc<dyn UserRepo>,
    pub friendships: Arc<dyn FriendshipRepo>,
    pub conversations: Arc<dyn ConversationRepo>,
    pub messages: Arc<dyn MessageRepo>,
    pub attachments: Arc<dyn AttachmentRepo>,
    pub moments: Arc<dyn MomentRepo>,
    pub virtual_contacts: Arc<dyn VirtualContactRepo>,
    pub sync: Arc<dyn SyncRepo>,
    /// Groups are stored through dedicated methods on the virtual_contacts?
    /// No: kept on a separate handle alias for readability.
    pub groups: Arc<dyn GroupRepo>,
    pub email_codes: Arc<dyn EmailCodeRepo>,
    pub ai_settings: Arc<dyn UserAiSettingsRepo>,
}

#[async_trait::async_trait]
pub trait GroupRepo: Send + Sync {
    async fn create_group_bundle(&self, bundle: GroupBundle) -> AppResult<Group>;
    async fn find_group(&self, id: Uuid) -> AppResult<Option<Group>>;
    async fn update_group(&self, group: Group) -> AppResult<Option<Group>>;
    async fn soft_delete_group(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Group>>;
    async fn list_user_groups(
        &self,
        user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(Group, GroupMember)>, bool)>;
    async fn find_member(&self, group_id: Uuid, user_id: Uuid) -> AppResult<Option<GroupMember>>;
    async fn list_members(
        &self,
        group_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(GroupMember, User)>, bool)>;
    async fn count_active_members(&self, group_id: Uuid) -> AppResult<i64>;
    async fn count_active_virtual_members(&self, group_id: Uuid) -> AppResult<i64>;
    async fn add_member(&self, member: GroupMember) -> AppResult<GroupMember>;
    async fn update_group_member(
        &self,
        member: GroupMember,
        new_owner_previous: Option<(Uuid, GroupRole)>,
    ) -> AppResult<Option<GroupMember>>;
    async fn leave_group_member(
        &self,
        group_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<GroupMember>>;
    async fn sync_member_count(&self, group_id: Uuid) -> AppResult<i32>;
    async fn add_conversation_member(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<()>;
    async fn set_conversation_member_left(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<()>;
}

use crate::error::AppResult;
use crate::models::group::{Group, GroupMember, GroupRole};
use crate::models::user::User;
use chrono::{DateTime, Utc};
use uuid::Uuid;

impl Repos {
    pub fn postgres(pool: sqlx::PgPool) -> Self {
        let pg = crate::repos::pg::PgRepos::new(pool);
        Self {
            users: Arc::new(pg.users.clone()),
            friendships: Arc::new(pg.friendships.clone()),
            conversations: Arc::new(pg.conversations.clone()),
            messages: Arc::new(pg.messages.clone()),
            attachments: Arc::new(pg.attachments.clone()),
            moments: Arc::new(pg.moments.clone()),
            virtual_contacts: Arc::new(pg.virtual_contacts.clone()),
            sync: Arc::new(pg.sync.clone()),
            groups: Arc::new(pg.groups.clone()),
            email_codes: Arc::new(pg.email_codes.clone()),
            ai_settings: Arc::new(pg.ai_settings.clone()),
        }
    }

    pub fn memory() -> Self {
        memory::memory_repos()
    }
}
