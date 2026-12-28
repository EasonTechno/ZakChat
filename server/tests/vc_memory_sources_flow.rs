mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};
use uuid::Uuid;
use zakchat_server::config::Config;
use zakchat_server::workers::{DistillationWorker, ReplyWorker};

async fn impersonate_text(
    app: &TestApp,
    owner: &TestUser,
    contact_id: &str,
    conv_id: &str,
    content: &str,
) -> TestResponse {
    app.post(
        &format!("/api/v1/virtual-contacts/{contact_id}/impersonate"),
        Some(&owner.token),
        Some(json!({
            "client_msg_id": Uuid::new_v4().to_string(),
            "conversation_id": conv_id,
            "content_type": "text",
            "content": content
        })),
    )
    .await
}

#[tokio::test]
async fn impersonation_memories_global_deduped_rule_based_and_owner_only() {
    // No BYOK key configured: rule-based extraction must still persist memories.
    let app = test_app().await;
    let owner = user(&app, "mem_owner_01", "Owner").await;
    let friend = user(&app, "mem_friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;

    // Group conversation where owner, friend and the virtual contact are members.
    let group = app
        .post(
            "/api/v1/groups",
            Some(&owner.token),
            Some(json!({"name": "Salon", "member_ids": [friend.id, contact_id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let group_id = group.body["id"].as_str().unwrap().to_string();
    let group_conv = group.body["conversation_id"].as_str().unwrap().to_string();
    // Direct conversation between owner and the virtual contact (no group_id).
    let (owner_conv, _) = start_direct(&app, &owner, &contact_id).await;

    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    // Same impersonation text twice in the group -> deduplicated to one memory.
    let first =
        impersonate_text(&app, &owner, &contact_id, &group_conv, "I love jasmine tea").await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    let dup = impersonate_text(
        &app,
        &owner,
        &contact_id,
        &group_conv,
        "  i LOVE jasmine tea  ",
    )
    .await;
    assert_eq!(dup.status, StatusCode::CREATED, "{}", dup.body);

    // Impersonation in the direct conversation -> same global memory namespace.
    let second = impersonate_text(
        &app,
        &owner,
        &contact_id,
        &owner_conv,
        "quiet mornings are best for writing",
    )
    .await;
    assert_eq!(second.status, StatusCode::CREATED, "{}", second.body);

    // Image caption is not recorded as a text memory.
    let img_att = upload_ready(&app, &owner.token, "chat_image", "snack.png", "image/png").await;
    let image_msg = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": group_conv,
                "content_type": "image",
                "content": "image caption",
                "attachment_ids": [img_att]
            })),
        )
        .await;
    assert_eq!(image_msg.status, StatusCode::CREATED, "{}", image_msg.body);

    let memories = app
        .get(
            &format!("{base}/memories?source=impersonation"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(memories.status, StatusCode::OK, "{}", memories.body);
    let items = memories.arr("items");
    assert_eq!(items.len(), 2, "{}", memories.body);
    let tea = items
        .iter()
        .find(|m| m["content"] == "I love jasmine tea")
        .expect("deduped impersonation memory");
    assert_eq!(tea["source"], "impersonation");
    assert_eq!(tea["contact_id"], contact_id);
    assert_eq!(tea["source_group_id"], group_id);
    let quiet = items
        .iter()
        .find(|m| m["content"] == "quiet mornings are best for writing")
        .expect("direct-conversation impersonation memory");
    assert_eq!(quiet["source"], "impersonation");
    assert_eq!(quiet["contact_id"], contact_id);
    assert!(quiet["source_group_id"].is_null());
    assert!(items
        .iter()
        .all(|m| m["content"] != "image caption" && m["source"] != "ai"));

    // Global list (no source filter) contains both; no AI/manual rows yet.
    let all = app
        .get(&format!("{base}/memories"), Some(&owner.token))
        .await;
    assert_eq!(all.arr("items").len(), 2, "{}", all.body);

    // Permissions: only the creator (owner) can read/write/clear memories.
    assert_error(
        &app.get(&format!("{base}/memories"), Some(&friend.token))
            .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );
    assert_error(
        &app.delete(&format!("{base}/memories"), Some(&friend.token))
            .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );
    assert_error(
        &app.post(
            &format!("{base}/memories"),
            Some(&friend.token),
            Some(json!({"content": "forged"})),
        )
        .await,
        StatusCode::FORBIDDEN,
        "not_virtual_owner",
    );

    // Clearing impersonation-source memories removes them (and distillation then
    // has no samples to read).
    let cleared = app
        .delete(
            &format!("{base}/memories?source=impersonation"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
    assert_eq!(cleared.body["deleted_count"], 2);
    let after = app
        .get(&format!("{base}/memories"), Some(&owner.token))
        .await;
    assert!(after.arr("items").is_empty());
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
    assert_eq!(too_few.body["error"]["details"]["sample_count"], 0);
}

#[tokio::test]
async fn ai_reply_memory_is_source_ai_and_distillation_ignores_ai() {
    let reply_mock = MockLlm::start(vec![MockLlmResponse::openai_text("AI_REPLY_SECRET")]).await;
    let persona = mock_persona_json("安静简短，喜欢乌龙茶").to_string();
    let distill_mock = MockLlm::start(vec![MockLlmResponse::openai_text(&persona)]).await;
    let mut config = Config::for_tests();
    config.reply_debounce_ms = 0;
    let app = test_app_with_runtime(config).await;
    let owner = user(&app, "src_owner_01", "Owner").await;
    let friend = user(&app, "src_friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let (owner_conv, _) = start_direct(&app, &owner, &contact_id).await;
    let (friend_conv, _) = start_direct(&app, &friend, &contact_id).await;

    // 3 impersonation messages -> 3 impersonation memories (manual distillation input).
    for text in ["I love oolong tea", "short replies only", "lol yeah"] {
        let res = impersonate_text(&app, &owner, &contact_id, &owner_conv, text).await;
        assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    }
    // 1 manual memory (owner note; not a speech sample).
    let manual = app
        .post(
            &format!("{base}/memories"),
            Some(&owner.token),
            Some(json!({"content": "Owner note: likes quiet tea", "importance": 5})),
        )
        .await;
    assert_eq!(manual.status, StatusCode::CREATED, "{}", manual.body);
    assert_eq!(manual.body["source"], "manual");

    // AI reply via owner's BYOK key -> persisted message(source=ai) + memory(source=ai).
    let cfg_reply = configure_byok(
        &app,
        &owner.token,
        &reply_mock.base_url,
        "openai",
        "mock-model",
        "sk-src-owner-key-1234",
    )
    .await;
    assert_eq!(cfg_reply.status, StatusCode::OK, "{}", cfg_reply.body);
    let msg = send_text(&app, &friend.token, &friend_conv, "hello mochi").await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    let reply_worker = ReplyWorker::with_tuning(app.state.clone(), "src-reply-worker", 10, 1, 60);
    assert_eq!(reply_worker.run_once().await.unwrap(), 1);

    // Reply prompt injected creator memories with source labels and the AI caveat.
    let reply_reqs = reply_mock.requests();
    assert_eq!(reply_reqs.len(), 1);
    let reply_prompt = reply_reqs[0].all_text();
    assert!(reply_prompt.contains("[manual|"), "{}", reply_prompt);
    assert!(reply_prompt.contains("[impersonation|"), "{}", reply_prompt);
    assert!(
        reply_prompt.contains("不是创建者本人人格"),
        "source caveat missing: {}",
        reply_prompt
    );

    // Auto-recorded AI reply memory has source=ai.
    let ai_mem = app
        .get(&format!("{base}/memories?source=ai"), Some(&owner.token))
        .await;
    assert_eq!(ai_mem.status, StatusCode::OK, "{}", ai_mem.body);
    let ai_items: Vec<&Value> = ai_mem
        .arr("items")
        .iter()
        .filter(|m| m["source"] == "ai")
        .collect();
    assert_eq!(ai_items.len(), 1, "{}", ai_mem.body);
    assert_eq!(ai_items[0]["content"], "AI_REPLY_SECRET");

    // Distillation reads only impersonation memories: 3 samples, no AI content.
    let cfg_distill = configure_byok(
        &app,
        &owner.token,
        &distill_mock.base_url,
        "openai",
        "mock-model",
        "sk-src-owner-key-1234",
    )
    .await;
    assert_eq!(cfg_distill.status, StatusCode::OK, "{}", cfg_distill.body);
    let created = app
        .post(
            &format!("{base}/persona/distillations"),
            Some(&owner.token),
            Some(json!({"mode": "preview"})),
        )
        .await;
    assert_eq!(created.status, StatusCode::ACCEPTED, "{}", created.body);
    assert_eq!(created.body["message_count"], 3, "{}", created.body);
    let worker = DistillationWorker::new(app.state.clone());
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let reqs = distill_mock.requests();
    assert_eq!(reqs.len(), 1);
    let prompt = reqs[0].all_text();
    for expected in ["I love oolong tea", "short replies only", "lol yeah"] {
        assert!(prompt.contains(expected), "missing {expected}: {prompt}");
    }
    assert!(
        !prompt.contains("AI_REPLY_SECRET"),
        "AI memory leaked into distillation"
    );
    assert!(
        !prompt.contains("Owner note: likes quiet tea"),
        "manual note is not a speech sample"
    );

    // Memory list still exposes source for clients.
    let listed = app
        .get(&format!("{base}/memories"), Some(&owner.token))
        .await;
    let sources: Vec<&str> = listed
        .arr("items")
        .iter()
        .filter_map(|m| m["source"].as_str())
        .collect();
    assert!(sources.contains(&"impersonation"));
    assert!(sources.contains(&"manual"));
    assert!(sources.contains(&"ai"));
}
