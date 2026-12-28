//! P2 runtime wiring: picks the execution backends from configuration.
//!
//! - `SANDBOX_RUNNER=docker`: real `DockerSandboxOrchestrator` (bollard, worker
//!   talks to the Docker Engine API) + `DockerExecPiExecutor` (lazy start,
//!   `docker exec -i` the configured agent CLI inside `zakchat-vc-{contact}`).
//! - `SANDBOX_RUNNER=local`: `LocalPiCliExecutor` spawns the agent CLI on host
//!   (development / tests; sandbox HTTP endpoints stay `503 sandbox_unavailable`).
//! - `SANDBOX_RUNNER=stub`: `StubReplyEngine` + placeholder orchestrator.

use std::sync::Arc;

use anyhow::Result;

use crate::config::Config;
use crate::repos::Repos;
use crate::services::ai::{AiService, ByokReplyEngine};
use crate::services::pi::PiReplyEngine;
use crate::services::pi_cli::{
    AgentCliPiAdapter, DockerExecPiExecutor, LocalPiCliExecutor, PiCliSpec,
};
use crate::services::reply::{ReplyEngine, StubReplyEngine};
use crate::services::sandbox::{SandboxOrchestrator, UnimplementedSandboxOrchestrator};
use crate::services::sandbox_docker::{
    BollardDockerBackend, DockerSandboxOrchestrator, SandboxRuntimeConfig,
};
use crate::services::sandbox_token::SandboxJwtService;
use crate::services::vc_queue::{build_queue_and_lock, ContactLock, VcQueue};

pub struct ExecutionRuntime {
    pub reply_engine: Arc<dyn ReplyEngine>,
    pub sandbox_orchestrator: Arc<dyn SandboxOrchestrator>,
    pub vc_queue: Arc<dyn VcQueue>,
    pub contact_lock: Arc<dyn ContactLock>,
    pub sandbox_jwt: SandboxJwtService,
}

/// Builds the runtime exactly as configured by environment variables.
pub fn build_execution_runtime(config: &Config, repos: &Repos) -> Result<ExecutionRuntime> {
    build_execution_runtime_with(config, repos, None)
}

/// Same as [`build_execution_runtime`] but lets tests inject a custom sandbox
/// orchestrator (e.g. `FakeDockerBackend`-backed) while keeping the rest of
/// the wiring identical to production.
pub fn build_execution_runtime_with(
    config: &Config,
    repos: &Repos,
    orchestrator_override: Option<Arc<dyn SandboxOrchestrator>>,
) -> Result<ExecutionRuntime> {
    let (vc_queue, contact_lock) = build_queue_and_lock(config).map_err(anyhow::Error::msg)?;
    let sandbox_jwt =
        SandboxJwtService::new(&config.sandbox_jwt_secret, config.sandbox_token_ttl_secs);
    let cli = PiCliSpec::from_config(config);

    let orchestrator: Arc<dyn SandboxOrchestrator> = match orchestrator_override {
        Some(orchestrator) => orchestrator,
        None if config.sandbox_runner == "docker" => {
            let backend = BollardDockerBackend::connect()?;
            Arc::new(DockerSandboxOrchestrator::new(
                Arc::new(backend),
                repos.clone(),
                SandboxRuntimeConfig::from_config(config),
            ))
        }
        None => Arc::new(UnimplementedSandboxOrchestrator),
    };

    let ai_service = Arc::new(AiService::from_config(config, repos.clone()));
    let engine_mode: &str = match config.reply_engine.as_str() {
        "auto" => {
            if config.sandbox_runner == "stub" {
                "byok"
            } else {
                "pi"
            }
        }
        other => other,
    };
    let reply_engine: Arc<dyn ReplyEngine> = if engine_mode == "byok" {
        Arc::new(ByokReplyEngine::new(ai_service.clone()))
    } else if engine_mode == "stub" {
        Arc::new(StubReplyEngine)
    } else {
        match config.sandbox_runner.as_str() {
            "docker" => {
                let executor =
                    DockerExecPiExecutor::new(orchestrator.clone(), config.sandbox_image.clone());
                let adapter = AgentCliPiAdapter::new(
                    Arc::new(executor),
                    cli,
                    sandbox_jwt.clone(),
                    config.sandbox_gateway_url.clone(),
                )
                .with_proxy_url(Some(config.sandbox_proxy_url.clone()))
                .with_internal_token(config.internal_token.clone());
                Arc::new(PiReplyEngine::with_options(
                    Arc::new(adapter),
                    config.pi_timeout_ms,
                    Vec::new(),
                ))
            }
            "local" => {
                let adapter = AgentCliPiAdapter::new(
                    Arc::new(LocalPiCliExecutor),
                    cli,
                    sandbox_jwt.clone(),
                    config.sandbox_gateway_url.clone(),
                )
                .with_internal_token(config.internal_token.clone());
                Arc::new(PiReplyEngine::with_options(
                    Arc::new(adapter),
                    config.pi_timeout_ms,
                    Vec::new(),
                ))
            }
            // Bubble up config validation errors (already rejected by Config::from_env).
            other => {
                if other != "stub" {
                    anyhow::bail!("unsupported SANDBOX_RUNNER: {other}");
                }
                Arc::new(StubReplyEngine)
            }
        }
    };

    Ok(ExecutionRuntime {
        reply_engine,
        sandbox_orchestrator: orchestrator,
        vc_queue,
        contact_lock,
        sandbox_jwt,
    })
}
