mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn group_lifecycle_members_roles_mute_and_dissolve() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    let dave = user(&app, "dave_01", "Dave").await;
    let virtual_id = create_virtual(&app, &alice, "Mochi").await;
    let deleted_virtual = create_virtual(&app, &alice, "Ghost").await;
    let deleted_res = app
        .delete(
            &format!("/api/v1/virtual-contacts/{deleted_virtual}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(
        deleted_res.status,
        StatusCode::NO_CONTENT,
        "delete virtual failed: {}",
        deleted_res.body
    );

    let created = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({
                "name": "  Book Club  ", "member_ids": [bob.id, virtual_id, bob.id]
            })),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let group_id = created.id().to_string();
    let conv_id = created.body["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(created.body["name"], "Book Club");
    assert_eq!(created.body["owner_id"], alice.id);
    assert_eq!(created.body["my_role"], "owner");
    assert_eq!(created.body["member_count"], 3);
    assert_eq!(created.body["announcement"], "");
    assert_eq!(created.body["deleted_at"], serde_json::Value::Null);
    assert!(created.body["avatar_url"].is_null());

    // System message exists in the group conversation.
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.body);
    assert_eq!(history.arr("items").len(), 1);
    assert_eq!(history.body["items"][0]["content_type"], "system");
    assert_eq!(history.body["items"][0]["source"], "system");
    assert!(history.body["items"][0]["sender"].is_null());

    // Access control
    let carol_get = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&carol.token))
        .await;
    assert_error(&carol_get, StatusCode::FORBIDDEN, "not_group_member");
    let carol_members = app
        .get(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&carol.token),
        )
        .await;
    assert_error(&carol_members, StatusCode::FORBIDDEN, "not_group_member");
    let carol_add = app
        .post(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&carol.token),
            Some(json!({"user_ids": [carol.id]})),
        )
        .await;
    assert_error(&carol_add, StatusCode::FORBIDDEN, "not_group_member");
    let bob_get = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_eq!(bob_get.status, StatusCode::OK);
    assert_eq!(bob_get.body["my_role"], "member");
    assert_eq!(
        app.get("/api/v1/groups", Some(&alice.token))
            .await
            .arr("items")
            .len(),
        1
    );
    assert_eq!(
        app.get("/api/v1/groups", Some(&bob.token))
            .await
            .arr("items")
            .len(),
        1
    );
    assert!(app
        .get("/api/v1/groups", Some(&carol.token))
        .await
        .arr("items")
        .is_empty());

    let members = app
        .get(
            &format!("/api/v1/groups/{group_id}/members"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(members.status, StatusCode::OK);
    let items = members.arr("items");
    assert_eq!(items.len(), 3);
    assert_eq!(items[0]["role"], "owner");
    assert_eq!(items[0]["user"]["id"], alice.id);
    assert!(items
        .iter()
        .any(|m| m["user"]["id"] == virtual_id && m["user"]["is_virtual"] == true));

    // Ordinary members cannot update group; owner can.
    let member_patch = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&bob.token),
            json!({"name": "Hijack"}),
        )
        .await;
    assert_error(&member_patch, StatusCode::FORBIDDEN, "forbidden");
    let patched = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({"name": "Book Club 2", "announcement": "  Friday 8pm  "}),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.body);
    assert_eq!(patched.body["name"], "Book Club 2");
    assert_eq!(patched.body["announcement"], "Friday 8pm");
    let long_ann = app
        .patch(
            &format!("/api/v1/groups/{group_id}"),
            Some(&alice.token),
            json!({"announcement": "x".repeat(501)}),
        )
        .await;
    assert_error(
        &long_ann,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Any active member can add members; invalid/deleted/already members are skipped.
    let added = app.post(&format!("/api/v1/groups/{group_id}/members"), Some(&bob.token), Some(json!({
        "user_ids": [carol.id, bob.id, virtual_id, deleted_virtual, "00000000-0000-0000-0000-000000000099"]
    }))).await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.body);
    assert_eq!(added.body["group_id"], group_id);
    assert_eq!(
        added.arr("added"),
        &vec![json!(carol.id)],
        "carol={} virtual={} deleted_virtual={} body={}",
        carol.id,
        virtual_id,
        deleted_virtual,
        added.body
    );
    assert_eq!(added.body["skipped"].as_array().unwrap().len(), 4);
    assert_eq!(added.body["member_count"], 4);
    let conv_for_carol = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&carol.token),
        )
        .await;
    assert_eq!(conv_for_carol.status, StatusCode::OK);
    assert_eq!(conv_for_carol.body["group"]["member_count"], 4);

    // Role management
    let promote = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_eq!(promote.status, StatusCode::OK, "{}", promote.body);
    assert_eq!(promote.body["role"], "admin");
    let admin_promote = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&bob.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_error(&admin_promote, StatusCode::FORBIDDEN, "forbidden");
    let self_nick = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&carol.token),
            json!({"group_nickname": "  CC  "}),
        )
        .await;
    assert_eq!(self_nick.status, StatusCode::OK, "{}", self_nick.body);
    assert_eq!(self_nick.body["group_nickname"], "CC");
    let member_mute = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&carol.token),
            json!({"muted_until": "2030-01-01T00:00:00Z"}),
        )
        .await;
    assert_error(&member_mute, StatusCode::FORBIDDEN, "forbidden");

    // Mute blocks sending
    let mute = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&bob.token),
            json!({"muted_until": "2030-01-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(mute.status, StatusCode::OK, "{}", mute.body);
    let muted_send = send_text(&app, &carol.token, &conv_id, "am I muted?").await;
    assert_error(&muted_send, StatusCode::FORBIDDEN, "muted");
    let bob_send = send_text(&app, &bob.token, &conv_id, "hello group").await;
    assert_eq!(bob_send.status, StatusCode::CREATED, "{}", bob_send.body);
    let unmute = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&bob.token),
            json!({"muted_until": "2020-01-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(unmute.status, StatusCode::OK);
    let unmuted_send = send_text(&app, &carol.token, &conv_id, "free again").await;
    assert_eq!(
        unmuted_send.status,
        StatusCode::CREATED,
        "{}",
        unmuted_send.body
    );

    // Owner transfer + leave rules
    let owner_leave = app
        .post(
            &format!("/api/v1/groups/{group_id}/leave"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_error(&owner_leave, StatusCode::CONFLICT, "owner_must_transfer");
    let transfer = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "owner"}),
        )
        .await;
    assert_eq!(transfer.status, StatusCode::OK, "{}", transfer.body);
    assert_eq!(transfer.body["role"], "owner");
    let group_after = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&alice.token))
        .await;
    assert_eq!(group_after.body["owner_id"], bob.id);
    assert_eq!(group_after.body["my_role"], "admin");
    let old_owner_leave = app
        .post(
            &format!("/api/v1/groups/{group_id}/leave"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(old_owner_leave.status, StatusCode::NO_CONTENT);
    let alice_after = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&alice.token),
        )
        .await;
    assert_error(&alice_after, StatusCode::FORBIDDEN, "not_in_conversation");
    let new_owner_leave = app
        .post(
            &format!("/api/v1/groups/{group_id}/leave"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_error(
        &new_owner_leave,
        StatusCode::CONFLICT,
        "owner_must_transfer",
    );
    let owner_kick = app
        .delete(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
        )
        .await;
    assert_error(&owner_kick, StatusCode::FORBIDDEN, "not_group_member");

    // Dissolve: only owner; members can still read history, cannot send.
    let non_owner_dissolve = app
        .delete(&format!("/api/v1/groups/{group_id}"), Some(&carol.token))
        .await;
    assert_error(&non_owner_dissolve, StatusCode::FORBIDDEN, "forbidden");
    let dissolve = app
        .delete(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_eq!(dissolve.status, StatusCode::NO_CONTENT, "{}", dissolve.body);
    let dissolved_send = send_text(&app, &carol.token, &conv_id, "anyone?").await;
    assert_error(&dissolved_send, StatusCode::FORBIDDEN, "group_dissolved");
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&carol.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK);
    let items = history.arr("items");
    assert!(items.len() >= 3, "system + user + dissolve messages");
    assert_eq!(items[0]["meta"]["event"], "group_dissolved");
    assert!(items[0]["content"].as_str().unwrap().contains("解散了群聊"));
    assert_eq!(items[0]["sender"], serde_json::Value::Null);
    let get_dissolved = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_eq!(get_dissolved.status, StatusCode::OK);
    assert!(get_dissolved.body["deleted_at"].is_string());
    assert!(app
        .get("/api/v1/groups", Some(&bob.token))
        .await
        .arr("items")
        .is_empty());
    let dissolve_again = app
        .delete(&format!("/api/v1/groups/{group_id}"), Some(&bob.token))
        .await;
    assert_error(&dissolve_again, StatusCode::FORBIDDEN, "group_dissolved");
    let _ = dave;
}

#[tokio::test]
async fn group_validation_and_kick_rules() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;
    let carol = user(&app, "carol_01", "Carol").await;
    let dave = user(&app, "dave_01", "Dave").await;

    let empty = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "   ", "member_ids": []})),
        )
        .await;
    assert_error(&empty, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
    let bad_member = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "G", "member_ids": [Uuid::new_v4().to_string()]})),
        )
        .await;
    assert_error(
        &bad_member,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    let created = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Crew", "member_ids": [bob.id], "avatar_attachment_id": null})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED);
    let group_id = created.id().to_string();
    let conv_id = created.body["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();
    // Add carol + promote bob admin
    app.post(
        &format!("/api/v1/groups/{group_id}/members"),
        Some(&alice.token),
        Some(json!({"user_ids": [carol.id]})),
    )
    .await;
    app.patch(
        &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
        Some(&alice.token),
        json!({"role": "admin"}),
    )
    .await;

    // Admin can kick a regular member; cannot kick owner; member cannot kick anyone.
    let member_kick = app
        .delete(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&carol.token),
        )
        .await;
    assert_error(&member_kick, StatusCode::FORBIDDEN, "forbidden");
    let admin_kick_owner = app
        .delete(
            &format!("/api/v1/groups/{group_id}/members/{}", alice.id),
            Some(&bob.token),
        )
        .await;
    assert_error(&admin_kick_owner, StatusCode::FORBIDDEN, "forbidden");
    let kick_ghost = app
        .delete(
            &format!("/api/v1/groups/{group_id}/members/{}", dave.id),
            Some(&bob.token),
        )
        .await;
    assert_error(&kick_ghost, StatusCode::NOT_FOUND, "not_found");
    let admin_kick = app
        .delete(
            &format!("/api/v1/groups/{group_id}/members/{}", carol.id),
            Some(&bob.token),
        )
        .await;
    assert_eq!(admin_kick.status, StatusCode::NO_CONTENT);
    let carol_conv = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&carol.token),
        )
        .await;
    assert_error(&carol_conv, StatusCode::FORBIDDEN, "not_in_conversation");
    let carol_leave = app
        .post(
            &format!("/api/v1/groups/{group_id}/leave"),
            Some(&carol.token),
            None,
        )
        .await;
    assert_error(&carol_leave, StatusCode::FORBIDDEN, "not_group_member");
    // Self-remove = leave; admin (not owner) can leave.
    let bob_leave = app
        .delete(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_leave.status, StatusCode::NO_CONTENT);
    let count = app
        .get(&format!("/api/v1/groups/{group_id}"), Some(&alice.token))
        .await;
    assert_eq!(count.body["member_count"], 1);
}
