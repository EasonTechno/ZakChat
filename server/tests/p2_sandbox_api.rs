mod common;

use std::sync::Arc;

use axum::http::StatusCode;
use common::*;
use serde_json::json;
use zakchat_server::config::Config;
use zakchat_server::services::sandbox_docker::{DockerExecOutput, FakeDockerBackend};

fn exec_output(stdout: &str, stderr: &str, exit_code: i32) -> DockerExecOutput {
    DockerExecOutput {
        exit_code,
        stdout: stdout.into(),
        stderr: stderr.into(),
        timed_out: false,
        truncated: false,
        duration_ms: 12,
    }
}

#[tokio::test]
async fn sandbox_http_lifecycle_exec_logs_restart_and_delete_with_fake_docker() {
    let backend = Arc::new(FakeDockerBackend::new());
    let app = test_app_with_fake_docker(Config::for_tests(), backend.clone()).await;
    let owner = user(&app, "owner_01", "Owner").await;
    let friend = user(&app, "friend_01", "Friend").await;
    let contact_id = create_virtual(&app, &owner, "Mochi").await;
    add_virtual_friend(&app, &owner, &friend, &contact_id).await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let container = format!("zakchat-vc-{contact_id}");

    // Initial status is not_created; non-owner denied even on the real orchestrator.
    let status = app
        .get(&format!("{base}/sandbox"), Some(&owner.token))
        .await;
    assert_eq!(status.status, StatusCode::OK, "{}", status.body);
    assert_eq!(status.body["status"], "not_created");
    assert_eq!(status.body["container_name"], container);
    let denied = app
        .post(&format!("{base}/sandbox/start"), Some(&friend.token), None)
        .await;
    assert_error(&denied, StatusCode::FORBIDDEN, "not_virtual_owner");

    // Start creates a hardened per-contact container + running session.
    let started = app
        .post(&format!("{base}/sandbox/start"), Some(&owner.token), None)
        .await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.body);
    assert_eq!(started.body["status"], "running");
    assert_eq!(started.body["container_name"], container);
    assert_eq!(started.body["image"], "zakchat/sandbox-pi:dev");
    let session1 = started.body["session_id"].as_str().unwrap().to_string();
    let specs = backend.specs();
    assert_eq!(specs.len(), 1);
    let spec = &specs[0].spec;
    assert_eq!(spec.name, container);
    assert!(spec.readonly_rootfs);
    assert_eq!(spec.user, "10001:10001");
    assert_eq!(spec.nano_cpus, 1_000_000_000);
    assert_eq!(spec.memory_bytes, 512 * 1024 * 1024);
    assert_eq!(spec.pids_limit, 128);
    assert_eq!(spec.cap_drop, vec!["ALL".to_string()]);
    assert_eq!(spec.security_opt, vec!["no-new-privileges".to_string()]);
    assert_eq!(spec.network, "zakchat_sandbox");
    let env_joined = spec.env.join(" ");
    assert!(!env_joined.contains("SANDBOX_TOKEN"));
    assert!(!env_joined.contains("LLM_API_KEY"));
    assert!(!env_joined.contains("DATABASE_URL"));
    assert!(spec
        .mounts
        .iter()
        .all(|m| !m.source.contains("docker.sock")));
    assert_eq!(
        spec.mounts[0].kind,
        zakchat_server::services::sandbox_docker::SandboxMountKind::Bind
    );
    assert_eq!(
        spec.mounts[0].source,
        format!(
            "{}/{}",
            app.state.config.workspace_root.trim_end_matches('/'),
            contact_id
        )
    );
    assert_eq!(backend.container_running(&container), Some(true));

    // Start is idempotent (same session, no extra container).
    let again = app
        .post(&format!("{base}/sandbox/start"), Some(&owner.token), None)
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["session_id"], session1);
    assert_eq!(backend.specs().len(), 1);

    // Exec runs through timeout + bash -lc, returns stdout/stderr and logs to sandbox_logs.
    backend.push_exec_output(exec_output("hello sandbox\n", "warn\n", 0));
    let exec = app
        .post(
            &format!("{base}/sandbox/exec"),
            Some(&owner.token),
            Some(json!({"command": "id && pwd", "timeout_ms": 5000})),
        )
        .await;
    assert_eq!(exec.status, StatusCode::OK, "{}", exec.body);
    assert_eq!(exec.body["exit_code"], 0);
    assert_eq!(exec.body["timed_out"], false);
    assert_eq!(exec.body["truncated"], false);
    assert_eq!(exec.body["stdout"], "hello sandbox\n");
    assert_eq!(exec.body["stderr"], "warn\n");
    assert_eq!(exec.body["session_id"], session1);
    assert!(exec.body["exec_id"].is_string());
    let exec_calls = backend.exec_calls();
    assert_eq!(exec_calls.len(), 1);
    assert_eq!(exec_calls[0].name, container);
    assert_eq!(exec_calls[0].timeout_ms, 5000);
    assert_eq!(
        &exec_calls[0].command[..5],
        &[
            "/usr/bin/timeout".to_string(),
            "-s".to_string(),
            "KILL".to_string(),
            "5s".to_string(),
            "/bin/bash".to_string()
        ]
    );
    assert_eq!(exec_calls[0].command[5], "-lc");
    assert_eq!(exec_calls[0].command[6], "id && pwd");
    assert!(
        exec_calls[0].env.is_empty(),
        "exec env must not carry secrets"
    );

    // Exec timeout/truncation flags surface (200 + timed_out=true, exit_code=124).
    backend.push_exec_output(DockerExecOutput {
        exit_code: 124,
        stdout: "partial".into(),
        stderr: String::new(),
        timed_out: true,
        truncated: true,
        duration_ms: 30_000,
    });
    let timed = app
        .post(
            &format!("{base}/sandbox/exec"),
            Some(&owner.token),
            Some(json!({"command": "sleep 999", "timeout_ms": 30000})),
        )
        .await;
    assert_eq!(timed.status, StatusCode::OK, "{}", timed.body);
    assert_eq!(timed.body["timed_out"], true);
    assert_eq!(timed.body["exit_code"], 124);
    assert_eq!(timed.body["truncated"], true);

    // Validation: empty command / invalid timeout -> 422 validation_error.
    let empty = app
        .post(
            &format!("{base}/sandbox/exec"),
            Some(&owner.token),
            Some(json!({"command": "   "})),
        )
        .await;
    assert_error(&empty, StatusCode::UNPROCESSABLE_ENTITY, "validation_error");
    let bad_timeout = app
        .post(
            &format!("{base}/sandbox/exec"),
            Some(&owner.token),
            Some(json!({"command": "id", "timeout_ms": 30001})),
        )
        .await;
    assert_error(
        &bad_timeout,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_error",
    );

    // Logs include exec output (chunked lines) with exit code.
    let logs = app
        .get(
            &format!("{base}/sandbox/logs?stream=exec"),
            Some(&owner.token),
        )
        .await;
    assert_eq!(logs.status, StatusCode::OK, "{}", logs.body);
    let contents: Vec<&str> = logs
        .arr("items")
        .iter()
        .map(|l| l["content"].as_str().unwrap())
        .collect();
    assert!(contents.contains(&"hello sandbox\n"), "{contents:?}");
    assert!(contents.contains(&"warn\n"), "{contents:?}");
    assert!(contents.contains(&"partial"), "{contents:?}");

    // Stop transitions to stopped/manual; exec auto-starts a stopped sandbox.
    let stopped = app
        .post(&format!("{base}/sandbox/stop"), Some(&owner.token), None)
        .await;
    assert_eq!(stopped.status, StatusCode::OK, "{}", stopped.body);
    assert_eq!(stopped.body["status"], "stopped");
    assert_eq!(stopped.body["stop_reason"], "manual");
    assert_eq!(backend.container_running(&container), Some(false));
    backend.push_exec_output(exec_output("auto-started\n", "", 0));
    let auto = app
        .post(
            &format!("{base}/sandbox/exec"),
            Some(&owner.token),
            Some(json!({"command": "echo hi"})),
        )
        .await;
    assert_eq!(auto.status, StatusCode::OK, "{}", auto.body);
    assert_eq!(auto.body["stdout"], "auto-started\n");
    assert_eq!(backend.container_running(&container), Some(true));
    let restarted_session = app
        .get(&format!("{base}/sandbox"), Some(&owner.token))
        .await;
    assert_eq!(restarted_session.body["status"], "running");
    assert_ne!(
        restarted_session.body["session_id"],
        session1.as_str(),
        "auto-start after stop creates a new session"
    );

    // Restart rebuilds the container with a new session while keeping the volume.
    let restart = app
        .post(&format!("{base}/sandbox/restart"), Some(&owner.token), None)
        .await;
    assert_eq!(restart.status, StatusCode::OK, "{}", restart.body);
    assert_eq!(restart.body["status"], "running");
    let session2 = restart.body["session_id"].as_str().unwrap().to_string();
    assert_ne!(session2, session1);
    let specs = backend.specs();
    assert!(specs.len() >= 2, "restart recreates container");
    assert_eq!(
        specs.last().unwrap().spec.mounts[0].source,
        format!(
            "{}/{}",
            app.state.config.workspace_root.trim_end_matches('/'),
            contact_id
        )
    );
    assert!(backend
        .removed()
        .iter()
        .any(|(name, volumes)| name == &container && !volumes));

    // Delete virtual contact removes container + volume and marks session removed.
    let deleted = app.delete(&base, Some(&owner.token)).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_eq!(
        backend.removed().last().map(|(n, v)| (n.as_str(), *v)),
        Some((container.as_str(), true))
    );
    assert_eq!(backend.container_running(&container), None);
    assert!(
        backend
            .removed_volumes()
            .contains(&format!("vc-workspace-{contact_id}")),
        "workspace volume must be removed on delete"
    );
    let after_delete = app
        .get(&format!("{base}/sandbox"), Some(&owner.token))
        .await;
    assert_eq!(after_delete.body["status"], "removed");
    let start_deleted = app
        .post(&format!("{base}/sandbox/start"), Some(&owner.token), None)
        .await;
    assert_error(
        &start_deleted,
        StatusCode::CONFLICT,
        "virtual_contact_deleted",
    );
}

#[tokio::test]
async fn sandbox_start_failure_maps_to_503_and_marks_session_failed() {
    let backend = Arc::new(FakeDockerBackend::new().with_fail_create("no such image"));
    let app = test_app_with_fake_docker(Config::for_tests(), backend.clone()).await;
    let owner = user(&app, "owner_02", "Owner").await;
    let contact_id = create_virtual(&app, &owner, "Yuki").await;
    let base = format!("/api/v1/virtual-contacts/{contact_id}");
    let started = app
        .post(&format!("{base}/sandbox/start"), Some(&owner.token), None)
        .await;
    assert_error(
        &started,
        StatusCode::SERVICE_UNAVAILABLE,
        "sandbox_unavailable",
    );
    let status = app
        .get(&format!("{base}/sandbox"), Some(&owner.token))
        .await;
    assert_eq!(status.body["status"], "failed", "{}", status.body);
    assert_eq!(status.body["stop_reason"], "error");
    let logs = app
        .get(&format!("{base}/sandbox/logs"), Some(&owner.token))
        .await;
    assert!(logs
        .arr("items")
        .iter()
        .any(|l| l["content"].as_str().unwrap().contains("no such image")));
    // Container was never left running.
    assert_eq!(
        backend.container_running(&format!("zakchat-vc-{contact_id}")),
        None
    );
}
