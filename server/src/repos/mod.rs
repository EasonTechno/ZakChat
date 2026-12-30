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
    async fn find_group_by_no(&self, group_no: &str) -> AppResult<Option<Group>>;
    async fn update_group(&self, group: Group) -> AppResult<Option<Group>>;
    async fn soft_delete_group(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Group>>;
    /// Searches searchable, non-deleted groups by exact `group_no` or name
    /// substring (case-insensitive).
    async fn search_groups(
        &self,
        query: &str,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Group>, bool)>;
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
    /// Updates role/nickname/mute of one active member (non-owner-transfer
    /// path) and mirrors the role to `conversation_members`.
    async fn update_group_member(&self, member: GroupMember) -> AppResult<Option<GroupMember>>;
    /// Atomically transfers ownership inside one transaction: downgrades the
    /// previous owner first (satisfying `group_members_one_owner_idx`), then
    /// promotes the target to `owner`, updates `groups.owner_id` and mirrors
    /// both roles to `conversation_members`. Returns the updated target row,
    /// or `None` when the group/target is no longer eligible (rolled back).
    async fn transfer_group_owner(
        &self,
        group_id: Uuid,
        new_owner_id: Uuid,
        previous_owner_id: Uuid,
        previous_owner_role: GroupRole,
        now: DateTime<Utc>,
    ) -> AppResult<Option<GroupMember>>;
    async fn leave_group_member(
        &self,
        group_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<GroupMember>>;
    /// Marks every active group member and conversation member as left
    /// (used by group dissolve). Returns affected group_members rows.
    async fn leave_all_group_members(
        &self,
        group_id: Uuid,
        conversation_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<u64>;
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

    // -- Announcements -----------------------------------------------------
    /// Creates the next announcement version for the group (transactional
    /// `version = max+1`) and auto-acks it for `published_by` when present.
    async fn publish_announcement(
        &self,
        group_id: Uuid,
        published_by: Option<Uuid>,
        content: String,
        now: DateTime<Utc>,
    ) -> AppResult<GroupAnnouncement>;
    async fn find_announcement(
        &self,
        group_id: Uuid,
        announcement_id: Uuid,
    ) -> AppResult<Option<GroupAnnouncement>>;
    async fn latest_announcement(&self, group_id: Uuid) -> AppResult<Option<GroupAnnouncement>>;
    async fn list_announcements(
        &self,
        group_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<GroupAnnouncement>, bool)>;
    /// Idempotent ack; returns the original ack timestamp.
    async fn ack_announcement(
        &self,
        announcement_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<DateTime<Utc>>;
    async fn find_announcement_ack(
        &self,
        announcement_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<DateTime<Utc>>>;
    async fn count_announcement_acks(&self, announcement_id: Uuid) -> AppResult<i64>;
    /// Active group members paired with their ack timestamp (if any), ordered
    /// by unacked first then join order.
    async fn list_announcement_ack_status(
        &self,
        group_id: Uuid,
        announcement_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(User, Option<DateTime<Utc>>)>, bool)>;

    // -- Join requests -----------------------------------------------------
    async fn create_join_request(&self, req: GroupJoinRequest) -> AppResult<GroupJoinRequest>;
    async fn find_join_request(&self, id: Uuid) -> AppResult<Option<GroupJoinRequest>>;
    async fn find_pending_join_request(
        &self,
        group_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<GroupJoinRequest>>;
    async fn list_join_requests(
        &self,
        group_id: Uuid,
        status: Option<GroupJoinRequestStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<GroupJoinRequest>, bool)>;
    async fn update_join_request(
        &self,
        req: GroupJoinRequest,
    ) -> AppResult<Option<GroupJoinRequest>>;
}

use crate::error::AppResult;
use crate::models::group::{
    Group, GroupAnnouncement, GroupJoinRequest, GroupJoinRequestStatus, GroupMember, GroupRole,
};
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
