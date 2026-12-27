mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn pov_friends_requests_conversations_and_impersonation() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend_a = user(&app, "friend_a", "FriendA").await;
    let friend_b = user(&app, "friend_b", "FriendB").await;
    let stranger = user(&app, "stranger_01", "Stranger").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    // Befriend friend_a through pending request + owner approval on behalf of the contact.
    add_virtual_friend(&app, &owner, &friend_a, &contact_id).await;

    // POV friends (owner only) + legacy alias `/friends`.
    let friends = app
        .get(&format!("{base}/pov/friends"), Some(&owner.token))
        .await;
    assert_eq!(friends.status, StatusCode::OK, "{}", friends.body);
    assert!(friends
        .arr("items")
        .iter()
        .any(|i| i["user"]["id"] == friend_a.id));
    let alias = app
        .get(&format!("{base}/friends"), Some(&owner.token))
        .await;
    assert_eq!(alias.status, StatusCode::OK, "{}", alias.body);
    assert_eq!(alias.arr("items").len(), friends.arr("items").len());
    for path in [
        "pov/friends",
        "friends",
        "pov/conversations",
        "pov/friends/requests",
        "friend-requests",
    ] {
        assert_error(
            &app.get(&format!("{base}/{path}"), Some(&stranger.token))
                .await,
            StatusCode::FORBIDDEN,
            "not_virtual_owner",
        );
    }

    // POV conversations: list + start/open existing.
    let convs = app
        .get(&format!("{base}/pov/conversations"), Some(&owner.token))
        .await;
    assert_eq!(convs.status, StatusCode::OK, "{}", convs.body);
    assert!(convs
        .arr("items")
        .iter()
        .any(|c| c["peer"]["id"] == friend_a.id));
    let existing = app
        .post(
            &format!("{base}/pov/conversations"),
            Some(&owner.token),
            Some(json!({"user_id": friend_a.id})),
        )
        .await;
    assert_eq!(existing.status, StatusCode::OK, "{}", existing.body);
    assert_eq!(existing.body["peer"]["id"], friend_a.id);
    // Non-friend cannot be DM'd from POV.
    let non_friend = app
        .post(
            &format!("{base}/pov/conversations"),
            Some(&owner.token),
            Some(json!({"user_id": friend_b.id})),
        )
        .await;
    assert_error(&non_friend, StatusCode::FORBIDDEN, "friend_required");
    assert_error(
        &app.post(
            &format!("{base}/pov/conversations"),
            Some(&stranger.token),
            Some(json!({"user_id": friend_a.id})),
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );

    // POV send friend request by zak_id; requester is the virtual contact.
    let sent = app
        .post(
            &format!("{base}/pov/friends/requests"),
            Some(&owner.token),
            Some(json!({"zak_id": friend_b.zak_id, "message": "hi from mochi"})),
        )
        .await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);
    assert_eq!(sent.body["status"], "pending");
    assert_eq!(sent.body["auto_accepted"], false);
    assert_eq!(sent.body["requester"]["id"], contact_id);
    assert_eq!(sent.body["addressee"]["id"], friend_b.id);
    let req_id = sent.id().to_string();

    // Legacy POST alias `/friend-requests` sends as the virtual contact too.
    let sent2 = app
        .post(
            &format!("{base}/friend-requests"),
            Some(&owner.token),
            Some(json!({"user_id": stranger.id})),
        )
        .await;
    assert_eq!(sent2.status, StatusCode::CREATED, "{}", sent2.body);
    assert_eq!(sent2.body["requester"]["id"], contact_id);
    let req2_id = sent2.id().to_string();

    let outgoing = app
        .get(
            &format!("{base}/pov/friends/requests?direction=outgoing&status=pending"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(outgoing.status, StatusCode::OK, "{}", outgoing.body);
    assert!(outgoing.arr("items").iter().any(|i| i["id"] == req_id));
    assert!(outgoing.arr("items").iter().any(|i| i["id"] == req2_id));

    // friend_b sees the incoming request from the virtual contact and accepts it normally.
    let incoming_b = app
        .get(
            "/api/v1/friends/requests?direction=incoming&status=pending",
            Some(&friend_b.token),
        )
        .await;
    assert!(incoming_b
        .arr("items")
        .iter()
        .any(|i| i["requester"]["id"] == contact_id));
    let accepted_b = app
        .post(
            &format!("/api/v1/friends/requests/{req_id}/accept"),
            Some(&friend_b.token),
            None,
        )
        .await;
    assert_eq!(accepted_b.status, StatusCode::OK, "{}", accepted_b.body);
    assert_eq!(accepted_b.body["status"], "accepted");

    // POV friends now includes friend_b; a fresh direct conversation can be started.
    let friends = app
        .get(&format!("{base}/pov/friends"), Some(&owner.token))
        .await;
    assert!(friends
        .arr("items")
        .iter()
        .any(|i| i["user"]["id"] == friend_b.id));
    let conv_b = app
        .post(
            &format!("{base}/pov/conversations"),
            Some(&owner.token),
            Some(json!({"user_id": friend_b.id})),
        )
        .await;
    // Accepting the virtual contact's request materialized the direct conversation.
    assert_eq!(conv_b.status, StatusCode::OK, "{}", conv_b.body);
    let conv_b_id = conv_b.id().to_string();

    // Impersonation in the VC<->friend_b direct conversation (owner is NOT a member).
    let imp = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv_b_id,
                "content_type": "text",
                "content": "hello friend B, this is Mochi"
            })),
        )
        .await;
    assert_eq!(imp.status, StatusCode::CREATED, "{}", imp.body);
    assert_eq!(imp.body["sender_id"], contact_id);
    assert_eq!(imp.body["source"], "impersonation");
    assert_eq!(imp.body["actor_id"], owner.id);
    assert_eq!(imp.body["sender"]["is_virtual"], true);
    assert_eq!(imp.body["meta"]["impersonated_by"], owner.id);

    // friend_b sees it as a normal message from the virtual contact.
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_b_id}/messages"),
            Some(&friend_b.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.body);
    assert!(history.arr("items").iter().any(|m| {
        m["id"] == imp.body["id"] && m["sender_id"] == contact_id && m["source"] == "impersonation"
    }));

    // Non-owner cannot impersonate.
    assert_error(
        &app.post(
            &format!("{base}/impersonate"),
            Some(&stranger.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv_b_id,
                "content_type": "text",
                "content": "nope"
            })),
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );

    // Owner approval queue: approve a pending incoming request; POV list shows outgoing too.
    let other = user(&app, "other_01", "Other").await;
    let req_other = app
        .post(
            "/api/v1/friends/requests",
            Some(&other.token),
            Some(json!({"user_id": contact_id})),
        )
        .await;
    assert_eq!(req_other.status, StatusCode::CREATED, "{}", req_other.body);
    let req_other_id = req_other.id().to_string();
    let incoming = app
        .get(
            &format!("{base}/friend-requests?direction=incoming&status=pending"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(incoming.status, StatusCode::OK, "{}", incoming.body);
    assert!(incoming
        .arr("items")
        .iter()
        .any(|i| i["id"] == req_other_id));
    let approve = app
        .post(
            &format!("{base}/friend-requests/{req_other_id}/accept"),
            Some(&owner.token),
            None,
        )
        .await;
    assert_eq!(approve.status, StatusCode::OK, "{}", approve.body);
    assert_eq!(approve.body["status"], "accepted");

    let outgoing_all = app
        .get(
            &format!("{base}/friend-requests?direction=outgoing"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(outgoing_all.status, StatusCode::OK);
    assert!(outgoing_all.arr("items").iter().any(|i| i["id"] == req2_id));
}

#[tokio::test]
async fn pull_refresh_endpoints_are_all_available() {
    // Reproduces the 0.1.2 Android pull-to-refresh failures: the client calls
    // every one of these with limit=100 (moments feed used to 422 with
    // "limit 必须在 1-50 之间") and none may return 404/405.
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;
    let _ = send_text(&app, &alice.token, &conv_id, "hi").await;
    let moment = app
        .post(
            "/api/v1/moments",
            Some(&alice.token),
            Some(json!({"content": "hello feed", "visibility": "public"})),
        )
        .await;
    assert_eq!(moment.status, StatusCode::CREATED, "{}", moment.body);
    let moment_id = moment.id().to_string();
    let comment = app
        .post(
            &format!("/api/v1/moments/{moment_id}/comments"),
            Some(&bob.token),
            Some(json!({"content": "nice"})),
        )
        .await;
    assert_eq!(comment.status, StatusCode::CREATED, "{}", comment.body);
    let _ = create_virtual(&app, &alice, "Mochi").await;

    for path in [
        "/api/v1/conversations?limit=100".to_string(),
        "/api/v1/friends?limit=100".to_string(),
        "/api/v1/friends/requests?direction=incoming&status=pending&limit=100".to_string(),
        "/api/v1/friends/requests?direction=outgoing&status=pending&limit=100".to_string(),
        "/api/v1/groups?limit=100".to_string(),
        "/api/v1/moments/feed?limit=100".to_string(),
        format!("/api/v1/moments/{moment_id}/comments?limit=100"),
        "/api/v1/virtual-contacts/mine?limit=100".to_string(),
        "/api/v1/users/search?q=m&limit=50".to_string(),
        "/api/v1/sync/bootstrap".to_string(),
    ] {
        let res = app.get(&path, Some(&alice.token)).await;
        assert_eq!(res.status, StatusCode::OK, "{path} -> {}", res.body);
    }

    let page = app
        .get("/api/v1/moments/feed?limit=100", Some(&alice.token))
        .await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert!(!page.arr("items").is_empty());
    // A cursor returned by the feed is accepted by the next pull.
    if let Some(next) = page.body["next_cursor"].as_str() {
        let next_page = app
            .get(
                &format!("/api/v1/moments/feed?limit=100&cursor={}", urlencode(next)),
                Some(&alice.token),
            )
            .await;
        assert_eq!(next_page.status, StatusCode::OK, "{}", next_page.body);
    }

    // Bootstrap cursor is accepted on the next sync pull (and cursor=0 asks for bootstrap).
    let boot = app.get("/api/v1/sync/bootstrap", Some(&alice.token)).await;
    let cursor = boot.body["cursor"].as_i64().unwrap();
    let ev = app
        .get(
            &format!("/api/v1/sync/events?cursor={}&limit=100", cursor.max(1)),
            Some(&alice.token),
        )
        .await;
    assert_eq!(ev.status, StatusCode::OK, "{}", ev.body);
}

fn urlencode(raw: &str) -> String {
    raw.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}
