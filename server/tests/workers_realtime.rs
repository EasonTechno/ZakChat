mod common;

use std::time::Duration;

use axum::http::StatusCode;
use chrono::Utc;
use common::*;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message as WsMessage;
use uuid::Uuid;
use zakchat_server::models::virtual_contact::VcTriggerStatus;
use zakchat_server::workers::ReplyWorker;

#[tokio::test]
async fn stub_reply_worker_produces_no_fake_data() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let (conv_id, _) = start_direct(&app, &friend, &contact_id).await;

    let trigger = send_text(&app, &friend.token, &conv_id, "hello mochi").await;
    assert_eq!(trigger.status, StatusCode::CREATED, "{}", trigger.body);
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    assert_eq!(triggers.len(), 1);
    assert_eq!(triggers[0].status, VcTriggerStatus::Queued);

    let worker = ReplyWorker::with_tuning(app.state.clone(), "stub-worker", 10, 3, 60);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    assert_eq!(triggers[0].status, VcTriggerStatus::Skipped);
    assert!(triggers[0]
        .skip_reason
        .as_deref()
        .unwrap()
        .contains("reply_engine_not_configured"));
    assert!(triggers[0].run_id.is_none());

    // No reply message and no fake run were created.
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.arr("items").len(), 1);
    assert_eq!(history.body["items"][0]["sender_id"], friend.id);
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let runs = app.get(&format!("{base}/runs"), Some(&owner.token)).await;
    assert!(runs.arr("items").is_empty());
    assert_eq!(worker.run_once().await.unwrap(), 0);
}

#[tokio::test]
async fn group_trigger_rules_mention_only_all_and_auto_reply_off() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    let group = app
        .post(
            "/api/v1/groups",
            Some(&owner.token),
            Some(json!({"name": "Salon", "member_ids": [friend.id, contact_id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let conv_id = group.body["conversation_id"].as_str().unwrap().to_string();

    // mention_only (default): plain group message does not trigger the virtual contact
    let m1 = send_text(&app, &friend.token, &conv_id, "hello everyone").await;
    assert_eq!(m1.status, StatusCode::CREATED);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 50)
        .await
        .unwrap();
    let t1 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(m1.id()).unwrap())
        .unwrap();
    assert_eq!(t1.status, VcTriggerStatus::Skipped);
    assert_eq!(t1.skip_reason.as_deref(), Some("not_mentioned"));

    // @mention triggers queued
    let m2 = app.post(&format!("/api/v1/conversations/{conv_id}/messages"), Some(&friend.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "@Mochi what do you think?", "mentions": [contact_id]
    }))).await;
    assert_eq!(m2.status, StatusCode::CREATED, "{}", m2.body);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 50)
        .await
        .unwrap();
    let t2 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(m2.id()).unwrap())
        .unwrap();
    assert_eq!(t2.status, VcTriggerStatus::Queued);

    // group_reply_mode = all: plain message triggers
    let patched = app
        .patch(
            &base,
            Some(&owner.token),
            json!({"group_reply_mode": "all"}),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK);
    let m3 = send_text(&app, &friend.token, &conv_id, "second message").await;
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 50)
        .await
        .unwrap();
    let t3 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(m3.id()).unwrap())
        .unwrap();
    assert_eq!(t3.status, VcTriggerStatus::Queued);

    // Impersonation never triggers
    let imp = app.post(&format!("{base}/impersonate"), Some(&owner.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": conv_id, "content_type": "text", "content": "I am Mochi"
    }))).await;
    assert_eq!(imp.status, StatusCode::CREATED, "{}", imp.body);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 50)
        .await
        .unwrap();
    assert!(!triggers
        .iter()
        .any(|t| t.trigger_message_id == Uuid::parse_str(imp.id()).unwrap()));

    // auto_reply off -> skipped auto_reply_off (message still persisted)
    app.put(
        &format!("{base}/policies/default"),
        Some(&owner.token),
        json!({"auto_reply": false, "allow_tools": true}),
    )
    .await;
    let m4 = send_text(&app, &friend.token, &conv_id, "anyone there?").await;
    assert_eq!(m4.status, StatusCode::CREATED);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 50)
        .await
        .unwrap();
    let t4 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(m4.id()).unwrap())
        .unwrap();
    assert_eq!(t4.status, VcTriggerStatus::Skipped);
    assert_eq!(t4.skip_reason.as_deref(), Some("auto_reply_off"));
}

async fn recv_json(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
    let msg = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .expect("ws recv timeout")
        .expect("ws closed")
        .expect("ws error");
    serde_json::from_str(msg.to_text().expect("text frame")).expect("json frame")
}

#[tokio::test]
async fn ws_dev_channel_pushes_envelopes_and_rejects_bad_tokens() {
    let app = test_app().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn({
        let router = app.router.clone();
        async move {
            let _ = axum::serve(listener, router).await;
        }
    });

    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;

    // Missing/invalid tokens never upgrade.
    assert!(tokio_tungstenite::connect_async(format!(
        "ws://{addr}/api/v1/realtime/ws?token=bad-token"
    ))
    .await
    .is_err());
    assert!(
        tokio_tungstenite::connect_async(format!("ws://{addr}/api/v1/realtime/ws"))
            .await
            .is_err()
    );

    let url = |token: &str| format!("ws://{addr}/api/v1/realtime/ws?token={token}");
    let (mut bob_ws, _) = tokio_tungstenite::connect_async(url(&bob.token))
        .await
        .expect("bob ws");
    let connected = recv_json(&mut bob_ws).await;
    assert_eq!(connected["type"], "connected");
    assert_eq!(connected["user_id"], bob.id);
    let (mut carol_ws, _) = tokio_tungstenite::connect_async(url(&carol.token))
        .await
        .expect("carol ws");
    let _ = recv_json(&mut carol_ws).await;

    // Ping/pong
    bob_ws
        .send(WsMessage::Text(json!({"type": "ping"}).to_string().into()))
        .await
        .unwrap();
    let pong = recv_json(&mut bob_ws).await;
    assert_eq!(pong["type"], "pong");

    // REST send -> immediate realtime wake-up envelope for members only.
    let sent = send_text(&app, &alice.token, &conv_id, "hello ws").await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);
    let envelope = recv_json(&mut bob_ws).await;
    assert_eq!(envelope["v"], 1);
    assert_eq!(envelope["type"], "message.new");
    assert!(envelope["event_id"].is_string());
    assert!(envelope["ts"].is_string());
    assert_eq!(envelope["data"]["message"]["content"], "hello ws");
    assert_eq!(envelope["data"]["message"]["conversation_id"], conv_id);
    assert_eq!(envelope["data"]["message"]["sender"]["id"], alice.id);
    let no_carol = tokio::time::timeout(Duration::from_millis(300), carol_ws.next()).await;
    assert!(
        no_carol.is_err(),
        "non-recipient must not receive the envelope"
    );

    // Recall pushes message.deleted
    let recalled = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{}", sent.id()),
            Some(&alice.token),
        )
        .await;
    assert_eq!(recalled.status, StatusCode::OK, "{}", recalled.body);
    let envelope = recv_json(&mut bob_ws).await;
    assert_eq!(envelope["type"], "message.deleted");
    assert_eq!(envelope["data"]["message"]["deleted"], true);
    assert!(envelope["data"]["message"]["content"].is_null());

    drop(bob_ws);
    drop(carol_ws);
    server.abort();
    let _ = Utc::now();
}
