//! Regression coverage for the 0.1.8 acceptance fixes:
//! - OD-08 group mute blocks AI replies + impersonation (and unmute restores)
//! - empty text + invalid attachment does not livelock; stale attempts bounded
//! - workspace symlink TOCTOU fixed via openat O_NOFOLLOW traversal
//! - MIME extension edge case, attachment orphan cleanup/cap.

mod common;

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use chrono::Utc;
use common::*;
use serde_json::json;
use tokio::sync::Semaphore;
use uuid::Uuid;

use zakchat_server::config::Config;
use zakchat_server::models::virtual_contact::{VcTrigger, VcTriggerStatus};
use zakchat_server::services::reply::{
    ReplyAttachmentSpec, ReplyContext, ReplyEngine, ReplyEngineError, ReplyGeneration,
    StubReplyEngine,
};
use zakchat_server::workers::ReplyWorker;

type MockS3Store = Arc<Mutex<HashMap<String, Vec<u8>>>>;

async fn s3_handler(
    State(store): State<MockS3Store>,
    method: Method,
    uri: Uri,
    body: Bytes,
) -> Response {
    let key = uri.path().to_string();
    match method {
        Method::PUT => {
            store.lock().unwrap().insert(key, body.to_vec());
            (StatusCode::OK, "ok").into_response()
        }
        Method::GET | Method::HEAD => {
            let data = store.lock().unwrap().get(&key).cloned();
            match data {
                Some(bytes) => (StatusCode::OK, bytes).into_response(),
                None => (StatusCode::NOT_FOUND, "missing").into_response(),
            }
        }
        _ => StatusCode::METHOD_NOT_ALLOWED.into_response(),
    }
}

async fn spawn_s3() -> String {
    let store: MockS3Store = Arc::new(Mutex::new(HashMap::new()));
    let router = Router::new().fallback(any(s3_handler)).with_state(store);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    format!("http://{addr}")
}

struct ScriptEngine {
    calls: Arc<AtomicUsize>,
    content: String,
    attachments: Vec<ReplyAttachmentSpec>,
    entered: Option<Arc<Semaphore>>,
    release: Option<Arc<Semaphore>>,
}

#[async_trait::async_trait]
impl ReplyEngine for ScriptEngine {
    async fn generate_reply(
        &self,
        _context: ReplyContext,
    ) -> Result<ReplyGeneration, ReplyEngineError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(entered) = &self.entered {
            entered.add_permits(1);
        }
        if let Some(release) = &self.release {
            let _ = release.acquire().await;
        }
        Ok(ReplyGeneration::Reply {
            content: self.content.clone(),
            attachments: self.attachments.clone(),
        })
    }
}

async fn setup_group(app: &TestApp, tag: &str) -> (TestUser, TestUser, String, String, String) {
    let owner = user(app, &format!("{tag}_owner"), "Owner").await;
    let friend = user(app, &format!("{tag}_friend"), "Friend").await;
    let contact_id = create_virtual(app, &owner, "Mochi").await;
    let group = app
        .post(
            "/api/v1/groups",
            Some(&owner.token),
            Some(json!({"name": "MuteRoom", "member_ids": [friend.id, contact_id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let group_id = group.body["id"].as_str().unwrap().to_string();
    let conv = group.body["conversation_id"].as_str().unwrap().to_string();
    (owner, friend, contact_id, group_id, conv)
}

async fn send_mention(
    app: &TestApp,
    token: &str,
    conv_id: &str,
    contact_id: &str,
    text: &str,
) -> TestResponse {
    app.post(
        &format!("/api/v1/conversations/{conv_id}/messages"),
        Some(token),
        Some(json!({
            "client_msg_id": Uuid::new_v4().to_string(),
            "content_type": "text",
            "content": text,
            "mentions": [contact_id]
        })),
    )
    .await
}

#[tokio::test]
async fn muted_vc_blocks_ai_reply_and_impersonation_and_null_unmute_restores() {
    let calls = Arc::new(AtomicUsize::new(0));
    let engine = ScriptEngine {
        calls: calls.clone(),
        content: "hi from ai".into(),
        attachments: vec![],
        entered: None,
        release: None,
    };
    let app = build_test_app_with(
        Config::for_tests(),
        Arc::new(engine) as Arc<dyn ReplyEngine>,
        None,
        None,
    )
    .await;
    let (owner, friend, contact_id, group_id, conv) = setup_group(&app, "mute").await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    // Mute the virtual contact until 2030.
    let mute = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{contact_id}"),
            Some(&owner.token),
            json!({"muted_until": "2030-01-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(mute.status, StatusCode::OK, "{}", mute.body);
    assert_eq!(mute.body["muted_until"], "2030-01-01T00:00:00Z");

    // Mention triggers a skipped (muted) trigger and never calls the model.
    let sent = send_mention(&app, &owner.token, &conv, &contact_id, "@mochi hi").await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(Uuid::parse_str(&contact_id).unwrap(), 10)
        .await
        .unwrap();
    let last = triggers.first().expect("trigger row");
    assert_eq!(last.status, VcTriggerStatus::Skipped);
    assert_eq!(last.skip_reason.as_deref(), Some("muted"));
    let worker = ReplyWorker::with_tuning(app.state.clone(), "mute-w", 10, 2, 60);
    assert_eq!(worker.run_once().await.unwrap(), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 0);

    // Impersonation (text and image) of the muted contact is rejected.
    let imp = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv,
                "content_type": "text",
                "content": "should fail"
            })),
        )
        .await;
    assert_error(&imp, StatusCode::FORBIDDEN, "muted");
    let img = upload_ready(&app, &owner.token, "chat_image", "m.png", "image/png").await;
    let imp_img = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv,
                "content_type": "image",
                "attachment_ids": [img]
            })),
        )
        .await;
    assert_error(&imp_img, StatusCode::FORBIDDEN, "muted");

    // Null lifts the mute explicitly; mention now gets an AI reply.
    let unmute = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{contact_id}"),
            Some(&owner.token),
            json!({"muted_until": null}),
        )
        .await;
    assert_eq!(unmute.status, StatusCode::OK, "{}", unmute.body);
    assert!(unmute.body["muted_until"].is_null());
    let sent2 = send_mention(&app, &owner.token, &conv, &contact_id, "@mochi again").await;
    assert_eq!(sent2.status, StatusCode::CREATED, "{}", sent2.body);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(
        history
            .arr("items")
            .iter()
            .filter(|m| m["source"] == "ai")
            .count(),
        1,
        "{}",
        history.body
    );

    // A queued trigger whose contact gets muted before the worker runs is
    // skipped at trigger validation (model is not called).
    let sent3 = send_mention(&app, &owner.token, &conv, &contact_id, "@mochi queued").await;
    assert_eq!(sent3.status, StatusCode::CREATED, "{}", sent3.body);
    let mute_again = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{contact_id}"),
            Some(&owner.token),
            json!({"muted_until": "2031-01-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(mute_again.status, StatusCode::OK);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "muted queued trigger skipped"
    );
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(Uuid::parse_str(&contact_id).unwrap(), 20)
        .await
        .unwrap();
    assert!(triggers
        .iter()
        .any(|t| t.skip_reason.as_deref() == Some("muted")));

    // Muted creator (owner) is also blocked in a group owned by another user.
    let group2 = app
        .post(
            "/api/v1/groups",
            Some(&friend.token),
            Some(json!({"name": "OtherRoom", "member_ids": [owner.id, contact_id]})),
        )
        .await;
    assert_eq!(group2.status, StatusCode::CREATED, "{}", group2.body);
    let gid2 = group2.body["id"].as_str().unwrap().to_string();
    let conv2 = group2.body["conversation_id"].as_str().unwrap().to_string();
    // Lift contact mute first, then mute the owner in group2.
    let _ = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{contact_id}"),
            Some(&owner.token),
            json!({"muted_until": null}),
        )
        .await;
    let mute_owner = app
        .patch(
            &format!("/api/v1/groups/{gid2}/members/{}", owner.id),
            Some(&friend.token),
            json!({"muted_until": "2030-06-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(mute_owner.status, StatusCode::OK, "{}", mute_owner.body);
    let imp_muted_owner = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": conv2,
                "content_type": "text",
                "content": "owner muted"
            })),
        )
        .await;
    assert_error(&imp_muted_owner, StatusCode::FORBIDDEN, "muted");
}

#[tokio::test]
async fn mute_during_engine_run_cancels_writeback() {
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(Semaphore::new(0));
    let release = Arc::new(Semaphore::new(0));
    let engine = ScriptEngine {
        calls: calls.clone(),
        content: "late reply".into(),
        attachments: vec![],
        entered: Some(entered.clone()),
        release: Some(release.clone()),
    };
    let app = build_test_app_with(
        Config::for_tests(),
        Arc::new(engine) as Arc<dyn ReplyEngine>,
        None,
        None,
    )
    .await;
    let (owner, friend, contact_id, group_id, conv) = setup_group(&app, "mute_run").await;
    let sent = send_mention(&app, &owner.token, &conv, &contact_id, "@mochi run").await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);

    let worker = ReplyWorker::with_tuning(app.state.clone(), "mute-run-w", 10, 2, 60);
    let worker_task = tokio::spawn(async move { worker.run_once().await });
    // Wait until the engine is invoked, then mute the contact before writeback.
    tokio::time::timeout(Duration::from_secs(5), entered.acquire())
        .await
        .expect("engine entered")
        .unwrap()
        .forget();
    let mute = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{contact_id}"),
            Some(&owner.token),
            json!({"muted_until": "2030-01-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(mute.status, StatusCode::OK, "{}", mute.body);
    release.add_permits(1);
    let processed = worker_task.await.unwrap().unwrap();
    assert_eq!(processed, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    let history = app
        .get(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(
        history
            .arr("items")
            .iter()
            .filter(|m| m["source"] == "ai")
            .count(),
        0,
        "muted writeback must be cancelled: {}",
        history.body
    );
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(Uuid::parse_str(&contact_id).unwrap(), 10)
        .await
        .unwrap();
    let t = triggers.first().unwrap();
    assert_eq!(t.status, VcTriggerStatus::Cancelled);
    assert_eq!(t.error_code.as_deref(), Some("muted"));
}

#[tokio::test]
async fn empty_text_invalid_attachment_no_livelock_and_stale_attempts_fail() {
    let calls = Arc::new(AtomicUsize::new(0));
    let engine = ScriptEngine {
        calls: calls.clone(),
        content: String::new(),
        attachments: vec![ReplyAttachmentSpec::from_path("does/not/exist.png")],
        entered: None,
        release: None,
    };
    let app = build_test_app_with(
        Config::for_tests(),
        Arc::new(engine) as Arc<dyn ReplyEngine>,
        None,
        None,
    )
    .await;
    let owner = user(&app, "live_owner", "Owner").await;
    let friend = user(&app, "live_friend", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let (conv, _) = start_direct(&app, &friend, &contact_id).await;
    let sent = send_text(&app, &friend.token, &conv, "hi").await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);

    let worker = ReplyWorker::with_tuning(app.state.clone(), "live-w", 10, 1, 60);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    let history = app
        .get(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(
        history
            .arr("items")
            .iter()
            .filter(|m| m["source"] == "ai")
            .count(),
        0,
        "{}",
        history.body
    );
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(Uuid::parse_str(&contact_id).unwrap(), 10)
        .await
        .unwrap();
    let t = triggers.first().unwrap();
    assert_eq!(t.status, VcTriggerStatus::Skipped);
    assert_eq!(t.skip_reason.as_deref(), Some("empty_reply"));

    // Advancing past the lock timeout must not reclaim the trigger or call the
    // model again (max_attempts=1).
    let later = Utc::now() + chrono::Duration::seconds(600);
    assert_eq!(worker.run_once_at(later).await.unwrap(), 0);
    assert_eq!(calls.load(Ordering::SeqCst), 1);

    // Stale `running` trigger whose attempt is already >= max_attempts is
    // failed by claim_triggers instead of being reclaimed.
    let stale_id = Uuid::new_v4();
    let trigger = VcTrigger {
        id: stale_id,
        contact_id: Uuid::parse_str(&contact_id).unwrap(),
        conversation_id: Uuid::parse_str(&conv).unwrap(),
        group_id: None,
        trigger_message_id: Uuid::new_v4(),
        sender_id: Uuid::parse_str(&friend.id).unwrap(),
        status: VcTriggerStatus::Running,
        skip_reason: None,
        run_id: None,
        attempt: 1,
        error_code: None,
        available_at: Utc::now() - chrono::Duration::seconds(1200),
        created_at: Utc::now() - chrono::Duration::seconds(1200),
        updated_at: Utc::now() - chrono::Duration::seconds(1200),
    };
    app.state
        .repos
        .virtual_contacts
        .insert_trigger(trigger)
        .await
        .unwrap();
    let claimed = app
        .state
        .repos
        .virtual_contacts
        .claim_triggers(10, later, later - chrono::Duration::seconds(60), 1)
        .await
        .unwrap();
    assert!(claimed.is_empty());
    let triggers = app
        .state
        .repos
        .virtual_contacts
        .list_triggers_for_contact(Uuid::parse_str(&contact_id).unwrap(), 10)
        .await
        .unwrap();
    let stale = triggers.iter().find(|t| t.id == stale_id).unwrap();
    assert_eq!(stale.status, VcTriggerStatus::Failed);
    assert_eq!(stale.error_code.as_deref(), Some("max_attempts_exceeded"));
}

async fn workspace_app() -> (TestApp, TestUser, String, Uuid) {
    let mock_s3 = spawn_s3().await;
    let mut config = Config::for_tests();
    config.workspace_root = std::env::temp_dir()
        .join(format!("zakchat-accept-ws-{}", Uuid::new_v4()))
        .to_string_lossy()
        .to_string();
    config.s3.endpoint = mock_s3.clone();
    config.s3.internal_endpoint = Some(mock_s3);
    let app = build_test_app_with(config, Arc::new(StubReplyEngine), None, None).await;
    let owner = user(&app, "ws_owner", "Owner").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    (app, owner, contact_id, contact_uuid)
}

#[tokio::test]
async fn workspace_symlink_toctou_and_mime_edges_and_orphan_cleanup() {
    let (app, _owner, _contact_id, contact_uuid) = workspace_app().await;
    let workspace = app.state.workspace.clone();
    let read_file = |rel: &'static str| {
        let store = workspace.clone();
        move || store.read_file(contact_uuid, rel)
    };

    // Extensionless name "png"/"pdf" must not be misclassified by suffix.
    for (name, expected_mime, expected_purpose) in [
        ("png", "application/octet-stream", "chat_file"),
        ("pdf", "application/octet-stream", "chat_file"),
        ("real.png", "image/png", "chat_image"),
    ] {
        let w = app.state.workspace.execute_tool(
            contact_uuid,
            "workspace_write",
            &json!({"path": name, "content": "x"}),
        );
        assert_eq!(w["ok"], true, "{w}");
        let att = zakchat_server::services::reply_media::publish_workspace_file(
            &app.state,
            contact_uuid,
            name,
            None,
        )
        .await
        .unwrap();
        assert_eq!(att.mime_type, expected_mime, "name={name}");
        assert_eq!(att.purpose.as_str(), expected_purpose, "name={name}");
    }
    // Cleanup orphans (all three unpublished attachments are unlinked).
    let cleaned = zakchat_server::services::reply_media::cleanup_unlinked_attachments(
        &app.state,
        contact_uuid,
        None,
    )
    .await;
    assert_eq!(cleaned, 3);
    let again = zakchat_server::services::reply_media::cleanup_unlinked_attachments(
        &app.state,
        contact_uuid,
        None,
    )
    .await;
    assert_eq!(again, 0);

    // Build an outside directory with a secret host file.
    let outside = std::env::temp_dir().join(format!("zakchat-outside-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), b"HOST-SECRET").unwrap();
    let root = app.state.workspace.contact_dir(contact_uuid);
    std::fs::create_dir_all(&root).unwrap();
    // Intermediate directory symlink is rejected by openat(O_NOFOLLOW).
    std::os::unix::fs::symlink(&outside, root.join("linkdir")).unwrap();
    assert!(read_file("linkdir/secret.txt")().is_err());
    let via_tool = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_read",
        &json!({"path": "linkdir/secret.txt"}),
    );
    assert_eq!(via_tool["ok"], false, "{via_tool}");
    // Final symlink is rejected too.
    std::os::unix::fs::symlink(outside.join("secret.txt"), root.join("linkfile.txt")).unwrap();
    assert!(read_file("linkfile.txt")().is_err());
    // Absolute / traversal / NUL / backslash / trash paths rejected.
    for bad in [
        "/etc/passwd",
        "../x",
        "a/../../x",
        "sub\\x",
        "a\0b",
        ".trash/x",
    ] {
        let store = app.state.workspace.clone();
        let res = store.read_file(contact_uuid, bad);
        assert!(res.is_err(), "bad path {bad:?} must be rejected");
    }

    // Race simulation: attacker toggles `race` between a symlink to the outside
    // directory and absence while the reader loops. Safe openat traversal must
    // never read the host secret.
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let root_attack = root.clone();
    let outside_attack = outside.clone();
    let stop_attack = stop.clone();
    let attacker = std::thread::spawn(move || {
        let race = root_attack.join("race");
        while !stop_attack.load(Ordering::SeqCst) {
            let _ = std::os::unix::fs::symlink(&outside_attack, &race);
            let _ = std::fs::remove_file(&race);
        }
    });
    let mut leaks = 0usize;
    for _ in 0..400 {
        let store = app.state.workspace.clone();
        if let Ok(file) = store.read_file(contact_uuid, "race/secret.txt") {
            if file.bytes == b"HOST-SECRET" {
                leaks += 1;
            }
        }
        let res = store.execute_tool(
            contact_uuid,
            "workspace_read",
            &json!({"path": "race/secret.txt"}),
        );
        if res["ok"] == true
            && res
                .pointer("/output/content")
                .and_then(|v| v.as_str())
                .map(|s| s.contains("HOST-SECRET"))
                .unwrap_or(false)
        {
            leaks += 1;
        }
        std::thread::yield_now();
    }
    stop.store(true, Ordering::SeqCst);
    attacker.join().unwrap();
    assert_eq!(leaks, 0, "TOCTOU leaked host file");

    let _ = std::fs::remove_dir_all(&app.state.config.workspace_root);
    let _ = std::fs::remove_dir_all(&outside);
}
