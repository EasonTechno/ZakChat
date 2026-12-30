//! Business services and shared helpers.

pub mod ai;
pub mod ai_cards;
pub mod app_release;
pub mod auth;
pub mod conversation;
pub mod email_code;
pub mod friend;
pub mod group;
pub mod mail;
pub mod media;
pub mod media_rate_limit;
pub mod memory;
pub mod message;
pub mod moment;
pub mod persona;
pub mod pi;
pub mod pi_cli;
pub mod reply;
pub mod reply_media;
pub mod sandbox;
pub mod sandbox_docker;
pub mod sandbox_proxy;
pub mod sandbox_token;
pub mod sync;
pub mod user;
pub mod vc_queue;
pub mod virtual_contact;
pub mod workspace;

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::attachment::{Attachment, AttachmentStatus};
use crate::models::friend::FriendshipStatus;
use crate::models::sync::NewSyncEvent;
use crate::models::user::{Relationship, User, UserSummary};
use crate::models::virtual_contact::{PolicyValues, VirtualContactPolicy};
use crate::realtime::RealtimeEnvelope;
use crate::state::AppState;

pub const DEFAULT_AUTO_REPLY: bool = true;
pub const DEFAULT_ALLOW_TOOLS: bool = true;
pub const DEFAULT_AUTO_ACCEPT_FRIENDS: bool = false;
/// Automatic debounced persona re-distillation is opt-in (default false) so
/// messages never spend model tokens unless the owner turns it on.
pub const DEFAULT_AUTO_DISTILL: bool = false;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedPolicy {
    pub auto_reply: bool,
    pub allow_tools: bool,
}

impl ResolvedPolicy {
    pub fn defaults() -> Self {
        Self {
            auto_reply: DEFAULT_AUTO_REPLY,
            allow_tools: DEFAULT_ALLOW_TOOLS,
        }
    }
}

/// `friend override field (non-null) > default policy field > code default`.
pub fn resolve_policy_rows(
    default_policy: Option<&VirtualContactPolicy>,
    friend_policy: Option<&VirtualContactPolicy>,
) -> ResolvedPolicy {
    let defaults = ResolvedPolicy::defaults();
    let auto_reply = friend_policy
        .and_then(|p| p.auto_reply)
        .or_else(|| default_policy.and_then(|p| p.auto_reply))
        .unwrap_or(defaults.auto_reply);
    let allow_tools = friend_policy
        .and_then(|p| p.allow_tools)
        .or_else(|| default_policy.and_then(|p| p.allow_tools))
        .unwrap_or(defaults.allow_tools);
    ResolvedPolicy {
        auto_reply,
        allow_tools,
    }
}

pub async fn effective_policy(
    state: &AppState,
    contact_id: Uuid,
    sender_id: Uuid,
) -> AppResult<ResolvedPolicy> {
    let policies = state
        .repos
        .virtual_contacts
        .list_policies(contact_id)
        .await?;
    let default_policy = policies.iter().find(|p| p.friend_user_id.is_none());
    let friend_policy = policies
        .iter()
        .find(|p| p.friend_user_id == Some(sender_id));
    Ok(resolve_policy_rows(default_policy, friend_policy))
}

pub fn default_policy_values(policies: &[VirtualContactPolicy]) -> PolicyValues {
    let defaults = ResolvedPolicy::defaults();
    let row = policies.iter().find(|p| p.friend_user_id.is_none());
    PolicyValues {
        auto_reply: row
            .and_then(|p| p.auto_reply)
            .unwrap_or(defaults.auto_reply),
        allow_tools: row
            .and_then(|p| p.allow_tools)
            .unwrap_or(defaults.allow_tools),
        auto_accept_friends: row
            .and_then(|p| p.auto_accept_friends)
            .unwrap_or(DEFAULT_AUTO_ACCEPT_FRIENDS),
        auto_distill: row
            .and_then(|p| p.auto_distill)
            .unwrap_or(DEFAULT_AUTO_DISTILL),
    }
}

/// Stable (non-expiring) capability token for `/api/v1/media/{id}/content`.
/// Derived from `MEDIA_SIGNING_SECRET` (or a domain-separated `JWT_SECRET`
/// fallback), so the URL can be cached in sync payloads and client databases
/// without ever expiring.
pub fn media_content_token(state: &AppState, attachment_id: Uuid) -> String {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    type HmacSha256 = Hmac<Sha256>;
    let mut mac = HmacSha256::new_from_slice(state.config.media_signing_secret.as_bytes())
        .expect("HMAC accepts any key length");
    mac.update(format!("zakchat-media-content:v1:{attachment_id}").as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn verify_media_content_token(state: &AppState, attachment_id: Uuid, token: &str) -> bool {
    let expected = media_content_token(state, attachment_id);
    let a = expected.as_bytes();
    let b = token.trim().as_bytes();
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn media_content_url(state: &AppState, attachment_id: Uuid) -> String {
    let token = media_content_token(state, attachment_id);
    format!(
        "{}/api/v1/media/{}/content?token={}",
        state.config.public_base_url.trim_end_matches('/'),
        attachment_id,
        token
    )
}

/// Attachment DTO URL: a stable same-origin content URL proxied by the API.
/// `url_expires_at` is always `None` (kept in the contract for compatibility).
pub fn sign_attachment(
    state: &AppState,
    attachment: &Attachment,
) -> (Option<String>, Option<DateTime<Utc>>) {
    if attachment.status != AttachmentStatus::Ready {
        return (None, None);
    }
    (Some(media_content_url(state, attachment.id)), None)
}

/// Extracts an attachment id from legacy avatar URLs that embedded the
/// object key (`.../u/{uploader}/avatar/{attachment_id}/{filename}...`, e.g.
/// previously cached presigned URLs). Lets older stored `users.avatar_url`
/// rows be upgraded on read to the stable content URL.
pub fn legacy_avatar_attachment_id(raw: &str) -> Option<Uuid> {
    let parsed = url::Url::parse(raw).ok()?;
    let segments: Vec<&str> = parsed.path_segments()?.collect();
    for pair in segments.windows(2) {
        if pair[0] == "avatar" {
            if let Ok(id) = Uuid::parse_str(pair[1]) {
                return Some(id);
            }
        }
    }
    None
}

pub async fn user_summaries(
    state: &AppState,
    users: &[User],
) -> AppResult<HashMap<Uuid, UserSummary>> {
    let avatar_ids: Vec<Uuid> = users
        .iter()
        .filter_map(|u| u.avatar_attachment_id)
        .collect();
    let attachments = state.repos.attachments.find_many(&avatar_ids).await?;
    let attachment_map: HashMap<Uuid, Attachment> =
        attachments.into_iter().map(|a| (a.id, a)).collect();
    let mut map = HashMap::new();
    for user in users {
        let mut signed = user
            .avatar_attachment_id
            .and_then(|id| attachment_map.get(&id))
            .map(|a| sign_attachment(state, a))
            .unwrap_or((None, None));
        // Fallback to a directly configured avatar URL (PATCH /me avatar_url).
        // Legacy presigned avatar URLs are upgraded on read when the path
        // embeds a ready avatar attachment id.
        if signed.0.is_none() {
            if let Some(url) = user
                .avatar_url
                .as_deref()
                .map(str::trim)
                .filter(|u| !u.is_empty())
            {
                let mut upgraded = None;
                if let Some(legacy_id) = legacy_avatar_attachment_id(url) {
                    if let Some(att) = state.repos.attachments.find(legacy_id).await? {
                        let signed_legacy = sign_attachment(state, &att);
                        if signed_legacy.0.is_some() {
                            upgraded = Some(signed_legacy);
                        }
                    }
                }
                signed = upgraded.unwrap_or_else(|| (Some(url.to_string()), None));
            }
        }
        map.insert(
            user.id,
            UserSummary {
                id: user.id,
                zak_id: user.zak_id.clone(),
                display_name: user.display_name.clone(),
                avatar_url: signed.0,
                avatar_url_expires_at: signed.1,
                bio: user.bio.clone(),
                is_virtual: user.is_virtual,
                deleted_at: user.deleted_at,
            },
        );
    }
    Ok(map)
}

pub async fn user_summary(state: &AppState, user: &User) -> AppResult<UserSummary> {
    let map = user_summaries(state, std::slice::from_ref(user)).await?;
    map.get(&user.id)
        .cloned()
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("summary missing")))
}

pub async fn relationship_with(
    state: &AppState,
    me_id: Uuid,
    target_id: Uuid,
) -> AppResult<(Relationship, Option<Uuid>)> {
    if me_id == target_id {
        return Ok((Relationship::SelfUser, None));
    }
    match state.repos.friendships.find_pair(me_id, target_id).await? {
        Some(f) if f.status == FriendshipStatus::Accepted => Ok((Relationship::Friend, Some(f.id))),
        Some(f) if f.status == FriendshipStatus::Pending => {
            if f.addressee_id == me_id {
                Ok((Relationship::PendingIn, Some(f.id)))
            } else {
                Ok((Relationship::PendingOut, Some(f.id)))
            }
        }
        _ => Ok((Relationship::None, None)),
    }
}

pub fn make_sync_event(
    user_ids: Vec<Uuid>,
    kind: &str,
    entity_type: &str,
    entity_id: Option<Uuid>,
    conversation_id: Option<Uuid>,
    payload: Value,
) -> NewSyncEvent {
    NewSyncEvent {
        user_ids,
        kind: kind.to_string(),
        entity_type: entity_type.to_string(),
        entity_id,
        conversation_id,
        payload,
    }
}

/// Best-effort realtime wake-up publish (sync_events remains authoritative).
pub async fn publish_realtime(
    state: &AppState,
    recipients: &[Uuid],
    event_type: &str,
    payload: Value,
    now: DateTime<Utc>,
) {
    if recipients.is_empty() {
        return;
    }
    let envelope = RealtimeEnvelope::new(event_type, payload, now);
    if let Err(err) = state.realtime.publish(recipients, &envelope).await {
        tracing::warn!(error = %err, event_type, "realtime wake-up publish failed (sync pull remains authoritative)");
    }
}

pub fn require_present<T>(value: Option<T>, msg: &str) -> AppResult<T> {
    value.ok_or_else(|| AppError::internal(anyhow::anyhow!("{msg}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn row(
        scope: crate::models::virtual_contact::PolicyScope,
        friend: Option<Uuid>,
        auto_reply: Option<bool>,
        allow_tools: Option<bool>,
    ) -> VirtualContactPolicy {
        let now = Utc::now();
        VirtualContactPolicy {
            id: Uuid::new_v4(),
            contact_id: Uuid::new_v4(),
            scope,
            friend_user_id: friend,
            auto_reply,
            allow_tools,
            auto_accept_friends: None,
            auto_distill: None,
            updated_by: None,
            created_at: now,
            updated_at: now,
        }
    }

    #[test]
    fn policy_inheritance_covers_all_combinations() {
        use crate::models::virtual_contact::PolicyScope::*;
        let d_none = row(Default, None, None, None);
        let d_true_false = row(Default, None, Some(true), Some(false));
        let d_false_true = row(Default, None, Some(false), Some(true));
        let f_none = row(Friend, Some(Uuid::new_v4()), None, None);
        let f_true_true = row(Friend, Some(Uuid::new_v4()), Some(true), Some(true));
        let f_false_none = row(Friend, Some(Uuid::new_v4()), Some(false), None);
        assert_eq!(
            resolve_policy_rows(None, None),
            ResolvedPolicy {
                auto_reply: true,
                allow_tools: true
            }
        );
        assert_eq!(
            resolve_policy_rows(Some(&d_none), None),
            ResolvedPolicy {
                auto_reply: true,
                allow_tools: true
            }
        );
        assert_eq!(
            resolve_policy_rows(Some(&d_true_false), None),
            ResolvedPolicy {
                auto_reply: true,
                allow_tools: false
            }
        );
        assert_eq!(
            resolve_policy_rows(Some(&d_false_true), None),
            ResolvedPolicy {
                auto_reply: false,
                allow_tools: true
            }
        );
        assert_eq!(
            resolve_policy_rows(Some(&d_false_true), Some(&f_none)),
            ResolvedPolicy {
                auto_reply: false,
                allow_tools: true
            }
        );
        assert_eq!(
            resolve_policy_rows(Some(&d_false_true), Some(&f_true_true)),
            ResolvedPolicy {
                auto_reply: true,
                allow_tools: true
            }
        );
        assert_eq!(
            resolve_policy_rows(Some(&d_true_false), Some(&f_false_none)),
            ResolvedPolicy {
                auto_reply: false,
                allow_tools: false
            }
        );
        assert_eq!(
            resolve_policy_rows(None, Some(&f_false_none)),
            ResolvedPolicy {
                auto_reply: false,
                allow_tools: true
            }
        );
        assert_eq!(
            resolve_policy_rows(Some(&d_none), Some(&f_none)),
            ResolvedPolicy::defaults()
        );
    }
}
