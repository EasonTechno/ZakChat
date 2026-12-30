//! In-memory repositories used by the no-Docker test suite. All repos share
//! one mutex-protected `MemoryData` so multi-entity operations are atomic.

use std::sync::{Arc, Mutex, MutexGuard};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::ai::UserAiSetting;
use crate::models::attachment::{Attachment, CompleteAttachmentParams};
use crate::models::conversation::{Conversation, ConversationMember, ConversationType};
use crate::models::email_code::{EmailCode, EmailCodePurpose};
use crate::models::friend::{Friendship, FriendshipStatus};
use crate::models::group::{
    Group, GroupAnnouncement, GroupJoinRequest, GroupJoinRequestStatus, GroupMember, GroupRole,
};
use crate::models::message::{Message, MessageContentType, MessageSource};
use crate::models::moment::{Moment, MomentComment, MomentMedia, MomentVisibility};
use crate::models::sync::{NewSyncEvent, SyncEvent};
use crate::models::user::{Device, Session, User};
use crate::models::virtual_contact::*;
use crate::repos::traits::*;
use crate::repos::{GroupRepo, Repos};
use crate::validation::canonical_pair;

#[derive(Default)]
struct MemoryData {
    users: Vec<User>,
    devices: Vec<Device>,
    sessions: Vec<Session>,
    friendships: Vec<Friendship>,
    groups: Vec<Group>,
    group_members: Vec<GroupMember>,
    group_announcements: Vec<GroupAnnouncement>,
    group_announcement_acks: Vec<(Uuid, Uuid, DateTime<Utc>)>,
    group_join_requests: Vec<GroupJoinRequest>,
    conversations: Vec<Conversation>,
    conversation_members: Vec<ConversationMember>,
    messages: Vec<Message>,
    message_attachments: Vec<(Uuid, Uuid, i16)>,
    attachments: Vec<Attachment>,
    moments: Vec<Moment>,
    moments_media: Vec<MomentMedia>,
    moment_likes: Vec<(Uuid, Uuid, DateTime<Utc>)>,
    moment_comments: Vec<MomentComment>,
    virtual_contacts: Vec<VirtualContact>,
    policies: Vec<VirtualContactPolicy>,
    memories: Vec<Memory>,
    distillations: Vec<PersonaDistillation>,
    runs: Vec<VcRun>,
    triggers: Vec<VcTrigger>,
    run_events: Vec<VcRunEvent>,
    sandbox_sessions: Vec<SandboxSession>,
    sandbox_logs: Vec<SandboxLog>,
    next_sandbox_log_id: i64,
    #[allow(dead_code)]
    audit_logs: Vec<NewAuditLog>,
    sync_events: Vec<SyncEvent>,
    next_sync_event_id: i64,
    email_codes: Vec<EmailCode>,
    ai_settings: Vec<UserAiSetting>,
    distill_jobs: Vec<PersonaDistillJob>,
}

impl MemoryData {
    fn user(&self, id: Uuid) -> Option<&User> {
        self.users.iter().find(|u| u.id == id)
    }
    fn user_mut(&mut self, id: Uuid) -> Option<&mut User> {
        self.users.iter_mut().find(|u| u.id == id)
    }
    fn push_sync(&mut self, event: &NewSyncEvent, now: DateTime<Utc>) -> Vec<SyncEvent> {
        let mut created = Vec::new();
        for user_id in &event.user_ids {
            self.next_sync_event_id += 1;
            let row = SyncEvent {
                id: self.next_sync_event_id,
                user_id: *user_id,
                kind: event.kind.clone(),
                entity_type: event.entity_type.clone(),
                entity_id: event.entity_id,
                conversation_id: event.conversation_id,
                payload: event.payload.clone(),
                created_at: now,
            };
            self.sync_events.push(row.clone());
            created.push(row);
        }
        created
    }
    fn push_sync_many(&mut self, events: &[NewSyncEvent], now: DateTime<Utc>) {
        for event in events {
            self.push_sync(event, now);
        }
    }
}

#[derive(Clone)]
pub struct MemoryStore(Arc<Mutex<MemoryData>>);

impl MemoryStore {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(MemoryData::default())))
    }
    fn with<R>(&self, f: impl FnOnce(&mut MemoryData) -> R) -> R {
        let mut guard: MutexGuard<'_, MemoryData> =
            self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard)
    }
}

pub fn memory_repos() -> Repos {
    let store = MemoryStore::new();
    Repos {
        users: Arc::new(MemoryUserRepo(store.clone())),
        friendships: Arc::new(MemoryFriendshipRepo(store.clone())),
        conversations: Arc::new(MemoryConversationRepo(store.clone())),
        messages: Arc::new(MemoryMessageRepo(store.clone())),
        attachments: Arc::new(MemoryAttachmentRepo(store.clone())),
        moments: Arc::new(MemoryMomentRepo(store.clone())),
        virtual_contacts: Arc::new(MemoryVirtualContactRepo(store.clone())),
        sync: Arc::new(MemorySyncRepo(store.clone())),
        groups: Arc::new(MemoryGroupRepo(store.clone())),
        email_codes: Arc::new(MemoryEmailCodeRepo(store.clone())),
        ai_settings: Arc::new(MemoryAiSettingsRepo(store)),
    }
}

pub struct MemoryUserRepo(MemoryStore);
pub struct MemoryFriendshipRepo(MemoryStore);
pub struct MemoryConversationRepo(MemoryStore);
pub struct MemoryMessageRepo(MemoryStore);
pub struct MemoryAttachmentRepo(MemoryStore);
pub struct MemoryMomentRepo(MemoryStore);
pub struct MemoryVirtualContactRepo(MemoryStore);
pub struct MemorySyncRepo(MemoryStore);
pub struct MemoryGroupRepo(MemoryStore);
pub struct MemoryEmailCodeRepo(MemoryStore);
pub struct MemoryAiSettingsRepo(MemoryStore);

#[async_trait]
impl UserAiSettingsRepo for MemoryAiSettingsRepo {
    async fn find_ai_setting(&self, user_id: Uuid) -> AppResult<Option<UserAiSetting>> {
        self.0.with(|db| {
            Ok(db
                .ai_settings
                .iter()
                .find(|s| s.user_id == user_id)
                .cloned())
        })
    }
    async fn upsert_ai_setting(&self, setting: UserAiSetting) -> AppResult<UserAiSetting> {
        self.0.with(|db| {
            if let Some(existing) = db
                .ai_settings
                .iter_mut()
                .find(|s| s.user_id == setting.user_id)
            {
                *existing = setting.clone();
            } else {
                db.ai_settings.push(setting.clone());
            }
            Ok(setting)
        })
    }
    async fn delete_ai_setting(&self, user_id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            let before = db.ai_settings.len();
            db.ai_settings.retain(|s| s.user_id != user_id);
            Ok(db.ai_settings.len() < before)
        })
    }
}

#[async_trait]
impl UserRepo for MemoryUserRepo {
    async fn create_user(&self, user: User) -> AppResult<User> {
        self.0.with(|db| {
            if let Some(uname) = &user.username {
                if db.users.iter().any(|u| {
                    u.username
                        .as_deref()
                        .map(|x| x.eq_ignore_ascii_case(uname))
                        .unwrap_or(false)
                }) {
                    return Err(AppError::conflict("username_taken", "用户名已被占用"));
                }
            }
            if let Some(email) = &user.email {
                if db.users.iter().any(|u| {
                    u.email
                        .as_deref()
                        .map(|x| x.eq_ignore_ascii_case(email))
                        .unwrap_or(false)
                }) {
                    return Err(AppError::conflict("email_taken", "邮箱已被注册"));
                }
            }
            if db
                .users
                .iter()
                .any(|u| u.zak_id.eq_ignore_ascii_case(&user.zak_id))
            {
                return Err(AppError::conflict("zak_id_taken", "zak_id 已被占用"));
            }
            db.users.push(user.clone());
            Ok(user)
        })
    }

    async fn find_user(&self, id: Uuid) -> AppResult<Option<User>> {
        self.0.with(|db| Ok(db.user(id).cloned()))
    }

    async fn find_users_by_ids(&self, ids: &[Uuid]) -> AppResult<Vec<User>> {
        self.0.with(|db| {
            Ok(db
                .users
                .iter()
                .filter(|u| ids.contains(&u.id))
                .cloned()
                .collect())
        })
    }

    async fn find_by_username(&self, username: &str) -> AppResult<Option<User>> {
        self.0.with(|db| {
            Ok(db
                .users
                .iter()
                .find(|u| {
                    u.username
                        .as_deref()
                        .map(|x| x.eq_ignore_ascii_case(username))
                        .unwrap_or(false)
                })
                .cloned())
        })
    }

    async fn find_by_email(&self, email: &str) -> AppResult<Option<User>> {
        self.0.with(|db| {
            Ok(db
                .users
                .iter()
                .find(|u| {
                    u.email
                        .as_deref()
                        .map(|x| x.eq_ignore_ascii_case(email.trim()))
                        .unwrap_or(false)
                })
                .cloned())
        })
    }

    async fn find_by_zak_id(&self, zak_id: &str) -> AppResult<Option<User>> {
        self.0.with(|db| {
            Ok(db
                .users
                .iter()
                .find(|u| u.zak_id.eq_ignore_ascii_case(zak_id))
                .cloned())
        })
    }

    async fn update_profile(
        &self,
        id: Uuid,
        display_name: String,
        bio: String,
        avatar_attachment_id: Option<Uuid>,
        avatar_url: Option<String>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<User>> {
        self.0.with(|db| {
            let Some(u) = db.user_mut(id).filter(|u| u.deleted_at.is_none()) else {
                return Ok(None);
            };
            u.display_name = display_name;
            u.bio = bio;
            u.avatar_attachment_id = avatar_attachment_id;
            u.avatar_url = avatar_url;
            u.updated_at = now;
            Ok(Some(u.clone()))
        })
    }

    async fn update_password_hash(
        &self,
        id: Uuid,
        password_hash: String,
        now: DateTime<Utc>,
    ) -> AppResult<Option<User>> {
        self.0.with(|db| {
            let Some(u) = db.user_mut(id).filter(|u| u.deleted_at.is_none()) else {
                return Ok(None);
            };
            u.password_hash = Some(password_hash);
            u.token_version += 1;
            u.updated_at = now;
            Ok(Some(u.clone()))
        })
    }

    async fn soft_delete_user(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<bool> {
        self.0.with(|db| {
            let Some(u) = db.user_mut(id) else {
                return Ok(false);
            };
            if u.deleted_at.is_some() {
                return Ok(false);
            }
            u.deleted_at = Some(now);
            u.token_version += 1;
            u.updated_at = now;
            for s in db
                .sessions
                .iter_mut()
                .filter(|s| s.user_id == id && s.revoked_at.is_none())
            {
                s.revoked_at = Some(now);
                s.revoked_reason = Some("account_deleted".into());
            }
            Ok(true)
        })
    }

    async fn search_users(
        &self,
        query: &str,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<User>, bool)> {
        let q = query.trim().to_ascii_lowercase();
        self.0.with(|db| {
            let mut users: Vec<User> = db
                .users
                .iter()
                .filter(|u| {
                    u.deleted_at.is_none()
                        && (u.zak_id.eq_ignore_ascii_case(&q)
                            || u.display_name.to_ascii_lowercase().contains(&q))
                })
                .cloned()
                .collect();
            users.sort_by(|a, b| {
                a.display_name
                    .to_ascii_lowercase()
                    .cmp(&b.display_name.to_ascii_lowercase())
                    .then(a.id.cmp(&b.id))
            });
            let start = (offset.max(0) as usize).min(users.len());
            let limit = limit.max(0) as usize;
            let has_more = users.len() > start + limit;
            let items = users.drain(start..).take(limit).collect();
            Ok((items, has_more))
        })
    }

    async fn touch_last_active(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<()> {
        self.0.with(|db| {
            if let Some(u) = db.user_mut(id) {
                u.last_active_at = Some(now);
            }
            Ok(())
        })
    }

    async fn upsert_device(&self, device: Device) -> AppResult<Device> {
        self.0.with(|db| {
            if let Some(existing) = db
                .devices
                .iter_mut()
                .find(|d| d.user_id == device.user_id && d.device_id == device.device_id)
            {
                let created_at = existing.created_at;
                *existing = Device {
                    created_at,
                    ..device.clone()
                };
                return Ok(existing.clone());
            }
            db.devices.push(device.clone());
            Ok(device)
        })
    }

    async fn find_device(&self, user_id: Uuid, device_id: &str) -> AppResult<Option<Device>> {
        self.0.with(|db| {
            Ok(db
                .devices
                .iter()
                .find(|d| d.user_id == user_id && d.device_id == device_id)
                .cloned())
        })
    }

    async fn list_devices(&self, user_id: Uuid, active_only: bool) -> AppResult<Vec<Device>> {
        self.0.with(|db| {
            let mut items: Vec<Device> = db
                .devices
                .iter()
                .filter(|d| d.user_id == user_id && (!active_only || d.revoked_at.is_none()))
                .cloned()
                .collect();
            items.sort_by(|a, b| {
                b.created_at
                    .cmp(&a.created_at)
                    .then(a.device_id.cmp(&b.device_id))
            });
            Ok(items)
        })
    }

    async fn update_device(&self, device: Device) -> AppResult<Option<Device>> {
        self.0.with(|db| {
            let Some(existing) = db
                .devices
                .iter_mut()
                .find(|d| d.user_id == device.user_id && d.device_id == device.device_id)
            else {
                return Ok(None);
            };
            let created_at = existing.created_at;
            *existing = Device {
                created_at,
                ..device
            };
            Ok(Some(existing.clone()))
        })
    }

    async fn revoke_device(
        &self,
        user_id: Uuid,
        device_id: &str,
        now: DateTime<Utc>,
    ) -> AppResult<bool> {
        self.0.with(|db| {
            let Some(d) = db
                .devices
                .iter_mut()
                .find(|d| d.user_id == user_id && d.device_id == device_id)
            else {
                return Ok(false);
            };
            let was_active = d.revoked_at.is_none();
            d.revoked_at = Some(now);
            d.im_user_id = None;
            d.push_token = None;
            d.push_enabled = false;
            d.updated_at = now;
            Ok(was_active)
        })
    }

    async fn im_user_ids_for_users(&self, user_ids: &[Uuid]) -> AppResult<Vec<String>> {
        self.0.with(|db| {
            Ok(db
                .devices
                .iter()
                .filter(|d| user_ids.contains(&d.user_id) && d.revoked_at.is_none())
                .filter_map(|d| d.im_user_id.clone())
                .collect())
        })
    }

    async fn create_session(&self, session: Session) -> AppResult<Session> {
        self.0.with(|db| {
            if db
                .sessions
                .iter()
                .any(|s| s.refresh_token_hash == session.refresh_token_hash)
            {
                return Err(AppError::conflict("conflict", "session already exists"));
            }
            db.sessions.push(session.clone());
            Ok(session)
        })
    }

    async fn find_session_by_hash(&self, hash: &str) -> AppResult<Option<Session>> {
        self.0.with(|db| {
            Ok(db
                .sessions
                .iter()
                .find(|s| s.refresh_token_hash == hash)
                .cloned())
        })
    }

    async fn find_session_by_id(&self, id: Uuid) -> AppResult<Option<Session>> {
        self.0
            .with(|db| Ok(db.sessions.iter().find(|s| s.id == id).cloned()))
    }

    async fn list_sessions(&self, user_id: Uuid) -> AppResult<Vec<Session>> {
        self.0.with(|db| {
            let mut items: Vec<Session> = db
                .sessions
                .iter()
                .filter(|s| s.user_id == user_id)
                .cloned()
                .collect();
            items.sort_by(|a, b| b.issued_at.cmp(&a.issued_at).then(b.id.cmp(&a.id)));
            Ok(items)
        })
    }

    async fn mark_session_rotated(
        &self,
        old_id: Uuid,
        new_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool> {
        self.0.with(|db| {
            let Some(s) = db.sessions.iter_mut().find(|s| s.id == old_id) else {
                return Ok(false);
            };
            s.rotated_at = Some(now);
            s.replaced_by = Some(new_id);
            Ok(true)
        })
    }

    async fn revoke_session(&self, id: Uuid, reason: &str, now: DateTime<Utc>) -> AppResult<bool> {
        self.0.with(|db| {
            let Some(s) = db.sessions.iter_mut().find(|s| s.id == id) else {
                return Ok(false);
            };
            if s.revoked_at.is_none() {
                s.revoked_at = Some(now);
                s.revoked_reason = Some(reason.to_string());
                return Ok(true);
            }
            Ok(false)
        })
    }

    async fn revoke_session_family(
        &self,
        family_id: Uuid,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        self.0.with(|db| {
            let mut count = 0;
            for s in db
                .sessions
                .iter_mut()
                .filter(|s| s.family_id == family_id && s.revoked_at.is_none())
            {
                s.revoked_at = Some(now);
                s.revoked_reason = Some(reason.to_string());
                count += 1;
            }
            Ok(count)
        })
    }

    async fn revoke_device_sessions(
        &self,
        user_id: Uuid,
        device_id: &str,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        self.0.with(|db| {
            let mut count = 0;
            for s in db.sessions.iter_mut().filter(|s| {
                s.user_id == user_id && s.device_id == device_id && s.revoked_at.is_none()
            }) {
                s.revoked_at = Some(now);
                s.revoked_reason = Some(reason.to_string());
                count += 1;
            }
            Ok(count)
        })
    }

    async fn revoke_other_device_sessions(
        &self,
        user_id: Uuid,
        keep_device_id: &str,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        self.0.with(|db| {
            let mut count = 0;
            for s in db.sessions.iter_mut().filter(|s| {
                s.user_id == user_id && s.device_id != keep_device_id && s.revoked_at.is_none()
            }) {
                s.revoked_at = Some(now);
                s.revoked_reason = Some(reason.to_string());
                count += 1;
            }
            Ok(count)
        })
    }
    async fn revoke_all_sessions(
        &self,
        user_id: Uuid,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        self.0.with(|db| {
            let mut count = 0;
            for s in db
                .sessions
                .iter_mut()
                .filter(|s| s.user_id == user_id && s.revoked_at.is_none())
            {
                s.revoked_at = Some(now);
                s.revoked_reason = Some(reason.to_string());
                count += 1;
            }
            Ok(count)
        })
    }
    async fn revoke_all_devices(&self, user_id: Uuid, now: DateTime<Utc>) -> AppResult<u64> {
        self.0.with(|db| {
            let mut count = 0;
            for d in db
                .devices
                .iter_mut()
                .filter(|d| d.user_id == user_id && d.revoked_at.is_none())
            {
                d.revoked_at = Some(now);
                d.im_user_id = None;
                d.push_token = None;
                d.push_enabled = false;
                d.updated_at = now;
                count += 1;
            }
            Ok(count)
        })
    }
}

#[async_trait]
impl FriendshipRepo for MemoryFriendshipRepo {
    async fn find_pair(&self, a: Uuid, b: Uuid) -> AppResult<Option<Friendship>> {
        let (low, high) = canonical_pair(a, b);
        self.0.with(|db| {
            Ok(db
                .friendships
                .iter()
                .find(|f| canonical_pair(f.requester_id, f.addressee_id) == (low, high))
                .cloned())
        })
    }
    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<Friendship>> {
        self.0
            .with(|db| Ok(db.friendships.iter().find(|f| f.id == id).cloned()))
    }
    async fn create(&self, friendship: Friendship) -> AppResult<Friendship> {
        let (low, high) = canonical_pair(friendship.requester_id, friendship.addressee_id);
        self.0.with(|db| {
            if db
                .friendships
                .iter()
                .any(|f| canonical_pair(f.requester_id, f.addressee_id) == (low, high))
            {
                return Err(AppError::conflict("already_friends", "好友关系已存在"));
            }
            db.friendships.push(friendship.clone());
            Ok(friendship)
        })
    }
    async fn update(&self, friendship: Friendship) -> AppResult<Option<Friendship>> {
        self.0.with(|db| {
            let Some(existing) = db.friendships.iter_mut().find(|f| f.id == friendship.id) else {
                return Ok(None);
            };
            *existing = friendship;
            Ok(Some(existing.clone()))
        })
    }
    async fn list_for_user(
        &self,
        user_id: Uuid,
        incoming: Option<bool>,
        status: Option<FriendshipStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Friendship>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<Friendship> = db
                .friendships
                .iter()
                .filter(|f| {
                    let dir_ok = match incoming {
                        Some(true) => f.addressee_id == user_id,
                        Some(false) => f.requester_id == user_id,
                        None => f.requester_id == user_id || f.addressee_id == user_id,
                    };
                    dir_ok && status.map(|s| f.status == s).unwrap_or(true)
                })
                .cloned()
                .collect();
            items.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(b.id.cmp(&a.id)));
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            let items = items.drain(start..).take(limit).collect();
            Ok((items, has_more))
        })
    }
    async fn list_accepted_with_users(&self, user_id: Uuid) -> AppResult<Vec<(Friendship, User)>> {
        self.0.with(|db| {
            let mut out: Vec<(Friendship, User)> = db
                .friendships
                .iter()
                .filter(|f| {
                    f.status == FriendshipStatus::Accepted
                        && (f.requester_id == user_id || f.addressee_id == user_id)
                })
                .filter_map(|f| {
                    let other_id = if f.requester_id == user_id {
                        f.addressee_id
                    } else {
                        f.requester_id
                    };
                    db.user(other_id).map(|u| (f.clone(), u.clone()))
                })
                .collect();
            out.sort_by(|(_, a), (_, b)| {
                a.display_name
                    .to_ascii_lowercase()
                    .cmp(&b.display_name.to_ascii_lowercase())
                    .then(a.id.cmp(&b.id))
            });
            Ok(out)
        })
    }
    async fn delete_pair(&self, a: Uuid, b: Uuid) -> AppResult<bool> {
        let pair = canonical_pair(a, b);
        self.0.with(|db| {
            let before = db.friendships.len();
            db.friendships
                .retain(|f| canonical_pair(f.requester_id, f.addressee_id) != pair);
            Ok(db.friendships.len() < before)
        })
    }
}

fn new_conversation_member(
    conversation_id: Uuid,
    user_id: Uuid,
    role: GroupRole,
    now: DateTime<Utc>,
) -> ConversationMember {
    ConversationMember {
        conversation_id,
        user_id,
        role,
        last_read_seq: 0,
        cleared_before_seq: 0,
        is_pinned: false,
        is_muted: false,
        joined_at: now,
        left_at: None,
        updated_at: now,
    }
}

#[async_trait]
impl ConversationRepo for MemoryConversationRepo {
    async fn ensure_direct(
        &self,
        user_a: Uuid,
        user_b: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<(Conversation, bool)> {
        let key = crate::validation::direct_key(user_a, user_b);
        self.0.with(|db| {
            if let Some(existing) = db
                .conversations
                .iter()
                .find(|c| c.direct_key.as_deref() == Some(key.as_str()))
            {
                return Ok((existing.clone(), false));
            }
            let conv = Conversation {
                id: Uuid::new_v4(),
                conversation_type: ConversationType::Direct,
                group_id: None,
                direct_key: Some(key),
                last_seq: 0,
                last_message_id: None,
                last_message_at: None,
                created_at: now,
                updated_at: now,
            };
            db.conversations.push(conv.clone());
            db.conversation_members.push(new_conversation_member(
                conv.id,
                user_a,
                GroupRole::Member,
                now,
            ));
            db.conversation_members.push(new_conversation_member(
                conv.id,
                user_b,
                GroupRole::Member,
                now,
            ));
            Ok((conv, true))
        })
    }
    async fn find_conversation(&self, id: Uuid) -> AppResult<Option<Conversation>> {
        self.0
            .with(|db| Ok(db.conversations.iter().find(|c| c.id == id).cloned()))
    }
    async fn find_group_conversation(&self, group_id: Uuid) -> AppResult<Option<Conversation>> {
        self.0.with(|db| {
            Ok(db
                .conversations
                .iter()
                .find(|c| c.group_id == Some(group_id))
                .cloned())
        })
    }
    async fn find_member(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<ConversationMember>> {
        self.0.with(|db| {
            Ok(db
                .conversation_members
                .iter()
                .find(|m| m.conversation_id == conversation_id && m.user_id == user_id)
                .cloned())
        })
    }
    async fn list_members(
        &self,
        conversation_id: Uuid,
        active_only: bool,
    ) -> AppResult<Vec<ConversationMember>> {
        self.0.with(|db| {
            let mut items: Vec<ConversationMember> = db
                .conversation_members
                .iter()
                .filter(|m| {
                    m.conversation_id == conversation_id && (!active_only || m.left_at.is_none())
                })
                .cloned()
                .collect();
            items.sort_by_key(|m| m.user_id);
            Ok(items)
        })
    }
    async fn list_user_conversations(
        &self,
        user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(Conversation, ConversationMember)>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<(Conversation, ConversationMember)> = db
                .conversation_members
                .iter()
                .filter(|m| m.user_id == user_id && m.left_at.is_none())
                .filter_map(|m| {
                    db.conversations
                        .iter()
                        .find(|c| c.id == m.conversation_id)
                        .map(|c| (c.clone(), m.clone()))
                })
                .collect();
            items.sort_by(|(ca, ma), (cb, mb)| {
                mb.is_pinned
                    .cmp(&ma.is_pinned)
                    .then(
                        cb.last_message_at
                            .unwrap_or(DateTime::<Utc>::MIN_UTC)
                            .cmp(&ca.last_message_at.unwrap_or(DateTime::<Utc>::MIN_UTC)),
                    )
                    .then(cb.updated_at.cmp(&ca.updated_at))
                    .then(ca.id.cmp(&cb.id))
            });
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            let items = items.drain(start..).take(limit).collect();
            Ok((items, has_more))
        })
    }
    async fn update_member_settings(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        is_pinned: Option<bool>,
        is_muted: Option<bool>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>> {
        self.0.with(|db| {
            let Some(m) = db.conversation_members.iter_mut().find(|m| {
                m.conversation_id == conversation_id && m.user_id == user_id && m.left_at.is_none()
            }) else {
                return Ok(None);
            };
            if let Some(v) = is_pinned {
                m.is_pinned = v;
            }
            if let Some(v) = is_muted {
                m.is_muted = v;
            }
            m.updated_at = now;
            Ok(Some(m.clone()))
        })
    }
    async fn update_read_cursor(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        seq: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>> {
        self.0.with(|db| {
            let Some(m) = db.conversation_members.iter_mut().find(|m| {
                m.conversation_id == conversation_id && m.user_id == user_id && m.left_at.is_none()
            }) else {
                return Ok(None);
            };
            m.last_read_seq = m.last_read_seq.max(seq);
            m.updated_at = now;
            Ok(Some(m.clone()))
        })
    }
    async fn clear_history(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>> {
        self.0.with(|db| {
            let last_seq = db
                .conversations
                .iter()
                .find(|c| c.id == conversation_id)
                .map(|c| c.last_seq)
                .unwrap_or(0);
            let Some(m) = db.conversation_members.iter_mut().find(|m| {
                m.conversation_id == conversation_id && m.user_id == user_id && m.left_at.is_none()
            }) else {
                return Ok(None);
            };
            m.cleared_before_seq = last_seq;
            m.updated_at = now;
            Ok(Some(m.clone()))
        })
    }
    async fn add_member(&self, member: ConversationMember) -> AppResult<()> {
        self.0.with(|db| {
            if let Some(existing) = db.conversation_members.iter_mut().find(|m| {
                m.conversation_id == member.conversation_id && m.user_id == member.user_id
            }) {
                existing.left_at = None;
                existing.joined_at = member.joined_at;
                existing.updated_at = member.updated_at;
                return Ok(());
            }
            db.conversation_members.push(member);
            Ok(())
        })
    }
    async fn set_member_left(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool> {
        self.0.with(|db| {
            let Some(m) = db.conversation_members.iter_mut().find(|m| {
                m.conversation_id == conversation_id && m.user_id == user_id && m.left_at.is_none()
            }) else {
                return Ok(false);
            };
            m.left_at = Some(now);
            m.updated_at = now;
            Ok(true)
        })
    }
}

#[async_trait]
impl MessageRepo for MemoryMessageRepo {
    async fn insert_message_bundle(&self, mut bundle: NewMessageBundle) -> AppResult<Message> {
        self.0.with(|db| {
            let sender_id = bundle.message.sender_id;
            if let Some(sid) = sender_id {
                if db.messages.iter().any(|m| {
                    m.sender_id == Some(sid) && m.client_msg_id == bundle.message.client_msg_id
                }) {
                    return Err(AppError::conflict("conflict", "duplicate client_msg_id"));
                }
            }
            let Some(conv) = db
                .conversations
                .iter_mut()
                .find(|c| c.id == bundle.message.conversation_id)
            else {
                return Err(AppError::not_found());
            };
            conv.last_seq += 1;
            bundle.message.seq = conv.last_seq;
            conv.last_message_id = Some(bundle.message.id);
            conv.last_message_at = Some(bundle.message.created_at);
            conv.updated_at = bundle.message.created_at;
            db.messages.push(bundle.message.clone());
            for (idx, att) in bundle.attachment_ids.iter().enumerate() {
                db.message_attachments
                    .push((bundle.message.id, *att, idx as i16));
            }
            let now = bundle.message.created_at;
            db.push_sync_many(&bundle.sync_events, now);
            Ok(bundle.message)
        })
    }
    async fn find_message(&self, id: Uuid) -> AppResult<Option<Message>> {
        self.0
            .with(|db| Ok(db.messages.iter().find(|m| m.id == id).cloned()))
    }
    async fn find_messages_by_ids(&self, ids: &[Uuid]) -> AppResult<Vec<Message>> {
        self.0.with(|db| {
            Ok(db
                .messages
                .iter()
                .filter(|m| ids.contains(&m.id))
                .cloned()
                .collect())
        })
    }
    async fn find_by_sender_client_msg(
        &self,
        sender_id: Uuid,
        client_msg_id: Uuid,
    ) -> AppResult<Option<Message>> {
        self.0.with(|db| {
            Ok(db
                .messages
                .iter()
                .find(|m| m.sender_id == Some(sender_id) && m.client_msg_id == client_msg_id)
                .cloned())
        })
    }
    async fn list_messages_before(
        &self,
        conversation_id: Uuid,
        after_seq: i64,
        before_seq: Option<i64>,
        limit: i64,
    ) -> AppResult<Vec<Message>> {
        self.0.with(|db| {
            let mut items: Vec<Message> = db
                .messages
                .iter()
                .filter(|m| {
                    m.conversation_id == conversation_id
                        && m.seq > after_seq
                        && before_seq.map(|b| m.seq < b).unwrap_or(true)
                })
                .cloned()
                .collect();
            items.sort_by_key(|m| std::cmp::Reverse(m.seq));
            let limit = limit.max(0) as usize;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok(items)
        })
    }
    async fn list_messages_after(
        &self,
        conversation_id: Uuid,
        after_seq: i64,
        limit: i64,
    ) -> AppResult<Vec<Message>> {
        self.0.with(|db| {
            let mut items: Vec<Message> = db
                .messages
                .iter()
                .filter(|m| m.conversation_id == conversation_id && m.seq > after_seq)
                .cloned()
                .collect();
            items.sort_by_key(|m| m.seq);
            let limit = limit.max(0) as usize;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok(items)
        })
    }
    async fn recall_message(
        &self,
        id: Uuid,
        delete_kind: &str,
        deleted_by: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<Message>> {
        self.0.with(|db| {
            let Some(index) = db.messages.iter().position(|m| m.id == id) else {
                return Ok(None);
            };
            if db.messages[index].deleted_at.is_none() {
                let m = &mut db.messages[index];
                m.deleted_at = Some(now);
                m.delete_kind = Some(delete_kind.to_string());
                m.deleted_by = Some(deleted_by);
                m.content = None;
                m.mention_user_ids.clear();
                m.mention_all = false;
            }
            let message = db.messages[index].clone();
            let linked: Vec<Uuid> = db
                .message_attachments
                .iter()
                .filter(|(mid, _, _)| *mid == id)
                .map(|(_, aid, _)| *aid)
                .collect();
            for att in db.attachments.iter_mut().filter(|a| linked.contains(&a.id)) {
                att.status = crate::models::attachment::AttachmentStatus::Deleted;
                if att.deleted_at.is_none() {
                    att.deleted_at = Some(now);
                }
            }
            Ok(Some(message))
        })
    }
    async fn list_message_attachments(
        &self,
        message_ids: &[Uuid],
    ) -> AppResult<Vec<(Uuid, Attachment)>> {
        self.0.with(|db| {
            let mut rows: Vec<(Uuid, Uuid, i16)> = db
                .message_attachments
                .iter()
                .filter(|(mid, _, _)| message_ids.contains(mid))
                .cloned()
                .collect();
            rows.sort_by_key(|(mid, _, pos)| (*mid, *pos));
            Ok(rows
                .into_iter()
                .filter_map(|(mid, aid, _)| {
                    db.attachments
                        .iter()
                        .find(|a| a.id == aid)
                        .map(|a| (mid, a.clone()))
                })
                .collect())
        })
    }
    async fn count_unread(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        after_seq: i64,
    ) -> AppResult<i64> {
        self.0.with(|db| {
            Ok(db
                .messages
                .iter()
                .filter(|m| {
                    m.conversation_id == conversation_id
                        && m.seq > after_seq
                        && m.sender_id != Some(user_id)
                        && m.deleted_at.is_none()
                        && m.source != MessageSource::System
                })
                .count() as i64)
        })
    }
    async fn count_all_unread(&self, user_id: Uuid) -> AppResult<i64> {
        self.0.with(|db| {
            let mut total = 0i64;
            for m in db
                .conversation_members
                .iter()
                .filter(|m| m.user_id == user_id && m.left_at.is_none())
            {
                let after = m.last_read_seq.max(m.cleared_before_seq);
                total += db
                    .messages
                    .iter()
                    .filter(|msg| {
                        msg.conversation_id == m.conversation_id
                            && msg.seq > after
                            && msg.sender_id != Some(user_id)
                            && msg.deleted_at.is_none()
                            && msg.source != MessageSource::System
                    })
                    .count() as i64;
            }
            Ok(total)
        })
    }
    async fn list_impersonation_text_messages(
        &self,
        contact_id: Uuid,
        actor_id: Uuid,
    ) -> AppResult<Vec<Message>> {
        self.0.with(|db| {
            let mut items: Vec<Message> = db
                .messages
                .iter()
                .filter(|m| {
                    m.sender_id == Some(contact_id)
                        && m.source == MessageSource::Impersonation
                        && m.actor_id == Some(actor_id)
                        && m.content_type == MessageContentType::Text
                        && m.deleted_at.is_none()
                        && m.content
                            .as_deref()
                            .map(|c| !c.trim().is_empty())
                            .unwrap_or(false)
                })
                .cloned()
                .collect();
            items.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
            Ok(items)
        })
    }
    async fn last_message(&self, conversation_id: Uuid) -> AppResult<Option<Message>> {
        self.0.with(|db| {
            let last_id = db
                .conversations
                .iter()
                .find(|c| c.id == conversation_id)
                .and_then(|c| c.last_message_id);
            if let Some(id) = last_id {
                if let Some(m) = db.messages.iter().find(|m| m.id == id) {
                    return Ok(Some(m.clone()));
                }
            }
            let mut items: Vec<Message> = db
                .messages
                .iter()
                .filter(|m| m.conversation_id == conversation_id)
                .cloned()
                .collect();
            items.sort_by_key(|m| std::cmp::Reverse(m.seq));
            Ok(items.into_iter().next())
        })
    }
}

#[async_trait]
impl AttachmentRepo for MemoryAttachmentRepo {
    async fn create(&self, attachment: Attachment) -> AppResult<Attachment> {
        self.0.with(|db| {
            db.attachments.push(attachment.clone());
            Ok(attachment)
        })
    }
    async fn find(&self, id: Uuid) -> AppResult<Option<Attachment>> {
        self.0
            .with(|db| Ok(db.attachments.iter().find(|a| a.id == id).cloned()))
    }
    async fn find_many(&self, ids: &[Uuid]) -> AppResult<Vec<Attachment>> {
        self.0.with(|db| {
            Ok(db
                .attachments
                .iter()
                .filter(|a| ids.contains(&a.id))
                .cloned()
                .collect())
        })
    }
    async fn list_by_uploader(&self, uploader_id: Uuid) -> AppResult<Vec<Attachment>> {
        self.0.with(|db| {
            Ok(db
                .attachments
                .iter()
                .filter(|a| a.uploader_id == uploader_id)
                .cloned()
                .collect())
        })
    }
    async fn complete(&self, params: CompleteAttachmentParams) -> AppResult<Option<Attachment>> {
        self.0.with(|db| {
            let pending = crate::models::attachment::AttachmentStatus::Pending;
            let Some(a) = db.attachments.iter_mut().find(|a| {
                a.id == params.id && a.uploader_id == params.uploader_id && a.status == pending
            }) else {
                return Ok(None);
            };
            a.status = crate::models::attachment::AttachmentStatus::Ready;
            a.object_key = params.object_key;
            a.width = params.width.or(a.width);
            a.height = params.height.or(a.height);
            a.sha256 = params.sha256.or_else(|| a.sha256.clone());
            a.completed_at = Some(params.now);
            Ok(Some(a.clone()))
        })
    }
    async fn mark_deleted(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Attachment>> {
        self.0.with(|db| {
            let Some(a) = db.attachments.iter_mut().find(|a| a.id == id) else {
                return Ok(None);
            };
            a.status = crate::models::attachment::AttachmentStatus::Deleted;
            a.deleted_at = Some(now);
            Ok(Some(a.clone()))
        })
    }
    async fn mark_deleted_if_pending(
        &self,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<Attachment>> {
        self.0.with(|db| {
            let pending = crate::models::attachment::AttachmentStatus::Pending;
            let Some(a) = db
                .attachments
                .iter_mut()
                .find(|a| a.id == id && a.status == pending)
            else {
                return Ok(None);
            };
            a.status = crate::models::attachment::AttachmentStatus::Deleted;
            a.deleted_at = Some(now);
            Ok(Some(a.clone()))
        })
    }
    async fn is_linked(&self, id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            Ok(db.message_attachments.iter().any(|(_, aid, _)| *aid == id)
                || db.moments_media.iter().any(|m| m.attachment_id == id))
        })
    }
    async fn is_visible_to_user(&self, attachment_id: Uuid, user_id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            use crate::models::attachment::AttachmentStatus;
            let Some(att) = db.attachments.iter().find(|a| a.id == attachment_id) else {
                return Ok(false);
            };
            if att.status != AttachmentStatus::Ready || att.deleted_at.is_some() {
                return Ok(false);
            }
            let revoked = db.message_attachments.iter().any(|(mid, aid, _)| {
                *aid == attachment_id
                    && db
                        .messages
                        .iter()
                        .any(|m| m.id == *mid && m.deleted_at.is_some())
            });
            if revoked {
                return Ok(false);
            }
            if att.uploader_id == user_id
                || att.purpose == crate::models::attachment::AttachmentPurpose::Avatar
            {
                return Ok(true);
            }
            let in_conversation = db.message_attachments.iter().any(|(mid, aid, _)| {
                *aid == attachment_id
                    && db.messages.iter().any(|m| {
                        m.id == *mid
                            && m.deleted_at.is_none()
                            && db.conversation_members.iter().any(|cm| {
                                cm.conversation_id == m.conversation_id
                                    && cm.user_id == user_id
                                    && cm.left_at.is_none()
                            })
                    })
            });
            if in_conversation {
                return Ok(true);
            }
            let in_moment = db.moments_media.iter().any(|mm| {
                mm.attachment_id == attachment_id
                    && db.moments.iter().any(|mo| {
                        mo.id == mm.moment_id
                            && mo.deleted_at.is_none()
                            && (mo.author_id == user_id
                                || mo.visibility == MomentVisibility::Public
                                || (mo.visibility == MomentVisibility::Friends
                                    && db.friendships.iter().any(|f| {
                                        f.status == FriendshipStatus::Accepted
                                            && ((f.requester_id == mo.author_id
                                                && f.addressee_id == user_id)
                                                || (f.addressee_id == mo.author_id
                                                    && f.requester_id == user_id))
                                    })))
                    })
            });
            Ok(in_moment)
        })
    }
    async fn is_revoked_by_message(&self, attachment_id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            Ok(db.message_attachments.iter().any(|(mid, aid, _)| {
                *aid == attachment_id
                    && db
                        .messages
                        .iter()
                        .any(|m| m.id == *mid && m.deleted_at.is_some())
            }))
        })
    }
    async fn list_expired_pending(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        self.0.with(|db| {
            let mut items: Vec<Attachment> = db
                .attachments
                .iter()
                .filter(|a| {
                    a.status == crate::models::attachment::AttachmentStatus::Pending
                        && a.created_at < created_before
                })
                .cloned()
                .collect();
            items.sort_by_key(|a| a.created_at);
            items.truncate(limit.max(0) as usize);
            Ok(items)
        })
    }
    async fn list_unlinked_ready_message_attachments(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        self.0.with(|db| {
            use crate::models::attachment::{AttachmentPurpose, AttachmentStatus};
            let mut items: Vec<Attachment> = db
                .attachments
                .iter()
                .filter(|a| {
                    a.status == AttachmentStatus::Ready
                        && matches!(
                            a.purpose,
                            AttachmentPurpose::ChatImage | AttachmentPurpose::ChatFile
                        )
                        && a.created_at < created_before
                        && !db.message_attachments.iter().any(|(mid, aid, _)| {
                            *aid == a.id
                                && db
                                    .messages
                                    .iter()
                                    .any(|m| m.id == *mid && m.deleted_at.is_none())
                        })
                })
                .cloned()
                .collect();
            items.sort_by_key(|a| a.created_at);
            items.truncate(limit.max(0) as usize);
            Ok(items)
        })
    }

    async fn list_unlinked_ready_aux_attachments(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        self.0.with(|db| {
            use crate::models::attachment::{AttachmentPurpose, AttachmentStatus};
            let mut items: Vec<Attachment> = db
                .attachments
                .iter()
                .filter(|a| {
                    a.status == AttachmentStatus::Ready
                        && matches!(
                            a.purpose,
                            AttachmentPurpose::Avatar | AttachmentPurpose::MomentImage
                        )
                        && a.created_at < created_before
                        && !db.moments_media.iter().any(|mm| mm.attachment_id == a.id)
                        && !db
                            .message_attachments
                            .iter()
                            .any(|(_, aid, _)| *aid == a.id)
                        && !db.users.iter().any(|u| {
                            u.avatar_attachment_id == Some(a.id)
                                || u.avatar_url
                                    .as_deref()
                                    .is_some_and(|url| url.contains(&a.id.to_string()))
                        })
                        && !db
                            .groups
                            .iter()
                            .any(|g| g.avatar_attachment_id == Some(a.id))
                })
                .cloned()
                .collect();
            items.sort_by_key(|a| a.created_at);
            items.truncate(limit.max(0) as usize);
            Ok(items)
        })
    }

    async fn list_non_pending_attachments_created_before(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        self.0.with(|db| {
            use crate::models::attachment::AttachmentStatus;
            let mut items: Vec<Attachment> = db
                .attachments
                .iter()
                .filter(|a| a.status != AttachmentStatus::Pending && a.created_at < created_before)
                .cloned()
                .collect();
            items.sort_by_key(|a| a.created_at);
            items.truncate(limit.max(0) as usize);
            Ok(items)
        })
    }
}

fn moment_after_cursor(m: &Moment, cursor: Option<(DateTime<Utc>, Uuid)>) -> bool {
    match cursor {
        None => true,
        Some((c_at, c_id)) => m.created_at < c_at || (m.created_at == c_at && m.id < c_id),
    }
}

#[async_trait]
impl MomentRepo for MemoryMomentRepo {
    async fn create_bundle(&self, bundle: NewMomentBundle) -> AppResult<Moment> {
        self.0.with(|db| {
            db.moments.push(bundle.moment.clone());
            for media in bundle.media {
                db.moments_media.push(media);
            }
            db.push_sync_many(&bundle.sync_events, bundle.moment.created_at);
            Ok(bundle.moment)
        })
    }
    async fn find_moment(&self, id: Uuid) -> AppResult<Option<Moment>> {
        self.0.with(|db| {
            Ok(db
                .moments
                .iter()
                .find(|m| m.id == id && m.deleted_at.is_none())
                .cloned())
        })
    }
    async fn soft_delete_moment(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Moment>> {
        self.0.with(|db| {
            let Some(m) = db
                .moments
                .iter_mut()
                .find(|m| m.id == id && m.deleted_at.is_none())
            else {
                return Ok(None);
            };
            m.deleted_at = Some(now);
            m.updated_at = now;
            Ok(Some(m.clone()))
        })
    }
    async fn list_feed(
        &self,
        viewer_id: Uuid,
        friend_ids: &[Uuid],
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> AppResult<Vec<Moment>> {
        self.0.with(|db| {
            let mut items: Vec<Moment> = db
                .moments
                .iter()
                .filter(|m| {
                    m.deleted_at.is_none()
                        && moment_after_cursor(m, cursor)
                        && (m.author_id == viewer_id
                            || m.visibility == MomentVisibility::Public
                            || (m.visibility == MomentVisibility::Friends
                                && friend_ids.contains(&m.author_id)))
                })
                .cloned()
                .collect();
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
            let limit = limit.max(0) as usize;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok(items)
        })
    }
    async fn list_user_moments(
        &self,
        author_id: Uuid,
        viewer_id: Uuid,
        is_friend: bool,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> AppResult<Vec<Moment>> {
        self.0.with(|db| {
            let mut items: Vec<Moment> = db
                .moments
                .iter()
                .filter(|m| {
                    m.deleted_at.is_none()
                        && m.author_id == author_id
                        && moment_after_cursor(m, cursor)
                        && (author_id == viewer_id
                            || m.visibility == MomentVisibility::Public
                            || (is_friend && m.visibility == MomentVisibility::Friends))
                })
                .cloned()
                .collect();
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
            let limit = limit.max(0) as usize;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok(items)
        })
    }
    async fn list_media_for_moments(&self, moment_ids: &[Uuid]) -> AppResult<Vec<MomentMedia>> {
        self.0.with(|db| {
            let mut items: Vec<MomentMedia> = db
                .moments_media
                .iter()
                .filter(|m| moment_ids.contains(&m.moment_id))
                .cloned()
                .collect();
            items.sort_by(|a, b| {
                a.moment_id
                    .cmp(&b.moment_id)
                    .then(a.position.cmp(&b.position))
            });
            Ok(items)
        })
    }
    async fn like(&self, moment_id: Uuid, user_id: Uuid, now: DateTime<Utc>) -> AppResult<bool> {
        self.0.with(|db| {
            if db
                .moment_likes
                .iter()
                .any(|(mid, uid, _)| *mid == moment_id && *uid == user_id)
            {
                return Ok(false);
            }
            db.moment_likes.push((moment_id, user_id, now));
            if let Some(m) = db.moments.iter_mut().find(|m| m.id == moment_id) {
                m.like_count += 1;
            }
            Ok(true)
        })
    }
    async fn unlike(&self, moment_id: Uuid, user_id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            let before = db.moment_likes.len();
            db.moment_likes
                .retain(|(mid, uid, _)| !(*mid == moment_id && *uid == user_id));
            let removed = db.moment_likes.len() < before;
            if removed {
                if let Some(m) = db.moments.iter_mut().find(|m| m.id == moment_id) {
                    m.like_count = (m.like_count - 1).max(0);
                }
            }
            Ok(removed)
        })
    }
    async fn has_liked(&self, moment_id: Uuid, user_id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            Ok(db
                .moment_likes
                .iter()
                .any(|(mid, uid, _)| *mid == moment_id && *uid == user_id))
        })
    }
    async fn list_likers(
        &self,
        moment_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<User>, bool)> {
        self.0.with(|db| {
            let mut likes: Vec<(Uuid, Uuid, DateTime<Utc>)> = db
                .moment_likes
                .iter()
                .filter(|(mid, _, _)| *mid == moment_id)
                .cloned()
                .collect();
            likes.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
            let users: Vec<User> = likes
                .into_iter()
                .filter_map(|(_, uid, _)| db.user(uid).cloned())
                .collect();
            let start = (offset.max(0) as usize).min(users.len());
            let limit = limit.max(0) as usize;
            let has_more = users.len() > start + limit;
            Ok((
                users.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn create_comment(&self, comment: MomentComment) -> AppResult<MomentComment> {
        self.0.with(|db| {
            db.moment_comments.push(comment.clone());
            if let Some(m) = db.moments.iter_mut().find(|m| m.id == comment.moment_id) {
                m.comment_count += 1;
            }
            Ok(comment)
        })
    }
    async fn find_comment(&self, id: Uuid) -> AppResult<Option<MomentComment>> {
        self.0
            .with(|db| Ok(db.moment_comments.iter().find(|c| c.id == id).cloned()))
    }
    async fn list_comments(
        &self,
        moment_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<Vec<MomentComment>> {
        self.0.with(|db| {
            let mut items: Vec<MomentComment> = db
                .moment_comments
                .iter()
                .filter(|c| c.moment_id == moment_id && c.deleted_at.is_none())
                .cloned()
                .collect();
            items.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
            Ok(items
                .into_iter()
                .skip(offset.max(0) as usize)
                .take(limit.max(0) as usize)
                .collect())
        })
    }
    async fn soft_delete_comment(
        &self,
        moment_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<MomentComment>> {
        self.0.with(|db| {
            let Some(c) = db
                .moment_comments
                .iter_mut()
                .find(|c| c.id == id && c.moment_id == moment_id && c.deleted_at.is_none())
            else {
                return Ok(None);
            };
            c.deleted_at = Some(now);
            let clone = c.clone();
            if let Some(m) = db.moments.iter_mut().find(|m| m.id == moment_id) {
                m.comment_count = (m.comment_count - 1).max(0);
            }
            Ok(Some(clone))
        })
    }
}

#[async_trait]
impl VirtualContactRepo for MemoryVirtualContactRepo {
    async fn create_bundle(&self, bundle: NewVirtualContactBundle) -> AppResult<()> {
        self.0.with(|db| {
            if db
                .users
                .iter()
                .any(|u| u.zak_id.eq_ignore_ascii_case(&bundle.user.zak_id))
            {
                return Err(AppError::conflict("zak_id_taken", "zak_id 已被占用"));
            }
            db.users.push(bundle.user);
            db.virtual_contacts.push(bundle.contact);
            db.policies.push(bundle.default_policy);
            db.friendships.push(bundle.friendship);
            Ok(())
        })
    }
    async fn find_virtual_contact(
        &self,
        contact_id: Uuid,
    ) -> AppResult<Option<(User, VirtualContact)>> {
        self.0.with(|db| {
            let Some(user) = db.user(contact_id).filter(|u| u.is_virtual) else {
                return Ok(None);
            };
            let Some(contact) = db.virtual_contacts.iter().find(|c| c.user_id == contact_id) else {
                return Ok(None);
            };
            Ok(Some((user.clone(), contact.clone())))
        })
    }
    async fn list_owned(
        &self,
        owner_id: Uuid,
        include_deleted: bool,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(User, VirtualContact)>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<(User, VirtualContact)> = db
                .virtual_contacts
                .iter()
                .filter(|c| {
                    db.user(c.user_id)
                        .map(|u| {
                            u.is_virtual
                                && u.owner_id == Some(owner_id)
                                && (include_deleted || u.deleted_at.is_none())
                        })
                        .unwrap_or(false)
                })
                .map(|c| (db.user(c.user_id).unwrap().clone(), c.clone()))
                .collect();
            items.sort_by(|(ua, _), (ub, _)| {
                ub.created_at.cmp(&ua.created_at).then(ub.id.cmp(&ua.id))
            });
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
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
    ) -> AppResult<Option<(User, VirtualContact)>> {
        self.0.with(|db| {
            let Some(user) = db
                .user_mut(contact_id)
                .filter(|u| u.is_virtual && u.deleted_at.is_none())
            else {
                return Ok(None);
            };
            user.display_name = display_name;
            user.avatar_attachment_id = avatar_attachment_id;
            user.bio = bio;
            user.updated_at = now;
            let user_clone = user.clone();
            let Some(contact) = db
                .virtual_contacts
                .iter_mut()
                .find(|c| c.user_id == contact_id)
            else {
                return Ok(None);
            };
            contact.persona = persona;
            contact.tagline = tagline;
            contact.greeting = greeting;
            contact.group_reply_mode = group_reply_mode;
            contact.updated_at = now;
            Ok(Some((user_clone, contact.clone())))
        })
    }
    async fn soft_delete_virtual_contact(
        &self,
        contact_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool> {
        self.0.with(|db| {
            let Some(user) = db
                .user_mut(contact_id)
                .filter(|u| u.is_virtual && u.deleted_at.is_none())
            else {
                return Ok(false);
            };
            user.deleted_at = Some(now);
            user.updated_at = now;
            for t in db.triggers.iter_mut().filter(|t| {
                t.contact_id == contact_id
                    && matches!(t.status, VcTriggerStatus::Queued | VcTriggerStatus::Running)
            }) {
                t.status = VcTriggerStatus::Cancelled;
                t.error_code = Some("virtual_contact_deleted".into());
                t.updated_at = now;
            }
            for r in db.runs.iter_mut().filter(|r| {
                r.contact_id == contact_id
                    && matches!(r.status, VcRunStatus::Pending | VcRunStatus::Running)
            }) {
                r.status = VcRunStatus::Cancelled;
                r.error_code = Some("virtual_contact_deleted".into());
                r.finished_at = Some(now);
            }
            for s in db
                .sandbox_sessions
                .iter_mut()
                .filter(|s| s.contact_id == contact_id && s.status != SandboxSessionStatus::Removed)
            {
                s.status = SandboxSessionStatus::Removed;
                s.stop_reason = Some(SandboxStopReason::ContactDeleted);
                s.stopped_at = Some(now);
                s.updated_at = now;
            }
            Ok(true)
        })
    }
    async fn list_policies(&self, contact_id: Uuid) -> AppResult<Vec<VirtualContactPolicy>> {
        self.0.with(|db| {
            Ok(db
                .policies
                .iter()
                .filter(|p| p.contact_id == contact_id)
                .cloned()
                .collect())
        })
    }
    async fn upsert_policy(&self, policy: VirtualContactPolicy) -> AppResult<VirtualContactPolicy> {
        self.0.with(|db| {
            if let Some(existing) = db.policies.iter_mut().find(|p| {
                p.contact_id == policy.contact_id
                    && p.scope == policy.scope
                    && p.friend_user_id == policy.friend_user_id
            }) {
                existing.auto_reply = policy.auto_reply;
                existing.allow_tools = policy.allow_tools;
                existing.auto_accept_friends = policy.auto_accept_friends;
                existing.auto_distill = policy.auto_distill;
                existing.updated_by = policy.updated_by;
                existing.updated_at = policy.updated_at;
                return Ok(existing.clone());
            }
            db.policies.push(policy.clone());
            Ok(policy)
        })
    }
    async fn delete_friend_policy(
        &self,
        contact_id: Uuid,
        friend_user_id: Uuid,
    ) -> AppResult<bool> {
        self.0.with(|db| {
            let before = db.policies.len();
            db.policies.retain(|p| {
                !(p.contact_id == contact_id
                    && p.scope == PolicyScope::Friend
                    && p.friend_user_id == Some(friend_user_id))
            });
            Ok(db.policies.len() < before)
        })
    }
    async fn list_memories(
        &self,
        contact_id: Uuid,
        source: Option<MemorySource>,
        query: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Memory>, bool)> {
        self.0.with(|db| {
            let needle = query
                .map(|q| q.trim().to_ascii_lowercase())
                .filter(|q| !q.is_empty());
            let mut items: Vec<Memory> = db
                .memories
                .iter()
                .filter(|m| {
                    m.contact_id == contact_id
                        && source.map(|s| m.source == s).unwrap_or(true)
                        && needle
                            .as_deref()
                            .map(|q| m.content.to_ascii_lowercase().contains(q))
                            .unwrap_or(true)
                })
                .cloned()
                .collect();
            items.sort_by(|a, b| {
                b.importance
                    .cmp(&a.importance)
                    .then(b.created_at.cmp(&a.created_at))
                    .then(b.id.cmp(&a.id))
            });
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn find_memory_by_hash(
        &self,
        contact_id: Uuid,
        content_hash: &str,
    ) -> AppResult<Option<Memory>> {
        self.0.with(|db| {
            Ok(db
                .memories
                .iter()
                .find(|m| m.contact_id == contact_id && m.content_hash == content_hash)
                .cloned())
        })
    }
    async fn insert_memory(&self, memory: Memory) -> AppResult<Memory> {
        self.0.with(|db| {
            if db
                .memories
                .iter()
                .any(|m| m.contact_id == memory.contact_id && m.content_hash == memory.content_hash)
            {
                return Err(AppError::conflict("conflict", "memory already exists"));
            }
            db.memories.push(memory.clone());
            Ok(memory)
        })
    }
    async fn delete_memory(&self, contact_id: Uuid, memory_id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            let before = db.memories.len();
            db.memories
                .retain(|m| !(m.contact_id == contact_id && m.id == memory_id));
            Ok(db.memories.len() < before)
        })
    }
    async fn clear_memories(
        &self,
        contact_id: Uuid,
        source: Option<MemorySource>,
    ) -> AppResult<u64> {
        self.0.with(|db| {
            let before = db.memories.len();
            db.memories.retain(|m| {
                !(m.contact_id == contact_id && source.map(|s| m.source == s).unwrap_or(true))
            });
            Ok((before - db.memories.len()) as u64)
        })
    }
    async fn list_memories_for_context(
        &self,
        contact_id: Uuid,
        limit: i64,
    ) -> AppResult<Vec<Memory>> {
        self.0.with(|db| {
            let mut items: Vec<Memory> = db
                .memories
                .iter()
                .filter(|m| m.contact_id == contact_id)
                .cloned()
                .collect();
            items.sort_by(|a, b| {
                let a_ai = matches!(a.source, MemorySource::Ai);
                let b_ai = matches!(b.source, MemorySource::Ai);
                a_ai.cmp(&b_ai)
                    .then(b.importance.cmp(&a.importance))
                    .then(b.created_at.cmp(&a.created_at))
                    .then(b.id.cmp(&a.id))
            });
            let limit = limit.max(0) as usize;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok(items)
        })
    }
    async fn list_impersonation_memories(&self, contact_id: Uuid) -> AppResult<Vec<Memory>> {
        self.0.with(|db| {
            let mut items: Vec<Memory> = db
                .memories
                .iter()
                .filter(|m| m.contact_id == contact_id && m.source == MemorySource::Impersonation)
                .cloned()
                .collect();
            items.sort_by(|a, b| a.created_at.cmp(&b.created_at).then(a.id.cmp(&b.id)));
            Ok(items)
        })
    }
    async fn prune_memories(
        &self,
        contact_id: Uuid,
        source: MemorySource,
        keep: i64,
    ) -> AppResult<u64> {
        self.0.with(|db| {
            let mut matching: Vec<Memory> = db
                .memories
                .iter()
                .filter(|m| m.contact_id == contact_id && m.source == source)
                .cloned()
                .collect();
            matching.sort_by(|a, b| {
                b.updated_at
                    .cmp(&a.updated_at)
                    .then(b.created_at.cmp(&a.created_at))
                    .then(b.id.cmp(&a.id))
            });
            let keep = keep.max(1) as usize;
            if matching.len() <= keep {
                return Ok(0);
            }
            let remove_ids: std::collections::HashSet<Uuid> =
                matching.into_iter().skip(keep).map(|m| m.id).collect();
            let before = db.memories.len();
            db.memories.retain(|m| !remove_ids.contains(&m.id));
            Ok((before - db.memories.len()) as u64)
        })
    }
    async fn create_distillation(
        &self,
        distillation: PersonaDistillation,
    ) -> AppResult<PersonaDistillation> {
        self.0.with(|db| {
            db.distillations.push(distillation.clone());
            Ok(distillation)
        })
    }
    async fn find_distillation(
        &self,
        contact_id: Uuid,
        distillation_id: Uuid,
    ) -> AppResult<Option<PersonaDistillation>> {
        self.0.with(|db| {
            Ok(db
                .distillations
                .iter()
                .find(|d| d.contact_id == contact_id && d.id == distillation_id)
                .cloned())
        })
    }
    async fn list_distillations(
        &self,
        contact_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<PersonaDistillation>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<PersonaDistillation> = db
                .distillations
                .iter()
                .filter(|d| d.contact_id == contact_id)
                .cloned()
                .collect();
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn apply_distillation(
        &self,
        contact_id: Uuid,
        distillation_id: Uuid,
        applied_by: Uuid,
        new_distilled_persona: Option<String>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<PersonaDistillation>> {
        self.0.with(|db| {
            let Some(d) = db
                .distillations
                .iter_mut()
                .find(|d| d.contact_id == contact_id && d.id == distillation_id)
            else {
                return Ok(None);
            };
            d.applied_at = Some(now);
            d.applied_by = Some(applied_by);
            let clone = d.clone();
            if let Some(persona) = new_distilled_persona {
                if let Some(c) = db
                    .virtual_contacts
                    .iter_mut()
                    .find(|c| c.user_id == contact_id)
                {
                    c.distilled_persona = Some(persona);
                    c.updated_at = now;
                }
            }
            Ok(Some(clone))
        })
    }
    async fn has_running_distillation(&self, contact_id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            Ok(db.distillations.iter().any(|d| {
                d.contact_id == contact_id
                    && matches!(
                        d.status,
                        DistillationStatus::Pending | DistillationStatus::Running
                    )
            }))
        })
    }
    async fn claim_pending_distillations(
        &self,
        limit: i64,
        now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
    ) -> AppResult<Vec<PersonaDistillation>> {
        self.0.with(|db| {
            let mut indices: Vec<usize> = db
                .distillations
                .iter()
                .enumerate()
                .filter(|(_, d)| {
                    d.status == DistillationStatus::Pending
                        || (d.status == DistillationStatus::Running
                            && d.started_at.map(|t| t < stale_before).unwrap_or(true))
                })
                .map(|(i, _)| i)
                .collect();
            indices.sort_by_key(|i| (db.distillations[*i].created_at, db.distillations[*i].id));
            let limit = limit.max(0) as usize;
            if indices.len() > limit {
                let _ = indices.split_off(limit);
            }
            let mut claimed = Vec::new();
            for i in indices {
                let d = &mut db.distillations[i];
                d.status = DistillationStatus::Running;
                d.started_at = Some(now);
                claimed.push(d.clone());
            }
            Ok(claimed)
        })
    }
    async fn save_distillation(
        &self,
        distillation: PersonaDistillation,
    ) -> AppResult<Option<PersonaDistillation>> {
        self.0.with(|db| {
            let Some(existing) = db
                .distillations
                .iter_mut()
                .find(|d| d.id == distillation.id)
            else {
                return Ok(None);
            };
            *existing = distillation;
            Ok(Some(existing.clone()))
        })
    }
    async fn upsert_distill_job(&self, job: PersonaDistillJob) -> AppResult<PersonaDistillJob> {
        self.0.with(|db| {
            if let Some(existing) = db
                .distill_jobs
                .iter_mut()
                .find(|j| j.contact_id == job.contact_id)
            {
                *existing = job.clone();
            } else {
                db.distill_jobs.push(job.clone());
            }
            Ok(job)
        })
    }
    async fn claim_due_distill_jobs(
        &self,
        limit: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<PersonaDistillJob>> {
        self.0.with(|db| {
            let mut indices: Vec<usize> = db
                .distill_jobs
                .iter()
                .enumerate()
                .filter(|(_, j)| j.due_at <= now)
                .map(|(i, _)| i)
                .collect();
            indices.sort_by_key(|i| (db.distill_jobs[*i].due_at, db.distill_jobs[*i].contact_id));
            let limit = limit.max(0) as usize;
            if indices.len() > limit {
                let _ = indices.split_off(limit);
            }
            let mut claimed = Vec::new();
            let mut removed = Vec::new();
            for i in indices {
                removed.push(db.distill_jobs[i].contact_id);
                claimed.push(db.distill_jobs[i].clone());
            }
            db.distill_jobs.retain(|j| !removed.contains(&j.contact_id));
            Ok(claimed)
        })
    }
    async fn delete_distill_job(&self, contact_id: Uuid) -> AppResult<bool> {
        self.0.with(|db| {
            let before = db.distill_jobs.len();
            db.distill_jobs.retain(|j| j.contact_id != contact_id);
            Ok(db.distill_jobs.len() < before)
        })
    }
    async fn insert_trigger(&self, trigger: VcTrigger) -> AppResult<VcTrigger> {
        self.0.with(|db| {
            if let Some(existing) = db.triggers.iter().find(|t| {
                t.trigger_message_id == trigger.trigger_message_id
                    && t.contact_id == trigger.contact_id
            }) {
                return Ok(existing.clone());
            }
            db.triggers.push(trigger.clone());
            Ok(trigger)
        })
    }
    async fn claim_triggers(
        &self,
        limit: i64,
        now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
        max_attempts: i32,
    ) -> AppResult<Vec<VcTrigger>> {
        self.0.with(|db| {
            // Lock-timeout reclaims (and any queued trigger) beyond max_attempts
            // are terminated as failed instead of looping forever.
            for t in db.triggers.iter_mut() {
                let stale = t.status == VcTriggerStatus::Running && t.updated_at < stale_before;
                let due = t.status == VcTriggerStatus::Queued && t.available_at <= now;
                if (stale || due) && i32::from(t.attempt) >= max_attempts {
                    t.status = VcTriggerStatus::Failed;
                    t.skip_reason = Some("max_attempts_exceeded".to_string());
                    t.error_code = Some("max_attempts_exceeded".to_string());
                    t.updated_at = now;
                }
            }
            let mut indices: Vec<usize> = db
                .triggers
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    i32::from(t.attempt) < max_attempts
                        && ((t.status == VcTriggerStatus::Queued && t.available_at <= now)
                            || (t.status == VcTriggerStatus::Running
                                && t.updated_at < stale_before))
                })
                .map(|(i, _)| i)
                .collect();
            indices.sort_by_key(|i| {
                (
                    db.triggers[*i].available_at,
                    db.triggers[*i].created_at,
                    db.triggers[*i].id,
                )
            });
            let limit = limit.max(0) as usize;
            if indices.len() > limit {
                let _ = indices.split_off(limit);
            }
            let mut claimed = Vec::new();
            for i in indices {
                let t = &mut db.triggers[i];
                t.status = VcTriggerStatus::Running;
                t.attempt += 1;
                t.updated_at = now;
                claimed.push(t.clone());
            }
            Ok(claimed)
        })
    }
    async fn update_trigger(
        &self,
        id: Uuid,
        status: VcTriggerStatus,
        skip_reason: Option<String>,
        run_id: Option<Uuid>,
        error_code: Option<String>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<VcTrigger>> {
        self.0.with(|db| {
            let Some(t) = db.triggers.iter_mut().find(|t| t.id == id) else {
                return Ok(None);
            };
            t.status = status;
            t.skip_reason = skip_reason;
            if run_id.is_some() {
                t.run_id = run_id;
            }
            t.error_code = error_code;
            t.updated_at = now;
            Ok(Some(t.clone()))
        })
    }
    async fn requeue_trigger(
        &self,
        id: Uuid,
        error_code: &str,
        available_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<VcTrigger>> {
        self.0.with(|db| {
            let Some(t) = db.triggers.iter_mut().find(|t| t.id == id) else {
                return Ok(None);
            };
            t.status = VcTriggerStatus::Queued;
            t.error_code = Some(error_code.to_string());
            t.available_at = available_at;
            t.updated_at = now;
            Ok(Some(t.clone()))
        })
    }
    async fn claim_pending_for_conversation(
        &self,
        contact_id: Uuid,
        conversation_id: Uuid,
        limit: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<VcTrigger>> {
        self.0.with(|db| {
            let mut indices: Vec<usize> = db
                .triggers
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.contact_id == contact_id
                        && t.conversation_id == conversation_id
                        && t.status == VcTriggerStatus::Queued
                        && t.available_at <= now
                })
                .map(|(i, _)| i)
                .collect();
            indices.sort_by_key(|i| (db.triggers[*i].created_at, db.triggers[*i].id));
            let limit = limit.max(0) as usize;
            if indices.len() > limit {
                let _ = indices.split_off(limit);
            }
            let mut claimed = Vec::new();
            for i in indices {
                let t = &mut db.triggers[i];
                t.status = VcTriggerStatus::Running;
                t.attempt += 1;
                t.updated_at = now;
                claimed.push(t.clone());
            }
            Ok(claimed)
        })
    }
    async fn list_triggers_for_contact(
        &self,
        contact_id: Uuid,
        limit: i64,
    ) -> AppResult<Vec<VcTrigger>> {
        self.0.with(|db| {
            let mut items: Vec<VcTrigger> = db
                .triggers
                .iter()
                .filter(|t| t.contact_id == contact_id)
                .cloned()
                .collect();
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
            let limit = limit.max(0) as usize;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok(items)
        })
    }
    async fn create_run(&self, run: VcRun) -> AppResult<VcRun> {
        self.0.with(|db| {
            if run.status == VcRunStatus::Running
                && db
                    .runs
                    .iter()
                    .any(|r| r.contact_id == run.contact_id && r.status == VcRunStatus::Running)
            {
                return Err(AppError::conflict(
                    "run_not_finished",
                    "contact already has a running run",
                ));
            }
            db.runs.push(run.clone());
            Ok(run)
        })
    }
    async fn save_run(&self, run: VcRun) -> AppResult<Option<VcRun>> {
        self.0.with(|db| {
            let Some(existing) = db.runs.iter_mut().find(|r| r.id == run.id) else {
                return Ok(None);
            };
            *existing = run;
            Ok(Some(existing.clone()))
        })
    }
    async fn find_run(&self, contact_id: Uuid, run_id: Uuid) -> AppResult<Option<VcRun>> {
        self.0.with(|db| {
            Ok(db
                .runs
                .iter()
                .find(|r| r.contact_id == contact_id && r.id == run_id)
                .cloned())
        })
    }
    async fn list_runs(
        &self,
        contact_id: Uuid,
        status: Option<VcRunStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<VcRun>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<VcRun> = db
                .runs
                .iter()
                .filter(|r| {
                    r.contact_id == contact_id && status.map(|s| r.status == s).unwrap_or(true)
                })
                .cloned()
                .collect();
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn append_run_event(
        &self,
        run_id: Uuid,
        kind: VcRunEventKind,
        payload: serde_json::Value,
        now: DateTime<Utc>,
    ) -> AppResult<VcRunEvent> {
        self.0.with(|db| {
            let seq = db
                .run_events
                .iter()
                .filter(|e| e.run_id == run_id)
                .map(|e| e.seq)
                .max()
                .unwrap_or(0)
                + 1;
            let event = VcRunEvent {
                run_id,
                seq,
                kind,
                payload,
                created_at: now,
            };
            db.run_events.push(event.clone());
            Ok(event)
        })
    }
    async fn list_run_events(
        &self,
        run_id: Uuid,
        after_seq: i64,
        kinds: Option<&[VcRunEventKind]>,
        limit: i64,
    ) -> AppResult<Vec<VcRunEvent>> {
        self.0.with(|db| {
            let mut items: Vec<VcRunEvent> = db
                .run_events
                .iter()
                .filter(|e| {
                    e.run_id == run_id
                        && i64::from(e.seq) > after_seq
                        && kinds.map(|k| k.contains(&e.kind)).unwrap_or(true)
                })
                .cloned()
                .collect();
            items.sort_by_key(|e| e.seq);
            let limit = limit.max(0) as usize;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok(items)
        })
    }
    async fn latest_sandbox_session(&self, contact_id: Uuid) -> AppResult<Option<SandboxSession>> {
        self.0.with(|db| {
            let mut items: Vec<SandboxSession> = db
                .sandbox_sessions
                .iter()
                .filter(|s| s.contact_id == contact_id)
                .cloned()
                .collect();
            items.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(b.id.cmp(&a.id)));
            Ok(items.into_iter().next())
        })
    }
    async fn find_sandbox_session(
        &self,
        contact_id: Uuid,
        session_id: Uuid,
    ) -> AppResult<Option<SandboxSession>> {
        self.0.with(|db| {
            Ok(db
                .sandbox_sessions
                .iter()
                .find(|s| s.contact_id == contact_id && s.id == session_id)
                .cloned())
        })
    }
    async fn list_active_sandbox_sessions(&self) -> AppResult<Vec<SandboxSession>> {
        self.0.with(|db| {
            Ok(db
                .sandbox_sessions
                .iter()
                .filter(|s| {
                    matches!(
                        s.status,
                        SandboxSessionStatus::Starting | SandboxSessionStatus::Running
                    )
                })
                .cloned()
                .collect())
        })
    }
    async fn create_sandbox_session(&self, session: SandboxSession) -> AppResult<SandboxSession> {
        self.0.with(|db| {
            db.sandbox_sessions.push(session.clone());
            Ok(session)
        })
    }
    async fn save_sandbox_session(
        &self,
        session: SandboxSession,
    ) -> AppResult<Option<SandboxSession>> {
        self.0.with(|db| {
            let Some(existing) = db.sandbox_sessions.iter_mut().find(|s| s.id == session.id) else {
                return Ok(None);
            };
            *existing = session;
            Ok(Some(existing.clone()))
        })
    }
    async fn append_sandbox_log(&self, log: NewSandboxLog) -> AppResult<SandboxLog> {
        self.0.with(|db| {
            db.next_sandbox_log_id += 1;
            let row = SandboxLog {
                id: db.next_sandbox_log_id,
                contact_id: log.contact_id,
                session_id: log.session_id,
                run_id: log.run_id,
                stream: log.stream,
                content: log.content,
                exit_code: log.exit_code,
                exec_id: log.exec_id,
                created_at: log.created_at,
            };
            db.sandbox_logs.push(row.clone());
            Ok(row)
        })
    }
    async fn list_sandbox_logs(
        &self,
        contact_id: Uuid,
        session_id: Option<Uuid>,
        stream: Option<SandboxLogStream>,
        after_id: i64,
        limit: i64,
    ) -> AppResult<Vec<SandboxLog>> {
        self.0.with(|db| {
            let mut items: Vec<SandboxLog> = db
                .sandbox_logs
                .iter()
                .filter(|l| {
                    l.contact_id == contact_id
                        && l.id > after_id
                        && session_id.map(|s| l.session_id == Some(s)).unwrap_or(true)
                        && stream.map(|s| l.stream == s).unwrap_or(true)
                })
                .cloned()
                .collect();
            items.sort_by_key(|l| l.id);
            let limit = limit.max(0) as usize;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok(items)
        })
    }
    async fn append_audit_log(&self, log: NewAuditLog) -> AppResult<()> {
        self.0.with(|db| {
            db.audit_logs.push(log);
            Ok(())
        })
    }
}

#[async_trait]
impl SyncRepo for MemorySyncRepo {
    async fn append_events(
        &self,
        events: &[NewSyncEvent],
        now: DateTime<Utc>,
    ) -> AppResult<Vec<SyncEvent>> {
        self.0.with(|db| {
            let mut created = Vec::new();
            for event in events {
                created.extend(db.push_sync(event, now));
            }
            Ok(created)
        })
    }
    async fn list_events(
        &self,
        user_id: Uuid,
        after_id: i64,
        limit: i64,
    ) -> AppResult<(Vec<SyncEvent>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<SyncEvent> = db
                .sync_events
                .iter()
                .filter(|e| e.user_id == user_id && e.id > after_id)
                .cloned()
                .collect();
            items.sort_by_key(|e| e.id);
            let limit = limit.max(0) as usize;
            let has_more = items.len() > limit;
            if items.len() > limit {
                let _ = items.split_off(limit);
            }
            Ok((items, has_more))
        })
    }
    async fn max_event_id(&self, user_id: Uuid) -> AppResult<i64> {
        self.0.with(|db| {
            Ok(db
                .sync_events
                .iter()
                .filter(|e| e.user_id == user_id)
                .map(|e| e.id)
                .max()
                .unwrap_or(0))
        })
    }
    async fn min_event_id(&self, user_id: Uuid) -> AppResult<Option<i64>> {
        self.0.with(|db| {
            Ok(db
                .sync_events
                .iter()
                .filter(|e| e.user_id == user_id)
                .map(|e| e.id)
                .min())
        })
    }
}

#[async_trait]
impl GroupRepo for MemoryGroupRepo {
    async fn create_group_bundle(&self, bundle: GroupBundle) -> AppResult<Group> {
        self.0.with(|db| {
            db.groups.push(bundle.group.clone());
            db.conversations.push(bundle.conversation.clone());
            for m in bundle.members {
                db.conversation_members.push(new_conversation_member(
                    bundle.conversation.id,
                    m.user_id,
                    m.role,
                    m.joined_at,
                ));
                db.group_members.push(m);
            }
            db.messages.push(bundle.system_message.clone());
            db.push_sync_many(&bundle.sync_events, bundle.group.created_at);
            Ok(bundle.group)
        })
    }
    async fn find_group(&self, id: Uuid) -> AppResult<Option<Group>> {
        self.0
            .with(|db| Ok(db.groups.iter().find(|g| g.id == id).cloned()))
    }
    async fn find_group_by_no(&self, group_no: &str) -> AppResult<Option<Group>> {
        let target = group_no.trim();
        self.0
            .with(|db| Ok(db.groups.iter().find(|g| g.group_no == target).cloned()))
    }
    async fn search_groups(
        &self,
        query: &str,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Group>, bool)> {
        let q = query.trim().to_lowercase();
        self.0.with(|db| {
            let mut items: Vec<Group> = db
                .groups
                .iter()
                .filter(|g| {
                    g.deleted_at.is_none()
                        && g.searchable
                        && (g.group_no == q || g.name.to_lowercase().contains(&q))
                })
                .cloned()
                .collect();
            items.sort_by(|a, b| {
                b.member_count
                    .cmp(&a.member_count)
                    .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                    .then(a.id.cmp(&b.id))
            });
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn update_group(&self, group: Group) -> AppResult<Option<Group>> {
        self.0.with(|db| {
            let Some(existing) = db.groups.iter_mut().find(|g| g.id == group.id) else {
                return Ok(None);
            };
            *existing = group;
            Ok(Some(existing.clone()))
        })
    }
    async fn soft_delete_group(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Group>> {
        self.0.with(|db| {
            let Some(g) = db
                .groups
                .iter_mut()
                .find(|g| g.id == id && g.deleted_at.is_none())
            else {
                return Ok(None);
            };
            g.deleted_at = Some(now);
            g.updated_at = now;
            Ok(Some(g.clone()))
        })
    }
    async fn list_user_groups(
        &self,
        user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(Group, GroupMember)>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<(Group, GroupMember)> = db
                .group_members
                .iter()
                .filter(|m| m.user_id == user_id && m.left_at.is_none())
                .filter_map(|m| {
                    db.groups
                        .iter()
                        .find(|g| g.id == m.group_id && g.deleted_at.is_none())
                        .map(|g| (g.clone(), m.clone()))
                })
                .collect();
            items.sort_by(|(ga, _), (gb, _)| {
                gb.updated_at.cmp(&ga.updated_at).then(ga.id.cmp(&gb.id))
            });
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn find_member(&self, group_id: Uuid, user_id: Uuid) -> AppResult<Option<GroupMember>> {
        self.0.with(|db| {
            Ok(db
                .group_members
                .iter()
                .find(|m| m.group_id == group_id && m.user_id == user_id)
                .cloned())
        })
    }
    async fn list_members(
        &self,
        group_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(GroupMember, User)>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<(GroupMember, User)> = db
                .group_members
                .iter()
                .filter(|m| m.group_id == group_id)
                .filter_map(|m| db.user(m.user_id).map(|u| (m.clone(), u.clone())))
                .collect();
            items.sort_by(|(ma, ua), (mb, ub)| {
                ma.left_at
                    .is_some()
                    .cmp(&mb.left_at.is_some())
                    .then(ma.role.rank().cmp(&mb.role.rank()))
                    .then(ma.joined_at.cmp(&mb.joined_at))
                    .then(ua.id.cmp(&ub.id))
            });
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn count_active_members(&self, group_id: Uuid) -> AppResult<i64> {
        self.0.with(|db| {
            Ok(db
                .group_members
                .iter()
                .filter(|m| m.group_id == group_id && m.left_at.is_none())
                .count() as i64)
        })
    }
    async fn count_active_virtual_members(&self, group_id: Uuid) -> AppResult<i64> {
        self.0.with(|db| {
            Ok(db
                .group_members
                .iter()
                .filter(|m| {
                    m.group_id == group_id
                        && m.left_at.is_none()
                        && db.user(m.user_id).map(|u| u.is_virtual).unwrap_or(false)
                })
                .count() as i64)
        })
    }
    async fn add_member(&self, member: GroupMember) -> AppResult<GroupMember> {
        self.0.with(|db| {
            if let Some(existing) = db
                .group_members
                .iter_mut()
                .find(|m| m.group_id == member.group_id && m.user_id == member.user_id)
            {
                if existing.left_at.is_none() {
                    return Err(AppError::conflict("already_member", "用户已在群内"));
                }
                *existing = member.clone();
                return Ok(member);
            }
            db.group_members.push(member.clone());
            Ok(member)
        })
    }
    async fn update_group_member(&self, member: GroupMember) -> AppResult<Option<GroupMember>> {
        self.0.with(|db| {
            let conv_id = db
                .conversations
                .iter()
                .find(|c| c.group_id == Some(member.group_id))
                .map(|c| c.id);
            let Some(existing) = db.group_members.iter_mut().find(|m| {
                m.group_id == member.group_id && m.user_id == member.user_id && m.left_at.is_none()
            }) else {
                return Ok(None);
            };
            *existing = member;
            let updated = existing.clone();
            if let Some(cid) = conv_id {
                if let Some(cm) = db.conversation_members.iter_mut().find(|cm| {
                    cm.conversation_id == cid
                        && cm.user_id == updated.user_id
                        && cm.left_at.is_none()
                }) {
                    cm.role = updated.role;
                    cm.updated_at = updated.updated_at;
                }
            }
            Ok(Some(updated))
        })
    }
    async fn transfer_group_owner(
        &self,
        group_id: Uuid,
        new_owner_id: Uuid,
        previous_owner_id: Uuid,
        previous_owner_role: GroupRole,
        now: DateTime<Utc>,
    ) -> AppResult<Option<GroupMember>> {
        self.0.with(|db| {
            let eligible = db.groups.iter().any(|g| {
                g.id == group_id && g.deleted_at.is_none() && g.owner_id == previous_owner_id
            });
            if !eligible {
                return Ok(None);
            }
            let prev_active = db.group_members.iter().any(|m| {
                m.group_id == group_id
                    && m.user_id == previous_owner_id
                    && m.left_at.is_none()
                    && m.role == GroupRole::Owner
            });
            let target_active = db.group_members.iter().any(|m| {
                m.group_id == group_id && m.user_id == new_owner_id && m.left_at.is_none()
            });
            if !prev_active || !target_active {
                return Ok(None);
            }
            if let Some(g) = db.groups.iter_mut().find(|g| g.id == group_id) {
                g.owner_id = new_owner_id;
                g.updated_at = now;
            }
            for m in db
                .group_members
                .iter_mut()
                .filter(|m| m.group_id == group_id)
            {
                if m.user_id == previous_owner_id && m.left_at.is_none() {
                    m.role = previous_owner_role;
                    m.updated_at = now;
                } else if m.user_id == new_owner_id && m.left_at.is_none() {
                    m.role = GroupRole::Owner;
                    m.updated_at = now;
                }
            }
            let conv_id = db
                .conversations
                .iter()
                .find(|c| c.group_id == Some(group_id))
                .map(|c| c.id);
            if let Some(cid) = conv_id {
                for cm in db
                    .conversation_members
                    .iter_mut()
                    .filter(|cm| cm.conversation_id == cid && cm.left_at.is_none())
                {
                    if cm.user_id == previous_owner_id {
                        cm.role = previous_owner_role;
                        cm.updated_at = now;
                    } else if cm.user_id == new_owner_id {
                        cm.role = GroupRole::Owner;
                        cm.updated_at = now;
                    }
                }
            }
            Ok(db
                .group_members
                .iter()
                .find(|m| m.group_id == group_id && m.user_id == new_owner_id)
                .cloned())
        })
    }
    async fn leave_group_member(
        &self,
        group_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<GroupMember>> {
        self.0.with(|db| {
            let Some(m) = db
                .group_members
                .iter_mut()
                .find(|m| m.group_id == group_id && m.user_id == user_id && m.left_at.is_none())
            else {
                return Ok(None);
            };
            m.left_at = Some(now);
            m.updated_at = now;
            Ok(Some(m.clone()))
        })
    }
    async fn leave_all_group_members(
        &self,
        group_id: Uuid,
        conversation_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        self.0.with(|db| {
            let mut count = 0u64;
            for m in db
                .group_members
                .iter_mut()
                .filter(|m| m.group_id == group_id && m.left_at.is_none())
            {
                m.left_at = Some(now);
                m.updated_at = now;
                count += 1;
            }
            for cm in db
                .conversation_members
                .iter_mut()
                .filter(|cm| cm.conversation_id == conversation_id && cm.left_at.is_none())
            {
                cm.left_at = Some(now);
                cm.updated_at = now;
            }
            Ok(count)
        })
    }
    async fn sync_member_count(&self, group_id: Uuid) -> AppResult<i32> {
        self.0.with(|db| {
            let count = db
                .group_members
                .iter()
                .filter(|m| m.group_id == group_id && m.left_at.is_none())
                .count() as i32;
            if let Some(g) = db.groups.iter_mut().find(|g| g.id == group_id) {
                g.member_count = count;
            }
            Ok(count)
        })
    }
    async fn add_conversation_member(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        self.0.with(|db| {
            if let Some(existing) = db
                .conversation_members
                .iter_mut()
                .find(|m| m.conversation_id == conversation_id && m.user_id == user_id)
            {
                existing.role = GroupRole::Member;
                existing.left_at = None;
                existing.joined_at = now;
                existing.updated_at = now;
                return Ok(());
            }
            db.conversation_members.push(new_conversation_member(
                conversation_id,
                user_id,
                GroupRole::Member,
                now,
            ));
            Ok(())
        })
    }
    async fn set_conversation_member_left(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        self.0.with(|db| {
            if let Some(m) = db.conversation_members.iter_mut().find(|m| {
                m.conversation_id == conversation_id && m.user_id == user_id && m.left_at.is_none()
            }) {
                m.left_at = Some(now);
                m.updated_at = now;
            }
            Ok(())
        })
    }

    async fn publish_announcement(
        &self,
        group_id: Uuid,
        published_by: Option<Uuid>,
        content: String,
        now: DateTime<Utc>,
    ) -> AppResult<GroupAnnouncement> {
        self.0.with(|db| {
            let version = db
                .group_announcements
                .iter()
                .filter(|a| a.group_id == group_id)
                .map(|a| a.version)
                .max()
                .unwrap_or(0)
                + 1;
            let announcement = GroupAnnouncement {
                id: Uuid::new_v4(),
                group_id,
                version,
                content,
                published_by,
                created_at: now,
            };
            if let Some(uid) = published_by {
                db.group_announcement_acks.push((announcement.id, uid, now));
            }
            db.group_announcements.push(announcement.clone());
            Ok(announcement)
        })
    }
    async fn find_announcement(
        &self,
        group_id: Uuid,
        announcement_id: Uuid,
    ) -> AppResult<Option<GroupAnnouncement>> {
        self.0.with(|db| {
            Ok(db
                .group_announcements
                .iter()
                .find(|a| a.group_id == group_id && a.id == announcement_id)
                .cloned())
        })
    }
    async fn latest_announcement(&self, group_id: Uuid) -> AppResult<Option<GroupAnnouncement>> {
        self.0.with(|db| {
            Ok(db
                .group_announcements
                .iter()
                .filter(|a| a.group_id == group_id)
                .max_by_key(|a| a.version)
                .cloned())
        })
    }
    async fn list_announcements(
        &self,
        group_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<GroupAnnouncement>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<GroupAnnouncement> = db
                .group_announcements
                .iter()
                .filter(|a| a.group_id == group_id)
                .cloned()
                .collect();
            items.sort_by(|a, b| b.version.cmp(&a.version).then(b.id.cmp(&a.id)));
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn ack_announcement(
        &self,
        announcement_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<DateTime<Utc>> {
        self.0.with(|db| {
            if let Some((_, _, at)) = db
                .group_announcement_acks
                .iter()
                .find(|(aid, uid, _)| *aid == announcement_id && *uid == user_id)
            {
                return Ok(*at);
            }
            db.group_announcement_acks
                .push((announcement_id, user_id, now));
            Ok(now)
        })
    }
    async fn find_announcement_ack(
        &self,
        announcement_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<DateTime<Utc>>> {
        self.0.with(|db| {
            Ok(db
                .group_announcement_acks
                .iter()
                .find(|(aid, uid, _)| *aid == announcement_id && *uid == user_id)
                .map(|(_, _, at)| *at))
        })
    }
    async fn count_announcement_acks(&self, announcement_id: Uuid) -> AppResult<i64> {
        self.0.with(|db| {
            Ok(db
                .group_announcement_acks
                .iter()
                .filter(|(aid, _, _)| *aid == announcement_id)
                .count() as i64)
        })
    }
    async fn list_announcement_ack_status(
        &self,
        group_id: Uuid,
        announcement_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(User, Option<DateTime<Utc>>)>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<(User, Option<DateTime<Utc>>)> = db
                .group_members
                .iter()
                .filter(|m| m.group_id == group_id && m.left_at.is_none())
                .filter_map(|m| {
                    let user = db.user(m.user_id)?.clone();
                    let acked = db
                        .group_announcement_acks
                        .iter()
                        .find(|(aid, uid, _)| *aid == announcement_id && *uid == m.user_id)
                        .map(|(_, _, at)| *at);
                    Some((user, acked))
                })
                .collect();
            items.sort_by(|(ua, acka), (ub, ackb)| {
                acka.is_some().cmp(&ackb.is_some()).then(ua.id.cmp(&ub.id))
            });
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }

    async fn create_join_request(&self, req: GroupJoinRequest) -> AppResult<GroupJoinRequest> {
        self.0.with(|db| {
            if db.group_join_requests.iter().any(|r| {
                r.group_id == req.group_id
                    && r.user_id == req.user_id
                    && r.status == GroupJoinRequestStatus::Pending
            }) {
                return Err(AppError::conflict(
                    "join_request_pending",
                    "已有待审批的加群申请",
                ));
            }
            db.group_join_requests.push(req.clone());
            Ok(req)
        })
    }
    async fn find_join_request(&self, id: Uuid) -> AppResult<Option<GroupJoinRequest>> {
        self.0
            .with(|db| Ok(db.group_join_requests.iter().find(|r| r.id == id).cloned()))
    }
    async fn find_pending_join_request(
        &self,
        group_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<GroupJoinRequest>> {
        self.0.with(|db| {
            Ok(db
                .group_join_requests
                .iter()
                .find(|r| {
                    r.group_id == group_id
                        && r.user_id == user_id
                        && r.status == GroupJoinRequestStatus::Pending
                })
                .cloned())
        })
    }
    async fn list_join_requests(
        &self,
        group_id: Uuid,
        status: Option<GroupJoinRequestStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<GroupJoinRequest>, bool)> {
        self.0.with(|db| {
            let mut items: Vec<GroupJoinRequest> = db
                .group_join_requests
                .iter()
                .filter(|r| r.group_id == group_id && status.map(|s| r.status == s).unwrap_or(true))
                .cloned()
                .collect();
            items.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.id.cmp(&a.id)));
            let start = (offset.max(0) as usize).min(items.len());
            let limit = limit.max(0) as usize;
            let has_more = items.len() > start + limit;
            Ok((
                items.into_iter().skip(start).take(limit).collect(),
                has_more,
            ))
        })
    }
    async fn update_join_request(
        &self,
        req: GroupJoinRequest,
    ) -> AppResult<Option<GroupJoinRequest>> {
        self.0.with(|db| {
            let Some(existing) = db.group_join_requests.iter_mut().find(|r| r.id == req.id) else {
                return Ok(None);
            };
            *existing = req;
            Ok(Some(existing.clone()))
        })
    }
}

#[async_trait]
impl EmailCodeRepo for MemoryEmailCodeRepo {
    async fn create_code(&self, code: EmailCode) -> AppResult<EmailCode> {
        self.0.with(|db| {
            db.email_codes.push(code.clone());
            Ok(code)
        })
    }

    async fn find_latest_code(
        &self,
        email: &str,
        purpose: EmailCodePurpose,
    ) -> AppResult<Option<EmailCode>> {
        self.0.with(|db| {
            Ok(db
                .email_codes
                .iter()
                .filter(|c| c.email == email && c.purpose == purpose)
                .max_by_key(|c| (c.created_at, c.id))
                .cloned())
        })
    }

    async fn latest_code_for_email(&self, email: &str) -> AppResult<Option<EmailCode>> {
        self.0.with(|db| {
            Ok(db
                .email_codes
                .iter()
                .filter(|c| c.email == email)
                .max_by_key(|c| (c.created_at, c.id))
                .cloned())
        })
    }

    async fn list_codes_since(
        &self,
        email: &str,
        since: DateTime<Utc>,
    ) -> AppResult<Vec<EmailCode>> {
        self.0.with(|db| {
            let mut rows: Vec<EmailCode> = db
                .email_codes
                .iter()
                .filter(|c| c.email == email && c.created_at >= since)
                .cloned()
                .collect();
            rows.sort_by_key(|c| (c.created_at, c.id));
            Ok(rows)
        })
    }

    async fn count_codes_for_ip_since(&self, ip: &str, since: DateTime<Utc>) -> AppResult<i64> {
        self.0.with(|db| {
            Ok(db
                .email_codes
                .iter()
                .filter(|c| c.ip.as_deref() == Some(ip) && c.created_at >= since)
                .count() as i64)
        })
    }

    async fn increment_code_attempts(&self, id: Uuid) -> AppResult<Option<EmailCode>> {
        self.0.with(|db| {
            let Some(code) = db.email_codes.iter_mut().find(|c| c.id == id) else {
                return Ok(None);
            };
            code.attempts += 1;
            Ok(Some(code.clone()))
        })
    }

    async fn consume_code(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<bool> {
        self.0.with(|db| {
            let Some(code) = db.email_codes.iter_mut().find(|c| c.id == id) else {
                return Ok(false);
            };
            if code.consumed_at.is_some() {
                return Ok(false);
            }
            code.consumed_at = Some(now);
            Ok(true)
        })
    }
}

#[cfg(test)]
mod media_security_unit_tests {
    use super::*;
    use crate::models::attachment::{AttachmentPurpose, AttachmentStatus};
    use crate::models::message::{MessageContentType, MessageSource};
    use serde_json::json;

    fn sample_attachment(id: Uuid, uploader: Uuid, status: AttachmentStatus) -> Attachment {
        let now = Utc::now();
        Attachment {
            id,
            uploader_id: uploader,
            purpose: AttachmentPurpose::ChatImage,
            bucket: "bucket".into(),
            object_key: format!("u/{uploader}/chat_image/{id}/x.png"),
            original_filename: "x.png".into(),
            mime_type: "image/png".into(),
            size_bytes: 16,
            width: None,
            height: None,
            sha256: None,
            status,
            created_at: now,
            completed_at: None,
            deleted_at: None,
        }
    }

    fn sample_message(id: Uuid, conversation_id: Uuid, sender_id: Uuid) -> Message {
        let now = Utc::now();
        Message {
            id,
            conversation_id,
            group_id: None,
            seq: 1,
            client_msg_id: Uuid::new_v4(),
            sender_id: Some(sender_id),
            source: MessageSource::User,
            actor_id: None,
            content_type: MessageContentType::Image,
            content: None,
            reply_to_message_id: None,
            mention_user_ids: vec![],
            mention_all: false,
            meta: json!({}),
            edited_at: None,
            deleted_at: None,
            delete_kind: None,
            deleted_by: None,
            created_at: now,
        }
    }

    #[tokio::test]
    async fn legacy_tombstoned_message_revokes_attachment_on_demand() {
        let store = MemoryStore::new();
        let uploader = Uuid::new_v4();
        let conversation_id = Uuid::new_v4();
        let att_id = Uuid::new_v4();
        let msg_id = Uuid::new_v4();
        let now = Utc::now();

        // Simulate a legacy row: message already tombstoned, link kept, but the
        // attachment row itself was never flipped to `deleted`.
        store.with(|db| {
            db.attachments
                .push(sample_attachment(att_id, uploader, AttachmentStatus::Ready));
            let mut msg = sample_message(msg_id, conversation_id, uploader);
            msg.deleted_at = Some(now - chrono::Duration::hours(2));
            msg.delete_kind = Some("recall".into());
            db.messages.push(msg);
            db.message_attachments.push((msg_id, att_id, 0));
        });

        let repo = MemoryAttachmentRepo(store.clone());
        assert!(repo.is_revoked_by_message(att_id).await.unwrap());
        assert!(
            !repo.is_visible_to_user(att_id, uploader).await.unwrap(),
            "revoked attachment must be hidden even from its uploader"
        );
        // A tombstoned-only link has no live message: GC may reclaim it.
        let cutoff = now + chrono::Duration::seconds(1);
        let orphans = repo
            .list_unlinked_ready_message_attachments(cutoff, 10)
            .await
            .unwrap();
        assert_eq!(orphans.len(), 1);
        assert_eq!(orphans[0].id, att_id);

        // If the message is still live (non-deleted), the same attachment is
        // visible to the uploader and protected from orphan GC.
        store.with(|db| {
            db.messages[0].deleted_at = None;
        });
        assert!(!repo.is_revoked_by_message(att_id).await.unwrap());
        assert!(repo.is_visible_to_user(att_id, uploader).await.unwrap());
        let orphans = repo
            .list_unlinked_ready_message_attachments(cutoff, 10)
            .await
            .unwrap();
        assert!(orphans.is_empty());

        // Expired pending uploads are listed for cleanup; ready ones are not.
        let pending_id = Uuid::new_v4();
        store.with(|db| {
            let mut pending = sample_attachment(pending_id, uploader, AttachmentStatus::Pending);
            pending.created_at = now - chrono::Duration::hours(25);
            db.attachments.push(pending);
        });
        let expired = repo
            .list_expired_pending(now - chrono::Duration::hours(24), 10)
            .await
            .unwrap();
        assert_eq!(expired.len(), 1);
        assert_eq!(expired[0].id, pending_id);
    }
}
