//! Background workers.

pub mod reply_worker;

use std::sync::Arc;

use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

pub use reply_worker::ReplyWorker;

use crate::state::AppState;

pub fn spawn_workers(state: Arc<AppState>, cancel: CancellationToken) -> Vec<JoinHandle<()>> {
    let mut handles = Vec::new();
    if state.config.reply_worker_enabled {
        let worker = ReplyWorker::new(state.clone());
        handles.push(tokio::spawn(worker.run(cancel.clone())));
    }
    handles
}

#[allow(dead_code)]
pub fn outbox_placeholder() {}
