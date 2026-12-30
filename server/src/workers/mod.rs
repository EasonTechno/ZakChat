//! Background workers.

pub mod distillation_worker;
pub mod media_cleanup_worker;
pub mod reply_worker;

use std::sync::Arc;

use std::time::Duration;

use chrono::Utc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub use distillation_worker::DistillationWorker;
pub use media_cleanup_worker::MediaCleanupWorker;
pub use reply_worker::ReplyWorker;

use crate::state::AppState;

pub fn spawn_workers(state: Arc<AppState>, cancel: CancellationToken) -> Vec<JoinHandle<()>> {
    let mut handles = Vec::new();
    if state.config.reply_worker_enabled {
        let worker = ReplyWorker::new(state.clone());
        handles.push(tokio::spawn(worker.run(cancel.clone())));
    }
    if state.config.distill_worker_enabled {
        let worker = DistillationWorker::new(state.clone());
        handles.push(tokio::spawn(worker.run(cancel.clone())));
    }
    if state.config.media_cleanup_enabled {
        let worker = MediaCleanupWorker::new(state.clone());
        handles.push(worker.spawn(cancel.clone()));
    }
    if state.config.sandbox_enabled {
        let state = state.clone();
        let cancel = cancel.clone();
        handles.push(tokio::spawn(async move {
            let interval = Duration::from_millis(state.config.sandbox_idle_sweep_interval_ms.max(1_000));
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(interval) => {
                        if let Ok(stopped) = state.sandbox_orchestrator.sweep_idle(Utc::now()).await {
                            if stopped > 0 {
                                tracing::info!(stopped, "idle sandboxes stopped");
                            }
                        }
                    }
                }
            }
        }));
    }
    handles
}

#[allow(dead_code)]
pub fn outbox_placeholder() {}
