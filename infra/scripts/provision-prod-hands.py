#!/usr/bin/env python3
"""Provision the ZakChat production compose for worker + sandbox-gateway + hands.

Run as root on the production host after backing up /opt/zakchat and loading the
new images. It preserves every existing secret/DB/S3/mail/AI key from app.env,
adds a dedicated INTERNAL_TOKEN, splits api/worker env files (uid 10001), creates
/opt/zakchat/workspaces (uid 10001, mode 0700), and writes the new compose.yaml
(api + worker + sandbox-gateway + db/redis/minio). Existing nginx/certs/DB data
are untouched.

Usage:
  python3 provision-prod-hands.py \
      --dir /opt/zakchat \
      --server-image zakchat-local:0.1.4-hands \
      --sandbox-image zakchat/sandbox-pi:0.1.4-hands \
      --docker-gid 988
"""

import argparse
import os
import secrets
from pathlib import Path

SKIP_KEYS = {
    "APP_ROLE",
    "SANDBOX_ENABLED",
    "SANDBOX_RUNNER",
    "SANDBOX_IMAGE",
    "SANDBOX_NETWORK",
    "SANDBOX_GATEWAY_URL",
    "SANDBOX_PROXY_URL",
    "SANDBOX_WORKER_URL",
    "WORKSPACE_ROOT",
    "WORKSPACE_QUOTA_BYTES",
    "WORKSPACE_MAX_FILE_BYTES",
    "WORKSPACE_MAX_READ_BYTES",
    "WORKSPACE_TRASH_ENABLED",
    "WORKER_INTERNAL_ADDR",
    "INTERNAL_TOKEN",
    "REPLY_WORKER_ENABLED",
    "DISTILL_WORKER_ENABLED",
    "REPLY_ENGINE",
    "PI_CLI_FORMAT",
    "PI_CLI_COMMAND",
    "PI_CLI_ARGS",
    "PI_RUN_TIMEOUT_MS",
    "SANDBOX_MAX_ACTIVE",
    "SANDBOX_EXEC_TIMEOUT_MS",
    "SANDBOX_EXEC_MAX_OUTPUT_BYTES",
    "SANDBOX_IDLE_TIMEOUT",
    "SANDBOX_IDLE_SWEEP_INTERVAL_MS",
}


def parse_env(text: str) -> list[tuple[str, str]]:
    pairs: list[tuple[str, str]] = []
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        pairs.append((key.strip(), value.strip()))
    return pairs


def write_env(path: Path, pairs: list[tuple[str, str]]) -> None:
    body = "\n".join(f"{k}={v}" for k, v in pairs) + "\n"
    path.write_text(body)
    os.chown(path, 10001, 10001)
    os.chmod(path, 0o400)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dir", default="/opt/zakchat")
    ap.add_argument("--server-image", required=True)
    ap.add_argument("--sandbox-image", required=True)
    ap.add_argument("--docker-gid", default="988")
    args = ap.parse_args()
    root = Path(args.dir)
    app_env = root / "app.env"
    raw_pairs = parse_env(app_env.read_text())
    raw_map = dict(raw_pairs)
    base = {k: v for k, v in raw_pairs if k not in SKIP_KEYS}
    internal_token = raw_map.get("INTERNAL_TOKEN")
    if not internal_token:
        # Reuse an existing generated token so repeated provisioning is
        # idempotent (api/worker/gateway must share the same value).
        for candidate in ("api.env", "worker.env", "gateway.env"):
            path = root / candidate
            if path.exists():
                for key, value in parse_env(path.read_text()):
                    if key == "INTERNAL_TOKEN" and value:
                        internal_token = value
                        break
            if internal_token:
                break
    internal_token = internal_token or secrets.token_hex(32)

    sandbox_keys = {
        "SANDBOX_ENABLED": "true",
        "SANDBOX_RUNNER": "docker",
        "SANDBOX_IMAGE": args.sandbox_image,
        "SANDBOX_NETWORK": "zakchat_sandbox",
        "SANDBOX_GATEWAY_URL": "http://sandbox-gateway:8090",
        "SANDBOX_PROXY_URL": "http://sandbox-gateway:3128",
        "WORKSPACE_ROOT": str(root / "workspaces"),
        "WORKSPACE_QUOTA_BYTES": "268435456",
        "WORKSPACE_MAX_FILE_BYTES": "8388608",
        "WORKSPACE_MAX_READ_BYTES": "262144",
        "WORKSPACE_TRASH_ENABLED": "true",
        "INTERNAL_TOKEN": internal_token,
        "SANDBOX_MAX_ACTIVE": "2",
        "SANDBOX_EXEC_TIMEOUT_MS": "30000",
        "SANDBOX_EXEC_MAX_OUTPUT_BYTES": "65536",
        "SANDBOX_IDLE_TIMEOUT": "900",
        "SANDBOX_IDLE_SWEEP_INTERVAL_MS": "60000",
    }

    api_map = dict(base)
    api_map.update(
        {
            "APP_ROLE": "api",
            "SANDBOX_WORKER_URL": "http://worker:8091",
            "REPLY_WORKER_ENABLED": "false",
            "DISTILL_WORKER_ENABLED": "false",
        }
    )
    api_map.update(sandbox_keys)
    write_env(root / "api.env", list(api_map.items()))

    worker_map = dict(base)
    worker_map.update(sandbox_keys)
    worker_map.update(
        {
            "APP_ROLE": "worker",
            "WORKER_INTERNAL_ADDR": "0.0.0.0:8091",
            "REPLY_WORKER_ENABLED": "true",
            "REPLY_ENGINE": "pi",
            "DISTILL_WORKER_ENABLED": "true",
            "PI_CLI_FORMAT": "pi_ndjson",
            "PI_CLI_COMMAND": "pi-cli",
            "PI_CLI_ARGS": "",
            "PI_RUN_TIMEOUT_MS": "120000",
            "DOCKER_CONFIG": "/tmp/.docker",
        }
    )
    write_env(root / "worker.env", list(worker_map.items()))

    gateway_pairs = [
        ("GATEWAY_LISTEN_ADDR", "0.0.0.0:8090"),
        ("GATEWAY_PROXY_LISTEN_ADDR", "0.0.0.0:3128"),
        ("SANDBOX_JWT_SECRET", raw_map["SANDBOX_JWT_SECRET"]),
        ("INTERNAL_TOKEN", internal_token),
        ("REDIS_URL", raw_map["REDIS_URL"]),
        ("SANDBOX_TOOL_URL", "http://worker:8091"),
        ("SANDBOX_TOOL_TIMEOUT_MS", "30000"),
        ("LLM_BASE_URL", ""),
        ("LLM_API_KEY", ""),
        ("LLM_MODEL", ""),
        ("LLM_EMBEDDING_MODEL", ""),
        ("LLM_MAX_OUTPUT_TOKENS", "2048"),
        ("LLM_TIMEOUT_MS", "60000"),
        (
            "SANDBOX_NET_ALLOW",
            "api.openai.com,api.anthropic.com,api.deepseek.com,openrouter.ai",
        ),
        ("LLM_RPM_PER_CONTACT", "20"),
        ("LLM_DAILY_TOKENS_PER_CONTACT", "200000"),
        ("RUST_LOG", "info"),
    ]
    write_env(root / "gateway.env", gateway_pairs)

    workspaces = root / "workspaces"
    workspaces.mkdir(exist_ok=True)
    os.chown(workspaces, 10001, 10001)
    os.chmod(workspaces, 0o700)

    compose = f"""name: zakchat
x-common: &common
  restart: unless-stopped
  security_opt: [no-new-privileges:true]
  cap_drop: [ALL]
  logging: {{driver: local, options: {{max-size: 5m, max-file: '3'}}}}
  pids_limit: 128
  networks: [private]
services:
  db:
    <<: *common
    image: pgvector/pgvector:pg16
    user: '999:999'
    mem_limit: 448m
    env_file: pg.env
    volumes: ['./pg:/var/lib/postgresql/data']
    command: [postgres, -c, shared_buffers=64MB, -c, max_connections=35, -c, log_statement=none, -c, log_min_error_statement=panic, -c, log_parameter_max_length_on_error=0]
    healthcheck:
      test: [CMD, pg_isready, -h, 127.0.0.1, -U, postgres, -d, zakchat]
      interval: 5s
      timeout: 3s
      retries: 12
  redis:
    <<: *common
    image: redis:7-alpine
    user: '999:1000'
    mem_limit: 192m
    volumes: ['./redis:/data','./redis.conf:/etc/redis.conf:ro']
    command: [redis-server, /etc/redis.conf]
  minio:
    <<: *common
    image: minio/minio:RELEASE.2025-09-07T16-13-09Z
    user: '10001:10001'
    mem_limit: 448m
    env_file: minio.env
    command: [server, /data, --console-address, '127.0.0.1:9001']
    volumes: ['./objects:/data']
    ports: ['127.0.0.1:19000:9000']
    networks: [private,media]
  sandbox-gateway:
    <<: *common
    image: {args.server_image}
    working_dir: /app
    entrypoint: ["/bin/sh", "-c", "set -a; . /app/.env; set +a; exec /usr/local/bin/zakchat-gateway"]
    user: '10001:10001'
    mem_limit: 160m
    read_only: true
    volumes: ['./gateway.env:/app/.env:ro']
    networks: [private, sandbox, egress]
    depends_on:
      redis: {{condition: service_started}}
  worker:
    <<: *common
    image: {args.server_image}
    working_dir: /app
    user: '10001:10001'
    group_add: ['{args.docker_gid}']
    mem_limit: 320m
    read_only: true
    tmpfs: ['/tmp:rw,noexec,nosuid,size=64m']
    volumes:
      - './worker.env:/app/.env:ro'
      - '/var/run/docker.sock:/var/run/docker.sock'
      - './workspaces:{workspaces}'
    networks: [private, sandbox]
    depends_on:
      db: {{condition: service_healthy}}
      redis: {{condition: service_started}}
    healthcheck:
      test: ['CMD-SHELL', 'curl -fsS http://127.0.0.1:8091/internal/sandbox/healthz || exit 1']
      interval: 5s
      timeout: 3s
      retries: 20
  api:
    <<: *common
    image: {args.server_image}
    working_dir: /app
    user: '10001:10001'
    mem_limit: 384m
    read_only: true
    volumes:
      - './api.env:/app/.env:ro'
      - './workspaces:{workspaces}'
    ports: ['127.0.0.1:19080:8080']
    networks: [private, egress]
    depends_on:
      db: {{condition: service_healthy}}
      redis: {{condition: service_started}}
      minio: {{condition: service_started}}
      worker: {{condition: service_started}}
      sandbox-gateway: {{condition: service_started}}
networks:
  private: {{internal: true}}
  sandbox: {{internal: true}}
  egress: {{}}
  media: {{}}
"""
    compose_path = root / "compose.yaml"
    compose_path.write_text(compose)
    os.chmod(compose_path, 0o600)
    print("provisioned", root)


if __name__ == "__main__":
    main()
