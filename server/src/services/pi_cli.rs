//! Agent-CLI backed Pi runtime adapter (P2 implementation of `PiAdapter`).
//!
//! Two configurable CLI profiles are supported:
//! - `pi_ndjson` (default): the process reads one [`PiRunRequest`] JSON from
//!   stdin and writes one [`PiRunEvent`] JSON per line (`{"kind":"thought",...}`).
//!   The sandbox image ships `pi-cli` (a small Node wrapper) under this
//!   contract; a real agent CLI can be wrapped the same way.
//! - `claude_stream_json`: `claude -p --output-format stream-json --verbose`
//!   output is translated (assistant text/tool_use, user tool_result, result).
//!
//! Execution is injectable via [`PiCliExecutor`]:
//! - [`LocalPiCliExecutor`]: spawns the CLI locally (dev/tests, fake scripts).
//! - [`DockerExecPiExecutor`]: lazily starts the contact sandbox via
//!   `SandboxOrchestrator` and runs `docker exec -i` with only the short-lived
//!   `SANDBOX_TOKEN` (+ VC_ID/GATEWAY_URL/WORKSPACE/PI_RUN_ID) in the exec env.
//!
//! When the CLI is missing or exits non-zero the adapter returns an explicit
//! [`PiAdapterError`] and never fabricates a reply.

use std::collections::HashMap;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::services::pi::{PiAdapter, PiAdapterError, PiRunEvent, PiRunRequest, PiRunResult};
use crate::services::sandbox::SandboxOrchestrator;
use crate::services::sandbox_token::SandboxJwtService;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PiCliFormat {
    PiNdjson,
    ClaudeStreamJson,
}

impl PiCliFormat {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "pi_ndjson" => Some(PiCliFormat::PiNdjson),
            "claude_stream_json" => Some(PiCliFormat::ClaudeStreamJson),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PiCliSpec {
    pub command: String,
    pub args: Vec<String>,
    pub format: PiCliFormat,
}

impl PiCliSpec {
    pub fn from_config(config: &crate::config::Config) -> Self {
        Self {
            command: config.pi_cli_command.clone(),
            args: config.pi_cli_args.clone(),
            format: PiCliFormat::parse(&config.pi_cli_format).unwrap_or(PiCliFormat::PiNdjson),
        }
    }
}

#[derive(Debug, Clone)]
pub struct PiExecRequest {
    pub contact_id: Uuid,
    pub run_id: Uuid,
    pub request_json: String,
    pub sandbox_token: String,
    pub gateway_url: String,
    /// Optional forward proxy URL (`SANDBOX_PROXY_URL`); the per-run token is
    /// embedded as Basic username so `curl`/agent tools inherit the whitelist.
    pub proxy_url: Option<String>,
    pub timeout_ms: u64,
}

fn block_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .filter_map(|item| {
                item.get("text")
                    .and_then(|t| t.as_str())
                    .map(|s| s.to_string())
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// Stateful line translator for both CLI profiles.
#[derive(Debug)]
pub struct StreamTranslator {
    format: PiCliFormat,
    tool_names: HashMap<String, String>,
}

impl StreamTranslator {
    pub fn new(format: PiCliFormat) -> Self {
        Self {
            format,
            tool_names: HashMap::new(),
        }
    }

    pub fn feed(&mut self, line: &str) -> Vec<PiRunEvent> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
            return Vec::new();
        };
        // Canonical Pi NDJSON is accepted in both profiles (kind is tagged).
        if value.get("kind").is_some() {
            return serde_json::from_value::<PiRunEvent>(value)
                .map(|event| vec![event])
                .unwrap_or_default();
        }
        match self.format {
            PiCliFormat::PiNdjson => Vec::new(),
            PiCliFormat::ClaudeStreamJson => self.translate_claude(&value),
        }
    }

    fn translate_claude(&mut self, value: &Value) -> Vec<PiRunEvent> {
        let mut events = Vec::new();
        match value.get("type").and_then(|t| t.as_str()) {
            Some("assistant") => {
                let message = value.get("message").cloned().unwrap_or(Value::Null);
                if let Some(blocks) = message.get("content").and_then(|c| c.as_array()) {
                    for block in blocks {
                        match block.get("type").and_then(|t| t.as_str()) {
                            Some("text") => {
                                if let Some(text) = block.get("text").and_then(|t| t.as_str()) {
                                    if !text.trim().is_empty() {
                                        events.push(PiRunEvent::Thought {
                                            text: text.to_string(),
                                        });
                                    }
                                }
                            }
                            Some("thinking") => {
                                if let Some(text) = block.get("thinking").and_then(|t| t.as_str()) {
                                    events.push(PiRunEvent::Thought {
                                        text: text.to_string(),
                                    });
                                }
                            }
                            Some("tool_use") => {
                                let id = block
                                    .get("id")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_string();
                                let tool = block
                                    .get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_string();
                                if !id.is_empty() {
                                    self.tool_names.insert(id.clone(), tool.clone());
                                }
                                events.push(PiRunEvent::ToolCall {
                                    id,
                                    tool,
                                    args: block.get("input").cloned().unwrap_or(Value::Null),
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }
            Some("user") => {
                let message = value.get("message").cloned().unwrap_or(Value::Null);
                if let Some(blocks) = message.get("content").and_then(|c| c.as_array()) {
                    for block in blocks {
                        if block.get("type").and_then(|t| t.as_str()) == Some("tool_result") {
                            let id = block
                                .get("tool_use_id")
                                .and_then(|v| v.as_str())
                                .unwrap_or_default()
                                .to_string();
                            let tool = self.tool_names.get(&id).cloned().unwrap_or_default();
                            let is_error = block
                                .get("is_error")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(false);
                            events.push(PiRunEvent::ToolResult {
                                id,
                                tool,
                                ok: !is_error,
                                output: block_text(block.get("content").unwrap_or(&Value::Null)),
                                duration_ms: 0,
                            });
                        }
                    }
                }
            }
            Some("result") => {
                let is_error = value
                    .get("is_error")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let result_text = value
                    .get("result")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string();
                if is_error {
                    events.push(PiRunEvent::Error {
                        code: "agent_cli_error".to_string(),
                        message: if result_text.is_empty() {
                            "agent CLI reported an error".to_string()
                        } else {
                            result_text
                        },
                        retryable: false,
                    });
                } else {
                    let usage = value.get("usage").cloned().unwrap_or(Value::Null);
                    let prompt_tokens = usage
                        .get("input_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    let completion_tokens = usage
                        .get("output_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0) as u32;
                    events.push(PiRunEvent::LlmResponse {
                        finish_reason: value
                            .get("subtype")
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string()),
                        prompt_tokens,
                        completion_tokens,
                    });
                    events.push(PiRunEvent::Final { text: result_text });
                }
            }
            Some("error") => {
                let message = value
                    .get("message")
                    .and_then(|v| v.as_str())
                    .or_else(|| {
                        value
                            .get("error")
                            .and_then(|e| e.get("message"))
                            .and_then(|v| v.as_str())
                    })
                    .unwrap_or("agent CLI error")
                    .to_string();
                events.push(PiRunEvent::Error {
                    code: "agent_cli_error".to_string(),
                    message,
                    retryable: false,
                });
            }
            _ => {}
        }
        events
    }
}

/// Summarises collected events into the adapter result (no fake data when no
/// final event exists: `final_text = None`).
pub fn summarize_events(events: &[PiRunEvent], model_hint: Option<String>) -> PiRunResult {
    let final_text = events.iter().rev().find_map(|e| match e {
        PiRunEvent::Final { text } => Some(text.clone()),
        _ => None,
    });
    let (prompt_tokens, completion_tokens) = events
        .iter()
        .rev()
        .find_map(|e| match e {
            PiRunEvent::LlmResponse {
                prompt_tokens,
                completion_tokens,
                ..
            } => Some((*prompt_tokens, *completion_tokens)),
            _ => None,
        })
        .unwrap_or((0, 0));
    let model = events
        .iter()
        .rev()
        .find_map(|e| match e {
            PiRunEvent::LlmRequest { model, .. } => model.clone(),
            _ => None,
        })
        .or(model_hint);
    PiRunResult {
        final_text,
        model,
        prompt_tokens,
        completion_tokens,
    }
}

#[async_trait]
pub trait PiCliExecutor: Send + Sync {
    async fn execute(
        &self,
        exec: PiExecRequest,
        cli: &PiCliSpec,
        events: mpsc::Sender<PiRunEvent>,
    ) -> Result<PiRunResult, PiAdapterError>;
}

async fn pump_stdout<R: AsyncRead + Unpin>(
    reader: R,
    format: PiCliFormat,
    events: mpsc::Sender<PiRunEvent>,
) -> Vec<PiRunEvent> {
    let mut translator = StreamTranslator::new(format);
    let mut lines = BufReader::new(reader).lines();
    let mut collected = Vec::new();
    while let Ok(Some(line)) = lines.next_line().await {
        for event in translator.feed(&line) {
            let _ = events.send(event.clone()).await;
            collected.push(event);
        }
    }
    collected
}

async fn pump_stderr<R: AsyncRead + Unpin>(mut reader: R) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        match reader.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if buf.len() < 4096 {
                    let take = (4096 - buf.len()).min(n);
                    buf.extend_from_slice(&chunk[..take]);
                }
            }
        }
    }
    String::from_utf8_lossy(&buf).to_string()
}

async fn run_command(
    mut command: Command,
    request_json: String,
    timeout_ms: u64,
    format: PiCliFormat,
    events: mpsc::Sender<PiRunEvent>,
    model_hint: Option<String>,
) -> Result<PiRunResult, PiAdapterError> {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| PiAdapterError::NotConfigured(format!("agent CLI failed to start: {e}")))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(request_json.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_task = tokio::spawn(async move {
        match stdout {
            Some(reader) => pump_stdout(reader, format, events).await,
            None => Vec::new(),
        }
    });
    let stderr_task = tokio::spawn(async move {
        match stderr {
            Some(reader) => pump_stderr(reader).await,
            None => String::new(),
        }
    });

    let wait = tokio::time::timeout(Duration::from_millis(timeout_ms), child.wait()).await;
    match wait {
        Err(_) => {
            let _ = child.start_kill();
            let _ = stdout_task.await;
            let _ = stderr_task.await;
            Err(PiAdapterError::Timeout(timeout_ms))
        }
        Ok(Err(err)) => Err(PiAdapterError::Execution(format!(
            "agent CLI wait failed: {err}"
        ))),
        Ok(Ok(status)) => {
            let collected = stdout_task.await.unwrap_or_default();
            let stderr = stderr_task.await.unwrap_or_default();
            if !status.success() {
                // Prefer the structured error event emitted by the CLI so the
                // worker can classify llm_timeout / llm_rate_limited / ...
                let event_error = collected.iter().rev().find_map(|event| match event {
                    PiRunEvent::Error { code, message, .. } => Some(format!("{code}: {message}")),
                    _ => None,
                });
                let detail = event_error
                    .or_else(|| {
                        let trimmed = stderr.trim();
                        (!trimmed.is_empty()).then(|| trimmed.to_string())
                    })
                    .unwrap_or_default();
                let suffix = if detail.is_empty() {
                    String::new()
                } else {
                    format!(": {detail}")
                };
                return Err(PiAdapterError::Execution(format!(
                    "agent CLI exited with {status}{suffix}"
                )));
            }
            Ok(summarize_events(&collected, model_hint))
        }
    }
}

/// Runs the configured CLI as a local child process (tests/dev fake CLI).
pub struct LocalPiCliExecutor;

#[async_trait]
impl PiCliExecutor for LocalPiCliExecutor {
    async fn execute(
        &self,
        exec: PiExecRequest,
        cli: &PiCliSpec,
        events: mpsc::Sender<PiRunEvent>,
    ) -> Result<PiRunResult, PiAdapterError> {
        let mut command = Command::new(&cli.command);
        command
            .args(&cli.args)
            .env("VC_ID", exec.contact_id.to_string())
            .env("PI_RUN_ID", exec.run_id.to_string())
            .env("SANDBOX_TOKEN", &exec.sandbox_token)
            .env("GATEWAY_URL", &exec.gateway_url)
            .env("WORKSPACE", "/workspace");
        run_command(
            command,
            exec.request_json,
            exec.timeout_ms,
            cli.format,
            events,
            Some(cli.command.clone()),
        )
        .await
    }
}

/// Injects the per-run sandbox token into the proxy URL as Basic username
/// (`http://<token>@sandbox-gateway:3128`) so tools routed through the proxy
/// authenticate without putting the token in persistent container config.
fn proxy_url_with_token(proxy_url: Option<&str>, token: &str) -> Option<String> {
    let raw = proxy_url?.trim();
    if raw.is_empty() {
        return None;
    }
    let mut url = url::Url::parse(raw).ok()?;
    url.set_username(token).ok()?;
    Some(url.to_string())
}

/// Runs the configured CLI inside the contact's sandbox container via
/// `docker exec -i` (container lifecycle is handled by `SandboxOrchestrator`).
pub struct DockerExecPiExecutor {
    orchestrator: Arc<dyn SandboxOrchestrator>,
    image: String,
    docker_bin: String,
}

impl DockerExecPiExecutor {
    pub fn new(orchestrator: Arc<dyn SandboxOrchestrator>, image: impl Into<String>) -> Self {
        Self {
            orchestrator,
            image: image.into(),
            docker_bin: "docker".to_string(),
        }
    }

    pub fn container_name(contact_id: Uuid) -> String {
        format!("zakchat-vc-{contact_id}")
    }
}

#[async_trait]
impl PiCliExecutor for DockerExecPiExecutor {
    async fn execute(
        &self,
        exec: PiExecRequest,
        cli: &PiCliSpec,
        events: mpsc::Sender<PiRunEvent>,
    ) -> Result<PiRunResult, PiAdapterError> {
        // Lazy-start the sandbox if needed (idempotent).
        self.orchestrator
            .start(exec.contact_id, &self.image)
            .await
            .map_err(|err| PiAdapterError::Unavailable(err.to_string()))?;
        let container = Self::container_name(exec.contact_id);
        let mut command = Command::new(&self.docker_bin);
        command
            .arg("exec")
            .arg("-i")
            .arg("-e")
            .arg(format!("VC_ID={}", exec.contact_id))
            .arg("-e")
            .arg(format!("PI_RUN_ID={}", exec.run_id))
            .arg("-e")
            .arg(format!("SANDBOX_TOKEN={}", exec.sandbox_token))
            .arg("-e")
            .arg(format!("GATEWAY_URL={}", exec.gateway_url));
        if let Some(proxy_url) =
            proxy_url_with_token(exec.proxy_url.as_deref(), &exec.sandbox_token)
        {
            command
                .arg("-e")
                .arg(format!("HTTP_PROXY={proxy_url}"))
                .arg("-e")
                .arg(format!("HTTPS_PROXY={proxy_url}"))
                .arg("-e")
                .arg("NO_PROXY=sandbox-gateway,localhost,127.0.0.1");
        }
        let timeout_secs = exec.timeout_ms.div_ceil(1000).max(1);
        command
            .arg("-e")
            .arg("WORKSPACE=/workspace")
            .arg("-w")
            .arg("/workspace")
            .arg("-u")
            .arg("10001:10001")
            .arg(&container)
            // In-container watchdog: even if the worker kills the `docker exec`
            // client on timeout, the agent CLI process is still reaped inside
            // the sandbox. The pi-cli profile also enforces its own timer.
            .arg("/usr/bin/timeout")
            .arg("-s")
            .arg("KILL")
            .arg(format!("{timeout_secs}s"))
            .arg(&cli.command)
            .args(&cli.args);
        run_command(
            command,
            exec.request_json,
            exec.timeout_ms,
            cli.format,
            events,
            Some(cli.command.clone()),
        )
        .await
    }
}

/// Real `PiAdapter`: issues a per-Run `SANDBOX_TOKEN`, executes the configured
/// agent CLI through the injected executor and streams events downstream.
pub struct AgentCliPiAdapter {
    executor: Arc<dyn PiCliExecutor>,
    cli: PiCliSpec,
    sandbox_jwt: SandboxJwtService,
    gateway_url: String,
    proxy_url: Option<String>,
    internal_token: Option<String>,
}

impl AgentCliPiAdapter {
    pub fn new(
        executor: Arc<dyn PiCliExecutor>,
        cli: PiCliSpec,
        sandbox_jwt: SandboxJwtService,
        gateway_url: impl Into<String>,
    ) -> Self {
        Self {
            executor,
            cli,
            sandbox_jwt,
            gateway_url: gateway_url.into(),
            proxy_url: None,
            internal_token: None,
        }
    }

    pub fn with_proxy_url(mut self, proxy_url: Option<String>) -> Self {
        self.proxy_url = proxy_url.filter(|u| !u.trim().is_empty());
        self
    }

    pub fn with_internal_token(mut self, internal_token: Option<String>) -> Self {
        self.internal_token = internal_token.filter(|t| !t.trim().is_empty());
        self
    }

    /// Registers per-run creator BYOK credentials with the host gateway
    /// (worker -> gateway internal channel). The key stays in host memory and
    /// is never written to the sandbox request JSON or event stream.
    async fn register_run_key(
        &self,
        request: &PiRunRequest,
        byok: &crate::services::reply::ByokRunConfig,
    ) -> Result<(), PiAdapterError> {
        let Some(token) = self.internal_token.as_deref() else {
            return Err(PiAdapterError::Execution(
                "byok run key requires INTERNAL_TOKEN on the worker".to_string(),
            ));
        };
        let url = format!(
            "{}/internal/sandbox/v1/run-key",
            self.gateway_url.trim_end_matches('/')
        );
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| PiAdapterError::Execution(format!("http client init failed: {e}")))?;
        let resp = client
            .post(&url)
            .header("X-Internal-Token", token)
            .header("X-Service", "worker")
            .json(&serde_json::json!({
                "contact_id": request.contact_id,
                "run_id": request.run_id,
                "base_url": byok.base_url,
                "model": byok.model,
                "api_key": byok.api_key,
            }))
            .send()
            .await
            .map_err(|e| PiAdapterError::Execution(format!("register run key failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(PiAdapterError::Execution(format!(
                "register run key failed: gateway returned HTTP {}",
                resp.status().as_u16()
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl PiAdapter for AgentCliPiAdapter {
    async fn run(
        &self,
        request: PiRunRequest,
        events: mpsc::Sender<PiRunEvent>,
    ) -> Result<PiRunResult, PiAdapterError> {
        if let Some(byok) = request.byok.as_ref() {
            self.register_run_key(&request, byok).await?;
        }
        let tools: Vec<String> = request.tools.iter().map(|t| t.name.clone()).collect();
        let (sandbox_token, _exp) = self
            .sandbox_jwt
            .issue(
                request.contact_id,
                request.run_id,
                request.allow_tools,
                tools,
                request.network_allowlist.clone(),
                chrono::Utc::now(),
            )
            .map_err(|e| PiAdapterError::Execution(format!("issue sandbox token failed: {e}")))?;
        let request_json = serde_json::to_string(&request)
            .map_err(|e| PiAdapterError::Protocol(format!("serialize run request: {e}")))?;
        let exec = PiExecRequest {
            contact_id: request.contact_id,
            run_id: request.run_id,
            request_json,
            sandbox_token,
            gateway_url: self.gateway_url.clone(),
            proxy_url: self.proxy_url.clone(),
            timeout_ms: request.timeout_ms,
        };
        self.executor.execute(exec, &self.cli, events).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::group::GroupReplyMode;
    use crate::services::reply::{ToolSpec, BASELINE_TOOL_NAMES};
    use std::os::unix::fs::PermissionsExt;

    const SECRET: &str = "sandbox-test-secret-0123456789abcdef";

    fn write_script(name: &str, body: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("zakchat-pi-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        let mut perms = std::fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&path, perms).unwrap();
        path
    }

    fn sample_request(allow_tools: bool) -> PiRunRequest {
        let tools = if allow_tools {
            vec![
                ToolSpec {
                    name: "memory_search".into(),
                    description: "".into(),
                    parameters_schema: serde_json::json!({}),
                },
                ToolSpec {
                    name: "reply".into(),
                    description: "".into(),
                    parameters_schema: serde_json::json!({}),
                },
                ToolSpec {
                    name: "bash".into(),
                    description: "".into(),
                    parameters_schema: serde_json::json!({}),
                },
            ]
        } else {
            BASELINE_TOOL_NAMES
                .iter()
                .map(|n| ToolSpec {
                    name: (*n).to_string(),
                    description: "".into(),
                    parameters_schema: serde_json::json!({}),
                })
                .collect()
        };
        PiRunRequest {
            v: 1,
            run_id: Uuid::new_v4(),
            contact_id: Uuid::new_v4(),
            conversation_id: Uuid::new_v4(),
            group_id: None,
            persona: "You are Mochi.".into(),
            distilled_persona: None,
            system_prompt: "You are Mochi.".into(),
            requester_is_owner: true,
            group_reply_mode: GroupReplyMode::MentionOnly,
            allow_tools,
            tools,
            memories: vec![],
            messages: vec![],
            timeout_ms: 5_000,
            network_allowlist: vec!["api.example.com".into()],
            byok: None,
        }
    }

    #[test]
    fn canonical_ndjson_parser_maps_events() {
        let mut t = StreamTranslator::new(PiCliFormat::PiNdjson);
        assert!(t.feed("").is_empty());
        assert!(t.feed("not json").is_empty());
        let e = t.feed(r#"{"kind":"thought","text":"hmm"}"#);
        assert_eq!(e, vec![PiRunEvent::Thought { text: "hmm".into() }]);
        let e = t.feed(r#"{"kind":"tool_call","id":"1","tool":"bash","args":{"command":"ls"}}"#);
        assert!(matches!(e[0], PiRunEvent::ToolCall { .. }));
        let e = t.feed(r#"{"kind":"final","text":"hello"}"#);
        assert_eq!(
            e,
            vec![PiRunEvent::Final {
                text: "hello".into()
            }]
        );
        // Unknown kind is ignored, not fabricated.
        assert!(t.feed(r#"{"kind":"bogus"}"#).is_empty());
    }

    #[test]
    fn claude_stream_json_is_translated() {
        let mut t = StreamTranslator::new(PiCliFormat::ClaudeStreamJson);
        let a = t.feed(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"thinking..."},{"type":"tool_use","id":"tu_1","name":"bash","input":{"command":"ls"}}]}}"#);
        assert_eq!(a.len(), 2);
        assert!(matches!(&a[0], PiRunEvent::Thought { text } if text == "thinking..."));
        assert!(
            matches!(&a[1], PiRunEvent::ToolCall { id, tool, .. } if id == "tu_1" && tool == "bash")
        );
        let u = t.feed(r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"tu_1","content":"file.txt","is_error":false}]}}"#);
        assert_eq!(
            u,
            vec![PiRunEvent::ToolResult {
                id: "tu_1".into(),
                tool: "bash".into(),
                ok: true,
                output: "file.txt".into(),
                duration_ms: 0
            }]
        );
        let r = t.feed(r#"{"type":"result","subtype":"success","is_error":false,"result":"final answer","usage":{"input_tokens":12,"output_tokens":7}}"#);
        assert_eq!(r.len(), 2);
        assert!(matches!(
            &r[0],
            PiRunEvent::LlmResponse {
                prompt_tokens: 12,
                completion_tokens: 7,
                ..
            }
        ));
        assert_eq!(
            r[1],
            PiRunEvent::Final {
                text: "final answer".into()
            }
        );
        let err = t
            .feed(r#"{"type":"result","subtype":"error","is_error":true,"result":"rate limited"}"#);
        assert!(matches!(&err[0], PiRunEvent::Error { message, .. } if message == "rate limited"));
    }

    #[tokio::test]
    async fn local_executor_streams_fake_cli_events_and_rejects_missing_cli() {
        let script = write_script(
            "fake-pi.sh",
            "#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{\"kind\":\"thought\",\"text\":\"working\"}' '{\"kind\":\"llm_request\",\"model\":\"mock-model\",\"message_count\":1,\"tools\":[]}' '{\"kind\":\"llm_response\",\"finish_reason\":\"stop\",\"prompt_tokens\":5,\"completion_tokens\":3}' '{\"kind\":\"final\",\"text\":\"hello from fake cli\"}'\n",
        );
        let cli = PiCliSpec {
            command: script.to_string_lossy().to_string(),
            args: vec![],
            format: PiCliFormat::PiNdjson,
        };
        let (tx, mut rx) = mpsc::channel(16);
        let exec = PiExecRequest {
            contact_id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            request_json: "{}".into(),
            sandbox_token: "tok".into(),
            gateway_url: "http://gw".into(),
            proxy_url: None,
            timeout_ms: 5_000,
        };
        let result = LocalPiCliExecutor.execute(exec, &cli, tx).await.unwrap();
        let mut received = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            received.push(ev);
        }
        assert_eq!(received.len(), 4);
        assert_eq!(result.final_text.as_deref(), Some("hello from fake cli"));
        assert_eq!(result.model.as_deref(), Some("mock-model"));
        assert_eq!((result.prompt_tokens, result.completion_tokens), (5, 3));

        // Missing CLI -> explicit NotConfigured error (no fake reply).
        let missing = PiCliSpec {
            command: "/definitely/not/a/cli".into(),
            args: vec![],
            format: PiCliFormat::PiNdjson,
        };
        let (tx, _rx) = mpsc::channel(4);
        let exec = PiExecRequest {
            contact_id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            request_json: "{}".into(),
            sandbox_token: "t".into(),
            gateway_url: "http://gw".into(),
            proxy_url: None,
            timeout_ms: 1_000,
        };
        let err = LocalPiCliExecutor
            .execute(exec, &missing, tx)
            .await
            .unwrap_err();
        assert!(matches!(err, PiAdapterError::NotConfigured(_)));
    }

    #[tokio::test]
    async fn local_executor_reports_no_final_and_nonzero_exit_and_timeout() {
        let no_final = write_script("no-final.sh", "#!/bin/sh\ncat >/dev/null\nprintf '%s\\n' '{\"kind\":\"thought\",\"text\":\"only thinking\"}'\n");
        let cli = PiCliSpec {
            command: no_final.to_string_lossy().to_string(),
            args: vec![],
            format: PiCliFormat::PiNdjson,
        };
        let (tx, _rx) = mpsc::channel(8);
        let exec = PiExecRequest {
            contact_id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            request_json: "{}".into(),
            sandbox_token: "t".into(),
            gateway_url: "http://gw".into(),
            proxy_url: None,
            timeout_ms: 2_000,
        };
        let result = LocalPiCliExecutor.execute(exec, &cli, tx).await.unwrap();
        assert!(
            result.final_text.is_none(),
            "no final event => no fabricated reply"
        );

        let failing = write_script(
            "fail.sh",
            "#!/bin/sh\ncat >/dev/null\necho boom >&2\nexit 3\n",
        );
        let cli = PiCliSpec {
            command: failing.to_string_lossy().to_string(),
            args: vec![],
            format: PiCliFormat::PiNdjson,
        };
        let (tx, _rx) = mpsc::channel(8);
        let exec = PiExecRequest {
            contact_id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            request_json: "{}".into(),
            sandbox_token: "t".into(),
            gateway_url: "http://gw".into(),
            proxy_url: None,
            timeout_ms: 2_000,
        };
        let err = LocalPiCliExecutor
            .execute(exec, &cli, tx)
            .await
            .unwrap_err();
        assert!(
            matches!(err, PiAdapterError::Execution(ref msg) if msg.contains("boom")),
            "{err}"
        );

        let slow = write_script("slow.sh", "#!/bin/sh\ncat >/dev/null\nsleep 5\n");
        let cli = PiCliSpec {
            command: slow.to_string_lossy().to_string(),
            args: vec![],
            format: PiCliFormat::PiNdjson,
        };
        let (tx, _rx) = mpsc::channel(8);
        let exec = PiExecRequest {
            contact_id: Uuid::new_v4(),
            run_id: Uuid::new_v4(),
            request_json: "{}".into(),
            sandbox_token: "t".into(),
            gateway_url: "http://gw".into(),
            proxy_url: None,
            timeout_ms: 200,
        };
        let err = LocalPiCliExecutor
            .execute(exec, &cli, tx)
            .await
            .unwrap_err();
        assert!(matches!(err, PiAdapterError::Timeout(200)), "{err}");
    }

    #[tokio::test]
    async fn agent_cli_adapter_issues_scoped_sandbox_token_and_streams_request() {
        // Fake CLI validates the Run request on stdin and echoes the token.
        let script = write_script(
            "echo-token.py",
            r#"#!/usr/bin/env python3
import json, os, sys
req = json.loads(sys.stdin.read())
assert req["allow_tools"] is False, req
names = [t["name"] for t in req["tools"]]
assert names == ["memory_search", "reply"], names
assert "bash" not in names
print(json.dumps({"kind": "thought", "text": "persona=" + req["persona"]}))
print(json.dumps({"kind": "llm_response", "finish_reason": "stop", "prompt_tokens": 2, "completion_tokens": 1}))
print(json.dumps({"kind": "final", "text": os.environ["SANDBOX_TOKEN"]}))
"#,
        );
        let cli = PiCliSpec {
            command: script.to_string_lossy().to_string(),
            args: vec![],
            format: PiCliFormat::PiNdjson,
        };
        let jwt = SandboxJwtService::new(SECRET, 900);
        let adapter = AgentCliPiAdapter::new(
            Arc::new(LocalPiCliExecutor),
            cli,
            jwt.clone(),
            "http://gateway:8090",
        );
        let request = sample_request(false);
        let contact_id = request.contact_id;
        let run_id = request.run_id;
        let (tx, mut rx) = mpsc::channel(16);
        let result = adapter.run(request, tx).await.unwrap();
        let mut events = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            events.push(ev);
        }
        assert!(events.iter().any(
            |e| matches!(e, PiRunEvent::Thought { text } if text == "persona=You are Mochi.")
        ));
        let token = result.final_text.expect("token echoed as final text");
        let claims = jwt.verify(&token).unwrap();
        assert_eq!(claims.sub, contact_id);
        assert_eq!(claims.run_id, run_id);
        assert!(!claims.allow_tools);
        assert_eq!(claims.tools, vec!["memory_search", "reply"]);
        assert_eq!(claims.net_allow, vec!["api.example.com"]);
        assert!(claims.exp - claims.iat <= 900);
    }
}
