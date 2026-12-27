//! Friend requests, auto-approval for virtual contacts, friend list, relationship status.

use chrono::Utc;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::friend::{
    CreateFriendRequest, FriendItem, FriendListResponse, FriendStatusResponse, Friendship,
    FriendshipListResponse, FriendshipStatus, FriendshipView,
};
use crate::models::user::{Relationship, User};
use crate::services::{make_sync_event, publish_realtime, relationship_with, user_summaries};
use crate::state::AppState;
use crate::validation::FRIEND_MESSAGE_MAX;

fn is_active(u: &User) -> bool {
    u.deleted_at.is_none()
}

async fn build_view(state: &AppState, f: &Friendship) -> AppResult<FriendshipView> {
    let users = state
        .repos
        .users
        .find_users_by_ids(&[f.requester_id, f.addressee_id])
        .await?;
    let mut map = user_summaries(state, &users).await?;
    let requester = map.remove(&f.requester_id);
    let addressee = map.remove(&f.addressee_id);
    if let (Some(requester), Some(addressee)) = (requester, addressee) {
        Ok(FriendshipView {
            id: f.id,
            status: f.status,
            auto_accepted: f.auto_accepted,
            requester,
            addressee,
            message: f.message.clone(),
            created_at: f.created_at,
            responded_at: f.responded_at,
        })
    } else {
        Err(AppError::internal(anyhow::anyhow!(
            "friendship users missing"
        )))
    }
}

async fn ensure_direct_conversation(
    state: &AppState,
    a: Uuid,
    b: Uuid,
    now: chrono::DateTime<Utc>,
) -> AppResult<Uuid> {
    let (conv, _created) = state.repos.conversations.ensure_direct(a, b, now).await?;
    Ok(conv.id)
}

pub async fn send_request(
    state: &AppState,
    caller: &User,
    req: CreateFriendRequest,
) -> AppResult<(FriendshipView, bool)> {
    // Returns (view, auto_accepted) — caller maps auto_accepted to HTTP 200, otherwise 201.
    let target = if let Some(uid) = req.user_id {
        let Some(u) = state.repos.users.find_user(uid).await? else {
            return Err(AppError::not_found());
        };
        if u.is_virtual && u.deleted_at.is_some() {
            return Err(AppError::conflict(
                "virtual_contact_deleted",
                "虚拟联系人已注销",
            ));
        }
        if u.deleted_at.is_some() {
            return Err(AppError::not_found());
        }
        u
    } else if let Some(zak_id) = req
        .zak_id
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        let Some(u) = state.repos.users.find_by_zak_id(zak_id).await? else {
            return Err(AppError::not_found());
        };
        if u.is_virtual && u.deleted_at.is_some() {
            return Err(AppError::conflict(
                "virtual_contact_deleted",
                "虚拟联系人已注销",
            ));
        }
        if u.deleted_at.is_some() {
            return Err(AppError::not_found());
        }
        u
    } else {
        return Err(AppError::validation(
            "user_id",
            "user_id 与 zak_id 必须提供其一",
        ));
    };
    if target.id == caller.id {
        return Err(AppError::validation("user_id", "不能添加自己为好友"));
    }
    let message = match req.message.as_deref() {
        None => None,
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => {
            if raw.trim().chars().count() > FRIEND_MESSAGE_MAX {
                return Err(AppError::validation(
                    "message",
                    format!("message 不能超过 {FRIEND_MESSAGE_MAX} 字符"),
                ));
            }
            Some(raw.trim().to_string())
        }
    };
    let now = Utc::now();
    // Virtual contact requests stay pending by default; only the owner's
    // `auto_accept_friends` default policy opts into automatic approval.
    let auto = if target.is_virtual && is_active(&target) {
        let policies = state
            .repos
            .virtual_contacts
            .list_policies(target.id)
            .await?;
        crate::services::default_policy_values(&policies).auto_accept_friends
    } else {
        false
    };
    let mut friendship: Friendship;
    match state
        .repos
        .friendships
        .find_pair(caller.id, target.id)
        .await?
    {
        Some(existing) if existing.status == FriendshipStatus::Accepted => {
            return Err(AppError::conflict("already_friends", "已经是好友"));
        }
        Some(existing) if existing.status == FriendshipStatus::Pending => {
            return Err(AppError::conflict(
                "already_friends",
                "已有待处理的好友申请",
            ));
        }
        Some(mut existing) => {
            // rejected -> reuse row
            existing.requester_id = caller.id;
            existing.addressee_id = target.id;
            existing.status = if auto {
                FriendshipStatus::Accepted
            } else {
                FriendshipStatus::Pending
            };
            existing.message = message.clone();
            existing.auto_accepted = auto;
            existing.created_at = now;
            existing.updated_at = now;
            existing.responded_at = if auto { Some(now) } else { None };
            friendship = state
                .repos
                .friendships
                .update(existing)
                .await?
                .ok_or_else(AppError::not_found)?;
        }
        None => {
            friendship = state
                .repos
                .friendships
                .create(Friendship {
                    id: Uuid::new_v4(),
                    requester_id: caller.id,
                    addressee_id: target.id,
                    status: if auto {
                        FriendshipStatus::Accepted
                    } else {
                        FriendshipStatus::Pending
                    },
                    message,
                    auto_accepted: auto,
                    created_at: now,
                    updated_at: now,
                    responded_at: if auto { Some(now) } else { None },
                })
                .await?;
        }
    }
    if auto {
        let _ = ensure_direct_conversation(state, caller.id, target.id, now).await;
    }
    let view = build_view(state, &friendship).await?;
    let kind = if auto {
        "friend.accepted"
    } else {
        "friend.requested"
    };
    let mut recipient = if auto {
        vec![caller.id, target.id]
    } else {
        vec![target.id]
    };
    // Pending requests to a virtual contact are approved by its owner, and
    // requests sent as a virtual contact (POV) are visible to its owner too.
    if target.is_virtual {
        if let Some(owner) = target.owner_id {
            if !recipient.contains(&owner) {
                recipient.push(owner);
            }
        }
    }
    if caller.is_virtual {
        if let Some(owner) = caller.owner_id {
            if !recipient.contains(&owner) {
                recipient.push(owner);
            }
        }
    }
    let payload = serde_json::json!({ "friendship": view });
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipient.clone(),
                kind,
                "user",
                Some(target.id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipient, kind, payload, now).await;
    friendship.status = if auto {
        FriendshipStatus::Accepted
    } else {
        FriendshipStatus::Pending
    };
    Ok((view, auto))
}

pub async fn list_requests(
    state: &AppState,
    caller: &User,
    direction: Option<&str>,
    status: Option<FriendshipStatus>,
    limit: i64,
    offset: i64,
) -> AppResult<FriendshipListResponse> {
    list_requests_for(state, caller.id, direction, status, limit, offset).await
}

/// Lists friend requests for any user id (used by POV / owner approval views).
pub async fn list_requests_for(
    state: &AppState,
    user_id: Uuid,
    direction: Option<&str>,
    status: Option<FriendshipStatus>,
    limit: i64,
    offset: i64,
) -> AppResult<FriendshipListResponse> {
    let incoming = match direction {
        None | Some("incoming") => Some(true),
        Some("outgoing") => Some(false),
        Some("all") => None,
        Some(_) => {
            return Err(AppError::validation(
                "direction",
                "direction 必须是 incoming、outgoing 或 all",
            ))
        }
    };
    let (rows, has_more) = state
        .repos
        .friendships
        .list_for_user(user_id, incoming, status, limit, offset)
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    for f in &rows {
        items.push(build_view(state, f).await?);
    }
    Ok(FriendshipListResponse {
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

async fn load_pending_for(
    state: &AppState,
    addressee_id: Uuid,
    request_id: Uuid,
    strict_mismatch_forbidden: bool,
) -> AppResult<Friendship> {
    let f = state
        .repos
        .friendships
        .find_by_id(request_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    if f.addressee_id != addressee_id {
        if strict_mismatch_forbidden {
            return Err(AppError::forbidden(
                "forbidden",
                "只有被申请人可以操作该好友申请",
            ));
        }
        return Err(AppError::not_found());
    }
    if f.status != FriendshipStatus::Pending {
        return Err(AppError::conflict("conflict", "好友申请状态已变更"));
    }
    Ok(f)
}

pub async fn accept_request(
    state: &AppState,
    caller: &User,
    request_id: Uuid,
) -> AppResult<FriendshipView> {
    let f = load_pending_for(state, caller.id, request_id, true).await?;
    finalize_accept(state, f, caller.id, None, false).await
}

/// Owner accepts a pending request addressed to their virtual contact.
pub async fn accept_request_for_contact(
    state: &AppState,
    actor_id: Uuid,
    addressee_id: Uuid,
    request_id: Uuid,
) -> AppResult<FriendshipView> {
    let f = load_pending_for(state, addressee_id, request_id, false).await?;
    finalize_accept(state, f, actor_id, Some(actor_id), true).await
}

async fn finalize_accept(
    state: &AppState,
    mut f: Friendship,
    actor_id: Uuid,
    extra_recipient: Option<Uuid>,
    ensure_conversation: bool,
) -> AppResult<FriendshipView> {
    let requester = state
        .repos
        .users
        .find_user(f.requester_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    if requester.deleted_at.is_some() {
        return Err(AppError::conflict("conflict", "申请人已注销"));
    }
    let now = Utc::now();
    f.status = FriendshipStatus::Accepted;
    f.responded_at = Some(now);
    f.updated_at = now;
    let saved = state
        .repos
        .friendships
        .update(f)
        .await?
        .ok_or_else(AppError::not_found)?;
    // Virtual-contact acceptances materialize the direct conversation so the
    // owner POV conversation list has it immediately after approval.
    if ensure_conversation || requester.is_virtual {
        let _ =
            ensure_direct_conversation(state, saved.requester_id, saved.addressee_id, now).await;
    }
    let view = build_view(state, &saved).await?;
    let payload = serde_json::json!({ "friendship": view });
    let mut recipients = vec![saved.requester_id, saved.addressee_id];
    if !recipients.contains(&actor_id) {
        recipients.push(actor_id);
    }
    if let Some(extra) = extra_recipient {
        if !recipients.contains(&extra) {
            recipients.push(extra);
        }
    }
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "friend.accepted",
                "user",
                Some(actor_id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "friend.accepted", payload, now).await;
    Ok(view)
}

pub async fn reject_request(
    state: &AppState,
    caller: &User,
    request_id: Uuid,
) -> AppResult<FriendshipView> {
    let f = load_pending_for(state, caller.id, request_id, true).await?;
    finalize_reject(state, f, caller.id, None).await
}

/// Owner rejects a pending request addressed to their virtual contact.
pub async fn reject_request_for_contact(
    state: &AppState,
    actor_id: Uuid,
    addressee_id: Uuid,
    request_id: Uuid,
) -> AppResult<FriendshipView> {
    let f = load_pending_for(state, addressee_id, request_id, false).await?;
    finalize_reject(state, f, actor_id, Some(actor_id)).await
}

async fn finalize_reject(
    state: &AppState,
    mut f: Friendship,
    actor_id: Uuid,
    extra_recipient: Option<Uuid>,
) -> AppResult<FriendshipView> {
    let now = Utc::now();
    f.status = FriendshipStatus::Rejected;
    f.responded_at = Some(now);
    f.updated_at = now;
    let saved = state
        .repos
        .friendships
        .update(f)
        .await?
        .ok_or_else(AppError::not_found)?;
    let view = build_view(state, &saved).await?;
    let payload = serde_json::json!({ "friendship": view });
    let mut recipients = vec![saved.requester_id];
    if let Some(extra) = extra_recipient {
        if !recipients.contains(&extra) {
            recipients.push(extra);
        }
    }
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                recipients.clone(),
                "friend.rejected",
                "user",
                Some(actor_id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &recipients, "friend.rejected", payload, now).await;
    Ok(view)
}

pub async fn list_friends(
    state: &AppState,
    caller: &User,
    q: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<FriendListResponse> {
    list_friends_for(state, caller, q, limit, offset).await
}

/// Friend list for any user (virtual-contact POV reuses the same shape).
pub async fn list_friends_for(
    state: &AppState,
    user: &User,
    q: Option<&str>,
    limit: i64,
    offset: i64,
) -> AppResult<FriendListResponse> {
    let rows = state
        .repos
        .friendships
        .list_accepted_with_users(user.id)
        .await?;
    let needle = q
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let filtered: Vec<(Friendship, User)> = rows
        .into_iter()
        .filter(|(_, u)| {
            needle
                .as_deref()
                .map(|n| {
                    u.display_name.to_ascii_lowercase().contains(n)
                        || u.zak_id.to_ascii_lowercase().contains(n)
                })
                .unwrap_or(true)
        })
        .collect();
    let start = (offset.max(0) as usize).min(filtered.len());
    let limit_us = limit.max(0) as usize;
    let has_more = filtered.len() > start + limit_us;
    let page: Vec<(Friendship, User)> = filtered.into_iter().skip(start).take(limit_us).collect();
    let users: Vec<User> = page.iter().map(|(_, u)| u.clone()).collect();
    let mut summaries = user_summaries(state, &users).await?;
    let items = page
        .into_iter()
        .filter_map(|(f, u)| {
            let summary = summaries.remove(&u.id)?;
            Some(FriendItem {
                is_virtual: u.is_virtual,
                friend_since: f.responded_at.unwrap_or(f.updated_at),
                user: summary,
            })
        })
        .collect();
    Ok(FriendListResponse {
        items,
        next_cursor: if has_more {
            Some(crate::cursor::encode_offset(offset + limit))
        } else {
            None
        },
        has_more,
    })
}

pub async fn friend_status(
    state: &AppState,
    caller: &User,
    user_id: Uuid,
) -> AppResult<FriendStatusResponse> {
    let target = state
        .repos
        .users
        .find_user(user_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    if target.deleted_at.is_some() && target.id != caller.id {
        return Err(AppError::not_found());
    }
    let (relationship, friendship_id) = relationship_with(state, caller.id, user_id).await?;
    Ok(FriendStatusResponse {
        user_id,
        relationship,
        friendship_id,
    })
}

pub async fn delete_friend(state: &AppState, caller: &User, user_id: Uuid) -> AppResult<()> {
    if user_id == caller.id {
        return Err(AppError::validation("user_id", "不能删除自己"));
    }
    let removed = state
        .repos
        .friendships
        .delete_pair(caller.id, user_id)
        .await?;
    if !removed {
        return Err(AppError::not_found());
    }
    let now = Utc::now();
    let payload = serde_json::json!({ "user_id": caller.id });
    state
        .repos
        .sync
        .append_events(
            &[make_sync_event(
                vec![user_id],
                "friend.removed",
                "user",
                Some(caller.id),
                None,
                payload.clone(),
            )],
            now,
        )
        .await?;
    publish_realtime(state, &[user_id], "friend.removed", payload, now).await;
    Ok(())
}

pub async fn is_friend(state: &AppState, a: Uuid, b: Uuid) -> AppResult<bool> {
    Ok(state
        .repos
        .friendships
        .find_pair(a, b)
        .await?
        .map(|f| f.status == FriendshipStatus::Accepted)
        .unwrap_or(false))
}

#[allow(dead_code)]
fn _relationship(_: Relationship) {}
