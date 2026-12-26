//! `zakchat-gateway` binary: host-side sandbox gateway (`sandbox-gateway`
//! service, HTTP :8090 + forward proxy :3128). Holds the LLM provider key;
//! sandboxes only ever receive short-lived `SANDBOX_TOKEN` JWTs.

use zakchat_server::gateway::run_from_env;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();
    run_from_env().await
}
