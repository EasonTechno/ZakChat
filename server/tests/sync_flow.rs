mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn bootstrap_snapshot_and_incremental_events() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;

    // cursor=0 is invalid for /sync/events (must bootstrap first)
    let expired = app
        .get("/api/v1/sync/events?cursor=0", Some(&alice.token))
        .await;
    assert_error(&expired, StatusCode::CONFLICT, "cursor_expired");
    let missing = app.get("/api/v1/sync/events", Some(&alice.token)).await;
    assert_error(
        &missing,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;
    let sent = send_text(&app, &alice.token, &conv_id, "hello sync").await;
    assert_eq!(sent.status, StatusCode::CREATED);

    let bootstrap = app.get("/api/v1/sync/bootstrap", Some(&bob.token)).await;
    assert_eq!(bootstrap.status, StatusCode::OK, "{}", bootstrap.body);
    let cursor = bootstrap.body["cursor"].as_i64().unwrap();
    assert!(cursor > 0);
    assert_eq!(bootstrap.body["me"]["id"], bob.id);
    assert!(!bootstrap.body["devices"].as_array().unwrap().is_empty());
    assert_eq!(bootstrap.body["friends"].as_array().unwrap().len(), 1);
    assert_eq!(bootstrap.body["friends"][0]["user"]["id"], alice.id);
    assert_eq!(bootstrap.body["conversations"].as_array().unwrap().len(), 1);
    assert_eq!(bootstrap.body["conversations"][0]["id"], conv_id);
    assert_eq!(bootstrap.body["conversations"][0]["unread_count"], 1);
    assert!(bootstrap.body["owned_virtual_contacts"]
        .as_array()
        .unwrap()
        .is_empty());
    assert!(bootstrap.body["server_time"].is_string());

    // Sync from Bob's bootstrap cursor: nothing new yet
    let none = app
        .get(
            &format!("/api/v1/sync/events?cursor={cursor}"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(none.status, StatusCode::OK, "{}", none.body);
    assert!(none.arr("items").is_empty());
    assert_eq!(none.body["next_cursor"], cursor);
    assert_eq!(none.body["has_more"], false);

    // Alice sends two more messages -> Bob pulls message.new events with full Message payload
    let m2 = send_text(&app, &alice.token, &conv_id, "second").await;
    let m3 = send_text(&app, &bob.token, &conv_id, "third").await;
    let events = app
        .get(
            &format!("/api/v1/sync/events?cursor={cursor}&limit=100"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(events.status, StatusCode::OK, "{}", events.body);
    let items = events.arr("items").clone();
    assert_eq!(
        items.len(),
        2,
        "bob only receives events for his own stream: {}",
        events.body
    );
    let first = items
        .iter()
        .find(|e| e["kind"] == "message.new" && e["payload"]["message"]["id"] == m2.id())
        .unwrap();
    assert_eq!(first["entity_type"], "message");
    assert_eq!(first["entity_id"], m2.id());
    assert_eq!(first["conversation_id"], conv_id);
    assert_eq!(first["payload"]["message"]["content"], "second");
    assert_eq!(first["payload"]["message"]["seq"], 2);
    let second = items
        .iter()
        .find(|e| e["kind"] == "message.new" && e["payload"]["message"]["id"] == m3.id())
        .unwrap();
    assert_eq!(second["payload"]["message"]["content"], "third");
    let next_cursor = events.body["next_cursor"].as_i64().unwrap();
    assert!(next_cursor > cursor);

    // Read cursor event is delivered to the reader's own stream.
    app.post(
        &format!("/api/v1/conversations/{conv_id}/read"),
        Some(&bob.token),
        Some(json!({"seq": 3})),
    )
    .await;
    let after_read = app
        .get(
            &format!("/api/v1/sync/events?cursor={next_cursor}"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(after_read.arr("items").len(), 1);
    assert_eq!(after_read.body["items"][0]["kind"], "conversation.read");
    assert_eq!(after_read.body["items"][0]["payload"]["last_read_seq"], 3);

    // Alice received friend.accepted and message.new for her own sends.
    let alice_bootstrap = app.get("/api/v1/sync/bootstrap", Some(&alice.token)).await;
    let alice_cursor = alice_bootstrap.body["cursor"].as_i64().unwrap();
    assert!(alice_cursor > 0);
    let badge = app
        .get("/api/v1/sync/events?cursor=1", Some(&alice.token))
        .await;
    let kinds: Vec<&str> = badge
        .arr("items")
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert!(kinds.contains(&"message.new"));
    let _ = alice;
}

#[tokio::test]
async fn events_pagination_and_invalid_cursor() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;
    let boot = app.get("/api/v1/sync/bootstrap", Some(&bob.token)).await;
    let base_cursor = boot.body["cursor"].as_i64().unwrap();
    for i in 0..5 {
        send_text(&app, &alice.token, &conv_id, &format!("m{i}")).await;
    }
    let p1 = app
        .get(
            &format!("/api/v1/sync/events?cursor={base_cursor}&limit=2"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(p1.status, StatusCode::OK, "{}", p1.body);
    assert_eq!(p1.arr("items").len(), 2);
    assert_eq!(p1.body["has_more"], true);
    let c1 = p1.body["next_cursor"].as_i64().unwrap();
    assert_eq!(c1, p1.body["items"][1]["id"].as_i64().unwrap());
    let p2 = app
        .get(
            &format!("/api/v1/sync/events?cursor={c1}&limit=10"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(p2.arr("items").len(), 3);
    assert_eq!(p2.body["has_more"], false);

    let bad = app
        .get("/api/v1/sync/events?cursor=abc", Some(&bob.token))
        .await;
    assert_error(&bad, StatusCode::BAD_REQUEST, "bad_request");
}
