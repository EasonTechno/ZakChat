//! Sandbox orchestration contract (P1: interface + placeholder only).
//!
//! Owner decision (2026-12-26): the virtual contact sandbox Pi runtime will
//! use an existing agent CLI (e.g. Claude Code / OpenCode; concrete choice in
//! P2). P1 only keeps this orchestrator contract and the HTTP placeholders.
//!
//! P2 implementation (`DockerSandboxOrchestrator`, run by `zakchat-worker`
//! with access to `/var/run/docker.sock`, never by the API process):
//! - container name `zakchat-vc-{contact_id}`, labels `zakchat.vc={contact_id}`
//!   and `zakchat.managed=true`, network `zakchat_sandbox` (internal: true),
//!   workspace volume `vc-workspace-{contact_id}` mounted at `/workspace`,
//!   `--read-only`, `--tmpfs /tmp:rw,noexec,nosuid,size=64m`, `--cap-drop=ALL`,
//!   `--security-opt no-new-privileges`, `--pids-limit=128`, `--memory=512m`,
//!   `--cpus=1.0`, `--user 10001:10001`.
//! - `exec`: `docker exec --user 10001:10001 -w /workspace <container> /bin/bash -lc <command>`
//!   (argv array, never host shell concatenation), timeout <= 30 s (exit 124,
//!   `timed_out = true`), stdout/stderr each capped at 64 KiB and recorded in
//!   `sandbox_logs(stream = 'exec')` + `vc_audit_logs(action = 'sandbox_exec')`.
//! - `start/stop/restart`: persist `sandbox_sessions` transitions
//!   (`starting -> running -> stopped/failed/removed`, `stop_reason`), enforce
//!   one active session per contact; idle stop after `SANDBOX_IDLE_TIMEOUT`
//!   (900 s).
//!
//! In P1 every mutating method returns `503 sandbox_unavailable`; read APIs
//! (`GET /sandbox`, `GET /sandbox/logs`) serve real records from
//! `sandbox_sessions` / `sandbox_logs`.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::models::virtual_contact::{SandboxStopReason, VcRunEventKind};

/// Result of `POST /virtual-contacts/{id}/sandbox/exec`
/// (OpenAPI `SandboxExecResponse`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SandboxExecResult {
    pub exec_id: Uuid,
    pub session_id: Uuid,
    pub exit_code: i32,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

/// Optional hook so a P2 orchestrator can stream runtime events/logs without
/// changing the HTTP or reply-worker layers.
#[derive(Debug, Clone)]
pub enum SandboxRuntimeEvent {
    Log {
        stream: crate::models::virtual_contact::SandboxLogStream,
        content: String,
        exit_code: Option<i32>,
        exec_id: Option<Uuid>,
    },
    RunEvent {
        run_id: Uuid,
        kind: VcRunEventKind,
        payload: serde_json::Value,
    },
}

/// Port for Docker sandbox lifecycle + exec (P2 implementation).
#[async_trait]
pub trait SandboxOrchestrator: Send + Sync {
    /// Idempotent start: returns the active session id once the container is
    /// healthy (`starting -> running`).
    async fn start(&self, contact_id: Uuid, image: &str) -> AppResult<Uuid>;
    /// Idempotent stop with explicit reason (`manual` / `idle` / ...).
    async fn stop(&self, contact_id: Uuid, reason: SandboxStopReason) -> AppResult<()>;
    /// Rebuilds the container while keeping the `/workspace` volume.
    async fn restart(&self, contact_id: Uuid, image: &str) -> AppResult<Uuid>;
    /// Runs a troubleshooting command inside the sandbox (timeout <= 30 s).
    async fn exec(
        &self,
        contact_id: Uuid,
        command: &str,
        timeout_ms: u64,
    ) -> AppResult<SandboxExecResult>;
    /// Removes the container and workspace volume (virtual contact deleted).
    async fn remove(&self, contact_id: Uuid) -> AppResult<()>;
    /// Stops running sandboxes idle since `now - SANDBOX_IDLE_TIMEOUT`.
    /// Returns the number of containers stopped (default: no-op).
    async fn sweep_idle(&self, _now: DateTime<Utc>) -> AppResult<usize> {
        Ok(0)
    }
}

/// P1 placeholder: all mutating operations report `503 sandbox_unavailable`.
/// Owner/membership/validation checks happen in the service layer before this
/// port is called, so non-owners still receive `403 not_virtual_owner`.
pub struct UnimplementedSandboxOrchestrator;

impl UnimplementedSandboxOrchestrator {
    fn unavailable() -> AppError {
        AppError::sandbox_unavailable(
            "沙箱 Docker/Pi 编排将在 P2 接入（当前为接口占位；Pi runtime 将使用现成 agent CLI）",
        )
    }
}

#[async_trait]
impl SandboxOrchestrator for UnimplementedSandboxOrchestrator {
    async fn start(&self, _contact_id: Uuid, _image: &str) -> AppResult<Uuid> {
        Err(Self::unavailable())
    }

    async fn stop(&self, _contact_id: Uuid, _reason: SandboxStopReason) -> AppResult<()> {
        Err(Self::unavailable())
    }

    async fn restart(&self, _contact_id: Uuid, _image: &str) -> AppResult<Uuid> {
        Err(Self::unavailable())
    }

    async fn exec(
        &self,
        _contact_id: Uuid,
        _command: &str,
        _timeout_ms: u64,
    ) -> AppResult<SandboxExecResult> {
        Err(Self::unavailable())
    }

    async fn remove(&self, _contact_id: Uuid) -> AppResult<()> {
        Err(Self::unavailable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn placeholder_orchestrator_returns_503_contract_error() {
        let orchestrator = UnimplementedSandboxOrchestrator;
        let contact_id = Uuid::new_v4();
        let err = orchestrator
            .start(contact_id, "zakchat/sandbox-pi:dev")
            .await
            .unwrap_err();
        assert_eq!(err.status(), axum::http::StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(err.code(), "sandbox_unavailable");
        let err = orchestrator
            .stop(contact_id, SandboxStopReason::Manual)
            .await
            .unwrap_err();
        assert_eq!(err.code(), "sandbox_unavailable");
        let err = orchestrator.restart(contact_id, "img").await.unwrap_err();
        assert_eq!(err.code(), "sandbox_unavailable");
        let err = orchestrator
            .exec(contact_id, "ls", 30_000)
            .await
            .unwrap_err();
        assert_eq!(err.code(), "sandbox_unavailable");
        let err = orchestrator.remove(contact_id).await.unwrap_err();
        assert_eq!(err.code(), "sandbox_unavailable");
    }
}
