//! Latest APK release metadata for in-app updates.

use std::path::Path;

use crate::error::{AppError, AppResult};
use crate::models::app_release::{AppReleaseMetadata, AppReleaseView};
use crate::state::AppState;

pub const LATEST_APK_FILENAME: &str = "ZakChat-latest.apk";
pub const METADATA_FILENAME: &str = "latest.json";
/// Nginx-served stable download path on the same IP/HTTPS origin.
pub const LATEST_APK_PUBLIC_PATH: &str = "/downloads/zakchat/latest.apk";
pub const RELEASE_CACHE_CONTROL: &str = "public, max-age=300";

pub fn latest_view(state: &AppState) -> AppResult<AppReleaseView> {
    let dir = Path::new(&state.config.app_releases_dir);
    let metadata_path = dir.join(METADATA_FILENAME);
    let apk_path = dir.join(LATEST_APK_FILENAME);
    let raw = match std::fs::read_to_string(&metadata_path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::not_found());
        }
        Err(err) => {
            return Err(AppError::internal(anyhow::anyhow!(
                "failed to read release metadata: {err}"
            )))
        }
    };
    let meta: AppReleaseMetadata = serde_json::from_str(&raw)
        .map_err(|err| AppError::internal(anyhow::anyhow!("invalid release metadata: {err}")))?;
    let apk_meta = std::fs::metadata(&apk_path).map_err(|_| AppError::not_found())?;
    if !apk_meta.is_file() {
        return Err(AppError::not_found());
    }
    if meta.size != apk_meta.len() as i64 {
        return Err(AppError::internal(anyhow::anyhow!(
            "release metadata size {} does not match APK size {}",
            meta.size,
            apk_meta.len()
        )));
    }
    if meta.version_name.trim().is_empty()
        || meta.version_code <= 0
        || meta.sha256.len() != 64
        || meta.size <= 0
    {
        return Err(AppError::internal(anyhow::anyhow!(
            "release metadata is incomplete"
        )));
    }
    Ok(AppReleaseView {
        version_name: meta.version_name,
        version_code: meta.version_code,
        apk_url: format!(
            "{}{}",
            state.config.public_base_url.trim_end_matches('/'),
            LATEST_APK_PUBLIC_PATH
        ),
        sha256: meta.sha256,
        size: meta.size,
        notes: meta.notes,
        published_at: meta.published_at,
    })
}
