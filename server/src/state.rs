//! Shared application state.

use std::sync::Arc;

use sqlx::PgPool;

use crate::auth::JwtService;
use crate::config::Config;
use crate::realtime::{RealtimeTransport, WsHub};
use crate::repos::Repos;
use crate::services::reply::{ReplyEngine, ToolRegistry};
use crate::services::sandbox::SandboxOrchestrator;
use crate::storage::ObjectStorage;

pub struct AppState {
    pub config: Config,
    pub repos: Repos,
    pub db_pool: Option<PgPool>,
    pub jwt: JwtService,
    pub storage: Arc<dyn ObjectStorage>,
    pub realtime: Arc<dyn RealtimeTransport>,
    pub ws_hub: Arc<WsHub>,
    pub reply_engine: Arc<dyn ReplyEngine>,
    pub tools: Arc<ToolRegistry>,
    /// Docker/Pi sandbox lifecycle port (P1 = `UnimplementedSandboxOrchestrator`).
    pub sandbox_orchestrator: Arc<dyn SandboxOrchestrator>,
}

impl AppState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: Config,
        repos: Repos,
        db_pool: Option<PgPool>,
        storage: Arc<dyn ObjectStorage>,
        realtime: Arc<dyn RealtimeTransport>,
        ws_hub: Arc<WsHub>,
        reply_engine: Arc<dyn ReplyEngine>,
        tools: Arc<ToolRegistry>,
        sandbox_orchestrator: Arc<dyn SandboxOrchestrator>,
    ) -> Self {
        let jwt = JwtService::new(
            &config.jwt_secret,
            &config.im_jwt_secret,
            config.access_token_ttl_secs,
        );
        Self {
            config,
            repos,
            db_pool,
            jwt,
            storage,
            realtime,
            ws_hub,
            reply_engine,
            tools,
            sandbox_orchestrator,
        }
    }
}
