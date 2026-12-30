mod common;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use uuid::Uuid;

#[tokio::test]
async fn upload_lifecycle_permissions_and_limits() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let bob = user(&app, "bob_01", "Bob").await;

    let created = app.post("/api/v1/media/uploads", Some(&alice.token), Some(json!({
        "purpose": "chat_image", "filename": "cat.png", "mime_type": "image/png", "size_bytes": 2048
    }))).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["method"], "PUT");
    assert!(created.body["upload_url"]
        .as_str()
        .unwrap()
        .contains("X-Amz-Signature="));
    assert!(created.body["upload_url"].as_str().unwrap().contains("/u/"));
    assert!(created.body["expires_at"].is_string());
    let headers = created.arr("headers");
    assert!(headers
        .iter()
        .any(|h| h["name"] == "Content-Type" && h["value"] == "image/png"));
    let attachment_id = created.body["attachment_id"].as_str().unwrap().to_string();

    // Purpose / mime / size validation
    let bad_mime = app.post("/api/v1/media/uploads", Some(&alice.token), Some(json!({
        "purpose": "avatar", "filename": "x.pdf", "mime_type": "application/pdf", "size_bytes": 10
    }))).await;
    assert_error(
        &bad_mime,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let bad_file = app.post("/api/v1/media/uploads", Some(&alice.token), Some(json!({
        "purpose": "chat_file", "filename": "x.bin", "mime_type": "not a mime", "size_bytes": 10
    }))).await;
    assert_error(
        &bad_file,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );
    let too_large = app.post("/api/v1/media/uploads", Some(&alice.token), Some(json!({
        "purpose": "chat_file", "filename": "big.bin", "mime_type": "application/octet-stream", "size_bytes": 104_857_601i64
    }))).await;
    assert_error(
        &too_large,
        StatusCode::PAYLOAD_TOO_LARGE,
        "payload_too_large",
    );
    let bad_sha = app.post("/api/v1/media/uploads", Some(&alice.token), Some(json!({
        "purpose": "chat_file", "filename": "a.bin", "mime_type": "application/octet-stream", "size_bytes": 10, "sha256": "zz"
    }))).await;
    assert_error(
        &bad_sha,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Another user cannot complete or read it; pending attachment cannot be sent.
    let complete_other = app
        .post(
            &format!("/api/v1/media/uploads/{attachment_id}/complete"),
            Some(&bob.token),
            Some(json!({})),
        )
        .await;
    assert_error(&complete_other, StatusCode::FORBIDDEN, "forbidden");
    let get_other = app
        .get(&format!("/api/v1/media/{attachment_id}"), Some(&bob.token))
        .await;
    assert_error(&get_other, StatusCode::FORBIDDEN, "forbidden");
    let get_own = app
        .get(
            &format!("/api/v1/media/{attachment_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(get_own.status, StatusCode::OK);
    assert_eq!(get_own.body["status"], "pending");
    assert!(get_own.body["url"].is_null());

    befriend(&app, &alice, &bob).await;
    let (conv_id, _) = start_direct(&app, &alice, &bob.id).await;
    let pending_send = app.post(&format!("/api/v1/conversations/{conv_id}/messages"), Some(&alice.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "content_type": "image", "attachment_ids": [attachment_id]
    }))).await;
    assert_error(
        &pending_send,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    put_object_bytes(
        created.str("upload_url"),
        created.arr("headers"),
        &vec![b'x'; 2048],
    )
    .await;
    let complete = app
        .post(
            &format!("/api/v1/media/uploads/{attachment_id}/complete"),
            Some(&alice.token),
            Some(json!({"width": 640, "height": 480})),
        )
        .await;
    assert_eq!(complete.status, StatusCode::OK, "{}", complete.body);
    assert_eq!(complete.body["status"], "ready");
    assert_eq!(complete.body["width"], 640);
    assert_eq!(complete.body["height"], 480);
    let content_url = complete.body["url"].as_str().unwrap();
    assert!(content_url.starts_with("http://localhost:8080/api/v1/media/"));
    assert!(content_url.contains("/content?token="));
    assert!(complete.body["url_expires_at"].is_null());
    let complete_again = app
        .post(
            &format!("/api/v1/media/uploads/{attachment_id}/complete"),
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
    assert_eq!(complete_again.body["id"], attachment_id);
    assert_eq!(complete_again.body["status"], "ready");
    assert_eq!(complete_again.body["url"], content_url);
    assert_eq!(complete_again.body["width"], 640);

    let get_ready = app
        .get(
            &format!("/api/v1/media/{attachment_id}"),
            Some(&alice.token),
        )
        .await;
    assert_eq!(get_ready.body["status"], "ready");

    // Send message using the ready attachment, then deleting it is a conflict.
    let msg = app.post(&format!("/api/v1/conversations/{conv_id}/messages"), Some(&alice.token), Some(json!({
        "client_msg_id": Uuid::new_v4().to_string(), "content_type": "image", "attachment_ids": [attachment_id]
    }))).await;
    assert_eq!(msg.status, StatusCode::CREATED, "{}", msg.body);
    let delete_linked = app
        .delete(
            &format!("/api/v1/media/{attachment_id}"),
            Some(&alice.token),
        )
        .await;
    assert_error(&delete_linked, StatusCode::CONFLICT, "conflict");

    // Unlinked attachment can be deleted; afterwards it is hidden.
    let loose = upload_ready(&app, &alice.token, "moment_image", "loose.png", "image/png").await;
    let delete_loose = app
        .delete(&format!("/api/v1/media/{loose}"), Some(&alice.token))
        .await;
    assert_eq!(delete_loose.status, StatusCode::NO_CONTENT);
    let get_deleted = app
        .get(&format!("/api/v1/media/{loose}"), Some(&alice.token))
        .await;
    assert_error(&get_deleted, StatusCode::NOT_FOUND, "not_found");
    let delete_other = app
        .delete(&format!("/api/v1/media/{loose}"), Some(&bob.token))
        .await;
    assert_error(&delete_other, StatusCode::FORBIDDEN, "forbidden");

    let ghost = app
        .get(
            "/api/v1/media/00000000-0000-0000-0000-000000000099",
            Some(&alice.token),
        )
        .await;
    assert_error(&ghost, StatusCode::NOT_FOUND, "not_found");
}

#[tokio::test]
async fn media_presign_sanitizes_file_name() {
    let app = test_app().await;
    let alice = user(&app, "alice_01", "Alice").await;
    let res = app.post("/api/v1/media/uploads", Some(&alice.token), Some(json!({
        "purpose": "chat_file", "filename": "../../etc/passwd", "mime_type": "text/plain", "size_bytes": 10
    }))).await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    let url = res.str("upload_url");
    assert!(!url.contains("/../"));
    assert!(url.contains("etc_passwd"));
}
