//! WP-1 regression tests: owner transfer (incl. concurrency), mention_all,
//! mute_all, group system messages, announcements, group search/join/approval,
//! welcome, account devices / deletion, and immediate access-token revocation.

mod common;

use axum::http::{Method, StatusCode};
use chrono::{Duration, Utc};
use common::*;
use serde_json::{json, Value};
use uuid::Uuid;
use zakchat_server::models::virtual_contact::VcTriggerStatus;

fn forbidden_terms() -> [&'static str; 6] {
    ["虚拟联系人", "AI", "代发", "机器人", "自动回复", "角色"]
}

async fn group_history(app: &TestApp, token: &str, conv_id: &str) -> Vec<Value> {
    let res = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages?limit=100"),
            Some(token),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    res.arr("items").clone()
}

fn system_messages(messages: &[Value]) -> Vec<(String, String)> {
    messages
        .iter()
        .filter(|m| m["content_type"] == "system")
        .map(|m| {
            (
                m["meta"]["event"].as_str().unwrap_or("").to_string(),
                m["content"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect()
}

fn has_event(messages: &[Value], event: &str) -> bool {
    system_messages(messages).iter().any(|(e, _)| e == event)
}

fn assert_neutral_system_messages(messages: &[Value]) {
    for (event, content) in system_messages(messages) {
        for term in forbidden_terms() {
            assert!(
                !content.contains(term),
                "system message {event} leaks forbidden term {term}: {content}"
            );
        }
    }
}

async fn register_with_headers(
    app: &TestApp,
    username: &str,
    display_name: &str,
    device_id: &str,
    ip: &str,
    ua: &str,
) -> TestUser {
    let res = app
        .request_with_headers(
            Method::POST,
            "/api/v1/auth/register",
            None,
            &[("x-forwarded-for", ip), ("user-agent", ua)],
            Some(json!({
                "username": username,
                "password": "password123",
                "display_name": display_name,
                "device": device(device_id)
            })),
        )
        .await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    TestUser {
        id: res.body["user"]["id"].as_str().unwrap().to_string(),
        token: res.str("access_token").to_string(),
        zak_id: res.body["user"]["zak_id"].as_str().unwrap().to_string(),
        refresh_token: res.str("refresh_token").to_string(),
        device_id: device_id.to_string(),
        username: username.to_string(),
    }
}

async fn login_with_headers(
    app: &TestApp,
    username: &str,
    password: &str,
    device_id: &str,
    ip: &str,
    ua: &str,
) -> TestResponse {
    app.request_with_headers(
        Method::POST,
        "/api/v1/auth/login",
        None,
        &[("x-forwarded-for", ip), ("user-agent", ua)],
        Some(json!({
            "identifier": username,
            "password": password,
            "device": device(device_id)
        })),
    )
    .await
}

// ---------------------------------------------------------------------------
// 1. Owner transfer
// ---------------------------------------------------------------------------
#[tokio::test]
async fn owner_transfer_is_atomic_announces_and_enforces_permissions() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;

    let created = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Transfer Club", "member_ids": [bob.id, carol.id]})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let group_id = created.id().to_string();
    let conv_id = created.body["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Non-owner cannot transfer.
    let non_owner = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&bob.token),
            json!({"role": "owner"}),
        )
        .await;
    assert_error(&non_owner, StatusCode::FORBIDDEN, "forbidden");

    // Owner transfers to a regular member (must succeed; used to 500 on PG).
    let transfer = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "owner"}),
        )
        .await;
    assert_eq!(transfer.status, StatusCode::OK, "{}", transfer.body);
    assert_eq!(transfer.body["role"], "owner");
    assert_eq!(transfer.body["user"]["id"], bob.id);

    let group_as_alice = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&alice.token))
        .await;
    assert_eq!(group_as_alice.status, StatusCode::OK);
    assert_eq!(group_as_alice.body["owner_id"], bob.id);
    assert_eq!(group_as_alice.body["my_role"], "admin");

    let members = app
        .get(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(members.status, StatusCode::OK);
    let items = members.arr("items");
    let owners: Vec<&Value> = items.iter().filter(|m| m["role"] == "owner").collect();
    assert_eq!(owners.len(), 1, "exactly one owner: {}", members.body);
    assert_eq!(owners[0]["user"]["id"], bob.id);
    let alice_row = items
        .iter()
        .find(|m| m["user"]["id"] == alice.id)
        .expect("alice row");
    assert_eq!(alice_row["role"], "admin");

    // System message + sync payload.
    let history = group_history(&app, &bob.token, &conv_id).await;
    assert!(has_event(&history, "group_created"));
    assert!(has_event(&history, "group_owner_transferred"));
    assert_neutral_system_messages(&history);
    let transfer_msg = history
        .iter()
        .find(|m| m["meta"]["event"] == "group_owner_transferred")
        .expect("transfer system message");
    assert_eq!(transfer_msg["source"], "system");
    assert_eq!(transfer_msg["sender"], Value::Null);
    assert_eq!(transfer_msg["sender_group_nickname"], Value::Null);
    assert!(transfer_msg["content"]
        .as_str()
        .unwrap()
        .contains("将群主转让给"));
    assert_eq!(transfer_msg["meta"]["from_user_id"], alice.id);
    assert_eq!(transfer_msg["meta"]["to_user_id"], bob.id);

    // Old owner lost owner-only powers; new owner has them.
    let old_owner_dissolve = app
        .delete(&format!("/api/v1/groups/{group_id}"), Some(&alice.token))
        .await;
    assert_error(&old_owner_dissolve, StatusCode::FORBIDDEN, "forbidden");
    let old_owner_promote = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&alice.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_error(&old_owner_promote, StatusCode::FORBIDDEN, "forbidden");
    let new_owner_promote = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&bob.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_eq!(
        new_owner_promote.status,
        StatusCode::OK,
        "{}",
        new_owner_promote.body
    );
    assert_eq!(new_owner_promote.body["role"], "admin");
    let new_owner_dissolve = app
        .delete(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_eq!(new_owner_dissolve.status, StatusCode::NO_CONTENT);
    let history_after = group_history(&app, &carol.token, &conv_id).await;
    assert!(has_event(&history_after, "group_dissolved"));
    let send_after = send_text(&app, &carol.token, &conv_id, "anyone?").await;
    assert_error(&send_after, StatusCode::FORBIDDEN, "group_dissolved");
}

#[tokio::test]
async fn concurrent_owner_transfers_leave_exactly_one_owner() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;

    let created = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Race Club", "member_ids": [bob.id, carol.id]})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let group_id = created.id().to_string();

    let bob_uri = format!("/api/v1/groups/{group_id}/members/{}", bob.id);
    let carol_uri = format!("/api/v1/groups/{group_id}/members/{}", carol.id);
    let (r1, r2) = tokio::join!(
        app.patch(&bob_uri, Some(&alice.token), json!({"role": "owner"})),
        app.patch(&carol_uri, Some(&alice.token), json!({"role": "owner"})),
    );
    let statuses = [r1.status, r2.status];
    assert_eq!(
        statuses.iter().filter(|s| **s == StatusCode::OK).count(),
        1,
        "exactly one transfer wins: {:?} / {} / {}",
        statuses,
        r1.body,
        r2.body
    );
    for s in statuses {
        assert!(
            s == StatusCode::OK || s == StatusCode::CONFLICT || s == StatusCode::FORBIDDEN,
            "unexpected transfer status {s}"
        );
    }
    let group = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&alice.token))
        .await;
    assert_eq!(group.status, StatusCode::OK, "{}", group.body);
    let members = app
        .get(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(members.status, StatusCode::OK);
    let items = members.arr("items");
    let owners: Vec<&Value> = items.iter().filter(|m| m["role"] == "owner").collect();
    assert_eq!(owners.len(), 1, "single owner invariant: {}", members.body);
    assert_eq!(owners[0]["user"]["id"], group.body["owner_id"]);
    let alice_row = items.iter().find(|m| m["user"]["id"] == alice.id).unwrap();
    assert_eq!(alice_row["role"], "admin");
}

// ---------------------------------------------------------------------------
// 2. mention_all
// ---------------------------------------------------------------------------
#[tokio::test]
async fn mention_all_permissions_view_sync_impersonation_and_virtual_triggers() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    let virtual_id = create_virtual(&app, &alice, "Mochi").await;

    let created = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Notice Club", "member_ids": [bob.id, carol.id, virtual_id]})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let group_id = created.id().to_string();
    let conv_id = created.body["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Regular member is forbidden.
    let member_send = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&bob.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "text",
                "content": "nope",
                "mention_all": true
            })),
        )
        .await;
    assert_error(&member_send, StatusCode::FORBIDDEN, "mention_all_forbidden");

    // Capture bob's sync cursor before the mention_all message.
    let bootstrap = app.get("/api/v1/sync/bootstrap", Some(&bob.token)).await;
    assert_eq!(bootstrap.status, StatusCode::OK, "{}", bootstrap.body);
    let cursor = bootstrap.body["cursor"].as_i64().unwrap();

    // Owner can mention all without enumerating mentions.
    let owner_send = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "text",
                "content": "全员通知",
                "mention_all": true
            })),
        )
        .await;
    assert_eq!(
        owner_send.status,
        StatusCode::CREATED,
        "{}",
        owner_send.body
    );
    assert_eq!(owner_send.body["mention_all"], true);
    assert!(owner_send.body["mentions"].as_array().unwrap().is_empty());
    let mention_msg_id = owner_send.id().to_string();

    // MessageView exposes mention_all to members.
    let history = group_history(&app, &bob.token, &conv_id).await;
    let view = history
        .iter()
        .find(|m| m["id"] == mention_msg_id)
        .expect("mention_all message");
    assert_eq!(view["mention_all"], true);
    assert_eq!(view["source"], "user");

    // Virtual contact in mention_only mode must NOT be triggered by mention_all.
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(virtual_id.parse().unwrap(), 50)
        .await
        .unwrap();
    let trigger = triggers
        .iter()
        .find(|t| t.trigger_message_id.to_string() == mention_msg_id)
        .expect("trigger row for mention_all message");
    assert_eq!(trigger.status, VcTriggerStatus::Skipped);
    assert_eq!(trigger.skip_reason.as_deref(), Some("not_mentioned"));

    // Admin can also use mention_all.
    let promote = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_eq!(promote.status, StatusCode::OK);
    let admin_send = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&bob.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "text",
                "content": "管理员通知",
                "mention_all": true
            })),
        )
        .await;
    assert_eq!(
        admin_send.status,
        StatusCode::CREATED,
        "{}",
        admin_send.body
    );
    assert_eq!(admin_send.body["mention_all"], true);

    // Direct conversations reject mention_all with 422.
    befriend(&app, &alice, &bob).await;
    let (direct_id, _) = start_direct(&app, &alice, &bob.id).await;
    let direct_mention = app
        .post(
            &format!("/api/v1/conversations/{direct_id}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "text",
                "content": "hi",
                "mention_all": true
            })),
        )
        .await;
    assert_error(
        &direct_mention,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(
        direct_mention.body["error"]["details"]["field"],
        "mention_all"
    );

    // Impersonation never allows mention_all (virtual contact / impersonation).
    let impersonate_mention = app
        .post(
            &format!("/api/v1/virtual-contacts/{virtual_id}/impersonate"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv_id,
                "content_type": "text",
                "content": "hi all",
                "mention_all": true
            })),
        )
        .await;
    assert_error(
        &impersonate_mention,
        StatusCode::FORBIDDEN,
        "mention_all_forbidden",
    );
    assert!(!impersonate_mention.body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("虚拟联系人"));
    let impersonate_ok = app
        .post(
            &format!("/api/v1/virtual-contacts/{virtual_id}/impersonate"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv_id,
                "content_type": "text",
                "content": "normal impersonation"
            })),
        )
        .await;
    assert_eq!(
        impersonate_ok.status,
        StatusCode::CREATED,
        "{}",
        impersonate_ok.body
    );
    assert_eq!(impersonate_ok.body["mention_all"], false);

    // Recall clears mention_all in the DTO and DB.
    let recalled = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{mention_msg_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(recalled.status, StatusCode::OK, "{}", recalled.body);
    assert_eq!(recalled.body["deleted"], true);
    assert_eq!(recalled.body["mention_all"], false);

    // Sync events carry mention_all (message.new=true, message.deleted=false).
    let sync = app
        .get(
            &format!("/api/v1/sync/events?cursor={cursor}"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(sync.status, StatusCode::OK, "{}", sync.body);
    let events = sync.arr("items");
    let mention_in_sync = events.iter().any(|e| {
        e["kind"] == "message.new"
            && e["payload"]["message"]["id"] == mention_msg_id
            && e["payload"]["message"]["mention_all"] == true
    });
    assert!(
        mention_in_sync,
        "message.new sync must carry mention_all: {}",
        sync.body
    );
    let deleted_in_sync = events.iter().any(|e| {
        e["kind"] == "message.deleted"
            && e["payload"]["message"]["id"] == mention_msg_id
            && e["payload"]["message"]["mention_all"] == false
    });
    assert!(
        deleted_in_sync,
        "message.deleted sync must report mention_all=false: {}",
        sync.body
    );

    // sender_group_nickname is resolved live for group messages.
    let nick = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&bob.token),
            json!({"group_nickname": "Bobby"}),
        )
        .await;
    assert_eq!(nick.status, StatusCode::OK, "{}", nick.body);
    let bob_msg = send_text(&app, &bob.token, &conv_id, "with nickname").await;
    assert_eq!(bob_msg.status, StatusCode::CREATED, "{}", bob_msg.body);
    assert_eq!(bob_msg.body["sender_group_nickname"], "Bobby");
    let history = group_history(&app, &alice.token, &conv_id).await;
    let view = history
        .iter()
        .find(|m| m["id"] == bob_msg.body["id"])
        .expect("nick message");
    assert_eq!(view["sender_group_nickname"], "Bobby");
    let sys = history
        .iter()
        .find(|m| m["meta"]["event"] == "group_created")
        .unwrap();
    assert_eq!(sys["sender_group_nickname"], Value::Null);
}

// ---------------------------------------------------------------------------
// 3. Full-group mute
// ---------------------------------------------------------------------------
#[tokio::test]
async fn mute_all_blocks_members_and_virtual_identity_but_not_managers() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    let dave = user(&app, "dave_01", "Dave").await;
    let virtual_id = create_virtual(&app, &alice, "Mochi").await;

    let created = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Mute Club", "member_ids": [bob.id, carol.id, virtual_id]})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let group_id = created.id().to_string();
    let conv_id = created.body["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(created.body["mute_all"], false);
    assert_eq!(created.body["mute_all_until"], Value::Null);

    // Admin promotion (bob), then only managers can toggle mute_all.
    let promote = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_eq!(promote.status, StatusCode::OK);
    let member_toggle = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&carol.token),
            json!({"mute_all": true}),
        )
        .await;
    assert_error(&member_toggle, StatusCode::FORBIDDEN, "forbidden");

    let enabled = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({"mute_all": true}),
        )
        .await;
    assert_eq!(enabled.status, StatusCode::OK, "{}", enabled.body);
    assert_eq!(enabled.body["mute_all"], true);
    assert_eq!(enabled.body["mute_all_until"], Value::Null);

    // Member blocked; owner/admin exempt.
    let carol_send = send_text(&app, &carol.token, &conv_id, "muted?").await;
    assert_error(&carol_send, StatusCode::FORBIDDEN, "muted");
    assert_eq!(carol_send.body["error"]["message"], "全员禁言中");
    let owner_send = send_text(&app, &alice.token, &conv_id, "owner speaks").await;
    assert_eq!(
        owner_send.status,
        StatusCode::CREATED,
        "{}",
        owner_send.body
    );
    let admin_send = send_text(&app, &bob.token, &conv_id, "admin speaks").await;
    assert_eq!(
        admin_send.status,
        StatusCode::CREATED,
        "{}",
        admin_send.body
    );

    // conversation.can_send reflects full-group mute.
    let carol_conv = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&carol.token),
        )
        .await;
    assert_eq!(carol_conv.status, StatusCode::OK);
    assert_eq!(carol_conv.body["can_send"], false);
    let alice_conv = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(alice_conv.body["can_send"], true);

    // Member DTO includes effective mute state.
    let members = app
        .get(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(members.status, StatusCode::OK);
    let row = |uid: &str| {
        members
            .arr("items")
            .iter()
            .find(|m| m["user"]["id"] == uid)
            .cloned()
            .unwrap_or_else(|| panic!("member {uid} missing"))
    };
    assert_eq!(row(&carol.id)["is_muted"], true);
    assert_eq!(row(&alice.id)["is_muted"], false);
    assert_eq!(row(&bob.id)["is_muted"], false);
    assert_eq!(row(&virtual_id)["is_muted"], true);

    // Impersonation is rejected and AI triggers are skipped as muted.
    let imp = app
        .post(
            &format!("/api/v1/virtual-contacts/{virtual_id}/impersonate"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv_id,
                "content_type": "text",
                "content": "hello"
            })),
        )
        .await;
    assert_error(&imp, StatusCode::FORBIDDEN, "muted");
    assert!(!imp.body["error"]["message"]
        .as_str()
        .unwrap()
        .contains("虚拟联系人"));
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(virtual_id.parse().unwrap(), 50)
        .await
        .unwrap();
    let owner_msg_id = owner_send.id().to_string();
    let trigger = triggers
        .iter()
        .find(|t| t.trigger_message_id.to_string() == owner_msg_id)
        .expect("trigger for owner message");
    assert_eq!(trigger.status, VcTriggerStatus::Skipped);
    assert_eq!(trigger.skip_reason.as_deref(), Some("muted"));

    // New members added during mute_all are muted too.
    let add_dave = app
        .post(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&alice.token),
            Some(json!({"user_ids": [dave.id]})),
        )
        .await;
    assert_eq!(add_dave.status, StatusCode::OK, "{}", add_dave.body);
    let dave_send = send_text(&app, &dave.token, &conv_id, "new member").await;
    assert_error(&dave_send, StatusCode::FORBIDDEN, "muted");
    assert_eq!(dave_send.body["error"]["message"], "全员禁言中");
    // Promoted managers are exempt; demoted members are muted again.
    let promote_dave = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", dave.id),
            Some(&alice.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_eq!(promote_dave.status, StatusCode::OK);
    assert_eq!(
        send_text(&app, &dave.token, &conv_id, "dave admin")
            .await
            .status,
        StatusCode::CREATED
    );
    let demote_dave = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", dave.id),
            Some(&alice.token),
            json!({"role": "member"}),
        )
        .await;
    assert_eq!(demote_dave.status, StatusCode::OK);
    assert_error(
        &send_text(&app, &dave.token, &conv_id, "dave member").await,
        StatusCode::FORBIDDEN,
        "muted",
    );

    // Timed mute via /mute-all endpoint, then clear via PATCH mute_all_until:null.
    let until = Utc::now() + Duration::hours(2);
    let timed = app
        .post(
            &format!("/api/v1/groups/{group_id}/mute-all"),
            Some(&bob.token),
            Some(json!({"mute_all_until": until})),
        )
        .await;
    assert_eq!(timed.status, StatusCode::OK, "{}", timed.body);
    assert_eq!(timed.body["mute_all"], true);
    let stored_until =
        chrono::DateTime::parse_from_rfc3339(timed.body["mute_all_until"].as_str().unwrap())
            .unwrap()
            .with_timezone(&Utc);
    assert!((stored_until - until).num_seconds().abs() <= 2);
    assert_error(
        &send_text(&app, &carol.token, &conv_id, "still muted").await,
        StatusCode::FORBIDDEN,
        "muted",
    );
    let cleared = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({"mute_all_until": null}),
        )
        .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
    assert_eq!(cleared.body["mute_all"], false);
    assert_eq!(cleared.body["mute_all_until"], Value::Null);
    assert_eq!(
        send_text(&app, &carol.token, &conv_id, "free again")
            .await
            .status,
        StatusCode::CREATED
    );
    let impersonate_ok = app
        .post(
            &format!("/api/v1/virtual-contacts/{virtual_id}/impersonate"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv_id,
                "content_type": "text",
                "content": "free again"
            })),
        )
        .await;
    assert_eq!(
        impersonate_ok.status,
        StatusCode::CREATED,
        "{}",
        impersonate_ok.body
    );

    // Empty /mute-all body is 422.
    let empty_toggle = app
        .post(
            &format!("/api/v1/groups/{group_id}/mute-all"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &empty_toggle,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Individual mute still works alongside (and reports its own message).
    let individual = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&bob.token),
            json!({"muted_until": "2030-01-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(individual.status, StatusCode::OK, "{}", individual.body);
    assert_eq!(individual.body["is_muted"], true);
    let single = send_text(&app, &carol.token, &conv_id, "single muted").await;
    assert_error(&single, StatusCode::FORBIDDEN, "muted");
    assert_eq!(single.body["error"]["message"], "你已被禁言");
    let unmute = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&bob.token),
            json!({"muted_until": null}),
        )
        .await;
    assert_eq!(unmute.status, StatusCode::OK);
    assert_eq!(unmute.body["is_muted"], false);
    assert_eq!(
        send_text(&app, &carol.token, &conv_id, "single free")
            .await
            .status,
        StatusCode::CREATED
    );

    // System messages for mute_all on/off exist and stay neutral.
    let history = group_history(&app, &alice.token, &conv_id).await;
    assert!(has_event(&history, "group_mute_all_enabled"));
    assert!(has_event(&history, "group_mute_all_disabled"));
    assert_neutral_system_messages(&history);
}

// ---------------------------------------------------------------------------
// 4. System messages + announcements
// ---------------------------------------------------------------------------
#[tokio::test]
async fn group_system_messages_cover_all_events_and_announcement_ack_flow() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    let dave = user(&app, "dave_01", "Dave").await;

    let created = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Ops", "member_ids": [bob.id, carol.id]})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let group_id = created.id().to_string();
    let conv_id = created.body["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();

    let avatar = upload_ready(&app, &alice.token, "avatar", "g.png", "image/png").await;
    let patched = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({
                "name": "Ops Team",
                "announcement": "周五 20:00 例会",
                "avatar_attachment_id": avatar
            }),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.body);
    assert_eq!(patched.body["name"], "Ops Team");
    assert_eq!(patched.body["announcement_acked"], true);
    assert!(patched.body["announcement_id"].is_string());
    assert!(patched.body["announcement_updated_at"].is_string());
    assert!(patched.body["avatar_url"].is_string());
    let ann1_id = patched.body["announcement_id"]
        .as_str()
        .unwrap()
        .to_string();

    // Bob (member) sees the announcement as unread; history lists version 1.
    let bob_group = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_eq!(bob_group.body["announcement_acked"], false);
    assert_eq!(bob_group.body["announcement_id"], ann1_id);
    let list_bob = app
        .get(
            &format!("/api/v1/groups/{group_id}/announcements"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(list_bob.status, StatusCode::OK, "{}", list_bob.body);
    let items = list_bob.arr("items");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["id"], ann1_id);
    assert_eq!(items[0]["version"], 1);
    assert_eq!(items[0]["content"], "周五 20:00 例会");
    assert_eq!(items[0]["published_by"]["id"], alice.id);
    assert_eq!(items[0]["acked"], false);
    assert_eq!(items[0]["acked_count"], 1);
    assert_eq!(items[0]["member_count"], 3);
    assert_eq!(items[0]["unacked_count"], 2);
    // Non-member cannot read announcement history.
    assert_error(
        &app.get(
            &format!("/api/v1/groups/{group_id}/announcements"),
            Some(&dave.token),
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_group_member",
    );

    // Bob acks (idempotent); stats visible to managers only.
    let ack1 = app
        .post(
            &format!("/api/v1/groups/{group_id}/announcements/{ann1_id}/ack"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(ack1.status, StatusCode::OK, "{}", ack1.body);
    assert_eq!(ack1.body["acked"], true);
    assert_eq!(ack1.body["acked_count"], 2);
    assert_eq!(ack1.body["unacked_count"], 1);
    let ack1_at = ack1.body["acked_at"].as_str().unwrap().to_string();
    let ack_again = app
        .post(
            &format!("/api/v1/groups/{group_id}/announcements/{ann1_id}/ack"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(ack_again.status, StatusCode::OK);
    assert_eq!(ack_again.body["acked_at"], ack1_at);
    assert_eq!(ack_again.body["acked_count"], 2);
    let bob_group = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_eq!(bob_group.body["announcement_acked"], true);
    let acks = app
        .get(
            &format!("/api/v1/groups/{group_id}/announcements/{ann1_id}/acks"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(acks.status, StatusCode::OK, "{}", acks.body);
    assert_eq!(acks.body["member_count"], 3);
    assert_eq!(acks.body["acked_count"], 2);
    assert_eq!(acks.body["unacked_count"], 1);
    assert_eq!(acks.arr("items").len(), 3);
    let ack_item = |uid: &str| {
        acks.arr("items")
            .iter()
            .find(|i| i["user"]["id"] == uid)
            .cloned()
            .unwrap_or_else(|| panic!("ack item {uid}"))
    };
    assert_eq!(ack_item(&alice.id)["acked"], true);
    assert_eq!(ack_item(&bob.id)["acked"], true);
    assert_eq!(ack_item(&bob.id)["acked_at"], ack1_at);
    assert_eq!(ack_item(&carol.id)["acked"], false);
    assert!(ack_item(&carol.id)["acked_at"].is_null());
    assert_error(
        &app.get(
            &format!("/api/v1/groups/{group_id}/announcements/{ann1_id}/acks"),
            Some(&bob.token),
        )
        .await,
        StatusCode::FORBIDDEN,
        "forbidden",
    );
    // Ack a nonexistent announcement → 404.
    assert_error(
        &app.post(
            &format!(
                "/api/v1/groups/{group_id}/announcements/{}/ack",
                Uuid::new_v4()
            ),
            Some(&bob.token),
            None,
        )
        .await,
        StatusCode::NOT_FOUND,
        "not_found",
    );

    // Publish v2 → unread again for bob; history shows newest first.
    let v2 = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({"announcement": "周六 10:00 加会"}),
        )
        .await;
    assert_eq!(v2.status, StatusCode::OK, "{}", v2.body);
    let ann2_id = v2.body["announcement_id"].as_str().unwrap().to_string();
    assert_ne!(ann2_id, ann1_id);
    let bob_group = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_eq!(bob_group.body["announcement_acked"], false);
    let list_bob = app
        .get(
            &format!("/api/v1/groups/{group_id}/announcements"),
            Some(&bob.token),
        )
        .await;
    let items = list_bob.arr("items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["version"], 2);
    assert_eq!(items[0]["content"], "周六 10:00 加会");
    assert_eq!(items[0]["acked_count"], 1);
    assert_eq!(items[1]["version"], 1);
    assert_eq!(items[1]["acked"], true);

    // Clearing the announcement resets unread state and keeps history.
    let cleared = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({"announcement": ""}),
        )
        .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
    assert_eq!(cleared.body["announcement"], "");
    assert_eq!(cleared.body["announcement_acked"], true);
    assert_eq!(cleared.body["announcement_id"], Value::Null);
    let list_bob = app
        .get(
            &format!("/api/v1/groups/{group_id}/announcements"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(list_bob.arr("items").len(), 2);

    // Remaining member/role events.
    let add_dave = app
        .post(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&alice.token),
            Some(json!({"user_ids": [dave.id]})),
        )
        .await;
    assert_eq!(add_dave.status, StatusCode::OK, "{}", add_dave.body);
    let set_admin = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_eq!(set_admin.status, StatusCode::OK);
    let unset_admin = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "member"}),
        )
        .await;
    assert_eq!(unset_admin.status, StatusCode::OK);
    let mute_bob = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"muted_until": "2030-01-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(mute_bob.status, StatusCode::OK, "{}", mute_bob.body);
    let unmute_bob = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"muted_until": null}),
        )
        .await;
    assert_eq!(unmute_bob.status, StatusCode::OK);
    let remove_dave = app
        .delete(
            &format!("/api/v1/groups/{group_id}/members/{}", dave.id),
            Some(&alice.token),
        )
        .await;
    assert_eq!(remove_dave.status, StatusCode::NO_CONTENT);
    let leave_carol = app
        .post(
            &format!("/api/v1/groups/{group_id}/leave"),
            Some(&carol.token),
            None,
        )
        .await;
    assert_eq!(leave_carol.status, StatusCode::NO_CONTENT);
    let transfer = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "owner"}),
        )
        .await;
    assert_eq!(transfer.status, StatusCode::OK, "{}", transfer.body);
    let dissolve = app
        .delete(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_eq!(dissolve.status, StatusCode::NO_CONTENT);

    let history = group_history(&app, &alice.token, &conv_id).await;
    assert_neutral_system_messages(&history);
    for event in [
        "group_created",
        "group_name_changed",
        "group_announcement_changed",
        "group_avatar_changed",
        "group_member_joined",
        "group_admin_set",
        "group_admin_unset",
        "group_member_muted",
        "group_member_unmuted",
        "group_member_removed",
        "group_member_left",
        "group_owner_transferred",
        "group_dissolved",
    ] {
        assert!(
            has_event(&history, event),
            "missing system event {event}: {:?}",
            system_messages(&history)
        );
    }
    let muted_msg = history
        .iter()
        .find(|m| m["meta"]["event"] == "group_member_muted")
        .unwrap();
    assert_eq!(muted_msg["meta"]["muted_until"], "2030-01-01T00:00:00Z");
    let cleared_msg = history
        .iter()
        .find(|m| {
            m["meta"]["event"] == "group_announcement_changed" && m["meta"]["cleared"] == true
        })
        .expect("cleared announcement system message");
    assert!(cleared_msg["content"].as_str().unwrap().contains("清除"));
    // Dissolved group history stays readable for former members.
    let after_dissolve = group_history(&app, &alice.token, &conv_id).await;
    assert_eq!(after_dissolve[0]["meta"]["event"], "group_dissolved");
    let send_after = send_text(&app, &alice.token, &conv_id, "closed").await;
    assert_error(&send_after, StatusCode::FORBIDDEN, "group_dissolved");
}

// ---------------------------------------------------------------------------
// 5. Group search / join modes / approval / welcome
// ---------------------------------------------------------------------------
#[tokio::test]
async fn group_search_join_modes_approval_and_welcome() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let dave = user(&app, "dave_01", "Dave").await;
    let erin = user(&app, "erin_01", "Erin").await;

    // Approval + searchable + welcome group.
    let created = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({
                "name": "Ops Team",
                "member_ids": [bob.id],
                "join_mode": "approval",
                "searchable": true,
                "welcome": "欢迎加入 Ops"
            })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let group_id = created.id().to_string();
    let conv_id = created.body["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();
    let group_no = created.body["group_no"].as_str().unwrap().to_string();
    assert_eq!(group_no.len(), 9, "group_no={group_no}");
    assert!(group_no.chars().all(|c| c.is_ascii_digit()));
    assert_eq!(created.body["join_mode"], "approval");
    assert_eq!(created.body["is_public"], true);
    assert_eq!(created.body["searchable"], true);
    assert_eq!(created.body["welcome"], "欢迎加入 Ops");

    // Search by name and by group_no.
    let by_name = app
        .get("/api/v1/groups/search?q=ops", Some(&dave.token))
        .await;
    assert_eq!(by_name.status, StatusCode::OK, "{}", by_name.body);
    let item = by_name
        .arr("items")
        .iter()
        .find(|i| i["id"] == group_id)
        .cloned()
        .expect("group found by name");
    assert_eq!(item["group_no"], group_no);
    assert_eq!(item["member_count"], 2);
    assert_eq!(item["join_mode"], "approval");
    assert_eq!(item["is_public"], true);
    let by_no = app
        .get(
            &format!("/api/v1/groups/search?q={group_no}"),
            Some(&dave.token),
        )
        .await;
    assert_eq!(by_no.status, StatusCode::OK);
    assert!(by_no.arr("items").iter().any(|i| i["id"] == group_id));
    assert_error(
        &app.get("/api/v1/groups/search?q=", Some(&dave.token)).await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Disabling search hides it.
    let hide = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({"searchable": false}),
        )
        .await;
    assert_eq!(hide.status, StatusCode::OK);
    assert_eq!(hide.body["is_public"], false);
    let hidden = app
        .get("/api/v1/groups/search?q=Ops", Some(&dave.token))
        .await;
    assert!(hidden.arr("items").iter().all(|i| i["id"] != group_id));
    let show = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({"is_public": true}),
        )
        .await;
    assert_eq!(show.status, StatusCode::OK);
    assert_eq!(show.body["is_public"], true);

    // Invite-only groups reject self join.
    let private = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Private Club", "member_ids": [bob.id]})),
        )
        .await;
    assert_eq!(private.status, StatusCode::CREATED);
    let private_join = app
        .post(
            &format!("/api/v1/groups/{}/join", private.id()),
            Some(&dave.token),
            None,
        )
        .await;
    assert_error(&private_join, StatusCode::FORBIDDEN, "join_forbidden");

    // Approval flow: apply (idempotent), list, approve, welcome.
    let apply = app
        .post(
            &format!("/api/v1/groups/{group_id}/join"),
            Some(&dave.token),
            Some(json!({"message": "请通过"})),
        )
        .await;
    assert_eq!(apply.status, StatusCode::CREATED, "{}", apply.body);
    assert_eq!(apply.body["status"], "pending");
    assert_eq!(apply.body["joined"], false);
    assert_eq!(apply.body["join_request"]["status"], "pending");
    assert_eq!(apply.body["join_request"]["user"]["id"], dave.id);
    assert_eq!(apply.body["join_request"]["message"], "请通过");
    let req_id = apply.body["join_request"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let apply_again = app
        .post(
            &format!("/api/v1/groups/{group_id}/join"),
            Some(&dave.token),
            Some(json!({"message": "again"})),
        )
        .await;
    assert_eq!(apply_again.status, StatusCode::OK);
    assert_eq!(apply_again.body["join_request"]["id"], req_id);

    // Only managers can list/approve join requests.
    assert_error(
        &app.get(
            &format!("/api/v1/groups/{group_id}/join-requests"),
            Some(&dave.token),
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_group_member",
    );
    assert_error(
        &app.get(
            &format!("/api/v1/groups/{group_id}/join-requests"),
            Some(&bob.token),
        )
        .await,
        StatusCode::FORBIDDEN,
        "forbidden",
    );
    let pending = app
        .get(
            &format!("/api/v1/groups/{group_id}/join-requests?status=pending"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(pending.status, StatusCode::OK, "{}", pending.body);
    assert_eq!(pending.arr("items").len(), 1);
    assert_eq!(pending.arr("items")[0]["id"], req_id);
    let approved_empty = app
        .get(
            &format!("/api/v1/groups/{group_id}/join-requests?status=approved"),
            Some(&alice.token),
        )
        .await;
    assert!(approved_empty.arr("items").is_empty());
    assert_error(
        &app.get(
            &format!("/api/v1/groups/{group_id}/join-requests?status=bogus"),
            Some(&alice.token),
        )
        .await,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let approve = app
        .post(
            &format!("/api/v1/groups/{group_id}/join-requests/{req_id}/approve"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(approve.status, StatusCode::OK, "{}", approve.body);
    assert_eq!(approve.body["status"], "approved");
    assert_eq!(approve.body["reviewed_by"], alice.id);
    assert!(approve.body["reviewed_at"].is_string());
    // Idempotent approve; no duplicate welcome.
    let approve_again = app
        .post(
            &format!("/api/v1/groups/{group_id}/join-requests/{req_id}/approve"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(approve_again.status, StatusCode::OK);
    assert_eq!(approve_again.body["status"], "approved");
    let dave_send = send_text(&app, &dave.token, &conv_id, "hello ops").await;
    assert_eq!(dave_send.status, StatusCode::CREATED, "{}", dave_send.body);
    let history = group_history(&app, &dave.token, &conv_id).await;
    let dave_welcomes: Vec<&Value> = history
        .iter()
        .filter(|m| m["meta"]["event"] == "group_welcome" && m["meta"]["user_id"] == dave.id)
        .collect();
    assert_eq!(dave_welcomes.len(), 1, "dave welcomed exactly once");
    let welcome = dave_welcomes[0];
    assert_eq!(welcome["content"], "欢迎加入 Ops");
    assert_eq!(welcome["source"], "system");
    assert_eq!(welcome["sender"], Value::Null);
    assert!(has_event(&history, "group_member_joined"));
    let members = app
        .get(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&alice.token),
        )
        .await;
    assert!(members
        .arr("items")
        .iter()
        .any(|m| m["user"]["id"] == dave.id));

    // Reject flow; rejected cannot be approved; re-apply creates a fresh request.
    let erin_apply = app
        .post(
            &format!("/api/v1/groups/{group_id}/join"),
            Some(&erin.token),
            None,
        )
        .await;
    assert_eq!(
        erin_apply.status,
        StatusCode::CREATED,
        "{}",
        erin_apply.body
    );
    let erin_req = erin_apply.body["join_request"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let reject = app
        .post(
            &format!("/api/v1/groups/{group_id}/join-requests/{erin_req}/reject"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(reject.status, StatusCode::OK, "{}", reject.body);
    assert_eq!(reject.body["status"], "rejected");
    let reject_again = app
        .post(
            &format!("/api/v1/groups/{group_id}/join-requests/{erin_req}/reject"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(reject_again.status, StatusCode::OK);
    assert_error(
        &app.post(
            &format!("/api/v1/groups/{group_id}/join-requests/{erin_req}/approve"),
            Some(&alice.token),
            None,
        )
        .await,
        StatusCode::CONFLICT,
        "join_request_not_pending",
    );
    let erin_reapply = app
        .post(
            &format!("/api/v1/groups/{group_id}/join"),
            Some(&erin.token),
            None,
        )
        .await;
    assert_eq!(
        erin_reapply.status,
        StatusCode::CREATED,
        "{}",
        erin_reapply.body
    );
    assert_ne!(erin_reapply.body["join_request"]["id"], erin_req);

    // Open join: direct entry, idempotent repeat, welcome message.
    let open = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({
                "name": "Open Club",
                "member_ids": [],
                "join_mode": "open",
                "welcome": "hi open"
            })),
        )
        .await;
    assert_eq!(open.status, StatusCode::CREATED, "{}", open.body);
    let open_id = open.id().to_string();
    let open_conv = open.body["conversation_id"].as_str().unwrap().to_string();
    let open_join = app
        .post(
            &format!("/api/v1/groups/{open_id}/join"),
            Some(&dave.token),
            None,
        )
        .await;
    assert_eq!(open_join.status, StatusCode::CREATED, "{}", open_join.body);
    assert_eq!(open_join.body["status"], "joined");
    assert_eq!(open_join.body["joined"], true);
    assert_eq!(open_join.body["group"]["my_role"], "member");
    assert_eq!(open_join.body["group"]["member_count"], 2);
    let open_join_again = app
        .post(
            &format!("/api/v1/groups/{open_id}/join"),
            Some(&dave.token),
            None,
        )
        .await;
    assert_eq!(open_join_again.status, StatusCode::OK);
    assert_eq!(open_join_again.body["status"], "already_member");
    assert_eq!(open_join_again.body["joined"], false);
    let open_history = group_history(&app, &dave.token, &open_conv).await;
    assert!(has_event(&open_history, "group_member_joined"));
    assert_eq!(
        system_messages(&open_history)
            .iter()
            .filter(|(e, c)| e == "group_welcome" && c == "hi open")
            .count(),
        1
    );
}

// ---------------------------------------------------------------------------
// 6. Account security: devices / token revocation / account deletion
// ---------------------------------------------------------------------------
#[tokio::test]
async fn device_sessions_access_token_revocation_and_account_deletion() {
    let app = test_app().await;
    let alice = register_with_headers(
        &app,
        "alice_01",
        "Alice",
        "device-alice-01",
        "203.0.113.10",
        "ZakChatTest/1.0",
    )
    .await;
    let login2 = login_with_headers(
        &app,
        "alice_01",
        "password123",
        "device-alice-02",
        "198.51.100.7",
        "ZakChatTest/2.0",
    )
    .await;
    assert_eq!(login2.status, StatusCode::OK, "{}", login2.body);
    let token2 = login2.str("access_token").to_string();
    let refresh2 = login2.str("refresh_token").to_string();

    // GET /me/devices lists both sessions with IP/UA/current flags.
    let devices = app.get("/api/v1/me/devices", Some(&alice.token)).await;
    assert_eq!(devices.status, StatusCode::OK, "{}", devices.body);
    let items = devices.arr("items");
    assert_eq!(items.len(), 2, "{}", devices.body);
    assert_eq!(items[0]["current"], true);
    assert_eq!(items[0]["device_id"], "device-alice-01");
    assert_eq!(items[0]["ip"], "203.0.113.10");
    assert_eq!(items[0]["user_agent"], "ZakChatTest/1.0");
    assert_eq!(items[0]["is_active"], true);
    assert!(items[0]["session_id"].is_string());
    assert!(items[0]["last_seen_at"].is_string());
    let dev2 = items
        .iter()
        .find(|d| d["device_id"] == "device-alice-02")
        .expect("device 2");
    assert_eq!(dev2["current"], false);
    assert_eq!(dev2["ip"], "198.51.100.7");
    assert_eq!(dev2["user_agent"], "ZakChatTest/2.0");
    assert_eq!(dev2["name"], "Test Device");
    assert_eq!(dev2["is_active"], true);
    assert!(dev2["session_id"].is_string());
    let session2_id = dev2["session_id"].as_str().unwrap().to_string();
    assert_eq!(
        app.get("/api/v1/me", Some(&token2)).await.status,
        StatusCode::OK
    );

    // Delete other device by session id → access token rejected immediately.
    let kicked = app
        .delete(
            &format!("/api/v1/me/devices/{session2_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(kicked.status, StatusCode::NO_CONTENT, "{}", kicked.body);
    assert_error(
        &app.get("/api/v1/me", Some(&token2)).await,
        StatusCode::UNAUTHORIZED,
        "unauthorized",
    );
    assert_error(
        &app.post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({"refresh_token": refresh2, "device_id": "device-alice-02"})),
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "refresh_token_invalid",
    );
    let active = app.get("/api/v1/me/devices", Some(&alice.token)).await;
    assert_eq!(active.arr("items").len(), 1);
    let all = app
        .get(
            "/api/v1/me/devices?include_revoked=true",
            Some(&alice.token),
        )
        .await;
    assert_eq!(all.arr("items").len(), 2);
    let revoked = all
        .arr("items")
        .iter()
        .find(|d| d["device_id"] == "device-alice-02")
        .unwrap();
    assert_eq!(revoked["is_active"], false);
    assert!(revoked["revoked_at"].is_string());
    assert_error(
        &app.delete("/api/v1/me/devices/no-such-device", Some(&alice.token))
            .await,
        StatusCode::NOT_FOUND,
        "not_found",
    );

    // Password change: old access tokens are rejected immediately even on
    // devices whose device row was not revoked; current refresh still works.
    let login3 = login_with_headers(
        &app,
        "alice_01",
        "password123",
        "device-alice-03",
        "192.0.2.20",
        "ZakChatTest/3.0",
    )
    .await;
    assert_eq!(login3.status, StatusCode::OK);
    let token3 = login3.str("access_token").to_string();
    let refresh3 = login3.str("refresh_token").to_string();
    let changed = app
        .put(
            "/api/v1/me/password",
            Some(&alice.token),
            json!({"old_password": "password123", "new_password": "newpassword123"}),
        )
        .await;
    assert_eq!(changed.status, StatusCode::NO_CONTENT, "{}", changed.body);
    assert_error(
        &app.get("/api/v1/me", Some(&alice.token)).await,
        StatusCode::UNAUTHORIZED,
        "token_revoked",
    );
    assert_error(
        &app.get("/api/v1/me", Some(&token3)).await,
        StatusCode::UNAUTHORIZED,
        "token_revoked",
    );
    assert_error(
        &app.post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({"refresh_token": refresh3, "device_id": "device-alice-03"})),
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "refresh_token_invalid",
    );
    let refreshed = app
        .post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({"refresh_token": alice.refresh_token, "device_id": alice.device_id})),
        )
        .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    let alice_token = refreshed.str("access_token").to_string();
    assert_eq!(
        app.get("/api/v1/me", Some(&alice_token)).await.status,
        StatusCode::OK
    );
    assert_error(
        &login_with_headers(
            &app,
            "alice_01",
            "password123",
            "device-alice-04",
            "192.0.2.21",
            "ZakChatTest/4.0",
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "invalid_credentials",
    );
    let new_login = login_with_headers(
        &app,
        "alice_01",
        "newpassword123",
        "device-alice-04",
        "192.0.2.21",
        "ZakChatTest/4.0",
    )
    .await;
    assert_eq!(new_login.status, StatusCode::OK, "{}", new_login.body);

    // Account deletion: soft tombstone, sessions revoked, access/token/login blocked.
    let bob = register_with_headers(
        &app,
        "bob_01",
        "Bob",
        "device-bob-01",
        "203.0.113.30",
        "ZakChatTest/1.0",
    )
    .await;
    let bob_refresh = bob.refresh_token.clone();
    let deleted = app.delete("/api/v1/me/account", Some(&bob.token)).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_error(
        &app.get("/api/v1/me", Some(&bob.token)).await,
        StatusCode::UNAUTHORIZED,
        "token_revoked",
    );
    assert_error(
        &app.post(
            "/api/v1/auth/refresh",
            None,
            Some(json!({"refresh_token": bob_refresh, "device_id": bob.device_id})),
        )
        .await,
        StatusCode::UNAUTHORIZED,
        "refresh_token_invalid",
    );
    assert_error(
        &app.post(
            "/api/v1/auth/login",
            None,
            Some(json!({
                "identifier": "bob_01",
                "password": "password123",
                "device": device("device-bob-02")
            })),
        )
        .await,
        StatusCode::FORBIDDEN,
        "account_disabled",
    );
    let re_register = register_with(&app, "bob_01", "Bob Again", "device-bob-03").await;
    assert_error(&re_register, StatusCode::CONFLICT, "username_taken");
    // Repeated deletion with the revoked token is unauthenticated.
    assert_error(
        &app.delete("/api/v1/me/account", Some(&bob.token)).await,
        StatusCode::UNAUTHORIZED,
        "token_revoked",
    );
    // Another user is unaffected.
    assert_eq!(
        app.get("/api/v1/me", Some(&alice_token)).await.status,
        StatusCode::OK
    );
    // Devices list after password change: alice's current device still present.
    let devices_after = app.get("/api/v1/me/devices", Some(&alice_token)).await;
    assert_eq!(devices_after.status, StatusCode::OK);
    let current = devices_after
        .arr("items")
        .iter()
        .find(|d| d["current"] == true)
        .cloned()
        .expect("current device present");
    assert_eq!(current["device_id"], alice.device_id);
    assert_eq!(current["is_active"], true);
}
