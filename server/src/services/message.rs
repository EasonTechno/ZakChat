//! Message DTO assembly, send pipeline (validation, idempotency, sync events,
//! realtime wake-up, virtual triggers), pagination, recall, read state.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::attachment::{
    Attachment, AttachmentPurpose, AttachmentStatus, MessageAttachmentView,
};
use crate::models::conversation::{Conversation, ConversationMember, ConversationType};
use crate::models::group::GroupReplyMode;
use crate::models::message::{
    ListMessagesQuery, Message, MessageContentType, MessageListResponse, MessageSource,
    MessageView, SendMessageRequest,
};
use crate::models::user::User;
use crate::models::virtual_contact::{VcTrigger, VcTriggerStatus};
use crate::services::{
    effective_policy, make_sync_event, publish_realtime, sign_attachment, user_summaries,
};
use crate::state::AppState;
use crate::validation::{
    validate_message_text, validate_optional_text, ATTACHMENTS_MAX, MENTIONS_MAX,
    MESSAGE_CAPTION_MAX,
};

#[derive(Debug, Clone)]
pub struct OutgoingInput {
    pub conversation: Conversation,
    pub active_members: Vec<ConversationMember>,
    pub sender_id: Uuid,
    pub actor_id: Option<Uuid>,
    pub source: MessageSource,
    pub attachment_owner_id: Uuid,
    pub client_msg_id: Uuid,
    pub content_type: MessageContentType,
    pub content: Option<String>,
    pub attachment_ids: Vec<Uuid>,
    pub reply_to_message_id: Option<Uuid>,
    pub mentions: Vec<Uuid>,
    pub mention_all: bool,
    pub meta: Value,
    pub now: DateTime<Utc>,
}

fn attachment_view(state: &AppState, attachment: &Attachment) -> MessageAttachmentView {
    let (url, url_expires_at) = sign_attachment(state, attachment);
    MessageAttachmentView {
        id: attachment.id,
        purpose: attachment.purpose,
        filename: attachment.original_filename.clone(),
        mime_type: attachment.mime_type.clone(),
        size_bytes: attachment.size_bytes,
        width: attachment.width,
        height: attachment.height,
        url,
        url_expires_at,
    }
}

pub async fn build_message_views(
    state: &AppState,
    messages: &[Message],
) -> AppResult<Vec<MessageView>> {
    if messages.is_empty() {
        return Ok(Vec::new());
    }
    let sender_ids: Vec<Uuid> = messages.iter().filter_map(|m| m.sender_id).collect();
    let users = state.repos.users.find_users_by_ids(&sender_ids).await?;
    let summaries = user_summaries(state, &users).await?;
    let ids: Vec<Uuid> = messages.iter().map(|m| m.id).collect();
    let attachment_rows = state.repos.messages.list_message_attachments(&ids).await?;
    let mut by_message: HashMap<Uuid, Vec<MessageAttachmentView>> = HashMap::new();
    for (mid, att) in attachment_rows {
        if att.status != AttachmentStatus::Ready || att.deleted_at.is_some() {
            continue;
        }
        by_message
            .entry(mid)
            .or_default()
            .push(attachment_view(state, &att));
    }
    let mut group_nick_cache: HashMap<(Uuid, Uuid), Option<String>> = HashMap::new();
    let mut views = Vec::with_capacity(messages.len());
    for m in messages {
        let deleted = m.deleted_at.is_some();
        let sender = m.sender_id.and_then(|id| summaries.get(&id).cloned());
        let sender_group_nickname = match (m.group_id, m.sender_id) {
            (Some(gid), Some(sid)) => {
                if let Some(cached) = group_nick_cache.get(&(gid, sid)) {
                    cached.clone()
                } else {
                    let nick = state
                        .repos
                        .groups
                        .find_member(gid, sid)
                        .await?
                        .and_then(|gm| gm.group_nickname);
                    group_nick_cache.insert((gid, sid), nick.clone());
                    nick
                }
            }
            _ => None,
        };
        views.push(MessageView {
            id: m.id,
            conversation_id: m.conversation_id,
            group_id: m.group_id,
            seq: m.seq,
            client_msg_id: m.client_msg_id,
            sender,
            sender_group_nickname,
            sender_id: m.sender_id,
            source: m.source,
            actor_id: m.actor_id,
            content_type: m.content_type,
            content: if deleted { None } else { m.content.clone() },
            attachments: if deleted {
                Vec::new()
            } else {
                by_message.get(&m.id).cloned().unwrap_or_default()
            },
            reply_to_message_id: m.reply_to_message_id,
            mentions: if deleted {
                Vec::new()
            } else {
                m.mention_user_ids.clone()
            },
            mention_all: if deleted { false } else { m.mention_all },
            meta: if deleted {
                serde_json::json!({})
            } else {
                m.meta.clone()
            },
            edited_at: m.edited_at,
            deleted,
            deleted_at: m.deleted_at,
            delete_kind: m.delete_kind.clone(),
            deleted_by: m.deleted_by,
            created_at: m.created_at,
        });
    }
    Ok(views)
}

pub async fn build_message_view(state: &AppState, message: &Message) -> AppResult<MessageView> {
    let mut views = build_message_views(state, std::slice::from_ref(message)).await?;
    views
        .pop()
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("message view missing")))
}

/// Central OD-08 mute enforcement for every outgoing message path:
/// - AI reply (`source=ai`): the virtual contact sender must not be muted.
/// - Impersonation: both the virtual contact sender and the creator actor must
///   not be muted in the group.
/// - User messages are already checked in `send_message` and re-checked here.
async fn ensure_outgoing_not_muted(state: &AppState, input: &OutgoingInput) -> AppResult<()> {
    if input.conversation.conversation_type != ConversationType::Group {
        return Ok(());
    }
    if input.source == MessageSource::System {
        return Ok(());
    }
    let Some(group_id) = input.conversation.group_id else {
        return Ok(());
    };
    if crate::services::group::is_member_muted(state, group_id, input.sender_id, input.now).await? {
        let message = match input.source {
            MessageSource::Impersonation => "该账号已被禁言，无法代发",
            MessageSource::Ai => "该账号已被禁言",
            _ => "你已被禁言",
        };
        return Err(AppError::forbidden("muted", message));
    }
    if input.source == MessageSource::Impersonation {
        if let Some(actor_id) = input.actor_id {
            if actor_id != input.sender_id
                && crate::services::group::is_member_muted(state, group_id, actor_id, input.now)
                    .await?
            {
                return Err(AppError::forbidden("muted", "你已被禁言，无法代发"));
            }
        }
    }
    Ok(())
}

/// `@全体成员` policy: only group owner/admin `user` messages may set it.
/// Direct conversations → 422; impersonation/AI/virtual identities → 403.
async fn ensure_mention_all_allowed(state: &AppState, input: &OutgoingInput) -> AppResult<()> {
    if !input.mention_all {
        return Ok(());
    }
    if input.source != MessageSource::User {
        return Err(AppError::forbidden(
            "mention_all_forbidden",
            "该账号不可使用 @全体成员",
        ));
    }
    if input.conversation.conversation_type != ConversationType::Group {
        return Err(AppError::validation("mention_all", "仅群聊支持 @全体成员"));
    }
    let Some(group_id) = input.conversation.group_id else {
        return Err(AppError::validation("mention_all", "仅群聊支持 @全体成员"));
    };
    let member = state
        .repos
        .groups
        .find_member(group_id, input.sender_id)
        .await?;
    let Some(member) = member.filter(|m| m.left_at.is_none()) else {
        return Err(AppError::forbidden("not_group_member", "不是该群成员"));
    };
    if !member.role.is_manager() {
        return Err(AppError::forbidden(
            "mention_all_forbidden",
            "只有群主或管理员可以使用 @全体成员",
        ));
    }
    Ok(())
}

async fn validate_message_body(
    state: &AppState,
    input: &OutgoingInput,
) -> AppResult<(Option<String>, Vec<Attachment>, Vec<Uuid>)> {
    if input.content_type == MessageContentType::System {
        return Err(AppError::validation(
            "content_type",
            "不能通过该接口发送 system 消息",
        ));
    }
    if input.mention_all && input.conversation.conversation_type != ConversationType::Group {
        return Err(AppError::validation("mention_all", "仅群聊支持 @全体成员"));
    }
    let attachments_empty = input.attachment_ids.is_empty();
    let mut attachment_rows: Vec<Attachment> = Vec::new();
    let content = match input.content_type {
        MessageContentType::Text => {
            if !attachments_empty {
                return Err(AppError::validation(
                    "attachment_ids",
                    "文本消息不能携带附件",
                ));
            }
            Some(validate_message_text(
                input.content.as_deref().unwrap_or(""),
            )?)
        }
        MessageContentType::Image | MessageContentType::File => {
            if input.attachment_ids.len() > ATTACHMENTS_MAX {
                return Err(AppError::too_many_attachments(format!(
                    "附件数量不能超过 {ATTACHMENTS_MAX}"
                )));
            }
            if attachments_empty {
                return Err(AppError::validation(
                    "attachment_ids",
                    "图片/文件消息至少需要一个附件",
                ));
            }
            let content =
                validate_optional_text("content", input.content.as_deref(), MESSAGE_CAPTION_MAX)?;
            let found = state
                .repos
                .attachments
                .find_many(&input.attachment_ids)
                .await?;
            let map: HashMap<Uuid, Attachment> = found.into_iter().map(|a| (a.id, a)).collect();
            for aid in &input.attachment_ids {
                let Some(att) = map.get(aid) else {
                    return Err(AppError::validation("attachment_ids", "附件不存在"));
                };
                if att.uploader_id != input.attachment_owner_id {
                    return Err(AppError::forbidden("forbidden", "不能使用他人的附件"));
                }
                let expected = if input.content_type == MessageContentType::Image {
                    AttachmentPurpose::ChatImage
                } else {
                    AttachmentPurpose::ChatFile
                };
                if att.purpose != expected || att.status != AttachmentStatus::Ready {
                    return Err(AppError::validation(
                        "attachment_ids",
                        "附件用途不匹配或尚未完成上传",
                    ));
                }
                if input.content_type == MessageContentType::Image
                    && !att.mime_type.starts_with("image/")
                {
                    return Err(AppError::validation(
                        "attachment_ids",
                        "图片附件的 mime_type 必须是 image/*",
                    ));
                }
                if state.repos.attachments.is_linked(att.id).await? {
                    return Err(AppError::validation(
                        "attachment_ids",
                        "附件已被其他消息或动态使用",
                    ));
                }
                attachment_rows.push(att.clone());
            }
            content
        }
        MessageContentType::System => unreachable!(),
    };
    if let Some(reply_id) = input.reply_to_message_id {
        let reply = state.repos.messages.find_message(reply_id).await?;
        match reply {
            Some(m) if m.conversation_id == input.conversation.id && m.deleted_at.is_none() => {}
            _ => {
                return Err(AppError::validation(
                    "reply_to_message_id",
                    "引用的消息不存在、已撤回或不在同一会话",
                ))
            }
        }
    }
    let mut mentions = Vec::new();
    for uid in &input.mentions {
        if !mentions.contains(uid) {
            mentions.push(*uid);
        }
    }
    if mentions.len() > MENTIONS_MAX {
        return Err(AppError::validation(
            "mentions",
            format!("mentions 不能超过 {MENTIONS_MAX} 个"),
        ));
    }
    for uid in &mentions {
        if !input.active_members.iter().any(|m| m.user_id == *uid) {
            return Err(AppError::validation(
                "mentions",
                "被提及用户必须是会话活跃成员",
            ));
        }
    }
    Ok((content, attachment_rows, mentions))
}

/// Inserts a message (regular, impersonation or AI reply), emits sync events
/// and a realtime wake-up envelope. Returns (message, view, created, active_member_ids).
pub async fn persist_outgoing(
    state: &AppState,
    input: OutgoingInput,
) -> AppResult<(Message, MessageView, bool, Vec<Uuid>)> {
    if let Some(existing) = state
        .repos
        .messages
        .find_by_sender_client_msg(input.sender_id, input.client_msg_id)
        .await?
    {
        if existing.conversation_id != input.conversation.id {
            return Err(AppError::conflict(
                "conflict",
                "client_msg_id 已在其他会话使用",
            ));
        }
        let view = build_message_view(state, &existing).await?;
        let recipients = input.active_members.iter().map(|m| m.user_id).collect();
        return Ok((existing, view, false, recipients));
    }
    ensure_mention_all_allowed(state, &input).await?;
    ensure_outgoing_not_muted(state, &input).await?;
    let (content, attachments, mentions) = validate_message_body(state, &input).await?;
    let message = Message {
        id: Uuid::new_v4(),
        conversation_id: input.conversation.id,
        group_id: input.conversation.group_id,
        seq: 0,
        client_msg_id: input.client_msg_id,
        sender_id: Some(input.sender_id),
        source: input.source,
        actor_id: input.actor_id,
        content_type: input.content_type,
        content,
        reply_to_message_id: input.reply_to_message_id,
        mention_user_ids: mentions,
        mention_all: input.mention_all,
        meta: input.meta,
        edited_at: None,
        deleted_at: None,
        delete_kind: None,
        deleted_by: None,
        created_at: input.now,
    };
    let attachment_ids: Vec<Uuid> = attachments.iter().map(|a| a.id).collect();
    let bundle = crate::repos::NewMessageBundle {
        message,
        attachment_ids,
        sync_events: Vec::new(),
    };
    let saved = state.repos.messages.insert_message_bundle(bundle).await?;
    let view = build_message_view(state, &saved).await?;
    // Automatic virtual-contact global memory:
    // - impersonation -> source='impersonation' (creator-authored voice)
    // - AI reply -> source='ai' (kept distinct; excluded from distillation)
    // Text-only, deduplicated and bounded; best-effort so the message is never lost.
    if let Some((memory_source, importance)) = match saved.source {
        MessageSource::Impersonation => Some((
            crate::models::virtual_contact::MemorySource::Impersonation,
            4i16,
        )),
        MessageSource::Ai => Some((crate::models::virtual_contact::MemorySource::Ai, 2i16)),
        _ => None,
    } {
        if let Err(err) = crate::services::memory::record_message_memory(
            state,
            input.sender_id,
            &saved,
            memory_source,
            importance,
            input.now,
        )
        .await
        {
            tracing::warn!(error = %err, message_id = %saved.id, "failed to record automatic virtual contact memory");
        }
    }
    let recipients: Vec<Uuid> = input.active_members.iter().map(|m| m.user_id).collect();
    let payload = serde_json::json!({ "message": view });
    let event = make_sync_event(
        recipients.clone(),
        "message.new",
        "message",
        Some(saved.id),
        Some(saved.conversation_id),
        payload.clone(),
    );
    state.repos.sync.append_events(&[event], input.now).await?;
    publish_realtime(state, &recipients, "message.new", payload, input.now).await;
    // Debounced auto persona re-distillation: best-effort, never blocks/fails
    // message sending. Only `user` / `impersonation` messages schedule jobs
    // (AI replies are excluded to avoid self-reinforcement).
    let member_ids: Vec<Uuid> = input.active_members.iter().map(|m| m.user_id).collect();
    if let Err(err) = crate::services::persona::schedule_auto_distill_for_message(
        &state.repos,
        state.config.distill_debounce_ms,
        &member_ids,
        &saved,
        input.now,
    )
    .await
    {
        tracing::warn!(error = %err, message_id = %saved.id, "failed to schedule auto persona distillation");
    }
    Ok((saved, view, true, recipients))
}

async fn enqueue_virtual_triggers(
    state: &AppState,
    conversation: &Conversation,
    active_members: &[ConversationMember],
    sender_id: Uuid,
    message: &Message,
    now: DateTime<Utc>,
) -> AppResult<()> {
    if message.source != MessageSource::User {
        return Ok(());
    }
    let member_ids: Vec<Uuid> = active_members.iter().map(|m| m.user_id).collect();
    let users = state.repos.users.find_users_by_ids(&member_ids).await?;
    for user in users
        .into_iter()
        .filter(|u| u.is_virtual && u.deleted_at.is_none())
    {
        let Some((_, vc)) = state
            .repos
            .virtual_contacts
            .find_virtual_contact(user.id)
            .await?
        else {
            continue;
        };
        let is_group = conversation.conversation_type == ConversationType::Group;
        let candidate = !is_group
            || vc.group_reply_mode == GroupReplyMode::All
            || message.mention_user_ids.contains(&user.id);
        let muted = if is_group {
            match conversation.group_id {
                Some(gid) => {
                    crate::services::group::is_member_muted(state, gid, user.id, now).await?
                }
                None => false,
            }
        } else {
            false
        };
        let policy = effective_policy(state, user.id, sender_id).await?;
        let (status, skip_reason) = if muted {
            (VcTriggerStatus::Skipped, Some("muted".to_string()))
        } else if !candidate {
            (VcTriggerStatus::Skipped, Some("not_mentioned".to_string()))
        } else if !policy.auto_reply {
            (VcTriggerStatus::Skipped, Some("auto_reply_off".to_string()))
        } else {
            (VcTriggerStatus::Queued, None)
        };
        let trigger = VcTrigger {
            id: Uuid::new_v4(),
            contact_id: user.id,
            conversation_id: conversation.id,
            group_id: conversation.group_id,
            trigger_message_id: message.id,
            sender_id,
            status,
            skip_reason,
            run_id: None,
            attempt: 0,
            error_code: None,
            available_at: now,
            created_at: now,
            updated_at: now,
        };
        let is_queued = status == VcTriggerStatus::Queued;
        let trigger_id = trigger.id;
        state.repos.virtual_contacts.insert_trigger(trigger).await?;
        if is_queued {
            // Redis Stream wake-up; failures are fine because the worker polls
            // `vc_triggers` (available_at <= now) as a fallback.
            if let Err(err) = state
                .vc_queue
                .enqueue(
                    crate::services::vc_queue::VcQueueKind::Trigger,
                    trigger_id,
                    serde_json::json!({
                        "v": 1,
                        "trigger_id": trigger_id,
                        "contact_id": user.id,
                        "conversation_id": conversation.id,
                    }),
                )
                .await
            {
                tracing::warn!(error = %err, trigger_id = %trigger_id, "failed to enqueue trigger to Redis stream; DB polling fallback will deliver");
            }
        }
    }
    Ok(())
}

pub async fn send_message(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
    req: SendMessageRequest,
) -> AppResult<(MessageView, bool)> {
    let Some(conversation) = state
        .repos
        .conversations
        .find_conversation(conversation_id)
        .await?
    else {
        return Err(AppError::not_found());
    };
    let member = state
        .repos
        .conversations
        .find_member(conversation_id, caller.id)
        .await?;
    let Some(member) = member else {
        return Err(AppError::forbidden("not_in_conversation", "不是该会话成员"));
    };
    if member.left_at.is_some() {
        // Dissolved group history stays readable for former members; sending
        // still reports `group_dissolved` (contract) instead of not_in_conversation.
        if conversation.conversation_type == ConversationType::Group {
            if let Some(gid) = conversation.group_id {
                if state
                    .repos
                    .groups
                    .find_group(gid)
                    .await?
                    .map(|g| g.deleted_at.is_some())
                    .unwrap_or(false)
                {
                    return Err(AppError::forbidden("group_dissolved", "群已解散"));
                }
            }
        }
        return Err(AppError::forbidden("not_in_conversation", "不是该会话成员"));
    }
    let active_members = state
        .repos
        .conversations
        .list_members(conversation_id, true)
        .await?;
    let now = Utc::now();
    match conversation.conversation_type {
        ConversationType::Group => {
            let group_id = conversation.group_id.ok_or_else(AppError::not_found)?;
            let group = state
                .repos
                .groups
                .find_group(group_id)
                .await?
                .ok_or_else(AppError::not_found)?;
            if group.deleted_at.is_some() {
                return Err(AppError::forbidden("group_dissolved", "群已解散"));
            }
            crate::services::group::ensure_member_not_muted(
                state,
                group_id,
                caller.id,
                now,
                "你已被禁言",
            )
            .await?;
        }
        ConversationType::Direct => {
            let Some(peer_id) = active_members
                .iter()
                .map(|m| m.user_id)
                .find(|id| *id != caller.id)
            else {
                return Err(AppError::not_found());
            };
            let peer = state
                .repos
                .users
                .find_user(peer_id)
                .await?
                .ok_or_else(AppError::not_found)?;
            if peer.is_virtual && peer.deleted_at.is_some() {
                return Err(AppError::conflict(
                    "virtual_contact_deleted",
                    "该账号已注销",
                ));
            }
            if !peer.is_virtual && peer.deleted_at.is_some() {
                return Err(AppError::forbidden(
                    "account_disabled",
                    "对方账号已注销或禁用",
                ));
            }
            let friends = state
                .repos
                .friendships
                .find_pair(caller.id, peer_id)
                .await?;
            if !friends
                .map(|f| f.status == crate::models::friend::FriendshipStatus::Accepted)
                .unwrap_or(false)
            {
                return Err(AppError::forbidden("friend_required", "你们还不是好友"));
            }
        }
    }
    let input = OutgoingInput {
        conversation: conversation.clone(),
        active_members: active_members.clone(),
        sender_id: caller.id,
        actor_id: Some(caller.id),
        source: MessageSource::User,
        attachment_owner_id: caller.id,
        client_msg_id: req.client_msg_id,
        content_type: req.content_type,
        content: req.content,
        attachment_ids: req.attachment_ids,
        reply_to_message_id: req.reply_to_message_id,
        mentions: req.mentions,
        mention_all: req.mention_all,
        meta: serde_json::json!({}),
        now,
    };
    let (saved, view, created, _) = persist_outgoing(state, input).await?;
    if created {
        if let Err(err) = enqueue_virtual_triggers(
            state,
            &conversation,
            &active_members,
            caller.id,
            &saved,
            now,
        )
        .await
        {
            tracing::error!(error = %err, "failed to enqueue virtual contact triggers");
        }
    }
    Ok((view, created))
}

pub async fn list_messages(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
    query: ListMessagesQuery,
) -> AppResult<MessageListResponse> {
    let Some(conversation) = state
        .repos
        .conversations
        .find_conversation(conversation_id)
        .await?
    else {
        return Err(AppError::not_found());
    };
    let Some(member) = state
        .repos
        .conversations
        .find_member(conversation_id, caller.id)
        .await?
    else {
        return Err(AppError::forbidden("not_in_conversation", "不是该会话成员"));
    };
    if member.left_at.is_some() {
        let dissolved = conversation.conversation_type == ConversationType::Group
            && match conversation.group_id {
                Some(gid) => state
                    .repos
                    .groups
                    .find_group(gid)
                    .await?
                    .map(|g| g.deleted_at.is_some())
                    .unwrap_or(false),
                None => false,
            };
        if !dissolved {
            return Err(AppError::forbidden("not_in_conversation", "不是该会话成员"));
        }
    }
    let limit = crate::validation::normalize_limit(query.limit, 50, 100)?;
    if let (Some(before), Some(after)) = (query.before_seq, query.after_seq) {
        if before <= after {
            return Err(AppError::validation(
                "before_seq",
                "before_seq 必须大于 after_seq",
            ));
        }
    }
    let (mut messages, has_more, next_before_seq, next_after_seq) =
        if let Some(after) = query.after_seq {
            let mut rows = state
                .repos
                .messages
                .list_messages_after(
                    conversation.id,
                    after.max(member.cleared_before_seq),
                    limit + 1,
                )
                .await?;
            let has_more = rows.len() as i64 > limit;
            if has_more {
                rows.pop();
            }
            rows.reverse();
            let next_after = if has_more {
                rows.first().map(|m| m.seq)
            } else {
                None
            };
            let next_before = rows.last().map(|m| m.seq);
            (rows, has_more, next_before, next_after)
        } else {
            let mut rows = state
                .repos
                .messages
                .list_messages_before(
                    conversation.id,
                    member.cleared_before_seq,
                    query.before_seq,
                    limit + 1,
                )
                .await?;
            let has_more = rows.len() as i64 > limit;
            if has_more {
                rows.pop();
            }
            let next_before = if has_more {
                rows.last().map(|m| m.seq)
            } else {
                None
            };
            let next_after = rows.first().map(|m| m.seq);
            (rows, has_more, next_before, next_after)
        };
    let items = build_message_views(state, &messages).await?;
    messages.clear();
    Ok(MessageListResponse {
        items,
        next_before_seq,
        next_after_seq,
        has_more,
    })
}

pub async fn get_message(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
    message_id: Uuid,
) -> AppResult<MessageView> {
    let Some(conv) = state
        .repos
        .conversations
        .find_conversation(conversation_id)
        .await?
    else {
        return Err(AppError::not_found());
    };
    let Some(member) = state
        .repos
        .conversations
        .find_member(conversation_id, caller.id)
        .await?
    else {
        return Err(AppError::forbidden("not_in_conversation", "不是该会话成员"));
    };
    if member.left_at.is_some() {
        let dissolved = conv.conversation_type == ConversationType::Group
            && match conv.group_id {
                Some(gid) => state
                    .repos
                    .groups
                    .find_group(gid)
                    .await?
                    .map(|g| g.deleted_at.is_some())
                    .unwrap_or(false),
                None => false,
            };
        if !dissolved {
            return Err(AppError::forbidden("not_in_conversation", "不是该会话成员"));
        }
    }
    let message = state
        .repos
        .messages
        .find_message(message_id)
        .await?
        .filter(|m| m.conversation_id == conversation_id)
        .ok_or_else(AppError::not_found)?;
    build_message_view(state, &message).await
}

async fn is_vc_message_creator(
    state: &AppState,
    message: &Message,
    caller_id: Uuid,
) -> AppResult<bool> {
    if !matches!(
        message.source,
        MessageSource::Impersonation | MessageSource::Ai
    ) {
        return Ok(false);
    }
    let Some(sender_id) = message.sender_id else {
        return Ok(false);
    };
    let Some((vuser, _vc)) = state
        .repos
        .virtual_contacts
        .find_virtual_contact(sender_id)
        .await?
    else {
        return Ok(false);
    };
    Ok(vuser.owner_id == Some(caller_id))
}

pub async fn recall_message(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
    message_id: Uuid,
) -> AppResult<MessageView> {
    let Some(conv) = state
        .repos
        .conversations
        .find_conversation(conversation_id)
        .await?
    else {
        return Err(AppError::not_found());
    };
    if conv.conversation_type == ConversationType::Group {
        if let Some(gid) = conv.group_id {
            if state
                .repos
                .groups
                .find_group(gid)
                .await?
                .map(|g| g.deleted_at.is_some())
                .unwrap_or(false)
            {
                return Err(AppError::forbidden("group_dissolved", "群已解散"));
            }
        }
    }
    let member_active = match state
        .repos
        .conversations
        .find_member(conversation_id, caller.id)
        .await?
    {
        Some(member) if member.left_at.is_none() => true,
        Some(_) => false,
        None => false,
    };
    let message = state
        .repos
        .messages
        .find_message(message_id)
        .await?
        .filter(|m| m.conversation_id == conversation_id);
    // The virtual contact's creator may recall messages sent by that contact
    // (AI reply / impersonation) even from a POV direct conversation where the
    // creator is intentionally not a member.
    let vc_creator_allowed = match &message {
        Some(m) => is_vc_message_creator(state, m, caller.id).await?,
        None => false,
    };
    if !member_active && !vc_creator_allowed {
        return Err(AppError::forbidden("not_in_conversation", "不是该会话成员"));
    }
    let Some(message) = message else {
        return Err(AppError::not_found());
    };
    if message.deleted_at.is_some() {
        return build_message_view(state, &message).await;
    }
    let now = Utc::now();
    let mut allowed = false;
    if member_active && message.sender_id == Some(caller.id) {
        let window = state.config.message_recall_window_secs;
        if (now - message.created_at).num_seconds() <= window {
            allowed = true;
        }
    }
    if !allowed && vc_creator_allowed {
        allowed = true;
    }
    if !allowed {
        return Err(AppError::forbidden(
            "forbidden",
            "只有发送者（或角色创建者）可以撤回该消息",
        ));
    }
    tombstone_and_publish(state, caller, conversation_id, message, "recall", now).await
}

/// Deletes a message (any time, unlike the time-limited recall):
/// - the sender can delete their own message;
/// - the virtual contact's creator can delete messages sent by that contact;
/// - group owners/admins can delete any non-system message in their group.
///
/// The message becomes a tombstone visible to both sides and all devices via
/// `message.deleted` sync events (payload includes `action: "delete"`).
pub async fn delete_message(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
    message_id: Uuid,
) -> AppResult<MessageView> {
    let Some(conversation) = state
        .repos
        .conversations
        .find_conversation(conversation_id)
        .await?
    else {
        return Err(AppError::not_found());
    };
    if conversation.conversation_type == ConversationType::Group {
        if let Some(gid) = conversation.group_id {
            if state
                .repos
                .groups
                .find_group(gid)
                .await?
                .map(|g| g.deleted_at.is_some())
                .unwrap_or(false)
            {
                return Err(AppError::forbidden("group_dissolved", "群已解散"));
            }
        }
    }
    let member_active = match state
        .repos
        .conversations
        .find_member(conversation_id, caller.id)
        .await?
    {
        Some(member) if member.left_at.is_none() => true,
        Some(_) => false,
        None => false,
    };
    let message = state
        .repos
        .messages
        .find_message(message_id)
        .await?
        .filter(|m| m.conversation_id == conversation_id);
    let vc_creator_allowed = match &message {
        Some(m) => is_vc_message_creator(state, m, caller.id).await?,
        None => false,
    };
    if !member_active && !vc_creator_allowed {
        return Err(AppError::forbidden("not_in_conversation", "不是该会话成员"));
    }
    let Some(message) = message else {
        return Err(AppError::not_found());
    };
    if message.deleted_at.is_some() {
        return build_message_view(state, &message).await;
    }
    if message.source == MessageSource::System {
        return Err(AppError::forbidden("forbidden", "系统消息不能删除"));
    }
    let mut allowed = member_active && message.sender_id == Some(caller.id);
    if !allowed && vc_creator_allowed {
        allowed = true;
    }
    if !allowed && member_active && conversation.conversation_type == ConversationType::Group {
        if let Some(group_id) = conversation.group_id {
            if let Some(gm) = state.repos.groups.find_member(group_id, caller.id).await? {
                if gm.left_at.is_none()
                    && matches!(
                        gm.role,
                        crate::models::group::GroupRole::Owner
                            | crate::models::group::GroupRole::Admin
                    )
                {
                    allowed = true;
                }
            }
        }
    }
    if !allowed {
        return Err(AppError::forbidden(
            "forbidden",
            "只有发送者、群主/管理员或角色创建者可以删除该消息",
        ));
    }
    let now = Utc::now();
    tombstone_and_publish(state, caller, conversation_id, message, "delete", now).await
}

async fn tombstone_and_publish(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
    message: Message,
    kind: &'static str,
    now: DateTime<Utc>,
) -> AppResult<MessageView> {
    let Some(tombstoned) = state
        .repos
        .messages
        .recall_message(message.id, kind, caller.id, now)
        .await?
    else {
        return Err(AppError::not_found());
    };
    // The attachment rows are already invalidated in the tombstone
    // transaction; remove the private objects too so even leaked object-store
    // URLs/credentials cannot recover the bytes. Best-effort only.
    let revoked_attachments = state
        .repos
        .messages
        .list_message_attachments(std::slice::from_ref(&tombstoned.id))
        .await
        .unwrap_or_default();
    for (_message_id, att) in revoked_attachments {
        if let Err(err) = state
            .storage
            .delete_object(&att.bucket, &att.object_key)
            .await
        {
            tracing::warn!(
                error = %err,
                attachment_id = %att.id,
                "failed to delete revoked attachment object"
            );
        }
    }
    let view = build_message_view(state, &tombstoned).await?;
    let active_members = state
        .repos
        .conversations
        .list_members(conversation_id, true)
        .await?;
    let recipients: Vec<Uuid> = active_members.iter().map(|m| m.user_id).collect();
    let payload = serde_json::json!({
        "message": view,
        "action": kind,
        "actor_id": caller.id,
    });
    let event = make_sync_event(
        recipients.clone(),
        "message.deleted",
        "message",
        Some(tombstoned.id),
        Some(conversation_id),
        payload.clone(),
    );
    state.repos.sync.append_events(&[event], now).await?;
    publish_realtime(state, &recipients, "message.deleted", payload, now).await;
    Ok(view)
}
