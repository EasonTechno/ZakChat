//! Groups: CRUD, search/join/approval, announcements, members/roles/mute,
//! full-group mute, system messages, leave/dissolve.

use chrono::{DateTime, Utc};
use rand::Rng;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::attachment::{AttachmentPurpose, AttachmentStatus};
use crate::models::conversation::ConversationType;
use crate::models::group::{
    AddGroupMembersRequest, AddGroupMembersResponse, CreateGroupRequest, Group, GroupAnnouncement,
    GroupAnnouncementAckMember, GroupAnnouncementAckResponse, GroupAnnouncementAcksResponse,
    GroupAnnouncementListResponse, GroupAnnouncementView, GroupJoinMode, GroupJoinRequest,
    GroupJoinRequestListResponse, GroupJoinRequestStatus, GroupJoinRequestView, GroupJoinResponse,
    GroupListResponse, GroupMember, GroupMemberListResponse, GroupMemberView, GroupRole,
    GroupSearchItem, GroupSearchResponse, GroupView, JoinGroupRequest, MuteAllRequest,
    UpdateGroupMemberRequest, UpdateGroupRequest,
};
use crate::models::message::{Message, MessageContentType, MessageSource, MessageView};
use crate::models::user::{User, UserSummary};
use crate::services::{make_sync_event, publish_realtime, sign_attachment, user_summaries};
use crate::state::AppState;
use crate::validation::{
    validate_group_name, GROUP_ANNOUNCEMENT_MAX, GROUP_JOIN_MESSAGE_MAX, GROUP_NICKNAME_MAX,
    GROUP_WELCOME_MAX,
};

// ---------------------------------------------------------------------------
// Mute state (individual + full-group mute) — shared OD-08 enforcement
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MuteState {
    None,
    /// `group_members.muted_until > now` (individual mute).
    Individual,
    /// Group-wide mute active and the user is a regular `member`.
    MuteAll,
}

/// Effective mute state of an active group member at `now`.
///
/// Owner/admin are exempt from full-group mute; an individual `muted_until`
/// still applies to whoever it targets (the API never allows muting owners).
pub async fn member_mute_state(
    state: &AppState,
    group_id: Uuid,
    user_id: Uuid,
    now: DateTime<Utc>,
) -> AppResult<MuteState> {
    let Some(member) = state.repos.groups.find_member(group_id, user_id).await? else {
        return Ok(MuteState::None);
    };
    if member.left_at.is_some() {
        return Ok(MuteState::None);
    }
    if member.muted_until.map(|t| t > now).unwrap_or(false) {
        return Ok(MuteState::Individual);
    }
    if member.role == GroupRole::Member {
        if let Some(group) = state.repos.groups.find_group(group_id).await? {
            if group.mute_all_active(now) {
                return Ok(MuteState::MuteAll);
            }
        }
    }
    Ok(MuteState::None)
}

/// Whether a user is currently muted in the group (individual or full-group).
pub async fn is_member_muted(
    state: &AppState,
    group_id: Uuid,
    user_id: Uuid,
    now: DateTime<Utc>,
) -> AppResult<bool> {
    Ok(member_mute_state(state, group_id, user_id, now).await? != MuteState::None)
}

/// Returns `403 muted` when the user is currently muted in the group.
pub async fn ensure_member_not_muted(
    state: &AppState,
    group_id: Uuid,
    user_id: Uuid,
    now: DateTime<Utc>,
    message: &str,
) -> AppResult<()> {
    match member_mute_state(state, group_id, user_id, now).await? {
        MuteState::None => Ok(()),
        MuteState::Individual => Err(AppError::forbidden("muted", message)),
        MuteState::MuteAll => Err(AppError::forbidden("muted", "全员禁言中")),
    }
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------
async fn validate_avatar(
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

async fn group_avatar_url(state: &AppState, group: &Group) -> AppResult<Option<String>> {
    let avatar = match group.avatar_attachment_id {
        Some(id) => state.repos.attachments.find(id).await?,
        None => None,
    };
    Ok(avatar.as_ref().and_then(|a| sign_attachment(state, a).0))
}

fn validate_welcome(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > GROUP_WELCOME_MAX {
        return Err(AppError::validation(
            "welcome",
            format!("welcome 不能超过 {GROUP_WELCOME_MAX} 字符"),
        ));
    }
    Ok(trimmed.to_string())
}

async fn generate_group_no(state: &AppState) -> AppResult<String> {
    for _ in 0..8 {
        let candidate = rand::thread_rng().gen_range(100_000_000u32..=999_999_999u32);
        let candidate = candidate.to_string();
        if state
            .repos
            .groups
            .find_group_by_no(&candidate)
            .await?
            .is_none()
        {
            return Ok(candidate);
        }
    }
    Err(AppError::internal(anyhow::anyhow!(
        "failed to allocate group_no"
    )))
}

pub async fn load_group(state: &AppState, group_id: Uuid) -> AppResult<Group> {
    state
        .repos
        .groups
        .find_group(group_id)
        .await?
        .ok_or_else(AppError::not_found)
}

async fn group_conversation_id(state: &AppState, group_id: Uuid) -> AppResult<Uuid> {
    state
        .repos
        .conversations
        .find_group_conversation(group_id)
        .await?
        .map(|c| c.id)
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("group conversation missing")))
}

async fn conversation_member_ids(
    state: &AppState,
    conversation_id: Uuid,
    active_only: bool,
) -> AppResult<Vec<Uuid>> {
    Ok(state
        .repos
        .conversations
        .list_members(conversation_id, active_only)
        .await?
        .into_iter()
        .map(|m| m.user_id)
        .collect())
}

async fn require_active_member(
    state: &AppState,
    group_id: Uuid,
    user_id: Uuid,
) -> AppResult<GroupMember> {
    match state.repos.groups.find_member(group_id, user_id).await? {
        Some(m) if m.left_at.is_none() => Ok(m),
        _ => Err(AppError::forbidden("not_group_member", "不是该群成员")),
    }
}

/// Read access for group detail/members/announcements: active members always;
/// former members keep read-only access once the group has been dissolved.
async fn require_read_member(
    state: &AppState,
    group: &Group,
    user_id: Uuid,
) -> AppResult<GroupMember> {
    match state.repos.groups.find_member(group.id, user_id).await? {
        Some(m) if m.left_at.is_none() || group.deleted_at.is_some() => Ok(m),
        _ => Err(AppError::forbidden("not_group_member", "不是该群成员")),
    }
}

async fn require_manager(
    state: &AppState,
    group_id: Uuid,
    user_id: Uuid,
    message: &str,
) -> AppResult<GroupMember> {
    let actor = require_active_member(state, group_id, user_id).await?;
    if !actor.role.is_manager() {
        return Err(AppError::forbidden("forbidden", message));
    }
    Ok(actor)
}

fn member_view(
    group: &Group,
    member: &GroupMember,
    user_summary: UserSummary,
    now: DateTime<Utc>,
) -> GroupMemberView {
    let individually_muted = member.muted_until.map(|t| t > now).unwrap_or(false);
    let mute_all_muted = member.role == GroupRole::Member && group.mute_all_active(now);
    GroupMemberView {
        group_id: member.group_id,
        user: user_summary,
        role: member.role,
        group_nickname: member.group_nickname.clone(),
        muted_until: member.muted_until,
        is_muted: member.left_at.is_none() && (individually_muted || mute_all_muted),
        invited_by: member.invited_by,
        joined_at: member.joined_at,
        left_at: member.left_at,
    }
}

fn announcement_event_view(ann: &GroupAnnouncement) -> Value {
    json!({
        "id": ann.id,
        "group_id": ann.group_id,
        "version": ann.version,
        "content": ann.content,
        "published_by_id": ann.published_by,
        "created_at": ann.created_at,
    })
}

/// Inserts a neutral system message (`source=system`, `content_type=system`,
/// `meta.event`) into the group conversation and broadcasts `message.new`.
#[allow(clippy::too_many_arguments)]
async fn insert_group_system_message(
    state: &AppState,
    group_id: Uuid,
    conversation_id: Uuid,
    event: &str,
    content: String,
    extra_meta: Value,
    recipients: &[Uuid],
    now: DateTime<Utc>,
) -> AppResult<MessageView> {
    let mut meta = serde_json::Map::new();
    meta.insert("event".to_string(), json!(event));
    meta.insert("group_id".to_string(), json!(group_id));
    if let Value::Object(map) = extra_meta {
        for (k, v) in map {
            meta.insert(k, v);
        }
    }
    let message = Message {
        id: Uuid::new_v4(),
        conversation_id,
        group_id: Some(group_id),
        seq: 0,
        client_msg_id: Uuid::new_v4(),
        sender_id: None,
        source: MessageSource::System,
        actor_id: None,
        content_type: MessageContentType::System,
        content: Some(content),
        reply_to_message_id: None,
        mention_user_ids: vec![],
        mention_all: false,
        meta: Value::Object(meta),
        edited_at: None,
        deleted_at: None,
        delete_kind: None,
        deleted_by: None,
        created_at: now,
    };
    let saved = state
        .repos
        .messages
        .insert_message_bundle(crate::repos::NewMessageBundle {
            message,
            attachment_ids: vec![],
            sync_events: vec![],
        })
        .await?;
    let view = crate::services::message::build_message_view(state, &saved).await?;
    if !recipients.is_empty() {
        let payload = json!({ "message": view });
        state
            .repos
            .sync
            .append_events(
                &[make_sync_event(
                    recipients.to_vec(),
                    "message.new",
                    "message",
                    Some(saved.id),
                    Some(conversation_id),
                    payload.clone(),
                )],
                now,
            )
            .await?;
        publish_realtime(state, recipients, "message.new", payload, now).await;
    }
    Ok(view)
}

async fn send_welcome_if_configured(
    state: &AppState,
    group: &Group,
    conversation_id: Uuid,
    user_id: Uuid,
    recipients: &[Uuid],
    now: DateTime<Utc>,
) -> AppResult<()> {
    let text = group.welcome.trim();
    if text.is_empty() || recipients.is_empty() {
        return Ok(());
    }
    insert_group_system_message(
        state,
        group.id,
        conversation_id,
        "group_welcome",
        text.to_string(),
        json!({"welcome": true, "user_id": user_id}),
        recipients,
        now,
    )
    .await?;
    Ok(())
}

pub async fn build_group_view(
    state: &AppState,
    group: &Group,
    my_role: GroupRole,
    viewer_id: Uuid,
    now: DateTime<Utc>,
) -> AppResult<GroupView> {
    let conversation_id = group_conversation_id(state, group.id).await?;
    let avatar_url = group_avatar_url(state, group).await?;
    let latest = if group.announcement.trim().is_empty() {
        None
    } else {
        state.repos.groups.latest_announcement(group.id).await?
    };
    let (announcement_id, announcement_updated_at, announcement_acked) = match &latest {
        Some(ann) => {
            let acked = state
                .repos
                .groups
                .find_announcement_ack(ann.id, viewer_id)
                .await?
                .is_some();
            (
                Some(ann.id),
                Some(group.announcement_updated_at.unwrap_or(ann.created_at)),
                acked,
            )
        }
        None => (
            None,
            group.announcement_updated_at,
            group.announcement.trim().is_empty(),
        ),
    };
    let mute_all = group.mute_all_active(now);
    Ok(GroupView {
        id: group.id,
        conversation_id,
        name: group.name.clone(),
        avatar_url,
        owner_id: group.owner_id,
        announcement: group.announcement.clone(),
        announcement_id,
        announcement_updated_at,
        announcement_acked,
        max_members: group.max_members,
        member_count: group.member_count,
        my_role,
        group_no: group.group_no.clone(),
        join_mode: group.join_mode,
        is_public: group.searchable,
        searchable: group.searchable,
        welcome: group.welcome.clone(),
        mute_all,
        mute_all_until: if mute_all { group.mute_all_until } else { None },
        created_at: group.created_at,
        updated_at: group.updated_at,
        deleted_at: group.deleted_at,
    })
}

// ---------------------------------------------------------------------------
// Create / list / get / update / dissolve
// ---------------------------------------------------------------------------
pub async fn create_group(
    state: &AppState,
    caller: &User,
    req: CreateGroupRequest,
) -> AppResult<GroupView> {
    let name = validate_group_name(&req.name)?;
    let avatar_attachment_id = validate_avatar(state, caller, req.avatar_attachment_id).await?;
    let welcome = validate_welcome(req.welcome.as_deref().unwrap_or(""))?;
    let join_mode = req.join_mode.unwrap_or(GroupJoinMode::InviteOnly);
    let searchable = req.searchable.or(req.is_public).unwrap_or(false);
    let mut member_ids: Vec<Uuid> = Vec::new();
    for id in req.member_ids {
        if id != caller.id && !member_ids.contains(&id) {
            member_ids.push(id);
        }
    }
    if member_ids.len() + 1 > 500 {
        return Err(AppError::conflict("group_full", "群成员数量超过上限"));
    }
    let users = state.repos.users.find_users_by_ids(&member_ids).await?;
    if users.len() != member_ids.len() || users.iter().any(|u| u.deleted_at.is_some()) {
        return Err(AppError::validation("member_ids", "成员不存在或已注销"));
    }
    let virtual_count = users.iter().filter(|u| u.is_virtual).count() as i64;
    if virtual_count > state.config.group_max_virtual_contacts {
        return Err(AppError::conflict("group_full", "群内角色账号数量超过上限"));
    }
    let group_no = generate_group_no(state).await?;
    let now = Utc::now();
    let group_id = Uuid::new_v4();
    let conversation_id = Uuid::new_v4();
    let system_message_id = Uuid::new_v4();
    let mut members = vec![GroupMember {
        group_id,
        user_id: caller.id,
        role: GroupRole::Owner,
        group_nickname: None,
        invited_by: None,
        joined_at: now,
        left_at: None,
        muted_until: None,
        updated_at: now,
    }];
    for uid in &member_ids {
        members.push(GroupMember {
            group_id,
            user_id: *uid,
            role: GroupRole::Member,
            group_nickname: None,
            invited_by: Some(caller.id),
            joined_at: now,
            left_at: None,
            muted_until: None,
            updated_at: now,
        });
    }
    let group = Group {
        id: group_id,
        name: name.clone(),
        avatar_attachment_id,
        owner_id: caller.id,
        announcement: String::new(),
        announcement_updated_at: None,
        max_members: 500,
        member_count: members.len() as i32,
        group_no: group_no.clone(),
        join_mode,
        searchable,
        welcome: welcome.clone(),
        mute_all: false,
        mute_all_until: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let conversation = crate::models::conversation::Conversation {
        id: conversation_id,
        conversation_type: ConversationType::Group,
        group_id: Some(group_id),
        direct_key: None,
        last_seq: 1,
        last_message_id: Some(system_message_id),
        last_message_at: Some(now),
        created_at: now,
        updated_at: now,
    };
    let system_message = Message {
        id: system_message_id,
        conversation_id,
        group_id: Some(group_id),
        seq: 1,
        client_msg_id: Uuid::new_v4(),
        sender_id: None,
        source: MessageSource::System,
        actor_id: None,
        content_type: MessageContentType::System,
        content: Some(format!("{} 创建了群聊", caller.display_name)),
        reply_to_message_id: None,
        mention_user_ids: vec![],
        mention_all: false,
        meta: json!({"event": "group_created", "group_id": group_id, "name": name, "actor_id": caller.id}),
        edited_at: None,
        deleted_at: None,
        delete_kind: None,
        deleted_by: None,
        created_at: now,
    };
    let group_view = GroupView {
        id: group_id,
        conversation_id,
        name: name.clone(),
        avatar_url: None,
        owner_id: caller.id,
        announcement: String::new(),
        announcement_id: None,
        announcement_updated_at: None,
        announcement_acked: true,
        max_members: 500,
        member_count: members.len() as i32,
        my_role: GroupRole::Owner,
        group_no,
        join_mode,
        is_public: searchable,
        searchable,
        welcome: welcome.clone(),
        mute_all: false,
        mute_all_until: None,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let system_view = MessageView {
        id: system_message_id,
        conversation_id,
        group_id: Some(group_id),
        seq: 1,
        client_msg_id: system_message.client_msg_id,
        sender: None,
        sender_group_nickname: None,
        sender_id: None,
        source: MessageSource::System,
        actor_id: None,
        content_type: MessageContentType::System,
        content: system_message.content.clone(),
        attachments: vec![],
        reply_to_message_id: None,
        mentions: vec![],
        mention_all: false,
        meta: system_message.meta.clone(),
        edited_at: None,
        deleted: false,
        deleted_at: None,
        delete_kind: None,
        deleted_by: None,
        created_at: now,
    };
    let member_ids_for_events: Vec<Uuid> = members.iter().map(|m| m.user_id).collect();
    let sync_events = vec![
        make_sync_event(
            member_ids_for_events.clone(),
            "group.updated",
            "group",
            Some(group_id),
            Some(conversation_id),
            json!({"group": group_view}),
        ),
        make_sync_event(
            member_ids_for_events.clone(),
            "message.new",
            "message",
            Some(system_message_id),
            Some(conversation_id),
            json!({"message": system_view}),
        ),
    ];
    let bundle = crate::repos::GroupBundle {
        group,
        conversation,
        members,
        system_message,
        sync_events,
    };
    let saved = state.repos.groups.create_group_bundle(bundle).await?;
    publish_realtime(
        state,
        &member_ids_for_events,
        "group.updated",
        json!({"group": group_view}),
        now,
    )
    .await;
    build_group_view(state, &saved, GroupRole::Owner, caller.id, now).await
}

pub async fn list_groups(
    state: &AppState,
    caller: &User,
    limit: i64,
    offset: i64,
) -> AppResult<GroupListResponse> {
    let (rows, has_more) = state
        .repos
        .groups
        .list_user_groups(caller.id, limit, offset)
        .await?;
    let now = Utc::now();
    let mut items = Vec::with_capacity(rows.len());
    for (group, member) in rows {
        items.push(build_group_view(state, &group, member.role, caller.id, now).await?);
    }
    Ok(GroupListResponse {
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

pub async fn get_group(state: &AppState, caller: &User, group_id: Uuid) -> AppResult<GroupView> {
    let group = load_group(state, group_id).await?;
    let member = require_read_member(state, &group, caller.id).await?;
    build_group_view(state, &group, member.role, caller.id, Utc::now()).await
}

pub async fn update_group(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    req: UpdateGroupRequest,
) -> AppResult<GroupView> {
    let mut group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    let actor = require_active_member(state, group_id, caller.id).await?;
    if !actor.role.is_manager() {
        return Err(AppError::forbidden(
            "forbidden",
            "只有群主或管理员可以修改群资料",
        ));
    }
    let now = Utc::now();
    let old_name = group.name.clone();
    let mut name_change: Option<(String, String)> = None;
    if let Some(name) = req.name {
        let validated = validate_group_name(&name)?;
        if validated != group.name {
            name_change = Some((old_name, validated.clone()));
            group.name = validated;
        }
    }
    let mut avatar_changed = false;
    if let Some(avatar_opt) = req.avatar_attachment_id {
        let new_avatar = match avatar_opt {
            Some(id) => validate_avatar(state, caller, Some(id)).await?,
            None => None,
        };
        if group.avatar_attachment_id != new_avatar {
            group.avatar_attachment_id = new_avatar;
            avatar_changed = true;
        }
    }
    let old_announcement = group.announcement.clone();
    let mut published_announcement: Option<GroupAnnouncement> = None;
    let mut announcement_cleared = false;
    if let Some(announcement) = req.announcement {
        let trimmed = announcement.trim();
        if trimmed.chars().count() > GROUP_ANNOUNCEMENT_MAX {
            return Err(AppError::validation(
                "announcement",
                format!("announcement 不能超过 {GROUP_ANNOUNCEMENT_MAX} 字符"),
            ));
        }
        if trimmed != old_announcement {
            if trimmed.is_empty() {
                group.announcement.clear();
                group.announcement_updated_at = None;
                announcement_cleared = true;
            } else {
                published_announcement = Some(
                    state
                        .repos
                        .groups
                        .publish_announcement(group.id, Some(caller.id), trimmed.to_string(), now)
                        .await?,
                );
                group.announcement = trimmed.to_string();
                group.announcement_updated_at = Some(now);
            }
        }
    }
    if let Some(join_mode) = req.join_mode {
        group.join_mode = join_mode;
    }
    if let Some(searchable) = req.searchable.or(req.is_public) {
        group.searchable = searchable;
    }
    if let Some(welcome) = req.welcome {
        group.welcome = validate_welcome(&welcome)?;
    }
    let old_mute_all = group.mute_all_active(now);
    let mut mute_touched = false;
    if let Some(flag) = req.mute_all {
        mute_touched = true;
        if flag {
            group.mute_all = true;
            if group.mute_all_until.map(|t| t <= now).unwrap_or(false) {
                group.mute_all_until = None;
            }
        } else {
            group.mute_all = false;
            group.mute_all_until = None;
        }
    }
    if let Some(until_opt) = req.mute_all_until {
        mute_touched = true;
        match until_opt {
            Some(ts) if ts > now => {
                group.mute_all = true;
                group.mute_all_until = Some(ts);
            }
            _ => {
                group.mute_all = false;
                group.mute_all_until = None;
            }
        }
    }
    if mute_touched && group.mute_all && group.mute_all_until.map(|t| t <= now).unwrap_or(false) {
        group.mute_all = false;
        group.mute_all_until = None;
    }
    let new_mute_all = group.mute_all_active(now);
    if !mute_touched && group.mute_all && group.mute_all_until.map(|t| t <= now).unwrap_or(false) {
        // Expired timestamps do not emit a transition, but keep state tidy.
        group.mute_all = false;
        group.mute_all_until = None;
    }
    group.updated_at = now;
    let saved = state
        .repos
        .groups
        .update_group(group)
        .await?
        .ok_or_else(AppError::not_found)?;
    let view = build_group_view(state, &saved, actor.role, caller.id, now).await?;
    let conversation_id = group_conversation_id(state, saved.id).await?;
    let recipients = conversation_member_ids(state, conversation_id, true).await?;
    let payload = json!({"group": view});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "group.updated",
                "group",
                Some(saved.id),
                Some(conversation_id),
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "group.updated", payload, now).await;

    if let Some(ann) = &published_announcement {
        let ann_payload = json!({
            "group_id": saved.id,
            "group": view,
            "announcement": announcement_event_view(ann),
        });
        state
            .repos
            .sync
            .append_events(
                &[make_sync_event(
                    recipients.clone(),
                    "group.announcement.updated",
                    "group",
                    Some(saved.id),
                    Some(conversation_id),
                    ann_payload.clone(),
                )],
                now,
            )
            .await?;
        publish_realtime(
            state,
            &recipients,
            "group.announcement.updated",
            ann_payload,
            now,
        )
        .await;
    }

    if let Some((old, new)) = name_change {
        insert_group_system_message(
            state,
            saved.id,
            conversation_id,
            "group_name_changed",
            format!("{} 修改群名为「{}」", caller.display_name, new),
            json!({"actor_id": caller.id, "old_name": old, "new_name": new}),
            &recipients,
            now,
        )
        .await?;
    }
    if avatar_changed {
        insert_group_system_message(
            state,
            saved.id,
            conversation_id,
            "group_avatar_changed",
            format!("{} 更新了群头像", caller.display_name),
            json!({"actor_id": caller.id}),
            &recipients,
            now,
        )
        .await?;
    }
    if let Some(ann) = &published_announcement {
        let summary: String = ann.content.chars().take(100).collect();
        insert_group_system_message(
            state,
            saved.id,
            conversation_id,
            "group_announcement_changed",
            format!("{} 更新了群公告", caller.display_name),
            json!({
                "actor_id": caller.id,
                "announcement_id": ann.id,
                "version": ann.version,
                "summary": summary,
                "cleared": false,
            }),
            &recipients,
            now,
        )
        .await?;
    } else if announcement_cleared {
        insert_group_system_message(
            state,
            saved.id,
            conversation_id,
            "group_announcement_changed",
            format!("{} 清除了群公告", caller.display_name),
            json!({"actor_id": caller.id, "cleared": true}),
            &recipients,
            now,
        )
        .await?;
    }
    if old_mute_all != new_mute_all {
        let (event, content) = if new_mute_all {
            (
                "group_mute_all_enabled",
                format!("{} 开启了全员禁言", caller.display_name),
            )
        } else {
            (
                "group_mute_all_disabled",
                format!("{} 关闭了全员禁言", caller.display_name),
            )
        };
        insert_group_system_message(
            state,
            saved.id,
            conversation_id,
            event,
            content,
            json!({
                "actor_id": caller.id,
                "mute_all": new_mute_all,
                "mute_all_until": if new_mute_all { saved.mute_all_until } else { None },
            }),
            &recipients,
            now,
        )
        .await?;
    }
    Ok(view)
}

/// Convenience endpoint `POST /groups/{group_id}/mute-all`.
pub async fn set_mute_all(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    req: MuteAllRequest,
) -> AppResult<GroupView> {
    if req.mute_all.is_none() && req.mute_all_until.is_none() {
        return Err(AppError::validation(
            "mute_all",
            "mute_all 或 mute_all_until 必须提供其一",
        ));
    }
    update_group(
        state,
        caller,
        group_id,
        UpdateGroupRequest {
            name: None,
            avatar_attachment_id: None,
            announcement: None,
            mute_all_until: req.mute_all_until,
            mute_all: req.mute_all,
            join_mode: None,
            searchable: None,
            is_public: None,
            welcome: None,
        },
    )
    .await
}

pub async fn dissolve_group(state: &AppState, caller: &User, group_id: Uuid) -> AppResult<()> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    if group.owner_id != caller.id {
        return Err(AppError::forbidden("forbidden", "只有群主可以解散群"));
    }
    let now = Utc::now();
    let conversation_id = group_conversation_id(state, group_id).await?;
    let recipients = conversation_member_ids(state, conversation_id, true).await?;
    let Some(deleted) = state.repos.groups.soft_delete_group(group_id, now).await? else {
        return Err(AppError::not_found());
    };
    insert_group_system_message(
        state,
        group_id,
        conversation_id,
        "group_dissolved",
        format!("{} 解散了群聊", caller.display_name),
        json!({"actor_id": caller.id}),
        &recipients,
        now,
    )
    .await?;
    let _ = state
        .repos
        .groups
        .leave_all_group_members(group_id, conversation_id, now)
        .await?;
    let payload = json!({"group_id": group_id, "deleted_at": deleted.deleted_at});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "group.dissolved",
                "group",
                Some(group_id),
                Some(conversation_id),
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "group.dissolved", payload, now).await;
    Ok(())
}

// ---------------------------------------------------------------------------
// Members
// ---------------------------------------------------------------------------
pub async fn list_members(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    limit: i64,
    offset: i64,
) -> AppResult<GroupMemberListResponse> {
    let group = load_group(state, group_id).await?;
    require_read_member(state, &group, caller.id).await?;
    let (rows, has_more) = state
        .repos
        .groups
        .list_members(group.id, limit, offset)
        .await?;
    let users: Vec<User> = rows.iter().map(|(_, u)| u.clone()).collect();
    let mut summaries = user_summaries(state, &users).await?;
    let now = Utc::now();
    let items = rows
        .into_iter()
        .filter_map(|(m, u)| {
            summaries
                .remove(&u.id)
                .map(|s| member_view(&group, &m, s, now))
        })
        .collect();
    Ok(GroupMemberListResponse {
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

pub async fn add_members(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    req: AddGroupMembersRequest,
) -> AppResult<AddGroupMembersResponse> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    require_active_member(state, group.id, caller.id).await?;
    let conversation_id = group_conversation_id(state, group.id).await?;
    let now = Utc::now();
    let active_count = state.repos.groups.count_active_members(group.id).await?;
    let active_virtual = state
        .repos
        .groups
        .count_active_virtual_members(group.id)
        .await?;
    let mut added = Vec::new();
    let mut skipped = Vec::new();
    let mut checked = Vec::new();
    for uid in req.user_ids {
        if checked.contains(&uid) {
            skipped.push(uid);
            continue;
        }
        checked.push(uid);
        let Some(user) = state.repos.users.find_user(uid).await? else {
            skipped.push(uid);
            continue;
        };
        if user.deleted_at.is_some() {
            skipped.push(uid);
            continue;
        }
        let existing = state.repos.groups.find_member(group.id, uid).await?;
        if existing.map(|m| m.left_at.is_none()).unwrap_or(false) {
            skipped.push(uid);
            continue;
        }
        if (active_count + added.len() as i64 + 1) > i64::from(group.max_members) {
            return Err(AppError::conflict("group_full", "群成员数量已达上限"));
        }
        if user.is_virtual
            && (active_virtual + added.iter().filter(|u: &&Uuid| *u == &uid).count() as i64 + 1)
                > state.config.group_max_virtual_contacts
        {
            return Err(AppError::conflict("group_full", "群内角色账号数量已达上限"));
        }
        let member = GroupMember {
            group_id: group.id,
            user_id: uid,
            role: GroupRole::Member,
            group_nickname: None,
            invited_by: Some(caller.id),
            joined_at: now,
            left_at: None,
            muted_until: None,
            updated_at: now,
        };
        let saved = state.repos.groups.add_member(member).await?;
        state
            .repos
            .groups
            .add_conversation_member(conversation_id, uid, now)
            .await?;
        let summary = crate::services::user_summary(state, &user).await?;
        let payload =
            json!({"group_id": group.id, "member": member_view(&group, &saved, summary, now)});
        let active_ids = conversation_member_ids(state, conversation_id, true).await?;
        state
            .repos
            .sync
            .append_events(
                &[make_sync_event(
                    active_ids.clone(),
                    "group.member.joined",
                    "group",
                    Some(group.id),
                    Some(conversation_id),
                    payload.clone(),
                )],
                now,
            )
            .await?;
        publish_realtime(state, &active_ids, "group.member.joined", payload, now).await;
        insert_group_system_message(
            state,
            group.id,
            conversation_id,
            "group_member_joined",
            format!("{} 加入了群聊", user.display_name),
            json!({"user_id": uid, "actor_id": caller.id, "invited_by": caller.id}),
            &active_ids,
            now,
        )
        .await?;
        added.push(uid);
    }
    let member_count = state.repos.groups.sync_member_count(group.id).await?;
    if !added.is_empty() {
        let active_ids = conversation_member_ids(state, conversation_id, true).await?;
        send_welcome_if_configured(state, &group, conversation_id, added[0], &active_ids, now)
            .await?;
    }
    Ok(AddGroupMembersResponse {
        group_id: group.id,
        added,
        skipped,
        member_count,
    })
}

pub async fn update_group_member(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    target_id: Uuid,
    req: UpdateGroupMemberRequest,
) -> AppResult<GroupMemberView> {
    let mut group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    let actor = require_active_member(state, group.id, caller.id).await?;
    let Some(mut target) = state
        .repos
        .groups
        .find_member(group.id, target_id)
        .await?
        .filter(|m| m.left_at.is_none())
    else {
        return Err(AppError::not_found());
    };
    let now = Utc::now();
    let old_muted_until = target.muted_until;
    let nickname_provided = req.group_nickname.is_some();
    let muted_provided = req.muted_until.is_some();
    let mut transfer_occurred = false;
    let mut role_change: Option<(GroupRole, GroupRole)> = None;
    let mut saved_opt: Option<GroupMember> = None;
    if let Some(role) = req.role {
        if target.role == GroupRole::Owner && role != GroupRole::Owner {
            return Err(AppError::validation(
                "role",
                "不能直接修改群主角色，请通过转让群主",
            ));
        }
        if role == GroupRole::Owner {
            if actor.role != GroupRole::Owner {
                return Err(AppError::forbidden("forbidden", "只有群主可以转让群主"));
            }
            if target.role != GroupRole::Owner {
                let transferred = state
                    .repos
                    .groups
                    .transfer_group_owner(
                        group.id,
                        target.user_id,
                        actor.user_id,
                        GroupRole::Admin,
                        now,
                    )
                    .await?;
                let Some(updated) = transferred else {
                    return Err(AppError::conflict(
                        "owner_changed",
                        "群主已变更，请刷新后重试",
                    ));
                };
                transfer_occurred = true;
                group.owner_id = target.user_id;
                group.updated_at = now;
                target.role = GroupRole::Owner;
                saved_opt = Some(updated);
            }
        } else {
            if actor.role != GroupRole::Owner {
                return Err(AppError::forbidden("forbidden", "只有群主可以调整成员角色"));
            }
            if target.role != role {
                role_change = Some((target.role, role));
                target.role = role;
            }
        }
    }
    if let Some(nickname) = req.group_nickname {
        if target.user_id != caller.id && actor.role == GroupRole::Member {
            return Err(AppError::forbidden("forbidden", "没有权限修改他人的群昵称"));
        }
        let trimmed = nickname.trim();
        if trimmed.chars().count() > GROUP_NICKNAME_MAX {
            return Err(AppError::validation(
                "group_nickname",
                format!("group_nickname 不能超过 {GROUP_NICKNAME_MAX} 字符"),
            ));
        }
        target.group_nickname = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
    if let Some(muted_until) = req.muted_until {
        if actor.role == GroupRole::Member {
            return Err(AppError::forbidden("forbidden", "没有权限禁言成员"));
        }
        if target.role == GroupRole::Owner
            || (actor.role == GroupRole::Admin && target.role == GroupRole::Admin)
        {
            return Err(AppError::forbidden("forbidden", "不能禁言群主或同级管理员"));
        }
        // `muted_until: null` explicitly lifts the mute; a timestamp (even in
        // the past) sets/updates it.
        target.muted_until = muted_until.map(|t| t.to_utc());
    }
    let saved = match saved_opt {
        Some(existing) if !nickname_provided && !muted_provided => existing,
        _ => {
            target.updated_at = now;
            state
                .repos
                .groups
                .update_group_member(target)
                .await?
                .ok_or_else(AppError::not_found)?
        }
    };
    let target_user = state
        .repos
        .users
        .find_user(saved.user_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let target_summary = crate::services::user_summary(state, &target_user).await?;
    let view = member_view(&group, &saved, target_summary, now);
    let conversation_id = state
        .repos
        .conversations
        .find_group_conversation(group.id)
        .await?
        .map(|c| c.id);
    let recipients: Vec<Uuid> = match conversation_id {
        Some(cid) => conversation_member_ids(state, cid, true).await?,
        None => vec![group.owner_id],
    };
    let payload = json!({"group_id": group.id, "member": view, "owner_id": group.owner_id});
    let mut events = vec![make_sync_event(
        recipients.clone(),
        "group.member.updated",
        "group",
        Some(group.id),
        conversation_id,
        payload.clone(),
    )];
    if transfer_occurred {
        // Previous owner is the caller here; its role is now Admin.
        if let Some(prev_member) = state.repos.groups.find_member(group.id, caller.id).await? {
            let prev_summary = crate::services::user_summary(state, caller).await?;
            let prev_view = member_view(&group, &prev_member, prev_summary, now);
            events.push(make_sync_event(
                recipients.clone(),
                "group.member.updated",
                "group",
                Some(group.id),
                conversation_id,
                json!({"group_id": group.id, "member": prev_view, "owner_id": group.owner_id}),
            ));
        }
        let group_view = build_group_view(state, &group, GroupRole::Admin, caller.id, now).await?;
        events.push(make_sync_event(
            recipients.clone(),
            "group.updated",
            "group",
            Some(group.id),
            conversation_id,
            json!({"group": group_view}),
        ));
    }
    state.repos.sync.append_events(&events, now).await?;
    publish_realtime(state, &recipients, "group.member.updated", payload, now).await;

    if let Some(cid) = conversation_id {
        if transfer_occurred {
            insert_group_system_message(
                state,
                group.id,
                cid,
                "group_owner_transferred",
                format!(
                    "{} 将群主转让给 {}",
                    caller.display_name, target_user.display_name
                ),
                json!({
                    "actor_id": caller.id,
                    "from_user_id": caller.id,
                    "to_user_id": target_user.id,
                }),
                &recipients,
                now,
            )
            .await?;
        } else if let Some((from, to)) = role_change {
            match (from, to) {
                (GroupRole::Member, GroupRole::Admin) => {
                    insert_group_system_message(
                        state,
                        group.id,
                        cid,
                        "group_admin_set",
                        format!(
                            "{} 将 {} 设为管理员",
                            caller.display_name, target_user.display_name
                        ),
                        json!({"actor_id": caller.id, "user_id": target_user.id}),
                        &recipients,
                        now,
                    )
                    .await?;
                }
                (GroupRole::Admin, GroupRole::Member) => {
                    insert_group_system_message(
                        state,
                        group.id,
                        cid,
                        "group_admin_unset",
                        format!(
                            "{} 取消了 {} 的管理员身份",
                            caller.display_name, target_user.display_name
                        ),
                        json!({"actor_id": caller.id, "user_id": target_user.id}),
                        &recipients,
                        now,
                    )
                    .await?;
                }
                _ => {}
            }
        }
        if old_muted_until != saved.muted_until {
            let was_muted = old_muted_until.map(|t| t > now).unwrap_or(false);
            let is_muted_now = saved.muted_until.map(|t| t > now).unwrap_or(false);
            if is_muted_now {
                insert_group_system_message(
                    state,
                    group.id,
                    cid,
                    "group_member_muted",
                    format!(
                        "{} 禁言了 {}",
                        caller.display_name, target_user.display_name
                    ),
                    json!({
                        "actor_id": caller.id,
                        "user_id": target_user.id,
                        "muted_until": saved.muted_until,
                    }),
                    &recipients,
                    now,
                )
                .await?;
            } else if was_muted {
                insert_group_system_message(
                    state,
                    group.id,
                    cid,
                    "group_member_unmuted",
                    format!(
                        "{} 解除了 {} 的禁言",
                        caller.display_name, target_user.display_name
                    ),
                    json!({"actor_id": caller.id, "user_id": target_user.id}),
                    &recipients,
                    now,
                )
                .await?;
            }
        }
    }
    Ok(view)
}

enum LeaveEvent {
    SelfLeave,
    Removed { actor: Box<User> },
}

async fn leave_group_internal(
    state: &AppState,
    group: &Group,
    target: &User,
    event: LeaveEvent,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let conversation_id = state
        .repos
        .conversations
        .find_group_conversation(group.id)
        .await?
        .map(|c| c.id);
    let recipients_before: Vec<Uuid> = match conversation_id {
        Some(cid) => conversation_member_ids(state, cid, true).await?,
        None => vec![],
    };
    if let Some(cid) = conversation_id {
        let (kind, content, meta) = match &event {
            LeaveEvent::SelfLeave => (
                "group_member_left",
                format!("{} 退出了群聊", target.display_name),
                json!({"user_id": target.id, "actor_id": target.id}),
            ),
            LeaveEvent::Removed { actor } => (
                "group_member_removed",
                format!(
                    "{} 将 {} 移出了群聊",
                    actor.display_name, target.display_name
                ),
                json!({"user_id": target.id, "actor_id": actor.id}),
            ),
        };
        insert_group_system_message(
            state,
            group.id,
            cid,
            kind,
            content,
            meta,
            &recipients_before,
            now,
        )
        .await?;
    }
    let _ = state
        .repos
        .groups
        .leave_group_member(group.id, target.id, now)
        .await?;
    if let Some(cid) = conversation_id {
        let _ = state
            .repos
            .conversations
            .set_member_left(cid, target.id, now)
            .await?;
    }
    state.repos.groups.sync_member_count(group.id).await?;
    let recipients: Vec<Uuid> = match conversation_id {
        Some(cid) => conversation_member_ids(state, cid, true).await?,
        None => vec![group.owner_id],
    };
    let payload = json!({"group_id": group.id, "user_id": target.id});
    let mut all = recipients.clone();
    if !all.contains(&target.id) {
        all.push(target.id);
    }
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                all,
                "group.member.left",
                "group",
                Some(group.id),
                conversation_id,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "group.member.left", payload, now).await;
    Ok(())
}

pub async fn remove_member(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    target_id: Uuid,
) -> AppResult<()> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    let actor = require_active_member(state, group.id, caller.id).await?;
    let now = Utc::now();
    if target_id == caller.id {
        if actor.role == GroupRole::Owner {
            return Err(AppError::conflict(
                "owner_must_transfer",
                "群主需先转让群主才能退群",
            ));
        }
        return leave_group_internal(state, &group, caller, LeaveEvent::SelfLeave, now).await;
    }
    if actor.role == GroupRole::Member {
        return Err(AppError::forbidden(
            "forbidden",
            "只有群主或管理员可以移除成员",
        ));
    }
    let Some(target) = state
        .repos
        .groups
        .find_member(group.id, target_id)
        .await?
        .filter(|m| m.left_at.is_none())
    else {
        return Err(AppError::not_found());
    };
    if target.role == GroupRole::Owner {
        return Err(AppError::forbidden("forbidden", "不能移除群主"));
    }
    if actor.role == GroupRole::Admin && target.role == GroupRole::Admin {
        return Err(AppError::forbidden("forbidden", "管理员不能移除管理员"));
    }
    let target_user = state
        .repos
        .users
        .find_user(target_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    leave_group_internal(
        state,
        &group,
        &target_user,
        LeaveEvent::Removed {
            actor: Box::new(caller.clone()),
        },
        now,
    )
    .await
}

pub async fn leave_group(state: &AppState, caller: &User, group_id: Uuid) -> AppResult<()> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    let actor = require_active_member(state, group.id, caller.id).await?;
    if actor.role == GroupRole::Owner {
        return Err(AppError::conflict(
            "owner_must_transfer",
            "群主需先转让群主才能退群",
        ));
    }
    leave_group_internal(state, &group, caller, LeaveEvent::SelfLeave, Utc::now()).await
}

// ---------------------------------------------------------------------------
// Search / join / approval
// ---------------------------------------------------------------------------
pub async fn search_groups(
    state: &AppState,
    _caller: &User,
    q: &str,
    limit: i64,
    offset: i64,
) -> AppResult<GroupSearchResponse> {
    let query = q.trim();
    if query.is_empty() {
        return Err(AppError::validation("q", "q 不能为空"));
    }
    if query.chars().count() > 64 {
        return Err(AppError::validation("q", "q 不能超过 64 字符"));
    }
    let (rows, has_more) = state
        .repos
        .groups
        .search_groups(query, limit, offset)
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for group in &rows {
        items.push(GroupSearchItem {
            id: group.id,
            group_no: group.group_no.clone(),
            name: group.name.clone(),
            avatar_url: group_avatar_url(state, group).await?,
            member_count: group.member_count,
            max_members: group.max_members,
            join_mode: group.join_mode,
            is_public: group.searchable,
            owner_id: group.owner_id,
        });
    }
    Ok(GroupSearchResponse {
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

async fn join_member_internal(
    state: &AppState,
    group: &Group,
    conversation_id: Uuid,
    user: &User,
    invited_by: Option<Uuid>,
    actor_id: Option<Uuid>,
    now: DateTime<Utc>,
) -> AppResult<(GroupMember, Vec<Uuid>)> {
    let member = GroupMember {
        group_id: group.id,
        user_id: user.id,
        role: GroupRole::Member,
        group_nickname: None,
        invited_by,
        joined_at: now,
        left_at: None,
        muted_until: None,
        updated_at: now,
    };
    let saved = state.repos.groups.add_member(member).await?;
    state
        .repos
        .groups
        .add_conversation_member(conversation_id, user.id, now)
        .await?;
    let active_ids = conversation_member_ids(state, conversation_id, true).await?;
    let summary = crate::services::user_summary(state, user).await?;
    let payload = json!({
        "group_id": group.id,
        "member": member_view(group, &saved, summary, now),
    });
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                active_ids.clone(),
                "group.member.joined",
                "group",
                Some(group.id),
                Some(conversation_id),
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &active_ids, "group.member.joined", payload, now).await;
    insert_group_system_message(
        state,
        group.id,
        conversation_id,
        "group_member_joined",
        format!("{} 加入了群聊", user.display_name),
        json!({"user_id": user.id, "actor_id": actor_id, "invited_by": invited_by}),
        &active_ids,
        now,
    )
    .await?;
    state.repos.groups.sync_member_count(group.id).await?;
    Ok((saved, active_ids))
}

async fn join_request_view(
    state: &AppState,
    req: &GroupJoinRequest,
) -> AppResult<GroupJoinRequestView> {
    let user = state
        .repos
        .users
        .find_user(req.user_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let summary = crate::services::user_summary(state, &user).await?;
    Ok(GroupJoinRequestView {
        id: req.id,
        group_id: req.group_id,
        user: summary,
        status: req.status,
        message: req.message.clone(),
        created_at: req.created_at,
        updated_at: req.updated_at,
        reviewed_at: req.reviewed_at,
        reviewed_by: req.reviewed_by,
    })
}

pub async fn join_group(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    req: JoinGroupRequest,
) -> AppResult<(GroupJoinResponse, bool)> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    let message = match req.message.as_deref().map(str::trim) {
        Some("") => None,
        Some(m) if m.chars().count() > GROUP_JOIN_MESSAGE_MAX => {
            return Err(AppError::validation(
                "message",
                format!("message 不能超过 {GROUP_JOIN_MESSAGE_MAX} 字符"),
            ))
        }
        Some(m) => Some(m.to_string()),
        None => None,
    };
    let now = Utc::now();
    if let Some(existing) = state
        .repos
        .groups
        .find_member(group.id, caller.id)
        .await?
        .filter(|m| m.left_at.is_none())
    {
        let view = build_group_view(state, &group, existing.role, caller.id, now).await?;
        return Ok((
            GroupJoinResponse {
                group_id: group.id,
                status: "already_member".to_string(),
                joined: false,
                join_request: None,
                group: Some(view),
            },
            false,
        ));
    }
    let conversation_id = group_conversation_id(state, group.id).await?;
    let active_count = state.repos.groups.count_active_members(group.id).await?;
    if active_count >= i64::from(group.max_members) {
        return Err(AppError::conflict("group_full", "群成员数量已达上限"));
    }
    match group.join_mode {
        GroupJoinMode::InviteOnly => {
            Err(AppError::forbidden("join_forbidden", "该群仅支持邀请加入"))
        }
        GroupJoinMode::Open => {
            let (_, active_ids) = join_member_internal(
                state,
                &group,
                conversation_id,
                caller,
                None,
                Some(caller.id),
                now,
            )
            .await?;
            send_welcome_if_configured(state, &group, conversation_id, caller.id, &active_ids, now)
                .await?;
            let refreshed = load_group(state, group.id).await?;
            let view =
                build_group_view(state, &refreshed, GroupRole::Member, caller.id, now).await?;
            Ok((
                GroupJoinResponse {
                    group_id: group.id,
                    status: "joined".to_string(),
                    joined: true,
                    join_request: None,
                    group: Some(view),
                },
                true,
            ))
        }
        GroupJoinMode::Approval => {
            if let Some(existing) = state
                .repos
                .groups
                .find_pending_join_request(group.id, caller.id)
                .await?
            {
                return Ok((
                    GroupJoinResponse {
                        group_id: group.id,
                        status: "pending".to_string(),
                        joined: false,
                        join_request: Some(join_request_view(state, &existing).await?),
                        group: None,
                    },
                    false,
                ));
            }
            let request = GroupJoinRequest {
                id: Uuid::new_v4(),
                group_id: group.id,
                user_id: caller.id,
                status: GroupJoinRequestStatus::Pending,
                message,
                created_at: now,
                updated_at: now,
                reviewed_at: None,
                reviewed_by: None,
            };
            let saved = state.repos.groups.create_join_request(request).await?;
            let view = join_request_view(state, &saved).await?;
            let members = state
                .repos
                .conversations
                .list_members(conversation_id, true)
                .await?;
            let mut managers = Vec::new();
            for m in members {
                if let Some(gm) = state.repos.groups.find_member(group.id, m.user_id).await? {
                    if gm.left_at.is_none() && gm.role.is_manager() {
                        managers.push(m.user_id);
                    }
                }
            }
            if !managers.is_empty() {
                let payload = json!({"group_id": group.id, "join_request": view});
                state
                    .repos
                    .sync
                    .append_events(
                        &[make_sync_event(
                            managers.clone(),
                            "group.join_request.created",
                            "group",
                            Some(group.id),
                            Some(conversation_id),
                            payload.clone(),
                        )],
                        now,
                    )
                    .await?;
                publish_realtime(state, &managers, "group.join_request.created", payload, now)
                    .await;
            }
            Ok((
                GroupJoinResponse {
                    group_id: group.id,
                    status: "pending".to_string(),
                    joined: false,
                    join_request: Some(view),
                    group: None,
                },
                true,
            ))
        }
    }
}

pub async fn list_join_requests(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    status: Option<GroupJoinRequestStatus>,
    limit: i64,
    offset: i64,
) -> AppResult<GroupJoinRequestListResponse> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    require_manager(
        state,
        group.id,
        caller.id,
        "只有群主或管理员可以查看加群申请",
    )
    .await?;
    let (rows, has_more) = state
        .repos
        .groups
        .list_join_requests(group.id, status, limit, offset)
        .await?;
    let user_ids: Vec<Uuid> = rows.iter().map(|r| r.user_id).collect();
    let users = state.repos.users.find_users_by_ids(&user_ids).await?;
    let mut summaries = user_summaries(state, &users).await?;
    let items = rows
        .into_iter()
        .map(|r| GroupJoinRequestView {
            id: r.id,
            group_id: r.group_id,
            user: summaries.remove(&r.user_id).unwrap_or_else(|| UserSummary {
                id: r.user_id,
                zak_id: String::new(),
                display_name: String::new(),
                avatar_url: None,
                avatar_url_expires_at: None,
                bio: String::new(),
                is_virtual: false,
                deleted_at: None,
            }),
            status: r.status,
            message: r.message,
            created_at: r.created_at,
            updated_at: r.updated_at,
            reviewed_at: r.reviewed_at,
            reviewed_by: r.reviewed_by,
        })
        .collect();
    Ok(GroupJoinRequestListResponse {
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

pub async fn approve_join_request(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    request_id: Uuid,
) -> AppResult<GroupJoinRequestView> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    require_manager(
        state,
        group.id,
        caller.id,
        "只有群主或管理员可以审批加群申请",
    )
    .await?;
    let Some(mut request) = state.repos.groups.find_join_request(request_id).await? else {
        return Err(AppError::not_found());
    };
    if request.group_id != group.id {
        return Err(AppError::not_found());
    }
    match request.status {
        GroupJoinRequestStatus::Approved => return join_request_view(state, &request).await,
        GroupJoinRequestStatus::Rejected => {
            return Err(AppError::conflict(
                "join_request_not_pending",
                "该申请已处理",
            ))
        }
        GroupJoinRequestStatus::Pending => {}
    }
    let now = Utc::now();
    let conversation_id = group_conversation_id(state, group.id).await?;
    let applicant = state
        .repos
        .users
        .find_user(request.user_id)
        .await?
        .filter(|u| u.deleted_at.is_none())
        .ok_or_else(|| AppError::conflict("join_request_invalid", "申请人账号不可用"))?;
    let already_member = state
        .repos
        .groups
        .find_member(group.id, applicant.id)
        .await?
        .map(|m| m.left_at.is_none())
        .unwrap_or(false);
    if !already_member {
        let active_count = state.repos.groups.count_active_members(group.id).await?;
        if active_count >= i64::from(group.max_members) {
            return Err(AppError::conflict("group_full", "群成员数量已达上限"));
        }
        let (_, active_ids) = join_member_internal(
            state,
            &group,
            conversation_id,
            &applicant,
            Some(caller.id),
            Some(caller.id),
            now,
        )
        .await?;
        send_welcome_if_configured(
            state,
            &group,
            conversation_id,
            applicant.id,
            &active_ids,
            now,
        )
        .await?;
    }
    request.status = GroupJoinRequestStatus::Approved;
    request.updated_at = now;
    request.reviewed_at = Some(now);
    request.reviewed_by = Some(caller.id);
    let saved = state
        .repos
        .groups
        .update_join_request(request)
        .await?
        .ok_or_else(AppError::not_found)?;
    let view = join_request_view(state, &saved).await?;
    let payload = json!({"group_id": group.id, "join_request": view});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                vec![applicant.id],
                "group.join_request.approved",
                "group",
                Some(group.id),
                Some(conversation_id),
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(
        state,
        &[applicant.id],
        "group.join_request.approved",
        payload,
        now,
    )
    .await;
    Ok(view)
}

pub async fn reject_join_request(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    request_id: Uuid,
) -> AppResult<GroupJoinRequestView> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    require_manager(
        state,
        group.id,
        caller.id,
        "只有群主或管理员可以审批加群申请",
    )
    .await?;
    let Some(mut request) = state.repos.groups.find_join_request(request_id).await? else {
        return Err(AppError::not_found());
    };
    if request.group_id != group.id {
        return Err(AppError::not_found());
    }
    match request.status {
        GroupJoinRequestStatus::Rejected => return join_request_view(state, &request).await,
        GroupJoinRequestStatus::Approved => {
            return Err(AppError::conflict(
                "join_request_not_pending",
                "该申请已处理",
            ))
        }
        GroupJoinRequestStatus::Pending => {}
    }
    let now = Utc::now();
    request.status = GroupJoinRequestStatus::Rejected;
    request.updated_at = now;
    request.reviewed_at = Some(now);
    request.reviewed_by = Some(caller.id);
    let saved = state
        .repos
        .groups
        .update_join_request(request)
        .await?
        .ok_or_else(AppError::not_found)?;
    let view = join_request_view(state, &saved).await?;
    let conversation_id = state
        .repos
        .conversations
        .find_group_conversation(group.id)
        .await?
        .map(|c| c.id);
    let payload = json!({"group_id": group.id, "join_request": view});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                vec![saved.user_id],
                "group.join_request.rejected",
                "group",
                Some(group.id),
                conversation_id,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(
        state,
        &[saved.user_id],
        "group.join_request.rejected",
        payload,
        now,
    )
    .await;
    Ok(view)
}

// ---------------------------------------------------------------------------
// Announcements
// ---------------------------------------------------------------------------
async fn build_announcement_views(
    state: &AppState,
    group_id: Uuid,
    announcements: &[GroupAnnouncement],
    viewer_id: Uuid,
) -> AppResult<(Vec<GroupAnnouncementView>, i64)> {
    let member_count = state.repos.groups.count_active_members(group_id).await?;
    let publisher_ids: Vec<Uuid> = announcements
        .iter()
        .filter_map(|a| a.published_by)
        .collect();
    let users = state.repos.users.find_users_by_ids(&publisher_ids).await?;
    let summaries = user_summaries(state, &users).await?;
    let mut items = Vec::with_capacity(announcements.len());
    for ann in announcements {
        let acked_at = state
            .repos
            .groups
            .find_announcement_ack(ann.id, viewer_id)
            .await?;
        let acked_count = state.repos.groups.count_announcement_acks(ann.id).await?;
        items.push(GroupAnnouncementView {
            id: ann.id,
            group_id: ann.group_id,
            version: ann.version,
            content: ann.content.clone(),
            published_by: ann
                .published_by
                .and_then(|uid| summaries.get(&uid).cloned()),
            published_by_id: ann.published_by,
            created_at: ann.created_at,
            acked: acked_at.is_some(),
            acked_at,
            acked_count,
            member_count,
            unacked_count: (member_count - acked_count).max(0),
        });
    }
    Ok((items, member_count))
}

pub async fn list_announcements(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    limit: i64,
    offset: i64,
) -> AppResult<GroupAnnouncementListResponse> {
    let group = load_group(state, group_id).await?;
    require_read_member(state, &group, caller.id).await?;
    let (rows, has_more) = state
        .repos
        .groups
        .list_announcements(group.id, limit, offset)
        .await?;
    let (items, _) = build_announcement_views(state, group.id, &rows, caller.id).await?;
    Ok(GroupAnnouncementListResponse {
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

pub async fn ack_announcement(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    announcement_id: Uuid,
) -> AppResult<GroupAnnouncementAckResponse> {
    let group = load_group(state, group_id).await?;
    if group.deleted_at.is_some() {
        return Err(AppError::forbidden("group_dissolved", "群已解散"));
    }
    require_active_member(state, group.id, caller.id).await?;
    state
        .repos
        .groups
        .find_announcement(group.id, announcement_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let now = Utc::now();
    let acked_at = state
        .repos
        .groups
        .ack_announcement(announcement_id, caller.id, now)
        .await?;
    let member_count = state.repos.groups.count_active_members(group.id).await?;
    let acked_count = state
        .repos
        .groups
        .count_announcement_acks(announcement_id)
        .await?;
    let unacked_count = (member_count - acked_count).max(0);
    let response = GroupAnnouncementAckResponse {
        announcement_id,
        group_id: group.id,
        user_id: caller.id,
        acked: true,
        acked_at,
        acked_count,
        member_count,
        unacked_count,
    };
    let conversation_id = group_conversation_id(state, group.id).await?;
    let payload = json!({
        "group_id": group.id,
        "announcement_id": announcement_id,
        "user_id": caller.id,
        "acked": true,
        "acked_at": acked_at,
        "acked_count": acked_count,
        "member_count": member_count,
        "unacked_count": unacked_count,
    });
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                vec![caller.id],
                "group.announcement.acked",
                "group",
                Some(group.id),
                Some(conversation_id),
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(
        state,
        &[caller.id],
        "group.announcement.acked",
        payload,
        now,
    )
    .await;
    Ok(response)
}

pub async fn announcement_acks(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    announcement_id: Uuid,
    limit: i64,
    offset: i64,
) -> AppResult<GroupAnnouncementAcksResponse> {
    let group = load_group(state, group_id).await?;
    require_manager(
        state,
        group.id,
        caller.id,
        "只有群主或管理员可以查看公告已读情况",
    )
    .await?;
    state
        .repos
        .groups
        .find_announcement(group.id, announcement_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let (rows, has_more) = state
        .repos
        .groups
        .list_announcement_ack_status(group.id, announcement_id, limit, offset)
        .await?;
    let users: Vec<User> = rows.iter().map(|(u, _)| u.clone()).collect();
    let mut summaries = user_summaries(state, &users).await?;
    let items: Vec<GroupAnnouncementAckMember> = rows
        .into_iter()
        .filter_map(|(u, acked_at)| {
            summaries
                .remove(&u.id)
                .map(|summary| GroupAnnouncementAckMember {
                    user: summary,
                    acked: acked_at.is_some(),
                    acked_at,
                })
        })
        .collect();
    let member_count = state.repos.groups.count_active_members(group.id).await?;
    let acked_count = state
        .repos
        .groups
        .count_announcement_acks(announcement_id)
        .await?;
    Ok(GroupAnnouncementAcksResponse {
        announcement_id,
        group_id: group.id,
        member_count,
        acked_count,
        unacked_count: (member_count - acked_count).max(0),
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}
