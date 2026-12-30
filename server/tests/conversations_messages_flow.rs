mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};
use uuid::Uuid;

#[tokio::test]
async fn direct_conversation_requires_friend_and_is_idempotent() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;

    let not_friends = app
        .post(
            "/api/v1/conversations",
            Some(&alice.token),
            Some(json!({"type":"direct","peer_user_id": bob.id})),
        )
        .await;
    assert_error(&not_friends, StatusCode::FORBIDDEN, "friend_required");
    let self_conv = app
        .post(
            "/api/v1/conversations",
            Some(&alice.token),
            Some(json!({"type":"direct","peer_user_id": alice.id})),
        )
        .await;
    assert_error(
        &self_conv,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let ghost = app
        .post(
            "/api/v1/conversations",
            Some(&alice.token),
            Some(json!({"type":"direct","peer_user_id": "00000000-0000-0000-0000-000000000099"})),
        )
        .await;
    assert_error(&ghost, StatusCode::NOT_FOUND, "not_found");

    befriend(&app, &alice, &bob).await;
    let (conv_id, status) = start_direct(&app, &alice, &bob.id).await;
    assert_eq!(status, StatusCode::CREATED);
    let (again_id, status2) = start_direct(&app, &bob, &alice.id).await;
    assert_eq!(status2, StatusCode::OK);
    assert_eq!(conv_id, again_id);

    let view = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(view.status, StatusCode::OK, "{}", view.body);
    assert_eq!(view.body["type"], "direct");
    assert_eq!(view.body["peer"]["id"], bob.id);
    assert_eq!(view.body["last_seq"], 0);
    assert_eq!(view.body["unread_count"], 0);
    assert_eq!(view.body["can_send"], true);
    assert_eq!(view.body["is_pinned"], false);
    let outsider = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&carol.token),
        )
        .await;
    assert_error(&outsider, StatusCode::FORBIDDEN, "not_in_conversation");
    let outsider_msgs = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&carol.token),
        )
        .await;
    assert_error(&outsider_msgs, StatusCode::FORBIDDEN, "not_in_conversation");

    let list = app.get("/api/v1/conversations", Some(&alice.token)).await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.arr("items").len(), 1);
    assert_eq!(list.body["items"][0]["id"], conv_id);

    // Settings
    let pinned = app
        .patch(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&alice.token),
            json!({"is_pinned": true, "is_muted": true}),
        )
        .await;
    assert_eq!(pinned.status, StatusCode::OK);
    assert_eq!(pinned.body["is_pinned"], true);
    assert_eq!(pinned.body["is_muted"], true);
    // Other member unaffected
    let bob_view = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_view.body["is_pinned"], false);
}

#[tokio::test]
async fn send_idempotency_pagination_read_and_clear() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;

    let client_id = Uuid::new_v4().to_string();
    let body = json!({"client_msg_id": client_id, "content_type": "text", "content": "hello once"});
    let first = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&alice.token),
            Some(body.clone()),
        )
        .await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    assert_eq!(first.body["seq"], 1);
    assert_eq!(first.body["source"], "user");
    assert_eq!(first.body["sender_id"], alice.id);
    assert_eq!(first.body["sender"]["id"], alice.id);
    assert_eq!(first.body["content"], "hello once");
    assert_eq!(first.body["deleted"], false);
    assert_eq!(first.body["client_msg_id"], client_id);
    let duplicate = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&alice.token),
            Some(body),
        )
        .await;
    assert_eq!(
        duplicate.status,
        StatusCode::OK,
        "idempotent resend must be 200: {}",
        duplicate.body
    );
    assert_eq!(duplicate.body["id"], first.body["id"]);
    assert_eq!(duplicate.body["seq"], 1);

    for i in 2..=6 {
        let sender = if i % 2 == 0 { &bob } else { &alice };
        let res = send_text(&app, &sender.token, &conv_id, &format!("message {i}")).await;
        assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
        assert_eq!(res.body["seq"], i);
    }

    // History: DESC with before_seq pagination.
    let page1 = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages?limit=2"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(page1.status, StatusCode::OK, "{}", page1.body);
    assert_eq!(page1.body["has_more"], true);
    assert_eq!(page1.body["items"][0]["content"], "message 6");
    assert_eq!(page1.body["items"][1]["content"], "message 5");
    assert_eq!(page1.body["next_before_seq"], 5);
    assert_eq!(page1.body["next_after_seq"], 6);
    let page2 = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages?limit=2&before_seq=5"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(page2.body["items"][0]["content"], "message 4");
    assert_eq!(page2.body["items"][1]["content"], "message 3");
    assert_eq!(page2.body["has_more"], true);
    let page3 = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages?limit=10&before_seq=3"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(page3.arr("items").len(), 2);
    assert_eq!(page3.body["has_more"], false);
    assert!(page3.body["next_before_seq"].is_null());

    // after_seq catch-up (returns newest page in DESC order)
    let catchup = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages?after_seq=4&limit=10"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(
        catchup.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["content"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["message 6", "message 5"]
    );
    assert_eq!(catchup.body["has_more"], false);

    let bad_limit = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages?limit=101"),
            Some(&alice.token),
        )
        .await;
    assert_error(
        &bad_limit,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let both = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages?before_seq=2&after_seq=5"),
            Some(&alice.token),
        )
        .await;
    assert_error(&both, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");

    // Conversation summary & unread counts
    let bob_conv = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_conv.body["last_seq"], 6);
    assert_eq!(
        bob_conv.body["unread_count"], 3,
        "messages 1,3,5 from Alice"
    );
    assert_eq!(
        bob_conv.body["last_message"]["content_preview"],
        "message 6"
    );
    assert_eq!(bob_conv.body["last_message"]["sender_id"], bob.id);
    let bob_me = app.get("/api/v1/me", Some(&bob.token)).await;
    assert_eq!(bob_me.body["unread_total"], 3);

    // Read cursor monotonic + clamped
    let read = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/read"),
            Some(&bob.token),
            Some(json!({"seq": 4})),
        )
        .await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.body);
    assert_eq!(read.body["last_seq"], 6);
    let bob_state = read.body["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user_id"] == bob.id)
        .unwrap();
    assert_eq!(bob_state["last_read_seq"], 4);
    let older = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/read"),
            Some(&bob.token),
            Some(json!({"seq": 2})),
        )
        .await;
    let bob_state = older.body["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user_id"] == bob.id)
        .unwrap();
    assert_eq!(bob_state["last_read_seq"], 4);
    let huge = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/read"),
            Some(&bob.token),
            Some(json!({"seq": 999})),
        )
        .await;
    let bob_state = huge.body["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["user_id"] == bob.id)
        .unwrap();
    assert_eq!(bob_state["last_read_seq"], 6);
    let bob_me = app.get("/api/v1/me", Some(&bob.token)).await;
    assert_eq!(bob_me.body["unread_total"], 0);
    let read_state = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/read-state"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(read_state.body["members"].as_array().unwrap().len(), 2);
    let neg = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/read"),
            Some(&bob.token),
            Some(json!({"seq": -1})),
        )
        .await;
    assert_error(&neg, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");

    // Clear local history for Bob only
    let cleared = app
        .post(
            &format!("/api/v1/conversations/{conv_id}/clear"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
    assert_eq!(cleared.body["cleared_before_seq"], 6);
    assert!(cleared.body["last_message"].is_null());
    assert_eq!(cleared.body["unread_count"], 0);
    let bob_hist = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&bob.token),
        )
        .await;
    assert!(bob_hist.arr("items").is_empty());
    let alice_hist = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(alice_hist.arr("items").len(), 6);
}

#[tokio::test]
async fn message_validation_attachments_reply_and_mentions() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;

    let img = upload_ready(&app, &alice.token, "chat_image", "cat.png", "image/png").await;
    let file = upload_ready(
        &app,
        &alice.token,
        "chat_file",
        "doc.pdf",
        "application/pdf",
    )
    .await;
    let bob_img = upload_ready(&app, &bob.token, "chat_image", "bob.png", "image/png").await;
    let other_purpose =
        upload_ready(&app, &alice.token, "moment_image", "m.png", "image/png").await;

    let image_msg = app.post(&format!("/api/v1/conversations/{conv_id}/messages"), Some(&alice.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "content_type": "image", "content": "look", "attachment_ids": [img]
    }))).await;
    assert_eq!(image_msg.status, StatusCode::CREATED, "{}", image_msg.body);
    assert_eq!(image_msg.body["content_type"], "image");
    assert_eq!(image_msg.body["attachments"][0]["id"], img);
    assert_eq!(image_msg.body["attachments"][0]["purpose"], "chat_image");
    let image_url = image_msg.body["attachments"][0]["url"].as_str().unwrap();
    assert!(image_url.starts_with("http://localhost:8080/api/v1/media/"));
    assert!(image_url.contains("/content?token="));
    assert!(image_msg.body["attachments"][0]["url_expires_at"].is_null());

    let file_msg = app.post(&format!("/api/v1/conversations/{conv_id}/messages"), Some(&alice.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "content_type": "file", "attachment_ids": [file]
    }))).await;
    assert_eq!(file_msg.status, StatusCode::CREATED, "{}", file_msg.body);
    assert_eq!(file_msg.body["attachments"][0]["filename"], "doc.pdf");

    let send = |token: String, body: Value| {
        let app = &app;
        let conv_id = conv_id.clone();
        async move {
            app.post(
                &format!("/api/v1/conversations/{conv_id}/messages"),
                Some(&token),
                Some(body),
            )
            .await
        }
    };
    let missing_att = send(
        alice.token.clone(),
        json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "image"}),
    )
    .await;
    assert_error(
        &missing_att,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let wrong_purpose = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "image", "attachment_ids": [other_purpose]})).await;
    assert_error(
        &wrong_purpose,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let reuse = send(bob.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "image", "attachment_ids": [img]})).await;
    assert_error(&reuse, StatusCode::FORBIDDEN, "forbidden");
    let reuse2 = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "image", "attachment_ids": [img]})).await;
    assert_error(
        &reuse2,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let too_many_ids: Vec<String> = (0..10).map(|_| Uuid::new_v4().to_string()).collect();
    let too_many = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "file", "attachment_ids": too_many_ids})).await;
    assert_error(
        &too_many,
        StatusCode::PAYLOAD_TOO_LARGE,
        "too_many_attachments",
    );
    let text_with_att = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "hi", "attachment_ids": [bob_img]})).await;
    assert_error(
        &text_with_att,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let empty_text = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "   "})).await;
    assert_error(
        &empty_text,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let long_text = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "x".repeat(4001)})).await;
    assert_error(
        &long_text,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let system_type = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "system", "content": "x"})).await;
    assert_error(
        &system_type,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Reply/quote validation
    let bad_reply = send(bob.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "x", "reply_to_message_id": "00000000-0000-0000-0000-000000000099"})).await;
    assert_error(
        &bad_reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let reply = send(bob.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "nice cat", "reply_to_message_id": image_msg.id()})).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.body["reply_to_message_id"], image_msg.id());

    // Mentions validation
    let bad_mention = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "hi", "mentions": [carol.id]})).await;
    assert_error(
        &bad_mention,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let mention = send(alice.token.clone(), json!({"client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "hi @bob", "mentions": [bob.id, bob.id]})).await;
    assert_eq!(mention.status, StatusCode::CREATED, "{}", mention.body);
    assert_eq!(mention.body["mentions"], json!([bob.id]));

    // Single message fetch (idempotent read)
    let fetched = app
        .get(
            &format!(
                "/api/v1/conversations/{conv_id}/messages/{}",
                image_msg.id()
            ),
            Some(&bob.token),
        )
        .await;
    assert_eq!(fetched.status, StatusCode::OK);
    assert_eq!(fetched.body["id"], image_msg.id());
    let ghost = app
        .get(
            &format!(
                "/api/v1/conversations/{conv_id}/messages/00000000-0000-0000-0000-000000000099"
            ),
            Some(&bob.token),
        )
        .await;
    assert_error(&ghost, StatusCode::NOT_FOUND, "not_found");
    let _ = bob_img;
}

#[tokio::test]
async fn recall_rules_and_group_dissolve() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    befriend(&app, &alice, &bob).await;
    befriend(&app, &alice, &carol).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;

    let img = upload_ready(&app, &alice.token, "chat_image", "a.png", "image/png").await;
    let msg = app.post(&format!("/api/v1/conversations/{conv_id}/messages"), Some(&alice.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "content_type": "image", "content": "secret", "attachment_ids": [img]
    }))).await;
    let not_sender = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{}", msg.id()),
            Some(&bob.token),
        )
        .await;
    assert_error(&not_sender, StatusCode::FORBIDDEN, "forbidden");
    let recalled = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{}", msg.id()),
            Some(&alice.token),
        )
        .await;
    assert_eq!(recalled.status, StatusCode::OK, "{}", recalled.body);
    assert_eq!(recalled.body["deleted"], true);
    assert!(recalled.body["content"].is_null());
    assert!(recalled.body["attachments"].as_array().unwrap().is_empty());
    assert!(recalled.body["deleted_at"].is_string());
    // Replying to a recalled message is rejected.
    let reply_recalled = app.post(&format!("/api/v1/conversations/{conv_id}/messages"), Some(&bob.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "content_type": "text", "content": "hey", "reply_to_message_id": msg.id()
    }))).await;
    assert_error(
        &reply_recalled,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Group chat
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
    let bob_send = send_text(&app, &bob.token, &group_conv, "hi team").await;
    assert_eq!(bob_send.status, StatusCode::CREATED, "{}", bob_send.body);
    assert_eq!(bob_send.body["group_id"], group_id);
    let carol_read = app
        .get(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&carol.token),
        )
        .await;
    assert_error(&carol_read, StatusCode::FORBIDDEN, "not_in_conversation");
    let dissolve = app
        .delete(&format!("/api/v1/groups/{group_id}"), Some(&alice.token))
        .await;
    assert_eq!(dissolve.status, StatusCode::NO_CONTENT);
    let send_dissolved = send_text(&app, &bob.token, &group_conv, "still here?").await;
    assert_error(&send_dissolved, StatusCode::FORBIDDEN, "group_dissolved");
    let history = app
        .get(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK);
    let items = history.arr("items");
    assert_eq!(
        items.len(),
        3,
        "dissolve system message + bob message + created"
    );
    assert_eq!(items[0]["content_type"], "system");
    assert_eq!(items[0]["meta"]["event"], "group_dissolved");
    assert!(items[0]["content"].as_str().unwrap().contains("解散了群聊"));
    assert!(items[0]["sender"].is_null());
    assert_eq!(items[1]["content"], "hi team");
    assert_eq!(items[1]["sender_id"], bob.id);
    assert_eq!(items[2]["content_type"], "system");
    assert_eq!(items[2]["meta"]["event"], "group_created");
    assert!(items[2]["sender"].is_null());
    let _ = carol;
}

#[tokio::test]
async fn deleted_virtual_and_unfriended_peer_block_sending() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let auto = add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    assert_eq!(auto.status, StatusCode::OK);
    let (conv_id, _) = start_direct(&app, &friend, &contact_id).await;
    let first = send_text(&app, &friend.token, &conv_id, "hello mochi").await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);

    app.delete(
        &format!("/api/v1/virtual-contacts/{contact_id}"),
        Some(&owner.token),
    )
    .await;
    let blocked = send_text(&app, &friend.token, &conv_id, "hello?").await;
    assert_error(&blocked, StatusCode::CONFLICT, "virtual_contact_deleted");
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK);

    // Human: unfriend blocks sending
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (human_conv, _) = start_direct(&app, &alice, &bob.id).await;
    app.delete(&format!("/api/v1/friends/{}", bob.id), Some(&alice.token))
        .await;
    let send_unfriended = send_text(&app, &alice.token, &human_conv, "hi?").await;
    assert_error(&send_unfriended, StatusCode::FORBIDDEN, "friend_required");
}
