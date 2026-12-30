//! Conversations: direct creation, list/detail/settings, read state, clear history.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::cursor::encode_offset;
use crate::error::{AppError, AppResult};
use crate::models::conversation::{
    Conversation, ConversationMember, ConversationType, ConversationView,
    CreateConversationRequest, LastMessagePreview, ReadRequest, ReadStateMember, ReadStateResponse,
    UpdateConversationRequest,
};
use crate::models::group::{Group, GroupMember, GroupSummary};
use crate::models::message::{Message, MessageContentType, MessageSource};
use crate::models::user::{Relationship, User};
use crate::services::{make_sync_event, publish_realtime, sign_attachment, user_summaries};
use crate::state::AppState;

pub async fn group_summary(state: &AppState, group: &Group) -> AppResult<GroupSummary> {
    let avatar = match group.avatar_attachment_id {
        Some(id) => state.repos.attachments.find(id).await?,
        None => None,
    };
    let signed = avatar
        .as_ref()
        .map(|a| sign_attachment(state, a))
        .unwrap_or((None, None));
    Ok(GroupSummary {
        id: group.id,
        name: group.name.clone(),
        avatar_url: signed.0,
        member_count: group.member_count,
        owner_id: group.owner_id,
        group_no: group.group_no.clone(),
        join_mode: group.join_mode,
        is_public: group.searchable,
        deleted_at: group.deleted_at,
    })
}

async fn build_preview(state: &AppState, message: &Message) -> AppResult<LastMessagePreview> {
    let deleted = message.deleted_at.is_some();
    let sender_name = match message.sender_id {
        Some(id) => state
            .repos
            .users
            .find_user(id)
            .await?
            .map(|u| u.display_name),
        None => None,
    };
    let preview = if deleted {
        None
    } else {
        match message.content_type {
            MessageContentType::Image => Some("[图片]".to_string()),
            MessageContentType::File => Some("[文件]".to_string()),
            MessageContentType::Text | MessageContentType::System => message
                .content
                .as_deref()
                .map(|c| c.chars().take(100).collect::<String>()),
        }
    };
    Ok(LastMessagePreview {
        id: message.id,
        seq: message.seq,
        sender_id: message.sender_id,
        sender_display_name: sender_name,
        content_type: message.content_type,
        source: message.source,
        content_preview: preview,
        mention_all: !deleted && message.mention_all,
        deleted,
        delete_kind: message.delete_kind.clone(),
        created_at: message.created_at,
    })
}

pub async fn build_conversation_view(
    state: &AppState,
    caller: &User,
    conversation: &Conversation,
    member: &ConversationMember,
    now: DateTime<Utc>,
) -> AppResult<Option<ConversationView>> {
    let active_members = state
        .repos
        .conversations
        .list_members(conversation.id, true)
        .await?;
    let (peer, group, can_send) = match conversation.conversation_type {
        ConversationType::Direct => {
            let Some(peer_id) = active_members
                .iter()
                .map(|m| m.user_id)
                .find(|id| *id != caller.id)
            else {
                return Ok(None);
            };
            let Some(peer_user) = state.repos.users.find_user(peer_id).await? else {
                return Ok(None);
            };
            let summaries = user_summaries(state, std::slice::from_ref(&peer_user)).await?;
            let summary = summaries.get(&peer_id).cloned();
            let friends = state
                .repos
                .friendships
                .find_pair(caller.id, peer_id)
                .await?;
            let is_friend = friends
                .map(|f| f.status == crate::models::friend::FriendshipStatus::Accepted)
                .unwrap_or(false);
            let peer_usable = peer_user.deleted_at.is_none();
            (summary, None, is_friend && peer_usable)
        }
        ConversationType::Group => {
            let Some(group_id) = conversation.group_id else {
                return Ok(None);
            };
            let Some(g) = state.repos.groups.find_group(group_id).await? else {
                return Ok(None);
            };
            let muted = crate::services::group::member_mute_state(state, group_id, caller.id, now)
                .await?
                != crate::services::group::MuteState::None;
            let can_send = g.deleted_at.is_none() && member.left_at.is_none() && !muted;
            (None, Some(group_summary(state, &g).await?), can_send)
        }
    };
    let last_message = match state.repos.messages.last_message(conversation.id).await? {
        Some(m) if m.seq > member.cleared_before_seq => Some(build_preview(state, &m).await?),
        _ => None,
    };
    let after_seq = member.last_read_seq.max(member.cleared_before_seq);
    let unread_count = state
        .repos
        .messages
        .count_unread(conversation.id, caller.id, after_seq)
        .await?;
    Ok(Some(ConversationView {
        id: conversation.id,
        conversation_type: conversation.conversation_type,
        peer,
        group,
        last_seq: conversation.last_seq,
        last_read_seq: member.last_read_seq,
        cleared_before_seq: member.cleared_before_seq,
        unread_count,
        is_pinned: member.is_pinned,
        is_muted: member.is_muted,
        last_message,
        last_message_at: conversation.last_message_at,
        can_send,
        created_at: conversation.created_at,
        updated_at: conversation.updated_at,
    }))
}

pub async fn start_direct(
    state: &AppState,
    caller: &User,
    req: CreateConversationRequest,
) -> AppResult<(ConversationView, bool)> {
    if req.conversation_type != ConversationType::Direct {
        return Err(AppError::validation("type", "仅支持创建 direct 会话"));
    }
    if req.peer_user_id == caller.id {
        return Err(AppError::validation("peer_user_id", "不能和自己创建会话"));
    }
    let Some(peer) = state.repos.users.find_user(req.peer_user_id).await? else {
        return Err(AppError::not_found());
    };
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
        .find_pair(caller.id, peer.id)
        .await?;
    if !friends
        .map(|f| f.status == crate::models::friend::FriendshipStatus::Accepted)
        .unwrap_or(false)
    {
        return Err(AppError::forbidden(
            "friend_required",
            "直接会话要求好友关系",
        ));
    }
    let now = Utc::now();
    let (conversation, created) = state
        .repos
        .conversations
        .ensure_direct(caller.id, peer.id, now)
        .await?;
    let member = state
        .repos
        .conversations
        .find_member(conversation.id, caller.id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let view = build_conversation_view(state, caller, &conversation, &member, now)
        .await?
        .ok_or_else(AppError::not_found)?;
    Ok((view, created))
}

pub async fn list_conversations(
    state: &AppState,
    caller: &User,
    limit: i64,
    offset: i64,
) -> AppResult<crate::models::conversation::ConversationListResponse> {
    let (rows, has_more) = state
        .repos
        .conversations
        .list_user_conversations(caller.id, limit, offset)
        .await?;
    let now = Utc::now();
    let mut items = Vec::new();
    for (conv, member) in rows {
        if conv.conversation_type == ConversationType::Group {
            if let Some(gid) = conv.group_id {
                if state
                    .repos
                    .groups
                    .find_group(gid)
                    .await?
                    .map(|g| g.deleted_at.is_some())
                    .unwrap_or(true)
                {
                    continue;
                }
            }
        }
        if let Some(view) = build_conversation_view(state, caller, &conv, &member, now).await? {
            items.push(view);
        }
    }
    Ok(crate::models::conversation::ConversationListResponse {
        items,
        next_cursor: if has_more {
            Some(encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

pub async fn load_member_conversation(
    state: &AppState,
    caller_id: Uuid,
    conversation_id: Uuid,
) -> AppResult<(Conversation, ConversationMember)> {
    let conversation = state
        .repos
        .conversations
        .find_conversation(conversation_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let member = state
        .repos
        .conversations
        .find_member(conversation_id, caller_id)
        .await?;
    match member {
        Some(m) if m.left_at.is_none() => Ok((conversation, m)),
        _ => Err(AppError::forbidden("not_in_conversation", "不是该会话成员")),
    }
}

pub async fn get_conversation(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
) -> AppResult<ConversationView> {
    let (conversation, member) =
        load_member_conversation(state, caller.id, conversation_id).await?;
    build_conversation_view(state, caller, &conversation, &member, Utc::now())
        .await?
        .ok_or_else(AppError::not_found)
}

pub async fn update_conversation(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
    req: UpdateConversationRequest,
) -> AppResult<ConversationView> {
    let (conversation, _) = load_member_conversation(state, caller.id, conversation_id).await?;
    let now = Utc::now();
    let member = state
        .repos
        .conversations
        .update_member_settings(conversation.id, caller.id, req.is_pinned, req.is_muted, now)
        .await?
        .ok_or_else(AppError::not_found)?;
    build_conversation_view(state, caller, &conversation, &member, now)
        .await?
        .ok_or_else(AppError::not_found)
}

pub async fn mark_read(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
    req: ReadRequest,
) -> AppResult<ReadStateResponse> {
    if req.seq < 0 {
        return Err(AppError::validation("seq", "seq 必须 >= 0"));
    }
    let (conversation, _) = load_member_conversation(state, caller.id, conversation_id).await?;
    let clamped = req.seq.min(conversation.last_seq);
    let now = Utc::now();
    state
        .repos
        .conversations
        .update_read_cursor(conversation.id, caller.id, clamped, now)
        .await?
        .ok_or_else(AppError::not_found)?;
    let payload = serde_json::json!({ "conversation_id": conversation.id, "user_id": caller.id, "last_read_seq": clamped });
    let event = make_sync_event(
        vec![caller.id],
        "conversation.read",
        "conversation",
        Some(conversation.id),
        Some(conversation.id),
        payload.clone(),
    );
    state.repos.sync.append_events(&[event], now).await?;
    publish_realtime(state, &[caller.id], "conversation.read", payload, now).await;
    read_state(state, caller, conversation_id).await
}

pub async fn read_state(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
) -> AppResult<ReadStateResponse> {
    let (conversation, _) = load_member_conversation(state, caller.id, conversation_id).await?;
    let members = state
        .repos
        .conversations
        .list_members(conversation.id, false)
        .await?;
    Ok(ReadStateResponse {
        conversation_id: conversation.id,
        last_seq: conversation.last_seq,
        members: members
            .into_iter()
            .map(|m| ReadStateMember {
                user_id: m.user_id,
                last_read_seq: m.last_read_seq,
                left_at: m.left_at,
            })
            .collect(),
    })
}

pub async fn clear_history(
    state: &AppState,
    caller: &User,
    conversation_id: Uuid,
) -> AppResult<ConversationView> {
    let (conversation, _) = load_member_conversation(state, caller.id, conversation_id).await?;
    let now = Utc::now();
    let member = state
        .repos
        .conversations
        .clear_history(conversation.id, caller.id, now)
        .await?
        .ok_or_else(AppError::not_found)?;
    build_conversation_view(state, caller, &conversation, &member, now)
        .await?
        .ok_or_else(AppError::not_found)
}

#[allow(dead_code)]
fn _unused(_: Relationship, _: GroupMember, _: MessageSource) {}
