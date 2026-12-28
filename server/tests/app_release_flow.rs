mod common;

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use common::*;
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;
use uuid::Uuid;
use zakchat_server::config::Config;
use zakchat_server::services::reply::StubReplyEngine;

struct ReleaseDir {
    path: PathBuf,
}

impl ReleaseDir {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("zakchat-release-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn publish(
        &self,
        apk: &[u8],
        version_name: &str,
        version_code: i64,
        sha256: &str,
        notes: &str,
    ) {
        // Atomic-style replace: write temp files then rename, leaving only the latest.
        std::fs::write(self.path.join("ZakChat-latest.apk.tmp"), apk).unwrap();
        std::fs::rename(
            self.path.join("ZakChat-latest.apk.tmp"),
            self.path.join("ZakChat-latest.apk"),
        )
        .unwrap();
        let meta = json!({
            "versionName": version_name,
            "versionCode": version_code,
            "sha256": sha256,
            "size": apk.len(),
            "notes": notes,
            "published_at": "2026-12-28T12:00:00Z"
        });
        std::fs::write(self.path.join("latest.json.tmp"), meta.to_string()).unwrap();
        std::fs::rename(
            self.path.join("latest.json.tmp"),
            self.path.join("latest.json"),
        )
        .unwrap();
        // Keep only one APK in the releases dir.
        for entry in std::fs::read_dir(&self.path).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".apk") && name != "ZakChat-latest.apk" {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

impl Drop for ReleaseDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

async fn get_raw(
    app: &TestApp,
    path: &str,
    if_none_match: Option<&str>,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let mut builder = Request::builder().method("GET").uri(path);
    if let Some(inm) = if_none_match {
        builder = builder.header(header::IF_NONE_MATCH, inm);
    }
    let response = app
        .router
        .clone()
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .to_vec();
    (status, headers, bytes)
}

#[tokio::test]
async fn latest_release_metadata_cache_and_update() {
    let dir = ReleaseDir::new();
    let sha1 = "a".repeat(64);
    let apk1 = b"fake-apk-v1-payload";
    dir.publish(apk1, "0.1.5", 6, &sha1, "0.1.5 notes");
    let mut config = Config::for_tests();
    config.app_releases_dir = dir.path.to_string_lossy().to_string();
    let app = build_test_app_with(config, Arc::new(StubReplyEngine), None, None).await;

    // Anonymous request returns metadata with sensible caching headers.
    let (status, headers, body) = get_raw(&app, "/api/v1/app/latest", None).await;
    assert_eq!(status, StatusCode::OK);
    let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(parsed["versionName"], "0.1.5");
    assert_eq!(parsed["versionCode"], 6);
    assert_eq!(
        parsed["apk_url"],
        "http://localhost:8080/downloads/zakchat/latest.apk"
    );
    assert_eq!(parsed["sha256"], sha1);
    assert_eq!(parsed["size"], apk1.len() as i64);
    assert_eq!(parsed["notes"], "0.1.5 notes");
    assert_eq!(parsed["published_at"], "2026-12-28T12:00:00Z");
    let cache = headers
        .get(header::CACHE_CONTROL)
        .unwrap()
        .to_str()
        .unwrap();
    assert_eq!(cache, "public, max-age=300");
    let etag = headers
        .get(header::ETAG)
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(etag, format!("\"{sha1}\""));

    // Conditional GET with the current ETag -> 304.
    let (status, _, body) = get_raw(&app, "/api/v1/app/latest", Some(&etag)).await;
    assert_eq!(status, StatusCode::NOT_MODIFIED);
    assert!(body.is_empty());
    // Stale ETag -> full 200 again.
    let (status, _, _) = get_raw(&app, "/api/v1/app/latest", Some("\"stale\"")).await;
    assert_eq!(status, StatusCode::OK);

    // Publishing a newer release replaces metadata (old APK is gone from disk).
    let sha2 = "b".repeat(64);
    dir.publish(b"fake-apk-v2-payload", "0.1.6", 7, &sha2, "0.1.6 notes");
    let apk_files: Vec<String> = std::fs::read_dir(&dir.path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .filter(|n| n.ends_with(".apk"))
        .collect();
    assert_eq!(apk_files, vec!["ZakChat-latest.apk".to_string()]);

    let (status, _, body) = get_raw(&app, "/api/v1/app/latest", None).await;
    assert_eq!(status, StatusCode::OK);
    let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(parsed["versionName"], "0.1.6");
    assert_eq!(parsed["versionCode"], 7);
    assert_eq!(parsed["sha256"], sha2);
    assert_eq!(parsed["size"], b"fake-apk-v2-payload".len() as i64);
}

#[tokio::test]
async fn latest_release_missing_or_corrupt_returns_errors() {
    let dir = ReleaseDir::new();
    let mut config = Config::for_tests();
    config.app_releases_dir = dir.path.to_string_lossy().to_string();
    let app = build_test_app_with(config.clone(), Arc::new(StubReplyEngine), None, None).await;

    // No metadata yet -> 404.
    let (status, _, body) = get_raw(&app, "/api/v1/app/latest", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(parsed["error"]["code"], "not_found");

    // Metadata without the APK file -> 404.
    std::fs::write(
        dir.path.join("latest.json"),
        json!({
            "versionName": "0.1.5", "versionCode": 6, "sha256": "c".repeat(64),
            "size": 3, "notes": "", "published_at": "2026-12-28T12:00:00Z"
        })
        .to_string(),
    )
    .unwrap();
    let (status, _, _) = get_raw(&app, "/api/v1/app/latest", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Size mismatch (corrupt metadata/APK pair) -> internal_error.
    std::fs::write(dir.path.join("ZakChat-latest.apk"), b"abc").unwrap();
    let (status, _, _) = get_raw(&app, "/api/v1/app/latest", None).await;
    assert_eq!(status, StatusCode::OK);
    std::fs::write(
        dir.path.join("latest.json"),
        json!({
            "versionName": "0.1.5", "versionCode": 6, "sha256": "c".repeat(64),
            "size": 99, "notes": "", "published_at": "2026-12-28T12:00:00Z"
        })
        .to_string(),
    )
    .unwrap();
    let (status, _, body) = get_raw(&app, "/api/v1/app/latest", None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(parsed["error"]["code"], "internal_error");

    // Invalid JSON -> internal_error.
    std::fs::write(dir.path.join("latest.json"), "not-json").unwrap();
    let (status, _, _) = get_raw(&app, "/api/v1/app/latest", None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}
