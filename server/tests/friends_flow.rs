mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;

#[tokio::test]
async fn human_friend_request_lifecycle() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;

    let req = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({
                "user_id": bob.id, "message": "  hi bob  "
            })),
        )
        .await;
    assert_eq!(req.status, StatusCode::CREATED, "{}", req.body);
    assert_eq!(req.body["status"], "pending");
    assert_eq!(req.body["auto_accepted"], false);
    assert_eq!(req.body["message"], "hi bob");
    assert_eq!(req.body["requester"]["id"], alice.id);
    assert_eq!(req.body["addressee"]["id"], bob.id);
    let request_id = req.id().to_string();

    // Duplicate pending request in either direction -> already_friends.
    let dup = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({"user_id": bob.id})),
        )
        .await;
    assert_error(&dup, StatusCode::CONFLICT, "already_friends");
    let reverse = app
        .post(
            "/api/v1/friends/requests",
            Some(&bob.token),
            Some(json!({"user_id": alice.id})),
        )
        .await;
    assert_error(&reverse, StatusCode::CONFLICT, "already_friends");

    // Lists
    let incoming = app
        .get(
            "/api/v1/friends/requests?direction=incoming&status=pending",
            Some(&bob.token),
        )
        .await;
    assert_eq!(incoming.status, StatusCode::OK);
    assert_eq!(incoming.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(incoming.body["items"][0]["id"], request_id);
    let outgoing = app
        .get(
            "/api/v1/friends/requests?direction=outgoing",
            Some(&alice.token),
        )
        .await;
    assert_eq!(outgoing.body["items"][0]["id"], request_id);

    // Only the addressee can accept.
    let wrong_actor = app
        .post(
            &format!("/api/v1/friends/requests/{request_id}/accept"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_error(&wrong_actor, StatusCode::FORBIDDEN, "forbidden");
    let accepted = app
        .post(
            &format!("/api/v1/friends/requests/{request_id}/accept"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.body);
    assert_eq!(accepted.body["status"], "accepted");
    assert!(accepted.body["responded_at"].is_string());
    let accept_again = app
        .post(
            &format!("/api/v1/friends/requests/{request_id}/accept"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_error(&accept_again, StatusCode::CONFLICT, "conflict");

    // Friend lists both ways
    let alice_friends = app.get("/api/v1/friends", Some(&alice.token)).await;
    assert_eq!(alice_friends.body["items"].as_array().unwrap().len(), 1);
    assert_eq!(alice_friends.body["items"][0]["user"]["id"], bob.id);
    assert_eq!(alice_friends.body["items"][0]["is_virtual"], false);
    assert!(alice_friends.body["items"][0]["friend_since"].is_string());

    // Status
    let status = app
        .get(
            &format!("/api/v1/friends/status?user_id={}", bob.id),
            Some(&alice.token),
        )
        .await;
    assert_eq!(status.body["relationship"], "friend");
    assert_eq!(status.body["friendship_id"], request_id);
    let status_self = app
        .get(
            &format!("/api/v1/friends/status?user_id={}", alice.id),
            Some(&alice.token),
        )
        .await;
    assert_eq!(status_self.body["relationship"], "self");

    // Already friends -> conflict
    let again = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({"user_id": bob.id})),
        )
        .await;
    assert_error(&again, StatusCode::CONFLICT, "already_friends");

    // Delete friend -> relationship none, list empty
    let removed = app
        .delete(&format!("/api/v1/friends/{}", bob.id), Some(&alice.token))
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    let status = app
        .get(
            &format!("/api/v1/friends/status?user_id={}", bob.id),
            Some(&alice.token),
        )
        .await;
    assert_eq!(status.body["relationship"], "none");
    assert!(
        app.get("/api/v1/friends", Some(&alice.token)).await.body["items"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let remove_again = app
        .delete(&format!("/api/v1/friends/{}", bob.id), Some(&alice.token))
        .await;
    assert_error(&remove_again, StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn reject_and_reapply_reuses_row() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;

    let first = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({"user_id": bob.id})),
        )
        .await;
    let first_id = first.id().to_string();
    let rejected = app
        .post(
            &format!("/api/v1/friends/requests/{first_id}/reject"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(rejected.status, StatusCode::OK);
    assert_eq!(rejected.body["status"], "rejected");
    let bob_status = app
        .get(
            &format!("/api/v1/friends/status?user_id={}", alice.id),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_status.body["relationship"], "none");

    // Re-apply after rejection reuses the same row and flips direction if needed.
    let second = app
        .post(
            "/api/v1/friends/requests",
            Some(&bob.token),
            Some(json!({"user_id": alice.id})),
        )
        .await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.body);
    assert_eq!(second.id(), first_id);
    assert_eq!(second.body["status"], "pending");
    assert_eq!(second.body["requester"]["id"], bob.id);
    assert_eq!(second.body["addressee"]["id"], alice.id);
}

#[tokio::test]
async fn self_unknown_deleted_target_and_validation() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;

    let self_req = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({"user_id": alice.id})),
        )
        .await;
    assert_error(
        &self_req,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let missing_fields = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &missing_fields,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let unknown = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({"user_id": "00000000-0000-0000-0000-000000000099"})),
        )
        .await;
    assert_error(&unknown, StatusCode::NOT_FOUND, "not_found");
    let too_long = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({"user_id": bob.id, "message": "x".repeat(101)})),
        )
        .await;
    assert_error(
        &too_long,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // By zak_id works too.
    let by_rain = app
        .post(
            "/api/v1/friends/requests",
            Some(&alice.token),
            Some(json!({"zak_id": bob.zak_id})),
        )
        .await;
    assert_eq!(by_rain.status, StatusCode::CREATED, "{}", by_rain.body);
    let _ = by_rain.id().to_string();

    // Deleting an account: friend requests to it are 404, existing friendships drop from list.
    let carol = user(&app, "carol_01", "Carol").await;
    befriend(&app, &alice, &carol).await;
    app.state
        .repos
        .users
        .soft_delete_user(
            uuid::Uuid::parse_str(&carol.id).unwrap(),
            chrono::Utc::now(),
        )
        .await
        .unwrap();
    let to_deleted = app
        .post(
            "/api/v1/friends/requests",
            Some(&bob.token),
            Some(json!({"user_id": carol.id})),
        )
        .await;
    assert_error(&to_deleted, StatusCode::NOT_FOUND, "not_found");
    // Carol's friends still show as tombstone entry (deleted_at set).
    let friends = app.get("/api/v1/friends", Some(&alice.token)).await;
    let carol_entry = friends.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["user"]["id"] == carol.id)
        .expect("tombstone friend");
    assert!(carol_entry["user"]["deleted_at"].is_string());
}

#[tokio::test]
async fn virtual_contact_friend_request_is_pending_until_owner_approves() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;

    let req = app
        .post(
            "/api/v1/friends/requests",
            Some(&friend.token),
            Some(json!({"user_id": contact_id, "message": "hi mochi"})),
        )
        .await;
    assert_eq!(req.status, StatusCode::CREATED, "{}", req.body);
    assert_eq!(req.body["status"], "pending");
    assert_eq!(req.body["auto_accepted"], false);
    assert!(req.body["responded_at"].is_null());
    assert_eq!(req.body["addressee"]["id"], contact_id);
    let req_id = req.id().to_string();

    // Not auto-approved: friend list does not include the virtual contact yet.
    let friends = app.get("/api/v1/friends", Some(&friend.token)).await;
    assert!(!friends.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["user"]["id"] == contact_id));

    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    // Owner approval queue lists the pending request.
    let incoming = app
        .get(
            &format!("{base}/friend-requests?direction=incoming&status=pending"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(incoming.status, StatusCode::OK, "{}", incoming.body);
    assert_eq!(incoming.arr("items").len(), 1);
    assert_eq!(incoming.body["items"][0]["id"], req_id);
    assert_eq!(incoming.body["items"][0]["requester"]["id"], friend.id);
    assert_eq!(incoming.body["items"][0]["addressee"]["id"], contact_id);

    // Non-owner cannot list or approve.
    assert_error(
        &app.get(&format!("{base}/friend-requests"), Some(&friend.token))
            .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );
    assert_error(
        &app.post(
            &format!("{base}/friend-requests/{req_id}/accept"),
            Some(&friend.token),
            None,
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );

    let accepted = app
        .post(
            &format!("{base}/friend-requests/{req_id}/accept"),
            Some(&owner.token),
            None,
        )
        .await;
    assert_eq!(accepted.status, StatusCode::OK, "{}", accepted.body);
    assert_eq!(accepted.body["status"], "accepted");
    assert!(accepted.body["responded_at"].is_string());
    let accept_again = app
        .post(
            &format!("{base}/friend-requests/{req_id}/accept"),
            Some(&owner.token),
            None,
        )
        .await;
    assert_error(&accept_again, StatusCode::CONFLICT, "conflict");

    // Friend list + direct conversation now exist.
    let friends = app.get("/api/v1/friends", Some(&friend.token)).await;
    assert!(friends.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["user"]["id"] == contact_id && i["is_virtual"] == true));
    let convs = app.get("/api/v1/conversations", Some(&friend.token)).await;
    assert!(convs.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["peer"]["id"] == contact_id));

    // Reject path.
    let other = user(&app, "other_01", "Other").await;
    let req2 = app
        .post(
            "/api/v1/friends/requests",
            Some(&other.token),
            Some(json!({"user_id": contact_id})),
        )
        .await;
    assert_eq!(req2.status, StatusCode::CREATED, "{}", req2.body);
    let req2_id = req2.id().to_string();
    let rejected = app
        .post(
            &format!("{base}/friend-requests/{req2_id}/reject"),
            Some(&owner.token),
            None,
        )
        .await;
    assert_eq!(rejected.status, StatusCode::OK, "{}", rejected.body);
    assert_eq!(rejected.body["status"], "rejected");
    assert!(!app
        .get("/api/v1/friends", Some(&other.token))
        .await
        .arr("items")
        .iter()
        .any(|i| i["user"]["id"] == contact_id));

    // Owner is auto-friend with own virtual contact at creation.
    let owner_friends = app.get("/api/v1/friends", Some(&owner.token)).await;
    assert!(owner_friends.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["user"]["id"] == contact_id));

    // After the virtual contact is soft-deleted, adding it returns 409.
    app.delete(&base, Some(&owner.token)).await;
    let deleted = app
        .post(
            "/api/v1/friends/requests",
            Some(&other.token),
            Some(json!({"user_id": contact_id})),
        )
        .await;
    assert_error(&deleted, StatusCode::CONFLICT, "virtual_contact_deleted");
}

#[tokio::test]
async fn virtual_contact_auto_accept_friends_policy_switch() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    // Default off.
    let policies = app
        .get(&format!("{base}/policies"), Some(&owner.token))
        .await;
    assert_eq!(policies.status, StatusCode::OK);
    assert_eq!(policies.body["default"]["auto_accept_friends"], false);

    // Enable auto-accept.
    let enabled = app
        .put(
            &format!("{base}/policies/default"),
            Some(&owner.token),
            json!({"auto_reply": true, "allow_tools": true, "auto_accept_friends": true}),
        )
        .await;
    assert_eq!(enabled.status, StatusCode::OK, "{}", enabled.body);
    assert_eq!(enabled.body["default"]["auto_accept_friends"], true);

    let friend = user(&app, "friend_01", "Friend").await;
    let res = app
        .post(
            "/api/v1/friends/requests",
            Some(&friend.token),
            Some(json!({"user_id": contact_id, "message": "hi mochi"})),
        )
        .await;
    assert_eq!(
        res.status,
        StatusCode::OK,
        "auto-accept must be 200: {}",
        res.body
    );
    assert_eq!(res.body["status"], "accepted");
    assert_eq!(res.body["auto_accepted"], true);
    assert!(res.body["responded_at"].is_string());
    assert_eq!(res.body["addressee"]["id"], contact_id);

    // Auto-approved requests create the direct conversation immediately.
    let convs = app.get("/api/v1/conversations", Some(&friend.token)).await;
    assert!(convs.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["peer"]["id"] == contact_id));
    // Owner approval queue has no pending requests.
    let pending = app
        .get(
            &format!("{base}/friend-requests?direction=incoming&status=pending"),
            Some(&owner.token),
        )
        .await;
    assert!(pending.arr("items").is_empty());

    // Disable auto-accept -> next request stays pending.
    let disabled = app
        .put(
            &format!("{base}/policies/default"),
            Some(&owner.token),
            json!({"auto_reply": true, "allow_tools": true, "auto_accept_friends": false}),
        )
        .await;
    assert_eq!(disabled.status, StatusCode::OK);
    assert_eq!(disabled.body["default"]["auto_accept_friends"], false);
    let other = user(&app, "other_01", "Other").await;
    let pending_res = app
        .post(
            "/api/v1/friends/requests",
            Some(&other.token),
            Some(json!({"user_id": contact_id})),
        )
        .await;
    assert_eq!(
        pending_res.status,
        StatusCode::CREATED,
        "{}",
        pending_res.body
    );
    assert_eq!(pending_res.body["status"], "pending");
    assert_eq!(pending_res.body["auto_accepted"], false);

    // Creating with policy.auto_accept_friends=true also auto-accepts.
    let auto_vc = app
        .post(
            "/api/v1/virtual-contacts",
            Some(&owner.token),
            Some(json!({
                "display_name": "Auto", "persona": "P",
                "policy": {"auto_reply": true, "allow_tools": true, "auto_accept_friends": true}
            })),
        )
        .await;
    assert_eq!(auto_vc.status, StatusCode::CREATED, "{}", auto_vc.body);
    assert_eq!(auto_vc.body["policy"]["auto_accept_friends"], true);
    let auto_id = auto_vc.body["user"]["id"].as_str().unwrap().to_string();
    let third = user(&app, "third_01", "Third").await;
    let auto_res = app
        .post(
            "/api/v1/friends/requests",
            Some(&third.token),
            Some(json!({"zak_id": auto_vc.body["user"]["zak_id"]})),
        )
        .await;
    assert_eq!(auto_res.status, StatusCode::OK, "{}", auto_res.body);
    assert_eq!(auto_res.body["status"], "accepted");
    assert_eq!(auto_res.body["auto_accepted"], true);
    let _ = auto_id;

    // Self is already owner-friend -> conflict.
    let again = app
        .post(
            "/api/v1/friends/requests",
            Some(&friend.token),
            Some(json!({"user_id": contact_id})),
        )
        .await;
    assert_error(&again, StatusCode::CONFLICT, "already_friends");
}
