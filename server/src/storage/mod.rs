//! Object storage abstraction (S3 compatible, e.g. MinIO).
//!
//! Uploads still go directly to object storage via presigned PUT. Downloads
//! are served by the API through a stable capability URL
//! (`/api/v1/media/{attachment_id}/content?token=...`) which streams bytes
//! from the internal object store, so URLs never expire in client caches or
//! sync payloads.

pub mod s3;

pub use s3::S3Presigner;

use std::collections::BTreeMap;
use std::pin::Pin;

use async_trait::async_trait;
use bytes::Bytes;
use futures_util::Stream;

use crate::error::AppResult;

#[derive(Debug, Clone)]
pub struct PresignedRequest {
    pub url: String,
    /// HTTP method the client must use (`PUT` for upload, `GET` for download).
    pub method: String,
    /// Headers the client should send with the request.
    pub headers: BTreeMap<String, String>,
    pub expires_in_secs: u64,
}

/// Streaming object body returned by [`ObjectStorage::get_object`].
pub struct ObjectBody {
    pub content_length: Option<u64>,
    pub stream: Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>>,
}

/// Metadata returned by [`ObjectStorage::head_object`].
#[derive(Debug, Clone)]
pub struct ObjectMeta {
    pub content_length: Option<u64>,
    pub content_type: Option<String>,
}

#[async_trait]
pub trait ObjectStorage: Send + Sync {
    fn presign_put(
        &self,
        bucket: &str,
        key: &str,
        expires_in_secs: u64,
    ) -> AppResult<PresignedRequest>;
    fn presign_get(
        &self,
        bucket: &str,
        key: &str,
        expires_in_secs: u64,
    ) -> AppResult<PresignedRequest>;
    /// Fetches an object through the internal endpoint (server-side proxy).
    async fn get_object(&self, bucket: &str, key: &str) -> AppResult<ObjectBody>;
    /// Uploads bytes server-side (e.g. a workspace file published as an AI
    /// reply attachment). Uses the internal endpoint when configured.
    async fn put_object(
        &self,
        bucket: &str,
        key: &str,
        content_type: &str,
        bytes: bytes::Bytes,
    ) -> AppResult<()>;
    /// Server-side copy within the same bucket (S3 CopyObject), preserving
    /// content metadata. Returns `Ok(false)` when the source object does not
    /// exist.
    async fn copy_object(&self, bucket: &str, source_key: &str, dest_key: &str) -> AppResult<bool>;
    /// Fetches object metadata (size/content-type) without downloading bytes.
    /// Returns `Ok(None)` when the object does not exist.
    async fn head_object(&self, bucket: &str, key: &str) -> AppResult<Option<ObjectMeta>>;
    /// Deletes an object; a missing object is treated as success.
    async fn delete_object(&self, bucket: &str, key: &str) -> AppResult<()>;
}
