//! Docker sandbox orchestration (P2 implementation of `SandboxOrchestrator`).
//!
//! Security baseline (docs/architecture.md ADR-007 + spec §9.7):
//! - one container per virtual contact: `zakchat-vc-{contact_id}`
//! - resource limits: `--cpus=1.0 --memory=512m --pids-limit=128 --read-only`
//! - writable paths: tmpfs `/tmp` (`rw,noexec,nosuid,size=64m`) + host
//!   directory `{WORKSPACE_ROOT}/{contact_id}` bind-mounted at `/workspace`
//!   (the host-side workspace tool layer owns the same directory)
//! - `--cap-drop=ALL --security-opt no-new-privileges --user 10001:10001`
//! - network `zakchat_sandbox` (compose `internal: true`), only the host
//!   `sandbox-gateway` is reachable; docker socket is NEVER mounted
//! - container env only: `VC_ID`, `GATEWAY_URL`, `WORKSPACE=/workspace`
//!   (no LLM key / DB / Redis / JWT secrets). The short-lived `SANDBOX_TOKEN`
//!   is injected per `exec`/Pi run, never persisted in container config.
//!
//! `DockerBackend` is injectable: `BollardDockerBackend` talks to the Docker
//! Engine API via bollard; `FakeDockerBackend` is used by tests to assert the
//! container spec, state machine, exec timeout/log truncation and audits.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use futures_util::StreamExt;
use uuid::Uuid;

use crate::config::Config;
use crate::error::{AppError, AppResult};
use crate::models::virtual_contact::{
    SandboxLogStream, SandboxSession, SandboxSessionStatus, SandboxStopReason,
};
use crate::repos::{NewAuditLog, NewSandboxLog, Repos};
use crate::services::sandbox::{SandboxExecResult, SandboxOrchestrator};

pub const SANDBOX_USER: &str = "10001:10001";
pub const SANDBOX_CPU_NANOS: i64 = 1_000_000_000; // 1.0 CPU
pub const SANDBOX_MEMORY_BYTES: i64 = 512 * 1024 * 1024;
pub const SANDBOX_PIDS_LIMIT: i64 = 128;
pub const SANDBOX_LOG_CHUNK_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SandboxMountKind {
    Volume,
    Bind,
    Tmpfs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxMount {
    pub kind: SandboxMountKind,
    pub source: String,
    pub target: String,
}

/// Exact container definition handed to the Docker backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SandboxContainerSpec {
    pub name: String,
    pub image: String,
    pub env: Vec<String>,
    pub labels: Vec<(String, String)>,
    pub network: String,
    pub nano_cpus: i64,
    pub memory_bytes: i64,
    pub pids_limit: i64,
    pub readonly_rootfs: bool,
    pub tmpfs: Vec<(String, String)>,
    pub mounts: Vec<SandboxMount>,
    pub user: String,
    pub cap_drop: Vec<String>,
    pub security_opt: Vec<String>,
    pub working_dir: String,
    pub cmd: Vec<String>,
}

impl SandboxContainerSpec {
    pub fn workspace_volume(contact_id: Uuid) -> String {
        format!("vc-workspace-{contact_id}")
    }

    /// Host directory bind-mounted at `/workspace` (persistent across
    /// container recreate; owned by the host-side workspace tool layer).
    pub fn workspace_dir(workspace_root: &str, contact_id: Uuid) -> String {
        let root = workspace_root.trim_end_matches('/');
        if root.is_empty() {
            format!("/{}", contact_id)
        } else {
            format!("{root}/{contact_id}")
        }
    }
}

/// Runtime subset of [`Config`] needed by the orchestrator.
#[derive(Debug, Clone)]
pub struct SandboxRuntimeConfig {
    pub image: String,
    pub network: String,
    pub gateway_url: String,
    pub exec_timeout_ms: u64,
    pub exec_max_output_bytes: usize,
    pub idle_timeout_secs: i64,
    pub max_active: usize,
    /// Host path (also visible at the same path in the worker) for per-contact
    /// workspace directories.
    pub workspace_root: String,
}

impl SandboxRuntimeConfig {
    pub fn from_config(config: &Config) -> Self {
        Self {
            image: config.sandbox_image.clone(),
            network: config.sandbox_network.clone(),
            gateway_url: config.sandbox_gateway_url.clone(),
            exec_timeout_ms: config.sandbox_exec_timeout_ms,
            exec_max_output_bytes: config.sandbox_exec_max_output_bytes,
            idle_timeout_secs: config.sandbox_idle_timeout_secs,
            max_active: config.sandbox_max_active,
            workspace_root: config.workspace_root.clone(),
        }
    }
}

/// Builds the hardened container spec for one virtual contact. Contains no
/// secrets: only `VC_ID`, `GATEWAY_URL`, `WORKSPACE` are placed in the
/// container environment (SANDBOX_TOKEN is injected per exec).
pub fn build_container_spec(
    config: &SandboxRuntimeConfig,
    contact_id: Uuid,
    image: Option<&str>,
) -> SandboxContainerSpec {
    let image = image.unwrap_or(&config.image).to_string();
    SandboxContainerSpec {
        name: format!("zakchat-vc-{contact_id}"),
        image,
        env: vec![
            format!("VC_ID={contact_id}"),
            format!("GATEWAY_URL={}", config.gateway_url),
            "WORKSPACE=/workspace".to_string(),
        ],
        labels: vec![
            ("zakchat.vc".to_string(), contact_id.to_string()),
            ("zakchat.managed".to_string(), "true".to_string()),
        ],
        network: config.network.clone(),
        nano_cpus: SANDBOX_CPU_NANOS,
        memory_bytes: SANDBOX_MEMORY_BYTES,
        pids_limit: SANDBOX_PIDS_LIMIT,
        readonly_rootfs: true,
        tmpfs: vec![("/tmp".to_string(), "rw,noexec,nosuid,size=64m".to_string())],
        mounts: vec![SandboxMount {
            kind: SandboxMountKind::Bind,
            source: SandboxContainerSpec::workspace_dir(&config.workspace_root, contact_id),
            target: "/workspace".to_string(),
        }],
        user: SANDBOX_USER.to_string(),
        cap_drop: vec!["ALL".to_string()],
        security_opt: vec!["no-new-privileges".to_string()],
        working_dir: "/workspace".to_string(),
        cmd: Vec::new(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerState {
    Running,
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DockerExecOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub truncated: bool,
    pub duration_ms: u64,
}

/// Docker Engine API abstraction (implemented by bollard in production and by
/// `FakeDockerBackend` in tests).
#[async_trait]
pub trait DockerBackend: Send + Sync {
    async fn inspect(&self, name: &str) -> AppResult<Option<ContainerState>>;
    async fn create_and_start(&self, spec: &SandboxContainerSpec) -> AppResult<String>;
    async fn start_existing(&self, name: &str) -> AppResult<()>;
    async fn stop(&self, name: &str, timeout_secs: u64) -> AppResult<()>;
    async fn remove(&self, name: &str, remove_volumes: bool) -> AppResult<()>;
    /// Removes a named workspace volume (no-op when absent).
    async fn remove_volume(&self, name: &str) -> AppResult<()>;
    async fn exec(
        &self,
        name: &str,
        command: &[String],
        env: &[(String, String)],
        timeout_ms: u64,
        max_output_bytes: usize,
    ) -> AppResult<DockerExecOutput>;
}

/// Real Docker Engine API backend via bollard (unix socket / DOCKER_HOST).
pub struct BollardDockerBackend {
    docker: bollard::Docker,
}

impl BollardDockerBackend {
    pub fn connect() -> AppResult<Self> {
        let docker = bollard::Docker::connect_with_local_defaults()
            .map_err(|e| AppError::internal(anyhow::anyhow!("connect docker engine: {e}")))?;
        Ok(Self { docker })
    }
}

fn is_not_found(err: &bollard::errors::Error) -> bool {
    matches!(
        err,
        bollard::errors::Error::DockerResponseServerError {
            status_code: 404,
            ..
        }
    )
}

#[async_trait]
impl DockerBackend for BollardDockerBackend {
    async fn inspect(&self, name: &str) -> AppResult<Option<ContainerState>> {
        use bollard::container::InspectContainerOptions;
        match self
            .docker
            .inspect_container(name, None::<InspectContainerOptions>)
            .await
        {
            Ok(info) => {
                let running = info.state.and_then(|s| s.running).unwrap_or(false);
                Ok(Some(if running {
                    ContainerState::Running
                } else {
                    ContainerState::Stopped
                }))
            }
            Err(err) if is_not_found(&err) => Ok(None),
            Err(err) => Err(AppError::internal(anyhow::anyhow!(
                "inspect container failed: {err}"
            ))),
        }
    }

    async fn create_and_start(&self, spec: &SandboxContainerSpec) -> AppResult<String> {
        use bollard::container::{
            Config as ContainerConfig, CreateContainerOptions, StartContainerOptions,
        };
        use bollard::models::{HostConfig, Mount, MountTypeEnum};
        let options = CreateContainerOptions {
            name: spec.name.as_str(),
            platform: None,
        };
        let labels: HashMap<String, String> = spec.labels.iter().cloned().collect();
        let tmpfs: HashMap<String, String> = spec.tmpfs.iter().cloned().collect();
        let mounts: Vec<Mount> = spec
            .mounts
            .iter()
            .map(|m| Mount {
                target: Some(m.target.clone()),
                source: Some(m.source.clone()),
                typ: Some(match m.kind {
                    SandboxMountKind::Volume => MountTypeEnum::VOLUME,
                    SandboxMountKind::Bind => MountTypeEnum::BIND,
                    SandboxMountKind::Tmpfs => MountTypeEnum::TMPFS,
                }),
                read_only: Some(false),
                ..Default::default()
            })
            .collect();
        let host_config = HostConfig {
            nano_cpus: Some(spec.nano_cpus),
            memory: Some(spec.memory_bytes),
            pids_limit: Some(spec.pids_limit),
            readonly_rootfs: Some(spec.readonly_rootfs),
            tmpfs: Some(tmpfs),
            mounts: Some(mounts),
            cap_drop: Some(spec.cap_drop.clone()),
            security_opt: Some(spec.security_opt.clone()),
            network_mode: Some(spec.network.clone()),
            ..Default::default()
        };
        let config = ContainerConfig {
            image: Some(spec.image.clone()),
            env: Some(spec.env.clone()),
            labels: Some(labels),
            user: Some(spec.user.clone()),
            working_dir: Some(spec.working_dir.clone()),
            cmd: if spec.cmd.is_empty() {
                None
            } else {
                Some(spec.cmd.clone())
            },
            host_config: Some(host_config),
            ..Default::default()
        };
        let created = self
            .docker
            .create_container(Some(options), config)
            .await
            .map_err(|e| AppError::internal(anyhow::anyhow!("create container failed: {e}")))?;
        self.docker
            .start_container(&created.id, None::<StartContainerOptions<String>>)
            .await
            .map_err(|e| AppError::internal(anyhow::anyhow!("start container failed: {e}")))?;
        Ok(created.id)
    }

    async fn start_existing(&self, name: &str) -> AppResult<()> {
        use bollard::container::StartContainerOptions;
        self.docker
            .start_container(name, None::<StartContainerOptions<String>>)
            .await
            .map_err(|e| {
                AppError::internal(anyhow::anyhow!("start existing container failed: {e}"))
            })
    }

    async fn stop(&self, name: &str, timeout_secs: u64) -> AppResult<()> {
        use bollard::container::StopContainerOptions;
        match self
            .docker
            .stop_container(
                name,
                Some(StopContainerOptions {
                    t: timeout_secs as i64,
                }),
            )
            .await
        {
            Ok(()) => Ok(()),
            Err(err) if is_not_found(&err) => Ok(()),
            Err(bollard::errors::Error::DockerResponseServerError {
                status_code: 304, ..
            }) => Ok(()),
            Err(err) => Err(AppError::internal(anyhow::anyhow!(
                "stop container failed: {err}"
            ))),
        }
    }

    async fn remove(&self, name: &str, remove_volumes: bool) -> AppResult<()> {
        use bollard::container::RemoveContainerOptions;
        match self
            .docker
            .remove_container(
                name,
                Some(RemoveContainerOptions {
                    force: true,
                    v: remove_volumes,
                    ..Default::default()
                }),
            )
            .await
        {
            Ok(()) => Ok(()),
            Err(err) if is_not_found(&err) => Ok(()),
            Err(err) => Err(AppError::internal(anyhow::anyhow!(
                "remove container failed: {err}"
            ))),
        }
    }

    async fn remove_volume(&self, name: &str) -> AppResult<()> {
        use bollard::volume::RemoveVolumeOptions;
        match self
            .docker
            .remove_volume(name, None::<RemoveVolumeOptions>)
            .await
        {
            Ok(()) => Ok(()),
            Err(err) if is_not_found(&err) => Ok(()),
            Err(err) => Err(AppError::internal(anyhow::anyhow!(
                "remove volume failed: {err}"
            ))),
        }
    }

    async fn exec(
        &self,
        name: &str,
        command: &[String],
        env: &[(String, String)],
        timeout_ms: u64,
        max_output_bytes: usize,
    ) -> AppResult<DockerExecOutput> {
        use bollard::container::LogOutput;
        use bollard::exec::{CreateExecOptions, StartExecOptions, StartExecResults};
        let env_vec: Vec<String> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let exec = self
            .docker
            .create_exec(
                name,
                CreateExecOptions {
                    cmd: Some(command.to_vec()),
                    attach_stdout: Some(true),
                    attach_stderr: Some(true),
                    env: if env_vec.is_empty() {
                        None
                    } else {
                        Some(env_vec)
                    },
                    user: Some("10001:10001".to_string()),
                    working_dir: Some("/workspace".to_string()),
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| AppError::internal(anyhow::anyhow!("create exec failed: {e}")))?;
        let started = Instant::now();
        let mut stdout: Vec<u8> = Vec::new();
        let mut stderr: Vec<u8> = Vec::new();
        let mut truncated = false;
        let mut timed_out = false;
        let start = self
            .docker
            .start_exec(&exec.id, None::<StartExecOptions>)
            .await
            .map_err(|e| AppError::internal(anyhow::anyhow!("start exec failed: {e}")))?;
        if let StartExecResults::Attached { mut output, .. } = start {
            let deadline =
                tokio::time::Instant::now() + std::time::Duration::from_millis(timeout_ms);
            loop {
                let next = tokio::time::timeout_at(deadline, output.next()).await;
                match next {
                    Err(_) => {
                        timed_out = true;
                        break;
                    }
                    Ok(None) => break,
                    Ok(Some(Err(err))) => {
                        return Err(AppError::internal(anyhow::anyhow!(
                            "exec stream failed: {err}"
                        )));
                    }
                    Ok(Some(Ok(chunk))) => {
                        let (target, bytes): (&mut Vec<u8>, &[u8]) = match &chunk {
                            LogOutput::StdOut { message } | LogOutput::Console { message } => {
                                (&mut stdout, &message[..])
                            }
                            LogOutput::StdErr { message } => (&mut stderr, &message[..]),
                            LogOutput::StdIn { .. } => continue,
                        };
                        if target.len() >= max_output_bytes {
                            truncated = true;
                            continue;
                        }
                        let remaining = max_output_bytes - target.len();
                        if bytes.len() > remaining {
                            truncated = true;
                        }
                        target.extend_from_slice(&bytes[..bytes.len().min(remaining)]);
                    }
                }
            }
        }
        let exit_code = if timed_out {
            124
        } else {
            match self.docker.inspect_exec(&exec.id).await {
                Ok(info) => info.exit_code.unwrap_or(-1) as i32,
                Err(_) => -1,
            }
        };
        Ok(DockerExecOutput {
            exit_code,
            stdout: String::from_utf8_lossy(&stdout).to_string(),
            stderr: String::from_utf8_lossy(&stderr).to_string(),
            timed_out,
            truncated,
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }
}

// ---------------------------------------------------------------------------
// Fake backend (unit / integration tests)
// ---------------------------------------------------------------------------
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeExecCall {
    pub name: String,
    pub command: Vec<String>,
    pub env: Vec<(String, String)>,
    pub timeout_ms: u64,
    pub max_output_bytes: usize,
}

#[derive(Debug, Clone)]
struct FakeContainer {
    state: ContainerState,
}

#[derive(Debug, Clone)]
pub struct FakeContainerRecord {
    pub spec: SandboxContainerSpec,
    pub container_id: String,
}

#[derive(Default)]
struct FakeInner {
    containers: HashMap<String, FakeContainer>,
    specs: Vec<FakeContainerRecord>,
    exec_calls: Vec<FakeExecCall>,
    stopped: Vec<(String, u64)>,
    removed: Vec<(String, bool)>,
    removed_volumes: Vec<String>,
    started_existing: Vec<String>,
    fail_create: Option<String>,
    fail_exec: Option<String>,
    fail_stop: Option<String>,
    exec_outputs: VecDeque<Result<DockerExecOutput, String>>,
    next_id: u32,
}

#[derive(Default)]
pub struct FakeDockerBackend {
    inner: Mutex<FakeInner>,
}

impl FakeDockerBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_fail_create(self, message: &str) -> Self {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .fail_create = Some(message.to_string());
        self
    }

    pub fn with_fail_exec(self, message: &str) -> Self {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .fail_exec = Some(message.to_string());
        self
    }

    pub fn with_fail_stop(self, message: &str) -> Self {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .fail_stop = Some(message.to_string());
        self
    }

    pub fn push_exec_output(&self, output: DockerExecOutput) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .exec_outputs
            .push_back(Ok(output));
    }

    pub fn push_exec_error(&self, message: &str) {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .exec_outputs
            .push_back(Err(message.to_string()));
    }

    pub fn specs(&self) -> Vec<FakeContainerRecord> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .specs
            .clone()
    }

    pub fn exec_calls(&self) -> Vec<FakeExecCall> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .exec_calls
            .clone()
    }

    pub fn stopped(&self) -> Vec<(String, u64)> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .stopped
            .clone()
    }

    pub fn removed(&self) -> Vec<(String, bool)> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .removed
            .clone()
    }

    pub fn removed_volumes(&self) -> Vec<String> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .removed_volumes
            .clone()
    }

    pub fn container_running(&self, name: &str) -> Option<bool> {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .containers
            .get(name)
            .map(|c| c.state == ContainerState::Running)
    }
}

fn default_exec_output() -> DockerExecOutput {
    DockerExecOutput {
        exit_code: 0,
        stdout: "ok\n".to_string(),
        stderr: String::new(),
        timed_out: false,
        truncated: false,
        duration_ms: 1,
    }
}

#[async_trait]
impl DockerBackend for FakeDockerBackend {
    async fn inspect(&self, name: &str) -> AppResult<Option<ContainerState>> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        Ok(inner.containers.get(name).map(|c| c.state))
    }

    async fn create_and_start(&self, spec: &SandboxContainerSpec) -> AppResult<String> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(message) = inner.fail_create.clone() {
            return Err(AppError::internal(anyhow::anyhow!(message)));
        }
        inner.next_id += 1;
        let id = format!("fake-container-{}", inner.next_id);
        inner.containers.insert(
            spec.name.clone(),
            FakeContainer {
                state: ContainerState::Running,
            },
        );
        inner.specs.push(FakeContainerRecord {
            spec: spec.clone(),
            container_id: id.clone(),
        });
        Ok(id)
    }

    async fn start_existing(&self, name: &str) -> AppResult<()> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let Some(container) = inner.containers.get_mut(name) else {
            return Err(AppError::internal(anyhow::anyhow!(
                "container {name} not found"
            )));
        };
        container.state = ContainerState::Running;
        inner.started_existing.push(name.to_string());
        Ok(())
    }

    async fn stop(&self, name: &str, timeout_secs: u64) -> AppResult<()> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(message) = inner.fail_stop.clone() {
            return Err(AppError::internal(anyhow::anyhow!(message)));
        }
        if let Some(container) = inner.containers.get_mut(name) {
            container.state = ContainerState::Stopped;
        }
        inner.stopped.push((name.to_string(), timeout_secs));
        Ok(())
    }

    async fn remove(&self, name: &str, remove_volumes: bool) -> AppResult<()> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.containers.remove(name);
        inner.removed.push((name.to_string(), remove_volumes));
        Ok(())
    }

    async fn remove_volume(&self, name: &str) -> AppResult<()> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.removed_volumes.iter().any(|v| v == name) {
            inner.removed_volumes.push(name.to_string());
        }
        Ok(())
    }

    async fn exec(
        &self,
        name: &str,
        command: &[String],
        env: &[(String, String)],
        timeout_ms: u64,
        max_output_bytes: usize,
    ) -> AppResult<DockerExecOutput> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.exec_calls.push(FakeExecCall {
            name: name.to_string(),
            command: command.to_vec(),
            env: env.to_vec(),
            timeout_ms,
            max_output_bytes,
        });
        if let Some(message) = inner.fail_exec.clone() {
            return Err(AppError::internal(anyhow::anyhow!(message)));
        }
        if !inner.containers.contains_key(name) {
            return Err(AppError::internal(anyhow::anyhow!(
                "container {name} not found"
            )));
        }
        match inner.exec_outputs.pop_front() {
            Some(Ok(output)) => Ok(output),
            Some(Err(message)) => Err(AppError::internal(anyhow::anyhow!(message))),
            None => Ok(default_exec_output()),
        }
    }
}

// ---------------------------------------------------------------------------
// Orchestrator
// ---------------------------------------------------------------------------
pub struct DockerSandboxOrchestrator {
    backend: Arc<dyn DockerBackend>,
    repos: Repos,
    runtime: SandboxRuntimeConfig,
    /// Per-contact async mutex so concurrent `start` (API + worker) is
    /// serialized in-process; cross-process races are handled by the 409
    /// attach fallback in `start_contact`.
    locks: Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<()>>>>,
}

impl DockerSandboxOrchestrator {
    pub fn new(
        backend: Arc<dyn DockerBackend>,
        repos: Repos,
        runtime: SandboxRuntimeConfig,
    ) -> Self {
        Self {
            backend,
            repos,
            runtime,
            locks: Mutex::new(HashMap::new()),
        }
    }

    fn contact_lock(&self, contact_id: Uuid) -> Arc<tokio::sync::Mutex<()>> {
        let mut locks = self.locks.lock().unwrap_or_else(|e| e.into_inner());
        locks
            .entry(contact_id)
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    async fn start_contact(&self, contact_id: Uuid, image: &str) -> AppResult<Uuid> {
        let now = Utc::now();
        // Only active (non-tombstoned) virtual contacts may start a sandbox.
        match self
            .repos
            .virtual_contacts
            .find_virtual_contact(contact_id)
            .await?
        {
            Some((user, _)) if user.deleted_at.is_none() => {}
            _ => return Err(Self::unavailable("该账号不存在或已注销")),
        }
        let name = Self::container_name(contact_id);
        let existing = self
            .repos
            .virtual_contacts
            .latest_sandbox_session(contact_id)
            .await?;
        if let Some(mut session) = existing
            .as_ref()
            .filter(|s| {
                matches!(
                    s.status,
                    SandboxSessionStatus::Starting | SandboxSessionStatus::Running
                )
            })
            .cloned()
        {
            match self.backend.inspect(&name).await {
                Ok(Some(ContainerState::Running)) => {
                    session.last_active_at = now;
                    session.updated_at = now;
                    self.repos
                        .virtual_contacts
                        .save_sandbox_session(session.clone())
                        .await?;
                    return Ok(session.id);
                }
                Ok(Some(ContainerState::Stopped)) => {
                    if let Err(err) = self.backend.start_existing(&name).await {
                        return Err(self.fail_start(&mut session, &err.to_string(), now).await);
                    }
                    session.status = SandboxSessionStatus::Running;
                    session.started_at = now;
                    session.last_active_at = now;
                    session.updated_at = now;
                    session.stop_reason = None;
                    session.stopped_at = None;
                    self.repos
                        .virtual_contacts
                        .save_sandbox_session(session.clone())
                        .await?;
                    self.log(
                        contact_id,
                        Some(session.id),
                        SandboxLogStream::System,
                        "sandbox resumed".into(),
                        None,
                        None,
                        now,
                    )
                    .await;
                    self.audit(
                        contact_id,
                        "sandbox_start",
                        serde_json::json!({"session_id": session.id, "resumed": true}),
                        now,
                    )
                    .await;
                    return Ok(session.id);
                }
                Ok(None) => {
                    // Container was removed externally; mark old session failed and create a fresh one.
                    session.status = SandboxSessionStatus::Failed;
                    session.stop_reason = Some(SandboxStopReason::Error);
                    session.stopped_at = Some(now);
                    session.updated_at = now;
                    self.repos
                        .virtual_contacts
                        .save_sandbox_session(session)
                        .await?;
                }
                Err(err) => {
                    let message = err.to_string();
                    return Err(self.fail_start(&mut session, &message, now).await);
                }
            }
        }
        {
            let active = self
                .repos
                .virtual_contacts
                .list_active_sandbox_sessions()
                .await?;
            let active_for_others = active.iter().filter(|s| s.contact_id != contact_id).count();
            if active_for_others >= self.runtime.max_active {
                return Err(Self::unavailable(format!(
                    "active sandbox limit reached ({})",
                    self.runtime.max_active
                )));
            }
            let session = SandboxSession {
                id: Uuid::new_v4(),
                contact_id,
                container_id: None,
                container_name: name.clone(),
                image: image.to_string(),
                status: SandboxSessionStatus::Starting,
                stop_reason: None,
                started_at: now,
                last_active_at: now,
                stopped_at: None,
                created_at: now,
                updated_at: now,
            };
            self.repos
                .virtual_contacts
                .create_sandbox_session(session.clone())
                .await?;
            let workspace_dir =
                SandboxContainerSpec::workspace_dir(&self.runtime.workspace_root, contact_id);
            if let Err(err) = std::fs::create_dir_all(&workspace_dir) {
                tracing::warn!(error = %err, contact_id = %contact_id, dir = %workspace_dir, "failed to ensure sandbox workspace directory");
            }
            let spec = build_container_spec(&self.runtime, contact_id, Some(image));
            let container_id = match self.backend.inspect(&name).await {
                Ok(Some(ContainerState::Running)) => {
                    session.container_id.clone().unwrap_or_else(|| name.clone())
                }
                Ok(Some(ContainerState::Stopped)) => match self.backend.start_existing(&name).await
                {
                    Ok(()) => session.container_id.clone().unwrap_or_else(|| name.clone()),
                    Err(err) => {
                        let mut s = session;
                        return Err(self.fail_start(&mut s, &err.to_string(), now).await);
                    }
                },
                Ok(None) => match self.backend.create_and_start(&spec).await {
                    Ok(id) => id,
                    Err(err) => {
                        // Another process may have created the container
                        // concurrently (name conflict); attach if running.
                        match self.backend.inspect(&name).await {
                            Ok(Some(ContainerState::Running)) => name.clone(),
                            Ok(Some(ContainerState::Stopped)) => {
                                match self.backend.start_existing(&name).await {
                                    Ok(()) => name.clone(),
                                    Err(start_err) => {
                                        let mut s = session;
                                        return Err(self
                                            .fail_start(&mut s, &start_err.to_string(), now)
                                            .await);
                                    }
                                }
                            }
                            _ => {
                                let mut s = session;
                                return Err(self.fail_start(&mut s, &err.to_string(), now).await);
                            }
                        }
                    }
                },
                Err(err) => {
                    let mut s = session;
                    return Err(self.fail_start(&mut s, &err.to_string(), now).await);
                }
            };
            let mut running = session;
            running.container_id = Some(container_id.clone());
            running.status = SandboxSessionStatus::Running;
            running.updated_at = now;
            self.repos
                .virtual_contacts
                .save_sandbox_session(running.clone())
                .await?;
            self.log(
                contact_id,
                Some(running.id),
                SandboxLogStream::System,
                format!("sandbox started (image={image})"),
                None,
                None,
                now,
            )
            .await;
            self.audit(contact_id, "sandbox_start", serde_json::json!({"session_id": running.id, "container_id": container_id, "image": image}), now).await;
            Ok(running.id)
        }
    }

    fn container_name(contact_id: Uuid) -> String {
        format!("zakchat-vc-{contact_id}")
    }

    async fn owner_id(&self, contact_id: Uuid) -> Option<Uuid> {
        self.repos
            .virtual_contacts
            .find_virtual_contact(contact_id)
            .await
            .ok()
            .flatten()
            .and_then(|(u, _)| u.owner_id)
    }

    async fn audit(
        &self,
        contact_id: Uuid,
        action: &str,
        detail: serde_json::Value,
        now: DateTime<Utc>,
    ) {
        let actor_id = self.owner_id(contact_id).await.unwrap_or(contact_id);
        let _ = self
            .repos
            .virtual_contacts
            .append_audit_log(NewAuditLog {
                contact_id,
                actor_id,
                action: action.to_string(),
                detail,
                created_at: now,
            })
            .await;
    }

    #[allow(clippy::too_many_arguments)]
    async fn log(
        &self,
        contact_id: Uuid,
        session_id: Option<Uuid>,
        stream: SandboxLogStream,
        content: String,
        exit_code: Option<i32>,
        exec_id: Option<Uuid>,
        now: DateTime<Utc>,
    ) {
        let _ = self
            .repos
            .virtual_contacts
            .append_sandbox_log(NewSandboxLog {
                contact_id,
                session_id,
                run_id: None,
                stream,
                content,
                exit_code,
                exec_id,
                created_at: now,
            })
            .await;
    }

    fn unavailable(message: impl Into<String>) -> AppError {
        AppError::sandbox_unavailable(message)
    }
}

#[async_trait]
impl SandboxOrchestrator for DockerSandboxOrchestrator {
    async fn start(&self, contact_id: Uuid, image: &str) -> AppResult<Uuid> {
        let lock = self.contact_lock(contact_id);
        let _guard = lock.lock().await;
        self.start_contact(contact_id, image).await
    }

    async fn stop(&self, contact_id: Uuid, reason: SandboxStopReason) -> AppResult<()> {
        let lock = self.contact_lock(contact_id);
        let _guard = lock.lock().await;
        let now = Utc::now();
        let Some(mut session) = self
            .repos
            .virtual_contacts
            .latest_sandbox_session(contact_id)
            .await?
            .filter(|s| {
                matches!(
                    s.status,
                    SandboxSessionStatus::Starting | SandboxSessionStatus::Running
                )
            })
        else {
            return Ok(());
        };
        if let Err(err) = self.backend.stop(&session.container_name, 5).await {
            let message = err.to_string();
            self.log(
                contact_id,
                Some(session.id),
                SandboxLogStream::System,
                format!("sandbox stop failed: {message}"),
                None,
                None,
                now,
            )
            .await;
            self.audit(
                contact_id,
                "sandbox_stop",
                serde_json::json!({"session_id": session.id, "ok": false, "error": message}),
                now,
            )
            .await;
            return Err(Self::unavailable(format!("sandbox stop failed: {message}")));
        }
        session.status = SandboxSessionStatus::Stopped;
        session.stop_reason = Some(reason);
        session.stopped_at = Some(now);
        session.updated_at = now;
        self.repos
            .virtual_contacts
            .save_sandbox_session(session.clone())
            .await?;
        self.log(
            contact_id,
            Some(session.id),
            SandboxLogStream::System,
            format!("sandbox stopped ({})", reason_name(reason)),
            None,
            None,
            now,
        )
        .await;
        self.audit(
            contact_id,
            "sandbox_stop",
            serde_json::json!({"session_id": session.id, "reason": reason_name(reason)}),
            now,
        )
        .await;
        Ok(())
    }

    async fn restart(&self, contact_id: Uuid, image: &str) -> AppResult<Uuid> {
        let lock = self.contact_lock(contact_id);
        let _guard = lock.lock().await;
        let now = Utc::now();
        let name = Self::container_name(contact_id);
        if let Some(mut session) = self
            .repos
            .virtual_contacts
            .latest_sandbox_session(contact_id)
            .await?
        {
            // Rebuild the container (stop + remove) while preserving the
            // `/workspace` host directory.
            let _ = self.backend.stop(&name, 5).await;
            let _ = self.backend.remove(&name, false).await;
            if session.status != SandboxSessionStatus::Removed {
                session.status = SandboxSessionStatus::Stopped;
                session.stop_reason = Some(SandboxStopReason::Restart);
                session.stopped_at = Some(now);
                session.updated_at = now;
                self.repos
                    .virtual_contacts
                    .save_sandbox_session(session.clone())
                    .await?;
                self.log(
                    contact_id,
                    Some(session.id),
                    SandboxLogStream::System,
                    "sandbox restarting (workspace directory preserved)".into(),
                    None,
                    None,
                    now,
                )
                .await;
                self.audit(
                    contact_id,
                    "sandbox_restart",
                    serde_json::json!({"previous_session_id": session.id}),
                    now,
                )
                .await;
            }
        }
        let new_session = self.start_contact(contact_id, image).await?;
        self.audit(
            contact_id,
            "sandbox_restart",
            serde_json::json!({"session_id": new_session, "ok": true}),
            now,
        )
        .await;
        Ok(new_session)
    }

    async fn exec(
        &self,
        contact_id: Uuid,
        command: &str,
        timeout_ms: u64,
    ) -> AppResult<SandboxExecResult> {
        let lock = self.contact_lock(contact_id);
        let _guard = lock.lock().await;
        let now = Utc::now();
        match self
            .repos
            .virtual_contacts
            .find_virtual_contact(contact_id)
            .await?
        {
            Some((user, _)) if user.deleted_at.is_none() => {}
            _ => return Err(Self::unavailable("该账号不存在或已注销")),
        }
        let timeout_ms = timeout_ms.clamp(1, self.runtime.exec_timeout_ms.max(1));
        let image = self.runtime.image.clone();
        let session = self
            .repos
            .virtual_contacts
            .latest_sandbox_session(contact_id)
            .await?
            .filter(|s| s.status == SandboxSessionStatus::Running);
        let session = match session {
            Some(s) => s,
            None => {
                let session_id = self.start_contact(contact_id, &image).await?;
                self.repos
                    .virtual_contacts
                    .find_sandbox_session(contact_id, session_id)
                    .await?
                    .ok_or_else(|| Self::unavailable("sandbox session missing after start"))?
            }
        };
        let secs = timeout_ms.div_ceil(1000).max(1);
        let argv = vec![
            "/usr/bin/timeout".to_string(),
            "-s".to_string(),
            "KILL".to_string(),
            format!("{secs}s"),
            "/bin/bash".to_string(),
            "-lc".to_string(),
            command.to_string(),
        ];
        let started = Instant::now();
        let output = match self
            .backend
            .exec(
                &session.container_name,
                &argv,
                &[],
                timeout_ms,
                self.runtime.exec_max_output_bytes,
            )
            .await
        {
            Ok(output) => output,
            Err(err) => {
                let message = err.to_string();
                self.log(
                    contact_id,
                    Some(session.id),
                    SandboxLogStream::System,
                    format!("sandbox exec failed: {message}"),
                    None,
                    None,
                    now,
                )
                .await;
                self.audit(
                    contact_id,
                    "sandbox_exec",
                    serde_json::json!({"command": command, "ok": false, "error": message}),
                    now,
                )
                .await;
                return Err(Self::unavailable(format!("sandbox exec failed: {message}")));
            }
        };
        let exec_id = Uuid::new_v4();
        let duration_ms = if output.duration_ms > 0 {
            output.duration_ms
        } else {
            started.elapsed().as_millis() as u64
        };
        let timed_out = output.timed_out || output.exit_code == 124;
        let mut wrote_any = false;
        for chunk in chunk_text(&output.stdout, SANDBOX_LOG_CHUNK_BYTES) {
            wrote_any = true;
            self.log(
                contact_id,
                Some(session.id),
                SandboxLogStream::Exec,
                chunk,
                Some(output.exit_code),
                Some(exec_id),
                now,
            )
            .await;
        }
        for chunk in chunk_text(&output.stderr, SANDBOX_LOG_CHUNK_BYTES) {
            wrote_any = true;
            self.log(
                contact_id,
                Some(session.id),
                SandboxLogStream::Exec,
                chunk,
                Some(output.exit_code),
                Some(exec_id),
                now,
            )
            .await;
        }
        if !wrote_any {
            self.log(
                contact_id,
                Some(session.id),
                SandboxLogStream::Exec,
                String::new(),
                Some(output.exit_code),
                Some(exec_id),
                now,
            )
            .await;
        }
        let mut updated_session = session.clone();
        updated_session.last_active_at = now;
        updated_session.updated_at = now;
        let _ = self
            .repos
            .virtual_contacts
            .save_sandbox_session(updated_session)
            .await;
        self.audit(
            contact_id,
            "sandbox_exec",
            serde_json::json!({
                "exec_id": exec_id,
                "exit_code": output.exit_code,
                "timed_out": timed_out,
                "duration_ms": duration_ms,
                "truncated": output.truncated,
            }),
            now,
        )
        .await;
        Ok(SandboxExecResult {
            exec_id,
            session_id: session.id,
            exit_code: output.exit_code,
            timed_out,
            duration_ms,
            stdout: output.stdout,
            stderr: output.stderr,
            truncated: output.truncated,
        })
    }

    async fn remove(&self, contact_id: Uuid) -> AppResult<()> {
        let lock = self.contact_lock(contact_id);
        let _guard = lock.lock().await;
        let now = Utc::now();
        let name = Self::container_name(contact_id);
        let mut ok = true;
        if let Err(err) = self.backend.remove(&name, true).await {
            tracing::warn!(error = %err, contact_id = %contact_id, "failed to remove sandbox container");
            ok = false;
        }
        // Legacy named-volume cleanup (containers created before the host
        // directory bind mount) + host workspace directory removal.
        let volume = SandboxContainerSpec::workspace_volume(contact_id);
        if let Err(err) = self.backend.remove_volume(&volume).await {
            tracing::warn!(error = %err, contact_id = %contact_id, volume = %volume, "failed to remove legacy sandbox workspace volume");
        }
        let workspace_dir =
            SandboxContainerSpec::workspace_dir(&self.runtime.workspace_root, contact_id);
        if let Err(err) = remove_workspace_dir(&workspace_dir) {
            tracing::warn!(error = %err, contact_id = %contact_id, dir = %workspace_dir, "failed to remove sandbox workspace directory");
            ok = false;
        }
        if let Some(mut session) = self
            .repos
            .virtual_contacts
            .latest_sandbox_session(contact_id)
            .await?
            .filter(|s| s.status != SandboxSessionStatus::Removed)
        {
            session.status = SandboxSessionStatus::Removed;
            session.stop_reason = Some(SandboxStopReason::ContactDeleted);
            session.stopped_at = Some(now);
            session.updated_at = now;
            self.repos
                .virtual_contacts
                .save_sandbox_session(session.clone())
                .await?;
            self.log(
                contact_id,
                Some(session.id),
                SandboxLogStream::System,
                "sandbox removed (contact deleted)".into(),
                None,
                None,
                now,
            )
            .await;
        }
        self.audit(
            contact_id,
            "sandbox_remove",
            serde_json::json!({"ok": ok}),
            now,
        )
        .await;
        Ok(())
    }

    async fn sweep_idle(&self, now: DateTime<Utc>) -> AppResult<usize> {
        let cutoff = now - Duration::seconds(self.runtime.idle_timeout_secs);
        let sessions = self
            .repos
            .virtual_contacts
            .list_active_sandbox_sessions()
            .await?;
        let mut stopped = 0;
        for session in sessions {
            if session.status == SandboxSessionStatus::Running
                && session.last_active_at < cutoff
                && self
                    .stop(session.contact_id, SandboxStopReason::Idle)
                    .await
                    .is_ok()
            {
                stopped += 1;
            }
        }
        Ok(stopped)
    }
}

impl DockerSandboxOrchestrator {
    async fn fail_start(
        &self,
        session: &mut SandboxSession,
        message: &str,
        now: DateTime<Utc>,
    ) -> AppError {
        session.status = SandboxSessionStatus::Failed;
        session.stop_reason = Some(SandboxStopReason::Error);
        session.stopped_at = Some(now);
        session.updated_at = now;
        let _ = self
            .repos
            .virtual_contacts
            .save_sandbox_session(session.clone())
            .await;
        self.log(
            session.contact_id,
            Some(session.id),
            SandboxLogStream::System,
            format!("sandbox start failed: {message}"),
            None,
            None,
            now,
        )
        .await;
        self.audit(
            session.contact_id,
            "sandbox_start",
            serde_json::json!({"session_id": session.id, "ok": false, "error": message}),
            now,
        )
        .await;
        Self::unavailable(format!("sandbox start failed: {message}"))
    }
}

fn remove_workspace_dir(dir: &str) -> std::io::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => std::fs::remove_file(dir),
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(dir),
        Ok(_) => std::fs::remove_file(dir),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

pub fn reason_name(reason: SandboxStopReason) -> &'static str {
    match reason {
        SandboxStopReason::Idle => "idle",
        SandboxStopReason::Manual => "manual",
        SandboxStopReason::Restart => "restart",
        SandboxStopReason::ContactDeleted => "contact_deleted",
        SandboxStopReason::ImageUpgrade => "image_upgrade",
        SandboxStopReason::Error => "error",
    }
}

/// Splits text into UTF-8-safe chunks of at most `max_bytes` bytes.
pub fn chunk_text(text: &str, max_bytes: usize) -> Vec<String> {
    if text.is_empty() || max_bytes == 0 {
        return Vec::new();
    }
    let mut chunks = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if current.len() + ch.len_utf8() > max_bytes {
            chunks.push(std::mem::take(&mut current));
        }
        current.push(ch);
    }
    if !current.is_empty() {
        chunks.push(current);
    }
    chunks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::models::group::GroupReplyMode;
    use crate::models::user::User;
    use crate::models::virtual_contact::{PolicyScope, VirtualContact, VirtualContactPolicy};
    use crate::repos::NewVirtualContactBundle;
    use crate::services::sandbox::SandboxOrchestrator;

    async fn test_orchestrator(
        backend: Arc<FakeDockerBackend>,
    ) -> (DockerSandboxOrchestrator, Uuid, Repos) {
        let repos = Repos::memory();
        let now = Utc::now();
        let owner_id = Uuid::new_v4();
        let contact_id = Uuid::new_v4();
        let owner = User {
            id: owner_id,
            zak_id: "owner_01".into(),
            username: Some("owner_01".into()),
            email: None,
            password_hash: Some("hash".into()),
            display_name: "Owner".into(),
            avatar_attachment_id: None,
            avatar_url: None,
            bio: String::new(),
            is_virtual: false,
            owner_id: None,
            is_elite: true,
            token_version: 0,
            last_active_at: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        };
        repos.users.create_user(owner.clone()).await.unwrap();
        let contact_user = User {
            id: contact_id,
            zak_id: format!("vc_{}", &contact_id.simple().to_string()[..12]),
            username: None,
            email: None,
            password_hash: None,
            display_name: "Mochi".into(),
            avatar_attachment_id: None,
            avatar_url: None,
            bio: String::new(),
            is_virtual: true,
            owner_id: Some(owner_id),
            is_elite: false,
            token_version: 0,
            last_active_at: None,
            created_at: now,
            updated_at: now,
            deleted_at: None,
        };
        let bundle = NewVirtualContactBundle {
            user: contact_user,
            contact: VirtualContact {
                user_id: contact_id,
                persona: "p".into(),
                distilled_persona: None,
                tagline: String::new(),
                greeting: String::new(),
                group_reply_mode: GroupReplyMode::MentionOnly,
                sandbox_image: None,
                network_allowlist: vec![],
                created_at: now,
                updated_at: now,
            },
            default_policy: VirtualContactPolicy {
                id: Uuid::new_v4(),
                contact_id,
                scope: PolicyScope::Default,
                friend_user_id: None,
                auto_reply: Some(true),
                allow_tools: Some(true),
                auto_accept_friends: Some(false),
                auto_distill: Some(false),
                updated_by: Some(owner_id),
                created_at: now,
                updated_at: now,
            },
            friendship: crate::models::friend::Friendship {
                id: Uuid::new_v4(),
                requester_id: owner_id,
                addressee_id: contact_id,
                status: crate::models::friend::FriendshipStatus::Accepted,
                message: None,
                auto_accepted: true,
                created_at: now,
                updated_at: now,
                responded_at: Some(now),
            },
        };
        repos.virtual_contacts.create_bundle(bundle).await.unwrap();
        let config = Config::for_tests();
        let runtime = SandboxRuntimeConfig::from_config(&config);
        let orchestrator = DockerSandboxOrchestrator::new(backend, repos.clone(), runtime);
        (orchestrator, contact_id, repos)
    }

    #[test]
    fn container_spec_has_hardened_flags_and_no_secrets() {
        let config = Config::for_tests();
        let runtime = SandboxRuntimeConfig::from_config(&config);
        let contact = Uuid::new_v4();
        let spec = build_container_spec(&runtime, contact, None);
        assert_eq!(spec.name, format!("zakchat-vc-{contact}"));
        assert_eq!(spec.nano_cpus, 1_000_000_000);
        assert_eq!(spec.memory_bytes, 512 * 1024 * 1024);
        assert_eq!(spec.pids_limit, 128);
        assert!(spec.readonly_rootfs);
        assert_eq!(spec.user, "10001:10001");
        assert_eq!(spec.cap_drop, vec!["ALL".to_string()]);
        assert_eq!(spec.security_opt, vec!["no-new-privileges".to_string()]);
        assert_eq!(spec.network, "zakchat_sandbox");
        assert!(spec
            .tmpfs
            .contains(&("/tmp".to_string(), "rw,noexec,nosuid,size=64m".to_string())));
        assert_eq!(spec.mounts.len(), 1);
        assert_eq!(spec.mounts[0].kind, SandboxMountKind::Bind);
        assert_eq!(
            spec.mounts[0].source,
            SandboxContainerSpec::workspace_dir(&runtime.workspace_root, contact)
        );
        assert!(spec.mounts[0].source.ends_with(&contact.to_string()));
        assert_eq!(spec.mounts[0].target, "/workspace");
        assert_eq!(spec.working_dir, "/workspace");
        // Only non-secret runtime wiring in container env.
        let env_keys: Vec<&str> = spec
            .env
            .iter()
            .map(|e| e.split('=').next().unwrap())
            .collect();
        assert_eq!(env_keys, vec!["VC_ID", "GATEWAY_URL", "WORKSPACE"]);
        let joined = spec.env.join(" ");
        assert!(!joined.contains("SANDBOX_TOKEN"));
        assert!(!joined.contains("LLM_API_KEY"));
        assert!(!joined.contains("DATABASE_URL"));
        assert!(!joined.contains("JWT_SECRET"));
        // No docker socket mount anywhere.
        assert!(spec
            .mounts
            .iter()
            .all(|m| !m.source.contains("docker.sock")));
        assert_eq!(
            spec.labels
                .iter()
                .find(|(k, _)| k == "zakchat.managed")
                .map(|(_, v)| v.as_str()),
            Some("true")
        );
        assert_eq!(
            spec.labels
                .iter()
                .find(|(k, _)| k == "zakchat.vc")
                .map(|(_, v)| v.as_str()),
            Some(contact.to_string().as_str())
        );
    }

    #[tokio::test]
    async fn start_exec_stop_restart_state_machine_logs_and_audit() {
        let backend = Arc::new(FakeDockerBackend::new());
        backend.push_exec_output(DockerExecOutput {
            exit_code: 0,
            stdout: "hello\nworld\n".into(),
            stderr: "warn\n".into(),
            timed_out: false,
            truncated: false,
            duration_ms: 12,
        });
        let (orchestrator, contact_id, repos) = test_orchestrator(backend.clone()).await;
        let name = format!("zakchat-vc-{contact_id}");

        // start creates hardened container + running session
        let session_id = orchestrator
            .start(contact_id, "zakchat/sandbox-pi:dev")
            .await
            .unwrap();
        assert_eq!(backend.specs().len(), 1);
        assert_eq!(backend.specs()[0].spec.name, name);
        assert_eq!(backend.container_running(&name), Some(true));
        let session = repos
            .virtual_contacts
            .find_sandbox_session(contact_id, session_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(session.status, SandboxSessionStatus::Running);
        assert!(session
            .container_id
            .as_deref()
            .unwrap()
            .starts_with("fake-container-"));
        assert_eq!(session.stop_reason, None);
        // Idempotent start does not recreate container.
        let again = orchestrator
            .start(contact_id, "zakchat/sandbox-pi:dev")
            .await
            .unwrap();
        assert_eq!(again, session_id);
        assert_eq!(backend.specs().len(), 1);

        // exec runs wrapped command, stores logs + audit
        let result = orchestrator
            .exec(contact_id, "ls -la", 5_000)
            .await
            .unwrap();
        assert_eq!(result.session_id, session_id);
        assert_eq!(result.exit_code, 0);
        assert!(!result.timed_out);
        assert_eq!(result.stdout, "hello\nworld\n");
        assert_eq!(result.stderr, "warn\n");
        let calls = backend.exec_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, name);
        assert_eq!(calls[0].command[0], "/usr/bin/timeout");
        assert_eq!(calls[0].command[2], "KILL");
        assert_eq!(calls[0].command[3], "5s");
        assert_eq!(calls[0].command[4], "/bin/bash");
        assert_eq!(calls[0].command[5], "-lc");
        assert_eq!(calls[0].command[6], "ls -la");
        assert!(
            calls[0].env.is_empty(),
            "exec must not leak secrets through env"
        );
        assert_eq!(calls[0].timeout_ms, 5_000);
        assert_eq!(calls[0].max_output_bytes, 65_536);
        let logs = repos
            .virtual_contacts
            .list_sandbox_logs(
                contact_id,
                Some(session_id),
                Some(SandboxLogStream::Exec),
                0,
                20,
            )
            .await
            .unwrap();
        assert_eq!(logs.len(), 2);
        assert_eq!(logs[0].content, "hello\nworld\n");
        assert_eq!(logs[0].exit_code, Some(0));
        assert_eq!(logs[0].exec_id, Some(result.exec_id));
        assert_eq!(logs[1].content, "warn\n");
        let sys_logs = repos
            .virtual_contacts
            .list_sandbox_logs(contact_id, None, Some(SandboxLogStream::System), 0, 20)
            .await
            .unwrap();
        assert!(sys_logs
            .iter()
            .any(|l| l.content.contains("sandbox started")));

        // timeout / truncation flags are surfaced
        backend.push_exec_output(DockerExecOutput {
            exit_code: 124,
            stdout: "partial".into(),
            stderr: String::new(),
            timed_out: true,
            truncated: true,
            duration_ms: 30_000,
        });
        let timed = orchestrator
            .exec(contact_id, "sleep 999", 30_000)
            .await
            .unwrap();
        assert!(timed.timed_out);
        assert_eq!(timed.exit_code, 124);
        assert!(timed.truncated);

        // stop -> stopped with manual reason; stop again is idempotent no-op
        orchestrator
            .stop(contact_id, SandboxStopReason::Manual)
            .await
            .unwrap();
        assert_eq!(backend.container_running(&name), Some(false));
        let stopped = repos
            .virtual_contacts
            .latest_sandbox_session(contact_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stopped.status, SandboxSessionStatus::Stopped);
        assert_eq!(stopped.stop_reason, Some(SandboxStopReason::Manual));
        assert!(stopped.stopped_at.is_some());
        let stop_calls = backend.stopped().len();
        orchestrator
            .stop(contact_id, SandboxStopReason::Manual)
            .await
            .unwrap();
        assert_eq!(backend.stopped().len(), stop_calls);

        // restart rebuilds container (keeps workspace dir) with a new session row
        let new_session_id = orchestrator
            .restart(contact_id, "zakchat/sandbox-pi:dev")
            .await
            .unwrap();
        assert_ne!(new_session_id, session_id);
        assert_eq!(backend.specs().len(), 2);
        assert!(
            backend.specs()[1].spec.mounts[0]
                .source
                .ends_with(&format!("/{contact_id}")),
            "restart must keep the same workspace directory mount"
        );
        assert_eq!(
            backend.specs()[1].spec.mounts[0].source,
            backend.specs()[0].spec.mounts[0].source
        );
        assert_eq!(backend.removed(), vec![(name.clone(), false)]);
        let new_session = repos
            .virtual_contacts
            .find_sandbox_session(contact_id, new_session_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(new_session.status, SandboxSessionStatus::Running);

        // exec auto-starts a stopped sandbox
        orchestrator
            .stop(contact_id, SandboxStopReason::Manual)
            .await
            .unwrap();
        let auto = orchestrator
            .exec(contact_id, "echo hi", 1_000)
            .await
            .unwrap();
        assert_eq!(auto.exit_code, 0);

        // remove marks sessions removed + removes volumes
        orchestrator.remove(contact_id).await.unwrap();
        assert_eq!(backend.removed().last().unwrap(), &(name.clone(), true));
        let removed = repos
            .virtual_contacts
            .latest_sandbox_session(contact_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(removed.status, SandboxSessionStatus::Removed);
        assert_eq!(removed.stop_reason, Some(SandboxStopReason::ContactDeleted));

        // audit trail present
        // (audit rows are stored in the in-memory store; verified indirectly via repo-level smoke)
    }

    #[tokio::test]
    async fn start_failure_marks_session_failed_and_maps_to_503() {
        let backend = Arc::new(FakeDockerBackend::new().with_fail_create("no such image"));
        let (orchestrator, contact_id, repos) = test_orchestrator(backend).await;
        let err = orchestrator
            .start(contact_id, "zakchat/sandbox-pi:missing")
            .await
            .unwrap_err();
        assert_eq!(err.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(err.code(), "sandbox_unavailable");
        let session = repos
            .virtual_contacts
            .latest_sandbox_session(contact_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(session.status, SandboxSessionStatus::Failed);
        assert_eq!(session.stop_reason, Some(SandboxStopReason::Error));
        let logs = repos
            .virtual_contacts
            .list_sandbox_logs(contact_id, None, Some(SandboxLogStream::System), 0, 10)
            .await
            .unwrap();
        assert!(logs.iter().any(|l| l.content.contains("no such image")));

        // exec failure also maps to 503 + system log
        let backend = Arc::new(FakeDockerBackend::new().with_fail_exec("exec boom"));
        let (orchestrator, contact_id, repos) = test_orchestrator(backend).await;
        let _ = orchestrator.start(contact_id, "img").await.unwrap();
        let err = orchestrator
            .exec(contact_id, "id", 1_000)
            .await
            .unwrap_err();
        assert_eq!(err.code(), "sandbox_unavailable");
        let logs = repos
            .virtual_contacts
            .list_sandbox_logs(contact_id, None, Some(SandboxLogStream::System), 0, 20)
            .await
            .unwrap();
        assert!(logs.iter().any(|l| l.content.contains("exec boom")));
    }

    #[tokio::test]
    async fn sweep_idle_stops_stale_running_sessions_only() {
        let backend = Arc::new(FakeDockerBackend::new());
        let (orchestrator, contact_id, repos) = test_orchestrator(backend.clone()).await;
        let sid = orchestrator.start(contact_id, "img").await.unwrap();
        let now = Utc::now();
        // Not stale yet
        assert_eq!(
            orchestrator
                .sweep_idle(now + Duration::seconds(100))
                .await
                .unwrap(),
            0
        );
        // Backdate last_active_at beyond idle timeout (900s)
        let mut session = repos
            .virtual_contacts
            .find_sandbox_session(contact_id, sid)
            .await
            .unwrap()
            .unwrap();
        session.last_active_at = now - Duration::seconds(1_000);
        repos
            .virtual_contacts
            .save_sandbox_session(session)
            .await
            .unwrap();
        assert_eq!(orchestrator.sweep_idle(now).await.unwrap(), 1);
        let session = repos
            .virtual_contacts
            .find_sandbox_session(contact_id, sid)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(session.status, SandboxSessionStatus::Stopped);
        assert_eq!(session.stop_reason, Some(SandboxStopReason::Idle));
        assert_eq!(
            backend.container_running(&format!("zakchat-vc-{contact_id}")),
            Some(false)
        );
    }

    #[tokio::test]
    async fn exec_output_is_chunked_for_large_logs() {
        let backend = Arc::new(FakeDockerBackend::new());
        let big = "a".repeat(20_000);
        backend.push_exec_output(DockerExecOutput {
            exit_code: 0,
            stdout: big.clone(),
            stderr: String::new(),
            timed_out: false,
            truncated: false,
            duration_ms: 5,
        });
        let (orchestrator, contact_id, repos) = test_orchestrator(backend).await;
        let sid = orchestrator.start(contact_id, "img").await.unwrap();
        let result = orchestrator
            .exec(contact_id, "cat big", 1_000)
            .await
            .unwrap();
        assert_eq!(result.stdout.len(), 20_000);
        let logs = repos
            .virtual_contacts
            .list_sandbox_logs(contact_id, Some(sid), Some(SandboxLogStream::Exec), 0, 50)
            .await
            .unwrap();
        assert_eq!(logs.len(), 3, "20k bytes split into 8KB chunks");
        assert!(logs
            .iter()
            .all(|l| l.content.len() <= SANDBOX_LOG_CHUNK_BYTES));
        assert_eq!(logs.iter().map(|l| l.content.len()).sum::<usize>(), 20_000);
        assert_eq!(chunk_text("你好世界", 6).len(), 2, "UTF-8 safe chunking");
    }
}
