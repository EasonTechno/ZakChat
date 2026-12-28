//! In-app update metadata (`GET /api/v1/app/latest`).
//!
//! Only the newest APK is kept on the server (`ZakChat-latest.apk` +
//! `latest.json` in `APP_RELEASES_DIR`); publishing a new release replaces
//! both atomically and removes older packages.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// On-disk `latest.json` written by `infra/scripts/install-apk.sh`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppReleaseMetadata {
    #[serde(rename = "versionName")]
    pub version_name: String,
    #[serde(rename = "versionCode")]
    pub version_code: i64,
    pub sha256: String,
    pub size: i64,
    #[serde(default)]
    pub notes: String,
    pub published_at: DateTime<Utc>,
}

/// Response body of `GET /api/v1/app/latest`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppReleaseView {
    #[serde(rename = "versionName")]
    pub version_name: String,
    #[serde(rename = "versionCode")]
    pub version_code: i64,
    pub apk_url: String,
    pub sha256: String,
    pub size: i64,
    pub notes: String,
    pub published_at: DateTime<Utc>,
}
