//! Periodic cleanup of expired pending uploads and orphaned/revoked message
//! attachments (`MEDIA_ORPHAN_TTL_SECS`, default 24h).

use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::state::AppState;

const CLEANUP_BATCH_SIZE: i64 = 200;

pub struct MediaCleanupWorker {
    state: Arc<AppState>,
}

impl MediaCleanupWorker {
    pub fn new(state: Arc<AppState>) -> Self {
        Self { state }
    }

    /// Runs one cleanup pass at `now`; returns invalidated attachment count.
    pub async fn run_once_at(&self, now: DateTime<Utc>) -> usize {
        crate::services::media::cleanup_orphan_attachments(&self.state, now, CLEANUP_BATCH_SIZE)
            .await
    }

    pub async fn run_once(&self) -> usize {
        self.run_once_at(Utc::now()).await
    }

    pub fn spawn(self, cancel: CancellationToken) -> JoinHandle<()> {
        tokio::spawn(async move {
            let interval =
                Duration::from_secs(self.state.config.media_cleanup_interval_secs.max(1));
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(interval) => {
                        let cleaned = self.run_once().await;
                        if cleaned > 0 {
                            tracing::info!(cleaned, "media cleanup pass finished");
                        }
                    }
                }
            }
        })
    }
}
