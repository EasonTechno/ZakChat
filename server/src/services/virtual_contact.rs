//! Virtual contacts: owner-only control plane, policies, impersonation,
//! memories, persona distillations, runs/events, sandbox status/logs.

use chrono::Utc;
use uuid::Uuid;

use crate::cursor::{decode_offset, encode_offset};
use crate::error::{AppError, AppResult, ErrorBody};
use crate::models::attachment::{AttachmentPurpose, AttachmentStatus};
use crate::models::friend::Friendship;
use crate::models::friend::FriendshipStatus;
use crate::models::group::{GroupReplyMode, GroupRole};
use crate::models::message::MessageContentType;
use crate::models::sync::NewSyncEvent;
use crate::models::user::{Relationship, User};
use crate::models::virtual_contact::*;
use crate::services::message::{persist_outgoing, OutgoingInput};
use crate::services::{default_policy_values, effective_policy, make_sync_event, publish_realtime};
use crate::state::AppState;
use crate::validation::{
    validate_bio, validate_display_name, validate_optional_bounded, validate_persona,
    validate_text, MEMORY_MAX,
};

fn parse_pagination(
    limit: Option<i64>,
    cursor: Option<&str>,
    default: i64,
    max: i64,
) -> AppResult<(i64, i64)> {
    Ok((
        crate::validation::normalize_limit(limit, default, max)?,
        decode_offset(cursor)?,
    ))
}

fn next_cursor(has_more: bool, offset: i64, limit: i64) -> Option<String> {
    if has_more {
        Some(encode_offset(offset + limit))
    } else {
        None
    }
}

pub async fn load_contact(state: &AppState, contact_id: Uuid) -> AppResult<(User, VirtualContact)> {
    state
        .repos
        .virtual_contacts
        .find_virtual_contact(contact_id)
        .await?
        .ok_or_else(AppError::not_found)
}

/// Existence (404) first, then ownership (403 `not_virtual_owner` with `details.contact_id`).
pub async fn owner_guard(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<(User, VirtualContact)> {
    let (user, vc) = load_contact(state, contact_id).await?;
    if user.owner_id != Some(caller.id) {
        return Err(AppError::not_virtual_owner(contact_id));
    }
    Ok((user, vc))
}

fn ensure_not_deleted(user: &User) -> AppResult<()> {
    if user.deleted_at.is_some() {
        return Err(AppError::conflict(
            "virtual_contact_deleted",
            "该账号已注销，控制面写操作被拒绝",
        ));
    }
    Ok(())
}

async fn validate_vc_avatar(
    state: &AppState,
    caller: &User,
    attachment_id: Option<Uuid>,
) -> AppResult<Option<Uuid>> {
    let Some(id) = attachment_id else {
        return Ok(None);
    };
    let att = state
        .repos
        .attachments
        .find(id)
        .await?
        .ok_or_else(|| AppError::validation("avatar_attachment_id", "附件不存在"))?;
    if att.uploader_id != caller.id
        || att.purpose != AttachmentPurpose::Avatar
        || att.status != AttachmentStatus::Ready
    {
        return Err(AppError::validation(
            "avatar_attachment_id",
            "头像必须是本人已上传完成的 avatar 附件",
        ));
    }
    Ok(Some(id))
}

pub async fn build_vc_view(
    state: &AppState,
    caller: &User,
    user: &User,
    vc: &VirtualContact,
) -> AppResult<VirtualContactView> {
    let is_owner = user.owner_id == Some(caller.id);
    let summary = crate::services::user_summary(state, user).await?;
    let (policy, distilling) = if is_owner {
        let policies = state.repos.virtual_contacts.list_policies(user.id).await?;
        (
            Some(default_policy_values(&policies)),
            state
                .repos
                .virtual_contacts
                .has_running_distillation(user.id)
                .await?,
        )
    } else {
        (None, false)
    };
    Ok(VirtualContactView {
        user: summary,
        owner_id: if is_owner { user.owner_id } else { None },
        persona: if is_owner {
            Some(vc.persona.clone())
        } else {
            None
        },
        distilled_persona: if is_owner {
            vc.distilled_persona.clone()
        } else {
            None
        },
        distilled_persona_data: if is_owner {
            vc.distilled_persona
                .as_deref()
                .and_then(|raw| {
                    crate::models::persona::parse_stored_persona(raw, &user.display_name)
                })
                .map(|p| crate::models::persona::PersonaView::from(&p))
        } else {
            None
        },
        tagline: vc.tagline.clone(),
        greeting: vc.greeting.clone(),
        group_reply_mode: vc.group_reply_mode,
        is_owner,
        policy,
        distilling,
        created_at: vc.created_at,
        updated_at: vc.updated_at,
    })
}

async fn generate_zak_id(state: &AppState) -> AppResult<String> {
    for _ in 0..8 {
        let candidate = format!("vc_{}", hex::encode(rand::random::<[u8; 6]>()));
        if state
            .repos
            .users
            .find_by_zak_id(&candidate)
            .await?
            .is_none()
        {
            return Ok(candidate);
        }
    }
    Err(AppError::internal(anyhow::anyhow!(
        "failed to allocate virtual zak_id"
    )))
}

async fn append_owner_sync(
    state: &AppState,
    owner_id: Uuid,
    kind: &str,
    contact_id: Uuid,
    payload: serde_json::Value,
    now: chrono::DateTime<Utc>,
) {
    let event = make_sync_event(
        vec![owner_id],
        kind,
        "virtual_contact",
        Some(contact_id),
        None,
        payload.clone(),
    );
    let _ = state.repos.sync.append_events(&[event], now).await;
    publish_realtime(state, &[owner_id], kind, payload, now).await;
}

async fn audit(
    state: &AppState,
    contact_id: Uuid,
    actor_id: Uuid,
    action: &str,
    detail: serde_json::Value,
    now: chrono::DateTime<Utc>,
) {
    let _ = state
        .repos
        .virtual_contacts
        .append_audit_log(crate::repos::NewAuditLog {
            contact_id,
            actor_id,
            action: action.to_string(),
            detail,
            created_at: now,
        })
        .await;
}

pub async fn create_virtual_contact(
    state: &AppState,
    caller: &User,
    req: CreateVirtualContactRequest,
) -> AppResult<VirtualContactView> {
    // Any authenticated user may create virtual contacts (Elite gate removed in 0.1.2).
    let display_name = validate_display_name(&req.display_name)?;
    let persona = validate_persona(&req.persona, "persona")?;
    let bio = validate_bio(req.bio.as_deref().unwrap_or(""))?;
    let tagline = validate_optional_bounded("tagline", req.tagline.as_deref(), 80)?;
    let greeting = validate_optional_bounded("greeting", req.greeting.as_deref(), 500)?;
    let avatar_attachment_id = validate_vc_avatar(state, caller, req.avatar_attachment_id).await?;
    let policy_values = req.policy.unwrap_or(PolicyValues {
        auto_reply: crate::services::DEFAULT_AUTO_REPLY,
        allow_tools: crate::services::DEFAULT_ALLOW_TOOLS,
        auto_accept_friends: crate::services::DEFAULT_AUTO_ACCEPT_FRIENDS,
        auto_distill: crate::services::DEFAULT_AUTO_DISTILL,
    });
    let now = Utc::now();
    let contact_id = Uuid::new_v4();
    let zak_id = generate_zak_id(state).await?;
    let user = User {
        id: contact_id,
        zak_id,
        username: None,
        email: None,
        password_hash: None,
        display_name,
        avatar_attachment_id,
        avatar_url: None,
        bio,
        is_virtual: true,
        owner_id: Some(caller.id),
        is_elite: false,
        token_version: 0,
        last_active_at: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let vc = VirtualContact {
        user_id: contact_id,
        persona,
        distilled_persona: None,
        tagline,
        greeting,
        group_reply_mode: req.group_reply_mode.unwrap_or(GroupReplyMode::MentionOnly),
        sandbox_image: None,
        network_allowlist: vec![],
        created_at: now,
        updated_at: now,
    };
    let default_policy = VirtualContactPolicy {
        id: Uuid::new_v4(),
        contact_id,
        scope: PolicyScope::Default,
        friend_user_id: None,
        auto_reply: Some(policy_values.auto_reply),
        allow_tools: Some(policy_values.allow_tools),
        auto_accept_friends: Some(policy_values.auto_accept_friends),
        auto_distill: Some(policy_values.auto_distill),
        updated_by: Some(caller.id),
        created_at: now,
        updated_at: now,
    };
    let friendship = Friendship {
        id: Uuid::new_v4(),
        requester_id: caller.id,
        addressee_id: contact_id,
        status: FriendshipStatus::Accepted,
        message: None,
        auto_accepted: true,
        created_at: now,
        updated_at: now,
        responded_at: Some(now),
    };
    state
        .repos
        .virtual_contacts
        .create_bundle(crate::repos::NewVirtualContactBundle {
            user: user.clone(),
            contact: vc.clone(),
            default_policy,
            friendship,
        })
        .await?;
    audit(
        state,
        contact_id,
        caller.id,
        "virtual_contact_created",
        serde_json::json!({"zak_id": user.zak_id}),
        now,
    )
    .await;
    let view = build_vc_view(state, caller, &user, &vc).await?;
    append_owner_sync(
        state,
        caller.id,
        "virtual_contact.updated",
        contact_id,
        serde_json::json!({"virtual_contact": view}),
        now,
    )
    .await;
    Ok(view)
}

pub async fn list_mine(
    state: &AppState,
    caller: &User,
    include_deleted: bool,
    limit: i64,
    offset: i64,
) -> AppResult<VirtualContactListResponse> {
    let (rows, has_more) = state
        .repos
        .virtual_contacts
        .list_owned(caller.id, include_deleted, limit, offset)
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for (user, vc) in &rows {
        items.push(build_vc_view(state, caller, user, vc).await?);
    }
    Ok(VirtualContactListResponse {
        items,
        next_cursor: next_cursor(has_more, offset, limit),
        has_more,
    })
}

pub async fn get_virtual_contact(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<VirtualContactView> {
    let (user, vc) = load_contact(state, contact_id).await?;
    build_vc_view(state, caller, &user, &vc).await
}

pub async fn update_virtual_contact(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    req: UpdateVirtualContactRequest,
) -> AppResult<VirtualContactView> {
    let (user, vc) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let display_name = match req.display_name {
        Some(v) => validate_display_name(&v)?,
        None => user.display_name.clone(),
    };
    let bio = match req.bio {
        Some(v) => validate_bio(&v)?,
        None => user.bio.clone(),
    };
    let avatar_attachment_id = match req.avatar_attachment_id {
        Some(Some(id)) => validate_vc_avatar(state, caller, Some(id)).await?,
        Some(None) => None,
        None => user.avatar_attachment_id,
    };
    let persona = match req.persona {
        Some(v) => validate_persona(&v, "persona")?,
        None => vc.persona.clone(),
    };
    let tagline = match req.tagline {
        Some(v) => validate_optional_bounded("tagline", Some(&v), 80)?,
        None => vc.tagline.clone(),
    };
    let greeting = match req.greeting {
        Some(v) => validate_optional_bounded("greeting", Some(&v), 500)?,
        None => vc.greeting.clone(),
    };
    let group_reply_mode = req.group_reply_mode.unwrap_or(vc.group_reply_mode);
    let now = Utc::now();
    let (updated_user, updated_vc) = state
        .repos
        .virtual_contacts
        .update_virtual_contact(
            contact_id,
            display_name,
            avatar_attachment_id,
            bio,
            persona,
            tagline,
            greeting,
            group_reply_mode,
            now,
        )
        .await?
        .ok_or_else(AppError::not_found)?;
    audit(
        state,
        contact_id,
        caller.id,
        "virtual_contact_updated",
        serde_json::json!({}),
        now,
    )
    .await;
    let view = build_vc_view(state, caller, &updated_user, &updated_vc).await?;
    let payload = serde_json::json!({"virtual_contact": view});
    // Notify owner + friends (nickname/avatar/persona metadata changes).
    let mut recipients = vec![caller.id];
    if let Ok((rows, _)) = state
        .repos
        .friendships
        .list_for_user(
            contact_id,
            None,
            Some(FriendshipStatus::Accepted),
            10_000,
            0,
        )
        .await
    {
        for f in rows {
            let other = if f.requester_id == contact_id {
                f.addressee_id
            } else {
                f.requester_id
            };
            if !recipients.contains(&other) {
                recipients.push(other);
            }
        }
    }
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "virtual_contact.updated",
                "user",
                Some(contact_id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "virtual_contact.updated", payload, now).await;
    Ok(view)
}

pub async fn delete_virtual_contact(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<()> {
    let (user, _vc) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let now = Utc::now();
    let deleted = state
        .repos
        .virtual_contacts
        .soft_delete_virtual_contact(contact_id, now)
        .await?;
    if !deleted {
        return Err(AppError::conflict(
            "virtual_contact_deleted",
            "该账号已注销",
        ));
    }
    // Orphan cleanup: unlinked AI media attachments uploaded by the contact.
    let _ =
        crate::services::reply_media::cleanup_unlinked_attachments(state, contact_id, None).await;
    // Best-effort Docker cleanup: remove the sandbox container + workspace
    // volume (sessions are also marked removed by `soft_delete_virtual_contact`).
    if let Err(err) = state.sandbox_orchestrator.remove(contact_id).await {
        tracing::warn!(error = %err, contact_id = %contact_id, "sandbox remove on virtual contact delete failed");
    }
    // Host-side workspace directory cleanup (covers local/stub runners and any
    // container cleanup failure; idempotent with the orchestrator's removal).
    let workspace = state.workspace.clone();
    match tokio::task::spawn_blocking(move || workspace.delete_contact_workspace(contact_id)).await
    {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            tracing::warn!(error = %err, contact_id = %contact_id, "workspace remove on virtual contact delete failed");
        }
        Err(err) => {
            tracing::warn!(error = %err, contact_id = %contact_id, "workspace remove task failed");
        }
    }
    audit(
        state,
        contact_id,
        caller.id,
        "virtual_contact_deleted",
        serde_json::json!({}),
        now,
    )
    .await;
    let mut recipients = vec![caller.id];
    if let Ok((rows, _)) = state
        .repos
        .friendships
        .list_for_user(
            contact_id,
            None,
            Some(FriendshipStatus::Accepted),
            10_000,
            0,
        )
        .await
    {
        for f in rows {
            let other = if f.requester_id == contact_id {
                f.addressee_id
            } else {
                f.requester_id
            };
            if !recipients.contains(&other) {
                recipients.push(other);
            }
        }
    }
    let payload = serde_json::json!({"contact_id": contact_id, "deleted_at": now});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "virtual_contact.deleted",
                "user",
                Some(contact_id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "virtual_contact.deleted", payload, now).await;
    Ok(())
}

// ---------------------------------------------------------------------------
// Policies
// ---------------------------------------------------------------------------
async fn build_policies_response(
    state: &AppState,
    contact_id: Uuid,
    policies: &[VirtualContactPolicy],
) -> AppResult<PoliciesResponse> {
    let default_values = default_policy_values(policies);
    let effective_default = effective_policy(state, contact_id, Uuid::nil()).await?;
    let mut overrides = Vec::new();
    for row in policies.iter().filter(|p| p.scope == PolicyScope::Friend) {
        let Some(friend_id) = row.friend_user_id else {
            continue;
        };
        let friend = match state.repos.users.find_user(friend_id).await? {
            Some(u) => crate::services::user_summary(state, &u).await?,
            None => continue,
        };
        let effective = effective_policy(state, contact_id, friend_id).await?;
        overrides.push(FriendPolicyView {
            friend,
            auto_reply: row.auto_reply,
            allow_tools: row.allow_tools,
            effective_auto_reply: effective.auto_reply,
            effective_allow_tools: effective.allow_tools,
            updated_at: row.updated_at,
        });
    }
    let _ = effective_default;
    Ok(PoliciesResponse {
        contact_id,
        default: default_values,
        overrides,
    })
}

pub async fn get_policies(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<PoliciesResponse> {
    owner_guard(state, caller, contact_id).await?;
    let policies = state
        .repos
        .virtual_contacts
        .list_policies(contact_id)
        .await?;
    build_policies_response(state, contact_id, &policies).await
}

pub async fn put_default_policy(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    values: PolicyValues,
) -> AppResult<PoliciesResponse> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let now = Utc::now();
    let policy = VirtualContactPolicy {
        id: Uuid::new_v4(),
        contact_id,
        scope: PolicyScope::Default,
        friend_user_id: None,
        auto_reply: Some(values.auto_reply),
        allow_tools: Some(values.allow_tools),
        auto_accept_friends: Some(values.auto_accept_friends),
        auto_distill: Some(values.auto_distill),
        updated_by: Some(caller.id),
        created_at: now,
        updated_at: now,
    };
    let saved = state.repos.virtual_contacts.upsert_policy(policy).await?;
    // Turning the switch off must also cancel any pending debounced auto job
    // (the worker double-checks the policy too).
    if !values.auto_distill {
        let _ = state
            .repos
            .virtual_contacts
            .delete_distill_job(contact_id)
            .await;
    }
    audit(state, contact_id, caller.id, "policy_updated", serde_json::json!({"scope":"default","auto_reply":values.auto_reply,"allow_tools":values.allow_tools,"auto_accept_friends":values.auto_accept_friends,"auto_distill":values.auto_distill}), now).await;
    let policies = state
        .repos
        .virtual_contacts
        .list_policies(contact_id)
        .await?;
    let response = build_policies_response(state, contact_id, &policies).await?;
    append_owner_sync(
        state,
        caller.id,
        "virtual_contact.policy_updated",
        contact_id,
        serde_json::json!({"contact_id": contact_id, "policy": saved.id}),
        now,
    )
    .await;
    Ok(response)
}

pub async fn put_friend_policy(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    friend_user_id: Uuid,
    values: FriendPolicyValues,
) -> AppResult<PoliciesResponse> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    if friend_user_id == contact_id {
        return Err(AppError::validation(
            "friend_user_id",
            "不能为该账号自身设置策略",
        ));
    }
    let friend = state
        .repos
        .users
        .find_user(friend_user_id)
        .await?
        .filter(|u| u.deleted_at.is_none())
        .ok_or_else(AppError::not_found)?;
    if friend.is_virtual {
        return Err(AppError::validation(
            "friend_user_id",
            "策略覆盖只能针对真人好友",
        ));
    }
    if !crate::services::friend::is_friend(state, contact_id, friend_user_id).await? {
        return Err(AppError::validation(
            "friend_user_id",
            "只能为该账号的好友设置策略覆盖",
        ));
    }
    let now = Utc::now();
    let policy = VirtualContactPolicy {
        id: Uuid::new_v4(),
        contact_id,
        scope: PolicyScope::Friend,
        friend_user_id: Some(friend_user_id),
        auto_reply: values.auto_reply,
        allow_tools: values.allow_tools,
        auto_accept_friends: None,
        auto_distill: None,
        updated_by: Some(caller.id),
        created_at: now,
        updated_at: now,
    };
    state.repos.virtual_contacts.upsert_policy(policy).await?;
    audit(
        state,
        contact_id,
        caller.id,
        "policy_updated",
        serde_json::json!({"scope":"friend","friend_user_id":friend_user_id}),
        now,
    )
    .await;
    let policies = state
        .repos
        .virtual_contacts
        .list_policies(contact_id)
        .await?;
    let response = build_policies_response(state, contact_id, &policies).await?;
    append_owner_sync(
        state,
        caller.id,
        "virtual_contact.policy_updated",
        contact_id,
        serde_json::json!({"contact_id": contact_id, "friend_user_id": friend_user_id}),
        now,
    )
    .await;
    Ok(response)
}

pub async fn delete_friend_policy(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    friend_user_id: Uuid,
) -> AppResult<PoliciesResponse> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let removed = state
        .repos
        .virtual_contacts
        .delete_friend_policy(contact_id, friend_user_id)
        .await?;
    if !removed {
        return Err(AppError::not_found());
    }
    let now = Utc::now();
    audit(
        state,
        contact_id,
        caller.id,
        "policy_updated",
        serde_json::json!({"scope":"friend_removed","friend_user_id":friend_user_id}),
        now,
    )
    .await;
    let policies = state
        .repos
        .virtual_contacts
        .list_policies(contact_id)
        .await?;
    let response = build_policies_response(state, contact_id, &policies).await?;
    append_owner_sync(
        state,
        caller.id,
        "virtual_contact.policy_updated",
        contact_id,
        serde_json::json!({"contact_id": contact_id, "friend_user_id": friend_user_id}),
        now,
    )
    .await;
    Ok(response)
}

// ---------------------------------------------------------------------------
// Impersonation
// ---------------------------------------------------------------------------
pub async fn impersonate(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    req: ImpersonateRequest,
) -> AppResult<(crate::models::message::MessageView, bool)> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&contact_user)?;
    if req.mention_all {
        return Err(AppError::forbidden(
            "mention_all_forbidden",
            "该账号不可使用 @全体成员",
        ));
    }
    if !matches!(
        req.content_type,
        MessageContentType::Text | MessageContentType::Image | MessageContentType::File
    ) {
        return Err(AppError::validation(
            "content_type",
            "代发仅支持 text/image/file",
        ));
    }
    let Some(conversation) = state
        .repos
        .conversations
        .find_conversation(req.conversation_id)
        .await?
    else {
        return Err(AppError::not_found());
    };
    if conversation.conversation_type == crate::models::conversation::ConversationType::Group {
        if let Some(gid) = conversation.group_id {
            if state
                .repos
                .groups
                .find_group(gid)
                .await?
                .map(|g| g.deleted_at.is_some())
                .unwrap_or(true)
            {
                return Err(AppError::forbidden("group_dissolved", "群已解散"));
            }
        }
    }
    // Impersonation is allowed in any conversation the virtual contact itself
    // belongs to (POV), including direct chats between the contact and a friend
    // where the owner is not a conversation member.
    let Some(member) = state
        .repos
        .conversations
        .find_member(conversation.id, contact_id)
        .await?
    else {
        return Err(AppError::forbidden(
            "not_in_conversation",
            "该账号不在该会话中，无法代发",
        ));
    };
    if member.left_at.is_some() {
        return Err(AppError::forbidden(
            "not_in_conversation",
            "该账号已退出该会话，无法代发",
        ));
    }
    if conversation.conversation_type == crate::models::conversation::ConversationType::Direct {
        let active = state
            .repos
            .conversations
            .list_members(conversation.id, true)
            .await?;
        if !active.iter().any(|m| m.user_id == contact_id) {
            return Err(AppError::forbidden(
                "not_in_conversation",
                "该账号不在该会话中，无法代发",
            ));
        }
    }
    if conversation.conversation_type == crate::models::conversation::ConversationType::Group {
        if let Some(gid) = conversation.group_id {
            if state
                .repos
                .groups
                .find_group(gid)
                .await?
                .map(|g| g.deleted_at.is_some())
                .unwrap_or(true)
            {
                return Err(AppError::forbidden("group_dissolved", "群已解散"));
            }
        }
    }
    let active_members = state
        .repos
        .conversations
        .list_members(conversation.id, true)
        .await?;
    // Group impersonation requires both the creator (caller) and the virtual
    // contact to be active members of the group.
    if conversation.conversation_type == crate::models::conversation::ConversationType::Group
        && !active_members.iter().any(|m| m.user_id == caller.id)
    {
        return Err(AppError::forbidden(
            "not_in_conversation",
            "创建者不在该群中，无法代发",
        ));
    }
    let now = Utc::now();
    // OD-08: a muted virtual contact cannot be impersonated, and a muted
    // creator cannot impersonate on its behalf either.
    if conversation.conversation_type == crate::models::conversation::ConversationType::Group {
        if let Some(gid) = conversation.group_id {
            crate::services::group::ensure_member_not_muted(
                state,
                gid,
                contact_id,
                now,
                "该账号已被禁言，无法代发",
            )
            .await?;
            crate::services::group::ensure_member_not_muted(
                state,
                gid,
                caller.id,
                now,
                "你已被禁言，无法代发",
            )
            .await?;
        }
    }
    let input = OutgoingInput {
        conversation,
        active_members,
        sender_id: contact_id,
        actor_id: Some(caller.id),
        source: crate::models::message::MessageSource::Impersonation,
        attachment_owner_id: caller.id,
        client_msg_id: req.client_msg_id,
        content_type: req.content_type,
        content: req.content,
        attachment_ids: req.attachment_ids,
        reply_to_message_id: req.reply_to_message_id,
        mentions: vec![],
        mention_all: false,
        meta: serde_json::json!({"impersonated_by": caller.id}),
        now,
    };
    let (_, view, created, _) = persist_outgoing(state, input).await?;
    if created {
        audit(
            state,
            contact_id,
            caller.id,
            "impersonation_sent",
            serde_json::json!({"conversation_id": req.conversation_id, "message_id": view.id}),
            now,
        )
        .await;
    }
    Ok((view, created))
}

// ---------------------------------------------------------------------------
// Owner-side friend request approval + virtual contact POV (owner only)
// ---------------------------------------------------------------------------
pub async fn list_contact_friend_requests(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    direction: Option<&str>,
    status: Option<FriendshipStatus>,
    limit: i64,
    offset: i64,
) -> AppResult<crate::models::friend::FriendshipListResponse> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    crate::services::friend::list_requests_for(
        state,
        contact_user.id,
        direction,
        status,
        limit,
        offset,
    )
    .await
}

pub async fn accept_contact_friend_request(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    request_id: Uuid,
) -> AppResult<crate::models::friend::FriendshipView> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&contact_user)?;
    let view = crate::services::friend::accept_request_for_contact(
        state, caller.id, contact_id, request_id,
    )
    .await?;
    let now = Utc::now();
    audit(
        state,
        contact_id,
        caller.id,
        "friend_request_accepted",
        serde_json::json!({"request_id": request_id, "requester_id": view.requester.id}),
        now,
    )
    .await;
    Ok(view)
}

pub async fn reject_contact_friend_request(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    request_id: Uuid,
) -> AppResult<crate::models::friend::FriendshipView> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&contact_user)?;
    let view = crate::services::friend::reject_request_for_contact(
        state, caller.id, contact_id, request_id,
    )
    .await?;
    let now = Utc::now();
    audit(
        state,
        contact_id,
        caller.id,
        "friend_request_rejected",
        serde_json::json!({"request_id": request_id, "requester_id": view.requester.id}),
        now,
    )
    .await;
    Ok(view)
}

pub async fn pov_friends(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    q: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<crate::models::friend::FriendListResponse> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    crate::services::friend::list_friends_for(state, &contact_user, q, limit, offset).await
}

pub async fn pov_friend_requests(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    direction: Option<&str>,
    status: Option<FriendshipStatus>,
    limit: i64,
    offset: i64,
) -> AppResult<crate::models::friend::FriendshipListResponse> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    crate::services::friend::list_requests_for(
        state,
        contact_user.id,
        direction,
        status,
        limit,
        offset,
    )
    .await
}

pub async fn pov_send_friend_request(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    req: crate::models::friend::CreateFriendRequest,
) -> AppResult<(crate::models::friend::FriendshipView, bool)> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&contact_user)?;
    crate::services::friend::send_request(state, &contact_user, req).await
}

pub async fn pov_conversations(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    limit: i64,
    offset: i64,
) -> AppResult<crate::models::conversation::ConversationListResponse> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    crate::services::conversation::list_conversations(state, &contact_user, limit, offset).await
}

pub async fn pov_start_conversation(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    req: PovStartConversationRequest,
) -> AppResult<(crate::models::conversation::ConversationView, bool)> {
    let (contact_user, _vc) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&contact_user)?;
    let create = crate::models::conversation::CreateConversationRequest {
        conversation_type: crate::models::conversation::ConversationType::Direct,
        peer_user_id: req.user_id,
    };
    crate::services::conversation::start_direct(state, &contact_user, create).await
}

// ---------------------------------------------------------------------------
// Memories
// ---------------------------------------------------------------------------
pub async fn list_memories(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    query: MemoryListQuery,
) -> AppResult<MemoryListResponse> {
    owner_guard(state, caller, contact_id).await?;
    let (limit, offset) = parse_pagination(query.limit, query.cursor.as_deref(), 50, 200)?;
    let (rows, has_more) = state
        .repos
        .virtual_contacts
        .list_memories(contact_id, query.source, query.q.as_deref(), limit, offset)
        .await?;
    Ok(MemoryListResponse {
        items: rows.iter().map(MemoryView::from).collect(),
        next_cursor: next_cursor(has_more, offset, limit),
        has_more,
    })
}

pub async fn add_memory(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    req: CreateMemoryRequest,
) -> AppResult<MemoryView> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let content = validate_text("content", &req.content, MEMORY_MAX)?
        .trim()
        .to_string();
    let importance = req.importance.unwrap_or(3);
    if !(1..=5).contains(&importance) {
        return Err(AppError::validation(
            "importance",
            "importance 必须在 1-5 之间",
        ));
    }
    let content_hash = crate::services::auth::sha256_hex(&content.to_ascii_lowercase());
    if state
        .repos
        .virtual_contacts
        .find_memory_by_hash(contact_id, &content_hash)
        .await?
        .is_some()
    {
        return Err(AppError::conflict("conflict", "相同内容的记忆已存在"));
    }
    let now = Utc::now();
    let memory = Memory {
        id: Uuid::new_v4(),
        contact_id,
        content,
        content_hash,
        source: MemorySource::Manual,
        importance,
        source_message_id: None,
        source_conversation_id: None,
        source_group_id: None,
        created_by: Some(caller.id),
        created_at: now,
        updated_at: now,
    };
    let saved = state.repos.virtual_contacts.insert_memory(memory).await?;
    audit(
        state,
        contact_id,
        caller.id,
        "memory_created",
        serde_json::json!({"memory_id": saved.id}),
        now,
    )
    .await;
    append_owner_sync(
        state,
        caller.id,
        "virtual_contact.memory.updated",
        contact_id,
        serde_json::json!({"contact_id": contact_id, "memory_id": saved.id, "action": "created"}),
        now,
    )
    .await;
    Ok(MemoryView::from(&saved))
}

pub async fn delete_memory(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    memory_id: Uuid,
) -> AppResult<()> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let removed = state
        .repos
        .virtual_contacts
        .delete_memory(contact_id, memory_id)
        .await?;
    if !removed {
        return Err(AppError::not_found());
    }
    let now = Utc::now();
    audit(
        state,
        contact_id,
        caller.id,
        "memory_deleted",
        serde_json::json!({"memory_id": memory_id}),
        now,
    )
    .await;
    append_owner_sync(
        state,
        caller.id,
        "virtual_contact.memory.updated",
        contact_id,
        serde_json::json!({"contact_id": contact_id, "memory_id": memory_id, "action": "deleted"}),
        now,
    )
    .await;
    Ok(())
}

pub async fn clear_memories(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    source: Option<MemorySource>,
) -> AppResult<ClearMemoriesResponse> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let deleted_count = state
        .repos
        .virtual_contacts
        .clear_memories(contact_id, source)
        .await?;
    let now = Utc::now();
    audit(
        state,
        contact_id,
        caller.id,
        "memory_clear",
        serde_json::json!({"source": source, "cleared_at": now, "deleted_count": deleted_count}),
        now,
    )
    .await;
    append_owner_sync(
        state,
        caller.id,
        "virtual_contact.memory.updated",
        contact_id,
        serde_json::json!({"contact_id": contact_id, "action": "cleared", "source": source}),
        now,
    )
    .await;
    Ok(ClearMemoriesResponse {
        contact_id,
        deleted_count,
        cleared_at: now,
        source,
    })
}

// ---------------------------------------------------------------------------
// Persona distillations (P1 deterministic; P2 sandbox LLM)
// ---------------------------------------------------------------------------
pub async fn create_distillation(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    req: CreateDistillationRequest,
) -> AppResult<DistillationView> {
    let (user, _vc) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let mode = req.mode.unwrap_or_else(|| "preview".to_string());
    if !matches!(mode.as_str(), "preview" | "apply") {
        return Err(AppError::validation("mode", "mode 必须是 preview 或 apply"));
    }
    if state
        .repos
        .virtual_contacts
        .has_running_distillation(contact_id)
        .await?
    {
        return Err(AppError::conflict(
            "distillation_not_ready",
            "已有进行中的蒸馏任务",
        ));
    }
    // A manual distillation request supersedes any pending debounced auto job
    // (the samples it would have used are already being distilled now);
    // `force=true` is accepted for clients that want to explicitly force a
    // fresh run with the latest samples.
    let _force = req.force.unwrap_or(false);
    let _ = state
        .repos
        .virtual_contacts
        .delete_distill_job(contact_id)
        .await;
    let sample_texts =
        crate::services::persona::load_distill_samples(&state.repos, contact_id, caller.id).await?;
    if sample_texts.len() < 3 {
        let mut body = serde_json::Map::new();
        body.insert(
            "reason".into(),
            serde_json::json!("insufficient_impersonation_samples"),
        );
        body.insert("sample_count".into(), serde_json::json!(sample_texts.len()));
        return Err(AppError::validation_details(
            "代发文本样本不足 3 条，无法蒸馏人格",
            body,
        ));
    }
    let now = Utc::now();
    let sample_hash = crate::services::persona::sample_hash(&sample_texts);
    // Async state machine pending -> running -> succeeded/failed, executed by
    // `DistillationWorker` (see workers/distillation_worker.rs) using the
    // owner's BYOK key + immortal-skill 7-dimension JSON schema. Samples are
    // only impersonation memories/messages (`source='impersonation'`); AI
    // memories/replies and friend messages are never read.
    let distillation = PersonaDistillation {
        id: Uuid::new_v4(),
        contact_id,
        requested_by: caller.id,
        mode: mode.clone(),
        status: DistillationStatus::Pending,
        message_count: sample_texts.len() as i32,
        sample_hash: Some(sample_hash),
        result_persona: None,
        error_code: None,
        applied_at: None,
        applied_by: None,
        created_at: now,
        started_at: None,
        finished_at: None,
        trigger_source: "manual".to_string(),
        provider: None,
        model: None,
        attempt_count: 0,
    };
    let saved = state
        .repos
        .virtual_contacts
        .create_distillation(distillation)
        .await?;
    audit(
        state,
        contact_id,
        caller.id,
        "persona_distill_requested",
        serde_json::json!({"distillation_id": saved.id, "mode": mode, "message_count": saved.message_count}),
        now,
    )
    .await;
    if let Err(err) = state
        .vc_queue
        .enqueue(
            crate::services::vc_queue::VcQueueKind::Distill,
            saved.id,
            serde_json::json!({
                "v": 1,
                "distillation_id": saved.id,
                "contact_id": contact_id,
            }),
        )
        .await
    {
        tracing::warn!(error = %err, distillation_id = %saved.id, "failed to enqueue distillation to Redis; DB polling fallback will process it");
    }
    Ok(DistillationView::from(&saved))
}

pub async fn list_distillations(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    limit: Option<i64>,
    cursor: Option<&str>,
) -> AppResult<DistillationListResponse> {
    owner_guard(state, caller, contact_id).await?;
    let (limit, offset) = parse_pagination(limit, cursor, 20, 100)?;
    let (rows, has_more) = state
        .repos
        .virtual_contacts
        .list_distillations(contact_id, limit, offset)
        .await?;
    Ok(DistillationListResponse {
        items: rows.iter().map(DistillationView::from).collect(),
        next_cursor: next_cursor(has_more, offset, limit),
        has_more,
    })
}

pub async fn get_distillation(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    distillation_id: Uuid,
) -> AppResult<DistillationView> {
    owner_guard(state, caller, contact_id).await?;
    let row = state
        .repos
        .virtual_contacts
        .find_distillation(contact_id, distillation_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok(DistillationView::from(&row))
}

pub async fn apply_distillation(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    distillation_id: Uuid,
    req: ApplyDistillationRequest,
) -> AppResult<VirtualContactView> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let mode = req.mode.unwrap_or_else(|| "replace".to_string());
    if mode != "replace" {
        return Err(AppError::validation("mode", "仅支持 mode=replace"));
    }
    let Some(distillation) = state
        .repos
        .virtual_contacts
        .find_distillation(contact_id, distillation_id)
        .await?
    else {
        return Err(AppError::not_found());
    };
    if distillation.status != DistillationStatus::Succeeded {
        return Err(AppError::conflict(
            "distillation_not_ready",
            "蒸馏任务尚未成功",
        ));
    }
    let Some(persona) = distillation.result_persona.clone() else {
        return Err(AppError::conflict("distillation_not_ready", "蒸馏结果为空"));
    };
    let now = Utc::now();
    state
        .repos
        .virtual_contacts
        .apply_distillation(contact_id, distillation_id, caller.id, Some(persona), now)
        .await?
        .ok_or_else(AppError::not_found)?;
    audit(
        state,
        contact_id,
        caller.id,
        "persona_distill_apply",
        serde_json::json!({"distillation_id": distillation_id}),
        now,
    )
    .await;
    let (updated_user, updated_vc) = load_contact(state, contact_id).await?;
    let view = build_vc_view(state, caller, &updated_user, &updated_vc).await?;
    let payload = serde_json::json!({"virtual_contact": view});
    let mut recipients = vec![caller.id];
    if let Ok((rows, _)) = state
        .repos
        .friendships
        .list_for_user(
            contact_id,
            None,
            Some(FriendshipStatus::Accepted),
            10_000,
            0,
        )
        .await
    {
        for f in rows {
            let other = if f.requester_id == contact_id {
                f.addressee_id
            } else {
                f.requester_id
            };
            if !recipients.contains(&other) {
                recipients.push(other);
            }
        }
    }
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "virtual_contact.updated",
                "user",
                Some(contact_id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "virtual_contact.updated", payload, now).await;
    Ok(view)
}

// ---------------------------------------------------------------------------
// Runs & thought/tool events
// ---------------------------------------------------------------------------
pub async fn list_runs(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    status: Option<VcRunStatus>,
    limit: Option<i64>,
    cursor: Option<&str>,
) -> AppResult<VcRunListResponse> {
    owner_guard(state, caller, contact_id).await?;
    let (limit, offset) = parse_pagination(limit, cursor, 20, 100)?;
    let (rows, has_more) = state
        .repos
        .virtual_contacts
        .list_runs(contact_id, status, limit, offset)
        .await?;
    Ok(VcRunListResponse {
        items: rows.iter().map(VcRunView::from).collect(),
        next_cursor: next_cursor(has_more, offset, limit),
        has_more,
    })
}

pub async fn get_run(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    run_id: Uuid,
) -> AppResult<VcRunView> {
    owner_guard(state, caller, contact_id).await?;
    let run = state
        .repos
        .virtual_contacts
        .find_run(contact_id, run_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok(VcRunView::from(&run))
}

fn parse_event_kinds(raw: Option<&str>) -> AppResult<Option<Vec<VcRunEventKind>>> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let mut kinds = Vec::new();
    for part in raw.split(',') {
        let kind = match part.trim() {
            "status" => VcRunEventKind::Status,
            "thought" => VcRunEventKind::Thought,
            "llm_request" => VcRunEventKind::LlmRequest,
            "llm_response" => VcRunEventKind::LlmResponse,
            "tool_call" => VcRunEventKind::ToolCall,
            "tool_result" => VcRunEventKind::ToolResult,
            "error" => VcRunEventKind::Error,
            "final" => VcRunEventKind::Final,
            other => {
                return Err(AppError::validation(
                    "kinds",
                    format!("未知事件类型: {other}"),
                ))
            }
        };
        kinds.push(kind);
    }
    Ok(Some(kinds))
}

pub async fn list_run_events(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    run_id: Uuid,
    after_seq: Option<i64>,
    kinds_raw: Option<&str>,
    limit: Option<i64>,
) -> AppResult<VcRunEventListResponse> {
    owner_guard(state, caller, contact_id).await?;
    state
        .repos
        .virtual_contacts
        .find_run(contact_id, run_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let limit = crate::validation::normalize_limit(limit, 200, 500)?;
    let after_seq = after_seq.unwrap_or(0).max(0);
    let kinds = parse_event_kinds(kinds_raw)?;
    let mut rows = state
        .repos
        .virtual_contacts
        .list_run_events(run_id, after_seq, kinds.as_deref(), limit + 1)
        .await?;
    let has_more = rows.len() as i64 > limit;
    if has_more {
        rows.pop();
    }
    let next_after_seq = if has_more {
        rows.last().map(|e| e.seq)
    } else {
        None
    };
    Ok(VcRunEventListResponse {
        items: rows.iter().map(VcRunEventView::from).collect(),
        next_after_seq,
        has_more,
    })
}

// ---------------------------------------------------------------------------
// Sandbox status/logs + orchestration port (P2 Docker/Pi runtime; P1 port is
// `UnimplementedSandboxOrchestrator`, so mutations return 503 sandbox_unavailable)
// ---------------------------------------------------------------------------
fn sandbox_status_from_session(
    contact_id: Uuid,
    session: Option<SandboxSession>,
    default_image: &str,
    idle: i64,
) -> SandboxStatusView {
    let container_name = format!("zakchat-vc-{contact_id}");
    match session {
        Some(session) => {
            let status = match session.status {
                SandboxSessionStatus::Starting => "starting",
                SandboxSessionStatus::Running => "running",
                SandboxSessionStatus::Stopped => "stopped",
                SandboxSessionStatus::Failed => "failed",
                SandboxSessionStatus::Removed => "removed",
            };
            SandboxStatusView {
                contact_id,
                session_id: Some(session.id),
                container_name: session.container_name,
                image: Some(session.image),
                status: status.to_string(),
                stop_reason: session.stop_reason,
                started_at: Some(session.started_at),
                last_active_at: Some(session.last_active_at),
                stopped_at: session.stopped_at,
                idle_timeout_seconds: idle,
            }
        }
        None => SandboxStatusView {
            contact_id,
            session_id: None,
            container_name,
            image: Some(default_image.to_string()),
            status: "not_created".to_string(),
            stop_reason: None,
            started_at: None,
            last_active_at: None,
            stopped_at: None,
            idle_timeout_seconds: idle,
        },
    }
}

pub async fn sandbox_status(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<SandboxStatusView> {
    owner_guard(state, caller, contact_id).await?;
    let session = state
        .repos
        .virtual_contacts
        .latest_sandbox_session(contact_id)
        .await?;
    Ok(sandbox_status_from_session(
        contact_id,
        session,
        &state.config.sandbox_image,
        state.config.sandbox_idle_timeout_secs,
    ))
}

/// Owner + tombstone check shared by sandbox mutations; returns the image to
/// launch (latest session image, or `SANDBOX_IMAGE` default).
async fn sandbox_write_guard(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<String> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    let image = state
        .repos
        .virtual_contacts
        .latest_sandbox_session(contact_id)
        .await?
        .and_then(|s| {
            if s.status == SandboxSessionStatus::Removed {
                None
            } else {
                Some(s.image)
            }
        })
        .unwrap_or_else(|| state.config.sandbox_image.clone());
    Ok(image)
}

pub async fn sandbox_start(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<SandboxStatusView> {
    let image = sandbox_write_guard(state, caller, contact_id).await?;
    state.sandbox_orchestrator.start(contact_id, &image).await?;
    sandbox_status(state, caller, contact_id).await
}

pub async fn sandbox_stop(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<SandboxStatusView> {
    let _image = sandbox_write_guard(state, caller, contact_id).await?;
    state
        .sandbox_orchestrator
        .stop(contact_id, SandboxStopReason::Manual)
        .await?;
    sandbox_status(state, caller, contact_id).await
}

pub async fn sandbox_restart(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
) -> AppResult<SandboxStatusView> {
    let image = sandbox_write_guard(state, caller, contact_id).await?;
    state
        .sandbox_orchestrator
        .restart(contact_id, &image)
        .await?;
    sandbox_status(state, caller, contact_id).await
}
pub async fn sandbox_exec(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    req: SandboxExecRequest,
) -> AppResult<serde_json::Value> {
    let (user, _) = owner_guard(state, caller, contact_id).await?;
    ensure_not_deleted(&user)?;
    if req.command.trim().is_empty() {
        return Err(AppError::validation("command", "command 不能为空"));
    }
    if let Some(ms) = req.timeout_ms {
        if !(1..=30_000).contains(&ms) {
            return Err(AppError::validation(
                "timeout_ms",
                "timeout_ms 必须在 1-30000 之间",
            ));
        }
    }
    let timeout_ms = req.timeout_ms.unwrap_or(30_000) as u64;
    let result = state
        .sandbox_orchestrator
        .exec(contact_id, &req.command, timeout_ms)
        .await?;
    Ok(serde_json::to_value(result)?)
}

pub async fn list_sandbox_logs(
    state: &AppState,
    caller: &User,
    contact_id: Uuid,
    query: SandboxLogsQuery,
) -> AppResult<SandboxLogListResponse> {
    owner_guard(state, caller, contact_id).await?;
    let limit = crate::validation::normalize_limit(query.limit, 200, 500)?;
    let mut rows = state
        .repos
        .virtual_contacts
        .list_sandbox_logs(
            contact_id,
            query.session_id,
            query.stream,
            query.after_id.unwrap_or(0),
            limit + 1,
        )
        .await?;
    let has_more = rows.len() as i64 > limit;
    if has_more {
        rows.pop();
    }
    let next_cursor = if has_more {
        rows.last().map(|l| encode_offset(l.id))
    } else {
        None
    };
    Ok(SandboxLogListResponse {
        items: rows.iter().map(SandboxLogView::from).collect(),
        next_cursor,
        has_more,
    })
}

#[allow(dead_code)]
fn _unused(_: ErrorBody, _: Relationship, _: GroupRole, _: NewSyncEvent, _: AttachmentStatus) {}
