//! Media security integration coverage (CONV-07 / MSG-09):
//! (a) normal upload → send → member read; (b) recall/delete revokes token,
//! Bearer, anonymous and HEAD access; (c) group owner/admin delete; (d) virtual
//! contact AI + impersonation media (direct POV + group); (e) complete
//! validation + idempotency; (f) rate limits; (g) moments/avatars unaffected +
//! batch image loading; (h) orphan/pending cleanup.

mod common;

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use common::*;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use zakchat_server::config::Config;
use zakchat_server::models::attachment::{Attachment, AttachmentPurpose, AttachmentStatus};
use zakchat_server::services::reply::StubReplyEngine;
use zakchat_server::workers::{MediaCleanupWorker, ReplyWorker};

const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\nmedia-security-image-bytes";
const FILE_BYTES: &[u8] = b"media-security-file-bytes\n";

fn app_config(mock_s3: &str) -> Config {
    let mut config = Config::for_tests();
    config.s3.endpoint = mock_s3.to_string();
    config.s3.internal_endpoint = Some(mock_s3.to_string());
    config.workspace_root = std::env::temp_dir()
        .join(format!("zakchat-media-sec-{}", Uuid::new_v4()))
        .to_string_lossy()
        .to_string();
    config.reply_debounce_ms = 0;
    config
}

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
    if_none_match: Option<&str>,
    xff: Option<&str>,
) -> (StatusCode, HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(inm) = if_none_match {
        builder = builder.header(header::IF_NONE_MATCH, inm);
    }
    if let Some(xff) = xff {
        builder = builder.header("x-forwarded-for", xff);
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

async fn create_upload_slot(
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
    let id = created.body["attachment_id"].as_str().unwrap().to_string();
    let upload_url = created.str("upload_url").to_string();
    let headers = created.arr("headers").clone();
    (id, upload_url, headers)
}

async fn upload_with_meta(
    app: &TestApp,
    token: &str,
    purpose: &str,
    filename: &str,
    mime: &str,
    bytes: &[u8],
) -> (String, String, String) {
    let (id, upload_url, headers) =
        create_upload_slot(app, token, purpose, filename, mime, bytes.len() as i64).await;
    put_object_bytes(&upload_url, &headers, bytes).await;
    let complete = app
        .post(
            &format!("/api/v1/media/uploads/{id}/complete"),
            Some(token),
            Some(json!({})),
        )
        .await;
    assert_eq!(
        complete.status,
        StatusCode::OK,
        "complete upload failed: {}",
        complete.body
    );
    let url = complete.body["url"].as_str().unwrap().to_string();
    // Complete moves the bytes to a new immutable key; return the current
    // object path so mock-storage assertions track the live object.
    let row = app
        .state
        .repos
        .attachments
        .find(Uuid::parse_str(&id).unwrap())
        .await
        .expect("find attachment")
        .expect("attachment row");
    let key = format!("/{}/{}", row.bucket, row.object_key);
    (id, url, key)
}

fn assert_neutral(body: &Value) {
    let text = body.to_string();
    assert!(
        !text.contains("虚拟联系人"),
        "response copy must stay neutral: {text}"
    );
    assert!(
        !text.contains("\"virtual\""),
        "response copy must stay neutral: {text}"
    );
}

fn assert_error_code(bytes: &[u8], code: &str) {
    let body: Value = serde_json::from_slice(bytes).unwrap_or(Value::Null);
    assert_eq!(body["error"]["code"], code, "unexpected body: {body}");
}

async fn assert_all_paths_revoked(
    app: &TestApp,
    att_id: &str,
    url: &str,
    etag: &str,
    bearer_tokens: &[&str],
) {
    let path = path_and_query(url).to_string();
    let meta_path = format!("/api/v1/media/{att_id}");
    // Stable token without Authorization (image-loader style).
    let (status, _, bytes) =
        raw_request(app, Method::GET, &path, None, None, Some("9.9.9.9")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "token GET must be revoked");
    assert_error_code(&bytes, "not_found");
    // HEAD with stable token.
    let (status, _, body) =
        raw_request(app, Method::HEAD, &path, None, None, Some("9.9.9.9")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "token HEAD must be revoked");
    assert!(body.is_empty());
    // Revalidation with a previously valid ETag must not 304.
    let (status, _, _) =
        raw_request(app, Method::GET, &path, None, Some(etag), Some("9.9.9.9")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "revoked ETag must not 304");
    // Anonymous without token.
    let (status, _, _) = raw_request(
        app,
        Method::GET,
        &format!("/api/v1/media/{att_id}/content"),
        None,
        None,
        Some("9.9.9.9"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "anonymous must be revoked");
    // Bearer (uploader/member/outsider) GET + HEAD.
    for token in bearer_tokens {
        let (status, _, _) = raw_request(
            app,
            Method::GET,
            &format!("/api/v1/media/{att_id}/content"),
            Some(token),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "Bearer GET must be revoked");
        let (status, _, _) = raw_request(
            app,
            Method::HEAD,
            &format!("/api/v1/media/{att_id}/content"),
            Some(token),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "Bearer HEAD must be revoked");
    }
    // Already-revoked attachment metadata is also hidden from the uploader.
    if let Some(first) = bearer_tokens.first() {
        let meta = app.get(&meta_path, Some(first)).await;
        assert_eq!(meta.status, StatusCode::NOT_FOUND);
    }
}

async fn media_status(app: &TestApp, uri: &str, token: Option<&str>) -> StatusCode {
    raw_request(app, Method::GET, uri, token, None, None)
        .await
        .0
}

#[tokio::test]
async fn normal_upload_read_and_recall_delete_revocation_matrix() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let app =
        build_test_app_with(app_config(&mock_url), Arc::new(StubReplyEngine), None, None).await;
    let alice = user(&app, "ms_alice", "Alice").await;
    let bob = user(&app, "ms_bob", "Bob").await;
    let carol = user(&app, "ms_carol", "Carol").await;
    befriend(&app, &alice, &bob).await;
    let (conv, _) = start_direct(&app, &alice, &bob.id).await;

    // ---- (a) normal upload → send → member read ----
    let (att_id, url, key) = upload_with_meta(
        &app,
        &alice.token,
        "chat_image",
        "secret.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let path = path_and_query(&url).to_string();
    assert!(
        mock.contains(&key),
        "uploaded object must exist before recall"
    );

    let (status, headers, bytes) =
        raw_request(&app, Method::GET, &path, None, None, Some("1.1.1.1")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, PNG_HEADER);
    assert_eq!(headers.get(header::CONTENT_TYPE).unwrap(), "image/png");
    let etag = headers
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    let (status, _, _) = raw_request(&app, Method::HEAD, &path, None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = raw_request(&app, Method::GET, &path, None, Some(&etag), None).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    // Before the attachment is linked to a message only the uploader can read
    // it without the stable token.
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{att_id}/content"),
            Some(&bob.token)
        )
        .await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{att_id}/content"),
            Some(&alice.token)
        )
        .await,
        StatusCode::OK
    );

    let msg = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [att_id]
            })),
        )
        .await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    let msg_id = msg.id().to_string();
    let bob_hist = app
        .get(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&bob.token),
        )
        .await;
    assert_eq!(bob_hist.arr("items")[0]["attachments"][0]["url"], url);
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{att_id}/content"),
            Some(&bob.token)
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{att_id}/content"),
            Some(&carol.token)
        )
        .await,
        StatusCode::FORBIDDEN
    );
    let (status, _, _) = raw_request(
        &app,
        Method::GET,
        &format!("/api/v1/media/{att_id}/content"),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    // Repeat complete is idempotent (same attachment/url retained).
    let complete_again = app
        .post(
            &format!("/api/v1/media/uploads/{att_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_eq!(
        complete_again.status,
        StatusCode::OK,
        "{}",
        complete_again.body
    );
    assert_eq!(complete_again.body["id"], att_id);
    assert_eq!(complete_again.body["url"], url);

    // ---- (b) recall revokes every access path ----
    let recalled = app
        .delete(
            &format!("/api/v1/conversations/{conv}/messages/{msg_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(recalled.status, StatusCode::OK, "{}", recalled.body);
    assert_eq!(recalled.body["deleted"], true);
    assert_eq!(recalled.body["delete_kind"], "recall");
    assert!(recalled.body["attachments"].as_array().unwrap().is_empty());
    assert!(
        !mock.contains(&key),
        "revoked object must be removed from storage"
    );
    assert_all_paths_revoked(
        &app,
        &att_id,
        &url,
        &etag,
        &[&alice.token, &bob.token, &carol.token],
    )
    .await;
    // Re-sending a recalled attachment must require a fresh upload.
    let resend = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [att_id]
            })),
        )
        .await;
    assert_error(
        &resend,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_neutral(&resend.body);

    // Delete (sender, any time) revokes the same way for a file message.
    let (file_att, _file_url, file_key) = upload_with_meta(
        &app,
        &alice.token,
        "chat_file",
        "secret.txt",
        "text/plain",
        FILE_BYTES,
    )
    .await;
    let file_msg = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "file",
                "attachment_ids": [file_att]
            })),
        )
        .await;
    assert_eq!(file_msg.status, StatusCode::CREATED, "{}", file_msg.body);
    let file_url = file_msg.body["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();
    let file_msg_id = file_msg.id().to_string();
    assert_eq!(
        media_status(&app, path_and_query(&file_url), None).await,
        StatusCode::OK
    );
    let deleted = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages/{file_msg_id}/delete"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.body);
    assert_eq!(deleted.body["delete_kind"], "delete");
    assert!(!mock.contains(&file_key));
    assert_all_paths_revoked(
        &app,
        &file_att,
        &file_url,
        &format!("\"{file_att}\""),
        &[&alice.token, &bob.token],
    )
    .await;

    // ---- (c) group owner / admin delete another member's media message ----
    let group = app
        .post(
            "/api/v1/groups",
            Some(&alice.token),
            Some(json!({"name": "Media Group", "member_ids": [bob.id, carol.id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let group_id = group.body["id"].as_str().unwrap().to_string();
    let group_conv = group.body["conversation_id"].as_str().unwrap().to_string();

    let (bob_att, _bob_url, bob_key) = upload_with_meta(
        &app,
        &bob.token,
        "chat_image",
        "bob.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let bob_msg = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&bob.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [bob_att]
            })),
        )
        .await;
    assert_eq!(bob_msg.status, StatusCode::CREATED, "{}", bob_msg.body);
    let bob_url = bob_msg.body["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();
    let bob_msg_id = bob_msg.id().to_string();
    assert_eq!(
        media_status(&app, path_and_query(&bob_url), Some(&carol.token)).await,
        StatusCode::OK
    );
    let owner_delete = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages/{bob_msg_id}/delete"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(owner_delete.status, StatusCode::OK, "{}", owner_delete.body);
    assert_eq!(owner_delete.body["deleted_by"], alice.id);
    assert!(!mock.contains(&bob_key));
    assert_all_paths_revoked(
        &app,
        &bob_att,
        &bob_url,
        &format!("\"{bob_att}\""),
        &[&alice.token, &bob.token, &carol.token],
    )
    .await;

    // Promote bob to admin; admin deletes alice's media message.
    let promoted = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{}", bob.id),
            Some(&alice.token),
            json!({"role": "admin"}),
        )
        .await;
    assert_eq!(promoted.status, StatusCode::OK, "{}", promoted.body);
    let (alice_att, _alice_url, alice_key) = upload_with_meta(
        &app,
        &alice.token,
        "chat_image",
        "alice.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let alice_msg = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [alice_att]
            })),
        )
        .await;
    assert_eq!(alice_msg.status, StatusCode::CREATED, "{}", alice_msg.body);
    let alice_url = alice_msg.body["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();
    let alice_msg_id = alice_msg.id().to_string();
    let admin_delete = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages/{alice_msg_id}/delete"),
            Some(&bob.token),
            None,
        )
        .await;
    assert_eq!(admin_delete.status, StatusCode::OK, "{}", admin_delete.body);
    assert_eq!(admin_delete.body["deleted_by"], bob.id);
    assert!(!mock.contains(&alice_key));
    assert_all_paths_revoked(
        &app,
        &alice_att,
        &alice_url,
        &format!("\"{alice_att}\""),
        &[&alice.token, &bob.token, &carol.token],
    )
    .await;
}

#[tokio::test]
async fn complete_validation_mime_limits_and_idempotency() {
    let app = test_app().await;
    let alice = user(&app, "cv_alice", "Alice").await;

    // Missing object (forged/unuploaded) → rejected and marked failed.
    let (missing_id, _url, _headers) = create_upload_slot(
        &app,
        &alice.token,
        "chat_image",
        "missing.png",
        "image/png",
        32,
    )
    .await;
    let complete = app
        .post(
            &format!("/api/v1/media/uploads/{missing_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &complete,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(complete.body["error"]["details"]["field"], "object");
    assert_neutral(&complete.body);
    assert_eq!(
        app.get(&format!("/api/v1/media/{missing_id}"), Some(&alice.token))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let repeat = app
        .post(
            &format!("/api/v1/media/uploads/{missing_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(&repeat, StatusCode::CONFLICT, "conflict");
    assert_neutral(&repeat.body);

    // Declared size mismatch → rejected, object removed, attachment deleted.
    let (size_id, size_url, size_headers) = create_upload_slot(
        &app,
        &alice.token,
        "chat_image",
        "size.png",
        "image/png",
        32,
    )
    .await;
    put_object_bytes(&size_url, &size_headers, b"only-16-bytes!!").await;
    let size_complete = app
        .post(
            &format!("/api/v1/media/uploads/{size_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &size_complete,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(
        size_complete.body["error"]["details"]["field"],
        "size_bytes"
    );
    assert_neutral(&size_complete.body);
    assert_eq!(
        app.get(&format!("/api/v1/media/{size_id}"), Some(&alice.token))
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // Declared MIME vs stored Content-Type mismatch → rejected + cleaned.
    let (mime_id, mime_url, mut mime_headers) = create_upload_slot(
        &app,
        &alice.token,
        "chat_image",
        "mime.png",
        "image/png",
        16,
    )
    .await;
    for h in &mut mime_headers {
        if h["name"] == "Content-Type" {
            h["value"] = json!("application/octet-stream");
        }
    }
    put_object_bytes(&mime_url, &mime_headers, &PNG_HEADER[..16]).await;
    let mime_complete = app
        .post(
            &format!("/api/v1/media/uploads/{mime_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &mime_complete,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(mime_complete.body["error"]["details"]["field"], "mime_type");
    assert_neutral(&mime_complete.body);
    assert_eq!(
        app.get(&format!("/api/v1/media/{mime_id}"), Some(&alice.token))
            .await
            .status,
        StatusCode::NOT_FOUND
    );

    // Blacklisted / disallowed MIME at create time (neutral 422).
    for (purpose, filename, mime) in [
        ("chat_image", "x.svg", "image/svg+xml"),
        ("chat_image", "x.html", "text/html"),
        ("chat_file", "x.html", "text/html"),
        ("chat_file", "x.js", "application/javascript"),
        ("chat_file", "x.sh", "application/x-sh"),
        ("chat_file", "x.svg", "image/svg+xml"),
        ("chat_file", "x.xml", "application/xml"),
        ("avatar", "x.pdf", "application/pdf"),
        ("moment_image", "x.pdf", "application/pdf"),
    ] {
        let res = app
            .post(
                "/api/v1/media/uploads",
                Some(&alice.token),
                Some(json!({
                    "purpose": purpose,
                    "filename": filename,
                    "mime_type": mime,
                    "size_bytes": 16
                })),
            )
            .await;
        assert_error(&res, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
        assert_eq!(
            res.body["error"]["details"]["field"], "mime_type",
            "purpose={purpose} mime={mime}"
        );
        assert_neutral(&res.body);
    }

    // Per-purpose size caps (chat/moment image 20 MiB, avatar 10 MiB, file 100 MiB).
    for (purpose, filename, mime, size) in [
        ("chat_image", "huge.png", "image/png", 20 * 1024 * 1024 + 1),
        (
            "moment_image",
            "huge.png",
            "image/png",
            20 * 1024 * 1024 + 1,
        ),
        ("avatar", "huge.png", "image/png", 10 * 1024 * 1024 + 1),
        (
            "chat_file",
            "huge.bin",
            "application/octet-stream",
            100 * 1024 * 1024 + 1,
        ),
    ] {
        let res = app
            .post(
                "/api/v1/media/uploads",
                Some(&alice.token),
                Some(json!({
                    "purpose": purpose,
                    "filename": filename,
                    "mime_type": mime,
                    "size_bytes": size
                })),
            )
            .await;
        assert_error(&res, StatusCode::PAYLOAD_TOO_LARGE, "payload_too_large");
        assert_neutral(&res.body);
    }

    // Valid upload succeeds and repeated complete is idempotent.
    let (ok_id, ok_url, ok_headers) =
        create_upload_slot(&app, &alice.token, "chat_image", "ok.png", "image/png", 16).await;
    put_object_bytes(&ok_url, &ok_headers, &PNG_HEADER[..16]).await;
    let first = app
        .post(
            &format!("/api/v1/media/uploads/{ok_id}/complete"),
            Some(&alice.token),
            Some(json!({"width": 4, "height": 4})),
        )
        .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let second = app
        .post(
            &format!("/api/v1/media/uploads/{ok_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
    assert_eq!(second.body["id"], ok_id);
    assert_eq!(second.body["url"], first.body["url"]);
    assert_eq!(second.body["status"], "ready");
    assert_eq!(second.body["width"], 4);
}

#[tokio::test]
async fn upload_and_complete_rate_limits() {
    // ---- create rate limit (per user) ----
    let mut cfg = Config::for_tests();
    cfg.media_upload_rate_limit_per_min = 2;
    let app = build_test_app_with(cfg, Arc::new(StubReplyEngine), None, None).await;
    let alice = user(&app, "rl_alice", "Alice").await;
    let bob = user(&app, "rl_bob", "Bob").await;
    for i in 0..2 {
        let res = app
            .post(
                "/api/v1/media/uploads",
                Some(&alice.token),
                Some(json!({
                    "purpose": "chat_image",
                    "filename": format!("r{i}.png"),
                    "mime_type": "image/png",
                    "size_bytes": 16
                })),
            )
            .await;
        assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    }
    let limited = app
        .post(
            "/api/v1/media/uploads",
            Some(&alice.token),
            Some(json!({
                "purpose": "chat_image",
                "filename": "over.png",
                "mime_type": "image/png",
                "size_bytes": 16
            })),
        )
        .await;
    assert_error(&limited, StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    let retry_after: u64 = limited
        .headers
        .get(header::RETRY_AFTER)
        .unwrap()
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(retry_after >= 1);
    assert!(
        limited.body["error"]["details"]["retry_after"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert_neutral(&limited.body);
    // Different user is unaffected.
    let bob_res = app
        .post(
            "/api/v1/media/uploads",
            Some(&bob.token),
            Some(json!({
                "purpose": "chat_image",
                "filename": "bob.png",
                "mime_type": "image/png",
                "size_bytes": 16
            })),
        )
        .await;
    assert_eq!(bob_res.status, StatusCode::CREATED, "{}", bob_res.body);

    // ---- complete rate limit (per user) ----
    let mut cfg = Config::for_tests();
    cfg.media_upload_rate_limit_per_min = 0;
    cfg.media_complete_rate_limit_per_min = 2;
    let app = build_test_app_with(cfg, Arc::new(StubReplyEngine), None, None).await;
    let alice = user(&app, "cl_alice", "Alice").await;
    let mut slots = Vec::new();
    for i in 0..3 {
        let (id, url, headers) = create_upload_slot(
            &app,
            &alice.token,
            "chat_image",
            &format!("c{i}.png"),
            "image/png",
            16,
        )
        .await;
        put_object_bytes(&url, &headers, &PNG_HEADER[..16]).await;
        slots.push(id);
    }
    for id in slots.iter().take(2) {
        let res = app
            .post(
                &format!("/api/v1/media/uploads/{id}/complete"),
                Some(&alice.token),
                Some(json!({})),
            )
            .await;
        assert_eq!(res.status, StatusCode::OK, "{}", res.body);
    }
    let limited_complete = app
        .post(
            &format!("/api/v1/media/uploads/{}/complete", slots[2]),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &limited_complete,
        StatusCode::TOO_MANY_REQUESTS,
        "rate_limited",
    );
    assert!(limited_complete.headers.get(header::RETRY_AFTER).is_some());
    assert_neutral(&limited_complete.body);
}

#[tokio::test]
async fn media_content_rate_limit_user_key_and_304_skip() {
    let mut cfg = Config::for_tests();
    cfg.media_upload_rate_limit_per_min = 0;
    cfg.media_complete_rate_limit_per_min = 0;
    cfg.media_content_rate_limit_per_min = 3;
    let app = build_test_app_with(cfg, Arc::new(StubReplyEngine), None, None).await;
    let alice = user(&app, "ct2_alice", "Alice").await;
    let bob = user(&app, "ct2_bob", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (conv, _) = start_direct(&app, &alice, &bob.id).await;
    let (att_id, url, _key) = upload_with_meta(
        &app,
        &alice.token,
        "chat_image",
        "rate2.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let msg = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [att_id]
            })),
        )
        .await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    let path = path_and_query(&url).to_string();
    let bearer_path = format!("/api/v1/media/{att_id}/content");

    // Bearer user-keyed budget: 3 OK, 4th 429.
    for _ in 0..3 {
        let (status, _, _) = raw_request(
            &app,
            Method::GET,
            &bearer_path,
            Some(&bob.token),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, headers, bytes) = raw_request(
        &app,
        Method::GET,
        &bearer_path,
        Some(&bob.token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(headers.get(header::RETRY_AFTER).is_some());
    assert_error_code(&bytes, "rate_limited");
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    assert_neutral(&body);

    // Anonymous IP-keyed budget: first GET 200 (uses 1 of 3); 10 conditional
    // 304 revalidations do not consume the budget; two more 200 fit; next 429.
    let (status, headers, _) =
        raw_request(&app, Method::GET, &path, None, None, Some("10.0.0.2")).await;
    assert_eq!(status, StatusCode::OK);
    let etag = headers
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    for i in 0..10 {
        let (status, _, _) = raw_request(
            &app,
            Method::GET,
            &path,
            None,
            Some(&etag),
            Some("10.0.0.2"),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::NOT_MODIFIED,
            "conditional revalidation #{i} must stay 304"
        );
    }
    for _ in 0..2 {
        let (status, _, _) =
            raw_request(&app, Method::GET, &path, None, None, Some("10.0.0.2")).await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _, _) = raw_request(&app, Method::GET, &path, None, None, Some("10.0.0.2")).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn batch_image_loading_not_regressed_under_default_limits() {
    let app = test_app().await;
    let alice = user(&app, "batch_alice", "Alice").await;
    let bob = user(&app, "batch_bob", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (conv, _) = start_direct(&app, &alice, &bob.id).await;

    let mut ids = Vec::new();
    let mut payloads: Vec<Vec<u8>> = Vec::new();
    for i in 0..9 {
        let payload = format!("\u{0089}PNG\r\n\u{001a}\nbatch-image-{i}").into_bytes();
        let id = upload_ready_with(
            &app,
            &alice.token,
            "chat_image",
            &format!("batch_{i}.png"),
            "image/png",
            &payload,
        )
        .await;
        ids.push(id);
        payloads.push(payload);
    }
    let msg = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": ids
            })),
        )
        .await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    let attachments = msg.body["attachments"].as_array().unwrap();
    assert_eq!(attachments.len(), 9);
    for (i, att) in attachments.iter().enumerate() {
        let url = att["url"].as_str().unwrap();
        let path = path_and_query(url);
        let (status, _, bytes) = raw_request(&app, Method::GET, path, None, None, None).await;
        assert_eq!(status, StatusCode::OK, "token load image {i}");
        assert_eq!(bytes, payloads[i], "image {i} bytes");
        let (status, _, bytes) = raw_request(
            &app,
            Method::GET,
            &format!("/api/v1/media/{}/content", ids[i]),
            Some(&bob.token),
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "member Bearer load image {i}");
        assert_eq!(bytes, payloads[i], "image {i} member bytes");
        // ETag revalidation works for every image.
        let (_, headers, _) = raw_request(&app, Method::GET, path, None, None, None).await;
        let etag = headers
            .get(header::ETAG)
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let (status, _, _) = raw_request(&app, Method::GET, path, None, Some(&etag), None).await;
        assert_eq!(status, StatusCode::NOT_MODIFIED, "image {i} 304");
    }
}

#[tokio::test]
async fn moments_avatars_unaffected_and_orphan_cleanup() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let app =
        build_test_app_with(app_config(&mock_url), Arc::new(StubReplyEngine), None, None).await;
    let alice = user(&app, "mm_alice", "Alice").await;
    let bob = user(&app, "mm_bob", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (conv, _) = start_direct(&app, &alice, &bob.id).await;

    // Avatar and moment media remain readable and are not touched by message
    // revocation or orphan cleanup.
    let (avatar_id, avatar_url, _avatar_key) = upload_with_meta(
        &app,
        &alice.token,
        "avatar",
        "me.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let patched = app
        .patch(
            "/api/v1/me",
            Some(&alice.token),
            json!({"avatar_attachment_id": avatar_id}),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.body);
    assert_eq!(patched.body["avatar_url"], avatar_url);
    let (status, headers, bytes) = raw_request(
        &app,
        Method::GET,
        path_and_query(&avatar_url),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, PNG_HEADER);
    assert!(headers
        .get(header::CACHE_CONTROL)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("public"));

    let (moment_att, moment_url, _moment_key) = upload_with_meta(
        &app,
        &alice.token,
        "moment_image",
        "moment.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let moment = app
        .post(
            "/api/v1/moments",
            Some(&alice.token),
            Some(json!({
                "content": "media security moment",
                "visibility": "friends",
                "media": [{"attachment_id": moment_att}]
            })),
        )
        .await;
    assert_eq!(moment.status, StatusCode::CREATED, "{}", moment.body);
    assert_eq!(moment.body["media"][0]["url"], moment_url);
    assert_eq!(
        media_status(&app, path_and_query(&moment_url), None).await,
        StatusCode::OK
    );
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{moment_att}/content"),
            Some(&bob.token)
        )
        .await,
        StatusCode::OK
    );

    // Recall a chat image; avatar/moment media stay readable.
    let (chat_att, chat_url, _chat_key) = upload_with_meta(
        &app,
        &alice.token,
        "chat_image",
        "chat.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let chat_msg = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [chat_att]
            })),
        )
        .await;
    assert_eq!(chat_msg.status, StatusCode::CREATED, "{}", chat_msg.body);
    let chat_msg_id = chat_msg.id().to_string();
    let chat_path = path_and_query(&chat_url).to_string();
    assert_eq!(media_status(&app, &chat_path, None).await, StatusCode::OK);
    let recalled = app
        .delete(
            &format!("/api/v1/conversations/{conv}/messages/{chat_msg_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(recalled.status, StatusCode::OK, "{}", recalled.body);
    assert_eq!(
        media_status(&app, &chat_path, None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        media_status(&app, path_and_query(&avatar_url), None).await,
        StatusCode::OK
    );
    assert_eq!(
        media_status(&app, path_and_query(&moment_url), None).await,
        StatusCode::OK
    );

    // Orphan cleanup: expired pending upload + unlinked ready chat image are
    // invalidated; linked chat, avatar and moment media survive.
    let (pending_id, _pending_url, _pending_headers) = create_upload_slot(
        &app,
        &alice.token,
        "chat_image",
        "pending.png",
        "image/png",
        16,
    )
    .await;
    let (orphan_id, orphan_url, orphan_key) = upload_with_meta(
        &app,
        &alice.token,
        "chat_image",
        "orphan.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let (live_att, live_url, live_key) = upload_with_meta(
        &app,
        &alice.token,
        "chat_image",
        "live.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let live_msg = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [live_att]
            })),
        )
        .await;
    assert_eq!(live_msg.status, StatusCode::CREATED, "{}", live_msg.body);

    // Completed but never-referenced avatar / moment image uploads are also
    // orphans (not referenced by any user/group avatar or moment media row).
    let (loose_avatar_id, _loose_avatar_url, loose_avatar_key) = upload_with_meta(
        &app,
        &alice.token,
        "avatar",
        "loose-avatar.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let (loose_moment_id, _loose_moment_url, loose_moment_key) = upload_with_meta(
        &app,
        &alice.token,
        "moment_image",
        "loose-moment.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    // An avatar referenced only through a legacy avatar_url (which embeds the
    // attachment id in its path) must not be treated as an orphan.
    let (legacy_avatar_id, _legacy_avatar_url, legacy_avatar_key) = upload_with_meta(
        &app,
        &bob.token,
        "avatar",
        "legacy-avatar.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let legacy_url = format!(
        "https://example.com/u/{}/avatar/{}/legacy.png",
        bob.id, legacy_avatar_id
    );
    let patched_bob = app
        .patch(
            "/api/v1/me",
            Some(&bob.token),
            json!({"avatar_url": legacy_url}),
        )
        .await;
    assert_eq!(patched_bob.status, StatusCode::OK, "{}", patched_bob.body);

    let future = chrono::Utc::now()
        + chrono::Duration::seconds(app.state.config.media_orphan_ttl_secs + 3600);
    let worker = MediaCleanupWorker::new(app.state.clone());
    let cleaned = worker.run_once_at(future).await;
    assert_eq!(
        cleaned, 4,
        "expected pending + unlinked ready chat + unlinked avatar + unlinked moment image"
    );
    assert_eq!(
        worker.run_once_at(future).await,
        0,
        "cleanup must be idempotent"
    );

    assert!(!mock.contains(&orphan_key), "orphan object must be deleted");
    assert!(
        !mock.contains(&loose_avatar_key),
        "unlinked avatar object must be deleted"
    );
    assert!(
        !mock.contains(&loose_moment_key),
        "unlinked moment image object must be deleted"
    );
    assert!(
        mock.contains(&legacy_avatar_key),
        "avatar referenced by legacy avatar_url must remain"
    );
    assert!(mock.contains(&live_key), "linked live object must remain");
    for loose_id in [&loose_avatar_id, &loose_moment_id] {
        assert_eq!(
            app.get(&format!("/api/v1/media/{loose_id}"), Some(&alice.token))
                .await
                .status,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        app.get(&format!("/api/v1/media/{pending_id}"), Some(&alice.token))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        app.get(&format!("/api/v1/media/{orphan_id}"), Some(&alice.token))
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        media_status(&app, path_and_query(&orphan_url), None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        media_status(&app, path_and_query(&live_url), None).await,
        StatusCode::OK
    );
    assert_eq!(
        media_status(&app, path_and_query(&avatar_url), None).await,
        StatusCode::OK
    );
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{moment_att}/content"),
            Some(&bob.token)
        )
        .await,
        StatusCode::OK
    );
    let live_row = app
        .state
        .repos
        .attachments
        .find(Uuid::parse_str(&live_att).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(live_row.status, AttachmentStatus::Ready);
}

#[tokio::test]
async fn virtual_contact_ai_and_impersonation_media_revoked_after_recall_delete() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let app = test_app_with_runtime(app_config(&mock_url)).await;
    let owner = user(&app, "vc_owner", "Owner").await;
    let friend = user(&app, "vc_friend", "Friend").await;
    let stranger = user(&app, "vc_stranger", "Stranger").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    let contact_uuid = Uuid::parse_str(&contact_id).unwrap();
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let (pov_conv, _) = start_direct(&app, &friend, &contact_id).await;
    let group = app
        .post(
            "/api/v1/groups",
            Some(&owner.token),
            Some(json!({"name": "Media Salon", "member_ids": [friend.id, contact_id]})),
        )
        .await;
    assert_eq!(group.status, StatusCode::CREATED, "{}", group.body);
    let group_id = group.body["id"].as_str().unwrap().to_string();
    let group_conv = group.body["conversation_id"].as_str().unwrap().to_string();
    let base = format!("/api/v1/virtual-contacts/{contact_id}");

    // ---- Impersonation image in direct POV (creator is not a member) ----
    let (pov_att, pov_url, pov_key) = upload_with_meta(
        &app,
        &owner.token,
        "chat_image",
        "pov.png",
        "image/png",
        PNG_HEADER,
    )
    .await;
    let imp_pov = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": pov_conv,
                "content_type": "image",
                "attachment_ids": [pov_att]
            })),
        )
        .await;
    assert_eq!(imp_pov.status, StatusCode::CREATED, "{}", imp_pov.body);
    assert_eq!(imp_pov.body["sender_id"], contact_id);
    assert_eq!(imp_pov.body["source"], "impersonation");
    let pov_msg_id = imp_pov.id().to_string();
    let pov_media = imp_pov.body["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(pov_media, pov_url);
    let (status, _, bytes) = raw_request(
        &app,
        Method::GET,
        path_and_query(&pov_url),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "POV member reads token URL");
    assert_eq!(bytes, PNG_HEADER);
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{pov_att}/content"),
            Some(&friend.token)
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{pov_att}/content"),
            Some(&stranger.token)
        )
        .await,
        StatusCode::FORBIDDEN
    );
    let pov_hist = app
        .get(
            &format!("/api/v1/conversations/{pov_conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(pov_hist.status, StatusCode::OK, "{}", pov_hist.body);
    assert_neutral(&pov_hist.body);
    // Owner (creator, non-member) can recall the VC message; media is revoked.
    let recalled = app
        .delete(
            &format!("/api/v1/conversations/{pov_conv}/messages/{pov_msg_id}"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(recalled.status, StatusCode::OK, "{}", recalled.body);
    assert_eq!(recalled.body["deleted"], true);
    assert!(!mock.contains(&pov_key));
    assert_all_paths_revoked(
        &app,
        &pov_att,
        &pov_url,
        &format!("\"{pov_att}\""),
        &[&owner.token, &friend.token, &stranger.token],
    )
    .await;

    // ---- Impersonation file in direct POV + delete ----
    let (pov_file_att, pov_file_url, pov_file_key) = upload_with_meta(
        &app,
        &owner.token,
        "chat_file",
        "pov.txt",
        "text/plain",
        FILE_BYTES,
    )
    .await;
    let imp_pov_file = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": pov_conv,
                "content_type": "file",
                "attachment_ids": [pov_file_att]
            })),
        )
        .await;
    assert_eq!(
        imp_pov_file.status,
        StatusCode::CREATED,
        "{}",
        imp_pov_file.body
    );
    assert_eq!(imp_pov_file.body["content_type"], "file");
    let pov_file_msg_id = imp_pov_file.id().to_string();
    let (status, _, bytes) = raw_request(
        &app,
        Method::GET,
        path_and_query(&pov_file_url),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, FILE_BYTES);
    let deleted = app
        .post(
            &format!("/api/v1/conversations/{pov_conv}/messages/{pov_file_msg_id}/delete"),
            Some(&owner.token),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::OK, "{}", deleted.body);
    assert_eq!(deleted.body["delete_kind"], "delete");
    assert!(!mock.contains(&pov_file_key));
    assert_all_paths_revoked(
        &app,
        &pov_file_att,
        &pov_file_url,
        &format!("\"{pov_file_att}\""),
        &[&owner.token, &friend.token],
    )
    .await;

    // ---- Impersonation image/file in group + owner delete ----
    for (kind, purpose, filename, mime, bytes) in [
        ("image", "chat_image", "group.png", "image/png", PNG_HEADER),
        ("file", "chat_file", "group.txt", "text/plain", FILE_BYTES),
    ] {
        let (att_id, att_url, key) =
            upload_with_meta(&app, &owner.token, purpose, filename, mime, bytes).await;
        let imp = app
            .post(
                &format!("{base}/impersonate"),
                Some(&owner.token),
                Some(json!({
                    "client_msg_id": Uuid::new_v4().to_string(),
                    "conversation_id": group_conv,
                    "content_type": kind,
                    "attachment_ids": [att_id]
                })),
            )
            .await;
        assert_eq!(imp.status, StatusCode::CREATED, "{}", imp.body);
        assert_eq!(imp.body["sender_id"], contact_id);
        assert_eq!(imp.body["source"], "impersonation");
        assert_eq!(imp.body["group_id"], group_id);
        let imp_msg_id = imp.id().to_string();
        let media_url = imp.body["attachments"][0]["url"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(media_url, att_url);
        // Group member can read; outsider cannot (Bearer without token).
        let (status, _, got) = raw_request(
            &app,
            Method::GET,
            path_and_query(&att_url),
            None,
            None,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "group member token read {kind}");
        assert_eq!(got, bytes);
        assert_eq!(
            media_status(
                &app,
                &format!("/api/v1/media/{att_id}/content"),
                Some(&friend.token)
            )
            .await,
            StatusCode::OK
        );
        assert_eq!(
            media_status(
                &app,
                &format!("/api/v1/media/{att_id}/content"),
                Some(&stranger.token)
            )
            .await,
            StatusCode::FORBIDDEN
        );
        let del = app
            .post(
                &format!("/api/v1/conversations/{group_conv}/messages/{imp_msg_id}/delete"),
                Some(&owner.token),
                None,
            )
            .await;
        assert_eq!(del.status, StatusCode::OK, "{}", del.body);
        assert!(!mock.contains(&key));
        assert_all_paths_revoked(
            &app,
            &att_id,
            &att_url,
            &format!("\"{att_id}\""),
            &[&owner.token, &friend.token, &stranger.token],
        )
        .await;
    }

    // OD-08 mute rule keeps 0.1.8 behavior.
    let muted = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{contact_id}"),
            Some(&owner.token),
            json!({"muted_until": "2030-01-01T00:00:00Z"}),
        )
        .await;
    assert_eq!(muted.status, StatusCode::OK, "{}", muted.body);
    let imp_muted = app
        .post(
            &format!("{base}/impersonate"),
            Some(&owner.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "conversation_id": group_conv,
                "content_type": "text",
                "content": "muted"
            })),
        )
        .await;
    assert_error(&imp_muted, StatusCode::FORBIDDEN, "muted");
    assert_neutral(&imp_muted.body);
    let unmuted = app
        .patch(
            &format!("/api/v1/groups/{group_id}/members/{contact_id}"),
            Some(&owner.token),
            json!({"muted_until": null}),
        )
        .await;
    assert_eq!(unmuted.status, StatusCode::OK, "{}", unmuted.body);
    assert!(unmuted.body["muted_until"].is_null());

    // ---- AI media replies (image + file) → member read → owner delete/recall ----
    let img_write = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "assets/ai.png", "content": "AI-PNG-BYTES"}),
    );
    assert_eq!(img_write["ok"], true, "{img_write}");
    let file_write = app.state.workspace.execute_tool(
        contact_uuid,
        "workspace_write",
        &json!({"path": "docs/ai.txt", "content": "AI-FILE-BYTES\n"}),
    );
    assert_eq!(file_write["ok"], true, "{file_write}");

    let mock_llm = MockLlm::start(vec![
        MockLlmResponse::openai_text(
            r#"{"text":"","attachments":[{"path":"assets/ai.png","caption":"AI 图片"}]}"#,
        ),
        MockLlmResponse::openai_text(
            r#"{"text":"文件给你","attachments":[{"path":"docs/ai.txt"}]}"#,
        ),
        MockLlmResponse::openai_text(
            r#"{"text":"","attachments":[{"path":"assets/ai.png","caption":"群 AI 图片"}]}"#,
        ),
    ])
    .await;
    let cfg = configure_byok(
        &app,
        &owner.token,
        &mock_llm.base_url,
        "openai",
        "mock-model",
        "sk-media-sec-test-1234",
    )
    .await;
    assert_eq!(cfg.status, StatusCode::OK, "{}", cfg.body);
    let worker = ReplyWorker::with_tuning(app.state.clone(), "media-sec-worker", 10, 1, 60);

    // AI image reply in direct POV conv.
    let sent = send_text(&app, &friend.token, &pov_conv, "发张图").await;
    assert_eq!(sent.status, StatusCode::CREATED, "{}", sent.body);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let history = app
        .get(
            &format!("/api/v1/conversations/{pov_conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.body);
    assert_neutral(&history.body);
    let latest = &history.body["items"][0];
    assert_eq!(latest["content_type"], "image", "{}", latest);
    assert_eq!(latest["source"], "ai");
    assert_eq!(latest["sender_id"], contact_id);
    let ai_img_msg_id = latest["id"].as_str().unwrap().to_string();
    let ai_img_att = latest["attachments"][0]["id"].as_str().unwrap().to_string();
    let ai_img_url = latest["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, _, bytes) = raw_request(
        &app,
        Method::GET,
        path_and_query(&ai_img_url),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "POV member reads AI image");
    assert_eq!(bytes, b"AI-PNG-BYTES");
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{ai_img_att}/content"),
            Some(&friend.token)
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{ai_img_att}/content"),
            Some(&stranger.token)
        )
        .await,
        StatusCode::FORBIDDEN
    );
    let recall_ai = app
        .delete(
            &format!("/api/v1/conversations/{pov_conv}/messages/{ai_img_msg_id}"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(recall_ai.status, StatusCode::OK, "{}", recall_ai.body);
    assert_eq!(recall_ai.body["deleted"], true);
    assert_eq!(recall_ai.body["delete_kind"], "recall");
    assert_all_paths_revoked(
        &app,
        &ai_img_att,
        &ai_img_url,
        &format!("\"{ai_img_att}\""),
        &[&owner.token, &friend.token, &stranger.token],
    )
    .await;

    // AI file reply in direct POV conv, deleted by owner.
    let sent2 = send_text(&app, &friend.token, &pov_conv, "发个文件").await;
    assert_eq!(sent2.status, StatusCode::CREATED, "{}", sent2.body);
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let history2 = app
        .get(
            &format!("/api/v1/conversations/{pov_conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_neutral(&history2.body);
    let latest2 = &history2.body["items"][0];
    assert_eq!(latest2["content_type"], "file", "{}", latest2);
    assert_eq!(latest2["source"], "ai");
    let ai_file_msg_id = latest2["id"].as_str().unwrap().to_string();
    let ai_file_att = latest2["attachments"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let ai_file_url = latest2["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, _, bytes) = raw_request(
        &app,
        Method::GET,
        path_and_query(&ai_file_url),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, b"AI-FILE-BYTES\n");
    let del_ai = app
        .post(
            &format!("/api/v1/conversations/{pov_conv}/messages/{ai_file_msg_id}/delete"),
            Some(&owner.token),
            None,
        )
        .await;
    assert_eq!(del_ai.status, StatusCode::OK, "{}", del_ai.body);
    assert_all_paths_revoked(
        &app,
        &ai_file_att,
        &ai_file_url,
        &format!("\"{ai_file_att}\""),
        &[&owner.token, &friend.token, &stranger.token],
    )
    .await;

    // AI image reply in a group (triggered by @mention; default MentionOnly).
    let group_trigger = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&friend.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "text",
                "content": "@Mochi 发张群图",
                "mentions": [contact_id]
            })),
        )
        .await;
    assert_eq!(
        group_trigger.status,
        StatusCode::CREATED,
        "{}",
        group_trigger.body
    );
    assert_eq!(worker.run_once().await.unwrap(), 1);
    let group_history = app
        .get(
            &format!("/api/v1/conversations/{group_conv}/messages"),
            Some(&friend.token),
        )
        .await;
    assert_eq!(
        group_history.status,
        StatusCode::OK,
        "{}",
        group_history.body
    );
    assert_neutral(&group_history.body);
    let group_ai = &group_history.body["items"][0];
    assert_eq!(group_ai["content_type"], "image", "{}", group_ai);
    assert_eq!(group_ai["source"], "ai");
    assert_eq!(group_ai["sender_id"], contact_id);
    let group_ai_msg_id = group_ai["id"].as_str().unwrap().to_string();
    let group_ai_att = group_ai["attachments"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let group_ai_url = group_ai["attachments"][0]["url"]
        .as_str()
        .unwrap()
        .to_string();
    let (status, _, bytes) = raw_request(
        &app,
        Method::GET,
        path_and_query(&group_ai_url),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "group member reads AI image");
    assert_eq!(bytes, b"AI-PNG-BYTES");
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{group_ai_att}/content"),
            Some(&friend.token)
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{group_ai_att}/content"),
            Some(&stranger.token)
        )
        .await,
        StatusCode::FORBIDDEN
    );
    let del_group_ai = app
        .post(
            &format!("/api/v1/conversations/{group_conv}/messages/{group_ai_msg_id}/delete"),
            Some(&owner.token),
            None,
        )
        .await;
    assert_eq!(del_group_ai.status, StatusCode::OK, "{}", del_group_ai.body);
    assert_all_paths_revoked(
        &app,
        &group_ai_att,
        &group_ai_url,
        &format!("\"{group_ai_att}\""),
        &[&owner.token, &friend.token, &stranger.token],
    )
    .await;
    assert!(
        mock.is_empty(),
        "all revoked/cleaned media objects should be gone"
    );

    let _ = std::fs::remove_dir_all(&app.state.config.workspace_root);
}

#[tokio::test]
async fn complete_uses_immutable_key_and_blocks_post_complete_overwrite() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let app =
        build_test_app_with(app_config(&mock_url), Arc::new(StubReplyEngine), None, None).await;
    let alice = user(&app, "f1_alice", "Alice").await;
    let bob = user(&app, "f1_bob", "Bob").await;
    befriend(&app, &alice, &bob).await;
    let (conv, _) = start_direct(&app, &alice, &bob.id).await;

    // ---- chat image: complete moves bytes to a server-only immutable key ----
    let (att_id, upload_url, headers) = create_upload_slot(
        &app,
        &alice.token,
        "chat_image",
        "small.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    let old_key = s3_key(&upload_url);
    put_object_bytes(&upload_url, &headers, PNG_HEADER).await;
    assert!(mock.contains(&old_key));
    let complete = app
        .post(
            &format!("/api/v1/media/uploads/{att_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_eq!(complete.status, StatusCode::OK, "{}", complete.body);
    let stable_url = complete.body["url"].as_str().unwrap().to_string();
    let row = app
        .state
        .repos
        .attachments
        .find(Uuid::parse_str(&att_id).unwrap())
        .await
        .unwrap()
        .expect("attachment row");
    let final_key = format!("/{}/{}", row.bucket, row.object_key);
    assert_eq!(row.status, AttachmentStatus::Ready);
    assert_ne!(final_key, old_key);
    assert!(
        row.object_key.contains("/final/"),
        "final key must be server-only: {}",
        row.object_key
    );
    assert!(
        !mock.contains(&old_key),
        "temporary presigned key must be deleted after complete"
    );
    let stored = mock.get(&final_key).expect("final object exists");
    assert_eq!(stored.bytes, PNG_HEADER);
    assert_eq!(stored.content_type, "image/png");

    // The presigned PUT URL is still accepted by object storage, but it only
    // targets the unreferenced temporary key and cannot touch the final key.
    let mut inflated = vec![0x89u8, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    inflated.resize(4096, 0x41);
    put_object_bytes(&upload_url, &headers, &inflated).await;
    assert!(
        mock.contains(&old_key),
        "overwrite attempt only lands on the unreferenced temporary key"
    );
    let final_after = mock.get(&final_key).expect("final object still exists");
    assert_eq!(final_after.bytes, PNG_HEADER);

    // Stable URL / Bearer / HEAD all keep serving the original validated bytes.
    let path = path_and_query(&stable_url);
    let (status, resp_headers, bytes) =
        raw_request(&app, Method::GET, path, None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        bytes, PNG_HEADER,
        "post-complete overwrite must not be served"
    );
    assert_eq!(
        resp_headers
            .get(header::CONTENT_LENGTH)
            .unwrap()
            .to_str()
            .unwrap(),
        PNG_HEADER.len().to_string()
    );
    assert_eq!(resp_headers.get(header::CONTENT_TYPE).unwrap(), "image/png");
    assert_eq!(
        resp_headers.get(header::ETAG).unwrap().to_str().unwrap(),
        format!("\"{att_id}\"")
    );
    let (status, _, bytes) = raw_request(
        &app,
        Method::GET,
        &format!("/api/v1/media/{att_id}/content"),
        Some(&alice.token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bytes, PNG_HEADER);
    let (status, head_headers, _) = raw_request(&app, Method::HEAD, path, None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        head_headers
            .get(header::CONTENT_LENGTH)
            .unwrap()
            .to_str()
            .unwrap(),
        PNG_HEADER.len().to_string()
    );

    // Recall revokes the attachment and deletes the final object; the old
    // presigned URL can still write only to the dead temporary key.
    let msg = app
        .post(
            &format!("/api/v1/conversations/{conv}/messages"),
            Some(&alice.token),
            Some(json!({
                "client_msg_id": Uuid::new_v4().to_string(),
                "content_type": "image",
                "attachment_ids": [att_id]
            })),
        )
        .await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    let recalled = app
        .delete(
            &format!("/api/v1/conversations/{conv}/messages/{}", msg.id()),
            Some(&alice.token),
        )
        .await;
    assert_eq!(recalled.status, StatusCode::OK, "{}", recalled.body);
    assert!(
        !mock.contains(&final_key),
        "recalled final object must be deleted"
    );
    put_object_bytes(&upload_url, &headers, &inflated).await;
    assert!(
        mock.contains(&old_key),
        "old presign can only recreate the dead temporary key"
    );
    assert!(!mock.contains(&final_key));
    assert_eq!(
        media_status(&app, path, None).await,
        StatusCode::NOT_FOUND,
        "recalled stable URL must stay 404 after re-PUT to old presign"
    );
    assert_eq!(
        media_status(
            &app,
            &format!("/api/v1/media/{att_id}/content"),
            Some(&alice.token)
        )
        .await,
        StatusCode::NOT_FOUND
    );

    // ---- direct delete: same immutability guarantee ----
    let (del_id, del_upload_url, del_headers) = create_upload_slot(
        &app,
        &alice.token,
        "chat_image",
        "delete-me.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    put_object_bytes(&del_upload_url, &del_headers, PNG_HEADER).await;
    let del_complete = app
        .post(
            &format!("/api/v1/media/uploads/{del_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_eq!(del_complete.status, StatusCode::OK, "{}", del_complete.body);
    let del_url = del_complete.body["url"].as_str().unwrap().to_string();
    let del_row = app
        .state
        .repos
        .attachments
        .find(Uuid::parse_str(&del_id).unwrap())
        .await
        .unwrap()
        .unwrap();
    let del_final_key = format!("/{}/{}", del_row.bucket, del_row.object_key);
    assert!(mock.contains(&del_final_key));
    let deleted = app
        .delete(&format!("/api/v1/media/{del_id}"), Some(&alice.token))
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert!(!mock.contains(&del_final_key));
    put_object_bytes(&del_upload_url, &del_headers, &inflated).await;
    assert_eq!(
        media_status(&app, path_and_query(&del_url), None).await,
        StatusCode::NOT_FOUND,
        "deleted attachment must not become readable via old presign"
    );
    assert!(!mock.contains(&del_final_key));
}

#[tokio::test]
async fn complete_rejections_delete_temp_and_copied_objects() {
    let (mock_url, mock) = spawn_mock_s3().await;
    let mut cfg = app_config(&mock_url);
    cfg.media_orphan_ttl_secs = 1;
    let app = build_test_app_with(cfg, Arc::new(StubReplyEngine), None, None).await;
    let alice = user(&app, "f2_alice", "Alice").await;
    let alice_uuid = Uuid::parse_str(&alice.id).unwrap();

    // Invalid copy (size mismatch) is rejected and both the copied final key
    // and the temporary uploaded object are deleted.
    let (bad_id, bad_url, bad_headers) = create_upload_slot(
        &app,
        &alice.token,
        "chat_image",
        "bad.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    let mut inflated = vec![0x89u8, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
    inflated.resize(4096, 0x41);
    put_object_bytes(&bad_url, &bad_headers, &inflated).await;
    let bad_complete = app
        .post(
            &format!("/api/v1/media/uploads/{bad_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &bad_complete,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(bad_complete.body["error"]["details"]["field"], "size_bytes");
    assert!(
        mock.is_empty(),
        "invalid copy and temp object must be deleted: {:?}",
        mock.keys()
    );
    let bad_row = app
        .state
        .repos
        .attachments
        .find(Uuid::parse_str(&bad_id).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(bad_row.status, AttachmentStatus::Deleted);

    // Expired pending upload: completion is refused and the already-uploaded
    // object is removed (F2).
    let (exp_id, exp_url, exp_headers) = create_upload_slot(
        &app,
        &alice.token,
        "chat_image",
        "expired.png",
        "image/png",
        PNG_HEADER.len() as i64,
    )
    .await;
    let exp_key = s3_key(&exp_url);
    put_object_bytes(&exp_url, &exp_headers, PNG_HEADER).await;
    assert!(mock.contains(&exp_key));
    tokio::time::sleep(std::time::Duration::from_millis(2300)).await;
    let exp_complete = app
        .post(
            &format!("/api/v1/media/uploads/{exp_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &exp_complete,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(
        exp_complete.body["error"]["details"]["field"],
        "attachment_id"
    );
    assert!(
        !mock.contains(&exp_key),
        "expired pending object must be deleted"
    );
    assert!(
        mock.is_empty(),
        "no orphan objects after expired completion: {:?}",
        mock.keys()
    );
    let exp_row = app
        .state
        .repos
        .attachments
        .find(Uuid::parse_str(&exp_id).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(exp_row.status, AttachmentStatus::Deleted);

    // Policy recheck failure also removes an already-uploaded object (F2).
    let policy_id = Uuid::new_v4();
    let policy_key = format!("u/{alice_uuid}/chat_image/{policy_id}/policy.svg");
    let bucket = app.state.config.s3.bucket.clone();
    let svg = b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
    app.state
        .repos
        .attachments
        .create(Attachment {
            id: policy_id,
            uploader_id: alice_uuid,
            purpose: AttachmentPurpose::ChatImage,
            bucket: bucket.clone(),
            object_key: policy_key.clone(),
            original_filename: "policy.svg".into(),
            mime_type: "image/svg+xml".into(),
            size_bytes: svg.len() as i64,
            width: None,
            height: None,
            sha256: None,
            status: AttachmentStatus::Pending,
            created_at: chrono::Utc::now(),
            completed_at: None,
            deleted_at: None,
        })
        .await
        .unwrap();
    let presigned = zakchat_server::storage::ObjectStorage::presign_put(
        app.state.storage.as_ref(),
        &bucket,
        &policy_key,
        300,
    )
    .unwrap();
    put_object_bytes(
        &presigned.url,
        &[json!({"name": "Content-Type", "value": "image/svg+xml"})],
        svg,
    )
    .await;
    let policy_mock_key = format!("/{}/{}", bucket, policy_key);
    assert!(mock.contains(&policy_mock_key));
    let policy_complete = app
        .post(
            &format!("/api/v1/media/uploads/{policy_id}/complete"),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_error(
        &policy_complete,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    assert_eq!(
        policy_complete.body["error"]["details"]["field"],
        "mime_type"
    );
    assert!(
        !mock.contains(&policy_mock_key),
        "policy-rejected object must be deleted"
    );
    assert!(
        mock.is_empty(),
        "no orphan objects after policy rejection: {:?}",
        mock.keys()
    );
}
