mod common;

use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use axum::http::StatusCode;
use chrono::Utc;
use common::*;
use serde_json::{json, Value};
use tokio::sync::Semaphore;
use uuid::Uuid;
use zakchat_server::config::Config;
use zakchat_server::models::virtual_contact::{
    MemorySource, VcRunEventKind, VcRunStatus, VcTriggerStatus,
};
use zakchat_server::services::reply::{
    ReplyContext, ReplyEngine, ReplyEngineError, ReplyGeneration, ReplyProgressEvent,
};
use zakchat_server::services::vc_queue::{RecordingVcQueue, VcQueueKind};
use zakchat_server::workers::{DistillationWorker, ReplyWorker};

#[derive(Clone)]
enum Mode {
    Reply(String),
    Blocking(String),
}

struct TestEngine {
    mode: Mutex<Mode>,
    calls: Mutex<Vec<ReplyContext>>,
    events: Mutex<Vec<(VcRunEventKind, Value)>>,
    entered: Semaphore,
    release: Semaphore,
}

impl TestEngine {
    fn new(mode: Mode) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            mode: Mutex::new(mode),
            calls: Mutex::new(Vec::new()),
            events: Mutex::new(Vec::new()),
            entered: Semaphore::new(0),
            release: Semaphore::new(0),
        })
    }

    fn with_events(self: &std::sync::Arc<Self>, events: Vec<(VcRunEventKind, Value)>) {
        *self.events.lock().unwrap() = events;
    }

    fn calls(&self) -> Vec<ReplyContext> {
        self.calls.lock().unwrap().clone()
    }
}

#[async_trait]
impl ReplyEngine for TestEngine {
    async fn generate_reply(
        &self,
        context: ReplyContext,
    ) -> Result<ReplyGeneration, ReplyEngineError> {
        let mut stored = context.clone();
        stored.progress = None;
        self.calls.lock().unwrap().push(stored);
        if let Some(tx) = &context.progress {
            let events = self.events.lock().unwrap().clone();
            for (kind, payload) in events {
                let _ = tx.send(ReplyProgressEvent { kind, payload }).await;
            }
        }
        let mode = self.mode.lock().unwrap().clone();
        match mode {
            Mode::Reply(text) => Ok(ReplyGeneration::Reply {
                content: text,
                attachments: vec![],
            }),
            Mode::Blocking(text) => {
                self.entered.add_permits(1);
                let _ = self.release.acquire().await;
                Ok(ReplyGeneration::Reply {
                    content: text,
                    attachments: vec![],
                })
            }
        }
    }
}

async fn setup_app(app: &TestApp) -> (TestUser, TestUser, String, String) {
    let owner = user(app, "owner_01", "Owner").await;
    let friend = user(app, "friend_01", "Friend").await;
    let contact_id = create_virtual(app, &owner, "Mochi").await;
    add_virtual_friend(app, &owner, &friend, &contact_id).await;
    let (conv_id, _) = start_direct(app, &friend, &contact_id).await;
    (owner, friend, contact_id, conv_id)
}

async fn triggers(
    app: &TestApp,
    contact_id: &str,
) -> Vec<zakchat_server::models::virtual_contact::VcTrigger> {
    app.state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(Uuid::parse_str(contact_id).unwrap(), 50)
        .await
        .unwrap()
}

async fn runs(
    app: &TestApp,
    contact_id: &str,
) -> Vec<zakchat_server::models::virtual_contact::VcRun> {
    app.state
        .repos
        .virtual_contacts
        .list_runs(Uuid::parse_str(contact_id).unwrap(), None, 50, 0)
        .await
        .unwrap()
        .0
}

#[tokio::test]
async fn debounce_merges_burst_into_single_run_and_reply() {
    let engine = TestEngine::new(Mode::Reply("merged reply".into()));
    let app = test_app_with_engine(engine.clone()).await;
    let (_owner, friend, contact_id, conv_id) = setup_app(&app).await;

    let m1 = send_text(&app, &friend.token, &conv_id, "msg-1").await;
    assert_eq!(m1.status, StatusCode::CREATED, "{}", m1.body);
    let worker = ReplyWorker::with_tuning(app.state.clone(), "debounce-worker", 10, 3, 60)
        .with_debounce(250, 2_000, 10);
    let task = tokio::spawn(async move { worker.run_once().await });

    // More messages arrive inside the debounce window.
    tokio::time::sleep(Duration::from_millis(40)).await;
    let m2 = send_text(&app, &friend.token, &conv_id, "msg-2").await;
    assert_eq!(m2.status, StatusCode::CREATED, "{}", m2.body);
    tokio::time::sleep(Duration::from_millis(40)).await;
    let m3 = send_text(&app, &friend.token, &conv_id, "msg-3").await;
    assert_eq!(m3.status, StatusCode::CREATED, "{}", m3.body);

    let claimed = task.await.unwrap().unwrap();
    assert_eq!(claimed, 1, "only the first trigger was claimed up-front");

    // One Run, one Reply, context contains all 3 messages.
    let calls = engine.calls();
    assert_eq!(calls.len(), 1, "burst merged into a single engine call");
    let ctx = &calls[0];
    let contents: Vec<&str> = ctx
        .recent_messages
        .iter()
        .filter_map(|m| m.content.as_deref())
        .collect();
    for expected in ["msg-1", "msg-2", "msg-3"] {
        assert!(
            contents.contains(&expected),
            "missing {expected}: {contents:?}"
        );
    }
    assert_eq!(ctx.trigger_message.content.as_deref(), Some("msg-3"));

    let all_runs = runs(&app, &contact_id).await;
    assert_eq!(all_runs.len(), 1, "single merged run");
    let run = &all_runs[0];
    assert_eq!(run.status, VcRunStatus::Succeeded);
    let mut trigger_ids = run.trigger_message_ids.clone();
    trigger_ids.sort();
    let mut expected_ids: Vec<Uuid> = [m1.id(), m2.id(), m3.id()]
        .iter()
        .map(|id| Uuid::parse_str(id).unwrap())
        .collect();
    expected_ids.sort();
    assert_eq!(trigger_ids, expected_ids);

    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.arr("items").len(), 4, "3 user + 1 ai");
    let ai_items: Vec<&Value> = history
        .arr("items")
        .iter()
        .filter(|i| i["source"] == "ai")
        .collect();
    assert_eq!(ai_items.len(), 1);
    assert_eq!(ai_items[0]["content"], "merged reply");
    assert_eq!(ai_items[0]["client_msg_id"], run.id.to_string());

    let ts = triggers(&app, &contact_id).await;
    assert_eq!(ts.len(), 3);
    for t in &ts {
        assert_eq!(t.status, VcTriggerStatus::Succeeded);
        assert_eq!(t.run_id, Some(run.id));
    }
}

#[tokio::test]
async fn recall_policy_change_and_contact_delete_cancel_run_before_writeback() {
    // --- recall during run ---
    let engine = TestEngine::new(Mode::Blocking("should not be written".into()));
    engine.with_events(vec![(VcRunEventKind::Thought, json!({"text": "thinking"}))]);
    let app = test_app_with_engine(engine.clone()).await;
    let (_owner, friend, contact_id, conv_id) = setup_app(&app).await;
    let msg = send_text(&app, &friend.token, &conv_id, "please recall me").await;
    assert_eq!(msg.status, StatusCode::CREATED);
    let msg_id = msg.id().to_string();
    let worker = ReplyWorker::with_tuning(app.state.clone(), "recall-worker", 10, 3, 60);
    let task = tokio::spawn(async move { worker.run_once().await });
    engine.entered.acquire().await.unwrap().forget();
    let recall = app
        .delete(
            &format!("/api/v1/conversations/{conv_id}/messages/{msg_id}"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(recall.status, StatusCode::OK, "{}", recall.body);
    engine.release.add_permits(1);
    assert_eq!(task.await.unwrap().unwrap(), 1);

    let rs = runs(&app, &contact_id).await;
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].status, VcRunStatus::Cancelled);
    assert_eq!(rs[0].error_code.as_deref(), Some("message_recalled"));
    let ts = triggers(&app, &contact_id).await;
    assert_eq!(ts[0].status, VcTriggerStatus::Cancelled);
    assert_eq!(ts[0].skip_reason.as_deref(), Some("message_recalled"));
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.arr("items").len(), 1, "no AI message after recall");

    // --- policy turned off during run ---
    let engine = TestEngine::new(Mode::Blocking("should not be written".into()));
    engine.with_events(vec![(VcRunEventKind::Thought, json!({"text": "thinking"}))]);
    let app = test_app_with_engine(engine.clone()).await;
    let (owner, friend, contact_id, conv_id) = setup_app(&app).await;
    let msg = send_text(&app, &friend.token, &conv_id, "policy off").await;
    assert_eq!(msg.status, StatusCode::CREATED);
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let worker = ReplyWorker::with_tuning(app.state.clone(), "policy-worker", 10, 3, 60);
    let task = tokio::spawn(async move { worker.run_once().await });
    engine.entered.acquire().await.unwrap().forget();
    let updated = app
        .put(
            &format!("{base}/policies/default"),
            Some(&owner.token),
            json!({"auto_reply": false, "allow_tools": true}),
        )
        .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.body);
    engine.release.add_permits(1);
    assert_eq!(task.await.unwrap().unwrap(), 1);
    let rs = runs(&app, &contact_id).await;
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].status, VcRunStatus::Cancelled);
    assert_eq!(rs[0].error_code.as_deref(), Some("auto_reply_off"));
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(
        history.arr("items").len(),
        1,
        "no AI message when policy off"
    );

    // --- contact deleted during run ---
    let engine = TestEngine::new(Mode::Blocking("should not be written".into()));
    engine.with_events(vec![(VcRunEventKind::Thought, json!({"text": "thinking"}))]);
    let app = test_app_with_engine(engine.clone()).await;
    let (owner, friend, contact_id, conv_id) = setup_app(&app).await;
    let msg = send_text(&app, &friend.token, &conv_id, "delete me").await;
    assert_eq!(msg.status, StatusCode::CREATED);
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let worker = ReplyWorker::with_tuning(app.state.clone(), "delete-worker", 10, 3, 60);
    let task = tokio::spawn(async move { worker.run_once().await });
    engine.entered.acquire().await.unwrap().forget();
    let deleted = app.delete(&base, Some(&owner.token)).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    engine.release.add_permits(1);
    assert_eq!(task.await.unwrap().unwrap(), 1);
    let rs = runs(&app, &contact_id).await;
    assert_eq!(rs.len(), 1);
    assert_eq!(rs[0].status, VcRunStatus::Cancelled);
    let ts = triggers(&app, &contact_id).await;
    assert_eq!(ts[0].status, VcTriggerStatus::Cancelled);
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.arr("items").len(), 1, "no AI message after delete");
}

#[tokio::test]
async fn memory_save_tool_call_is_persisted_only_when_allow_tools() {
    let engine = TestEngine::new(Mode::Reply("ok".into()));
    engine.with_events(vec![(
        VcRunEventKind::ToolCall,
        json!({"id": "t1", "tool": "memory_save", "args": {"content": "Likes matcha", "importance": 4}}),
    )]);
    let app = test_app_with_engine(engine.clone()).await;
    let (owner, friend, contact_id, conv_id) = setup_app(&app).await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let worker = ReplyWorker::with_tuning(app.state.clone(), "tool-worker", 10, 3, 60);

    let m1 = send_text(&app, &friend.token, &conv_id, "remember matcha").await;
    assert_eq!(m1.status, StatusCode::CREATED);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let memories = app
        .get(&format!("{base}/memories?source=ai"), Some(&owner.token))
        .await;
    let matcha = memories
        .arr("items")
        .iter()
        .find(|m| m["content"] == "Likes matcha")
        .expect("memory_save persisted as ai memory");
    assert_eq!(matcha["source"], "ai");
    assert_eq!(matcha["importance"], 4);
    assert_eq!(matcha["source_conversation_id"], conv_id);
    // The AI reply text itself is auto-recorded with source=ai as well.
    assert!(memories
        .arr("items")
        .iter()
        .any(|m| m["content"] == "ok" && m["source"] == "ai"));
    let rs = runs(&app, &contact_id).await;
    let run1 = &rs[0];
    let events = app
        .get(
            &format!("{base}/runs/{}/events?kinds=tool_call", run1.id),
            Some(&owner.token),
        )
        .await;
    assert_eq!(events.arr("items").len(), 1, "{}", events.body);
    assert_eq!(events.body["items"][0]["payload"]["tool"], "memory_save");

    // allow_tools=false: a tool call emitted anyway must not write memories.
    engine.with_events(vec![(
        VcRunEventKind::ToolCall,
        json!({"id": "t2", "tool": "memory_save", "args": {"content": "Likes coffee", "importance": 5}}),
    )]);
    let policy = app
        .put(
            &format!("{base}/policies/default"),
            Some(&owner.token),
            json!({"auto_reply": true, "allow_tools": false}),
        )
        .await;
    assert_eq!(policy.status, StatusCode::OK);
    let m2 = send_text(&app, &friend.token, &conv_id, "remember coffee").await;
    assert_eq!(m2.status, StatusCode::CREATED);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let memories = app
        .get(&format!("{base}/memories?source=ai"), Some(&owner.token))
        .await;
    assert!(
        memories
            .arr("items")
            .iter()
            .all(|m| m["content"] != "Likes coffee"),
        "allow_tools=false must not persist memory_save: {}",
        memories.body
    );
    assert!(memories
        .arr("items")
        .iter()
        .any(|m| m["content"] == "Likes matcha" && m["source"] == "ai"));
}

#[tokio::test]
async fn trigger_and_distillation_enqueue_to_vc_queue_and_distill_apply_runs_async() {
    let queue = std::sync::Arc::new(RecordingVcQueue::new());
    let app = test_app_with_parts(
        std::sync::Arc::new(zakchat_server::services::reply::StubReplyEngine),
        None,
        Some(queue.clone()),
    )
    .await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let (conv_id, _) = start_direct(&app, &friend, &contact_id).await;

    // Message send enqueues the trigger to zakchat:vc:trigger (when queued).
    let msg = send_text(&app, &friend.token, &conv_id, "hello queue").await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    let ts = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(contact_uuid, 10)
        .await
        .unwrap();
    assert_eq!(ts.len(), 1);
    let published = queue.published();
    let trig = published
        .iter()
        .find(|(kind, id, _)| *kind == VcQueueKind::Trigger && *id == ts[0].id)
        .unwrap_or_else(|| panic!("trigger enqueue missing: {published:?}"));
    assert_eq!(trig.2["trigger_id"], ts[0].id.to_string());
    assert_eq!(trig.2["contact_id"], contact_id);
    assert_eq!(trig.2["conversation_id"], conv_id);

    // Owner BYOK config pointing at a mock LLM (7-dim persona JSON).
    let mock = MockLlm::start(vec![mock_persona_response(
        "喜欢茉莉花茶，说话安静简短，I love jasmine tea",
    )])
    .await;
    let cfg = configure_byok(
        &app,
        &owner.token,
        &mock.base_url,
        "openai",
        "mock-model",
        "sk-owner-p2-key",
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK, "{}", cfg.body);

    // Three owner impersonation texts -> async distillation (pending -> worker).
    let (owner_conv, _) = start_direct(&app, &owner, &contact_id).await;
    for content in [
        "I love jasmine tea",
        "speaks quietly",
        "uses short sentences",
    ] {
        let res = app
            .post(
                &format!("{base}/impersonate"),
                Some(&owner.token),
                Some(json!({
                    "client_msg_id": Uuid::new_v4().to_string(),
                    "conversation_id": owner_conv,
                    "content_type": "text",
                    "content": content,
                })),
            )
            .await;
        assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    }
    let distill = app
        .post(
            &format!("{base}/persona/distillations"),
            Some(&owner.token),
            Some(json!({"mode": "apply"})),
        )
        .await;
    assert_eq!(distill.status, StatusCode::ACCEPTED, "{}", distill.body);
    assert_eq!(distill.body["status"], "pending");
    let distill_id = distill.id().to_string();
    let published = queue.published();
    let queued = published
        .iter()
        .find(|(kind, id, _)| *kind == VcQueueKind::Distill && id.to_string() == distill_id)
        .unwrap_or_else(|| panic!("distillation enqueue missing: {published:?}"));
    assert_eq!(queued.2["contact_id"], contact_id);

    // DistillationWorker claims pending, distils impersonation-only samples, applies.
    let worker = DistillationWorker::new(app.state.clone());
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let done = app
        .get(
            &format!("{base}/persona/distillations/{distill_id}"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert_eq!(done.body["status"], "succeeded", "{}", done.body);
    assert_eq!(done.body["message_count"], 3);
    let persona = done.body["result_persona"].as_str().unwrap();
    assert!(persona.contains("I love jasmine tea"));
    assert_eq!(done.body["provider"], "openai");
    assert_eq!(done.body["persona"]["dims"]["closeness"], 0.82);
    assert_eq!(
        done.body["persona"]["dim_labels"]["closeness"],
        "亲近度（对对方的熟络程度）"
    );
    assert!(
        done.body["applied_at"].is_string(),
        "mode=apply auto-applies"
    );
    let vc = app.get(&base, Some(&owner.token)).await;
    assert_eq!(vc.body["distilled_persona"], persona);
    // Worker does not re-claim the finished task.
    assert_eq!(worker.run_once().await.unwrap(), 0);
}

fn write_fake_agent_cli() -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("zakchat-p2-cli-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("fake-pi-cli.py");
    let body = r#"#!/usr/bin/env python3
import json, sys
req = json.load(sys.stdin)
assert req["allow_tools"] is False, req
names = [t["name"] for t in req["tools"]]
assert names == ["memory_search", "reply"], names
assert req["persona"] == "你是一个冷静、好奇的虚拟伙伴。", req["persona"]
assert any(m.get("is_trigger") and "hello agent" in (m.get("content") or "") for m in req["messages"]), req["messages"]
assert req["run_id"], req
print(json.dumps({"kind": "thought", "text": "thinking in fake cli"}))
print(json.dumps({"kind": "llm_request", "model": "fake-cli-model", "message_count": len(req["messages"]), "tools": names}))
print(json.dumps({"kind": "llm_response", "finish_reason": "stop", "prompt_tokens": 7, "completion_tokens": 5}))
print(json.dumps({"kind": "tool_call", "id": "t1", "tool": "memory_search", "args": {"query": "tea"}}))
print(json.dumps({"kind": "tool_result", "id": "t1", "tool": "memory_search", "ok": True, "output": "[]", "duration_ms": 1}))
print(json.dumps({"kind": "final", "text": "hello from fake agent cli"}))
"#;
    std::fs::write(&script, body).unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&script, perms).unwrap();
    script
}

#[tokio::test]
async fn agent_cli_adapter_end_to_end_streams_events_and_writes_final_reply() {
    let script = write_fake_agent_cli();
    let mut config = Config::for_tests();
    config.sandbox_runner = "local".to_string();
    config.pi_cli_command = script.to_string_lossy().to_string();
    config.pi_cli_format = "pi_ndjson".to_string();
    config.pi_cli_args = Vec::new();
    config.pi_timeout_ms = 5_000;
    let app = test_app_with_runtime(config).await;
    let (owner, friend, contact_id, conv_id) = setup_app(&app).await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let policy = app
        .put(
            &format!("{base}/policies/default"),
            Some(&owner.token),
            json!({"auto_reply": true, "allow_tools": false}),
        )
        .await;
    assert_eq!(policy.status, StatusCode::OK, "{}", policy.body);

    let trigger = send_text(&app, &friend.token, &conv_id, "hello agent").await;
    assert_eq!(trigger.status, StatusCode::CREATED, "{}", trigger.body);
    let worker = ReplyWorker::with_tuning(app.state.clone(), "pi-worker", 10, 3, 60);
    assert_eq!(worker.run_once().await.unwrap(), 1);

    let history = app
        .get(
            &format!("/api/v1/conversations/{conv_id}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.arr("items").len(), 2, "{}", history.body);
    let ai = &history.body["items"][0];
    assert_eq!(ai["source"], "ai");
    assert_eq!(ai["sender_id"], contact_id);
    assert_eq!(ai["content"], "hello from fake agent cli");

    let ts = triggers(&app, &contact_id).await;
    assert_eq!(ts[0].status, VcTriggerStatus::Succeeded);
    let run_id = ts[0].run_id.expect("run id");
    assert_eq!(ai["client_msg_id"], run_id.to_string());
    let run = app
        .get(&format!("{base}/runs/{run_id}"), Some(&owner.token))
        .await;
    assert_eq!(run.status, StatusCode::OK, "{}", run.body);
    assert_eq!(run.body["status"], "succeeded");
    assert_eq!(run.body["model"], "fake-cli-model");
    assert_eq!(run.body["prompt_tokens"], 7);
    assert_eq!(run.body["completion_tokens"], 5);

    let events = app
        .get(&format!("{base}/runs/{run_id}/events"), Some(&owner.token))
        .await;
    let kinds: Vec<&str> = events
        .arr("items")
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    for expected in [
        "thought",
        "llm_request",
        "llm_response",
        "tool_call",
        "tool_result",
        "final",
    ] {
        assert!(kinds.contains(&expected), "missing {expected} in {kinds:?}");
    }
    let thought = events
        .arr("items")
        .iter()
        .find(|e| e["kind"] == "thought")
        .unwrap();
    assert_eq!(thought["payload"]["text"], "thinking in fake cli");
    let tool_call = events
        .arr("items")
        .iter()
        .find(|e| e["kind"] == "tool_call")
        .unwrap();
    assert_eq!(tool_call["payload"]["tool"], "memory_search");
    assert_eq!(tool_call["payload"]["args"]["query"], "tea");
    // Events carry no provider key or DB secret.
    let serialized = serde_json::to_string(&events.body).unwrap();
    for forbidden in ["sk-", "postgres://", "JWT_SECRET", "DATABASE_URL"] {
        assert!(
            !serialized.contains(forbidden),
            "run events leaked {forbidden}: {serialized}"
        );
    }
    let _ = (owner, Utc::now(), MemorySource::Ai);
}
