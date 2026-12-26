//! Object storage abstraction (S3 compatible, e.g. MinIO).
//!
//! The server never proxies file bytes: clients upload/download directly to
//! object storage using the presigned URLs produced here.

pub mod s3;

pub use s3::S3Presigner;

use std::collections::BTreeMap;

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
}
