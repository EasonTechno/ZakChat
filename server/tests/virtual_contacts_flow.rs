mod common;

use std::sync::Arc;

use axum::http::StatusCode;
use chrono::{Duration, Utc};
use common::*;
use serde_json::{json, Value};
use tokio::sync::Mutex as AsyncMutex;
use uuid::Uuid;
use zakchat_server::models::virtual_contact::{
    SandboxLogStream, SandboxSession, SandboxSessionStatus, VcTriggerStatus,
};
use zakchat_server::repos::NewSandboxLog;
use zakchat_server::services::reply::{
    ReplyContext, ReplyEngine, ReplyEngineError, ReplyGeneration,
};
use zakchat_server::workers::{DistillationWorker, ReplyWorker};

fn assert_not_virtual_owner(res: &TestResponse, contact_id: &str) {
    assert_error(res, StatusCode::FORBIDDEN, "not_virtual_owner");
    assert_eq!(res.body["error"]["details"]["contact_id"], contact_id);
}

#[tokio::test]
async fn owner_control_plane_crud_and_permission_matrix() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let stranger = user(&app, "stranger_01", "Stranger").await;

    let created = app.post("/api/v1/virtual-contacts", Some(&owner.token), Some(json!({
        "display_name": "  Mochi  ", "persona": "  你是 Mochi。  ", "bio": "  likes tea ",
        "tagline": "  a calm friend ", "greeting": "  hi! ", "policy": {"auto_reply": true, "allow_tools": false}
    }))).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let contact_id = created.body["user"]["id"].as_str().unwrap().to_string();
    assert_eq!(created.body["user"]["display_name"], "Mochi");
    assert_eq!(created.body["user"]["is_virtual"], true);
    assert_eq!(created.body["user"]["bio"], "likes tea");
    assert!(created.body["user"]["zak_id"]
        .as_str()
        .unwrap()
        .starts_with("vc_"));
    assert_eq!(created.body["owner_id"], owner.id);
    assert_eq!(created.body["persona"], "你是 Mochi。");
    assert_eq!(created.body["tagline"], "a calm friend");
    assert_eq!(created.body["greeting"], "hi!");
    assert_eq!(created.body["group_reply_mode"], "mention_only");
    assert_eq!(created.body["is_owner"], true);
    assert_eq!(
        created.body["policy"],
        json!({"auto_reply": true, "allow_tools": false, "auto_accept_friends": false, "auto_distill": false})
    );
    assert_eq!(created.body["distilling"], false);

    // Validation on create
    let too_long_name = app
        .post(
            "/api/v1/virtual-contacts",
            Some(&owner.token),
            Some(json!({"display_name": "n".repeat(33), "persona": "p"})),
        )
        .await;
    assert_error(
        &too_long_name,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let empty_persona = app
        .post(
            "/api/v1/virtual-contacts",
            Some(&owner.token),
            Some(json!({"display_name": "X", "persona": "   "})),
        )
        .await;
    assert_error(
        &empty_persona,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let ghost = app
        .get(
            "/api/v1/virtual-contacts/00000000-0000-0000-0000-000000000099",
            Some(&owner.token),
        )
        .await;
    assert_error(&ghost, StatusCode::NOT_FOUND, "not_found");

    // Owner vs public view
    let owner_view = app
        .get(
            &format!("/api/v1/virtual-contacts/{contact_id}"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(owner_view.status, StatusCode::OK);
    assert_eq!(owner_view.body["is_owner"], true);
    assert_eq!(owner_view.body["persona"], "你是 Mochi。");
    let friend_view = app
        .get(
            &format!("/api/v1/virtual-contacts/{contact_id}"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(friend_view.status, StatusCode::OK);
    assert_eq!(friend_view.body["is_owner"], false);
    assert!(friend_view.body["persona"].is_null());
    assert!(friend_view.body["owner_id"].is_null());
    assert!(friend_view.body["policy"].is_null());
    assert_eq!(friend_view.body["tagline"], "a calm friend");
    assert_eq!(friend_view.body["greeting"], "hi!");

    let mine = app
        .get("/api/v1/virtual-contacts/mine", Some(&owner.token))
        .await;
    assert_eq!(mine.status, StatusCode::OK);
    assert_eq!(mine.arr("items").len(), 1);
    assert!(app
        .get("/api/v1/virtual-contacts/mine", Some(&friend.token))
        .await
        .arr("items")
        .is_empty());

    // Owner-only matrix: every control-plane route returns 403 not_virtual_owner for non-owners.
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let fake = "00000000-0000-0000-0000-000000000099";
    assert_not_virtual_owner(
        &app.patch(
            &base,
            Some(&friend.token),
            json!({"display_name": "Hijack"}),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(&app.delete(&base, Some(&friend.token)).await, &contact_id);
    assert_not_virtual_owner(
        &app.get(&format!("{base}/policies"), Some(&friend.token))
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.put(
            &format!("{base}/policies/default"),
            Some(&friend.token),
            json!({"auto_reply": false, "allow_tools": true}),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.put(
            &format!("{base}/policies/friends/{}", owner.id),
            Some(&friend.token),
            json!({}),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.delete(
            &format!("{base}/policies/friends/{}", owner.id),
            Some(&friend.token),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(&app.post(&format!("{base}/impersonate"), Some(&friend.token), Some(json!({"client_msg_id": Uuid::new_v4().to_string(), "conversation_id": fake, "content_type": "text", "content": "x"}))).await, &contact_id);
    assert_not_virtual_owner(
        &app.get(&format!("{base}/memories"), Some(&friend.token))
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.post(
            &format!("{base}/memories"),
            Some(&friend.token),
            Some(json!({"content": "injected"})),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.delete(&format!("{base}/memories"), Some(&friend.token))
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.delete(&format!("{base}/memories/{fake}"), Some(&friend.token))
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.post(
            &format!("{base}/persona/distillations"),
            Some(&friend.token),
            Some(json!({})),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.get(
            &format!("{base}/persona/distillations"),
            Some(&friend.token),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.get(
            &format!("{base}/persona/distillations/{fake}"),
            Some(&friend.token),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.post(
            &format!("{base}/persona/distillations/{fake}/apply"),
            Some(&friend.token),
            Some(json!({"mode": "replace"})),
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.get(&format!("{base}/runs"), Some(&friend.token)).await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.get(&format!("{base}/runs/{fake}"), Some(&friend.token))
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.get(&format!("{base}/runs/{fake}/events"), Some(&friend.token))
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.get(&format!("{base}/sandbox"), Some(&friend.token))
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.post(&format!("{base}/sandbox/start"), Some(&friend.token), None)
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.post(&format!("{base}/sandbox/stop"), Some(&friend.token), None)
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.post(
            &format!("{base}/sandbox/restart"),
            Some(&friend.token),
            None,
        )
        .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.get(&format!("{base}/sandbox/logs"), Some(&friend.token))
            .await,
        &contact_id,
    );
    assert_not_virtual_owner(
        &app.post(
            &format!("{base}/sandbox/exec"),
            Some(&friend.token),
            Some(json!({"command": "id"})),
        )
        .await,
        &contact_id,
    );

    // Owner edit
    let patched = app.patch(&base, Some(&owner.token), json!({
        "display_name": "Mochi II", "persona": "新的角色设定", "group_reply_mode": "all", "tagline": "", "greeting": ""
    })).await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.body);
    assert_eq!(patched.body["user"]["display_name"], "Mochi II");
    assert_eq!(patched.body["persona"], "新的角色设定");
    assert_eq!(patched.body["group_reply_mode"], "all");
    assert_eq!(patched.body["tagline"], "");
    let bad_persona = app
        .patch(&base, Some(&owner.token), json!({"persona": ""}))
        .await;
    assert_error(
        &bad_persona,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Sandbox status (P1: not_created; orchestration returns 503 sandbox_unavailable)
    let status = app
        .get(&format!("{base}/sandbox"), Some(&owner.token))
        .await;
    assert_eq!(status.status, StatusCode::OK, "{}", status.body);
    assert_eq!(status.body["status"], "not_created");
    assert_eq!(
        status.body["container_name"],
        format!("zakchat-vc-{contact_id}")
    );
    assert_eq!(status.body["idle_timeout_seconds"], 900);
    for action in ["start", "stop", "restart"] {
        let res = app
            .post(
                &format!("{base}/sandbox/{action}"),
                Some(&owner.token),
                None,
            )
            .await;
        assert_error(&res, StatusCode::SERVICE_UNAVAILABLE, "sandbox_unavailable");
    }
    let exec = app
        .post(
            &format!("{base}/sandbox/exec"),
            Some(&owner.token),
            Some(json!({"command": "ls"})),
        )
        .await;
    assert_error(
        &exec,
        StatusCode::SERVICE_UNAVAILABLE,
        "sandbox_unavailable",
    );
    let _ = stranger;
}

#[tokio::test]
async fn policies_inheritance_and_trigger_decisions() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let stranger = user(&app, "stranger_01", "Stranger").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    assert_eq!(
        add_virtual_friend(&app, &owner, &friend, &contact_id)
            .await
            .status,
        StatusCode::OK
    );
    let (conv_id, _) = start_direct(&app, &friend, &contact_id).await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    let initial = app
        .get(&format!("{base}/policies"), Some(&owner.token))
        .await;
    assert_eq!(initial.status, StatusCode::OK, "{}", initial.body);
    assert_eq!(initial.body["contact_id"], contact_id);
    assert_eq!(
        initial.body["default"],
        json!({"auto_reply": true, "allow_tools": true, "auto_accept_friends": false, "auto_distill": false})
    );
    assert!(initial.body["overrides"].as_array().unwrap().is_empty());

    // Policy validation
    let non_friend = app
        .put(
            &format!("{base}/policies/friends/{}", stranger.id),
            Some(&owner.token),
            json!({"auto_reply": false}),
        )
        .await;
    assert_error(
        &non_friend,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let self_target = app
        .put(
            &format!("{base}/policies/friends/{contact_id}"),
            Some(&owner.token),
            json!({"auto_reply": false}),
        )
        .await;
    assert_error(
        &self_target,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let ghost = app
        .put(
            &format!("{base}/policies/friends/{}", Uuid::new_v4()),
            Some(&owner.token),
            json!({"auto_reply": false}),
        )
        .await;
    assert_error(&ghost, StatusCode::NOT_FOUND, "not_found");
    let missing_override = app
        .delete(
            &format!("{base}/policies/friends/{}", friend.id),
            Some(&owner.token),
        )
        .await;
    assert_error(&missing_override, StatusCode::NOT_FOUND, "not_found");

    // Default policy off
    let set_default = app
        .put(
            &format!("{base}/policies/default"),
            Some(&owner.token),
            json!({"auto_reply": false, "allow_tools": false}),
        )
        .await;
    assert_eq!(set_default.status, StatusCode::OK, "{}", set_default.body);
    assert_eq!(
        set_default.body["default"],
        json!({"auto_reply": false, "allow_tools": false, "auto_accept_friends": false, "auto_distill": false})
    );

    // Per-friend override: only auto_reply overridden (true); allow_tools inherits false.
    let override_res = app
        .put(
            &format!("{base}/policies/friends/{}", friend.id),
            Some(&owner.token),
            json!({"auto_reply": true, "allow_tools": null}),
        )
        .await;
    assert_eq!(override_res.status, StatusCode::OK, "{}", override_res.body);
    let overrides = override_res.body["overrides"].as_array().unwrap();
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0]["friend"]["id"], friend.id);
    assert_eq!(overrides[0]["auto_reply"], true);
    assert_eq!(overrides[0]["allow_tools"], Value::Null);
    assert_eq!(overrides[0]["effective_auto_reply"], true);
    assert_eq!(overrides[0]["effective_allow_tools"], false);

    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let msg1 = send_text(&app, &friend.token, &conv_id, "hi mochi").await;
    assert_eq!(msg1.status, StatusCode::CREATED, "{}", msg1.body);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    let t1 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(msg1.id()).unwrap())
        .unwrap();
    assert_eq!(t1.status, crate::models_triggers::QUEUED);
    assert_eq!(t1.sender_id, Uuid::parse_str(&friend.id).unwrap());
    assert_eq!(t1.conversation_id, Uuid::parse_str(&conv_id).unwrap());

    // Override with both null inherits default (auto_reply=false) -> skipped auto_reply_off (message still persisted)
    let inherit = app
        .put(
            &format!("{base}/policies/friends/{}", friend.id),
            Some(&owner.token),
            json!({"auto_reply": null, "allow_tools": null}),
        )
        .await;
    assert_eq!(inherit.status, StatusCode::OK);
    assert_eq!(inherit.body["overrides"][0]["effective_auto_reply"], false);
    let msg2 = send_text(&app, &friend.token, &conv_id, "anyone?").await;
    assert_eq!(msg2.status, StatusCode::CREATED);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    let t2 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(msg2.id()).unwrap())
        .unwrap();
    assert_eq!(t2.skip_reason.as_deref(), Some("auto_reply_off"));

    // Remove override, enable default again
    let removed = app
        .delete(
            &format!("{base}/policies/friends/{}", friend.id),
            Some(&owner.token),
        )
        .await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.body);
    assert!(removed.body["overrides"].as_array().unwrap().is_empty());
    app.put(
        &format!("{base}/policies/default"),
        Some(&owner.token),
        json!({"auto_reply": true, "allow_tools": false}),
    )
    .await;
    let msg3 = send_text(&app, &friend.token, &conv_id, "hello again").await;
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    let t3 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(msg3.id()).unwrap())
        .unwrap();
    assert_eq!(t3.status, VcTriggerStatus::Queued);
}

mod models_triggers {
    use zakchat_server::models::virtual_contact::VcTriggerStatus;
    pub const QUEUED: VcTriggerStatus = VcTriggerStatus::Queued;
}

#[tokio::test]
async fn impersonation_memories_and_distillation() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;

    // Group where owner, friend and the virtual contact are all members -> owner may impersonate.
    let group = app
        .post(
            "/api/v1/groups",
            Some(&owner.token),
            Some(json!({"name": "Salon", "member_ids": [friend.id, contact_id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let group_conv = group.body["conversation_id"].as_str().unwrap().to_string();
    // Direct conversation between owner and virtual contact (owner is a member).
    let (owner_conv, _) = start_direct(&app, &owner, &contact_id).await;
    // Direct conversation between friend and virtual contact (owner is NOT a member).
    let (friend_conv, _) = start_direct(&app, &friend, &contact_id).await;

    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let client_id = Uuid::new_v4().to_string();
    let imp_body = json!({"client_msg_id": client_id, "conversation_id": group_conv, "content_type": "text", "content": "I love jasmine tea"});
    let imp = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(imp_body.clone()),
        )
        .await;
    assert_eq!(imp.status, StatusCode::CREATED, "{}", imp.body);
    assert_eq!(imp.body["sender_id"], contact_id);
    assert_eq!(imp.body["source"], "impersonation");
    assert_eq!(imp.body["actor_id"], owner.id);
    assert_eq!(imp.body["sender"]["is_virtual"], true);
    assert_eq!(imp.body["group_id"], group.body["id"]);
    assert_eq!(imp.body["meta"]["impersonated_by"], owner.id);
    // Idempotent retry returns 200 and the same message.
    let imp_again = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(imp_body),
        )
        .await;
    assert_eq!(imp_again.status, StatusCode::OK, "{}", imp_again.body);
    assert_eq!(imp_again.body["id"], imp.body["id"]);

    // Friend sees it as a normal message from the virtual contact.
    let history = app
        .get(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.arr("items").len(), 2);
    assert_eq!(history.body["items"][0]["source"], "impersonation");
    assert_eq!(history.body["items"][0]["sender_id"], contact_id);

    // Virtual contact not in the conversation -> rejected; non-owner -> 403 not_virtual_owner.
    // (0.1.2: owner may impersonate in any conversation the virtual contact belongs to,
    // including friend<->virtual direct chats — covered by virtual_contact_pov_flow.rs.)
    let outsider = user(&app, "outsider_01", "Outsider").await;
    let other_group = app
        .post(
            "/api/v1/groups",
            Some(&owner.token),
            Some(json!({"name": "NoMochi", "member_ids": [outsider.id]})),
        )
        .await;
    assert_eq!(
        other_group.status,
        StatusCode::CREATED,
        "{}",
        other_group.body
    );
    let other_group_conv = other_group.body["conversation_id"]
        .as_str()
        .unwrap()
        .to_string();
    let not_member = app.post(&format!("{base}/impersonate"), Some(&owner.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": other_group_conv, "content_type": "text", "content": "sneaky"
    }))).await;
    assert_error(&not_member, StatusCode::FORBIDDEN, "not_in_conversation");
    assert_not_virtual_owner(&app.post(&format!("{base}/impersonate"), Some(&friend.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": group_conv, "content_type": "text", "content": "me?"
    }))).await, &contact_id);

    // Second impersonation text in owner's direct conversation with the virtual contact.
    let imp2 = app.post(&format!("{base}/impersonate"), Some(&owner.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": owner_conv, "content_type": "text", "content": "hello from the owner chat"
    }))).await;
    assert_eq!(imp2.status, StatusCode::CREATED, "{}", imp2.body);

    // Image + file impersonation using owner's attachments in the group.
    let img = upload_ready(&app, &owner.token, "chat_image", "mochi.png", "image/png").await;
    let imp_img = app.post(&format!("{base}/impersonate"), Some(&owner.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": group_conv, "content_type": "image", "content": "my snack", "attachment_ids": [img]
    }))).await;
    assert_eq!(imp_img.status, StatusCode::CREATED, "{}", imp_img.body);
    assert_eq!(imp_img.body["source"], "impersonation");
    assert_eq!(imp_img.body["attachments"][0]["id"], img);
    let file = upload_ready(&app, &owner.token, "chat_file", "note.txt", "text/plain").await;
    let imp_file = app.post(&format!("{base}/impersonate"), Some(&owner.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": group_conv, "content_type": "file", "attachment_ids": [file]
    }))).await;
    assert_eq!(imp_file.status, StatusCode::CREATED, "{}", imp_file.body);
    let unsupported = app.post(&format!("{base}/impersonate"), Some(&owner.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": group_conv, "content_type": "system", "content": "x"
    }))).await;
    assert_error(
        &unsupported,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let empty_text = app.post(&format!("{base}/impersonate"), Some(&owner.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": group_conv, "content_type": "text", "content": "  "
    }))).await;
    assert_error(
        &empty_text,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Impersonation must never enqueue a virtual trigger.
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(Uuid::parse_str(&contact_id).unwrap(), 50)
        .await
        .unwrap();
    assert!(
        triggers.is_empty(),
        "impersonation must not trigger AI replies"
    );

    // A real friend message is not part of distillation input.
    let friend_msg = send_text(
        &app,
        &friend.token,
        &friend_conv,
        "what is your favourite tea?",
    )
    .await;
    assert_eq!(friend_msg.status, StatusCode::CREATED);

    // Memories: impersonation text messages are auto-recorded with
    // source=impersonation (global per contact, deduplicated; image captions
    // are not text samples). Manual add / duplicate conflict / filters below.
    let seeded = app
        .get(&format!("{base}/memories"), Some(&owner.token))
        .await;
    assert_eq!(seeded.status, StatusCode::OK);
    let imp_mems: Vec<&Value> = seeded
        .arr("items")
        .iter()
        .filter(|m| m["source"] == "impersonation")
        .collect();
    assert_eq!(imp_mems.len(), 2, "{}", seeded.body);
    assert!(imp_mems
        .iter()
        .any(|m| m["content"] == "I love jasmine tea"));
    assert!(imp_mems
        .iter()
        .any(|m| m["content"] == "hello from the owner chat"));
    assert!(seeded
        .arr("items")
        .iter()
        .all(|m| m["content"] != "my snack"));
    assert!(seeded.arr("items").iter().all(|m| m["source"] != "ai"));
    let manual = app
        .post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "Born in spring", "importance": 5})),
        )
        .await;
    assert_eq!(manual.status, StatusCode::CREATED, "{}", manual.body);
    assert_eq!(manual.body["source"], "manual");
    assert_eq!(manual.body["importance"], 5);
    assert_eq!(manual.body["contact_id"], contact_id);
    assert_eq!(manual.body["created_by"], owner.id);
    let dup = app
        .post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "  born IN spring  "})),
        )
        .await;
    assert_error(&dup, StatusCode::CONFLICT, "conflict");
    let bad_importance = app
        .post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "x", "importance": 6})),
        )
        .await;
    assert_error(
        &bad_importance,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let empty_content = app
        .post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "   "})),
        )
        .await;
    assert_error(
        &empty_content,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let filtered = app
        .get(
            &format!("{base}/memories?source=manual&q=spring"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(filtered.arr("items").len(), 1);
    assert!(app
        .get(&format!("{base}/memories?source=ai"), Some(&owner.token))
        .await
        .arr("items")
        .is_empty());

    // Distillation needs >= 3 impersonation text samples (we have 2).
    let too_few = app
        .post(
            &format!("{base}/persona/distillations"),
            Some(&owner.token),
            Some(json!({"mode": "preview"})),
        )
        .await;
    assert_error(
        &too_few,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(
        too_few.body["error"]["details"]["reason"],
        "insufficient_impersonation_samples"
    );
    assert_eq!(too_few.body["error"]["details"]["sample_count"], 2);

    let imp3 = app.post(&format!("{base}/impersonate"), Some(&owner.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "conversation_id": group_conv, "content_type": "text", "content": "speaks quietly and warmly"
    }))).await;
    assert_eq!(imp3.status, StatusCode::CREATED);

    // BYOK config + mock LLM returning the 7-dimension persona JSON.
    let mock = MockLlm::start(vec![mock_persona_response(
        "I love jasmine tea；hello from the owner chat；speaks quietly and warmly",
    )])
    .await;
    let cfg = configure_byok(
        &app,
        &owner.token,
        &mock.base_url,
        "openai",
        "mock-model",
        "sk-owner-distill-key",
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK, "{}", cfg.body);

    let distill = app
        .post(
            &format!("{base}/persona/distillations"),
            Some(&owner.token),
            Some(json!({"mode": "preview"})),
        )
        .await;
    assert_eq!(distill.status, StatusCode::ACCEPTED, "{}", distill.body);
    assert_eq!(distill.body["status"], "pending");
    assert_eq!(distill.body["mode"], "preview");
    assert_eq!(distill.body["message_count"], 3);
    let distill_id = distill.id().to_string();

    // Async P2: the distillation worker claims the pending row and completes it.
    let distill_worker = DistillationWorker::new(app.state.clone());
    assert_eq!(distill_worker.run_once().await.unwrap(), 1);
    let distill = app
        .get(
            &format!("{base}/persona/distillations/{distill_id}"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(distill.status, StatusCode::OK, "{}", distill.body);
    assert_eq!(distill.body["status"], "succeeded", "{}", distill.body);
    assert_eq!(distill.body["message_count"], 3);
    let persona_text = distill.body["result_persona"]
        .as_str()
        .expect("result persona")
        .to_string();
    assert!(persona_text.contains("I love jasmine tea"));
    assert!(persona_text.contains("hello from the owner chat"));
    assert!(persona_text.contains("speaks quietly and warmly"));
    assert!(!persona_text.contains("what is your favourite tea?"));
    assert!(
        !persona_text.contains("my snack"),
        "image captions are not text distillation samples"
    );
    assert!(distill.body["applied_at"].is_null());

    let list = app
        .get(&format!("{base}/persona/distillations"), Some(&owner.token))
        .await;
    assert_eq!(list.arr("items").len(), 1);
    let one = app
        .get(
            &format!("{base}/persona/distillations/{distill_id}"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(one.body["id"], distill_id);

    // Apply writes distilled_persona
    let applied = app
        .post(
            &format!("{base}/persona/distillations/{distill_id}/apply"),
            Some(&owner.token),
            Some(json!({"mode": "replace"})),
        )
        .await;
    assert_eq!(applied.status, StatusCode::OK, "{}", applied.body);
    assert_eq!(applied.body["distilled_persona"], persona_text);
    let one_after = app
        .get(
            &format!("{base}/persona/distillations/{distill_id}"),
            Some(&owner.token),
        )
        .await;
    assert!(one_after.body["applied_at"].is_string());
    let bad_mode = app
        .post(
            &format!("{base}/persona/distillations/{distill_id}/apply"),
            Some(&owner.token),
            Some(json!({"mode": "merge"})),
        )
        .await;
    assert_error(
        &bad_mode,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let ghost_apply = app
        .post(
            &format!("{base}/persona/distillations/00000000-0000-0000-0000-000000000099/apply"),
            Some(&owner.token),
            Some(json!({"mode": "replace"})),
        )
        .await;
    assert_error(&ghost_apply, StatusCode::NOT_FOUND, "not_found");

    // Clear memories by source then all; single delete
    let cleared_manual = app
        .delete(
            &format!("{base}/memories?source=manual"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(
        cleared_manual.status,
        StatusCode::OK,
        "{}",
        cleared_manual.body
    );
    assert_eq!(cleared_manual.body["deleted_count"], 1);
    assert_eq!(cleared_manual.body["source"], "manual");
    // Manual cleared; impersonation memories remain and are all source=impersonation.
    let after_manual = app
        .get(&format!("{base}/memories"), Some(&owner.token))
        .await;
    assert_eq!(after_manual.arr("items").len(), 3, "{}", after_manual.body);
    assert!(after_manual
        .arr("items")
        .iter()
        .all(|m| m["source"] == "impersonation"));
    let cleared_imp = app
        .delete(
            &format!("{base}/memories?source=impersonation"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(cleared_imp.status, StatusCode::OK, "{}", cleared_imp.body);
    assert_eq!(cleared_imp.body["deleted_count"], 3);
    assert!(app
        .get(&format!("{base}/memories"), Some(&owner.token))
        .await
        .arr("items")
        .is_empty());
    let m1 = app
        .post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "one"})),
        )
        .await;
    let m2 = app
        .post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "two"})),
        )
        .await;
    let del_one = app
        .delete(&format!("{base}/memories/{}", m1.id()), Some(&owner.token))
        .await;
    assert_eq!(del_one.status, StatusCode::NO_CONTENT);
    let del_again = app
        .delete(&format!("{base}/memories/{}", m1.id()), Some(&owner.token))
        .await;
    assert_error(&del_again, StatusCode::NOT_FOUND, "not_found");
    let cleared_all = app
        .delete(&format!("{base}/memories"), Some(&owner.token))
        .await;
    assert_eq!(cleared_all.body["deleted_count"], 1);
    assert!(cleared_all.body["source"].is_null());
    let _ = m2;
}

#[derive(Clone)]
enum EngineMode {
    Reply(String),
    NoReply(String),
    Fail(String),
}

struct ScriptedEngine {
    mode: AsyncMutex<EngineMode>,
    calls: std::sync::Mutex<Vec<ReplyContext>>,
}

impl ScriptedEngine {
    fn new(mode: EngineMode) -> Arc<Self> {
        Arc::new(Self {
            mode: AsyncMutex::new(mode),
            calls: std::sync::Mutex::new(Vec::new()),
        })
    }
    async fn set_mode(&self, mode: EngineMode) {
        *self.mode.lock().await = mode;
    }
    fn calls(&self) -> Vec<ReplyContext> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl ReplyEngine for ScriptedEngine {
    async fn generate_reply(
        &self,
        context: ReplyContext,
    ) -> Result<ReplyGeneration, ReplyEngineError> {
        // Never retain the progress sender: it would keep the worker's
        // progress-drain channel open after the engine returns.
        let mut stored = context.clone();
        stored.progress = None;
        self.calls.lock().unwrap().push(stored);
        match self.mode.lock().await.clone() {
            EngineMode::Reply(text) => Ok(ReplyGeneration::Reply {
                content: text,
                attachments: vec![],
            }),
            EngineMode::NoReply(reason) => Ok(ReplyGeneration::NoReply { reason }),
            EngineMode::Fail(msg) => Err(ReplyEngineError(msg)),
        }
    }
}

#[tokio::test]
async fn reply_worker_runs_events_tools_and_sandbox_logs() {
    let engine = ScriptedEngine::new(EngineMode::Reply("Hello! Nice to meet you.".into()));
    let app = test_app_with_engine(engine.clone()).await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let (conv_id, _) = start_direct(&app, &friend, &contact_id).await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();

    // default policy: auto_reply=true, allow_tools=true; add one memory
    app.post(
        &format!("{base}/memories"),
        Some(&owner.token),
        Some(json!({"content": "Likes jasmine tea"})),
    )
    .await;

    let trigger = send_text(&app, &friend.token, &conv_id, "hi mochi").await;
    assert_eq!(trigger.status, StatusCode::CREATED, "{}", trigger.body);
    let worker = ReplyWorker::with_tuning(app.state.clone(), "test-worker", 10, 3, 60);
    assert_eq!(worker.run_once().await.unwrap(), 1);

    // AI message persisted in the same conversation stream
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    let items = history.arr("items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["source"], "ai");
    assert_eq!(items[0]["sender_id"], contact_id);
    assert_eq!(items[0]["content"], "Hello! Nice to meet you.");
    assert_eq!(items[0]["content_type"], "text");
    assert!(items[0]["actor_id"].is_null());
    let reply_id = items[0]["id"].as_str().unwrap().to_string();
    assert_eq!(items[1]["id"], trigger.id());

    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    let t = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(trigger.id()).unwrap())
        .unwrap();
    assert_eq!(t.status, VcTriggerStatus::Succeeded);
    let run_id = t.run_id.expect("trigger linked to run");
    let runs = app.get(&format!("{base}/runs"), Some(&owner.token)).await;
    assert_eq!(runs.status, StatusCode::OK, "{}", runs.body);
    assert_eq!(runs.arr("items").len(), 1);
    let run = &runs.body["items"][0];
    assert_eq!(run["id"], run_id.to_string());
    assert_eq!(run["status"], "succeeded");
    assert_eq!(run["output_message_id"], reply_id);
    assert_eq!(run["trigger_message_ids"], json!([trigger.id()]));
    assert_eq!(run["allow_tools_snapshot"], true);
    assert_eq!(run["auto_reply_snapshot"], true);
    // AI reply uses client_msg_id = run_id (idempotent)
    assert_eq!(items[0]["client_msg_id"], run_id.to_string());
    assert_eq!(items[0]["meta"]["run_id"], run_id.to_string());

    let filtered_runs = app
        .get(&format!("{base}/runs?status=failed"), Some(&owner.token))
        .await;
    assert!(filtered_runs.arr("items").is_empty());
    let run_detail = app
        .get(&format!("{base}/runs/{run_id}"), Some(&owner.token))
        .await;
    assert_eq!(run_detail.status, StatusCode::OK);
    assert_eq!(run_detail.body["id"], run_id.to_string());
    let events = app
        .get(&format!("{base}/runs/{run_id}/events"), Some(&owner.token))
        .await;
    assert_eq!(events.status, StatusCode::OK, "{}", events.body);
    let kinds: Vec<&str> = events
        .arr("items")
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert!(
        kinds.contains(&"status") && kinds.contains(&"final"),
        "events: {}",
        events.body
    );
    let final_only = app
        .get(
            &format!("{base}/runs/{run_id}/events?kinds=final"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(final_only.arr("items").len(), 1);
    assert_eq!(
        final_only.body["items"][0]["payload"]["text"],
        "Hello! Nice to meet you."
    );
    let bad_kinds = app
        .get(
            &format!("{base}/runs/{run_id}/events?kinds=bogus"),
            Some(&owner.token),
        )
        .await;
    assert_error(
        &bad_kinds,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let ghost_run = app
        .get(
            &format!("{base}/runs/00000000-0000-0000-0000-000000000099"),
            Some(&owner.token),
        )
        .await;
    assert_error(&ghost_run, StatusCode::NOT_FOUND, "not_found");

    // Context assertions: persona, memory, tools enabled
    let calls = engine.calls();
    assert_eq!(calls.len(), 1);
    let ctx = &calls[0];
    assert_eq!(ctx.persona, "你是一个冷静、好奇的虚拟伙伴。");
    assert_eq!(ctx.virtual_contact_id, contact_uuid);
    assert_eq!(ctx.requester_id, Uuid::parse_str(&friend.id).unwrap());
    assert_eq!(ctx.owner_id, Uuid::parse_str(&owner.id).unwrap());
    assert!(ctx.policy.auto_reply && ctx.policy.allow_tools);
    assert!(!ctx.tools.is_empty());
    assert!(ctx
        .memories
        .iter()
        .any(|m| m.content == "Likes jasmine tea"));
    assert_eq!(
        ctx.trigger_message.id,
        Uuid::parse_str(trigger.id()).unwrap()
    );
    assert_eq!(
        ctx.recent_messages.last().unwrap().content.as_deref(),
        Some("hi mochi")
    );

    // Disable tools + NoReply -> skipped, no new message, tools empty
    app.put(
        &format!("{base}/policies/default"),
        Some(&owner.token),
        json!({"auto_reply": true, "allow_tools": false}),
    )
    .await;
    engine
        .set_mode(EngineMode::NoReply("nothing to say".into()))
        .await;
    let trigger2 = send_text(&app, &friend.token, &conv_id, "tell me a joke").await;
    assert_eq!(trigger2.status, StatusCode::CREATED);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let latest = engine.calls().last().unwrap().clone();
    assert!(!latest.policy.allow_tools);
    // P2 contract: allow_tools=false registers only baseline conversation/memory
    // tools (`memory_search`, `reply`); capability tools are never advertised.
    let latest_tool_names: Vec<&str> = latest.tools.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(latest_tool_names, vec!["memory_search", "reply"]);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    let t2 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(trigger2.id()).unwrap())
        .unwrap();
    assert_eq!(t2.status, VcTriggerStatus::Skipped);
    assert_eq!(t2.skip_reason.as_deref(), Some("nothing to say"));
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(
        history.arr("items").len(),
        3,
        "trigger1 + ai reply + trigger2"
    );

    // Engine failure -> requeued until max_attempts, then failed, no partial message
    engine
        .set_mode(EngineMode::Fail("llm timeout".into()))
        .await;
    let trigger3 = send_text(&app, &friend.token, &conv_id, "are you there?").await;
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    let t3 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(trigger3.id()).unwrap())
        .unwrap();
    assert_eq!(t3.status, VcTriggerStatus::Queued);
    assert_eq!(t3.error_code.as_deref(), Some("llm_timeout"));
    // P2 backoff: requeued triggers become claimable only at `available_at`.
    assert_eq!(worker.run_once().await.unwrap(), 0);
    let t1 = Utc::now();
    assert_eq!(
        worker
            .run_once_at(t1 + Duration::milliseconds(200))
            .await
            .unwrap(),
        1
    );
    let t2 = Utc::now();
    assert_eq!(
        worker.run_once_at(t2 + Duration::seconds(1)).await.unwrap(),
        1
    );
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    let t3 = triggers
        .iter()
        .find(|t| t.trigger_message_id == Uuid::parse_str(trigger3.id()).unwrap())
        .unwrap();
    assert_eq!(t3.status, VcTriggerStatus::Failed);
    assert_eq!(t3.attempt, 3);
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(
        history.arr("items").len(),
        4,
        "failed run must not write a message"
    );

    // Sandbox logs (seeded via repository; exec orchestration is P2)
    let now = Utc::now();
    let session = SandboxSession {
        id: Uuid::new_v4(),
        contact_id: contact_uuid,
        container_id: Some("cid".into()),
        container_name: format!("zakchat-vc-{contact_id}"),
        image: "zakchat/sandbox-pi:dev".into(),
        status: SandboxSessionStatus::Running,
        stop_reason: None,
        started_at: now,
        last_active_at: now,
        stopped_at: None,
        created_at: now,
        updated_at: now,
    };
    app.state
        .repos
        .virtual_contacts
        .create_sandbox_session(session.clone())
        .await
        .unwrap();
    for (stream, content) in [
        (SandboxLogStream::Stdout, "hello stdout"),
        (SandboxLogStream::Pi, "pi start"),
        (SandboxLogStream::Exec, "ls -la"),
    ] {
        app.state
            .repos
            .virtual_contacts
            .append_sandbox_log(NewSandboxLog {
                contact_id: contact_uuid,
                session_id: Some(session.id),
                run_id: None,
                stream,
                content: content.into(),
                exit_code: None,
                exec_id: None,
                created_at: now,
            })
            .await
            .unwrap();
    }
    let status = app
        .get(&format!("{base}/sandbox"), Some(&owner.token))
        .await;
    assert_eq!(status.body["status"], "running");
    assert_eq!(status.body["session_id"], session.id.to_string());
    let logs = app
        .get(&format!("{base}/sandbox/logs"), Some(&owner.token))
        .await;
    assert_eq!(logs.status, StatusCode::OK, "{}", logs.body);
    assert_eq!(logs.arr("items").len(), 3);
    let stdout_only = app
        .get(
            &format!("{base}/sandbox/logs?stream=stdout"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(stdout_only.arr("items").len(), 1);
    assert_eq!(stdout_only.body["items"][0]["content"], "hello stdout");
    let after = app
        .get(
            &format!(
                "{base}/sandbox/logs?after_id={}",
                stdout_only.body["items"][0]["id"].as_i64().unwrap()
            ),
            Some(&owner.token),
        )
        .await;
    assert_eq!(after.arr("items").len(), 2);
    let _ = Duration::seconds(1);
}

#[tokio::test]
async fn deleting_virtual_contact_tombstone_and_readonly_controls() {
    let app = test_app().await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let (conv_id, _) = start_direct(&app, &friend, &contact_id).await;
    assert_eq!(
        send_text(&app, &friend.token, &conv_id, "goodbye mochi")
            .await
            .status,
        StatusCode::CREATED
    );
    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    let deleted = app.delete(&base, Some(&owner.token)).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    let delete_again = app.delete(&base, Some(&owner.token)).await;
    assert_error(
        &delete_again,
        StatusCode::CONFLICT,
        "virtual_contact_deleted",
    );

    // Tombstone visible to everyone with deleted_at set; owner-only fields only for owner.
    let friend_view = app.get(&base, Some(&friend.token)).await;
    assert_eq!(friend_view.status, StatusCode::OK);
    assert!(friend_view.body["user"]["deleted_at"].is_string());
    assert_eq!(friend_view.body["is_owner"], false);
    let owner_view = app.get(&base, Some(&owner.token)).await;
    assert_eq!(owner_view.status, StatusCode::OK);
    assert_eq!(owner_view.body["is_owner"], true);
    let profile = app
        .get(&format!("/api/v1/users/{contact_id}"), Some(&friend.token))
        .await;
    assert!(profile.body["deleted_at"].is_string());

    // Control-plane writes return 409 virtual_contact_deleted for owner.
    assert_error(
        &app.patch(&base, Some(&owner.token), json!({"display_name": "X"}))
            .await,
        StatusCode::CONFLICT,
        "virtual_contact_deleted",
    );
    assert_error(
        &app.put(
            &format!("{base}/policies/default"),
            Some(&owner.token),
            json!({"auto_reply": true, "allow_tools": true}),
        )
        .await,
        StatusCode::CONFLICT,
        "virtual_contact_deleted",
    );
    assert_error(
        &app.post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "x"})),
        )
        .await,
        StatusCode::CONFLICT,
        "virtual_contact_deleted",
    );
    assert_error(
        &app.delete(&format!("{base}/memories"), Some(&owner.token))
            .await,
        StatusCode::CONFLICT,
        "virtual_contact_deleted",
    );
    assert_error(
        &app.post(
            &format!("{base}/persona/distillations"),
            Some(&owner.token),
            Some(json!({})),
        )
        .await,
        StatusCode::CONFLICT,
        "virtual_contact_deleted",
    );
    assert_error(
        &app.post(
            &format!("{base}/sandbox/exec"),
            Some(&owner.token),
            Some(json!({"command": "ls"})),
        )
        .await,
        StatusCode::CONFLICT,
        "virtual_contact_deleted",
    );
    // Reads stay available to owner (30-day read-only window).
    assert_eq!(
        app.get(&format!("{base}/policies"), Some(&owner.token))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        app.get(&format!("{base}/memories"), Some(&owner.token))
            .await
            .status,
        StatusCode::OK
    );
    assert_eq!(
        app.get(&format!("{base}/runs"), Some(&owner.token))
            .await
            .status,
        StatusCode::OK
    );

    // Lists: default excludes tombstone; include_deleted includes it.
    assert!(app
        .get("/api/v1/virtual-contacts/mine", Some(&owner.token))
        .await
        .arr("items")
        .is_empty());
    let with_deleted = app
        .get(
            "/api/v1/virtual-contacts/mine?include_deleted=true",
            Some(&owner.token),
        )
        .await;
    assert_eq!(with_deleted.arr("items").len(), 1);
    assert!(with_deleted.body["items"][0]["user"]["deleted_at"].is_string());

    // Existing conversation history remains readable, sending is blocked with 409.
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK);
    assert_eq!(history.arr("items").len(), 1);
    let blocked = send_text(&app, &friend.token, &conv_id, "hello?").await;
    assert_error(&blocked, StatusCode::CONFLICT, "virtual_contact_deleted");
    let conv_view = app
        .get(
            &format!("/api/v1/conversations/{conv_id}"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(conv_view.body["can_send"], false);
    assert!(conv_view.body["peer"]["deleted_at"].is_string());
}
