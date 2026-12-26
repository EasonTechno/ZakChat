//! ZakChat server binary (P2): axum REST + PostgreSQL + S3/MinIO presigning +
//! WebSocket dev channel / MobileIMSDK sidecar transport + VC workers.
//!
//! `APP_ROLE=all` (default) runs API + workers together; `APP_ROLE=api` or
//! `APP_ROLE=worker` splits them for the compose `server` / `worker` topology.

use std::sync::Arc;

use anyhow::{Context, Result};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use zakchat_server::config::{ensure_valid_config, Config};
use zakchat_server::db;
use zakchat_server::realtime::{
    CompositeTransport, HubTransport, ImTargetDirectory, RealtimeTransport, RepoImTargetDirectory,
    SidecarTransport, WsHub,
};
use zakchat_server::repos::Repos;
use zakchat_server::routes::build_router;
use zakchat_server::runtime::build_execution_runtime_with;
use zakchat_server::services::mail::build_email_sender;
use zakchat_server::services::reply::ToolRegistry;
use zakchat_server::services::sandbox::SandboxOrchestrator;
use zakchat_server::services::sandbox_proxy::{
    serve_worker_sandbox_http, ProxySandboxOrchestrator,
};
use zakchat_server::state::AppState;
use zakchat_server::storage::{ObjectStorage, S3Presigner};
use zakchat_server::workers::spawn_workers;

#[tokio::main]
async fn main() -> Result<()> {
    dotenvy::dotenv().ok();
    init_tracing();
    let config = Config::from_env()?;
    ensure_valid_config(&config)?;

    let migrate_only = std::env::args().any(|a| a == "--migrate" || a == "migrate");
    let pool = db::connect(&config.database_url, config.database_max_connections).await?;
    if migrate_only {
        db::run_migrations(&pool).await?;
        tracing::info!("database migrations applied");
        return Ok(());
    }
    if config.database_auto_migrate {
        db::run_migrations(&pool).await?;
    }

    let repos = Repos::postgres(pool.clone());
    let ws_hub = Arc::new(WsHub::new());
    let storage: Arc<dyn ObjectStorage> = Arc::new(S3Presigner::from_config(&config.s3)?);

    let mut transports: Vec<Arc<dyn RealtimeTransport>> =
        vec![Arc::new(HubTransport::new(ws_hub.clone()))];
    if let (Some(url), Some(token)) = (&config.im_sidecar_url, &config.internal_token) {
        let directory: Arc<dyn ImTargetDirectory> =
            Arc::new(RepoImTargetDirectory::new(repos.clone()));
        transports.push(Arc::new(
            SidecarTransport::new(url.clone(), token.clone(), directory)
                .with_retry(config.sidecar_retry_attempts, config.sidecar_retry_base_ms),
        ));
        tracing::info!(sidecar = %url, "realtime transport: hub + MobileIMSDK sidecar bridge");
    } else {
        tracing::info!(
            "realtime transport: in-process WS dev hub (MobileIMSDK sidecar not configured)"
        );
    }
    let realtime: Arc<dyn RealtimeTransport> = Arc::new(CompositeTransport::new(transports));

    let role = std::env::var("APP_ROLE")
        .ok()
        .map(|r| r.trim().to_ascii_lowercase())
        .filter(|r| !r.is_empty())
        .unwrap_or_else(|| "all".to_string());
    if !matches!(role.as_str(), "all" | "api" | "worker") {
        anyhow::bail!("APP_ROLE must be all, api or worker (got {role})");
    }
    // API role without docker.sock forwards sandbox mutations to the worker's
    // internal HTTP server (docs/architecture.md §6.3).
    let sandbox_override: Option<Arc<dyn SandboxOrchestrator>> = if role == "api" {
        config.sandbox_worker_url.as_ref().map(|url| {
            Arc::new(ProxySandboxOrchestrator::new(
                url.clone(),
                config.internal_token.clone().unwrap_or_default(),
            )) as Arc<dyn SandboxOrchestrator>
        })
    } else {
        None
    };
    let runtime = build_execution_runtime_with(&config, &repos, sandbox_override)?;
    tracing::info!(
        runner = %config.sandbox_runner,
        role = %role,
        redis = config.redis_url.is_some(),
        mail_enabled = config.mail_enabled,
        "execution runtime configured"
    );
    let email_sender = build_email_sender(&config);
    let state = Arc::new(AppState::new(
        config.clone(),
        repos,
        Some(pool),
        storage,
        realtime,
        ws_hub,
        runtime.reply_engine,
        Arc::new(ToolRegistry::default()),
        runtime.sandbox_orchestrator,
        runtime.vc_queue,
        runtime.contact_lock,
        runtime.sandbox_jwt,
        email_sender,
    ));
    let cancel = CancellationToken::new();
    let worker_handles = if matches!(role.as_str(), "all" | "worker") {
        spawn_workers(state.clone(), cancel.clone())
    } else {
        Vec::new()
    };
    if role == "worker" {
        tokio::spawn(serve_worker_sandbox_http(
            state.clone(),
            config.worker_internal_addr.clone(),
            cancel.clone(),
        ));
    }

    let result: std::io::Result<()> = if matches!(role.as_str(), "all" | "api") {
        let app = build_router(state);
        let bind_addr = config.bind_addr();
        let listener = TcpListener::bind(&bind_addr)
            .await
            .with_context(|| format!("failed to bind {bind_addr}"))?;
        tracing::info!(addr = %bind_addr, env = %config.env, role = %role, "zakchat server listening");
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown_signal())
            .await
    } else {
        tracing::info!(role = %role, "zakchat worker started (API listener disabled)");
        shutdown_signal().await;
        Ok(())
    };
    cancel.cancel();
    for handle in worker_handles {
        let _ = handle.await;
    }
    result.context("server exited with error")
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = terminate => {} }
}
