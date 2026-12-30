//! Persistence ports. Implemented by `repos::pg` (PostgreSQL/sqlx) and
//! `repos::memory` (in-process, used by the no-Docker test suite).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::AppResult;
use crate::models::ai::UserAiSetting;
use crate::models::attachment::{Attachment, CompleteAttachmentParams};
use crate::models::conversation::{Conversation, ConversationMember};
use crate::models::email_code::{EmailCode, EmailCodePurpose};
use crate::models::friend::Friendship;
use crate::models::group::{Group, GroupMember};
use crate::models::message::Message;
use crate::models::moment::{Moment, MomentComment, MomentMedia};
use crate::models::sync::{NewSyncEvent, SyncEvent};
use crate::models::user::{Device, Session, User};
use crate::models::virtual_contact::{
    Memory, MemorySource, PersonaDistillJob, PersonaDistillation, SandboxLog, SandboxLogStream,
    SandboxSession, VcRun, VcRunEvent, VcRunEventKind, VcRunStatus, VcTrigger, VcTriggerStatus,
    VirtualContact, VirtualContactPolicy,
};

#[derive(Debug, Clone)]
pub struct NewMessageBundle {
    /// `seq` is allocated inside the transaction; other fields are pre-set.
    pub message: Message,
    pub attachment_ids: Vec<Uuid>,
    pub sync_events: Vec<NewSyncEvent>,
}

#[derive(Debug, Clone)]
pub struct GroupBundle {
    pub group: Group,
    pub conversation: Conversation,
    pub members: Vec<GroupMember>,
    pub system_message: Message,
    pub sync_events: Vec<NewSyncEvent>,
}

#[derive(Debug, Clone)]
pub struct NewMomentBundle {
    pub moment: Moment,
    pub media: Vec<MomentMedia>,
    pub sync_events: Vec<NewSyncEvent>,
}

#[derive(Debug, Clone)]
pub struct NewVirtualContactBundle {
    pub user: User,
    pub contact: VirtualContact,
    pub default_policy: VirtualContactPolicy,
    /// Owner <-> virtual contact accepted friendship.
    pub friendship: Friendship,
}

#[derive(Debug, Clone)]
pub struct NewAuditLog {
    pub contact_id: Uuid,
    pub actor_id: Uuid,
    pub action: String,
    pub detail: serde_json::Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct NewSandboxLog {
    pub contact_id: Uuid,
    pub session_id: Option<Uuid>,
    pub run_id: Option<Uuid>,
    pub stream: SandboxLogStream,
    pub content: String,
    pub exit_code: Option<i32>,
    pub exec_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
}

#[async_trait]
pub trait UserRepo: Send + Sync {
    async fn create_user(&self, user: User) -> AppResult<User>;
    async fn find_user(&self, id: Uuid) -> AppResult<Option<User>>;
    async fn find_users_by_ids(&self, ids: &[Uuid]) -> AppResult<Vec<User>>;
    async fn find_by_username(&self, username: &str) -> AppResult<Option<User>>;
    /// Case-insensitive lookup by normalized email.
    async fn find_by_email(&self, email: &str) -> AppResult<Option<User>>;
    async fn find_by_zak_id(&self, zak_id: &str) -> AppResult<Option<User>>;
    async fn update_profile(
        &self,
        id: Uuid,
        display_name: String,
        bio: String,
        avatar_attachment_id: Option<Uuid>,
        avatar_url: Option<String>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<User>>;
    async fn update_password_hash(
        &self,
        id: Uuid,
        password_hash: String,
        now: DateTime<Utc>,
    ) -> AppResult<Option<User>>;
    async fn soft_delete_user(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<bool>;
    async fn search_users(
        &self,
        query: &str,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<User>, bool)>;
    async fn touch_last_active(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<()>;

    async fn upsert_device(&self, device: Device) -> AppResult<Device>;
    async fn find_device(&self, user_id: Uuid, device_id: &str) -> AppResult<Option<Device>>;
    async fn list_devices(&self, user_id: Uuid, active_only: bool) -> AppResult<Vec<Device>>;
    async fn update_device(&self, device: Device) -> AppResult<Option<Device>>;
    async fn revoke_device(
        &self,
        user_id: Uuid,
        device_id: &str,
        now: DateTime<Utc>,
    ) -> AppResult<bool>;
    async fn im_user_ids_for_users(&self, user_ids: &[Uuid]) -> AppResult<Vec<String>>;

    async fn create_session(&self, session: Session) -> AppResult<Session>;
    async fn find_session_by_hash(&self, hash: &str) -> AppResult<Option<Session>>;
    async fn find_session_by_id(&self, id: Uuid) -> AppResult<Option<Session>>;
    /// All refresh-token session rows for a user, newest first.
    async fn list_sessions(&self, user_id: Uuid) -> AppResult<Vec<Session>>;
    async fn mark_session_rotated(
        &self,
        old_id: Uuid,
        new_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool>;
    async fn revoke_session(&self, id: Uuid, reason: &str, now: DateTime<Utc>) -> AppResult<bool>;
    async fn revoke_session_family(
        &self,
        family_id: Uuid,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64>;
    async fn revoke_device_sessions(
        &self,
        user_id: Uuid,
        device_id: &str,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64>;
    async fn revoke_other_device_sessions(
        &self,
        user_id: Uuid,
        keep_device_id: &str,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64>;
    /// Revokes all active refresh-token sessions for a user (password reset).
    async fn revoke_all_sessions(
        &self,
        user_id: Uuid,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64>;
    /// Revokes every active device row for a user (account deletion).
    async fn revoke_all_devices(&self, user_id: Uuid, now: DateTime<Utc>) -> AppResult<u64>;
}

/// User-level BYOK AI settings (`user_ai_settings`).
#[async_trait]
pub trait UserAiSettingsRepo: Send + Sync {
    async fn find_ai_setting(&self, user_id: Uuid) -> AppResult<Option<UserAiSetting>>;
    async fn upsert_ai_setting(&self, setting: UserAiSetting) -> AppResult<UserAiSetting>;
    async fn delete_ai_setting(&self, user_id: Uuid) -> AppResult<bool>;
}

#[async_trait]
pub trait EmailCodeRepo: Send + Sync {
    async fn create_code(&self, code: EmailCode) -> AppResult<EmailCode>;
    /// Latest code for `(email, purpose)` ordered by `(created_at DESC, id DESC)`.
    async fn find_latest_code(
        &self,
        email: &str,
        purpose: EmailCodePurpose,
    ) -> AppResult<Option<EmailCode>>;
    /// Latest code for `email` across all purposes (for 60s cooldown).
    async fn latest_code_for_email(&self, email: &str) -> AppResult<Option<EmailCode>>;
    /// Codes for `email` created at/after `since`, ascending by created_at.
    async fn list_codes_since(
        &self,
        email: &str,
        since: DateTime<Utc>,
    ) -> AppResult<Vec<EmailCode>>;
    async fn count_codes_for_ip_since(&self, ip: &str, since: DateTime<Utc>) -> AppResult<i64>;
    async fn increment_code_attempts(&self, id: Uuid) -> AppResult<Option<EmailCode>>;
    /// Marks the code consumed; false if already consumed/missing.
    async fn consume_code(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<bool>;
}

#[async_trait]
pub trait FriendshipRepo: Send + Sync {
    async fn find_pair(&self, a: Uuid, b: Uuid) -> AppResult<Option<Friendship>>;
    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<Friendship>>;
    async fn create(&self, friendship: Friendship) -> AppResult<Friendship>;
    async fn update(&self, friendship: Friendship) -> AppResult<Option<Friendship>>;
    async fn list_for_user(
        &self,
        user_id: Uuid,
        incoming: Option<bool>,
        status: Option<crate::models::friend::FriendshipStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Friendship>, bool)>;
    /// Accepted friendships with the other user (tombstoned users included).
    async fn list_accepted_with_users(&self, user_id: Uuid) -> AppResult<Vec<(Friendship, User)>>;
    async fn delete_pair(&self, a: Uuid, b: Uuid) -> AppResult<bool>;
}

#[async_trait]
pub trait ConversationRepo: Send + Sync {
    async fn ensure_direct(
        &self,
        user_a: Uuid,
        user_b: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<(Conversation, bool)>;
    async fn find_conversation(&self, id: Uuid) -> AppResult<Option<Conversation>>;
    async fn find_group_conversation(&self, group_id: Uuid) -> AppResult<Option<Conversation>>;
    async fn find_member(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<ConversationMember>>;
    async fn list_members(
        &self,
        conversation_id: Uuid,
        active_only: bool,
    ) -> AppResult<Vec<ConversationMember>>;
    async fn list_user_conversations(
        &self,
        user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(Conversation, ConversationMember)>, bool)>;
    async fn update_member_settings(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        is_pinned: Option<bool>,
        is_muted: Option<bool>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>>;
    async fn update_read_cursor(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        seq: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>>;
    async fn clear_history(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>>;
    /// Adds a conversation member (used by group member add); sets left_at NULL if rejoining.
    async fn add_member(&self, member: ConversationMember) -> AppResult<()>;
    async fn set_member_left(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool>;
}

#[async_trait]
pub trait MessageRepo: Send + Sync {
    async fn insert_message_bundle(&self, bundle: NewMessageBundle) -> AppResult<Message>;
    async fn find_message(&self, id: Uuid) -> AppResult<Option<Message>>;
    async fn find_messages_by_ids(&self, ids: &[Uuid]) -> AppResult<Vec<Message>>;
    async fn find_by_sender_client_msg(
        &self,
        sender_id: Uuid,
        client_msg_id: Uuid,
    ) -> AppResult<Option<Message>>;
    /// Newest first, excludes seq <= after_seq, deleted messages are included
    /// (recalled rows are returned as deleted for DTO rendering).
    async fn list_messages_before(
        &self,
        conversation_id: Uuid,
        after_seq: i64,
        before_seq: Option<i64>,
        limit: i64,
    ) -> AppResult<Vec<Message>>;
    /// Oldest first for seq > after_seq.
    async fn list_messages_after(
        &self,
        conversation_id: Uuid,
        after_seq: i64,
        limit: i64,
    ) -> AppResult<Vec<Message>>;
    /// Soft tombstone for recall/delete: sets `deleted_at`, `delete_kind`
    /// (`recall` | `delete`), `deleted_by`, clears content, keeps the
    /// `message_attachments` links for audit/on-demand revocation, and marks
    /// the linked attachments as `deleted` in the same transaction. Idempotent
    /// (first tombstone wins).
    async fn recall_message(
        &self,
        id: Uuid,
        delete_kind: &str,
        deleted_by: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<Message>>;
    async fn list_message_attachments(
        &self,
        message_ids: &[Uuid],
    ) -> AppResult<Vec<(Uuid, Attachment)>>;
    async fn count_unread(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        after_seq: i64,
    ) -> AppResult<i64>;
    async fn count_all_unread(&self, user_id: Uuid) -> AppResult<i64>;
    async fn list_impersonation_text_messages(
        &self,
        contact_id: Uuid,
        actor_id: Uuid,
    ) -> AppResult<Vec<Message>>;
    async fn last_message(&self, conversation_id: Uuid) -> AppResult<Option<Message>>;
}

#[async_trait]
pub trait AttachmentRepo: Send + Sync {
    async fn create(&self, attachment: Attachment) -> AppResult<Attachment>;
    async fn find(&self, id: Uuid) -> AppResult<Option<Attachment>>;
    async fn find_many(&self, ids: &[Uuid]) -> AppResult<Vec<Attachment>>;
    async fn list_by_uploader(&self, uploader_id: Uuid) -> AppResult<Vec<Attachment>>;
    async fn complete(&self, params: CompleteAttachmentParams) -> AppResult<Option<Attachment>>;
    /// Unconditionally marks an attachment deleted (used by explicit delete,
    /// recall revocation, orphan cleanup of ready rows and AI-attachment GC).
    async fn mark_deleted(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Attachment>>;
    /// Atomically marks an attachment deleted **only if it is still `pending`**.
    /// Returns the updated row only when this call performed the transition, so
    /// failed/concurrent upload cleanup never touches a row another request
    /// already completed (`ready`) or revoked (`deleted`).
    async fn mark_deleted_if_pending(
        &self,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<Attachment>>;
    async fn is_linked(&self, id: Uuid) -> AppResult<bool>;
    /// Whether `user_id` may read this attachment's bytes through the media
    /// content proxy: uploader, avatar (any signed-in user), an active member
    /// of a conversation containing it, or a viewer allowed to see the moment
    /// that references it. Revoked attachments (linked to a tombstoned
    /// message) are never visible.
    async fn is_visible_to_user(&self, attachment_id: Uuid, user_id: Uuid) -> AppResult<bool>;
    /// On-demand revocation check for historical rows: true when the
    /// attachment is linked (via `message_attachments`) to any tombstoned
    /// (recalled/deleted) message.
    async fn is_revoked_by_message(&self, attachment_id: Uuid) -> AppResult<bool>;
    /// Expired pending uploads created before `created_before`, oldest first.
    async fn list_expired_pending(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>>;
    /// Ready `chat_image`/`chat_file` attachments created before
    /// `created_before` that are not linked to any live (non-deleted) message.
    async fn list_unlinked_ready_message_attachments(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>>;
    /// Ready `avatar`/`moment_image` attachments created before
    /// `created_before` that are not referenced by any user/group avatar or
    /// any moment media row (never-linked uploads eligible for slow cleanup).
    async fn list_unlinked_ready_aux_attachments(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>>;
    /// Ready/`deleted` attachments created before `created_before`, oldest
    /// first. Used by the periodic cleanup worker to sweep stale objects left
    /// at the original temporary presigned upload key (old presigned URLs can
    /// re-create that key after complete/delete until they expire).
    async fn list_non_pending_attachments_created_before(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>>;
}

#[async_trait]
pub trait MomentRepo: Send + Sync {
    async fn create_bundle(&self, bundle: NewMomentBundle) -> AppResult<Moment>;
    async fn find_moment(&self, id: Uuid) -> AppResult<Option<Moment>>;
    async fn soft_delete_moment(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Moment>>;
    async fn list_feed(
        &self,
        viewer_id: Uuid,
        friend_ids: &[Uuid],
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> AppResult<Vec<Moment>>;
    async fn list_user_moments(
        &self,
        author_id: Uuid,
        viewer_id: Uuid,
        is_friend: bool,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> AppResult<Vec<Moment>>;
    async fn list_media_for_moments(&self, moment_ids: &[Uuid]) -> AppResult<Vec<MomentMedia>>;
    async fn like(&self, moment_id: Uuid, user_id: Uuid, now: DateTime<Utc>) -> AppResult<bool>;
    async fn unlike(&self, moment_id: Uuid, user_id: Uuid) -> AppResult<bool>;
    async fn has_liked(&self, moment_id: Uuid, user_id: Uuid) -> AppResult<bool>;
    async fn list_likers(
        &self,
        moment_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<User>, bool)>;
    async fn create_comment(&self, comment: MomentComment) -> AppResult<MomentComment>;
    async fn find_comment(&self, id: Uuid) -> AppResult<Option<MomentComment>>;
    async fn list_comments(
        &self,
        moment_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<Vec<MomentComment>>;
    async fn soft_delete_comment(
        &self,
        moment_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<MomentComment>>;
}

#[async_trait]
pub trait VirtualContactRepo: Send + Sync {
    async fn create_bundle(&self, bundle: NewVirtualContactBundle) -> AppResult<()>;
    /// Includes tombstoned contacts (`user.deleted_at` may be `Some`).
    async fn find_virtual_contact(
        &self,
        contact_id: Uuid,
    ) -> AppResult<Option<(User, VirtualContact)>>;
    async fn list_owned(
        &self,
        owner_id: Uuid,
        include_deleted: bool,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(User, VirtualContact)>, bool)>;
    #[allow(clippy::too_many_arguments)]
    async fn update_virtual_contact(
        &self,
        contact_id: Uuid,
        display_name: String,
        avatar_attachment_id: Option<Uuid>,
        bio: String,
        persona: String,
        tagline: String,
        greeting: String,
        group_reply_mode: crate::models::group::GroupReplyMode,
        now: DateTime<Utc>,
    ) -> AppResult<Option<(User, VirtualContact)>>;
    /// Soft-deletes (users.deleted_at), cancels triggers/runs, removes sandbox
    /// sessions, returns the affected contact if it was active.
    async fn soft_delete_virtual_contact(
        &self,
        contact_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool>;

    async fn list_policies(&self, contact_id: Uuid) -> AppResult<Vec<VirtualContactPolicy>>;
    async fn upsert_policy(&self, policy: VirtualContactPolicy) -> AppResult<VirtualContactPolicy>;
    async fn delete_friend_policy(&self, contact_id: Uuid, friend_user_id: Uuid)
        -> AppResult<bool>;

    async fn list_memories(
        &self,
        contact_id: Uuid,
        source: Option<MemorySource>,
        query: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Memory>, bool)>;
    async fn find_memory_by_hash(
        &self,
        contact_id: Uuid,
        content_hash: &str,
    ) -> AppResult<Option<Memory>>;
    async fn insert_memory(&self, memory: Memory) -> AppResult<Memory>;
    async fn delete_memory(&self, contact_id: Uuid, memory_id: Uuid) -> AppResult<bool>;
    async fn clear_memories(
        &self,
        contact_id: Uuid,
        source: Option<MemorySource>,
    ) -> AppResult<u64>;
    async fn list_memories_for_context(
        &self,
        contact_id: Uuid,
        limit: i64,
    ) -> AppResult<Vec<Memory>>;
    /// Chronological impersonation memories (creator-authored impersonation
    /// content) used as persona distillation samples. AI-generated memories
    /// are never returned here.
    async fn list_impersonation_memories(&self, contact_id: Uuid) -> AppResult<Vec<Memory>>;
    /// Keeps only the newest `keep` memories for `(contact_id, source)` and
    /// deletes older ones. Returns the number of deleted rows. Used to bound
    /// automatically recorded memories (impersonation/AI) so they never grow
    /// without limit.
    async fn prune_memories(
        &self,
        contact_id: Uuid,
        source: MemorySource,
        keep: i64,
    ) -> AppResult<u64>;

    async fn create_distillation(
        &self,
        distillation: PersonaDistillation,
    ) -> AppResult<PersonaDistillation>;
    async fn find_distillation(
        &self,
        contact_id: Uuid,
        distillation_id: Uuid,
    ) -> AppResult<Option<PersonaDistillation>>;
    async fn list_distillations(
        &self,
        contact_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<PersonaDistillation>, bool)>;
    async fn apply_distillation(
        &self,
        contact_id: Uuid,
        distillation_id: Uuid,
        applied_by: Uuid,
        new_distilled_persona: Option<String>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<PersonaDistillation>>;
    async fn has_running_distillation(&self, contact_id: Uuid) -> AppResult<bool>;
    /// Claims pending (or stale running) distillation tasks for the worker.
    async fn claim_pending_distillations(
        &self,
        limit: i64,
        now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
    ) -> AppResult<Vec<PersonaDistillation>>;
    async fn save_distillation(
        &self,
        distillation: PersonaDistillation,
    ) -> AppResult<Option<PersonaDistillation>>;

    /// Debounced auto re-distillation queue: upsert with new `due_at`.
    async fn upsert_distill_job(&self, job: PersonaDistillJob) -> AppResult<PersonaDistillJob>;
    /// Atomically claims due jobs (`due_at <= now`), removing them from the queue.
    async fn claim_due_distill_jobs(
        &self,
        limit: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<PersonaDistillJob>>;
    async fn delete_distill_job(&self, contact_id: Uuid) -> AppResult<bool>;

    /// Idempotent by `(trigger_message_id, contact_id)`; returns existing row.
    async fn insert_trigger(&self, trigger: VcTrigger) -> AppResult<VcTrigger>;
    /// Claims due triggers. Stale `running` (and any queued) triggers whose
    /// `attempt >= max_attempts` are marked `failed` (`max_attempts_exceeded`)
    /// instead of being claimed again, bounding lock-timeout retries.
    async fn claim_triggers(
        &self,
        limit: i64,
        now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
        max_attempts: i32,
    ) -> AppResult<Vec<VcTrigger>>;
    async fn update_trigger(
        &self,
        id: Uuid,
        status: VcTriggerStatus,
        skip_reason: Option<String>,
        run_id: Option<Uuid>,
        error_code: Option<String>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<VcTrigger>>;
    async fn requeue_trigger(
        &self,
        id: Uuid,
        error_code: &str,
        available_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<VcTrigger>>;
    /// Debounce helper: atomically claims queued triggers for the same
    /// `(contact_id, conversation_id)` that are already available.
    async fn claim_pending_for_conversation(
        &self,
        contact_id: Uuid,
        conversation_id: Uuid,
        limit: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<VcTrigger>>;
    async fn list_triggers_for_contact(
        &self,
        contact_id: Uuid,
        limit: i64,
    ) -> AppResult<Vec<VcTrigger>>;

    async fn create_run(&self, run: VcRun) -> AppResult<VcRun>;
    async fn save_run(&self, run: VcRun) -> AppResult<Option<VcRun>>;
    async fn find_run(&self, contact_id: Uuid, run_id: Uuid) -> AppResult<Option<VcRun>>;
    async fn list_runs(
        &self,
        contact_id: Uuid,
        status: Option<VcRunStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<VcRun>, bool)>;
    async fn append_run_event(
        &self,
        run_id: Uuid,
        kind: VcRunEventKind,
        payload: serde_json::Value,
        now: DateTime<Utc>,
    ) -> AppResult<VcRunEvent>;
    async fn list_run_events(
        &self,
        run_id: Uuid,
        after_seq: i64,
        kinds: Option<&[VcRunEventKind]>,
        limit: i64,
    ) -> AppResult<Vec<VcRunEvent>>;

    async fn latest_sandbox_session(&self, contact_id: Uuid) -> AppResult<Option<SandboxSession>>;
    async fn find_sandbox_session(
        &self,
        contact_id: Uuid,
        session_id: Uuid,
    ) -> AppResult<Option<SandboxSession>>;
    async fn list_active_sandbox_sessions(&self) -> AppResult<Vec<SandboxSession>>;
    async fn create_sandbox_session(&self, session: SandboxSession) -> AppResult<SandboxSession>;
    async fn save_sandbox_session(
        &self,
        session: SandboxSession,
    ) -> AppResult<Option<SandboxSession>>;
    async fn append_sandbox_log(&self, log: NewSandboxLog) -> AppResult<SandboxLog>;
    async fn list_sandbox_logs(
        &self,
        contact_id: Uuid,
        session_id: Option<Uuid>,
        stream: Option<SandboxLogStream>,
        after_id: i64,
        limit: i64,
    ) -> AppResult<Vec<SandboxLog>>;

    async fn append_audit_log(&self, log: NewAuditLog) -> AppResult<()>;
}

#[async_trait]
pub trait SyncRepo: Send + Sync {
    async fn append_events(
        &self,
        events: &[NewSyncEvent],
        now: DateTime<Utc>,
    ) -> AppResult<Vec<SyncEvent>>;
    async fn list_events(
        &self,
        user_id: Uuid,
        after_id: i64,
        limit: i64,
    ) -> AppResult<(Vec<SyncEvent>, bool)>;
    async fn max_event_id(&self, user_id: Uuid) -> AppResult<i64>;
    async fn min_event_id(&self, user_id: Uuid) -> AppResult<Option<i64>>;
}
