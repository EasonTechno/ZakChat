mod common;

use std::sync::Arc;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};
use uuid::Uuid;
use zakchat_server::config::Config;
use zakchat_server::services::reply::StubReplyEngine;

async fn cursor_of(app: &TestApp, token: &str) -> i64 {
    let boot = app.get("/api/v1/sync/bootstrap", Some(token)).await;
    assert_eq!(boot.status, StatusCode::OK, "{}", boot.body);
    boot.body["cursor"].as_i64().unwrap()
}

async fn sync_events_after(app: &TestApp, token: &str, cursor: i64) -> Vec<Value> {
    let res = app
        .get(
            &format!("/api/v1/sync/events?cursor={cursor}&limit=500"),
            Some(token),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    res.body["items"].as_array().cloned().unwrap_or_default()
}

fn deleted_event<'a>(events: &'a [Value], message_id: &str) -> &'a Value {
    events
        .iter()
        .find(|e| e["kind"] == "message.deleted" && e["entity_id"] == message_id)
        .unwrap_or_else(|| {
            panic!("missing message.deleted sync event for {message_id}: {events:?}")
        })
}

#[tokio::test]
async fn recall_and_delete_sync_tombstones_and_preview() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;

    let alice_cursor = cursor_of(&app, &alice.token).await;
    let bob_cursor = cursor_of(&app, &bob.token).await;

    // Recall: sender within the window; tombstone carries delete_kind/deleted_by.
    let img = upload_ready(&app, &alice.token, "chat_image", "secret.png", "image/png").await;
    let msg = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "content": "secret caption",
                "attachment_ids": [img],
                "mentions": [bob.id]
            })),
        )
        .await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    assert_eq!(msg.body["mentions"], json!([bob.id]));
    let msg_id = msg.id().to_string();

    let recalled = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(recalled.status, StatusCode::OK, "{}", recalled.body);
    assert_eq!(recalled.body["deleted"], true);
    assert_eq!(recalled.body["delete_kind"], "recall");
    assert_eq!(recalled.body["deleted_by"], alice.id);
    assert!(recalled.body["content"].is_null());
    assert!(recalled.body["attachments"].as_array().unwrap().is_empty());
    assert!(recalled.body["mentions"].as_array().unwrap().is_empty());
    assert_eq!(recalled.body["meta"], json!({}));
    assert!(recalled.body["deleted_at"].is_string());
    let recalled_at = recalled.body["deleted_at"].clone();

    // Both sides see the tombstone in history and conversation preview.
    let bob_hist = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_hist.status, StatusCode::OK);
    let item = &bob_hist.arr("items")[0];
    assert_eq!(item["id"], msg_id);
    assert_eq!(item["deleted"], true);
    assert_eq!(item["delete_kind"], "recall");
    assert_eq!(item["deleted_by"], alice.id);
    assert!(item["content"].is_null());
    assert!(item["attachments"].as_array().unwrap().is_empty());

    let bob_conv = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_conv.body["last_message"]["deleted"], true);
    assert!(bob_conv.body["last_message"]["content_preview"].is_null());
    assert_eq!(bob_conv.body["last_message"]["delete_kind"], "recall");

    // Sync events for both members carry action/actor + tombstone view.
    for (token, cursor) in [(&alice.token, alice_cursor), (&bob.token, bob_cursor)] {
        let events = sync_events_after(&app, token, cursor).await;
        let ev = deleted_event(&events, &msg_id);
        assert_eq!(ev["conversation_id"], conv_id);
        assert_eq!(ev["payload"]["action"], "recall");
        assert_eq!(ev["payload"]["actor_id"], alice.id);
        assert_eq!(ev["payload"]["message"]["deleted"], true);
        assert_eq!(ev["payload"]["message"]["delete_kind"], "recall");
        assert!(ev["payload"]["message"]["content"].is_null());
    }

    // Repeat recall is idempotent (same tombstone, no second event required).
    let recalled_again = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(recalled_again.status, StatusCode::OK);
    assert_eq!(recalled_again.body["deleted_at"], recalled_at);
    assert_eq!(recalled_again.body["delete_kind"], "recall");

    // Deleting an already-recalled message is idempotent and keeps the first kind.
    let deleted_after_recall = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg_id}/delete"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(deleted_after_recall.status, StatusCode::OK);
    assert_eq!(deleted_after_recall.body["delete_kind"], "recall");
    assert_eq!(deleted_after_recall.body["deleted_at"], recalled_at);

    // Delete: sender can delete own message at any time; peer can't.
    let msg2 = send_text(&app, &alice.token, &conv_id, "to be deleted").await;
    assert_eq!(msg2.status, StatusCode::CREATED, "{}", msg2.body);
    let msg2_id = msg2.id().to_string();
    let bob_delete = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg2_id}/delete"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_error(&bob_delete, StatusCode::FORBIDDEN, "forbidden");
    let carol_delete = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg2_id}/delete"),
            Some(&carol.token),
            None,
        )
        .await;
    assert_error(&carol_delete, StatusCode::FORBIDDEN, "not_in_conversation");
    let bob_recall_alias = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg2_id}"),
            Some(&bob.token),
        )
        .await;
    assert_error(&bob_recall_alias, StatusCode::FORBIDDEN, "forbidden");

    let carol_cursor = cursor_of(&app, &carol.token).await;
    let bob_cursor2 = cursor_of(&app, &bob.token).await;
    let deleted = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg2_id}/delete"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.body);
    assert_eq!(deleted.body["deleted"], true);
    assert_eq!(deleted.body["delete_kind"], "delete");
    assert_eq!(deleted.body["deleted_by"], alice.id);
    assert!(deleted.body["content"].is_null());
    let deleted_at = deleted.body["deleted_at"].clone();

    // Idempotent repeat returns the same tombstone.
    let deleted_twice = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg2_id}/delete"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(deleted_twice.status, StatusCode::OK);
    assert_eq!(deleted_twice.body["deleted_at"], deleted_at);
    assert_eq!(deleted_twice.body["delete_kind"], "delete");

    // Peer sync event reflects delete action; outsider gets no event.
    let events = sync_events_after(&app, &bob.token, bob_cursor2).await;
    let ev = deleted_event(&events, &msg2_id);
    assert_eq!(ev["payload"]["action"], "delete");
    assert_eq!(ev["payload"]["actor_id"], alice.id);
    assert_eq!(ev["payload"]["message"]["delete_kind"], "delete");
    if carol_cursor > 0 {
        let carol_events = sync_events_after(&app, &carol.token, carol_cursor).await;
        assert!(
            !carol_events
                .iter()
                .any(|e| e["entity_id"] == msg2_id && e["kind"] == "message.deleted"),
            "non-member must not receive message.deleted events"
        );
    }

    // Preview + history update; replying to a deleted message is rejected.
    let bob_conv = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_conv.body["last_message"]["id"], msg2_id);
    assert_eq!(bob_conv.body["last_message"]["deleted"], true);
    assert_eq!(bob_conv.body["last_message"]["delete_kind"], "delete");
    assert!(bob_conv.body["last_message"]["content_preview"].is_null());
    let reply_deleted = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&bob.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "text",
                "content": "reply?",
                "reply_to_message_id": msg2_id
            })),
        )
        .await;
    assert_error(
        &reply_deleted,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
}

#[tokio::test]
async fn recall_window_expired_still_allows_delete() {
    let cfg = Config {
        message_recall_window_secs: -1,
        ..Config::for_tests()
    };
    let app = build_test_app_with(cfg, Arc::new(StubReplyEngine), None, None).await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;

    let msg = send_text(&app, &alice.token, &conv_id, "old message").await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    let msg_id = msg.id().to_string();

    // Recall is rejected once the window is exceeded...
    let recall = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg_id}"),
            Some(&alice.token),
        )
        .await;
    assert_error(&recall, StatusCode::FORBIDDEN, "forbidden");
    let still_there = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg_id}"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(still_there.body["deleted"], false);
    assert_eq!(still_there.body["content"], "old message");

    // ...but the sender can still delete it, and the peer sees the tombstone.
    let bob_cursor = cursor_of(&app, &bob.token).await;
    let deleted = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg_id}/delete"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.body);
    assert_eq!(deleted.body["deleted"], true);
    assert_eq!(deleted.body["delete_kind"], "delete");
    let events = sync_events_after(&app, &bob.token, bob_cursor).await;
    let ev = deleted_event(&events, &msg_id);
    assert_eq!(ev["payload"]["action"], "delete");
}

#[tokio::test]
async fn group_owner_and_admin_can_delete_but_members_and_system_message_cannot() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    let group = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Team", "member_ids": [bob.id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let group_id = group.id().to_string();
    let group_conv = group.body["conversation_id"].as_str().unwrap().to_string();

    // Group owner (alice) deletes bob's message.
    let bob_msg = send_text(&app, &bob.token, &group_conv, "bob says hi").await;
    assert_eq!(bob_msg.status, StatusCode::CREATED, "{}", bob_msg.body);
    let bob_msg_id = bob_msg.id().to_string();
    let bob_cursor = cursor_of(&app, &bob.token).await;
    let owner_delete = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages/{bob_msg_id}/delete"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(owner_delete.status, StatusCode::OK, "{}", owner_delete.body);
    assert_eq!(owner_delete.body["delete_kind"], "delete");
    assert_eq!(owner_delete.body["deleted_by"], alice.id);
    let events = sync_events_after(&app, &bob.token, bob_cursor).await;
    let ev = deleted_event(&events, &bob_msg_id);
    assert_eq!(ev["payload"]["action"], "delete");
    assert_eq!(ev["payload"]["actor_id"], alice.id);

    // Promote bob to admin: he can delete alice's message.
    let promoted = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.body);
    let alice_msg = send_text(&app, &alice.token, &group_conv, "alice says hi").await;
    assert_eq!(alice_msg.status, StatusCode::CREATED, "{}", alice_msg.body);
    let alice_msg_id = alice_msg.id().to_string();
    let admin_delete = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages/{alice_msg_id}/delete"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(admin_delete.status, StatusCode::OK, "{}", admin_delete.body);
    assert_eq!(admin_delete.body["deleted_by"], bob.id);

    // System message cannot be deleted; non-members are rejected.
    let history = app
        .get(
            &format!("/api/v1/conversations/{group_conv}/messages?limit=10"),
            Some(&alice.token),
        )
        .await;
    let system_id = history
        .arr("items")
        .iter()
        .find(|m| m["content_type"] == "system")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let system_delete = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages/{system_id}/delete"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_error(&system_delete, StatusCode::FORBIDDEN, "forbidden");
    let outsider = send_text(&app, &alice.token, &group_conv, "still visible?").await;
    let outsider_delete = app
        .post(
            &format!(
                "/api/v1/conversations/{group_conv}/messages/{}/delete",
                outsider.id()
            ),
            Some(&carol.token),
            None,
        )
        .await;
    assert_error(
        &outsider_delete,
        StatusCode::FORBIDDEN,
        "not_in_conversation",
    );
}
