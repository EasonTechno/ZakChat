//! Shared application state.

use std::sync::Arc;

use sqlx::PgPool;

use crate::auth::JwtService;
use crate::config::Config;
use crate::realtime::{RealtimeTransport, WsHub};
use crate::repos::Repos;
use crate::services::ai::AiService;
use crate::services::mail::EmailSender;
use crate::services::media_rate_limit::MediaRateLimiter;
use crate::services::reply::{ReplyEngine, ToolRegistry};
use crate::services::sandbox::SandboxOrchestrator;
use crate::services::sandbox_token::SandboxJwtService;
use crate::services::vc_queue::{ContactLock, VcQueue};
use crate::services::workspace::WorkspaceStore;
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
    /// Docker/Pi sandbox lifecycle port (P2 = `DockerSandboxOrchestrator`).
    pub sandbox_orchestrator: Arc<dyn SandboxOrchestrator>,
    /// Execution queues (`zakchat:vc:trigger` / `zakchat:vc:distill`); DB polling is the fallback.
    pub vc_queue: Arc<dyn VcQueue>,
    /// Distributed per-contact lock (`vc:lock:{contact_id}`) or process-local fallback.
    pub contact_lock: Arc<dyn ContactLock>,
    /// Short-lived `SANDBOX_TOKEN` issuer (shared secret with `sandbox-gateway`).
    pub sandbox_jwt: SandboxJwtService,
    /// Per-contact persistent workspaces + host-side `workspace_*` tool layer.
    pub workspace: Arc<WorkspaceStore>,
    /// Transactional email sender (Resend in production; fake in tests).
    pub email_sender: Arc<dyn EmailSender>,
    /// User-level BYOK AI service (encrypted keys, LLM client, suggestions).
    pub ai: Arc<AiService>,
    /// Sliding-window limiter for media upload/complete/content endpoints.
    pub media_rate_limiter: Arc<MediaRateLimiter>,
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
        vc_queue: Arc<dyn VcQueue>,
        contact_lock: Arc<dyn ContactLock>,
        sandbox_jwt: SandboxJwtService,
        email_sender: Arc<dyn EmailSender>,
    ) -> Self {
        let jwt = JwtService::new(
            &config.jwt_secret,
            &config.im_jwt_secret,
            config.access_token_ttl_secs,
        );
        let workspace = Arc::new(WorkspaceStore::from_config(&config));
        let ai = Arc::new(AiService::from_config(&config, repos.clone()));
        let media_rate_limiter = Arc::new(MediaRateLimiter::new());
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
            vc_queue,
            contact_lock,
            sandbox_jwt,
            workspace,
            email_sender,
            ai,
            media_rate_limiter,
        }
    }
}
