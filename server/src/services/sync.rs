//! Local-first sync: bootstrap snapshot and incremental sync events.

use chrono::Utc;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::friend::FriendItem;
use crate::models::sync::{BootstrapResponse, SyncEventView, SyncEventsQuery, SyncEventsResponse};
use crate::models::user::{DeviceView, User};
use crate::services::{conversation, friend, user, virtual_contact};
use crate::state::AppState;

const MAX_SYNC_LIMIT: i64 = 500;

pub async fn bootstrap(state: &AppState, caller: &User) -> AppResult<BootstrapResponse> {
    let now = Utc::now();
    let me = user::build_me_view(state, caller).await?;
    let devices = state
        .repos
        .users
        .list_devices(caller.id, false)
        .await?
        .iter()
        .map(DeviceView::from)
        .collect();
    let friends = friend::list_friends(state, caller, None, 1_000, 0)
        .await?
        .items;
    let conversations = conversation::list_conversations(state, caller, 1_000, 0)
        .await?
        .items;
    let owned_virtual_contacts = virtual_contact::list_mine(state, caller, false, 100, 0)
        .await?
        .items;
    let cursor = state.repos.sync.max_event_id(caller.id).await?;
    Ok(BootstrapResponse {
        cursor,
        me,
        devices,
        friends,
        conversations,
        owned_virtual_contacts,
        server_time: now,
    })
}

pub async fn events(
    state: &AppState,
    caller: &User,
    query: SyncEventsQuery,
) -> AppResult<SyncEventsResponse> {
    let Some(cursor) = query.cursor else {
        return Err(AppError::validation("cursor", "cursor 必填"));
    };
    if cursor < 0 {
        return Err(AppError::validation("cursor", "cursor 必须 >= 0"));
    }
    if cursor == 0 {
        return Err(AppError::conflict(
            "cursor_expired",
            "cursor 已过期，请重新 bootstrap",
        ));
    }
    let limit = crate::validation::normalize_limit(query.limit, 100, MAX_SYNC_LIMIT)?;
    if let Some(min_id) = state.repos.sync.min_event_id(caller.id).await? {
        if cursor < min_id - 1 {
            return Err(AppError::conflict(
                "cursor_expired",
                "cursor 已过期，请重新 bootstrap",
            ));
        }
    }
    let (rows, has_more) = state
        .repos
        .sync
        .list_events(caller.id, cursor, limit)
        .await?;
    let next_cursor = rows.last().map(|e| e.id).unwrap_or(cursor);
    let items: Vec<SyncEventView> = rows.iter().map(SyncEventView::from).collect();
    Ok(SyncEventsResponse {
        items,
        next_cursor,
        has_more,
    })
}

#[allow(dead_code)]
fn _unused(_: FriendItem, _: Uuid) {}
