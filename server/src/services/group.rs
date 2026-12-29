//! Groups: CRUD, conversation + system message bootstrap, members, roles, mute, leave/dissolve.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::attachment::{AttachmentPurpose, AttachmentStatus};
use crate::models::group::{
    AddGroupMembersRequest, AddGroupMembersResponse, CreateGroupRequest, Group, GroupListResponse,
    GroupMember, GroupMemberListResponse, GroupMemberView, GroupRole, GroupView,
    UpdateGroupMemberRequest, UpdateGroupRequest,
};
use crate::models::message::{Message, MessageContentType, MessageSource, MessageView};
use crate::models::user::User;
use crate::services::{make_sync_event, publish_realtime, sign_attachment, user_summaries};
use crate::state::AppState;
use crate::validation::{validate_group_name, GROUP_ANNOUNCEMENT_MAX, GROUP_NICKNAME_MAX};

/// Whether a user is an active group member currently muted (`muted_until > now`).
pub async fn is_member_muted(
    state: &AppState,
    group_id: Uuid,
    user_id: Uuid,
    now: DateTime<Utc>,
) -> AppResult<bool> {
    Ok(state
        .repos
        .groups
        .find_member(group_id, user_id)
        .await?
        .map(|m| m.left_at.is_none() && m.muted_until.map(|t| t > now).unwrap_or(false))
        .unwrap_or(false))
}

/// Returns `403 muted` when the user is currently muted in the group.
pub async fn ensure_member_not_muted(
    state: &AppState,
    group_id: Uuid,
    user_id: Uuid,
    now: DateTime<Utc>,
    message: &str,
) -> AppResult<()> {
    if is_member_muted(state, group_id, user_id, now).await? {
        return Err(AppError::forbidden("muted", message));
    }
    Ok(())
}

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

pub async fn load_group(state: &AppState, group_id: Uuid) -> AppResult<Group> {
    state
        .repos
        .groups
        .find_group(group_id)
        .await?
        .ok_or_else(AppError::not_found)
}

pub async fn build_group_view(
    state: &AppState,
    group: &Group,
    my_role: GroupRole,
) -> AppResult<GroupView> {
    let conversation_id = state
        .repos
        .conversations
        .find_group_conversation(group.id)
        .await?
        .map(|c| c.id)
        .ok_or_else(|| AppError::internal(anyhow::anyhow!("group conversation missing")))?;
    let avatar = match group.avatar_attachment_id {
        Some(id) => state.repos.attachments.find(id).await?,
        None => None,
    };
    let avatar_url = avatar.as_ref().and_then(|a| sign_attachment(state, a).0);
    Ok(GroupView {
        id: group.id,
        conversation_id,
        name: group.name.clone(),
        avatar_url,
        owner_id: group.owner_id,
        announcement: group.announcement.clone(),
        max_members: group.max_members,
        member_count: group.member_count,
        my_role,
        created_at: group.created_at,
        updated_at: group.updated_at,
        deleted_at: group.deleted_at,
    })
}

fn member_view(
    member: &GroupMember,
    user_summary: crate::models::user::UserSummary,
) -> GroupMemberView {
    GroupMemberView {
        group_id: member.group_id,
        user: user_summary,
        role: member.role,
        group_nickname: member.group_nickname.clone(),
        muted_until: member.muted_until,
        joined_at: member.joined_at,
        left_at: member.left_at,
    }
}

pub async fn create_group(
    state: &AppState,
    caller: &User,
    req: CreateGroupRequest,
) -> AppResult<GroupView> {
    let name = validate_group_name(&req.name)?;
    let avatar_attachment_id = validate_avatar(state, caller, req.avatar_attachment_id).await?;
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
        max_members: 500,
        member_count: members.len() as i32,
        created_at: now,
        updated_at: now,
        deleted_at: None,
    };
    let conversation = crate::models::conversation::Conversation {
        id: conversation_id,
        conversation_type: crate::models::conversation::ConversationType::Group,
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
        meta: serde_json::json!({"event": "group_created", "group_id": group_id, "name": name}),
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
        max_members: 500,
        member_count: members.len() as i32,
        my_role: GroupRole::Owner,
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
        sender_id: None,
        source: MessageSource::System,
        actor_id: None,
        content_type: MessageContentType::System,
        content: system_message.content.clone(),
        attachments: vec![],
        reply_to_message_id: None,
        mentions: vec![],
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
            serde_json::json!({"group": group_view}),
        ),
        make_sync_event(
            member_ids_for_events.clone(),
            "message.new",
            "message",
            Some(system_message_id),
            Some(conversation_id),
            serde_json::json!({"message": system_view}),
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
        serde_json::json!({"group": group_view}),
        now,
    )
    .await;
    build_group_view(state, &saved, GroupRole::Owner).await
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
    let mut items = Vec::with_capacity(rows.len());
    for (group, member) in rows {
        items.push(build_group_view(state, &group, member.role).await?);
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

pub async fn get_group(state: &AppState, caller: &User, group_id: Uuid) -> AppResult<GroupView> {
    let group = load_group(state, group_id).await?;
    let member = state.repos.groups.find_member(group.id, caller.id).await?;
    let Some(member) = member.filter(|m| m.left_at.is_none()) else {
        return Err(AppError::forbidden("not_group_member", "不是该群成员"));
    };
    build_group_view(state, &group, member.role).await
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
    if actor.role == GroupRole::Member {
        return Err(AppError::forbidden(
            "forbidden",
            "只有群主或管理员可以修改群资料",
        ));
    }
    if let Some(name) = req.name {
        group.name = validate_group_name(&name)?;
    }
    if let Some(avatar) = req.avatar_attachment_id {
        group.avatar_attachment_id = validate_avatar(state, caller, Some(avatar)).await?;
    }
    if let Some(announcement) = req.announcement {
        let trimmed = announcement.trim();
        if trimmed.chars().count() > GROUP_ANNOUNCEMENT_MAX {
            return Err(AppError::validation(
                "announcement",
                format!("announcement 不能超过 {GROUP_ANNOUNCEMENT_MAX} 字符"),
            ));
        }
        group.announcement = trimmed.to_string();
    }
    let now = Utc::now();
    group.updated_at = now;
    let saved = state
        .repos
        .groups
        .update_group(group)
        .await?
        .ok_or_else(AppError::not_found)?;
    let view = build_group_view(state, &saved, actor.role).await?;
    let members = state
        .repos
        .conversations
        .list_members(view.conversation_id, true)
        .await?;
    let recipients: Vec<Uuid> = members.iter().map(|m| m.user_id).collect();
    let payload = serde_json::json!({"group": view});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "group.updated",
                "group",
                Some(saved.id),
                Some(view.conversation_id),
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "group.updated", payload, now).await;
    Ok(view)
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
    let Some(deleted) = state.repos.groups.soft_delete_group(group_id, now).await? else {
        return Err(AppError::not_found());
    };
    let conversation_id = state
        .repos
        .conversations
        .find_group_conversation(group_id)
        .await?
        .map(|c| c.id);
    let recipients: Vec<Uuid> = state
        .repos
        .conversations
        .list_members(conversation_id.unwrap_or_default(), true)
        .await
        .unwrap_or_default()
        .iter()
        .map(|m| m.user_id)
        .collect();
    let payload = serde_json::json!({"group_id": group_id, "deleted_at": deleted.deleted_at});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "group.dissolved",
                "group",
                Some(group_id),
                conversation_id,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "group.dissolved", payload, now).await;
    Ok(())
}

pub async fn list_members(
    state: &AppState,
    caller: &User,
    group_id: Uuid,
    limit: i64,
    offset: i64,
) -> AppResult<GroupMemberListResponse> {
    let group = load_group(state, group_id).await?;
    require_active_member(state, group.id, caller.id).await?;
    let (rows, has_more) = state
        .repos
        .groups
        .list_members(group.id, limit, offset)
        .await?;
    let users: Vec<User> = rows.iter().map(|(_, u)| u.clone()).collect();
    let mut summaries = user_summaries(state, &users).await?;
    let items = rows
        .into_iter()
        .filter_map(|(m, u)| summaries.remove(&u.id).map(|s| member_view(&m, s)))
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
    let conversation_id = state
        .repos
        .conversations
        .find_group_conversation(group.id)
        .await?
        .map(|c| c.id)
        .ok_or_else(AppError::not_found)?;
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
            serde_json::json!({"group_id": group.id, "member": member_view(&saved, summary)});
        let active_ids: Vec<Uuid> = state
            .repos
            .conversations
            .list_members(conversation_id, true)
            .await?
            .iter()
            .map(|m| m.user_id)
            .collect();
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
        added.push(uid);
    }
    let member_count = state.repos.groups.sync_member_count(group.id).await?;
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
    let mut new_owner_previous = None;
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
                new_owner_previous = Some((actor.user_id, GroupRole::Admin));
                group.owner_id = target.user_id;
                group.updated_at = now;
                state.repos.groups.update_group(group.clone()).await?;
            }
            target.role = GroupRole::Owner;
        } else {
            if actor.role != GroupRole::Owner {
                return Err(AppError::forbidden("forbidden", "只有群主可以调整成员角色"));
            }
            target.role = role;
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
    target.updated_at = now;
    let saved = state
        .repos
        .groups
        .update_group_member(target, new_owner_previous)
        .await?
        .ok_or_else(AppError::not_found)?;
    let user = state
        .repos
        .users
        .find_user(saved.user_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let summary = crate::services::user_summary(state, &user).await?;
    let view = member_view(&saved, summary);
    let conversation_id = state
        .repos
        .conversations
        .find_group_conversation(group.id)
        .await?
        .map(|c| c.id);
    let recipients: Vec<Uuid> = match conversation_id {
        Some(cid) => state
            .repos
            .conversations
            .list_members(cid, true)
            .await?
            .iter()
            .map(|m| m.user_id)
            .collect(),
        None => vec![group.owner_id],
    };
    let payload =
        serde_json::json!({"group_id": group.id, "member": view, "owner_id": group.owner_id});
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "group.member.updated",
                "group",
                Some(group.id),
                conversation_id,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "group.member.updated", payload, now).await;
    Ok(view)
}

async fn leave_group_internal(
    state: &AppState,
    group: &Group,
    user_id: Uuid,
    now: chrono::DateTime<Utc>,
) -> AppResult<()> {
    let _ = state
        .repos
        .groups
        .leave_group_member(group.id, user_id, now)
        .await?;
    let conversation_id = state
        .repos
        .conversations
        .find_group_conversation(group.id)
        .await?
        .map(|c| c.id);
    if let Some(cid) = conversation_id {
        let _ = state
            .repos
            .conversations
            .set_member_left(cid, user_id, now)
            .await?;
    }
    state.repos.groups.sync_member_count(group.id).await?;
    let recipients: Vec<Uuid> = match conversation_id {
        Some(cid) => state
            .repos
            .conversations
            .list_members(cid, true)
            .await?
            .iter()
            .map(|m| m.user_id)
            .collect(),
        None => vec![group.owner_id],
    };
    let payload = serde_json::json!({"group_id": group.id, "user_id": user_id});
    let mut all = recipients.clone();
    if !all.contains(&user_id) {
        all.push(user_id);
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
        return leave_group_internal(state, &group, caller.id, now).await;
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
    leave_group_internal(state, &group, target_id, now).await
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
    leave_group_internal(state, &group, caller.id, Utc::now()).await
}
