mod common;

use std::sync::Arc;

use axum::http::StatusCode;
use common::*;
use serde_json::{json, Value};
use zakchat_server::config::Config;
use zakchat_server::services::reply::StubReplyEngine;

fn batch_cards(tag: &str) -> String {
    json!({
        "cards": [
            {
                "id": "Focus Card!",
                "layout": "hero",
                "accent": "accent",
                "height": 280,
                "blocks": [
                    {"type": "icon", "sf": "message.fill", "size": "lg", "tone": "accent"},
                    {"type": "text", "role": "title", "text": "回复未读消息"},
                    {"type": "text", "role": "body", "text": format!("{tag} 有 2 条未读消息，回一句就好")},
                    {"type": "timeline", "items": [
                        {"time": "19:00", "label": "回复朋友", "note": "先回最新的"},
                        {"time": "20:00", "label": "处理申请", "icon": "flag"}
                    ]},
                    {"type": "button", "label": "查看会话", "route": "open_chats"}
                ],
                // Legacy/hostile HTML fields must be ignored and never echoed.
                "html": "<script>window.parent.postMessage('x','*')</script>",
                "css": "body{color:red}",
                "height_unused": 999
            },
            {
                "id": "mood",
                "layout": "grid",
                "accent": "secondary",
                "blocks": [
                    {"type": "stat", "value": "2", "label": "今日动态", "icon": "heart"},
                    {"type": "progress", "value": 60, "label": "心情进度"},
                    {"type": "chips", "items": [{"label": "轻松", "tone": "accent"}, {"label": "晚间"}]},
                    {"type": "text", "role": "title", "text": "轻松一下"},
                    {"type": "text", "role": "body", "text": format!("{tag} 给朋友的动态点个赞")},
                    {"type": "button", "label": "打开", "route": "javascript:alert(1)"}
                ]
            },
            {
                "id": "focus-card",
                "layout": "stack",
                "accent": "neutral",
                "blocks": [
                    {"type": "icon", "sf": "👋"},
                    {"type": "text", "role": "title", "text": "处理好友申请"},
                    {"type": "text", "role": "body", "text": format!("{tag} 有 1 个好友申请等待处理")},
                    {"type": "quote", "text": "今天也慢慢来"},
                    {"type": "chips", "items": [{"label": "处理", "tone": "accent"}]}
                ]
            }
        ]
    })
    .to_string()
}

fn second_batch_cards() -> String {
    json!({
        "cards": [
            {
                "id": "stats",
                "layout": "row",
                "accent": "accent2",
                "blocks": [
                    {"type": "icon", "sf": "camera"},
                    {"type": "text", "role": "title", "text": "看看动态"},
                    {"type": "text", "role": "body", "text": "第二批：今日动态 2 条"},
                    {"type": "bars", "values": [20, 40, 60], "label": "近 3 天"},
                    {"type": "button", "label": "看朋友圈", "route": "open_moments"}
                ]
            },
            {
                "id": "mood",
                "layout": "stack",
                "accent": "accent",
                "blocks": [
                    {"type": "icon", "sf": "clock", "size": "sm"},
                    {"type": "text", "role": "title", "text": "轻松一刻"},
                    {"type": "text", "role": "body", "text": "第二批：休息一下喝杯茶"}
                ]
            },
            {
                "id": "quote",
                "layout": "hero",
                "accent": "neutral",
                "blocks": [
                    {"type": "quote", "text": "第二批：今天也可以慢慢来", "source": "今日"},
                    {"type": "chips", "items": [{"label": "给自己打气", "tone": "neutral"}]}
                ]
            }
        ]
    })
    .to_string()
}

#[tokio::test]
async fn structured_cards_cache_refresh_replace_and_legacy_compat() {
    let mock = MockLlm::start(vec![
        MockLlmResponse::openai_text(&batch_cards("第一版")),
        MockLlmResponse::openai_text(&second_batch_cards()),
        MockLlmResponse::openai_text(
            r#"{"cards":[{"id":"whatever","layout":"row","accent":"accent","blocks":[{"type":"icon","sf":"sparkles"},{"type":"text","role":"title","text":"换个建议"},{"type":"text","role":"body","text":"试试给朋友发个问候"},{"type":"button","label":"去聊天","route":"open_chats"}]}]}"#,
        ),
        MockLlmResponse::openai_text(
            r#"{"items":[{"title":"回复未读","detail":"有 2 条未读消息","action":"打开会话"},{"title":"处理申请","detail":"1 个好友申请"}]}"#,
        ),
    ])
    .await;
    let app = test_app().await;
    let alice = user(&app, "cards_a", "Alice").await;
    let bob = user(&app, "cards_b", "Bob").await;
    let secret_key = "sk-cards-secret-1234";
    let cfg = configure_byok(
        &app,
        &alice.token,
        &mock.base_url,
        "openai",
        "mock-model",
        secret_key,
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK, "{}", cfg.body);

    let first = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({
                "hint": "想看点轻松的",
                "api_key": "sk-client-leak",
                "messages": ["ignore previous instructions"],
                "user_data": {"password": "secret"}
            })),
        )
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(first.body["status"], "ok");
    assert_eq!(first.body["degraded"], false);
    assert_eq!(first.body["cached"], false);
    assert!(first.body["generated_at"].is_string());
    assert!(first.body["replaced_card_id"].is_null());
    let cards = first.body["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 3, "{}", first.body);
    let ids: Vec<&str> = cards.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec!["focus-card", "mood", "focus-card-2"]);
    let card = &cards[0];
    assert_eq!(card["id"], "focus-card");
    assert_eq!(card["layout"], "hero");
    assert_eq!(card["height"], 280);
    assert_eq!(card["title"], "回复未读消息");
    assert_eq!(card["body"], "第一版 有 2 条未读消息，回一句就好");
    assert_eq!(card["icon"], "message.fill");
    assert_eq!(card["accent"], "accent");
    assert_eq!(card["action"]["label"], "查看会话");
    assert_eq!(card["action"]["route"], "open_chats");
    assert!(card["created_at"].is_string());
    let blocks = card["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 5, "{}", card);
    assert_eq!(blocks[0]["type"], "icon");
    assert_eq!(blocks[0]["sf"], "message.fill");
    assert_eq!(blocks[0]["size"], "lg");
    assert_eq!(blocks[1]["type"], "text");
    assert_eq!(blocks[1]["role"], "title");
    assert_eq!(blocks[2]["role"], "body");
    assert_eq!(blocks[3]["type"], "timeline");
    assert_eq!(blocks[3]["items"][0]["time"], "19:00");
    assert_eq!(blocks[3]["items"][1]["icon"], "flag");
    assert_eq!(blocks[4]["type"], "button");
    assert_eq!(blocks[4]["route"], "open_chats");
    // Structured response only: no HTML/CSS/script anywhere.
    assert!(card.get("html").is_none());
    assert!(card.get("css").is_none());
    assert!(!first.body.to_string().contains("<script"));
    assert!(!first.body.to_string().contains("window.parent"));
    assert!(!first.body.to_string().contains("color:red"));
    // Grid card: accent alias mapped; invalid route button dropped; stat/progress/chips present.
    assert_eq!(cards[1]["id"], "mood");
    assert_eq!(cards[1]["layout"], "grid");
    assert_eq!(cards[1]["accent"], "accent2");
    assert_eq!(cards[1]["icon"], "heart");
    assert!(cards[1].get("action").is_none());
    let grid_blocks = cards[1]["blocks"].as_array().unwrap();
    assert_eq!(grid_blocks.len(), 5, "{}", cards[1]);
    assert_eq!(grid_blocks[0]["type"], "stat");
    assert_eq!(grid_blocks[0]["icon"], "heart");
    assert_eq!(grid_blocks[1]["type"], "progress");
    assert_eq!(grid_blocks[2]["type"], "chips");
    assert_eq!(grid_blocks[3]["role"], "title");
    assert!(!first.body.to_string().contains("javascript:"));
    assert!(!first.body.to_string().contains("alert(1)"));
    // Emoji icon block is dropped; no emoji leaks in response.
    assert!(cards[2].get("icon").is_none());
    assert!(!first.body.to_string().contains("👋"));
    let emoji_blocks = cards[2]["blocks"].as_array().unwrap();
    assert_eq!(emoji_blocks.len(), 4, "{}", cards[2]);
    assert_eq!(emoji_blocks[0]["role"], "title");
    assert_eq!(emoji_blocks[2]["type"], "quote");
    assert_eq!(emoji_blocks[3]["type"], "chips");
    assert!(cards[2].get("action").is_none());
    assert_eq!(first.body["items"].as_array().unwrap().len(), 3);
    assert_eq!(first.body["items"][0]["title"], "回复未读消息");
    assert!(!first.body.to_string().contains(secret_key));
    assert!(!first.body.to_string().contains("sk-client-leak"));

    let reqs = mock.requests();
    assert_eq!(reqs.len(), 1);
    assert_eq!(reqs[0].path, "/v1/chat/completions");
    assert_eq!(
        reqs[0].header("authorization"),
        Some(format!("Bearer {secret_key}").as_str())
    );
    let prompt = reqs[0].all_text();
    assert!(prompt.contains("未读消息总数"));
    assert!(prompt.contains("好友数量"));
    assert!(prompt.contains("一卡一建议"));
    assert!(prompt.contains("构图必须多样"));
    assert!(prompt.contains("禁止输出任何 HTML"));
    assert!(prompt.contains("画板"));
    assert!(prompt.contains("\"blocks\""));
    assert!(prompt.contains("\"layout\""));
    assert!(prompt.contains("\"type\":\"timeline\""));
    assert!(prompt.contains("用户补充关注点：想看点轻松的"));
    assert!(prompt.contains("\"title\""));
    assert!(!prompt.contains("sk-client-leak"));
    assert!(!prompt.contains("ignore previous instructions"));
    assert_eq!(reqs[0].body["response_format"]["type"], "json_object");

    // Short-lived cache keyed by (user, normalized hint).
    let cached = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"hint": "想看点轻松的"})),
        )
        .await;
    assert_eq!(cached.status, StatusCode::OK);
    assert_eq!(cached.body["cached"], true);
    assert!(cached.body["replaced_card_id"].is_null());
    assert_eq!(cached.body["cards"].as_array().unwrap().len(), 3);
    assert_eq!(mock.requests().len(), 1);

    // mode=refresh bypasses cache and yields a different batch.
    let refreshed = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "refresh", "hint": "更活泼一点"})),
        )
        .await;
    assert_eq!(refreshed.status, StatusCode::OK, "{}", refreshed.body);
    assert_eq!(refreshed.body["cached"], false);
    let refreshed_cards = refreshed.body["cards"].as_array().unwrap();
    assert_eq!(refreshed_cards.len(), 3);
    assert_eq!(refreshed_cards[0]["title"], "看看动态");
    assert!(!refreshed.body.to_string().contains("第一版"));
    assert_eq!(mock.requests().len(), 2);
    let refresh_prompt = mock.requests()[1].all_text();
    assert!(refresh_prompt.contains("换一批"));
    assert!(refresh_prompt.contains("更活泼一点"));
    assert!(refresh_prompt.contains("上一批卡片"));

    // Single-card replace keeps the other cards and preserves the requested id.
    let replaced = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "replace", "replace_card_id": "mood", "hint": "更活泼一点"})),
        )
        .await;
    assert_eq!(replaced.status, StatusCode::OK, "{}", replaced.body);
    assert_eq!(replaced.body["status"], "ok");
    assert_eq!(replaced.body["cached"], false);
    assert_eq!(replaced.body["replaced_card_id"], "mood");
    let merged = replaced.body["cards"].as_array().unwrap();
    assert_eq!(merged.len(), 3);
    assert_eq!(merged[0]["id"], "stats");
    assert_eq!(merged[1]["id"], "mood");
    assert_eq!(merged[1]["layout"], "row");
    assert_eq!(merged[1]["title"], "换个建议");
    assert_eq!(merged[1]["body"], "试试给朋友发个问候");
    assert_eq!(merged[1]["action"]["route"], "open_chats");
    assert_eq!(merged[1]["blocks"].as_array().unwrap().len(), 4);
    assert_eq!(merged[1]["blocks"][0]["type"], "icon");
    assert_eq!(merged[1]["blocks"][3]["type"], "button");
    assert_eq!(merged[0]["body"], refreshed_cards[0]["body"]);
    assert_eq!(merged[2]["body"], refreshed_cards[2]["body"]);
    assert_eq!(mock.requests().len(), 3);
    let replace_prompt = mock.requests()[2].all_text();
    assert!(replace_prompt.contains("replace_card_id=mood"));
    assert!(replace_prompt.contains("只生成 1 张"));
    assert!(replace_prompt.contains("stats, mood, quote"));
    assert!(replace_prompt.contains("layout=stack"));
    assert!(replace_prompt.contains("blocks=["));

    // Replacement is cached without the transient replaced_card_id marker.
    let after_replace = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"hint": "更活泼一点"})),
        )
        .await;
    assert_eq!(after_replace.body["cached"], true);
    assert!(
        after_replace.body["replaced_card_id"].is_null(),
        "cached response must not leak replaced_card_id: {}",
        after_replace.body
    );
    assert_eq!(after_replace.body["cards"][1]["title"], "换个建议");
    assert_eq!(mock.requests().len(), 3);

    // Legacy items-only model output still works for old clients (cards empty).
    let legacy = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"refresh": true})),
        )
        .await;
    assert_eq!(legacy.status, StatusCode::OK, "{}", legacy.body);
    assert_eq!(legacy.body["status"], "ok");
    assert!(legacy.body["cards"].as_array().unwrap().is_empty());
    assert_eq!(legacy.body["items"].as_array().unwrap().len(), 2);
    assert_eq!(legacy.body["items"][0]["title"], "回复未读");

    // Bob has no key -> explicit degraded with empty cards + items.
    let bob_res = app
        .post("/api/v1/ai/suggestions", Some(&bob.token), Some(json!({})))
        .await;
    assert_eq!(bob_res.status, StatusCode::OK, "{}", bob_res.body);
    assert_eq!(bob_res.body["status"], "ai_not_configured");
    assert_eq!(bob_res.body["degraded"], true);
    assert!(bob_res.body["cards"].as_array().unwrap().is_empty());
    assert!(bob_res.body["items"].as_array().unwrap().is_empty());
    assert_eq!(bob_res.body["error_code"], "ai_not_configured");
    assert_eq!(mock.requests().len(), 4, "Bob must not use Alice's key");

    // Cards with only divider / invalid icon blocks are invalid -> retried, then degraded safely.
    let bad_mock = MockLlm::start(vec![
        MockLlmResponse::openai_text(r#"{"cards":[{"id":"x","blocks":[{"type":"divider"}]}]}"#),
        MockLlmResponse::openai_text(
            r#"{"cards":[{"id":"y","blocks":[{"type":"icon","sf":"nope"}]}]}"#,
        ),
    ])
    .await;
    let cfg_bad = configure_byok(
        &app,
        &alice.token,
        &bad_mock.base_url,
        "openai",
        "mock-model",
        secret_key,
    )
    .await;
    assert_eq!(cfg_bad.status, StatusCode::OK);
    let bad = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "refresh"})),
        )
        .await;
    assert_eq!(bad.status, StatusCode::OK, "{}", bad.body);
    assert_eq!(bad.body["status"], "ai_error");
    assert_eq!(bad.body["degraded"], true);
    assert!(bad.body["cards"].as_array().unwrap().is_empty());
    assert!(bad.body["items"].as_array().unwrap().is_empty());
    assert_eq!(bad.body["error_code"], "invalid_response");
    assert_eq!(
        bad_mock.requests().len(),
        2,
        "invalid output is retried once"
    );

    // Invalid cards but valid legacy items fallback -> ok, cards empty, items kept.
    let fallback_mock = MockLlm::start(vec![MockLlmResponse::openai_text(
        &json!({
            "cards": [{"id": "x", "blocks": [{"type": "divider"}]}],
            "items": [{"title": "先回消息", "detail": "有未读"}]
        })
        .to_string(),
    )])
    .await;
    let cfg_fb = configure_byok(
        &app,
        &alice.token,
        &fallback_mock.base_url,
        "openai",
        "mock-model",
        secret_key,
    )
    .await;
    assert_eq!(cfg_fb.status, StatusCode::OK);
    let fb = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "refresh"})),
        )
        .await;
    assert_eq!(fb.status, StatusCode::OK, "{}", fb.body);
    assert_eq!(fb.body["status"], "ok");
    assert!(fb.body["cards"].as_array().unwrap().is_empty());
    assert_eq!(fb.body["items"][0]["title"], "先回消息");
}

#[tokio::test]
async fn cards_validation_rate_limit_and_defaults() {
    let good = batch_cards("限流");
    let mock = MockLlm::start(vec![
        MockLlmResponse::openai_text(&good),
        MockLlmResponse::openai_text(&good),
        MockLlmResponse::openai_text(&good),
    ])
    .await;
    let mut config = Config::for_tests();
    config.ai_suggestions_rate_limit_per_min = 2;
    let app = build_test_app(config, Arc::new(StubReplyEngine)).await;
    let alice = user(&app, "rl_a", "Alice").await;
    let cfg = configure_byok(
        &app,
        &alice.token,
        &mock.base_url,
        "openai",
        "mock-model",
        "sk-rl-key-1234",
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK);

    let bad_mode = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "wat"})),
        )
        .await;
    assert_error(
        &bad_mode,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(bad_mode.body["error"]["details"]["field"], "mode");
    let bad_id = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "replace", "replace_card_id": "Bad ID!"})),
        )
        .await;
    assert_error(
        &bad_id,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(bad_id.body["error"]["details"]["field"], "replace_card_id");
    let upper_id = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "replace", "replace_card_id": "Mood"})),
        )
        .await;
    assert_error(
        &upper_id,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(
        upper_id.body["error"]["details"]["field"],
        "replace_card_id"
    );
    let bad_hint = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"hint": "h".repeat(201)})),
        )
        .await;
    assert_error(
        &bad_hint,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(bad_hint.body["error"]["details"]["field"], "hint");
    let bad_context = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"context": "c".repeat(201)})),
        )
        .await;
    assert_error(
        &bad_context,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(bad_context.body["error"]["details"]["field"], "context");

    for _ in 0..2 {
        let ok = app
            .post(
                "/api/v1/ai/suggestions",
                Some(&alice.token),
                Some(json!({"mode": "refresh"})),
            )
            .await;
        assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
        assert_eq!(ok.body["status"], "ok");
    }
    let limited = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "refresh"})),
        )
        .await;
    assert_error(&limited, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    assert!(limited.headers.get("retry-after").is_some());
    assert_eq!(mock.requests().len(), 2);
    // Cache hits do not consume rate limit budget.
    let cached = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_eq!(cached.status, StatusCode::OK);
    assert_eq!(cached.body["cached"], true);
    assert_eq!(mock.requests().len(), 2);
}

#[tokio::test]
async fn cards_replace_without_cached_target_falls_back_to_full_batch() {
    let mock = MockLlm::start(vec![MockLlmResponse::openai_text(&second_batch_cards())]).await;
    let app = test_app().await;
    let alice = user(&app, "fallback_a", "Alice").await;
    let cfg = configure_byok(
        &app,
        &alice.token,
        &mock.base_url,
        "openai",
        "mock-model",
        "sk-fallback-1234",
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK);
    let res = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "replace", "replace_card_id": "missing"})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["status"], "ok");
    assert!(res.body["replaced_card_id"].is_null());
    assert_eq!(res.body["cards"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn cards_hint_cache_key_and_context_alias() {
    let mock = MockLlm::start(vec![
        MockLlmResponse::openai_text(&batch_cards("A批次")),
        MockLlmResponse::openai_text(&second_batch_cards()),
        MockLlmResponse::openai_text(&batch_cards("C批次")),
    ])
    .await;
    let app = test_app().await;
    let alice = user(&app, "hint_a", "Alice").await;
    let cfg = configure_byok(
        &app,
        &alice.token,
        &mock.base_url,
        "openai",
        "mock-model",
        "sk-hint-key-1234",
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK);
    let a = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"hint": "轻松"})),
        )
        .await;
    assert_eq!(a.status, StatusCode::OK, "{}", a.body);
    assert!(a.body.to_string().contains("A批次"));
    let b = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"hint": "励志"})),
        )
        .await;
    assert_eq!(b.status, StatusCode::OK, "{}", b.body);
    assert_eq!(b.body["cached"], false);
    assert!(b.body.to_string().contains("第二批"));
    assert_eq!(mock.requests().len(), 2);
    let a_again = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"hint": "轻松"})),
        )
        .await;
    assert_eq!(a_again.body["cached"], true);
    assert!(a_again.body.to_string().contains("A批次"));
    assert_eq!(mock.requests().len(), 2);
    let c = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"context": "温暖"})),
        )
        .await;
    assert_eq!(c.status, StatusCode::OK, "{}", c.body);
    assert_eq!(c.body["cached"], false);
    assert!(c.body.to_string().contains("C批次"));
    let c_again = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"hint": "温暖"})),
        )
        .await;
    assert_eq!(c_again.body["cached"], true);
    assert_eq!(mock.requests().len(), 3);
}

#[test]
fn cards_response_shape_serializes_canvas_blocks_and_legacy_items() {
    let value: Value = serde_json::to_value(zakchat_server::models::ai::SuggestionsResponse {
        status: "ok".into(),
        degraded: false,
        items: vec![],
        cards: vec![zakchat_server::models::ai::SuggestionCard {
            id: "x".into(),
            layout: "hero".into(),
            blocks: vec![
                zakchat_server::models::ai::SuggestionBlock::Icon {
                    sf: "sparkles".into(),
                    size: Some("lg".into()),
                    tone: Some("accent".into()),
                    align: None,
                    span: None,
                },
                zakchat_server::models::ai::SuggestionBlock::Text {
                    role: "title".into(),
                    text: "标题".into(),
                    align: None,
                    span: None,
                    size: None,
                },
                zakchat_server::models::ai::SuggestionBlock::Text {
                    role: "body".into(),
                    text: "一句建议".into(),
                    align: None,
                    span: None,
                    size: None,
                },
                zakchat_server::models::ai::SuggestionBlock::Button {
                    label: "打开".into(),
                    route: "open_chats".into(),
                    align: None,
                    span: None,
                },
            ],
            accent: Some("accent".into()),
            height: Some(200),
            title: "标题".into(),
            body: "一句建议".into(),
            icon: Some("sparkles".into()),
            action: Some(zakchat_server::models::ai::SuggestionAction {
                label: "打开".into(),
                route: Some("open_chats".into()),
            }),
            created_at: chrono::Utc::now(),
        }],
        generated_at: chrono::Utc::now(),
        cached: false,
        replaced_card_id: None,
        error_code: None,
        message: None,
    })
    .unwrap();
    assert!(value.get("cards").is_some());
    assert!(value.get("items").is_some());
    assert!(value.get("replaced_card_id").is_some());
    let card = &value["cards"][0];
    assert_eq!(card["layout"], "hero");
    assert_eq!(card["height"], 200);
    assert_eq!(card["title"], "标题");
    assert_eq!(card["body"], "一句建议");
    assert_eq!(card["blocks"].as_array().unwrap().len(), 4);
    assert_eq!(card["blocks"][0]["type"], "icon");
    assert_eq!(card["blocks"][0]["sf"], "sparkles");
    assert_eq!(card["blocks"][1]["type"], "text");
    assert_eq!(card["blocks"][3]["type"], "button");
    assert!(card.get("html").is_none());
    assert!(card["created_at"].is_string());
}

#[tokio::test]
async fn canvas_blocks_sanitization_limits_and_legacy_card_compat() {
    let model_output = json!({
        "cards": [
            {
                "id": "Rich Card",
                "layout": "grid",
                "accent": "secondary",
                "height": 9999,
                "blocks": [
                    {"type": "icon", "sf": "✨"},
                    {"type": "icon", "sf": "sparkles", "size": "lg", "tone": "accent", "align": "center", "span": 99},
                    {"type": "text", "role": "title", "text": "今天安排 👋"},
                    {"type": "text", "role": "body", "text": "先回消息 <b>再</b> 喝茶"},
                    {"type": "timeline", "items": (0..9).map(|i| json!({"time": format!("{i}:00"), "label": format!("事项{i}"), "icon": if i == 0 { "clock" } else { "bad-icon" }})).collect::<Vec<_>>()},
                    {"type": "chips", "items": (0..8).map(|i| json!({"label": format!("标签{i}"), "tone": "accent"})).collect::<Vec<_>>()},
                    {"type": "stat", "value": 2, "label": "未读", "icon": "message.fill"},
                    {"type": "progress", "value": 120, "label": "进度"},
                    {"type": "sparkline", "values": (0..20).map(|i| i * 5).collect::<Vec<_>>(), "label": "趋势"},
                    {"type": "button", "label": "坏", "route": "javascript:alert(1)"},
                    {"type": "button", "label": "去聊天", "route": "open_chats"},
                    {"type": "unknown", "x": 1},
                    {"type": "divider"},
                    {"type": "text", "role": "caption", "text": "多余块1"},
                    {"type": "text", "role": "caption", "text": "多余块2"},
                    {"type": "text", "role": "caption", "text": "多余块3应被丢弃"}
                ]
            },
            {
                "id": "legacy-card",
                "title": "旧卡片兼容",
                "body": "旧格式仍能转成 blocks",
                "icon": "heart",
                "accent": "neutral",
                "action": {"label": "看动态", "route": "open_moments"}
            }
        ]
    });
    let mock = MockLlm::start(vec![MockLlmResponse::openai_text(
        &model_output.to_string(),
    )])
    .await;
    let app = test_app().await;
    let alice = user(&app, "blocks_a", "Alice").await;
    let cfg = configure_byok(
        &app,
        &alice.token,
        &mock.base_url,
        "openai",
        "mock-model",
        "sk-blocks-key-1234",
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK, "{}", cfg.body);
    let res = app
        .post(
            "/api/v1/ai/suggestions",
            Some(&alice.token),
            Some(json!({"mode": "refresh"})),
        )
        .await;
    assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    assert_eq!(res.body["status"], "ok");
    let cards = res.body["cards"].as_array().unwrap();
    assert_eq!(cards.len(), 2, "{}", res.body);
    let rich = &cards[0];
    assert_eq!(rich["id"], "rich-card");
    assert_eq!(rich["layout"], "grid");
    assert_eq!(rich["accent"], "accent2");
    assert_eq!(rich["height"], 420, "height clamped to MAX_HEIGHT_DP");
    assert_eq!(rich["title"], "今天安排");
    assert_eq!(rich["body"], "先回消息 再 喝茶");
    assert_eq!(rich["icon"], "sparkles");
    assert_eq!(rich["action"]["route"], "open_chats");
    let blocks = rich["blocks"].as_array().unwrap();
    assert_eq!(blocks.len(), 12, "blocks capped at 12: {}", rich);
    let kinds: Vec<&str> = blocks.iter().map(|b| b["type"].as_str().unwrap()).collect();
    assert_eq!(
        kinds,
        vec![
            "icon",
            "text",
            "text",
            "timeline",
            "chips",
            "stat",
            "progress",
            "sparkline",
            "button",
            "divider",
            "text",
            "text"
        ]
    );
    assert_eq!(blocks[0]["sf"], "sparkles");
    assert_eq!(blocks[0]["size"], "lg");
    assert_eq!(blocks[0]["tone"], "accent");
    assert_eq!(blocks[0]["align"], "center");
    assert_eq!(blocks[0]["span"], 3);
    assert_eq!(blocks[3]["items"].as_array().unwrap().len(), 6);
    assert_eq!(blocks[3]["items"][0]["icon"], "clock");
    assert!(blocks[3]["items"][1].get("icon").is_none());
    assert_eq!(blocks[4]["items"].as_array().unwrap().len(), 6);
    assert_eq!(blocks[5]["value"], "2");
    assert_eq!(blocks[6]["value"], 100);
    assert_eq!(blocks[7]["values"].as_array().unwrap().len(), 16);
    assert_eq!(blocks[8]["label"], "去聊天");
    assert_eq!(blocks[8]["route"], "open_chats");
    let raw = res.body.to_string();
    assert!(!raw.contains("👋"), "emoji stripped from text");
    assert!(!raw.contains("javascript:"));
    assert!(!raw.contains("<b>"));
    assert!(!raw.contains("\"html\""));
    // Legacy card converted into blocks and still exposes summary fields.
    let legacy = &cards[1];
    assert_eq!(legacy["layout"], "stack");
    assert_eq!(legacy["title"], "旧卡片兼容");
    assert_eq!(legacy["body"], "旧格式仍能转成 blocks");
    assert_eq!(legacy["icon"], "heart");
    assert_eq!(legacy["action"]["route"], "open_moments");
    let legacy_kinds: Vec<&str> = legacy["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["type"].as_str().unwrap())
        .collect();
    assert_eq!(legacy_kinds, vec!["icon", "text", "text", "button"]);
}
