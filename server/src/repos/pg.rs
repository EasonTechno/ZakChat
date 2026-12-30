//! PostgreSQL repositories (sqlx runtime queries, aligned with docs/data-model.md).

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use sqlx::{FromRow, PgPool, Postgres, Transaction};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::ai::UserAiSetting;
use crate::models::attachment::{Attachment, CompleteAttachmentParams};
use crate::models::conversation::{Conversation, ConversationMember};
use crate::models::email_code::{EmailCode, EmailCodePurpose};
use crate::models::friend::{Friendship, FriendshipStatus};
use crate::models::group::{
    Group, GroupAnnouncement, GroupJoinRequest, GroupJoinRequestStatus, GroupMember, GroupRole,
};
use crate::models::message::Message;
use crate::models::moment::{Moment, MomentComment, MomentMedia};
use crate::models::sync::{NewSyncEvent, SyncEvent};
use crate::models::user::{Device, Session, User};
use crate::models::virtual_contact::*;
use crate::repos::traits::*;
use crate::repos::{GroupRepo, Repos};
use crate::validation::canonical_pair;

const U_COLS: &str = "id, zak_id, username, email, password_hash, display_name, avatar_attachment_id, avatar_url, bio, is_virtual, owner_id, is_elite, token_version, last_active_at, created_at, updated_at, deleted_at";
const DEV_COLS: &str = "user_id, device_id, platform, name, app_version, im_user_id, push_provider, push_token, push_enabled, last_seen_at, created_at, updated_at, revoked_at";
const SES_COLS: &str = "id, user_id, device_id, family_id, refresh_token_hash, issued_at, expires_at, rotated_at, revoked_at, revoked_reason, replaced_by, host(ip) AS ip, user_agent";
const FR_COLS: &str = "id, requester_id, addressee_id, status, message, auto_accepted, created_at, updated_at, responded_at";
const G_COLS: &str = "id, name, avatar_attachment_id, owner_id, announcement, announcement_updated_at, max_members, member_count, group_no, join_mode, searchable, welcome, mute_all, mute_all_until, created_at, updated_at, deleted_at";
const GM_COLS: &str = "group_id, user_id, role, group_nickname, invited_by, joined_at, left_at, muted_until, updated_at";
const C_COLS: &str = "id, type AS conversation_type, group_id, direct_key, last_seq, last_message_id, last_message_at, created_at, updated_at";
const CM_COLS: &str = "conversation_id, user_id, role, last_read_seq, cleared_before_seq, is_pinned, is_muted, joined_at, left_at, updated_at";
const M_COLS: &str = "id, conversation_id, group_id, seq, client_msg_id, sender_id, source, actor_id, content_type, content, reply_to_message_id, mention_user_ids, mention_all, meta, edited_at, deleted_at, delete_kind, deleted_by, created_at";
const GA_COLS: &str = "id, group_id, version, content, published_by, created_at";
const GJ_COLS: &str =
    "id, group_id, user_id, status, message, created_at, updated_at, reviewed_at, reviewed_by";
const A_COLS: &str = "id, uploader_id, purpose, bucket, object_key, original_filename, mime_type, size_bytes, width, height, sha256, status, created_at, completed_at, deleted_at";
const MO_COLS: &str = "id, author_id, content, visibility, media_count, like_count, comment_count, created_at, updated_at, deleted_at";
const MM_COLS: &str = "id, moment_id, attachment_id, position, width, height, created_at";
const MC_COLS: &str =
    "id, moment_id, author_id, reply_to_comment_id, content, created_at, deleted_at";
#[allow(dead_code)]
const VC_COLS: &str = "user_id, persona, distilled_persona, tagline, greeting, group_reply_mode, sandbox_image, network_allowlist, created_at, updated_at";
const POL_COLS: &str = "id, contact_id, scope, friend_user_id, auto_reply, allow_tools, auto_accept_friends, auto_distill, updated_by, created_at, updated_at";
const MEM_COLS: &str = "id, contact_id, content, content_hash, source, importance, source_message_id, source_conversation_id, source_group_id, created_by, created_at, updated_at";
const DIS_COLS: &str = "id, contact_id, requested_by, mode, status, message_count, sample_hash, result_persona, error_code, applied_at, applied_by, created_at, started_at, finished_at, trigger_source, provider, model, attempt_count";
const AI_SETTING_COLS: &str = "user_id, provider, base_url, model, api_key_encrypted, api_key_last4, key_version, created_at, updated_at";
const DISTILL_JOB_COLS: &str = "contact_id, owner_id, due_at, created_at, updated_at";
const RUN_COLS: &str = "id, contact_id, conversation_id, group_id, trigger_message_ids, status, allow_tools_snapshot, auto_reply_snapshot, group_reply_mode_snapshot, model, prompt_tokens, completion_tokens, output_message_id, error_code, error_message, created_at, started_at, finished_at";
const TRG_COLS: &str = "id, contact_id, conversation_id, group_id, trigger_message_id, sender_id, status, skip_reason, run_id, attempt, error_code, available_at, created_at, updated_at";
const EV_COLS: &str = "run_id, seq, kind, payload, created_at";
const SBX_COLS: &str = "id, contact_id, container_id, container_name, image, status, stop_reason, started_at, last_active_at, stopped_at, created_at, updated_at";
const SBL_COLS: &str =
    "id, contact_id, session_id, run_id, stream, content, exit_code, exec_id, created_at";
const SYN_COLS: &str =
    "id, user_id, kind, entity_type, entity_id, conversation_id, payload, created_at";

fn map_unique(err: sqlx::Error, code: &'static str, msg: &str) -> AppError {
    if let sqlx::Error::Database(db) = &err {
        if db.code().as_deref() == Some("23505") {
            return AppError::conflict(code, msg);
        }
    }
    AppError::from(err)
}

async fn insert_sync_tx(
    tx: &mut Transaction<'_, Postgres>,
    events: &[NewSyncEvent],
    now: DateTime<Utc>,
) -> AppResult<Vec<SyncEvent>> {
    let sql = format!("INSERT INTO sync_events (user_id, kind, entity_type, entity_id, conversation_id, payload, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING {SYN_COLS}");
    let mut created = Vec::new();
    for ev in events {
        let payload = serde_json::to_value(&ev.payload)?;
        for uid in &ev.user_ids {
            let row = sqlx::query_as::<_, SyncEvent>(&sql)
                .bind(uid)
                .bind(&ev.kind)
                .bind(&ev.entity_type)
                .bind(ev.entity_id)
                .bind(ev.conversation_id)
                .bind(&payload)
                .bind(now)
                .fetch_one(&mut **tx)
                .await?;
            created.push(row);
        }
    }
    Ok(created)
}

fn offline_conversation_placeholder(_: &str) {}

#[derive(Clone)]
pub struct PgRepos {
    pub users: PgUserRepo,
    pub friendships: PgFriendshipRepo,
    pub conversations: PgConversationRepo,
    pub messages: PgMessageRepo,
    pub attachments: PgAttachmentRepo,
    pub moments: PgMomentRepo,
    pub virtual_contacts: PgVirtualContactRepo,
    pub sync: PgSyncRepo,
    pub groups: PgGroupRepo,
    pub email_codes: PgEmailCodeRepo,
    pub ai_settings: PgAiSettingsRepo,
}

impl PgRepos {
    pub fn new(pool: PgPool) -> Self {
        let _ = offline_conversation_placeholder;
        Self {
            users: PgUserRepo { pool: pool.clone() },
            friendships: PgFriendshipRepo { pool: pool.clone() },
            conversations: PgConversationRepo { pool: pool.clone() },
            messages: PgMessageRepo { pool: pool.clone() },
            attachments: PgAttachmentRepo { pool: pool.clone() },
            moments: PgMomentRepo { pool: pool.clone() },
            virtual_contacts: PgVirtualContactRepo { pool: pool.clone() },
            sync: PgSyncRepo { pool: pool.clone() },
            groups: PgGroupRepo { pool: pool.clone() },
            ai_settings: PgAiSettingsRepo { pool: pool.clone() },
            email_codes: PgEmailCodeRepo { pool },
        }
    }
}

#[derive(Clone)]
pub struct PgUserRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgFriendshipRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgConversationRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgMessageRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgAttachmentRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgMomentRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgVirtualContactRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgSyncRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgGroupRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgEmailCodeRepo {
    pool: PgPool,
}
#[derive(Clone)]
pub struct PgAiSettingsRepo {
    pool: PgPool,
}

#[async_trait]
impl UserAiSettingsRepo for PgAiSettingsRepo {
    async fn find_ai_setting(&self, user_id: Uuid) -> AppResult<Option<UserAiSetting>> {
        Ok(sqlx::query_as::<_, UserAiSetting>(&format!(
            "SELECT {AI_SETTING_COLS} FROM user_ai_settings WHERE user_id=$1"
        ))
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn upsert_ai_setting(&self, setting: UserAiSetting) -> AppResult<UserAiSetting> {
        let sql = format!(
            "INSERT INTO user_ai_settings ({AI_SETTING_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)              ON CONFLICT (user_id) DO UPDATE SET provider=EXCLUDED.provider, base_url=EXCLUDED.base_url, model=EXCLUDED.model,              api_key_encrypted=EXCLUDED.api_key_encrypted, api_key_last4=EXCLUDED.api_key_last4, key_version=EXCLUDED.key_version,              updated_at=EXCLUDED.updated_at RETURNING {AI_SETTING_COLS}"
        );
        Ok(sqlx::query_as::<_, UserAiSetting>(&sql)
            .bind(setting.user_id)
            .bind(&setting.provider)
            .bind(&setting.base_url)
            .bind(&setting.model)
            .bind(&setting.api_key_encrypted)
            .bind(&setting.api_key_last4)
            .bind(setting.key_version)
            .bind(setting.created_at)
            .bind(setting.updated_at)
            .fetch_one(&self.pool)
            .await?)
    }
    async fn delete_ai_setting(&self, user_id: Uuid) -> AppResult<bool> {
        let res = sqlx::query("DELETE FROM user_ai_settings WHERE user_id=$1")
            .bind(user_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }
}

#[async_trait]
impl UserRepo for PgUserRepo {
    async fn create_user(&self, u: User) -> AppResult<User> {
        let sql = format!("INSERT INTO users (id, zak_id, username, email, password_hash, display_name, avatar_attachment_id, avatar_url, bio, is_virtual, owner_id, is_elite, token_version, last_active_at, created_at, updated_at, deleted_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17) RETURNING {U_COLS}");
        sqlx::query_as::<_, User>(&sql)
            .bind(u.id)
            .bind(&u.zak_id)
            .bind(&u.username)
            .bind(&u.email)
            .bind(&u.password_hash)
            .bind(&u.display_name)
            .bind(u.avatar_attachment_id)
            .bind(&u.avatar_url)
            .bind(&u.bio)
            .bind(u.is_virtual)
            .bind(u.owner_id)
            .bind(u.is_elite)
            .bind(u.token_version)
            .bind(u.last_active_at)
            .bind(u.created_at)
            .bind(u.updated_at)
            .bind(u.deleted_at)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| {
                if let sqlx::Error::Database(db) = &e {
                    let msg = db.message();
                    if msg.contains("users_email_key") || msg.contains("(email)") {
                        return AppError::conflict("email_taken", "邮箱已被注册");
                    }
                }
                map_unique(e, "username_taken", "用户名或 zak_id 已被占用")
            })
    }
    async fn find_user(&self, id: Uuid) -> AppResult<Option<User>> {
        Ok(
            sqlx::query_as::<_, User>(&format!("SELECT {U_COLS} FROM users WHERE id=$1"))
                .bind(id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }
    async fn find_users_by_ids(&self, ids: &[Uuid]) -> AppResult<Vec<User>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        Ok(
            sqlx::query_as::<_, User>(&format!("SELECT {U_COLS} FROM users WHERE id = ANY($1)"))
                .bind(ids)
                .fetch_all(&self.pool)
                .await?,
        )
    }
    async fn find_by_username(&self, username: &str) -> AppResult<Option<User>> {
        Ok(sqlx::query_as::<_, User>(&format!(
            "SELECT {U_COLS} FROM users WHERE lower(username) = lower($1)"
        ))
        .bind(username)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn find_by_email(&self, email: &str) -> AppResult<Option<User>> {
        Ok(sqlx::query_as::<_, User>(&format!(
            "SELECT {U_COLS} FROM users WHERE lower(email) = lower($1)"
        ))
        .bind(email.trim())
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn find_by_zak_id(&self, zak_id: &str) -> AppResult<Option<User>> {
        Ok(sqlx::query_as::<_, User>(&format!(
            "SELECT {U_COLS} FROM users WHERE zak_id = lower($1)"
        ))
        .bind(zak_id)
        .fetch_optional(&self.pool)
        .await?)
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
        Ok(sqlx::query_as::<_, User>(&format!("UPDATE users SET display_name=$2, bio=$3, avatar_attachment_id=$4, avatar_url=$5, updated_at=$6 WHERE id=$1 AND deleted_at IS NULL RETURNING {U_COLS}"))
            .bind(id).bind(display_name).bind(bio).bind(avatar_attachment_id).bind(avatar_url).bind(now).fetch_optional(&self.pool).await?)
    }
    async fn update_password_hash(
        &self,
        id: Uuid,
        password_hash: String,
        now: DateTime<Utc>,
    ) -> AppResult<Option<User>> {
        Ok(sqlx::query_as::<_, User>(&format!("UPDATE users SET password_hash=$2, token_version=token_version+1, updated_at=$3 WHERE id=$1 AND deleted_at IS NULL RETURNING {U_COLS}"))
            .bind(id).bind(password_hash).bind(now).fetch_optional(&self.pool).await?)
    }
    async fn soft_delete_user(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<bool> {
        let mut tx = self.pool.begin().await?;
        let updated = sqlx::query_scalar::<_, Uuid>("UPDATE users SET deleted_at=$2, token_version=token_version+1, updated_at=$2 WHERE id=$1 AND deleted_at IS NULL RETURNING id")
            .bind(id).bind(now).fetch_optional(&mut *tx).await?;
        if updated.is_none() {
            tx.rollback().await?;
            return Ok(false);
        }
        sqlx::query("UPDATE sessions SET revoked_at=$2, revoked_reason='account_deleted' WHERE user_id=$1 AND revoked_at IS NULL").bind(id).bind(now).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(true)
    }
    async fn search_users(
        &self,
        query: &str,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<User>, bool)> {
        let q = query.trim().to_ascii_lowercase();
        let sql = format!("SELECT {U_COLS} FROM users WHERE deleted_at IS NULL AND (zak_id = $1 OR lower(display_name) LIKE '%' || $1 || '%') ORDER BY lower(display_name), id LIMIT $2 OFFSET $3");
        let mut rows = sqlx::query_as::<_, User>(&sql)
            .bind(&q)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn touch_last_active(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<()> {
        sqlx::query("UPDATE users SET last_active_at=$2 WHERE id=$1")
            .bind(id)
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(())
    }
    async fn upsert_device(&self, d: Device) -> AppResult<Device> {
        let sql = format!("INSERT INTO devices (user_id, device_id, platform, name, app_version, im_user_id, push_provider, push_token, push_enabled, last_seen_at, created_at, updated_at, revoked_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13) ON CONFLICT (user_id, device_id) DO UPDATE SET platform=EXCLUDED.platform, name=EXCLUDED.name, app_version=EXCLUDED.app_version, im_user_id=EXCLUDED.im_user_id, push_provider=EXCLUDED.push_provider, push_token=EXCLUDED.push_token, push_enabled=EXCLUDED.push_enabled, last_seen_at=EXCLUDED.last_seen_at, updated_at=EXCLUDED.updated_at, revoked_at=NULL RETURNING {DEV_COLS}");
        Ok(sqlx::query_as::<_, Device>(&sql)
            .bind(d.user_id)
            .bind(&d.device_id)
            .bind(d.platform)
            .bind(&d.name)
            .bind(&d.app_version)
            .bind(&d.im_user_id)
            .bind(d.push_provider)
            .bind(&d.push_token)
            .bind(d.push_enabled)
            .bind(d.last_seen_at)
            .bind(d.created_at)
            .bind(d.updated_at)
            .bind(d.revoked_at)
            .fetch_one(&self.pool)
            .await?)
    }
    async fn find_device(&self, user_id: Uuid, device_id: &str) -> AppResult<Option<Device>> {
        Ok(sqlx::query_as::<_, Device>(&format!(
            "SELECT {DEV_COLS} FROM devices WHERE user_id=$1 AND device_id=$2"
        ))
        .bind(user_id)
        .bind(device_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_devices(&self, user_id: Uuid, active_only: bool) -> AppResult<Vec<Device>> {
        let sql = format!("SELECT {DEV_COLS} FROM devices WHERE user_id=$1 AND ($2 = false OR revoked_at IS NULL) ORDER BY created_at DESC, device_id ASC");
        Ok(sqlx::query_as::<_, Device>(&sql)
            .bind(user_id)
            .bind(active_only)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn update_device(&self, d: Device) -> AppResult<Option<Device>> {
        let sql = format!("UPDATE devices SET platform=$3, name=$4, app_version=$5, im_user_id=$6, push_provider=$7, push_token=$8, push_enabled=$9, last_seen_at=$10, updated_at=$11, revoked_at=$12 WHERE user_id=$1 AND device_id=$2 RETURNING {DEV_COLS}");
        Ok(sqlx::query_as::<_, Device>(&sql)
            .bind(d.user_id)
            .bind(&d.device_id)
            .bind(d.platform)
            .bind(&d.name)
            .bind(&d.app_version)
            .bind(&d.im_user_id)
            .bind(d.push_provider)
            .bind(&d.push_token)
            .bind(d.push_enabled)
            .bind(d.last_seen_at)
            .bind(d.updated_at)
            .bind(d.revoked_at)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn revoke_device(
        &self,
        user_id: Uuid,
        device_id: &str,
        now: DateTime<Utc>,
    ) -> AppResult<bool> {
        let r = sqlx::query("UPDATE devices SET revoked_at=$3, im_user_id=NULL, push_token=NULL, push_enabled=false, updated_at=$3 WHERE user_id=$1 AND device_id=$2 AND revoked_at IS NULL")
            .bind(user_id).bind(device_id).bind(now).execute(&self.pool).await?;
        Ok(r.rows_affected() > 0)
    }
    async fn im_user_ids_for_users(&self, user_ids: &[Uuid]) -> AppResult<Vec<String>> {
        if user_ids.is_empty() {
            return Ok(vec![]);
        }
        Ok(sqlx::query_scalar::<_, String>("SELECT im_user_id FROM devices WHERE user_id = ANY($1) AND revoked_at IS NULL AND im_user_id IS NOT NULL")
            .bind(user_ids).fetch_all(&self.pool).await?)
    }
    async fn create_session(&self, s: Session) -> AppResult<Session> {
        let sql = format!("INSERT INTO sessions (id, user_id, device_id, family_id, refresh_token_hash, issued_at, expires_at, rotated_at, revoked_at, revoked_reason, replaced_by, ip, user_agent) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12::inet,$13) RETURNING {SES_COLS}");
        sqlx::query_as::<_, Session>(&sql)
            .bind(s.id)
            .bind(s.user_id)
            .bind(&s.device_id)
            .bind(s.family_id)
            .bind(&s.refresh_token_hash)
            .bind(s.issued_at)
            .bind(s.expires_at)
            .bind(s.rotated_at)
            .bind(s.revoked_at)
            .bind(&s.revoked_reason)
            .bind(s.replaced_by)
            .bind(s.ip.as_deref())
            .bind(&s.user_agent)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| map_unique(e, "conflict", "session exists"))
    }
    async fn find_session_by_hash(&self, hash: &str) -> AppResult<Option<Session>> {
        Ok(sqlx::query_as::<_, Session>(&format!(
            "SELECT {SES_COLS} FROM sessions WHERE refresh_token_hash=$1"
        ))
        .bind(hash)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn find_session_by_id(&self, id: Uuid) -> AppResult<Option<Session>> {
        Ok(
            sqlx::query_as::<_, Session>(&format!("SELECT {SES_COLS} FROM sessions WHERE id=$1"))
                .bind(id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }
    async fn list_sessions(&self, user_id: Uuid) -> AppResult<Vec<Session>> {
        Ok(sqlx::query_as::<_, Session>(&format!(
            "SELECT {SES_COLS} FROM sessions WHERE user_id=$1 ORDER BY issued_at DESC, id DESC"
        ))
        .bind(user_id)
        .fetch_all(&self.pool)
        .await?)
    }
    async fn mark_session_rotated(
        &self,
        old_id: Uuid,
        new_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool> {
        let r = sqlx::query("UPDATE sessions SET rotated_at=$2, replaced_by=$3 WHERE id=$1")
            .bind(old_id)
            .bind(now)
            .bind(new_id)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }
    async fn revoke_session(&self, id: Uuid, reason: &str, now: DateTime<Utc>) -> AppResult<bool> {
        let r = sqlx::query("UPDATE sessions SET revoked_at=$2, revoked_reason=$3 WHERE id=$1 AND revoked_at IS NULL").bind(id).bind(now).bind(reason).execute(&self.pool).await?;
        Ok(r.rows_affected() > 0)
    }
    async fn revoke_session_family(
        &self,
        family_id: Uuid,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        let r = sqlx::query("UPDATE sessions SET revoked_at=$2, revoked_reason=$3 WHERE family_id=$1 AND revoked_at IS NULL").bind(family_id).bind(now).bind(reason).execute(&self.pool).await?;
        Ok(r.rows_affected())
    }
    async fn revoke_device_sessions(
        &self,
        user_id: Uuid,
        device_id: &str,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        let r = sqlx::query("UPDATE sessions SET revoked_at=$3, revoked_reason=$4 WHERE user_id=$1 AND device_id=$2 AND revoked_at IS NULL").bind(user_id).bind(device_id).bind(now).bind(reason).execute(&self.pool).await?;
        Ok(r.rows_affected())
    }
    async fn revoke_other_device_sessions(
        &self,
        user_id: Uuid,
        keep_device_id: &str,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        let r = sqlx::query("UPDATE sessions SET revoked_at=$3, revoked_reason=$4 WHERE user_id=$1 AND device_id<>$2 AND revoked_at IS NULL").bind(user_id).bind(keep_device_id).bind(now).bind(reason).execute(&self.pool).await?;
        Ok(r.rows_affected())
    }
    async fn revoke_all_sessions(
        &self,
        user_id: Uuid,
        reason: &str,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        let r = sqlx::query("UPDATE sessions SET revoked_at=$2, revoked_reason=$3 WHERE user_id=$1 AND revoked_at IS NULL").bind(user_id).bind(now).bind(reason).execute(&self.pool).await?;
        Ok(r.rows_affected())
    }
    async fn revoke_all_devices(&self, user_id: Uuid, now: DateTime<Utc>) -> AppResult<u64> {
        let r = sqlx::query("UPDATE devices SET revoked_at=$2, im_user_id=NULL, push_token=NULL, push_enabled=false, updated_at=$2 WHERE user_id=$1 AND revoked_at IS NULL")
            .bind(user_id)
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected())
    }
}

#[async_trait]
impl FriendshipRepo for PgFriendshipRepo {
    async fn find_pair(&self, a: Uuid, b: Uuid) -> AppResult<Option<Friendship>> {
        let (low, high) = canonical_pair(a, b);
        Ok(sqlx::query_as::<_, Friendship>(&format!("SELECT {FR_COLS} FROM friendships WHERE least(requester_id, addressee_id)=$1 AND greatest(requester_id, addressee_id)=$2"))
            .bind(low).bind(high).fetch_optional(&self.pool).await?)
    }
    async fn find_by_id(&self, id: Uuid) -> AppResult<Option<Friendship>> {
        Ok(sqlx::query_as::<_, Friendship>(&format!(
            "SELECT {FR_COLS} FROM friendships WHERE id=$1"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn create(&self, f: Friendship) -> AppResult<Friendship> {
        let sql = format!("INSERT INTO friendships (id, requester_id, addressee_id, status, message, auto_accepted, created_at, updated_at, responded_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {FR_COLS}");
        sqlx::query_as::<_, Friendship>(&sql)
            .bind(f.id)
            .bind(f.requester_id)
            .bind(f.addressee_id)
            .bind(f.status)
            .bind(&f.message)
            .bind(f.auto_accepted)
            .bind(f.created_at)
            .bind(f.updated_at)
            .bind(f.responded_at)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| map_unique(e, "already_friends", "好友关系已存在"))
    }
    async fn update(&self, f: Friendship) -> AppResult<Option<Friendship>> {
        let sql = format!("UPDATE friendships SET requester_id=$2, addressee_id=$3, status=$4, message=$5, auto_accepted=$6, created_at=$7, updated_at=$8, responded_at=$9 WHERE id=$1 RETURNING {FR_COLS}");
        Ok(sqlx::query_as::<_, Friendship>(&sql)
            .bind(f.id)
            .bind(f.requester_id)
            .bind(f.addressee_id)
            .bind(f.status)
            .bind(&f.message)
            .bind(f.auto_accepted)
            .bind(f.created_at)
            .bind(f.updated_at)
            .bind(f.responded_at)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn list_for_user(
        &self,
        user_id: Uuid,
        incoming: Option<bool>,
        status: Option<FriendshipStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Friendship>, bool)> {
        let sql = format!("SELECT {FR_COLS} FROM friendships WHERE ($1::boolean IS NULL OR ($1 = true AND addressee_id=$2) OR ($1 = false AND requester_id=$2)) AND ($3::friendship_status IS NULL OR status=$3) ORDER BY updated_at DESC, id DESC LIMIT $4 OFFSET $5");
        let mut rows = sqlx::query_as::<_, Friendship>(&sql)
            .bind(incoming)
            .bind(user_id)
            .bind(status)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn list_accepted_with_users(&self, user_id: Uuid) -> AppResult<Vec<(Friendship, User)>> {
        let sql = "SELECT f.id, f.requester_id, f.addressee_id, f.status, f.message, f.auto_accepted, f.created_at, f.updated_at, f.responded_at, u.id AS u_id, u.zak_id AS u_zak_id, u.username AS u_username, u.email AS u_email, u.password_hash AS u_password_hash, u.display_name AS u_display_name, u.avatar_attachment_id AS u_avatar_attachment_id, u.avatar_url AS u_avatar_url, u.bio AS u_bio, u.is_virtual AS u_is_virtual, u.owner_id AS u_owner_id, u.is_elite AS u_is_elite, u.last_active_at AS u_last_active_at, u.created_at AS u_created_at, u.updated_at AS u_updated_at, u.deleted_at AS u_deleted_at FROM friendships f JOIN users u ON u.id = CASE WHEN f.requester_id=$1 THEN f.addressee_id ELSE f.requester_id END WHERE (f.requester_id=$1 OR f.addressee_id=$1) AND f.status='accepted' ORDER BY lower(u.display_name), u.id".to_string();
        #[derive(FromRow)]
        struct Row {
            id: Uuid,
            requester_id: Uuid,
            addressee_id: Uuid,
            status: FriendshipStatus,
            message: Option<String>,
            auto_accepted: bool,
            created_at: DateTime<Utc>,
            updated_at: DateTime<Utc>,
            responded_at: Option<DateTime<Utc>>,
            u_id: Uuid,
            u_zak_id: String,
            u_username: Option<String>,
            u_email: Option<String>,
            u_password_hash: Option<String>,
            u_display_name: String,
            u_avatar_attachment_id: Option<Uuid>,
            u_avatar_url: Option<String>,
            u_bio: String,
            u_is_virtual: bool,
            u_owner_id: Option<Uuid>,
            u_is_elite: bool,
            u_last_active_at: Option<DateTime<Utc>>,
            u_created_at: DateTime<Utc>,
            u_updated_at: DateTime<Utc>,
            u_deleted_at: Option<DateTime<Utc>>,
        }
        let rows = sqlx::query_as::<_, Row>(&sql)
            .bind(user_id)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    Friendship {
                        id: r.id,
                        requester_id: r.requester_id,
                        addressee_id: r.addressee_id,
                        status: r.status,
                        message: r.message,
                        auto_accepted: r.auto_accepted,
                        created_at: r.created_at,
                        updated_at: r.updated_at,
                        responded_at: r.responded_at,
                    },
                    User {
                        id: r.u_id,
                        zak_id: r.u_zak_id,
                        username: r.u_username,
                        email: r.u_email,
                        password_hash: r.u_password_hash,
                        display_name: r.u_display_name,
                        avatar_attachment_id: r.u_avatar_attachment_id,
                        avatar_url: r.u_avatar_url,
                        bio: r.u_bio,
                        is_virtual: r.u_is_virtual,
                        owner_id: r.u_owner_id,
                        is_elite: r.u_is_elite,
                        token_version: 0,
                        last_active_at: r.u_last_active_at,
                        created_at: r.u_created_at,
                        updated_at: r.u_updated_at,
                        deleted_at: r.u_deleted_at,
                    },
                )
            })
            .collect())
    }
    async fn delete_pair(&self, a: Uuid, b: Uuid) -> AppResult<bool> {
        let (low, high) = canonical_pair(a, b);
        let r = sqlx::query("DELETE FROM friendships WHERE least(requester_id, addressee_id)=$1 AND greatest(requester_id, addressee_id)=$2").bind(low).bind(high).execute(&self.pool).await?;
        Ok(r.rows_affected() > 0)
    }
}

#[async_trait]
impl ConversationRepo for PgConversationRepo {
    async fn ensure_direct(
        &self,
        user_a: Uuid,
        user_b: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<(Conversation, bool)> {
        let key = crate::validation::direct_key(user_a, user_b);
        let mut tx = self.pool.begin().await?;
        let sql = format!("INSERT INTO conversations (id, type, direct_key, created_at, updated_at) VALUES ($1, 'direct', $2, $3, $3) ON CONFLICT (direct_key) DO NOTHING RETURNING {C_COLS}");
        let created = sqlx::query_as::<_, Conversation>(&sql)
            .bind(Uuid::new_v4())
            .bind(&key)
            .bind(now)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(conv) = created {
            for uid in [user_a, user_b] {
                sqlx::query("INSERT INTO conversation_members (conversation_id, user_id, joined_at, updated_at) VALUES ($1,$2,$3,$3) ON CONFLICT (conversation_id, user_id) DO NOTHING")
                    .bind(conv.id).bind(uid).bind(now).execute(&mut *tx).await?;
            }
            tx.commit().await?;
            return Ok((conv, true));
        }
        tx.rollback().await?;
        let existing = sqlx::query_as::<_, Conversation>(&format!(
            "SELECT {C_COLS} FROM conversations WHERE direct_key=$1"
        ))
        .bind(&key)
        .fetch_one(&self.pool)
        .await?;
        Ok((existing, false))
    }
    async fn find_conversation(&self, id: Uuid) -> AppResult<Option<Conversation>> {
        Ok(sqlx::query_as::<_, Conversation>(&format!(
            "SELECT {C_COLS} FROM conversations WHERE id=$1"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn find_group_conversation(&self, group_id: Uuid) -> AppResult<Option<Conversation>> {
        Ok(sqlx::query_as::<_, Conversation>(&format!(
            "SELECT {C_COLS} FROM conversations WHERE group_id=$1"
        ))
        .bind(group_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn find_member(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<ConversationMember>> {
        Ok(sqlx::query_as::<_, ConversationMember>(&format!(
            "SELECT {CM_COLS} FROM conversation_members WHERE conversation_id=$1 AND user_id=$2"
        ))
        .bind(conversation_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_members(
        &self,
        conversation_id: Uuid,
        active_only: bool,
    ) -> AppResult<Vec<ConversationMember>> {
        let sql = format!("SELECT {CM_COLS} FROM conversation_members WHERE conversation_id=$1 AND ($2 = false OR left_at IS NULL) ORDER BY user_id");
        Ok(sqlx::query_as::<_, ConversationMember>(&sql)
            .bind(conversation_id)
            .bind(active_only)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn list_user_conversations(
        &self,
        user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(Conversation, ConversationMember)>, bool)> {
        let sql = "SELECT c.id, c.type AS conversation_type, c.group_id, c.direct_key, c.last_seq, c.last_message_id, c.last_message_at, c.created_at, c.updated_at, m.conversation_id AS m_conversation_id, m.user_id AS m_user_id, m.role AS m_role, m.last_read_seq AS m_last_read_seq, m.cleared_before_seq AS m_cleared_before_seq, m.is_pinned AS m_is_pinned, m.is_muted AS m_is_muted, m.joined_at AS m_joined_at, m.left_at AS m_left_at, m.updated_at AS m_updated_at FROM conversation_members m JOIN conversations c ON c.id=m.conversation_id WHERE m.user_id=$1 AND m.left_at IS NULL ORDER BY m.is_pinned DESC, c.last_message_at DESC NULLS LAST, c.updated_at DESC, c.id ASC LIMIT $2 OFFSET $3".to_string();
        #[derive(FromRow)]
        struct Row {
            id: Uuid,
            conversation_type: crate::models::conversation::ConversationType,
            group_id: Option<Uuid>,
            direct_key: Option<String>,
            last_seq: i64,
            last_message_id: Option<Uuid>,
            last_message_at: Option<DateTime<Utc>>,
            created_at: DateTime<Utc>,
            updated_at: DateTime<Utc>,
            m_conversation_id: Uuid,
            m_user_id: Uuid,
            m_role: GroupRole,
            m_last_read_seq: i64,
            m_cleared_before_seq: i64,
            m_is_pinned: bool,
            m_is_muted: bool,
            m_joined_at: DateTime<Utc>,
            m_left_at: Option<DateTime<Utc>>,
            m_updated_at: DateTime<Utc>,
        }
        let mut rows = sqlx::query_as::<_, Row>(&sql)
            .bind(user_id)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((
            rows.into_iter()
                .map(|r| {
                    (
                        Conversation {
                            id: r.id,
                            conversation_type: r.conversation_type,
                            group_id: r.group_id,
                            direct_key: r.direct_key,
                            last_seq: r.last_seq,
                            last_message_id: r.last_message_id,
                            last_message_at: r.last_message_at,
                            created_at: r.created_at,
                            updated_at: r.updated_at,
                        },
                        ConversationMember {
                            conversation_id: r.m_conversation_id,
                            user_id: r.m_user_id,
                            role: r.m_role,
                            last_read_seq: r.m_last_read_seq,
                            cleared_before_seq: r.m_cleared_before_seq,
                            is_pinned: r.m_is_pinned,
                            is_muted: r.m_is_muted,
                            joined_at: r.m_joined_at,
                            left_at: r.m_left_at,
                            updated_at: r.m_updated_at,
                        },
                    )
                })
                .collect(),
            has_more,
        ))
    }
    async fn update_member_settings(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        is_pinned: Option<bool>,
        is_muted: Option<bool>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>> {
        let sql = format!("UPDATE conversation_members SET is_pinned=COALESCE($3, is_pinned), is_muted=COALESCE($4, is_muted), updated_at=$5 WHERE conversation_id=$1 AND user_id=$2 AND left_at IS NULL RETURNING {CM_COLS}");
        Ok(sqlx::query_as::<_, ConversationMember>(&sql)
            .bind(conversation_id)
            .bind(user_id)
            .bind(is_pinned)
            .bind(is_muted)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn update_read_cursor(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        seq: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>> {
        let sql = format!("UPDATE conversation_members SET last_read_seq=GREATEST(last_read_seq,$3), updated_at=$4 WHERE conversation_id=$1 AND user_id=$2 AND left_at IS NULL RETURNING {CM_COLS}");
        Ok(sqlx::query_as::<_, ConversationMember>(&sql)
            .bind(conversation_id)
            .bind(user_id)
            .bind(seq)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn clear_history(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<ConversationMember>> {
        let sql = "UPDATE conversation_members m SET cleared_before_seq = COALESCE((SELECT last_seq FROM conversations WHERE id=m.conversation_id), 0), updated_at=$3 WHERE m.conversation_id=$1 AND m.user_id=$2 AND m.left_at IS NULL RETURNING conversation_id, user_id, role, last_read_seq, cleared_before_seq, is_pinned, is_muted, joined_at, left_at, updated_at".to_string();
        Ok(sqlx::query_as::<_, ConversationMember>(&sql)
            .bind(conversation_id)
            .bind(user_id)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn add_member(&self, m: ConversationMember) -> AppResult<()> {
        sqlx::query("INSERT INTO conversation_members (conversation_id, user_id, role, last_read_seq, cleared_before_seq, is_pinned, is_muted, joined_at, left_at, updated_at) VALUES ($1,$2,$3,0,0,false,false,$4,NULL,$4) ON CONFLICT (conversation_id, user_id) DO UPDATE SET left_at=NULL, joined_at=EXCLUDED.joined_at, updated_at=EXCLUDED.updated_at")
            .bind(m.conversation_id).bind(m.user_id).bind(m.role).bind(m.joined_at).execute(&self.pool).await?;
        Ok(())
    }
    async fn set_member_left(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool> {
        let r = sqlx::query("UPDATE conversation_members SET left_at=$3, updated_at=$3 WHERE conversation_id=$1 AND user_id=$2 AND left_at IS NULL").bind(conversation_id).bind(user_id).bind(now).execute(&self.pool).await?;
        Ok(r.rows_affected() > 0)
    }
}

#[async_trait]
impl MessageRepo for PgMessageRepo {
    async fn insert_message_bundle(&self, mut bundle: NewMessageBundle) -> AppResult<Message> {
        let mut tx = self.pool.begin().await?;
        let seq = sqlx::query_scalar::<_, i64>(
            "UPDATE conversations SET last_seq = last_seq + 1 WHERE id=$1 RETURNING last_seq",
        )
        .bind(bundle.message.conversation_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(AppError::not_found)?;
        bundle.message.seq = seq;
        let sql = format!("INSERT INTO messages (id, conversation_id, group_id, seq, client_msg_id, sender_id, source, actor_id, content_type, content, reply_to_message_id, mention_user_ids, mention_all, meta, edited_at, deleted_at, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17) RETURNING {M_COLS}");
        let meta = serde_json::to_value(&bundle.message.meta)?;
        let saved = sqlx::query_as::<_, Message>(&sql)
            .bind(bundle.message.id)
            .bind(bundle.message.conversation_id)
            .bind(bundle.message.group_id)
            .bind(bundle.message.seq)
            .bind(bundle.message.client_msg_id)
            .bind(bundle.message.sender_id)
            .bind(bundle.message.source)
            .bind(bundle.message.actor_id)
            .bind(bundle.message.content_type)
            .bind(&bundle.message.content)
            .bind(bundle.message.reply_to_message_id)
            .bind(&bundle.message.mention_user_ids)
            .bind(bundle.message.mention_all)
            .bind(&meta)
            .bind(bundle.message.edited_at)
            .bind(bundle.message.deleted_at)
            .bind(bundle.message.created_at)
            .fetch_one(&mut *tx)
            .await
            .map_err(|e| map_unique(e, "conflict", "duplicate client_msg_id"))?;
        sqlx::query("UPDATE conversations SET last_message_id=$2, last_message_at=$3, updated_at=$3 WHERE id=$1")
            .bind(saved.conversation_id).bind(saved.id).bind(saved.created_at)
            .execute(&mut *tx).await?;
        for (idx, att) in bundle.attachment_ids.iter().enumerate() {
            sqlx::query("INSERT INTO message_attachments (message_id, attachment_id, position) VALUES ($1,$2,$3)")
                .bind(saved.id).bind(att).bind(idx as i16).execute(&mut *tx).await.map_err(|e| map_unique(e, "conflict", "attachment already used"))?;
        }
        insert_sync_tx(&mut tx, &bundle.sync_events, bundle.message.created_at).await?;
        tx.commit().await?;
        Ok(saved)
    }
    async fn find_message(&self, id: Uuid) -> AppResult<Option<Message>> {
        Ok(
            sqlx::query_as::<_, Message>(&format!("SELECT {M_COLS} FROM messages WHERE id=$1"))
                .bind(id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }
    async fn find_messages_by_ids(&self, ids: &[Uuid]) -> AppResult<Vec<Message>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        Ok(sqlx::query_as::<_, Message>(&format!(
            "SELECT {M_COLS} FROM messages WHERE id = ANY($1)"
        ))
        .bind(ids)
        .fetch_all(&self.pool)
        .await?)
    }
    async fn find_by_sender_client_msg(
        &self,
        sender_id: Uuid,
        client_msg_id: Uuid,
    ) -> AppResult<Option<Message>> {
        Ok(sqlx::query_as::<_, Message>(&format!(
            "SELECT {M_COLS} FROM messages WHERE sender_id=$1 AND client_msg_id=$2"
        ))
        .bind(sender_id)
        .bind(client_msg_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_messages_before(
        &self,
        conversation_id: Uuid,
        after_seq: i64,
        before_seq: Option<i64>,
        limit: i64,
    ) -> AppResult<Vec<Message>> {
        let sql = format!("SELECT {M_COLS} FROM messages WHERE conversation_id=$1 AND seq > $2 AND ($3::bigint IS NULL OR seq < $3) ORDER BY seq DESC LIMIT $4");
        Ok(sqlx::query_as::<_, Message>(&sql)
            .bind(conversation_id)
            .bind(after_seq)
            .bind(before_seq)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn list_messages_after(
        &self,
        conversation_id: Uuid,
        after_seq: i64,
        limit: i64,
    ) -> AppResult<Vec<Message>> {
        let sql = format!("SELECT {M_COLS} FROM messages WHERE conversation_id=$1 AND seq > $2 ORDER BY seq ASC LIMIT $3");
        Ok(sqlx::query_as::<_, Message>(&sql)
            .bind(conversation_id)
            .bind(after_seq)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn recall_message(
        &self,
        id: Uuid,
        delete_kind: &str,
        deleted_by: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<Message>> {
        let mut tx = self.pool.begin().await?;
        let sql = format!("UPDATE messages SET deleted_at=COALESCE(deleted_at,$2), delete_kind=COALESCE(delete_kind,$3), deleted_by=COALESCE(deleted_by,$4), content=NULL, mention_user_ids='{{}}', mention_all=false WHERE id=$1 RETURNING {M_COLS}");
        let row = sqlx::query_as::<_, Message>(&sql)
            .bind(id)
            .bind(now)
            .bind(delete_kind)
            .bind(deleted_by)
            .fetch_optional(&mut *tx)
            .await?;
        if row.is_some() {
            // Keep message_attachments rows so the tombstone ↔ attachment
            // relation remains auditable and on-demand revocation can detect
            // legacy tombstoned messages; invalidate linked attachments now.
            sqlx::query(
                "UPDATE attachments SET status='deleted', deleted_at=COALESCE(deleted_at,$2) WHERE id IN (SELECT attachment_id FROM message_attachments WHERE message_id=$1)",
            )
            .bind(id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(row)
    }
    async fn list_message_attachments(
        &self,
        message_ids: &[Uuid],
    ) -> AppResult<Vec<(Uuid, Attachment)>> {
        if message_ids.is_empty() {
            return Ok(vec![]);
        }
        #[derive(FromRow)]
        struct Row {
            message_id: Uuid,
            id: Uuid,
            uploader_id: Uuid,
            purpose: crate::models::attachment::AttachmentPurpose,
            bucket: String,
            object_key: String,
            original_filename: String,
            mime_type: String,
            size_bytes: i64,
            width: Option<i32>,
            height: Option<i32>,
            sha256: Option<String>,
            status: crate::models::attachment::AttachmentStatus,
            created_at: DateTime<Utc>,
            completed_at: Option<DateTime<Utc>>,
            deleted_at: Option<DateTime<Utc>>,
        }
        let sql = "SELECT ma.message_id, a.id, a.uploader_id, a.purpose, a.bucket, a.object_key, a.original_filename, a.mime_type, a.size_bytes, a.width, a.height, a.sha256, a.status, a.created_at, a.completed_at, a.deleted_at FROM message_attachments ma JOIN attachments a ON a.id=ma.attachment_id WHERE ma.message_id = ANY($1) ORDER BY ma.message_id, ma.position";
        let rows = sqlx::query_as::<_, Row>(sql)
            .bind(message_ids)
            .fetch_all(&self.pool)
            .await?;
        Ok(rows
            .into_iter()
            .map(|r| {
                (
                    r.message_id,
                    Attachment {
                        id: r.id,
                        uploader_id: r.uploader_id,
                        purpose: r.purpose,
                        bucket: r.bucket,
                        object_key: r.object_key,
                        original_filename: r.original_filename,
                        mime_type: r.mime_type,
                        size_bytes: r.size_bytes,
                        width: r.width,
                        height: r.height,
                        sha256: r.sha256,
                        status: r.status,
                        created_at: r.created_at,
                        completed_at: r.completed_at,
                        deleted_at: r.deleted_at,
                    },
                )
            })
            .collect())
    }
    async fn count_unread(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        after_seq: i64,
    ) -> AppResult<i64> {
        Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM messages WHERE conversation_id=$1 AND seq > $2 AND (sender_id IS NULL OR sender_id <> $3) AND deleted_at IS NULL AND source <> 'system'")
            .bind(conversation_id).bind(after_seq).bind(user_id).fetch_one(&self.pool).await?)
    }
    async fn count_all_unread(&self, user_id: Uuid) -> AppResult<i64> {
        Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM messages msg JOIN conversation_members cm ON cm.conversation_id=msg.conversation_id WHERE cm.user_id=$1 AND cm.left_at IS NULL AND msg.seq > GREATEST(cm.last_read_seq, cm.cleared_before_seq) AND (msg.sender_id IS NULL OR msg.sender_id <> $1) AND msg.deleted_at IS NULL AND msg.source <> 'system'")
            .bind(user_id).fetch_one(&self.pool).await?)
    }
    async fn list_impersonation_text_messages(
        &self,
        contact_id: Uuid,
        actor_id: Uuid,
    ) -> AppResult<Vec<Message>> {
        let sql = format!("SELECT {M_COLS} FROM messages WHERE sender_id=$1 AND source='impersonation' AND actor_id=$2 AND content_type='text' AND deleted_at IS NULL AND content IS NOT NULL AND btrim(content) <> '' ORDER BY created_at ASC, id ASC");
        Ok(sqlx::query_as::<_, Message>(&sql)
            .bind(contact_id)
            .bind(actor_id)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn last_message(&self, conversation_id: Uuid) -> AppResult<Option<Message>> {
        Ok(sqlx::query_as::<_, Message>(&format!("SELECT {M_COLS} FROM messages WHERE id = (SELECT last_message_id FROM conversations WHERE id=$1)")).bind(conversation_id).fetch_optional(&self.pool).await?)
    }
}

#[async_trait]
impl AttachmentRepo for PgAttachmentRepo {
    async fn create(&self, a: Attachment) -> AppResult<Attachment> {
        let sql = format!("INSERT INTO attachments (id, uploader_id, purpose, bucket, object_key, original_filename, mime_type, size_bytes, width, height, sha256, status, created_at, completed_at, deleted_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15) RETURNING {A_COLS}");
        Ok(sqlx::query_as::<_, Attachment>(&sql)
            .bind(a.id)
            .bind(a.uploader_id)
            .bind(a.purpose)
            .bind(&a.bucket)
            .bind(&a.object_key)
            .bind(&a.original_filename)
            .bind(&a.mime_type)
            .bind(a.size_bytes)
            .bind(a.width)
            .bind(a.height)
            .bind(&a.sha256)
            .bind(a.status)
            .bind(a.created_at)
            .bind(a.completed_at)
            .bind(a.deleted_at)
            .fetch_one(&self.pool)
            .await?)
    }
    async fn find(&self, id: Uuid) -> AppResult<Option<Attachment>> {
        Ok(sqlx::query_as::<_, Attachment>(&format!(
            "SELECT {A_COLS} FROM attachments WHERE id=$1"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn find_many(&self, ids: &[Uuid]) -> AppResult<Vec<Attachment>> {
        if ids.is_empty() {
            return Ok(vec![]);
        }
        Ok(sqlx::query_as::<_, Attachment>(&format!(
            "SELECT {A_COLS} FROM attachments WHERE id = ANY($1)"
        ))
        .bind(ids)
        .fetch_all(&self.pool)
        .await?)
    }
    async fn list_by_uploader(&self, uploader_id: Uuid) -> AppResult<Vec<Attachment>> {
        Ok(sqlx::query_as::<_, Attachment>(&format!(
            "SELECT {A_COLS} FROM attachments WHERE uploader_id=$1 ORDER BY created_at ASC"
        ))
        .bind(uploader_id)
        .fetch_all(&self.pool)
        .await?)
    }
    async fn complete(&self, params: CompleteAttachmentParams) -> AppResult<Option<Attachment>> {
        let sql = format!("UPDATE attachments SET status='ready', object_key=$3, width=COALESCE($4,width), height=COALESCE($5,height), sha256=COALESCE($6,sha256), completed_at=$7 WHERE id=$1 AND uploader_id=$2 AND status='pending' RETURNING {A_COLS}");
        Ok(sqlx::query_as::<_, Attachment>(&sql)
            .bind(params.id)
            .bind(params.uploader_id)
            .bind(&params.object_key)
            .bind(params.width)
            .bind(params.height)
            .bind(params.sha256)
            .bind(params.now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn mark_deleted(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Attachment>> {
        let sql = format!(
            "UPDATE attachments SET status='deleted', deleted_at=$2 WHERE id=$1 RETURNING {A_COLS}"
        );
        Ok(sqlx::query_as::<_, Attachment>(&sql)
            .bind(id)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn mark_deleted_if_pending(
        &self,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<Attachment>> {
        let sql = format!(
            "UPDATE attachments SET status='deleted', deleted_at=$2 WHERE id=$1 AND status='pending' RETURNING {A_COLS}"
        );
        Ok(sqlx::query_as::<_, Attachment>(&sql)
            .bind(id)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn is_linked(&self, id: Uuid) -> AppResult<bool> {
        Ok(sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM message_attachments WHERE attachment_id=$1) OR EXISTS(SELECT 1 FROM moments_media WHERE attachment_id=$1)").bind(id).fetch_one(&self.pool).await?)
    }
    async fn is_visible_to_user(&self, attachment_id: Uuid, user_id: Uuid) -> AppResult<bool> {
        let visible: bool = sqlx::query_scalar(
            "SELECT EXISTS(
                SELECT 1 FROM attachments a
                WHERE a.id=$1 AND a.status='ready' AND a.deleted_at IS NULL
                  AND (a.uploader_id=$2 OR a.purpose='avatar')
                  AND NOT EXISTS (
                    SELECT 1 FROM message_attachments ma2
                    JOIN messages m2 ON m2.id=ma2.message_id
                    WHERE ma2.attachment_id=a.id AND m2.deleted_at IS NOT NULL
                  )
             ) OR EXISTS(
                SELECT 1 FROM message_attachments ma
                JOIN messages m ON m.id=ma.message_id
                JOIN conversation_members cm ON cm.conversation_id=m.conversation_id
                WHERE ma.attachment_id=$1 AND cm.user_id=$2 AND cm.left_at IS NULL
                  AND m.deleted_at IS NULL
             ) OR EXISTS(
                SELECT 1 FROM moments_media mm
                JOIN moments mo ON mo.id=mm.moment_id
                WHERE mm.attachment_id=$1 AND mo.deleted_at IS NULL AND (
                    mo.author_id=$2 OR mo.visibility='public' OR (
                        mo.visibility='friends' AND EXISTS (
                            SELECT 1 FROM friendships f
                            WHERE f.status='accepted' AND (
                                (f.requester_id=mo.author_id AND f.addressee_id=$2)
                                OR (f.addressee_id=mo.author_id AND f.requester_id=$2)
                            )
                        )
                    )
                )
             )",
        )
        .bind(attachment_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(visible)
    }

    async fn is_revoked_by_message(&self, attachment_id: Uuid) -> AppResult<bool> {
        let revoked: bool = sqlx::query_scalar(
            "SELECT EXISTS(
                SELECT 1 FROM message_attachments ma
                JOIN messages m ON m.id=ma.message_id
                WHERE ma.attachment_id=$1 AND m.deleted_at IS NOT NULL
             )",
        )
        .bind(attachment_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(revoked)
    }

    async fn list_expired_pending(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        Ok(sqlx::query_as::<_, Attachment>(&format!(
            "SELECT {A_COLS} FROM attachments WHERE status='pending' AND created_at < $1 ORDER BY created_at ASC LIMIT $2"
        ))
        .bind(created_before)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn list_unlinked_ready_message_attachments(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        Ok(sqlx::query_as::<_, Attachment>(&format!(
            "SELECT {A_COLS} FROM attachments a WHERE a.status='ready' AND a.purpose IN ('chat_image','chat_file') AND a.created_at < $1 AND NOT EXISTS (SELECT 1 FROM message_attachments ma JOIN messages m ON m.id=ma.message_id WHERE ma.attachment_id=a.id AND m.deleted_at IS NULL) ORDER BY a.created_at ASC LIMIT $2"
        ))
        .bind(created_before)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn list_unlinked_ready_aux_attachments(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        Ok(sqlx::query_as::<_, Attachment>(&format!(
            "SELECT {A_COLS} FROM attachments a WHERE a.status='ready' AND a.purpose IN ('avatar','moment_image') AND a.created_at < $1 AND NOT EXISTS (SELECT 1 FROM users u WHERE u.avatar_attachment_id=a.id OR u.avatar_url LIKE '%'||a.id::text||'%') AND NOT EXISTS (SELECT 1 FROM groups g WHERE g.avatar_attachment_id=a.id) AND NOT EXISTS (SELECT 1 FROM moments_media mm WHERE mm.attachment_id=a.id) AND NOT EXISTS (SELECT 1 FROM message_attachments ma WHERE ma.attachment_id=a.id) ORDER BY a.created_at ASC LIMIT $2"
        ))
        .bind(created_before)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }

    async fn list_non_pending_attachments_created_before(
        &self,
        created_before: DateTime<Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        Ok(sqlx::query_as::<_, Attachment>(&format!(
            "SELECT {A_COLS} FROM attachments WHERE status IN ('ready','deleted') AND created_at < $1 ORDER BY created_at ASC LIMIT $2"
        ))
        .bind(created_before)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?)
    }
}

#[async_trait]
impl MomentRepo for PgMomentRepo {
    async fn create_bundle(&self, bundle: NewMomentBundle) -> AppResult<Moment> {
        let mut tx = self.pool.begin().await?;
        let sql = format!("INSERT INTO moments (id, author_id, content, visibility, media_count, like_count, comment_count, created_at, updated_at, deleted_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) RETURNING {MO_COLS}");
        let saved = sqlx::query_as::<_, Moment>(&sql)
            .bind(bundle.moment.id)
            .bind(bundle.moment.author_id)
            .bind(&bundle.moment.content)
            .bind(bundle.moment.visibility)
            .bind(bundle.moment.media_count)
            .bind(bundle.moment.like_count)
            .bind(bundle.moment.comment_count)
            .bind(bundle.moment.created_at)
            .bind(bundle.moment.updated_at)
            .bind(bundle.moment.deleted_at)
            .fetch_one(&mut *tx)
            .await?;
        for m in bundle.media {
            let sql = "INSERT INTO moments_media (id, moment_id, attachment_id, position, width, height, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7)".to_string();
            sqlx::query(&sql)
                .bind(m.id)
                .bind(m.moment_id)
                .bind(m.attachment_id)
                .bind(m.position)
                .bind(m.width)
                .bind(m.height)
                .bind(m.created_at)
                .execute(&mut *tx)
                .await
                .map_err(|e| map_unique(e, "conflict", "attachment already used"))?;
        }
        insert_sync_tx(&mut tx, &bundle.sync_events, bundle.moment.created_at).await?;
        tx.commit().await?;
        Ok(saved)
    }
    async fn find_moment(&self, id: Uuid) -> AppResult<Option<Moment>> {
        Ok(sqlx::query_as::<_, Moment>(&format!(
            "SELECT {MO_COLS} FROM moments WHERE id=$1 AND deleted_at IS NULL"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn soft_delete_moment(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Moment>> {
        Ok(sqlx::query_as::<_, Moment>(&format!("UPDATE moments SET deleted_at=$2, updated_at=$2 WHERE id=$1 AND deleted_at IS NULL RETURNING {MO_COLS}")).bind(id).bind(now).fetch_optional(&self.pool).await?)
    }
    async fn list_feed(
        &self,
        viewer_id: Uuid,
        friend_ids: &[Uuid],
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> AppResult<Vec<Moment>> {
        let (c_at, c_id) = match cursor {
            Some((a, b)) => (Some(a), Some(b)),
            None => (None, None),
        };
        let sql = format!("SELECT {MO_COLS} FROM moments WHERE deleted_at IS NULL AND ($2::timestamptz IS NULL OR (created_at, id) < ($2, $3)) AND (author_id=$1 OR visibility='public' OR (visibility='friends' AND author_id = ANY($4))) ORDER BY created_at DESC, id DESC LIMIT $5");
        Ok(sqlx::query_as::<_, Moment>(&sql)
            .bind(viewer_id)
            .bind(c_at)
            .bind(c_id)
            .bind(friend_ids)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn list_user_moments(
        &self,
        author_id: Uuid,
        viewer_id: Uuid,
        is_friend: bool,
        cursor: Option<(DateTime<Utc>, Uuid)>,
        limit: i64,
    ) -> AppResult<Vec<Moment>> {
        let (c_at, c_id) = match cursor {
            Some((a, b)) => (Some(a), Some(b)),
            None => (None, None),
        };
        let sql = format!("SELECT {MO_COLS} FROM moments WHERE deleted_at IS NULL AND author_id=$1 AND ($3::timestamptz IS NULL OR (created_at, id) < ($3, $4)) AND ($1=$2 OR visibility='public' OR ($5 = true AND visibility='friends')) ORDER BY created_at DESC, id DESC LIMIT $6");
        Ok(sqlx::query_as::<_, Moment>(&sql)
            .bind(author_id)
            .bind(viewer_id)
            .bind(c_at)
            .bind(c_id)
            .bind(is_friend)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn list_media_for_moments(&self, moment_ids: &[Uuid]) -> AppResult<Vec<MomentMedia>> {
        if moment_ids.is_empty() {
            return Ok(vec![]);
        }
        Ok(sqlx::query_as::<_, MomentMedia>(&format!("SELECT {MM_COLS} FROM moments_media WHERE moment_id = ANY($1) ORDER BY moment_id, position")).bind(moment_ids).fetch_all(&self.pool).await?)
    }
    async fn like(&self, moment_id: Uuid, user_id: Uuid, now: DateTime<Utc>) -> AppResult<bool> {
        let mut tx = self.pool.begin().await?;
        let r = sqlx::query("INSERT INTO moment_likes (moment_id, user_id, created_at) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING").bind(moment_id).bind(user_id).bind(now).execute(&mut *tx).await?;
        if r.rows_affected() > 0 {
            sqlx::query("UPDATE moments SET like_count = like_count + 1 WHERE id=$1")
                .bind(moment_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(r.rows_affected() > 0)
    }
    async fn unlike(&self, moment_id: Uuid, user_id: Uuid) -> AppResult<bool> {
        let mut tx = self.pool.begin().await?;
        let r = sqlx::query("DELETE FROM moment_likes WHERE moment_id=$1 AND user_id=$2")
            .bind(moment_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        if r.rows_affected() > 0 {
            sqlx::query("UPDATE moments SET like_count = GREATEST(like_count - 1, 0) WHERE id=$1")
                .bind(moment_id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(r.rows_affected() > 0)
    }
    async fn has_liked(&self, moment_id: Uuid, user_id: Uuid) -> AppResult<bool> {
        Ok(sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM moment_likes WHERE moment_id=$1 AND user_id=$2)",
        )
        .bind(moment_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?)
    }
    async fn list_likers(
        &self,
        moment_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<User>, bool)> {
        let sql = "SELECT u.id, u.zak_id, u.username, u.email, u.password_hash, u.display_name, u.avatar_attachment_id, u.avatar_url, u.bio, u.is_virtual, u.owner_id, u.is_elite, u.last_active_at, u.created_at, u.updated_at, u.deleted_at FROM moment_likes l JOIN users u ON u.id=l.user_id WHERE l.moment_id=$1 ORDER BY l.created_at DESC, l.user_id LIMIT $2 OFFSET $3".to_string();
        let mut rows = sqlx::query_as::<_, User>(&sql)
            .bind(moment_id)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn create_comment(&self, c: MomentComment) -> AppResult<MomentComment> {
        let mut tx = self.pool.begin().await?;
        let sql = format!("INSERT INTO moment_comments (id, moment_id, author_id, reply_to_comment_id, content, created_at, deleted_at) VALUES ($1,$2,$3,$4,$5,$6,$7) RETURNING {MC_COLS}");
        let saved = sqlx::query_as::<_, MomentComment>(&sql)
            .bind(c.id)
            .bind(c.moment_id)
            .bind(c.author_id)
            .bind(c.reply_to_comment_id)
            .bind(&c.content)
            .bind(c.created_at)
            .bind(c.deleted_at)
            .fetch_one(&mut *tx)
            .await?;
        sqlx::query("UPDATE moments SET comment_count = comment_count + 1 WHERE id=$1")
            .bind(c.moment_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(saved)
    }
    async fn find_comment(&self, id: Uuid) -> AppResult<Option<MomentComment>> {
        Ok(sqlx::query_as::<_, MomentComment>(&format!(
            "SELECT {MC_COLS} FROM moment_comments WHERE id=$1"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_comments(
        &self,
        moment_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<Vec<MomentComment>> {
        let sql = format!("SELECT {MC_COLS} FROM moment_comments WHERE moment_id=$1 AND deleted_at IS NULL ORDER BY created_at ASC, id ASC LIMIT $2 OFFSET $3");
        Ok(sqlx::query_as::<_, MomentComment>(&sql)
            .bind(moment_id)
            .bind(limit)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn soft_delete_comment(
        &self,
        moment_id: Uuid,
        id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<MomentComment>> {
        let mut tx = self.pool.begin().await?;
        let sql = format!("UPDATE moment_comments SET deleted_at=$3 WHERE id=$2 AND moment_id=$1 AND deleted_at IS NULL RETURNING {MC_COLS}");
        let row = sqlx::query_as::<_, MomentComment>(&sql)
            .bind(moment_id)
            .bind(id)
            .bind(now)
            .fetch_optional(&mut *tx)
            .await?;
        if row.is_some() {
            sqlx::query(
                "UPDATE moments SET comment_count = GREATEST(comment_count - 1, 0) WHERE id=$1",
            )
            .bind(moment_id)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(row)
    }
}

#[derive(FromRow)]
struct VcRow {
    id: Uuid,
    zak_id: String,
    username: Option<String>,
    email: Option<String>,
    password_hash: Option<String>,
    display_name: String,
    avatar_attachment_id: Option<Uuid>,
    avatar_url: Option<String>,
    bio: String,
    is_virtual: bool,
    owner_id: Option<Uuid>,
    is_elite: bool,
    last_active_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    deleted_at: Option<DateTime<Utc>>,
    vc_persona: String,
    distilled_persona: Option<String>,
    tagline: String,
    greeting: String,
    group_reply_mode: crate::models::group::GroupReplyMode,
    sandbox_image: Option<String>,
    network_allowlist: Vec<String>,
    vc_created_at: DateTime<Utc>,
    vc_updated_at: DateTime<Utc>,
}

fn vc_pair(r: VcRow) -> (User, VirtualContact) {
    (
        User {
            id: r.id,
            zak_id: r.zak_id,
            username: r.username,
            email: r.email,
            password_hash: r.password_hash,
            display_name: r.display_name,
            avatar_attachment_id: r.avatar_attachment_id,
            avatar_url: r.avatar_url,
            bio: r.bio,
            is_virtual: r.is_virtual,
            owner_id: r.owner_id,
            is_elite: r.is_elite,
            token_version: 0,
            last_active_at: r.last_active_at,
            created_at: r.created_at,
            updated_at: r.updated_at,
            deleted_at: r.deleted_at,
        },
        VirtualContact {
            user_id: r.id,
            persona: r.vc_persona,
            distilled_persona: r.distilled_persona,
            tagline: r.tagline,
            greeting: r.greeting,
            group_reply_mode: r.group_reply_mode,
            sandbox_image: r.sandbox_image,
            network_allowlist: r.network_allowlist,
            created_at: r.vc_created_at,
            updated_at: r.vc_updated_at,
        },
    )
}
const VC_SELECT: &str = "SELECT u.id, u.zak_id, u.username, u.email, u.password_hash, u.display_name, u.avatar_attachment_id, u.avatar_url, u.bio, u.is_virtual, u.owner_id, u.is_elite, u.last_active_at, u.created_at, u.updated_at, u.deleted_at, v.persona AS vc_persona, v.distilled_persona, v.tagline, v.greeting, v.group_reply_mode, v.sandbox_image, v.network_allowlist, v.created_at AS vc_created_at, v.updated_at AS vc_updated_at FROM virtual_contacts v JOIN users u ON u.id=v.user_id";

#[async_trait]
impl VirtualContactRepo for PgVirtualContactRepo {
    async fn create_bundle(&self, b: NewVirtualContactBundle) -> AppResult<()> {
        let mut tx = self.pool.begin().await?;
        let usql = "INSERT INTO users (id, zak_id, username, email, password_hash, display_name, avatar_attachment_id, avatar_url, bio, is_virtual, owner_id, is_elite, token_version, last_active_at, created_at, updated_at, deleted_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)".to_string();
        sqlx::query(&usql)
            .bind(b.user.id)
            .bind(&b.user.zak_id)
            .bind(&b.user.username)
            .bind(&b.user.email)
            .bind(&b.user.password_hash)
            .bind(&b.user.display_name)
            .bind(b.user.avatar_attachment_id)
            .bind(&b.user.avatar_url)
            .bind(&b.user.bio)
            .bind(b.user.is_virtual)
            .bind(b.user.owner_id)
            .bind(b.user.is_elite)
            .bind(b.user.token_version)
            .bind(b.user.last_active_at)
            .bind(b.user.created_at)
            .bind(b.user.updated_at)
            .bind(b.user.deleted_at)
            .execute(&mut *tx)
            .await
            .map_err(|e| map_unique(e, "zak_id_taken", "zak_id 已被占用"))?;
        sqlx::query("INSERT INTO virtual_contacts (user_id, persona, distilled_persona, tagline, greeting, group_reply_mode, sandbox_image, network_allowlist, created_at, updated_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)")
            .bind(b.contact.user_id).bind(&b.contact.persona).bind(&b.contact.distilled_persona).bind(&b.contact.tagline).bind(&b.contact.greeting).bind(b.contact.group_reply_mode).bind(&b.contact.sandbox_image).bind(&b.contact.network_allowlist).bind(b.contact.created_at).bind(b.contact.updated_at).execute(&mut *tx).await?;
        let psql = format!(
            "INSERT INTO virtual_contact_policies ({POL_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)"
        );
        sqlx::query(&psql)
            .bind(b.default_policy.id)
            .bind(b.default_policy.contact_id)
            .bind(b.default_policy.scope)
            .bind(b.default_policy.friend_user_id)
            .bind(b.default_policy.auto_reply)
            .bind(b.default_policy.allow_tools)
            .bind(b.default_policy.auto_accept_friends)
            .bind(b.default_policy.auto_distill)
            .bind(b.default_policy.updated_by)
            .bind(b.default_policy.created_at)
            .bind(b.default_policy.updated_at)
            .execute(&mut *tx)
            .await?;
        let fsql =
            format!("INSERT INTO friendships ({FR_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)");
        sqlx::query(&fsql)
            .bind(b.friendship.id)
            .bind(b.friendship.requester_id)
            .bind(b.friendship.addressee_id)
            .bind(b.friendship.status)
            .bind(&b.friendship.message)
            .bind(b.friendship.auto_accepted)
            .bind(b.friendship.created_at)
            .bind(b.friendship.updated_at)
            .bind(b.friendship.responded_at)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
    async fn find_virtual_contact(
        &self,
        contact_id: Uuid,
    ) -> AppResult<Option<(User, VirtualContact)>> {
        Ok(sqlx::query_as::<_, VcRow>(&format!(
            "{VC_SELECT} WHERE v.user_id=$1 AND u.is_virtual=true"
        ))
        .bind(contact_id)
        .fetch_optional(&self.pool)
        .await?
        .map(vc_pair))
    }
    async fn list_owned(
        &self,
        owner_id: Uuid,
        include_deleted: bool,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(User, VirtualContact)>, bool)> {
        let sql = format!("{VC_SELECT} WHERE u.owner_id=$1 AND u.is_virtual=true AND ($2 = true OR u.deleted_at IS NULL) ORDER BY u.created_at DESC, u.id DESC LIMIT $3 OFFSET $4");
        let mut rows = sqlx::query_as::<_, VcRow>(&sql)
            .bind(owner_id)
            .bind(include_deleted)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows.into_iter().map(vc_pair).collect(), has_more))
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
        let mut tx = self.pool.begin().await?;
        let u = sqlx::query_scalar::<_, Uuid>("UPDATE users SET display_name=$2, avatar_attachment_id=$3, bio=$4, updated_at=$5 WHERE id=$1 AND is_virtual=true AND deleted_at IS NULL RETURNING id").bind(contact_id).bind(&display_name).bind(avatar_attachment_id).bind(&bio).bind(now).fetch_optional(&mut *tx).await?;
        if u.is_none() {
            tx.rollback().await?;
            return Ok(None);
        }
        sqlx::query("UPDATE virtual_contacts SET persona=$2, tagline=$3, greeting=$4, group_reply_mode=$5, updated_at=$6 WHERE user_id=$1").bind(contact_id).bind(&persona).bind(&tagline).bind(&greeting).bind(group_reply_mode).bind(now).execute(&mut *tx).await?;
        tx.commit().await?;
        self.find_virtual_contact(contact_id).await
    }
    async fn soft_delete_virtual_contact(
        &self,
        contact_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<bool> {
        let mut tx = self.pool.begin().await?;
        let u = sqlx::query_scalar::<_, Uuid>("UPDATE users SET deleted_at=$2, updated_at=$2 WHERE id=$1 AND is_virtual=true AND deleted_at IS NULL RETURNING id").bind(contact_id).bind(now).fetch_optional(&mut *tx).await?;
        if u.is_none() {
            tx.rollback().await?;
            return Ok(false);
        }
        sqlx::query("UPDATE vc_triggers SET status='cancelled', error_code='virtual_contact_deleted', updated_at=$2 WHERE contact_id=$1 AND status IN ('queued','running')").bind(contact_id).bind(now).execute(&mut *tx).await?;
        sqlx::query("UPDATE vc_runs SET status='cancelled', error_code='virtual_contact_deleted', finished_at=$2 WHERE contact_id=$1 AND status IN ('pending','running')").bind(contact_id).bind(now).execute(&mut *tx).await?;
        sqlx::query("UPDATE sandbox_sessions SET status='removed', stop_reason='contact_deleted', stopped_at=$2, updated_at=$2 WHERE contact_id=$1 AND status <> 'removed'").bind(contact_id).bind(now).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok(true)
    }
    async fn list_policies(&self, contact_id: Uuid) -> AppResult<Vec<VirtualContactPolicy>> {
        Ok(sqlx::query_as::<_, VirtualContactPolicy>(&format!("SELECT {POL_COLS} FROM virtual_contact_policies WHERE contact_id=$1 ORDER BY scope, friend_user_id")).bind(contact_id).fetch_all(&self.pool).await?)
    }
    async fn upsert_policy(&self, p: VirtualContactPolicy) -> AppResult<VirtualContactPolicy> {
        let sql = format!("INSERT INTO virtual_contact_policies ({POL_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) ON CONFLICT (contact_id, scope, friend_user_id) WHERE false DO NOTHING");
        let _ = sql;
        // Partial unique indexes require manual upsert.
        let existing = sqlx::query_scalar::<_, Uuid>("SELECT id FROM virtual_contact_policies WHERE contact_id=$1 AND scope=$2 AND friend_user_id IS NOT DISTINCT FROM $3").bind(p.contact_id).bind(p.scope).bind(p.friend_user_id).fetch_optional(&self.pool).await?;
        if let Some(id) = existing {
            let sql = format!("UPDATE virtual_contact_policies SET auto_reply=$2, allow_tools=$3, auto_accept_friends=$4, auto_distill=$5, updated_by=$6, updated_at=$7 WHERE id=$1 RETURNING {POL_COLS}");
            return Ok(sqlx::query_as::<_, VirtualContactPolicy>(&sql)
                .bind(id)
                .bind(p.auto_reply)
                .bind(p.allow_tools)
                .bind(p.auto_accept_friends)
                .bind(p.auto_distill)
                .bind(p.updated_by)
                .bind(p.updated_at)
                .fetch_one(&self.pool)
                .await?);
        }
        let sql = format!("INSERT INTO virtual_contact_policies ({POL_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING {POL_COLS}");
        Ok(sqlx::query_as::<_, VirtualContactPolicy>(&sql)
            .bind(p.id)
            .bind(p.contact_id)
            .bind(p.scope)
            .bind(p.friend_user_id)
            .bind(p.auto_reply)
            .bind(p.allow_tools)
            .bind(p.auto_accept_friends)
            .bind(p.auto_distill)
            .bind(p.updated_by)
            .bind(p.created_at)
            .bind(p.updated_at)
            .fetch_one(&self.pool)
            .await?)
    }
    async fn delete_friend_policy(
        &self,
        contact_id: Uuid,
        friend_user_id: Uuid,
    ) -> AppResult<bool> {
        let r = sqlx::query("DELETE FROM virtual_contact_policies WHERE contact_id=$1 AND scope='friend' AND friend_user_id=$2").bind(contact_id).bind(friend_user_id).execute(&self.pool).await?;
        Ok(r.rows_affected() > 0)
    }
    async fn list_memories(
        &self,
        contact_id: Uuid,
        source: Option<MemorySource>,
        query: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Memory>, bool)> {
        let sql = format!("SELECT {MEM_COLS} FROM memories WHERE contact_id=$1 AND ($2::memory_source IS NULL OR source=$2) AND ($3::text IS NULL OR content ILIKE '%' || $3 || '%') ORDER BY importance DESC, created_at DESC, id DESC LIMIT $4 OFFSET $5");
        let mut rows = sqlx::query_as::<_, Memory>(&sql)
            .bind(contact_id)
            .bind(source)
            .bind(
                query
                    .map(|q| q.trim().to_string())
                    .filter(|q| !q.is_empty()),
            )
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn find_memory_by_hash(
        &self,
        contact_id: Uuid,
        content_hash: &str,
    ) -> AppResult<Option<Memory>> {
        Ok(sqlx::query_as::<_, Memory>(&format!(
            "SELECT {MEM_COLS} FROM memories WHERE contact_id=$1 AND content_hash=$2"
        ))
        .bind(contact_id)
        .bind(content_hash)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn insert_memory(&self, m: Memory) -> AppResult<Memory> {
        let sql = format!("INSERT INTO memories ({MEM_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) RETURNING {MEM_COLS}");
        sqlx::query_as::<_, Memory>(&sql)
            .bind(m.id)
            .bind(m.contact_id)
            .bind(&m.content)
            .bind(&m.content_hash)
            .bind(m.source)
            .bind(m.importance)
            .bind(m.source_message_id)
            .bind(m.source_conversation_id)
            .bind(m.source_group_id)
            .bind(m.created_by)
            .bind(m.created_at)
            .bind(m.updated_at)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| map_unique(e, "conflict", "memory already exists"))
    }
    async fn delete_memory(&self, contact_id: Uuid, memory_id: Uuid) -> AppResult<bool> {
        let r = sqlx::query("DELETE FROM memories WHERE contact_id=$1 AND id=$2")
            .bind(contact_id)
            .bind(memory_id)
            .execute(&self.pool)
            .await?;
        Ok(r.rows_affected() > 0)
    }
    async fn clear_memories(
        &self,
        contact_id: Uuid,
        source: Option<MemorySource>,
    ) -> AppResult<u64> {
        let r = sqlx::query(
            "DELETE FROM memories WHERE contact_id=$1 AND ($2::memory_source IS NULL OR source=$2)",
        )
        .bind(contact_id)
        .bind(source)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected())
    }
    async fn list_memories_for_context(
        &self,
        contact_id: Uuid,
        limit: i64,
    ) -> AppResult<Vec<Memory>> {
        // Creator-authored/manual memories first; AI-generated memories are
        // still included but never crowd out creator memories (and are
        // source-labelled in prompts).
        Ok(sqlx::query_as::<_, Memory>(&format!("SELECT {MEM_COLS} FROM memories WHERE contact_id=$1 ORDER BY (source = 'ai') ASC, importance DESC, created_at DESC, id DESC LIMIT $2")).bind(contact_id).bind(limit).fetch_all(&self.pool).await?)
    }
    async fn list_impersonation_memories(&self, contact_id: Uuid) -> AppResult<Vec<Memory>> {
        Ok(sqlx::query_as::<_, Memory>(&format!(
            "SELECT {MEM_COLS} FROM memories WHERE contact_id=$1 AND source='impersonation' ORDER BY created_at ASC, id ASC"
        ))
        .bind(contact_id)
        .fetch_all(&self.pool)
        .await?)
    }
    async fn prune_memories(
        &self,
        contact_id: Uuid,
        source: MemorySource,
        keep: i64,
    ) -> AppResult<u64> {
        let keep = keep.max(1);
        let r = sqlx::query(
            "DELETE FROM memories WHERE contact_id=$1 AND source=$2 AND id NOT IN (
                SELECT id FROM memories WHERE contact_id=$1 AND source=$2
                ORDER BY updated_at DESC, created_at DESC, id DESC LIMIT $3
            )",
        )
        .bind(contact_id)
        .bind(source)
        .bind(keep)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected())
    }
    async fn create_distillation(&self, d: PersonaDistillation) -> AppResult<PersonaDistillation> {
        let sql = format!("INSERT INTO persona_distillations ({DIS_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18) RETURNING {DIS_COLS}");
        Ok(sqlx::query_as::<_, PersonaDistillation>(&sql)
            .bind(d.id)
            .bind(d.contact_id)
            .bind(d.requested_by)
            .bind(&d.mode)
            .bind(d.status)
            .bind(d.message_count)
            .bind(&d.sample_hash)
            .bind(&d.result_persona)
            .bind(&d.error_code)
            .bind(d.applied_at)
            .bind(d.applied_by)
            .bind(d.created_at)
            .bind(d.started_at)
            .bind(d.finished_at)
            .bind(&d.trigger_source)
            .bind(&d.provider)
            .bind(&d.model)
            .bind(d.attempt_count)
            .fetch_one(&self.pool)
            .await?)
    }
    async fn find_distillation(
        &self,
        contact_id: Uuid,
        distillation_id: Uuid,
    ) -> AppResult<Option<PersonaDistillation>> {
        Ok(sqlx::query_as::<_, PersonaDistillation>(&format!(
            "SELECT {DIS_COLS} FROM persona_distillations WHERE contact_id=$1 AND id=$2"
        ))
        .bind(contact_id)
        .bind(distillation_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_distillations(
        &self,
        contact_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<PersonaDistillation>, bool)> {
        let sql = format!("SELECT {DIS_COLS} FROM persona_distillations WHERE contact_id=$1 ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3");
        let mut rows = sqlx::query_as::<_, PersonaDistillation>(&sql)
            .bind(contact_id)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn apply_distillation(
        &self,
        contact_id: Uuid,
        distillation_id: Uuid,
        applied_by: Uuid,
        new_distilled_persona: Option<String>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<PersonaDistillation>> {
        let mut tx = self.pool.begin().await?;
        let sql = format!("UPDATE persona_distillations SET applied_at=$3, applied_by=$4 WHERE contact_id=$1 AND id=$2 RETURNING {DIS_COLS}");
        let row = sqlx::query_as::<_, PersonaDistillation>(&sql)
            .bind(contact_id)
            .bind(distillation_id)
            .bind(now)
            .bind(applied_by)
            .fetch_optional(&mut *tx)
            .await?;
        if let (Some(_), Some(persona)) = (&row, new_distilled_persona) {
            sqlx::query(
                "UPDATE virtual_contacts SET distilled_persona=$2, updated_at=$3 WHERE user_id=$1",
            )
            .bind(contact_id)
            .bind(persona)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(row)
    }
    async fn has_running_distillation(&self, contact_id: Uuid) -> AppResult<bool> {
        Ok(sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM persona_distillations WHERE contact_id=$1 AND status IN ('pending','running'))").bind(contact_id).fetch_one(&self.pool).await?)
    }
    async fn claim_pending_distillations(
        &self,
        limit: i64,
        now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
    ) -> AppResult<Vec<PersonaDistillation>> {
        let returning = DIS_COLS
            .split(", ")
            .map(|c| format!("d.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("WITH claimed AS (SELECT id FROM persona_distillations WHERE status='pending' OR (status='running' AND (started_at IS NULL OR started_at < $2)) ORDER BY created_at ASC, id ASC LIMIT $3 FOR UPDATE SKIP LOCKED) UPDATE persona_distillations d SET status='running', started_at=$1 FROM claimed c WHERE d.id=c.id RETURNING {returning}");
        Ok(sqlx::query_as::<_, PersonaDistillation>(&sql)
            .bind(now)
            .bind(stale_before)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn save_distillation(
        &self,
        d: PersonaDistillation,
    ) -> AppResult<Option<PersonaDistillation>> {
        let sql = format!("UPDATE persona_distillations SET mode=$2, status=$3, message_count=$4, sample_hash=$5, result_persona=$6, error_code=$7, applied_at=$8, applied_by=$9, started_at=$10, finished_at=$11, trigger_source=$12, provider=$13, model=$14, attempt_count=$15 WHERE id=$1 RETURNING {DIS_COLS}");
        Ok(sqlx::query_as::<_, PersonaDistillation>(&sql)
            .bind(d.id)
            .bind(&d.mode)
            .bind(d.status)
            .bind(d.message_count)
            .bind(&d.sample_hash)
            .bind(&d.result_persona)
            .bind(&d.error_code)
            .bind(d.applied_at)
            .bind(d.applied_by)
            .bind(d.started_at)
            .bind(d.finished_at)
            .bind(&d.trigger_source)
            .bind(&d.provider)
            .bind(&d.model)
            .bind(d.attempt_count)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn upsert_distill_job(&self, job: PersonaDistillJob) -> AppResult<PersonaDistillJob> {
        let sql = format!(
            "INSERT INTO vc_persona_distill_jobs ({DISTILL_JOB_COLS}) VALUES ($1,$2,$3,$4,$5)              ON CONFLICT (contact_id) DO UPDATE SET owner_id=EXCLUDED.owner_id, due_at=EXCLUDED.due_at, updated_at=EXCLUDED.updated_at              RETURNING {DISTILL_JOB_COLS}"
        );
        Ok(sqlx::query_as::<_, PersonaDistillJob>(&sql)
            .bind(job.contact_id)
            .bind(job.owner_id)
            .bind(job.due_at)
            .bind(job.created_at)
            .bind(job.updated_at)
            .fetch_one(&self.pool)
            .await?)
    }
    async fn claim_due_distill_jobs(
        &self,
        limit: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<PersonaDistillJob>> {
        let returning = DISTILL_JOB_COLS
            .split(", ")
            .map(|c| format!("j.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "WITH due AS (SELECT contact_id FROM vc_persona_distill_jobs WHERE due_at <= $2              ORDER BY due_at ASC, contact_id ASC LIMIT $3 FOR UPDATE SKIP LOCKED)              DELETE FROM vc_persona_distill_jobs j USING due WHERE j.contact_id = due.contact_id RETURNING {returning}"
        );
        Ok(sqlx::query_as::<_, PersonaDistillJob>(&sql)
            .bind(now)
            .bind(now)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn delete_distill_job(&self, contact_id: Uuid) -> AppResult<bool> {
        let res = sqlx::query("DELETE FROM vc_persona_distill_jobs WHERE contact_id=$1")
            .bind(contact_id)
            .execute(&self.pool)
            .await?;
        Ok(res.rows_affected() > 0)
    }
    async fn insert_trigger(&self, t: VcTrigger) -> AppResult<VcTrigger> {
        let sql = format!("INSERT INTO vc_triggers ({TRG_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) ON CONFLICT (trigger_message_id, contact_id) DO NOTHING RETURNING {TRG_COLS}");
        if let Some(saved) = sqlx::query_as::<_, VcTrigger>(&sql)
            .bind(t.id)
            .bind(t.contact_id)
            .bind(t.conversation_id)
            .bind(t.group_id)
            .bind(t.trigger_message_id)
            .bind(t.sender_id)
            .bind(t.status)
            .bind(&t.skip_reason)
            .bind(t.run_id)
            .bind(t.attempt)
            .bind(&t.error_code)
            .bind(t.available_at)
            .bind(t.created_at)
            .bind(t.updated_at)
            .fetch_optional(&self.pool)
            .await?
        {
            return Ok(saved);
        }
        Ok(sqlx::query_as::<_, VcTrigger>(&format!(
            "SELECT {TRG_COLS} FROM vc_triggers WHERE trigger_message_id=$1 AND contact_id=$2"
        ))
        .bind(t.trigger_message_id)
        .bind(t.contact_id)
        .fetch_one(&self.pool)
        .await?)
    }
    async fn claim_triggers(
        &self,
        limit: i64,
        now: DateTime<Utc>,
        stale_before: DateTime<Utc>,
        max_attempts: i32,
    ) -> AppResult<Vec<VcTrigger>> {
        // Fail exhausted triggers (stale running or due queued) so lock-timeout
        // reclaims cannot loop past max_attempts.
        sqlx::query("UPDATE vc_triggers SET status='failed', skip_reason=COALESCE(skip_reason,'max_attempts_exceeded'), error_code=COALESCE(error_code,'max_attempts_exceeded'), updated_at=$1 WHERE attempt >= $3 AND ((status='running' AND updated_at < $2) OR (status='queued' AND available_at <= $1))")
            .bind(now)
            .bind(stale_before)
            .bind(max_attempts)
            .execute(&self.pool)
            .await?;
        let returning = TRG_COLS
            .split(", ")
            .map(|c| format!("t.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("WITH claimed AS (SELECT id FROM vc_triggers WHERE attempt < $4 AND ((status='queued' AND available_at <= $1) OR (status='running' AND updated_at < $2)) ORDER BY available_at ASC, created_at ASC LIMIT $3 FOR UPDATE SKIP LOCKED) UPDATE vc_triggers t SET status='running', attempt=t.attempt+1, updated_at=$1 FROM claimed c WHERE t.id=c.id RETURNING {returning}");
        Ok(sqlx::query_as::<_, VcTrigger>(&sql)
            .bind(now)
            .bind(stale_before)
            .bind(limit)
            .bind(max_attempts)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn claim_pending_for_conversation(
        &self,
        contact_id: Uuid,
        conversation_id: Uuid,
        limit: i64,
        now: DateTime<Utc>,
    ) -> AppResult<Vec<VcTrigger>> {
        let returning = TRG_COLS
            .split(", ")
            .map(|c| format!("t.{c}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!("WITH claimed AS (SELECT id FROM vc_triggers WHERE contact_id=$1 AND conversation_id=$2 AND status='queued' AND available_at <= $3 ORDER BY created_at ASC, id ASC LIMIT $4 FOR UPDATE SKIP LOCKED) UPDATE vc_triggers t SET status='running', attempt=t.attempt+1, updated_at=$3 FROM claimed c WHERE t.id=c.id RETURNING {returning}");
        Ok(sqlx::query_as::<_, VcTrigger>(&sql)
            .bind(contact_id)
            .bind(conversation_id)
            .bind(now)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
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
        let sql = format!("UPDATE vc_triggers SET status=$2, skip_reason=$3, run_id=COALESCE($4, run_id), error_code=$5, updated_at=$6 WHERE id=$1 RETURNING {TRG_COLS}");
        Ok(sqlx::query_as::<_, VcTrigger>(&sql)
            .bind(id)
            .bind(status)
            .bind(skip_reason)
            .bind(run_id)
            .bind(error_code)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn requeue_trigger(
        &self,
        id: Uuid,
        error_code: &str,
        available_at: DateTime<Utc>,
        now: DateTime<Utc>,
    ) -> AppResult<Option<VcTrigger>> {
        let sql = format!("UPDATE vc_triggers SET status='queued', error_code=$2, available_at=$3, updated_at=$4 WHERE id=$1 RETURNING {TRG_COLS}");
        Ok(sqlx::query_as::<_, VcTrigger>(&sql)
            .bind(id)
            .bind(error_code)
            .bind(available_at)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn list_triggers_for_contact(
        &self,
        contact_id: Uuid,
        limit: i64,
    ) -> AppResult<Vec<VcTrigger>> {
        Ok(sqlx::query_as::<_, VcTrigger>(&format!("SELECT {TRG_COLS} FROM vc_triggers WHERE contact_id=$1 ORDER BY created_at DESC, id DESC LIMIT $2")).bind(contact_id).bind(limit).fetch_all(&self.pool).await?)
    }
    async fn create_run(&self, r: VcRun) -> AppResult<VcRun> {
        let sql = format!("INSERT INTO vc_runs ({RUN_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18) RETURNING {RUN_COLS}");
        sqlx::query_as::<_, VcRun>(&sql)
            .bind(r.id)
            .bind(r.contact_id)
            .bind(r.conversation_id)
            .bind(r.group_id)
            .bind(&r.trigger_message_ids)
            .bind(r.status)
            .bind(r.allow_tools_snapshot)
            .bind(r.auto_reply_snapshot)
            .bind(r.group_reply_mode_snapshot)
            .bind(&r.model)
            .bind(r.prompt_tokens)
            .bind(r.completion_tokens)
            .bind(r.output_message_id)
            .bind(&r.error_code)
            .bind(&r.error_message)
            .bind(r.created_at)
            .bind(r.started_at)
            .bind(r.finished_at)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| map_unique(e, "run_not_finished", "contact already has a running run"))
    }
    async fn save_run(&self, r: VcRun) -> AppResult<Option<VcRun>> {
        let sql = format!("UPDATE vc_runs SET status=$2, model=$3, prompt_tokens=$4, completion_tokens=$5, output_message_id=$6, error_code=$7, error_message=$8, started_at=$9, finished_at=$10 WHERE id=$1 RETURNING {RUN_COLS}");
        Ok(sqlx::query_as::<_, VcRun>(&sql)
            .bind(r.id)
            .bind(r.status)
            .bind(&r.model)
            .bind(r.prompt_tokens)
            .bind(r.completion_tokens)
            .bind(r.output_message_id)
            .bind(&r.error_code)
            .bind(&r.error_message)
            .bind(r.started_at)
            .bind(r.finished_at)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn find_run(&self, contact_id: Uuid, run_id: Uuid) -> AppResult<Option<VcRun>> {
        Ok(sqlx::query_as::<_, VcRun>(&format!(
            "SELECT {RUN_COLS} FROM vc_runs WHERE contact_id=$1 AND id=$2"
        ))
        .bind(contact_id)
        .bind(run_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_runs(
        &self,
        contact_id: Uuid,
        status: Option<VcRunStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<VcRun>, bool)> {
        let sql = format!("SELECT {RUN_COLS} FROM vc_runs WHERE contact_id=$1 AND ($2::vc_run_status IS NULL OR status=$2) ORDER BY created_at DESC, id DESC LIMIT $3 OFFSET $4");
        let mut rows = sqlx::query_as::<_, VcRun>(&sql)
            .bind(contact_id)
            .bind(status)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn append_run_event(
        &self,
        run_id: Uuid,
        kind: VcRunEventKind,
        payload: Value,
        now: DateTime<Utc>,
    ) -> AppResult<VcRunEvent> {
        let mut tx = self.pool.begin().await?;
        let seq = sqlx::query_scalar::<_, i32>(
            "SELECT COALESCE(MAX(seq),0) + 1 FROM vc_run_events WHERE run_id=$1",
        )
        .bind(run_id)
        .fetch_one(&mut *tx)
        .await?;
        let sql = format!(
            "INSERT INTO vc_run_events ({EV_COLS}) VALUES ($1,$2,$3,$4,$5) RETURNING {EV_COLS}"
        );
        let row = sqlx::query_as::<_, VcRunEvent>(&sql)
            .bind(run_id)
            .bind(seq)
            .bind(kind)
            .bind(&payload)
            .bind(now)
            .fetch_one(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(row)
    }
    async fn list_run_events(
        &self,
        run_id: Uuid,
        after_seq: i64,
        kinds: Option<&[VcRunEventKind]>,
        limit: i64,
    ) -> AppResult<Vec<VcRunEvent>> {
        let kind_names: Option<Vec<String>> = kinds.map(|ks| {
            ks.iter()
                .map(|k| {
                    format!("{k:?}")
                        .to_ascii_lowercase()
                        .replace("llmrequest", "llm_request")
                        .replace("llmresponse", "llm_response")
                        .replace("toolcall", "tool_call")
                        .replace("toolresult", "tool_result")
                })
                .collect()
        });
        let sql = format!("SELECT {EV_COLS} FROM vc_run_events WHERE run_id=$1 AND seq > $2 AND ($3::text[] IS NULL OR kind::text = ANY($3)) ORDER BY seq ASC LIMIT $4");
        Ok(sqlx::query_as::<_, VcRunEvent>(&sql)
            .bind(run_id)
            .bind(after_seq as i32)
            .bind(kind_names)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn latest_sandbox_session(&self, contact_id: Uuid) -> AppResult<Option<SandboxSession>> {
        Ok(sqlx::query_as::<_, SandboxSession>(&format!("SELECT {SBX_COLS} FROM sandbox_sessions WHERE contact_id=$1 ORDER BY started_at DESC, id DESC LIMIT 1")).bind(contact_id).fetch_optional(&self.pool).await?)
    }
    async fn find_sandbox_session(
        &self,
        contact_id: Uuid,
        session_id: Uuid,
    ) -> AppResult<Option<SandboxSession>> {
        Ok(sqlx::query_as::<_, SandboxSession>(&format!(
            "SELECT {SBX_COLS} FROM sandbox_sessions WHERE contact_id=$1 AND id=$2"
        ))
        .bind(contact_id)
        .bind(session_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_active_sandbox_sessions(&self) -> AppResult<Vec<SandboxSession>> {
        Ok(sqlx::query_as::<_, SandboxSession>(&format!("SELECT {SBX_COLS} FROM sandbox_sessions WHERE status IN ('starting','running') ORDER BY started_at ASC")).fetch_all(&self.pool).await?)
    }
    async fn create_sandbox_session(&self, s: SandboxSession) -> AppResult<SandboxSession> {
        let sql = format!("INSERT INTO sandbox_sessions ({SBX_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) RETURNING {SBX_COLS}");
        Ok(sqlx::query_as::<_, SandboxSession>(&sql)
            .bind(s.id)
            .bind(s.contact_id)
            .bind(&s.container_id)
            .bind(&s.container_name)
            .bind(&s.image)
            .bind(s.status)
            .bind(s.stop_reason)
            .bind(s.started_at)
            .bind(s.last_active_at)
            .bind(s.stopped_at)
            .bind(s.created_at)
            .bind(s.updated_at)
            .fetch_one(&self.pool)
            .await?)
    }
    async fn save_sandbox_session(&self, s: SandboxSession) -> AppResult<Option<SandboxSession>> {
        let sql = format!("UPDATE sandbox_sessions SET container_id=$2, container_name=$3, image=$4, status=$5, stop_reason=$6, started_at=$7, last_active_at=$8, stopped_at=$9, updated_at=$10 WHERE id=$1 RETURNING {SBX_COLS}");
        Ok(sqlx::query_as::<_, SandboxSession>(&sql)
            .bind(s.id)
            .bind(&s.container_id)
            .bind(&s.container_name)
            .bind(&s.image)
            .bind(s.status)
            .bind(s.stop_reason)
            .bind(s.started_at)
            .bind(s.last_active_at)
            .bind(s.stopped_at)
            .bind(s.updated_at)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn append_sandbox_log(&self, l: NewSandboxLog) -> AppResult<SandboxLog> {
        let sql = format!("INSERT INTO sandbox_logs (contact_id, session_id, run_id, stream, content, exit_code, exec_id, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING {SBL_COLS}");
        let payload = serde_json::to_value(Value::Null)?;
        let _ = payload;
        Ok(sqlx::query_as::<_, SandboxLog>(&sql)
            .bind(l.contact_id)
            .bind(l.session_id)
            .bind(l.run_id)
            .bind(l.stream)
            .bind(&l.content)
            .bind(l.exit_code)
            .bind(l.exec_id)
            .bind(l.created_at)
            .fetch_one(&self.pool)
            .await?)
    }
    async fn list_sandbox_logs(
        &self,
        contact_id: Uuid,
        session_id: Option<Uuid>,
        stream: Option<SandboxLogStream>,
        after_id: i64,
        limit: i64,
    ) -> AppResult<Vec<SandboxLog>> {
        let sql = format!("SELECT {SBL_COLS} FROM sandbox_logs WHERE contact_id=$1 AND id > $2 AND ($3::uuid IS NULL OR session_id=$3) AND ($4::sandbox_log_stream IS NULL OR stream=$4) ORDER BY id ASC LIMIT $5");
        Ok(sqlx::query_as::<_, SandboxLog>(&sql)
            .bind(contact_id)
            .bind(after_id)
            .bind(session_id)
            .bind(stream)
            .bind(limit)
            .fetch_all(&self.pool)
            .await?)
    }
    async fn append_audit_log(&self, l: NewAuditLog) -> AppResult<()> {
        sqlx::query("INSERT INTO vc_audit_logs (contact_id, actor_id, action, detail, created_at) VALUES ($1,$2,$3,$4,$5)").bind(l.contact_id).bind(l.actor_id).bind(&l.action).bind(&l.detail).bind(l.created_at).execute(&self.pool).await?;
        Ok(())
    }
}

#[async_trait]
impl SyncRepo for PgSyncRepo {
    async fn append_events(
        &self,
        events: &[NewSyncEvent],
        now: DateTime<Utc>,
    ) -> AppResult<Vec<SyncEvent>> {
        let mut tx = self.pool.begin().await?;
        let rows = insert_sync_tx(&mut tx, events, now).await?;
        tx.commit().await?;
        Ok(rows)
    }
    async fn list_events(
        &self,
        user_id: Uuid,
        after_id: i64,
        limit: i64,
    ) -> AppResult<(Vec<SyncEvent>, bool)> {
        let sql = format!("SELECT {SYN_COLS} FROM sync_events WHERE user_id=$1 AND id > $2 ORDER BY id ASC LIMIT $3");
        let mut rows = sqlx::query_as::<_, SyncEvent>(&sql)
            .bind(user_id)
            .bind(after_id)
            .bind(limit + 1)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn max_event_id(&self, user_id: Uuid) -> AppResult<i64> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT COALESCE(MAX(id),0) FROM sync_events WHERE user_id=$1",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?)
    }
    async fn min_event_id(&self, user_id: Uuid) -> AppResult<Option<i64>> {
        Ok(
            sqlx::query_scalar::<_, i64>("SELECT MIN(id) FROM sync_events WHERE user_id=$1")
                .bind(user_id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }
}

#[async_trait]
impl GroupRepo for PgGroupRepo {
    async fn create_group_bundle(&self, b: GroupBundle) -> AppResult<Group> {
        let mut tx = self.pool.begin().await?;
        let gsql = format!("INSERT INTO groups (id, name, avatar_attachment_id, owner_id, announcement, announcement_updated_at, max_members, member_count, group_no, join_mode, searchable, welcome, mute_all, mute_all_until, created_at, updated_at, deleted_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17) RETURNING {G_COLS}");
        let saved = sqlx::query_as::<_, Group>(&gsql)
            .bind(b.group.id)
            .bind(&b.group.name)
            .bind(b.group.avatar_attachment_id)
            .bind(b.group.owner_id)
            .bind(&b.group.announcement)
            .bind(b.group.announcement_updated_at)
            .bind(b.group.max_members)
            .bind(b.group.member_count)
            .bind(&b.group.group_no)
            .bind(b.group.join_mode)
            .bind(b.group.searchable)
            .bind(&b.group.welcome)
            .bind(b.group.mute_all)
            .bind(b.group.mute_all_until)
            .bind(b.group.created_at)
            .bind(b.group.updated_at)
            .bind(b.group.deleted_at)
            .fetch_one(&mut *tx)
            .await?;
        let csql = "INSERT INTO conversations (id, type, group_id, direct_key, last_seq, last_message_id, last_message_at, created_at, updated_at) VALUES ($1,'group',$2,NULL,$3,NULL,$4,$5,$6)";
        sqlx::query(csql)
            .bind(b.conversation.id)
            .bind(b.group.id)
            .bind(b.conversation.last_seq)
            .bind(b.conversation.last_message_at)
            .bind(b.conversation.created_at)
            .bind(b.conversation.updated_at)
            .execute(&mut *tx)
            .await?;
        for m in &b.members {
            let msql = format!(
                "INSERT INTO group_members ({GM_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)"
            );
            sqlx::query(&msql)
                .bind(m.group_id)
                .bind(m.user_id)
                .bind(m.role)
                .bind(&m.group_nickname)
                .bind(m.invited_by)
                .bind(m.joined_at)
                .bind(m.left_at)
                .bind(m.muted_until)
                .bind(m.updated_at)
                .execute(&mut *tx)
                .await?;
            sqlx::query("INSERT INTO conversation_members (conversation_id, user_id, role, last_read_seq, cleared_before_seq, is_pinned, is_muted, joined_at, left_at, updated_at) VALUES ($1,$2,$3,0,0,false,false,$4,NULL,$4) ON CONFLICT (conversation_id, user_id) DO NOTHING")
                .bind(b.conversation.id).bind(m.user_id).bind(m.role).bind(m.joined_at).execute(&mut *tx).await?;
        }
        let msql = "INSERT INTO messages (id, conversation_id, group_id, seq, client_msg_id, sender_id, source, actor_id, content_type, content, reply_to_message_id, mention_user_ids, mention_all, meta, edited_at, deleted_at, created_at) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)".to_string();
        let sm = &b.system_message;
        let meta = serde_json::to_value(&sm.meta)?;
        sqlx::query(&msql)
            .bind(sm.id)
            .bind(sm.conversation_id)
            .bind(sm.group_id)
            .bind(sm.seq)
            .bind(sm.client_msg_id)
            .bind(sm.sender_id)
            .bind(sm.source)
            .bind(sm.actor_id)
            .bind(sm.content_type)
            .bind(&sm.content)
            .bind(sm.reply_to_message_id)
            .bind(&sm.mention_user_ids)
            .bind(sm.mention_all)
            .bind(&meta)
            .bind(sm.edited_at)
            .bind(sm.deleted_at)
            .bind(sm.created_at)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE conversations SET last_message_id=$2 WHERE id=$1")
            .bind(b.conversation.id)
            .bind(sm.id)
            .execute(&mut *tx)
            .await?;
        insert_sync_tx(&mut tx, &b.sync_events, b.group.created_at).await?;
        tx.commit().await?;
        Ok(saved)
    }
    async fn find_group(&self, id: Uuid) -> AppResult<Option<Group>> {
        Ok(
            sqlx::query_as::<_, Group>(&format!("SELECT {G_COLS} FROM groups WHERE id=$1"))
                .bind(id)
                .fetch_optional(&self.pool)
                .await?,
        )
    }
    async fn find_group_by_no(&self, group_no: &str) -> AppResult<Option<Group>> {
        Ok(
            sqlx::query_as::<_, Group>(&format!("SELECT {G_COLS} FROM groups WHERE group_no=$1"))
                .bind(group_no.trim())
                .fetch_optional(&self.pool)
                .await?,
        )
    }
    async fn update_group(&self, g: Group) -> AppResult<Option<Group>> {
        let sql = format!("UPDATE groups SET name=$2, avatar_attachment_id=$3, announcement=$4, announcement_updated_at=$5, join_mode=$6, searchable=$7, welcome=$8, mute_all=$9, mute_all_until=$10, updated_at=$11, deleted_at=$12 WHERE id=$1 RETURNING {G_COLS}");
        Ok(sqlx::query_as::<_, Group>(&sql)
            .bind(g.id)
            .bind(&g.name)
            .bind(g.avatar_attachment_id)
            .bind(&g.announcement)
            .bind(g.announcement_updated_at)
            .bind(g.join_mode)
            .bind(g.searchable)
            .bind(&g.welcome)
            .bind(g.mute_all)
            .bind(g.mute_all_until)
            .bind(g.updated_at)
            .bind(g.deleted_at)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn search_groups(
        &self,
        query: &str,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<Group>, bool)> {
        let q = query.trim().to_ascii_lowercase();
        let escaped = q
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let sql = format!("SELECT {G_COLS} FROM groups WHERE deleted_at IS NULL AND searchable = true AND (group_no = $1 OR lower(name) LIKE $2 ESCAPE '\\') ORDER BY member_count DESC, lower(name) ASC, id ASC LIMIT $3 OFFSET $4");
        let mut rows = sqlx::query_as::<_, Group>(&sql)
            .bind(&q)
            .bind(&pattern)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn soft_delete_group(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<Option<Group>> {
        Ok(sqlx::query_as::<_, Group>(&format!("UPDATE groups SET deleted_at=$2, updated_at=$2 WHERE id=$1 AND deleted_at IS NULL RETURNING {G_COLS}")).bind(id).bind(now).fetch_optional(&self.pool).await?)
    }
    async fn list_user_groups(
        &self,
        user_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(Group, GroupMember)>, bool)> {
        #[derive(FromRow)]
        struct Row {
            id: Uuid,
            name: String,
            avatar_attachment_id: Option<Uuid>,
            owner_id: Uuid,
            announcement: String,
            announcement_updated_at: Option<DateTime<Utc>>,
            max_members: i32,
            member_count: i32,
            group_no: String,
            join_mode: crate::models::group::GroupJoinMode,
            searchable: bool,
            welcome: String,
            mute_all: bool,
            mute_all_until: Option<DateTime<Utc>>,
            created_at: DateTime<Utc>,
            updated_at: DateTime<Utc>,
            deleted_at: Option<DateTime<Utc>>,
            gm_group_id: Uuid,
            gm_user_id: Uuid,
            gm_role: GroupRole,
            gm_group_nickname: Option<String>,
            gm_invited_by: Option<Uuid>,
            gm_joined_at: DateTime<Utc>,
            gm_left_at: Option<DateTime<Utc>>,
            gm_muted_until: Option<DateTime<Utc>>,
            gm_updated_at: DateTime<Utc>,
        }
        let sql = "SELECT g.id, g.name, g.avatar_attachment_id, g.owner_id, g.announcement, g.announcement_updated_at, g.max_members, g.member_count, g.group_no, g.join_mode, g.searchable, g.welcome, g.mute_all, g.mute_all_until, g.created_at, g.updated_at, g.deleted_at, m.group_id AS gm_group_id, m.user_id AS gm_user_id, m.role AS gm_role, m.group_nickname AS gm_group_nickname, m.invited_by AS gm_invited_by, m.joined_at AS gm_joined_at, m.left_at AS gm_left_at, m.muted_until AS gm_muted_until, m.updated_at AS gm_updated_at FROM groups g JOIN group_members m ON m.group_id=g.id WHERE m.user_id=$1 AND m.left_at IS NULL AND g.deleted_at IS NULL ORDER BY g.updated_at DESC, g.id ASC LIMIT $2 OFFSET $3";
        let mut rows = sqlx::query_as::<_, Row>(sql)
            .bind(user_id)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((
            rows.into_iter()
                .map(|r| {
                    (
                        Group {
                            id: r.id,
                            name: r.name,
                            avatar_attachment_id: r.avatar_attachment_id,
                            owner_id: r.owner_id,
                            announcement: r.announcement,
                            announcement_updated_at: r.announcement_updated_at,
                            max_members: r.max_members,
                            member_count: r.member_count,
                            group_no: r.group_no,
                            join_mode: r.join_mode,
                            searchable: r.searchable,
                            welcome: r.welcome,
                            mute_all: r.mute_all,
                            mute_all_until: r.mute_all_until,
                            created_at: r.created_at,
                            updated_at: r.updated_at,
                            deleted_at: r.deleted_at,
                        },
                        GroupMember {
                            group_id: r.gm_group_id,
                            user_id: r.gm_user_id,
                            role: r.gm_role,
                            group_nickname: r.gm_group_nickname,
                            invited_by: r.gm_invited_by,
                            joined_at: r.gm_joined_at,
                            left_at: r.gm_left_at,
                            muted_until: r.gm_muted_until,
                            updated_at: r.gm_updated_at,
                        },
                    )
                })
                .collect(),
            has_more,
        ))
    }
    async fn find_member(&self, group_id: Uuid, user_id: Uuid) -> AppResult<Option<GroupMember>> {
        Ok(sqlx::query_as::<_, GroupMember>(&format!(
            "SELECT {GM_COLS} FROM group_members WHERE group_id=$1 AND user_id=$2"
        ))
        .bind(group_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_members(
        &self,
        group_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(GroupMember, User)>, bool)> {
        #[derive(FromRow)]
        struct Row {
            group_id: Uuid,
            user_id: Uuid,
            role: GroupRole,
            group_nickname: Option<String>,
            invited_by: Option<Uuid>,
            joined_at: DateTime<Utc>,
            left_at: Option<DateTime<Utc>>,
            muted_until: Option<DateTime<Utc>>,
            updated_at: DateTime<Utc>,
            id: Uuid,
            zak_id: String,
            username: Option<String>,
            email: Option<String>,
            password_hash: Option<String>,
            display_name: String,
            avatar_attachment_id: Option<Uuid>,
            avatar_url: Option<String>,
            bio: String,
            is_virtual: bool,
            owner_id: Option<Uuid>,
            is_elite: bool,
            last_active_at: Option<DateTime<Utc>>,
            created_at: DateTime<Utc>,
            updated_at_u: DateTime<Utc>,
            deleted_at: Option<DateTime<Utc>>,
        }
        let sql = "SELECT m.group_id, m.user_id, m.role, m.group_nickname, m.invited_by, m.joined_at, m.left_at, m.muted_until, m.updated_at, u.id, u.zak_id, u.username, u.email, u.password_hash, u.display_name, u.avatar_attachment_id, u.avatar_url, u.bio, u.is_virtual, u.owner_id, u.is_elite, u.last_active_at, u.created_at, u.updated_at AS updated_at_u, u.deleted_at FROM group_members m JOIN users u ON u.id=m.user_id WHERE m.group_id=$1 ORDER BY (m.left_at IS NOT NULL), CASE m.role WHEN 'owner' THEN 0 WHEN 'admin' THEN 1 ELSE 2 END, m.joined_at, u.id LIMIT $2 OFFSET $3";
        let mut rows = sqlx::query_as::<_, Row>(sql)
            .bind(group_id)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((
            rows.into_iter()
                .map(|r| {
                    (
                        GroupMember {
                            group_id: r.group_id,
                            user_id: r.user_id,
                            role: r.role,
                            group_nickname: r.group_nickname,
                            invited_by: r.invited_by,
                            joined_at: r.joined_at,
                            left_at: r.left_at,
                            muted_until: r.muted_until,
                            updated_at: r.updated_at,
                        },
                        User {
                            id: r.id,
                            zak_id: r.zak_id,
                            username: r.username,
                            email: r.email,
                            password_hash: r.password_hash,
                            display_name: r.display_name,
                            avatar_attachment_id: r.avatar_attachment_id,
                            avatar_url: r.avatar_url,
                            bio: r.bio,
                            is_virtual: r.is_virtual,
                            owner_id: r.owner_id,
                            is_elite: r.is_elite,
                            token_version: 0,
                            last_active_at: r.last_active_at,
                            created_at: r.created_at,
                            updated_at: r.updated_at_u,
                            deleted_at: r.deleted_at,
                        },
                    )
                })
                .collect(),
            has_more,
        ))
    }
    async fn count_active_members(&self, group_id: Uuid) -> AppResult<i64> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM group_members WHERE group_id=$1 AND left_at IS NULL",
        )
        .bind(group_id)
        .fetch_one(&self.pool)
        .await?)
    }
    async fn count_active_virtual_members(&self, group_id: Uuid) -> AppResult<i64> {
        Ok(sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM group_members m JOIN users u ON u.id=m.user_id WHERE m.group_id=$1 AND m.left_at IS NULL AND u.is_virtual=true").bind(group_id).fetch_one(&self.pool).await?)
    }
    async fn add_member(&self, m: GroupMember) -> AppResult<GroupMember> {
        let existing = self.find_member(m.group_id, m.user_id).await?;
        if let Some(ex) = existing {
            if ex.left_at.is_none() {
                return Err(AppError::conflict("already_member", "用户已在群内"));
            }
            sqlx::query("UPDATE group_members SET role=$3, group_nickname=NULL, left_at=NULL, muted_until=NULL, joined_at=$4, updated_at=$4 WHERE group_id=$1 AND user_id=$2")
                .bind(m.group_id).bind(m.user_id).bind(m.role).bind(m.joined_at).execute(&self.pool).await?;
            return Ok(m);
        }
        let sql = format!("INSERT INTO group_members ({GM_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {GM_COLS}");
        sqlx::query_as::<_, GroupMember>(&sql)
            .bind(m.group_id)
            .bind(m.user_id)
            .bind(m.role)
            .bind(&m.group_nickname)
            .bind(m.invited_by)
            .bind(m.joined_at)
            .bind(m.left_at)
            .bind(m.muted_until)
            .bind(m.updated_at)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| map_unique(e, "already_member", "用户已在群内"))
    }
    async fn update_group_member(&self, m: GroupMember) -> AppResult<Option<GroupMember>> {
        let mut tx = self.pool.begin().await?;
        let sql = format!("UPDATE group_members SET role=$3, group_nickname=$4, muted_until=$5, updated_at=$6 WHERE group_id=$1 AND user_id=$2 AND left_at IS NULL RETURNING {GM_COLS}");
        let row = sqlx::query_as::<_, GroupMember>(&sql)
            .bind(m.group_id)
            .bind(m.user_id)
            .bind(m.role)
            .bind(&m.group_nickname)
            .bind(m.muted_until)
            .bind(m.updated_at)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(saved) = &row {
            sqlx::query("UPDATE conversation_members cm SET role=$3, updated_at=$4 FROM conversations c WHERE cm.conversation_id=c.id AND c.group_id=$1 AND cm.user_id=$2 AND cm.left_at IS NULL")
                .bind(saved.group_id)
                .bind(saved.user_id)
                .bind(saved.role)
                .bind(saved.updated_at)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(row)
    }
    async fn transfer_group_owner(
        &self,
        group_id: Uuid,
        new_owner_id: Uuid,
        previous_owner_id: Uuid,
        previous_owner_role: GroupRole,
        now: DateTime<Utc>,
    ) -> AppResult<Option<GroupMember>> {
        let mut tx = self.pool.begin().await?;
        let current_owner: Option<Uuid> = sqlx::query_scalar(
            "SELECT owner_id FROM groups WHERE id=$1 AND deleted_at IS NULL FOR UPDATE",
        )
        .bind(group_id)
        .fetch_optional(&mut *tx)
        .await?;
        if current_owner != Some(previous_owner_id) {
            tx.rollback().await?;
            return Ok(None);
        }
        // 1) Downgrade the previous owner first to release the partial unique
        //    index `group_members_one_owner_idx (group_id) WHERE role='owner'
        //    AND left_at IS NULL`.
        let downgraded = sqlx::query("UPDATE group_members SET role=$3, updated_at=$4 WHERE group_id=$1 AND user_id=$2 AND left_at IS NULL AND role='owner'")
            .bind(group_id)
            .bind(previous_owner_id)
            .bind(previous_owner_role)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        if downgraded.rows_affected() != 1 {
            tx.rollback().await?;
            return Ok(None);
        }
        // 2) Promote the target member.
        let sql = format!("UPDATE group_members SET role='owner', updated_at=$3 WHERE group_id=$1 AND user_id=$2 AND left_at IS NULL RETURNING {GM_COLS}");
        let row = sqlx::query_as::<_, GroupMember>(&sql)
            .bind(group_id)
            .bind(new_owner_id)
            .bind(now)
            .fetch_optional(&mut *tx)
            .await?;
        let Some(saved) = row else {
            tx.rollback().await?;
            return Ok(None);
        };
        sqlx::query("UPDATE groups SET owner_id=$2, updated_at=$3 WHERE id=$1")
            .bind(group_id)
            .bind(new_owner_id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        // 3) Mirror roles to conversation_members.
        sqlx::query("UPDATE conversation_members cm SET role=$3, updated_at=$4 FROM conversations c WHERE cm.conversation_id=c.id AND c.group_id=$1 AND cm.user_id=$2 AND cm.left_at IS NULL")
            .bind(group_id)
            .bind(previous_owner_id)
            .bind(previous_owner_role)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE conversation_members cm SET role=$3, updated_at=$4 FROM conversations c WHERE cm.conversation_id=c.id AND c.group_id=$1 AND cm.user_id=$2 AND cm.left_at IS NULL")
            .bind(group_id)
            .bind(new_owner_id)
            .bind(GroupRole::Owner)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(Some(saved))
    }
    async fn leave_group_member(
        &self,
        group_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<Option<GroupMember>> {
        let sql = format!("UPDATE group_members SET left_at=$3, updated_at=$3 WHERE group_id=$1 AND user_id=$2 AND left_at IS NULL RETURNING {GM_COLS}");
        Ok(sqlx::query_as::<_, GroupMember>(&sql)
            .bind(group_id)
            .bind(user_id)
            .bind(now)
            .fetch_optional(&self.pool)
            .await?)
    }
    async fn leave_all_group_members(
        &self,
        group_id: Uuid,
        conversation_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<u64> {
        let mut tx = self.pool.begin().await?;
        let r = sqlx::query("UPDATE group_members SET left_at=$2, updated_at=$2 WHERE group_id=$1 AND left_at IS NULL")
            .bind(group_id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        sqlx::query("UPDATE conversation_members SET left_at=$2, updated_at=$2 WHERE conversation_id=$1 AND left_at IS NULL")
            .bind(conversation_id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(r.rows_affected())
    }
    async fn sync_member_count(&self, group_id: Uuid) -> AppResult<i32> {
        let count = self.count_active_members(group_id).await? as i32;
        sqlx::query("UPDATE groups SET member_count=$2 WHERE id=$1")
            .bind(group_id)
            .bind(count)
            .execute(&self.pool)
            .await?;
        Ok(count)
    }
    async fn add_conversation_member(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        sqlx::query("INSERT INTO conversation_members (conversation_id, user_id, role, last_read_seq, cleared_before_seq, is_pinned, is_muted, joined_at, left_at, updated_at) VALUES ($1,$2,'member',0,0,false,false,$3,NULL,$3) ON CONFLICT (conversation_id, user_id) DO UPDATE SET role='member', left_at=NULL, joined_at=EXCLUDED.joined_at, updated_at=EXCLUDED.updated_at")
            .bind(conversation_id).bind(user_id).bind(now).execute(&self.pool).await?;
        Ok(())
    }
    async fn set_conversation_member_left(
        &self,
        conversation_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<()> {
        sqlx::query("UPDATE conversation_members SET left_at=$3, updated_at=$3 WHERE conversation_id=$1 AND user_id=$2 AND left_at IS NULL").bind(conversation_id).bind(user_id).bind(now).execute(&self.pool).await?;
        Ok(())
    }

    async fn publish_announcement(
        &self,
        group_id: Uuid,
        published_by: Option<Uuid>,
        content: String,
        now: DateTime<Utc>,
    ) -> AppResult<GroupAnnouncement> {
        let mut tx = self.pool.begin().await?;
        // Serialize per group so concurrent publishes allocate distinct versions.
        let _: Option<Uuid> = sqlx::query_scalar("SELECT id FROM groups WHERE id=$1 FOR UPDATE")
            .bind(group_id)
            .fetch_optional(&mut *tx)
            .await?;
        let version: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(version),0)+1 FROM group_announcements WHERE group_id=$1",
        )
        .bind(group_id)
        .fetch_one(&mut *tx)
        .await?;
        let sql = format!(
            "INSERT INTO group_announcements ({GA_COLS}) VALUES ($1,$2,$3,$4,$5,$6) RETURNING {GA_COLS}"
        );
        let saved = sqlx::query_as::<_, GroupAnnouncement>(&sql)
            .bind(Uuid::new_v4())
            .bind(group_id)
            .bind(version)
            .bind(&content)
            .bind(published_by)
            .bind(now)
            .fetch_one(&mut *tx)
            .await?;
        if let Some(uid) = published_by {
            sqlx::query("INSERT INTO group_announcement_acks (announcement_id, user_id, acked_at) VALUES ($1,$2,$3) ON CONFLICT (announcement_id, user_id) DO NOTHING")
                .bind(saved.id)
                .bind(uid)
                .bind(now)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(saved)
    }
    async fn find_announcement(
        &self,
        group_id: Uuid,
        announcement_id: Uuid,
    ) -> AppResult<Option<GroupAnnouncement>> {
        Ok(sqlx::query_as::<_, GroupAnnouncement>(&format!(
            "SELECT {GA_COLS} FROM group_announcements WHERE group_id=$1 AND id=$2"
        ))
        .bind(group_id)
        .bind(announcement_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn latest_announcement(&self, group_id: Uuid) -> AppResult<Option<GroupAnnouncement>> {
        Ok(sqlx::query_as::<_, GroupAnnouncement>(&format!(
            "SELECT {GA_COLS} FROM group_announcements WHERE group_id=$1 ORDER BY version DESC LIMIT 1"
        ))
        .bind(group_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_announcements(
        &self,
        group_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<GroupAnnouncement>, bool)> {
        let sql = format!(
            "SELECT {GA_COLS} FROM group_announcements WHERE group_id=$1 ORDER BY version DESC, id DESC LIMIT $2 OFFSET $3"
        );
        let mut rows = sqlx::query_as::<_, GroupAnnouncement>(&sql)
            .bind(group_id)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn ack_announcement(
        &self,
        announcement_id: Uuid,
        user_id: Uuid,
        now: DateTime<Utc>,
    ) -> AppResult<DateTime<Utc>> {
        sqlx::query("INSERT INTO group_announcement_acks (announcement_id, user_id, acked_at) VALUES ($1,$2,$3) ON CONFLICT (announcement_id, user_id) DO NOTHING")
            .bind(announcement_id)
            .bind(user_id)
            .bind(now)
            .execute(&self.pool)
            .await?;
        Ok(sqlx::query_scalar::<_, DateTime<Utc>>(
            "SELECT acked_at FROM group_announcement_acks WHERE announcement_id=$1 AND user_id=$2",
        )
        .bind(announcement_id)
        .bind(user_id)
        .fetch_one(&self.pool)
        .await?)
    }
    async fn find_announcement_ack(
        &self,
        announcement_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<DateTime<Utc>>> {
        Ok(sqlx::query_scalar::<_, DateTime<Utc>>(
            "SELECT acked_at FROM group_announcement_acks WHERE announcement_id=$1 AND user_id=$2",
        )
        .bind(announcement_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn count_announcement_acks(&self, announcement_id: Uuid) -> AppResult<i64> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM group_announcement_acks WHERE announcement_id=$1",
        )
        .bind(announcement_id)
        .fetch_one(&self.pool)
        .await?)
    }
    async fn list_announcement_ack_status(
        &self,
        group_id: Uuid,
        announcement_id: Uuid,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<(User, Option<DateTime<Utc>>)>, bool)> {
        #[derive(FromRow)]
        struct Row {
            id: Uuid,
            zak_id: String,
            username: Option<String>,
            email: Option<String>,
            password_hash: Option<String>,
            display_name: String,
            avatar_attachment_id: Option<Uuid>,
            avatar_url: Option<String>,
            bio: String,
            is_virtual: bool,
            owner_id: Option<Uuid>,
            is_elite: bool,
            token_version: i64,
            last_active_at: Option<DateTime<Utc>>,
            created_at: DateTime<Utc>,
            updated_at: DateTime<Utc>,
            deleted_at: Option<DateTime<Utc>>,
            acked_at: Option<DateTime<Utc>>,
        }
        let sql = "SELECT u.id, u.zak_id, u.username, u.email, u.password_hash, u.display_name, u.avatar_attachment_id, u.avatar_url, u.bio, u.is_virtual, u.owner_id, u.is_elite, u.token_version, u.last_active_at, u.created_at, u.updated_at, u.deleted_at, a.acked_at FROM group_members m JOIN users u ON u.id=m.user_id LEFT JOIN group_announcement_acks a ON a.announcement_id=$2 AND a.user_id=u.id WHERE m.group_id=$1 AND m.left_at IS NULL ORDER BY (a.acked_at IS NULL) DESC, m.joined_at ASC, u.id ASC LIMIT $3 OFFSET $4";
        let mut rows = sqlx::query_as::<_, Row>(sql)
            .bind(group_id)
            .bind(announcement_id)
            .bind(limit + 1)
            .bind(offset)
            .fetch_all(&self.pool)
            .await?;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((
            rows.into_iter()
                .map(|r| {
                    (
                        User {
                            id: r.id,
                            zak_id: r.zak_id,
                            username: r.username,
                            email: r.email,
                            password_hash: r.password_hash,
                            display_name: r.display_name,
                            avatar_attachment_id: r.avatar_attachment_id,
                            avatar_url: r.avatar_url,
                            bio: r.bio,
                            is_virtual: r.is_virtual,
                            owner_id: r.owner_id,
                            is_elite: r.is_elite,
                            token_version: r.token_version,
                            last_active_at: r.last_active_at,
                            created_at: r.created_at,
                            updated_at: r.updated_at,
                            deleted_at: r.deleted_at,
                        },
                        r.acked_at,
                    )
                })
                .collect(),
            has_more,
        ))
    }

    async fn create_join_request(&self, req: GroupJoinRequest) -> AppResult<GroupJoinRequest> {
        let sql = format!(
            "INSERT INTO group_join_requests ({GJ_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {GJ_COLS}"
        );
        sqlx::query_as::<_, GroupJoinRequest>(&sql)
            .bind(req.id)
            .bind(req.group_id)
            .bind(req.user_id)
            .bind(req.status)
            .bind(&req.message)
            .bind(req.created_at)
            .bind(req.updated_at)
            .bind(req.reviewed_at)
            .bind(req.reviewed_by)
            .fetch_one(&self.pool)
            .await
            .map_err(|e| map_unique(e, "join_request_pending", "已有待审批的加群申请"))
    }
    async fn find_join_request(&self, id: Uuid) -> AppResult<Option<GroupJoinRequest>> {
        Ok(sqlx::query_as::<_, GroupJoinRequest>(&format!(
            "SELECT {GJ_COLS} FROM group_join_requests WHERE id=$1"
        ))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn find_pending_join_request(
        &self,
        group_id: Uuid,
        user_id: Uuid,
    ) -> AppResult<Option<GroupJoinRequest>> {
        Ok(sqlx::query_as::<_, GroupJoinRequest>(&format!(
            "SELECT {GJ_COLS} FROM group_join_requests WHERE group_id=$1 AND user_id=$2 AND status='pending' LIMIT 1"
        ))
        .bind(group_id)
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await?)
    }
    async fn list_join_requests(
        &self,
        group_id: Uuid,
        status: Option<GroupJoinRequestStatus>,
        limit: i64,
        offset: i64,
    ) -> AppResult<(Vec<GroupJoinRequest>, bool)> {
        let rows = if let Some(status) = status {
            let sql = format!(
                "SELECT {GJ_COLS} FROM group_join_requests WHERE group_id=$1 AND status=$2 ORDER BY created_at DESC, id DESC LIMIT $3 OFFSET $4"
            );
            sqlx::query_as::<_, GroupJoinRequest>(&sql)
                .bind(group_id)
                .bind(status)
                .bind(limit + 1)
                .bind(offset)
                .fetch_all(&self.pool)
                .await?
        } else {
            let sql = format!(
                "SELECT {GJ_COLS} FROM group_join_requests WHERE group_id=$1 ORDER BY created_at DESC, id DESC LIMIT $2 OFFSET $3"
            );
            sqlx::query_as::<_, GroupJoinRequest>(&sql)
                .bind(group_id)
                .bind(limit + 1)
                .bind(offset)
                .fetch_all(&self.pool)
                .await?
        };
        let mut rows = rows;
        let has_more = rows.len() as i64 > limit;
        if has_more {
            rows.pop();
        }
        Ok((rows, has_more))
    }
    async fn update_join_request(
        &self,
        req: GroupJoinRequest,
    ) -> AppResult<Option<GroupJoinRequest>> {
        let sql = format!(
            "UPDATE group_join_requests SET status=$2, updated_at=$3, reviewed_at=$4, reviewed_by=$5 WHERE id=$1 RETURNING {GJ_COLS}"
        );
        Ok(sqlx::query_as::<_, GroupJoinRequest>(&sql)
            .bind(req.id)
            .bind(req.status)
            .bind(req.updated_at)
            .bind(req.reviewed_at)
            .bind(req.reviewed_by)
            .fetch_optional(&self.pool)
            .await?)
    }
}

pub fn _pg_repos_from_pool(pool: PgPool) -> Repos {
    Repos::postgres(pool)
}

const EC_COLS: &str =
    "id, email, purpose, code_hash, expires_at, attempts, consumed_at, ip, created_at";

#[async_trait]
impl EmailCodeRepo for PgEmailCodeRepo {
    async fn create_code(&self, code: EmailCode) -> AppResult<EmailCode> {
        let sql = format!(
            "INSERT INTO email_codes ({EC_COLS}) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {EC_COLS}"
        );
        Ok(sqlx::query_as::<_, EmailCode>(&sql)
            .bind(code.id)
            .bind(&code.email)
            .bind(code.purpose)
            .bind(&code.code_hash)
            .bind(code.expires_at)
            .bind(code.attempts)
            .bind(code.consumed_at)
            .bind(&code.ip)
            .bind(code.created_at)
            .fetch_one(&self.pool)
            .await?)
    }

    async fn find_latest_code(
        &self,
        email: &str,
        purpose: EmailCodePurpose,
    ) -> AppResult<Option<EmailCode>> {
        let sql = format!(
            "SELECT {EC_COLS} FROM email_codes WHERE email=$1 AND purpose=$2 ORDER BY created_at DESC, id DESC LIMIT 1"
        );
        Ok(sqlx::query_as::<_, EmailCode>(&sql)
            .bind(email)
            .bind(purpose)
            .fetch_optional(&self.pool)
            .await?)
    }

    async fn latest_code_for_email(&self, email: &str) -> AppResult<Option<EmailCode>> {
        let sql = format!(
            "SELECT {EC_COLS} FROM email_codes WHERE email=$1 ORDER BY created_at DESC, id DESC LIMIT 1"
        );
        Ok(sqlx::query_as::<_, EmailCode>(&sql)
            .bind(email)
            .fetch_optional(&self.pool)
            .await?)
    }

    async fn list_codes_since(
        &self,
        email: &str,
        since: DateTime<Utc>,
    ) -> AppResult<Vec<EmailCode>> {
        let sql = format!(
            "SELECT {EC_COLS} FROM email_codes WHERE email=$1 AND created_at >= $2 ORDER BY created_at ASC, id ASC"
        );
        Ok(sqlx::query_as::<_, EmailCode>(&sql)
            .bind(email)
            .bind(since)
            .fetch_all(&self.pool)
            .await?)
    }

    async fn count_codes_for_ip_since(&self, ip: &str, since: DateTime<Utc>) -> AppResult<i64> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM email_codes WHERE ip=$1 AND created_at >= $2",
        )
        .bind(ip)
        .bind(since)
        .fetch_one(&self.pool)
        .await?)
    }

    async fn increment_code_attempts(&self, id: Uuid) -> AppResult<Option<EmailCode>> {
        let sql = format!(
            "UPDATE email_codes SET attempts = attempts + 1 WHERE id=$1 RETURNING {EC_COLS}"
        );
        Ok(sqlx::query_as::<_, EmailCode>(&sql)
            .bind(id)
            .fetch_optional(&self.pool)
            .await?)
    }

    async fn consume_code(&self, id: Uuid, now: DateTime<Utc>) -> AppResult<bool> {
        let r = sqlx::query(
            "UPDATE email_codes SET consumed_at=$2 WHERE id=$1 AND consumed_at IS NULL",
        )
        .bind(id)
        .bind(now)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected() > 0)
    }
}
