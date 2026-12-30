//! R2-1 concurrency / idempotency regression coverage for
//! `POST /api/v1/media/uploads/{id}/complete`.
//!
//! Two in-flight completes for the same pending upload must never let the
//! loser delete a row or object that another request already completed: the
//! attachment stays `ready`, the winner's immutable final object survives,
//! the stable content URL keeps serving the original bytes and no orphan
//! objects are left behind.

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use bytes::Bytes;
use common::*;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::sync::Notify;
use tower::ServiceExt;
use uuid::Uuid;

use zakchat_server::config::Config;
use zakchat_server::error::AppResult;
use zakchat_server::models::attachment::{
    Attachment, AttachmentPurpose, AttachmentStatus, CompleteAttachmentParams,
};
use zakchat_server::realtime::{HubTransport, RealtimeTransport, WsHub};
use zakchat_server::repos::{AttachmentRepo, Repos};
use zakchat_server::routes::build_router;
use zakchat_server::runtime::build_execution_runtime_with;
use zakchat_server::services::mail::build_email_sender;
use zakchat_server::services::reply::{StubReplyEngine, ToolRegistry};
use zakchat_server::state::AppState;
use zakchat_server::storage::{
    ObjectBody, ObjectMeta, ObjectStorage, PresignedRequest, S3Presigner,
};

const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\ncomplete-race-regression-bytes";

fn app_config(mock_s3: &str) -> Config {
    let mut config = Config::for_tests();
    config.s3.endpoint = mock_s3.to_string();
    config.s3.internal_endpoint = Some(mock_s3.to_string());
    config.workspace_root = std::env::temp_dir()
        .join(format!("zakchat-media-race-{}", Uuid::new_v4()))
        .to_string_lossy()
        .to_string();
    config.reply_debounce_ms = 0;
    config
}

/// Mock S3 path (`/{bucket}/{key}`) for a presigned URL or raw key.
fn s3_key(upload_url: &str) -> String {
    let after_scheme = upload_url
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or(upload_url);
    let path = after_scheme
        .split_once('/')
        .map(|(_, rest)| rest)
        .unwrap_or("");
    format!("/{}", path.split('?').next().unwrap_or(""))
}

fn path_and_query(url: &str) -> &str {
    url.strip_prefix("http://localhost:8080")
        .expect("stable media URL must use PUBLIC_BASE_URL origin")
}

async fn raw_request(
    app: &TestApp,
    method: Method,
    uri: &str,
    token: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let resp = app
        .router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = resp.status();
    let headers = resp.headers().clone();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

async fn create_slot(
    app: &TestApp,
    token: &str,
    purpose: &str,
    filename: &str,
    mime: &str,
    size_bytes: i64,
) -> (String, String, Vec<Value>) {
    let created = app
        .post(
            "/api/v1/media/uploads",
            Some(token),
            Some(json!({
                "purpose": purpose,
                "filename": filename,
                "mime_type": mime,
                "size_bytes": size_bytes
            })),
        )
        .await;
    assert_eq!(
        created.status,
        StatusCode::CREATED,
        "create upload failed: {}",
        created.body
    );
    (
        created.body["attachment_id"].as_str().unwrap().to_string(),
        created.str("upload_url").to_string(),
        created.arr("headers").clone(),
    )
}

async fn complete_req(app: &TestApp, token: &str, att_id: &str) -> (StatusCode, Value) {
    let resp = app
        .post(
            &format!("/api/v1/media/uploads/{att_id}/complete"),
            Some(token),
            Some(json!({})),
        )
        .await;
    (resp.status, resp.body)
}

async fn find_row(app: &TestApp, id: &str) -> Attachment {
    app.state
        .repos
        .attachments
        .find(Uuid::parse_str(id).unwrap())
        .await
        .expect("find attachment")
        .expect("attachment row")
}

async fn build_app_custom(
    config: Config,
    repos: Repos,
    storage: Arc<dyn ObjectStorage>,
) -> TestApp {
    let runtime = build_execution_runtime_with(&config, &repos, None).expect("runtime");
    let ws_hub = Arc::new(WsHub::new());
    let realtime: Arc<dyn RealtimeTransport> = Arc::new(HubTransport::new(ws_hub.clone()));
    let email_sender = build_email_sender(&config);
    let state = Arc::new(AppState::new(
        config,
        repos,
        None,
        storage,
        realtime,
        ws_hub,
        Arc::new(StubReplyEngine),
        Arc::new(ToolRegistry::default()),
        runtime.sandbox_orchestrator,
        runtime.vc_queue,
        runtime.contact_lock,
        runtime.sandbox_jwt,
        email_sender,
    ));
    let router = build_router(state.clone());
    TestApp { state, router }
}

/// Delegating storage wrapper that lets two concurrent copies invert their
/// natural order: the first copy waits until the second copy exists, and the
/// second copy waits until the first request deletes the temporary key.
struct RaceStorage {
    inner: Arc<dyn ObjectStorage>,
    copy_calls: Mutex<usize>,
    copy2_arrived: Notify,
    first_delete: Notify,
    saw_first_delete: AtomicBool,
}

#[async_trait]
impl ObjectStorage for RaceStorage {
    fn presign_put(
        &self,
        bucket: &str,
        key: &str,
        expires_in_secs: u64,
    ) -> AppResult<PresignedRequest> {
        self.inner.presign_put(bucket, key, expires_in_secs)
    }
    fn presign_get(
        &self,
        bucket: &str,
        key: &str,
        expires_in_secs: u64,
    ) -> AppResult<PresignedRequest> {
        self.inner.presign_get(bucket, key, expires_in_secs)
    }
    async fn get_object(&self, bucket: &str, key: &str) -> AppResult<ObjectBody> {
        self.inner.get_object(bucket, key).await
    }
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        content_type: &str,
        bytes: Bytes,
    ) -> AppResult<()> {
        self.inner
            .put_object(bucket, key, content_type, bytes)
            .await
    }
    async fn copy_object(&self, bucket: &str, source_key: &str, dest_key: &str) -> AppResult<bool> {
        let n = {
            let mut g = self.copy_calls.lock().unwrap();
            *g += 1;
            *g
        };
        match n {
            1 => {
                // Wait until the second request also reached copy (both have
                // already observed status = pending).
                let _ = tokio::time::timeout(Duration::from_secs(5), self.copy2_arrived.notified())
                    .await;
                self.inner.copy_object(bucket, source_key, dest_key).await
            }
            2 => {
                self.copy2_arrived.notify_one();
                // Wait until the first request completed and deleted its
                // temporary key, so this copy sees a missing source.
                let _ = tokio::time::timeout(Duration::from_secs(5), self.first_delete.notified())
                    .await;
                self.inner.copy_object(bucket, source_key, dest_key).await
            }
            _ => self.inner.copy_object(bucket, source_key, dest_key).await,
        }
    }
    async fn head_object(&self, bucket: &str, key: &str) -> AppResult<Option<ObjectMeta>> {
        self.inner.head_object(bucket, key).await
    }
    async fn delete_object(&self, bucket: &str, key: &str) -> AppResult<()> {
        if !key.contains("/final/") && !self.saw_first_delete.swap(true, Ordering::SeqCst) {
            self.first_delete.notify_one();
        }
        self.inner.delete_object(bucket, key).await
    }
}

/// Delegating storage wrapper for the validation-failure race: the first copy
/// completes normally (winner), while the second request's copied final key
/// reports mismatched metadata and is only returned after the winner has
/// switched the row to `ready` and deleted the temporary key.
struct ValidationRaceStorage {
    inner: Arc<dyn ObjectStorage>,
    temp_key: Mutex<Option<String>>,
    declared_size: u64,
    copy_calls: Mutex<usize>,
    first_final_key: Mutex<Option<String>>,
    bad_final_key: Mutex<Option<String>>,
    second_copy_done: Notify,
    temp_deleted: Notify,
    saw_temp_delete: AtomicBool,
}

impl ValidationRaceStorage {
    fn set_temp_key(&self, key: &str) {
        *self.temp_key.lock().unwrap() = Some(key.to_string());
    }
    fn first_final_key(&self) -> Option<String> {
        self.first_final_key.lock().unwrap().clone()
    }
    fn bad_final_key(&self) -> Option<String> {
        self.bad_final_key.lock().unwrap().clone()
    }
}

#[async_trait]
impl ObjectStorage for ValidationRaceStorage {
    fn presign_put(
        &self,
        bucket: &str,
        key: &str,
        expires_in_secs: u64,
    ) -> AppResult<PresignedRequest> {
        self.inner.presign_put(bucket, key, expires_in_secs)
    }
    fn presign_get(
        &self,
        bucket: &str,
        key: &str,
        expires_in_secs: u64,
    ) -> AppResult<PresignedRequest> {
        self.inner.presign_get(bucket, key, expires_in_secs)
    }
    async fn get_object(&self, bucket: &str, key: &str) -> AppResult<ObjectBody> {
        self.inner.get_object(bucket, key).await
    }
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        content_type: &str,
        bytes: Bytes,
    ) -> AppResult<()> {
        self.inner
            .put_object(bucket, key, content_type, bytes)
            .await
    }
    async fn copy_object(&self, bucket: &str, source_key: &str, dest_key: &str) -> AppResult<bool> {
        let n = {
            let mut g = self.copy_calls.lock().unwrap();
            *g += 1;
            *g
        };
        match n {
            1 => {
                *self.first_final_key.lock().unwrap() = Some(dest_key.to_string());
                // Let the second request copy while the temporary key still
                // exists, then perform the winning copy.
                let _ =
                    tokio::time::timeout(Duration::from_secs(5), self.second_copy_done.notified())
                        .await;
                self.inner.copy_object(bucket, source_key, dest_key).await
            }
            2 => {
                *self.bad_final_key.lock().unwrap() = Some(dest_key.to_string());
                let result = self.inner.copy_object(bucket, source_key, dest_key).await;
                self.second_copy_done.notify_one();
                result
            }
            _ => self.inner.copy_object(bucket, source_key, dest_key).await,
        }
    }
    async fn head_object(&self, bucket: &str, key: &str) -> AppResult<Option<ObjectMeta>> {
        let is_bad = {
            let guard = self.bad_final_key.lock().unwrap();
            guard.as_deref() == Some(key)
        };
        if is_bad {
            // Report invalid metadata only once the winner is committed and
            // has deleted the temporary key.
            let _ =
                tokio::time::timeout(Duration::from_secs(5), self.temp_deleted.notified()).await;
            return Ok(Some(ObjectMeta {
                content_length: Some(self.declared_size + 1),
                content_type: Some("image/png".to_string()),
            }));
        }
        self.inner.head_object(bucket, key).await
    }
    async fn delete_object(&self, bucket: &str, key: &str) -> AppResult<()> {
        let is_temp = {
            let guard = self.temp_key.lock().unwrap();
            guard.as_deref() == Some(key)
        };
        if is_temp && !self.saw_temp_delete.swap(true, Ordering::SeqCst) {
            self.temp_deleted.notify_one();
        }
        self.inner.delete_object(bucket, key).await
    }
}

/// Delegating storage wrapper that counts server-side copy calls.
struct CountingStorage {
    inner: Arc<dyn ObjectStorage>,
    copies: AtomicUsize,
}

#[async_trait]
impl ObjectStorage for CountingStorage {
    fn presign_put(
        &self,
        bucket: &str,
        key: &str,
        expires_in_secs: u64,
    ) -> AppResult<PresignedRequest> {
        self.inner.presign_put(bucket, key, expires_in_secs)
    }
    fn presign_get(
        &self,
        bucket: &str,
        key: &str,
        expires_in_secs: u64,
    ) -> AppResult<PresignedRequest> {
        self.inner.presign_get(bucket, key, expires_in_secs)
    }
    async fn get_object(&self, bucket: &str, key: &str) -> AppResult<ObjectBody> {
        self.inner.get_object(bucket, key).await
    }
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        content_type: &str,
        bytes: Bytes,
    ) -> AppResult<()> {
        self.inner
            .put_object(bucket, key, content_type, bytes)
            .await
    }
    async fn copy_object(&self, bucket: &str, source_key: &str, dest_key: &str) -> AppResult<bool> {
        self.copies.fetch_add(1, Ordering::SeqCst);
        self.inner.copy_object(bucket, source_key, dest_key).await
    }
    async fn head_object(&self, bucket: &str, key: &str) -> AppResult<Option<ObjectMeta>> {
        self.inner.head_object(bucket, key).await
    }
    async fn delete_object(&self, bucket: &str, key: &str) -> AppResult<()> {
        self.inner.delete_object(bucket, key).await
    }
}

/// Delegating repository wrapper that can serve one synthetic stale `pending`
/// snapshot to `find` (or a stale list to `list_expired_pending`) to simulate a
/// request whose initial read happened before a concurrent winner committed.
struct StaleFindRepo {
    inner: Arc<dyn AttachmentRepo>,
    stale_find: Mutex<Option<Attachment>>,
    stale_expired: Mutex<Option<Vec<Attachment>>>,
}

impl StaleFindRepo {
    fn new(inner: Arc<dyn AttachmentRepo>) -> Self {
        Self {
            inner,
            stale_find: Mutex::new(None),
            stale_expired: Mutex::new(None),
        }
    }
    fn inject_find(&self, snapshot: Attachment) {
        *self.stale_find.lock().unwrap() = Some(snapshot);
    }
    fn inject_expired_pending(&self, snapshot: Vec<Attachment>) {
        *self.stale_expired.lock().unwrap() = Some(snapshot);
    }
}

#[async_trait]
impl AttachmentRepo for StaleFindRepo {
    async fn create(&self, attachment: Attachment) -> AppResult<Attachment> {
        self.inner.create(attachment).await
    }
    async fn find(&self, id: Uuid) -> AppResult<Option<Attachment>> {
        if let Some(snapshot) = self.stale_find.lock().unwrap().take() {
            if snapshot.id == id {
                return Ok(Some(snapshot));
            }
        }
        self.inner.find(id).await
    }
    async fn find_many(&self, ids: &[Uuid]) -> AppResult<Vec<Attachment>> {
        self.inner.find_many(ids).await
    }
    async fn list_by_uploader(&self, uploader_id: Uuid) -> AppResult<Vec<Attachment>> {
        self.inner.list_by_uploader(uploader_id).await
    }
    async fn complete(&self, params: CompleteAttachmentParams) -> AppResult<Option<Attachment>> {
        self.inner.complete(params).await
    }
    async fn mark_deleted(
        &self,
        id: Uuid,
        now: chrono::DateTime<chrono::Utc>,
    ) -> AppResult<Option<Attachment>> {
        self.inner.mark_deleted(id, now).await
    }
    async fn mark_deleted_if_pending(
        &self,
        id: Uuid,
        now: chrono::DateTime<chrono::Utc>,
    ) -> AppResult<Option<Attachment>> {
        self.inner.mark_deleted_if_pending(id, now).await
    }
    async fn is_linked(&self, id: Uuid) -> AppResult<bool> {
        self.inner.is_linked(id).await
    }
    async fn is_visible_to_user(&self, attachment_id: Uuid, user_id: Uuid) -> AppResult<bool> {
        self.inner.is_visible_to_user(attachment_id, user_id).await
    }
    async fn is_revoked_by_message(&self, attachment_id: Uuid) -> AppResult<bool> {
        self.inner.is_revoked_by_message(attachment_id).await
    }
    async fn list_expired_pending(
        &self,
        created_before: chrono::DateTime<chrono::Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        if let Some(snapshot) = self.stale_expired.lock().unwrap().take() {
            return Ok(snapshot);
        }
        self.inner.list_expired_pending(created_before, limit).await
    }
    async fn list_unlinked_ready_message_attachments(
        &self,
        created_before: chrono::DateTime<chrono::Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        self.inner
            .list_unlinked_ready_message_attachments(created_before, limit)
            .await
    }
    async fn list_unlinked_ready_aux_attachments(
        &self,
        created_before: chrono::DateTime<chrono::Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        self.inner
            .list_unlinked_ready_aux_attachments(created_before, limit)
            .await
    }
    async fn list_non_pending_attachments_created_before(
        &self,
        created_before: chrono::DateTime<chrono::Utc>,
        limit: i64,
    ) -> AppResult<Vec<Attachment>> {
        self.inner
            .list_non_pending_attachments_created_before(created_before, limit)
            .await
    }
}

// ---------------------------------------------------------------------------
// 1) Copy returns Ok(false) (winner already deleted the temporary key):
//    the losing request must re-read the row and return the idempotent view.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn concurrent_complete_race_keeps_ready_attachment_and_final_object() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let cfg = app_config(&mock_url);
    let inner: Arc<dyn ObjectStorage> =
        Arc::new(S3Presigner::from_config(&cfg.s3).expect("presigner"));
    let race = Arc::new(RaceStorage {
        inner,
        copy_calls: Mutex::new(0),
        copy2_arrived: Notify::new(),
        first_delete: Notify::new(),
        saw_first_delete: AtomicBool::new(false),
    });
    let app = build_app_custom(cfg, Repos::memory(), race.clone()).await;
    let alice = user(&app, "race_alice", "Alice").await;

    let (att_id, upload_url, headers) = create_slot(
        &app,
        &alice.token,
        "chat_image",
        "race.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    let temp_key = s3_key(&upload_url);
    put_object_bytes(&upload_url, &headers, PNG_HEADER).await;
    assert!(mock.contains(&temp_key));
    let row_before = find_row(&app, &att_id).await;
    assert_eq!(row_before.status, AttachmentStatus::Pending);

    let (r1, r2) = tokio::join!(
        complete_req(&app, &alice.token, &att_id),
        complete_req(&app, &alice.token, &att_id),
    );
    assert_eq!(r1.0, StatusCode::OK, "first complete: {}", r1.1);
    assert_eq!(
        r2.0,
        StatusCode::OK,
        "concurrent duplicate complete must be idempotent, not delete the ready row: {}",
        r2.1
    );
    assert_eq!(r1.1["id"], att_id);
    assert_eq!(r2.1["id"], att_id);
    assert_eq!(r1.1["url"], r2.1["url"]);

    let row = find_row(&app, &att_id).await;
    assert_eq!(row.status, AttachmentStatus::Ready, "row must stay ready");
    assert!(
        row.object_key.contains(&format!("/{att_id}/final/")),
        "row must point at the immutable final key: {}",
        row.object_key
    );
    let final_key = format!("/{}/{}", row.bucket, row.object_key);
    assert!(
        mock.contains(&final_key),
        "winner final object must exist: {:?}",
        mock.keys()
    );
    assert!(!mock.contains(&temp_key), "temporary key must be removed");
    assert_eq!(
        mock.len(),
        1,
        "no orphan copies or temporary objects allowed: {:?}",
        mock.keys()
    );
    let stored = mock.get(&final_key).expect("final object");
    assert_eq!(stored.bytes, PNG_HEADER);
    assert_eq!(stored.content_type, "image/png");

    let stable_url = r1.1["url"].as_str().unwrap().to_string();
    let (status, headers_out, bytes) =
        raw_request(&app, Method::GET, path_and_query(&stable_url), None).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "stable URL must serve the completed upload"
    );
    assert_eq!(bytes, PNG_HEADER);
    assert_eq!(
        headers_out
            .get(header::CONTENT_LENGTH)
            .unwrap()
            .to_str()
            .unwrap(),
        PNG_HEADER.len().to_string()
    );

    // A later sequential retry is still idempotent.
    let retry = complete_req(&app, &alice.token, &att_id).await;
    assert_eq!(retry.0, StatusCode::OK, "{}", retry.1);
    assert_eq!(retry.1["url"], r1.1["url"]);
    assert_eq!(mock.len(), 1);
}

// ---------------------------------------------------------------------------
// 2) Burst of overlapping completes without injected delays: exactly one row
//    switch wins, every response is the idempotent 200 view, no orphans.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn burst_concurrent_completes_are_idempotent_and_leave_no_orphans() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let cfg = app_config(&mock_url);
    let storage: Arc<dyn ObjectStorage> =
        Arc::new(S3Presigner::from_config(&cfg.s3).expect("presigner"));
    let app = build_app_custom(cfg, Repos::memory(), storage).await;
    let alice = user(&app, "burst_alice", "Alice").await;

    let (att_id, upload_url, headers) = create_slot(
        &app,
        &alice.token,
        "chat_image",
        "burst.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    let temp_key = s3_key(&upload_url);
    put_object_bytes(&upload_url, &headers, PNG_HEADER).await;

    let (r1, r2, r3, r4) = tokio::join!(
        complete_req(&app, &alice.token, &att_id),
        complete_req(&app, &alice.token, &att_id),
        complete_req(&app, &alice.token, &att_id),
        complete_req(&app, &alice.token, &att_id),
    );
    let results = [r1, r2, r3, r4];
    let first_url = results[0].1["url"].as_str().unwrap().to_string();
    for (idx, (status, body)) in results.iter().enumerate() {
        assert_eq!(*status, StatusCode::OK, "complete #{idx} failed: {body}");
        assert_eq!(body["id"], att_id);
        assert_eq!(
            body["url"].as_str().unwrap(),
            first_url,
            "every concurrent complete must return the winner's view"
        );
    }

    let row = find_row(&app, &att_id).await;
    assert_eq!(row.status, AttachmentStatus::Ready);
    let final_key = format!("/{}/{}", row.bucket, row.object_key);
    assert!(mock.contains(&final_key));
    assert!(!mock.contains(&temp_key));
    assert_eq!(
        mock.len(),
        1,
        "superseded copies must be cleaned up: {:?}",
        mock.keys()
    );
    let (status, _, bytes) = raw_request(&app, Method::GET, path_and_query(&first_url), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, PNG_HEADER);
}

// ---------------------------------------------------------------------------
// 3) Validation-failure race: the losing request copies a valid object but
//    its copied object fails validation after the winner already committed.
//    It must delete only its own copy and return the winner's idempotent view.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn concurrent_validation_failure_race_preserves_winner_final_object() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let cfg = app_config(&mock_url);
    let inner: Arc<dyn ObjectStorage> =
        Arc::new(S3Presigner::from_config(&cfg.s3).expect("presigner"));
    let race = Arc::new(ValidationRaceStorage {
        inner,
        temp_key: Mutex::new(None),
        declared_size: PNG_HEADER.len() as u64,
        copy_calls: Mutex::new(0),
        first_final_key: Mutex::new(None),
        bad_final_key: Mutex::new(None),
        second_copy_done: Notify::new(),
        temp_deleted: Notify::new(),
        saw_temp_delete: AtomicBool::new(false),
    });
    let app = build_app_custom(cfg, Repos::memory(), race.clone()).await;
    let alice = user(&app, "valrace_alice", "Alice").await;

    let (att_id, upload_url, headers) = create_slot(
        &app,
        &alice.token,
        "chat_image",
        "valrace.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    let temp_key = s3_key(&upload_url);
    put_object_bytes(&upload_url, &headers, PNG_HEADER).await;
    let pending = find_row(&app, &att_id).await;
    race.set_temp_key(&pending.object_key);

    let (r1, r2) = tokio::join!(
        complete_req(&app, &alice.token, &att_id),
        complete_req(&app, &alice.token, &att_id),
    );
    assert_eq!(r1.0, StatusCode::OK, "winner complete: {}", r1.1);
    assert_eq!(
        r2.0,
        StatusCode::OK,
        "loser failing validation must return the idempotent ready view: {}",
        r2.1
    );
    assert_eq!(r2.1["url"], r1.1["url"]);

    let row = find_row(&app, &att_id).await;
    assert_eq!(row.status, AttachmentStatus::Ready);
    let winner_final = race.first_final_key().expect("winner copied a final key");
    let loser_final = race.bad_final_key().expect("loser copied a final key");
    assert_ne!(winner_final, loser_final);
    assert_eq!(row.object_key, winner_final);
    let winner_mock_key = format!("/{}/{}", row.bucket, winner_final);
    let loser_mock_key = format!("/{}/{}", row.bucket, loser_final);
    assert!(
        mock.contains(&winner_mock_key),
        "winner final object must survive: {:?}",
        mock.keys()
    );
    assert!(
        !mock.contains(&loser_mock_key),
        "loser copy must be deleted: {:?}",
        mock.keys()
    );
    assert!(!mock.contains(&temp_key));
    assert_eq!(
        mock.len(),
        1,
        "only the winner final object may remain: {:?}",
        mock.keys()
    );
    let stored = mock.get(&winner_mock_key).expect("winner final object");
    assert_eq!(stored.bytes, PNG_HEADER);

    let stable_url = r1.1["url"].as_str().unwrap().to_string();
    let (status, _, bytes) =
        raw_request(&app, Method::GET, path_and_query(&stable_url), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, PNG_HEADER);
}

// ---------------------------------------------------------------------------
// 4) Expired-check race: the request read a pending snapshot, then time passed
//    while a concurrent complete committed. The refusal path must re-read and
//    return the idempotent ready view without deleting the final object.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn expired_check_race_returns_idempotent_ready_view() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let mut cfg = app_config(&mock_url);
    cfg.media_orphan_ttl_secs = 1;
    let mut repos = Repos::memory();
    let stale_repo = Arc::new(StaleFindRepo::new(repos.attachments.clone()));
    repos.attachments = stale_repo.clone();
    let storage: Arc<dyn ObjectStorage> =
        Arc::new(S3Presigner::from_config(&cfg.s3).expect("presigner"));
    let app = build_app_custom(cfg, repos, storage).await;
    let alice = user(&app, "exprace_alice", "Alice").await;

    let (att_id, upload_url, headers) = create_slot(
        &app,
        &alice.token,
        "chat_image",
        "exprace.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    let temp_key = s3_key(&upload_url);
    put_object_bytes(&upload_url, &headers, PNG_HEADER).await;
    let pending = find_row(&app, &att_id).await;
    assert_eq!(pending.status, AttachmentStatus::Pending);

    let first = complete_req(&app, &alice.token, &att_id).await;
    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    let ready = find_row(&app, &att_id).await;
    let final_key = format!("/{}/{}", ready.bucket, ready.object_key);
    assert_eq!(ready.status, AttachmentStatus::Ready);
    assert!(mock.contains(&final_key));

    // Let the pending snapshot age past the 1s orphan TTL, then replay it.
    tokio::time::sleep(Duration::from_millis(2300)).await;
    stale_repo.inject_find(pending);
    let second = complete_req(&app, &alice.token, &att_id).await;
    assert_eq!(
        second.0,
        StatusCode::OK,
        "stale expired snapshot must re-read the ready row: {}",
        second.1
    );
    assert_eq!(second.1["id"], att_id);
    assert_eq!(second.1["url"], first.1["url"]);

    let after = find_row(&app, &att_id).await;
    assert_eq!(after.status, AttachmentStatus::Ready);
    assert_eq!(after.object_key, ready.object_key);
    assert!(
        mock.contains(&final_key),
        "winner final object must survive"
    );
    assert!(!mock.contains(&temp_key));
    assert_eq!(mock.len(), 1, "no orphan objects: {:?}", mock.keys());
    let stable_url = first.1["url"].as_str().unwrap().to_string();
    let (status, _, bytes) =
        raw_request(&app, Method::GET, path_and_query(&stable_url), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, PNG_HEADER);
}

// ---------------------------------------------------------------------------
// 5) Policy-recheck race (stale pending snapshot with a blocked MIME) and
//    deleted-row race (stale pending snapshot after delete -> 409).
// ---------------------------------------------------------------------------
#[tokio::test]
async fn policy_recheck_race_and_deleted_race_return_safe_outcomes() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let cfg = app_config(&mock_url);
    let mut repos = Repos::memory();
    let stale_repo = Arc::new(StaleFindRepo::new(repos.attachments.clone()));
    repos.attachments = stale_repo.clone();
    let storage: Arc<dyn ObjectStorage> =
        Arc::new(S3Presigner::from_config(&cfg.s3).expect("presigner"));
    let app = build_app_custom(cfg, repos, storage).await;
    let alice = user(&app, "polrace_alice", "Alice").await;

    // Policy recheck race.
    let (att_id, upload_url, headers) = create_slot(
        &app,
        &alice.token,
        "chat_image",
        "policy-race.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    put_object_bytes(&upload_url, &headers, PNG_HEADER).await;
    let pending = find_row(&app, &att_id).await;
    let mut stale_policy = pending.clone();
    stale_policy.mime_type = "image/svg+xml".to_string();
    let first = complete_req(&app, &alice.token, &att_id).await;
    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    let ready = find_row(&app, &att_id).await;
    let final_key = format!("/{}/{}", ready.bucket, ready.object_key);
    assert_eq!(ready.status, AttachmentStatus::Ready);

    stale_repo.inject_find(stale_policy);
    let second = complete_req(&app, &alice.token, &att_id).await;
    assert_eq!(
        second.0,
        StatusCode::OK,
        "stale policy snapshot must re-read the ready row: {}",
        second.1
    );
    assert_eq!(second.1["url"], first.1["url"]);
    assert_eq!(
        find_row(&app, &att_id).await.status,
        AttachmentStatus::Ready
    );
    assert!(mock.contains(&final_key));
    assert_eq!(mock.len(), 1, "no orphan objects: {:?}", mock.keys());

    // Deleted-row race: the row was deleted after the stale pending read.
    let (del_id, del_url, del_headers) = create_slot(
        &app,
        &alice.token,
        "chat_image",
        "deleted-race.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    put_object_bytes(&del_url, &del_headers, PNG_HEADER).await;
    let pending_del = find_row(&app, &del_id).await;
    let deleted = app
        .delete(&format!("/api/v1/media/{del_id}"), Some(&alice.token))
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);

    stale_repo.inject_find(pending_del);
    let conflict = complete_req(&app, &alice.token, &del_id).await;
    assert_eq!(
        conflict.0,
        StatusCode::CONFLICT,
        "stale pending snapshot on a deleted row must conflict: {}",
        conflict.1
    );
    assert_eq!(conflict.1["error"]["code"], "conflict");
    assert_eq!(
        find_row(&app, &del_id).await.status,
        AttachmentStatus::Deleted
    );
    assert_eq!(
        mock.len(),
        1,
        "deleted-race path must not create or delete objects: {:?}",
        mock.keys()
    );
}

// ---------------------------------------------------------------------------
// 6) Cleanup worker pending sweep must use the conditional transition so a
//    row completed after `list_expired_pending` is never deleted.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn cleanup_worker_pending_sweep_skips_rows_completed_after_listing() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let cfg = app_config(&mock_url);
    let mut repos = Repos::memory();
    let stale_repo = Arc::new(StaleFindRepo::new(repos.attachments.clone()));
    repos.attachments = stale_repo.clone();
    let storage: Arc<dyn ObjectStorage> =
        Arc::new(S3Presigner::from_config(&cfg.s3).expect("presigner"));
    let app = build_app_custom(cfg, repos, storage).await;
    let alice = user(&app, "sweeprace_alice", "Alice").await;

    let (att_id, upload_url, headers) = create_slot(
        &app,
        &alice.token,
        "chat_image",
        "sweep.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    put_object_bytes(&upload_url, &headers, PNG_HEADER).await;
    let pending = find_row(&app, &att_id).await;
    let first = complete_req(&app, &alice.token, &att_id).await;
    assert_eq!(first.0, StatusCode::OK, "{}", first.1);
    let ready = find_row(&app, &att_id).await;
    let final_key = format!("/{}/{}", ready.bucket, ready.object_key);
    assert!(mock.contains(&final_key));

    stale_repo.inject_expired_pending(vec![pending]);
    let cleaned = zakchat_server::services::media::cleanup_orphan_attachments(
        &app.state,
        chrono::Utc::now(),
        10,
    )
    .await;
    assert_eq!(
        cleaned, 0,
        "a row completed after listing must not be swept as an expired pending upload"
    );
    assert_eq!(
        find_row(&app, &att_id).await.status,
        AttachmentStatus::Ready
    );
    assert!(mock.contains(&final_key));
    assert_eq!(mock.len(), 1);
}

// ---------------------------------------------------------------------------
// 7) Pre-flight HEAD rejects obviously invalid uploads before paying for a
//    server-side copy, while still deleting the temporary object.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn preflight_head_rejects_invalid_upload_before_copy() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let cfg = app_config(&mock_url);
    let inner: Arc<dyn ObjectStorage> =
        Arc::new(S3Presigner::from_config(&cfg.s3).expect("presigner"));
    let storage = Arc::new(CountingStorage {
        inner,
        copies: AtomicUsize::new(0),
    });
    let app = build_app_custom(cfg, Repos::memory(), storage.clone()).await;
    let alice = user(&app, "preflight_alice", "Alice").await;

    let (att_id, upload_url, headers) =
        create_slot(&app, &alice.token, "chat_image", "bad.png", "image/png", 16).await;
    let mut inflated = vec![0x89u8, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    inflated.resize(4096, 0x41);
    put_object_bytes(&upload_url, &headers, &inflated).await;

    let res = complete_req(&app, &alice.token, &att_id).await;
    assert_eq!(res.0, StatusCode::UNPROCESSABLE_ENTITY, "{}", res.1);
    assert_eq!(res.1["error"]["details"]["field"], "size_bytes");
    assert_eq!(
        storage.copies.load(Ordering::SeqCst),
        0,
        "pre-flight HEAD must reject before copying"
    );
    assert!(
        mock.is_empty(),
        "temporary object must be deleted: {:?}",
        mock.keys()
    );
    assert_eq!(
        find_row(&app, &att_id).await.status,
        AttachmentStatus::Deleted
    );
}

// ---------------------------------------------------------------------------
// 8) Cleanup worker sweeps stale temporary keys of completed rows (objects an
//    old presigned URL recreated after complete) once the presign TTL elapsed,
//    while leaving the immutable final object and legacy ready rows intact.
// ---------------------------------------------------------------------------
#[tokio::test]
async fn cleanup_worker_sweeps_stale_temp_keys_without_touching_final_objects() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let cfg = app_config(&mock_url);
    let storage: Arc<dyn ObjectStorage> =
        Arc::new(S3Presigner::from_config(&cfg.s3).expect("presigner"));
    let app = build_app_custom(cfg, Repos::memory(), storage).await;
    let alice = user(&app, "sweeptemp_alice", "Alice").await;
    let alice_uuid = Uuid::parse_str(&alice.id).unwrap();
    let bucket = app.state.config.s3.bucket.clone();
    let now = chrono::Utc::now();
    let aged_created = now - chrono::Duration::seconds(3600);

    // Completed upload older than the presign TTL whose temporary key was
    // recreated by the still-valid old presigned URL after complete.
    let ready_id = Uuid::new_v4();
    let final_key = format!("u/{alice_uuid}/chat_image/{ready_id}/final/abc/sweep-temp.png");
    let temp_key = format!("u/{alice_uuid}/chat_image/{ready_id}/sweep-temp.png");
    app.state
        .repos
        .attachments
        .create(Attachment {
            id: ready_id,
            uploader_id: alice_uuid,
            purpose: AttachmentPurpose::ChatImage,
            bucket: bucket.clone(),
            object_key: final_key.clone(),
            original_filename: "sweep-temp.png".into(),
            mime_type: "image/png".into(),
            size_bytes: PNG_HEADER.len() as i64,
            width: None,
            height: None,
            sha256: None,
            status: AttachmentStatus::Ready,
            created_at: aged_created,
            completed_at: Some(aged_created),
            deleted_at: None,
        })
        .await
        .unwrap();
    app.state
        .storage
        .put_object(
            &bucket,
            &final_key,
            "image/png",
            Bytes::from_static(PNG_HEADER),
        )
        .await
        .unwrap();
    app.state
        .storage
        .put_object(
            &bucket,
            &temp_key,
            "image/png",
            Bytes::from_static(PNG_HEADER),
        )
        .await
        .unwrap();

    // Legacy ready row that still serves its bytes from the temporary key
    // must never be swept.
    let legacy_id = Uuid::new_v4();
    let legacy_temp_key = format!("u/{alice_uuid}/chat_image/{legacy_id}/legacy.png");
    app.state
        .repos
        .attachments
        .create(Attachment {
            id: legacy_id,
            uploader_id: alice_uuid,
            purpose: AttachmentPurpose::ChatImage,
            bucket: bucket.clone(),
            object_key: legacy_temp_key.clone(),
            original_filename: "legacy.png".into(),
            mime_type: "image/png".into(),
            size_bytes: PNG_HEADER.len() as i64,
            width: None,
            height: None,
            sha256: None,
            status: AttachmentStatus::Ready,
            created_at: aged_created,
            completed_at: Some(aged_created),
            deleted_at: None,
        })
        .await
        .unwrap();
    app.state
        .storage
        .put_object(
            &bucket,
            &legacy_temp_key,
            "image/png",
            Bytes::from_static(PNG_HEADER),
        )
        .await
        .unwrap();

    let final_mock_key = format!("/{}/{}", bucket, final_key);
    let temp_mock_key = format!("/{}/{}", bucket, temp_key);
    let legacy_mock_key = format!("/{}/{}", bucket, legacy_temp_key);
    assert!(mock.contains(&final_mock_key));
    assert!(mock.contains(&temp_mock_key));
    assert!(mock.contains(&legacy_mock_key));

    let cleaned =
        zakchat_server::services::media::cleanup_orphan_attachments(&app.state, now, 10).await;
    assert_eq!(cleaned, 0, "temp sweep must not invalidate ready rows");

    assert!(
        mock.contains(&final_mock_key),
        "immutable final object must survive: {:?}",
        mock.keys()
    );
    assert!(
        !mock.contains(&temp_mock_key),
        "stale temporary orphan must be swept: {:?}",
        mock.keys()
    );
    assert!(
        mock.contains(&legacy_mock_key),
        "legacy ready object must be kept: {:?}",
        mock.keys()
    );
    assert_eq!(
        app.state
            .repos
            .attachments
            .find(ready_id)
            .await
            .unwrap()
            .unwrap()
            .status,
        AttachmentStatus::Ready
    );
    assert_eq!(
        app.state
            .repos
            .attachments
            .find(legacy_id)
            .await
            .unwrap()
            .unwrap()
            .status,
        AttachmentStatus::Ready
    );
}
