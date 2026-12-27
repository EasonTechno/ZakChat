# ZakChat 基础设施（P2）

本目录提供本地开发/冒烟与部署模板的 Docker Compose 编排（对齐 `docs/architecture.md` §7 服务清单）：

| 服务 | 镜像 / 构建 | 端口（宿主→容器） | 网络 | 说明 |
| --- | --- | --- | --- | --- |
| `postgres` | `pgvector/pgvector:pg16` | `127.0.0.1:${POSTGRES_PORT:-5432}->5432` | internal, edge | PostgreSQL 16 + `vector` + `pg_trgm`；Schema 由 `server/migrations` 管理 |
| `redis` | `redis:7-alpine` | `127.0.0.1:${REDIS_PORT:-6379}->6379` | internal, edge | P2 VC Streams（`zakchat:vc:trigger/distill`）、联系人锁、网关配额、sidecar 重试预留 |
| `minio` | `minio/minio:latest` | `127.0.0.1:${MINIO_PORT:-9000}->9000`、`9001->9001` | internal, edge | S3 兼容对象存储（本地开发绑定 127.0.0.1） |
| `minio-init` | `minio/mc:latest` | — | internal | 一次性任务：创建私有桶 `${S3_BUCKET:-zakchat-media}` |
| `sandbox-gateway` | 构建 `../server`（bin `zakchat-gateway`） | `127.0.0.1:${SANDBOX_GATEWAY_HTTP_PORT:-18090}->8090`、`13128->3128` | internal, sandbox, egress | 宿主 LLM/出网网关：验 `SANDBOX_TOKEN`、tool 策略、模型 key 注入、白名单代理、SSRF 防护、审计（唯一持 `LLM_API_KEY` 的服务） |
| `mobileimsdk-gateway` | 构建 `./mobileimsdk-gateway`（MobileIMSDKServer_Open v6.4） | `${IM_GATEWAY_TCP_PORT:-8901}->8901`（`8099` 仅内网） | edge, internal | S2C 唤醒 sidecar：`onUserLoginVerify` 离线验签 `typ=im` JWT、`/internal/push`、`/internal/kick`、`/internal/healthz`（profiles: `im`, `app`） |
| `migrate` | 构建 `../server`，`command: --migrate` | — | internal | 一次性 schema 迁移（profiles: `app`） |
| `server` | 构建 `../server`（`APP_ROLE=api`） | `${APP_PORT:-8080}->8080` | internal, edge | REST API；**不挂 docker.sock**，沙箱变更经内部 HTTP 转发 worker（`SANDBOX_WORKER_URL=http://worker:8091`）；`REPLY/DISTILL worker` 关闭 |
| `worker` | 构建 `../server`（`APP_ROLE=worker`） | `8091`（仅 internal） | internal, sandbox | 回复/蒸馏 worker + `DockerSandboxOrchestrator`；唯一挂载 `/var/run/docker.sock` 的服务；`WORKER_INTERNAL_ADDR=0.0.0.0:8091` + `X-Internal-Token`；profiles: `app`, `sandbox` |

网络（project `zakchat` 前缀，对齐架构 §7.1）：

| 网络 | 实际名 | 属性 | 成员 |
| --- | --- | --- | --- |
| `edge` | `zakchat_edge` | bridge | minio、sandbox-gateway、server、mobileimsdk-gateway、postgres/redis（仅本地开发发布 127.0.0.1 宿主端口；Docker/OrbStack 无法对 internal-only 网络发布端口） |
| `internal` | `zakchat_internal` | `internal: true` | api/worker/sandbox-gateway/mobileimsdk-gateway/postgres/redis/minio/migrate |
| `sandbox` | `zakchat_sandbox` | `internal: true` | sandbox-gateway、worker、动态创建的 `zakchat-vc-*` 沙箱容器（无外网路由，仅可达 `sandbox-gateway`） |
| `egress` | `zakchat_egress` | bridge | 仅 sandbox-gateway（出网代理能力） |

默认账号均为本地开发占位值：PostgreSQL `zakchat/zakchat`（库 `zakchat`），MinIO `minioadmin/minioadmin`；
所有密钥通过 `infra/.env`（参考 `infra/.env.example`，不入库）注入。

## 1. 启动基础设施

```sh
cd infra
cp .env.example .env        # 按需修改端口/密钥/LLM 配置
docker compose up -d        # postgres + redis + minio + minio-init + sandbox-gateway
docker compose ps           # 等 postgres/redis/minio/sandbox-gateway healthy，minio-init exited (0)
```

- MinIO 控制台：<http://localhost:9001>；bucket `zakchat-media` 自动创建。
- 若 Docker Hub 拉取失败，可先从镜像代理拉取再 `docker tag`（示例）：
  `docker pull docker.m.daocloud.io/pgvector/pgvector:pg16 && docker tag docker.m.daocloud.io/pgvector/pgvector:pg16 pgvector/pgvector:pg16`
  （`redis:7-alpine`、`minio/minio:latest`、`minio/mc:latest` 同理；若 `minio`/`minio-init` 无法拉取，可先用本地可用的 S3 兼容镜像替代并手工建桶）。
- 所有宿主端口可用环境变量覆盖（写入 `infra/.env` 或命令前）：`POSTGRES_PORT`、`REDIS_PORT`、`MINIO_PORT`、`MINIO_CONSOLE_PORT`、`APP_PORT`、`IM_GATEWAY_TCP_PORT`、`SANDBOX_GATEWAY_HTTP_PORT`、`SANDBOX_GATEWAY_PROXY_PORT`。

## 2. 构建/启动完整应用（profile `app` + 沙箱镜像）

```sh
# 沙箱基础镜像（内置第一方 pi-cli：pi_ndjson 契约 agent 循环，经 GATEWAY_URL 调模型 + 宿主工具端点）
docker build --build-arg APT_MIRROR=mirrors.aliyun.com -t zakchat/sandbox-pi:dev sandbox
# 如需第三方 agent CLI（如 Claude Code）可追加 --build-arg AGENT_CLI_INSTALL="npm install -g @anthropic-ai/claude-code"
# 并为 worker 设置 PI_CLI_FORMAT=claude_stream_json PI_CLI_COMMAND=claude
# 使用 SANDBOX_RUNNER=docker 时，持久工作区宿主目录必须与 worker 内路径一致且属主为 worker UID(10001)：
sudo mkdir -p /tmp/zakchat-workspaces && sudo chown 10001:10001 /tmp/zakchat-workspaces

# 启动全部服务（migrate → server(api) + worker + sandbox-gateway + mobileimsdk-gateway）
docker compose --env-file .env --profile app up -d --build
docker compose --env-file .env ps
docker compose --env-file .env logs -f worker server sandbox-gateway
```

- `.env` 中 `SANDBOX_RUNNER=docker` 时 `worker` 调宿主 Docker 创建每联系人容器；默认 `stub` 不启动 AI 运行时（触发 `skipped`，不写假回复）。
  `SANDBOX_RUNNER=local` 可在 worker 内跑宿主机 CLI（开发用）。
- `mobileimsdk-gateway` 仅在需要实时唤醒时启用：`docker compose --profile im up -d --build mobileimsdk-gateway`；
  `server` 默认 `IM_SIDECAR_URL=http://mobileimsdk-gateway:8099`（未启动时发布仅 warning，`sync_events` 不受影响）。
- `sandbox-gateway` 的密钥仅存于该容器环境：`LLM_API_KEY`、`LLM_BASE_URL`、`LLM_MODEL`、`LLM_EMBEDDING_MODEL`、
  `SANDBOX_NET_ALLOW`、`SANDBOX_JWT_SECRET`、`INTERNAL_TOKEN`、`LLM_RPM_PER_CONTACT`、`LLM_DAILY_TOKENS_PER_CONTACT`；
  `server`/`worker`/沙箱容器均不持有 `LLM_API_KEY`。
- **已知构建限制**：`mobileimsdk-gateway` 的 `Dockerfile` 在构建期从固定 commit（v6.4 `00d9eff4…`）下载官方
  `MobileIMSDKServer.jar` 与 Netty/Gson/Log4j 依赖 jar；需要 GitHub 可达。`server` 镜像从 `rust:1-bookworm` 构建，需 Docker Hub 可达。

## 3. 原生运行服务端（本地开发，不构建 server 镜像）

```sh
cd ../server
cp .env.example .env
# 按需改 DATABASE_URL / REDIS_URL / S3_ENDPOINT / SANDBOX_*
cargo run -- --migrate      # 仅执行迁移后退出（或 DATABASE_AUTO_MIGRATE=true 自动）
cargo run                   # 默认 stub；真实 Docker：SANDBOX_RUNNER=docker SANDBOX_IMAGE=zakchat/sandbox-pi:dev
```

验证：

```sh
curl -s http://localhost:8080/healthz   # {"status":"ok"}
curl -s http://localhost:8080/readyz    # {"db":"ok","status":"ok"}
curl -s http://localhost:18090/internal/sandbox/v1/healthz   # {"service":"sandbox-gateway","status":"ok"}
```

Schema 验证：

```sh
docker compose exec postgres psql -U zakchat -d zakchat -Atc \
  "select count(*) from information_schema.tables where table_schema='public';"
# 30（29 张业务表 + _sqlx_migrations）
docker compose exec postgres psql -U zakchat -d zakchat -c \
  "select version, description from _sqlx_migrations order by version;"
# 20261226000001 init / 02 p2 runtime / 03 email auth / 04 email codes / 05 zak_id + vc auto accept / 06 20261227000001 ai byok + persona
```

## 4. 端到端冒烟与安全校验

```sh
cd ../server
API_BASE=http://localhost:8080 python3 scripts/smoke.py
```

`smoke.py` 覆盖注册/登录、好友与虚拟联系人自动通过、会话消息/幂等/分页/已读/撤回、MinIO 预签名 PUT/GET、
朋友圈、代发/记忆、**异步人格蒸馏（pending→worker→succeeded→apply）**、owner-only 403、同步 bootstrap/events/
`cursor_expired`、**真实沙箱（`SANDBOX_RUNNER=docker` 时）start→exec（非 root/只读根/可写 /workspace）→日志→restart→stop→删除移除容器与卷**（stub 模式则断言 503 `sandbox_unavailable`）、群解散、虚拟联系人墓碑、refresh 重用检测。

沙箱密钥泄露检查（容器 env、`/proc/1/environ`、`/proc/*/cmdline`、`/workspace`、`docker logs`）：

```sh
LLM_API_KEY=... DATABASE_URL=... JWT_SECRET=... IM_JWT_SECRET=... INTERNAL_TOKEN=... SANDBOX_JWT_SECRET=... \
  ./scripts/check-sandbox-secrets.sh zakchat-vc-<contact_id>
# OK: scanned container(s), checked N secret value(s), 0 leaks
```

手工确认隔离（实测样例）：

```sh
docker inspect zakchat-vc-<id> --format '{{.Config.User}} {{.HostConfig.ReadonlyRootfs}} {{json .HostConfig.CapDrop}} {{json .HostConfig.SecurityOpt}} {{.HostConfig.NetworkMode}}'
docker exec zakchat-vc-<id> sh -c 'id; touch /etc/x; curl -sS --max-time 3 http://example.com'
# uid=10001; Read-only file system; curl: Could not resolve host / 无默认路由
```

## 5. MobileIMSDK sidecar 独立构建/运行

见 [`mobileimsdk-gateway/README.md`](mobileimsdk-gateway/README.md)：

```sh
docker build -t zakchat/mobileimsdk-gateway:dev mobileimsdk-gateway
docker run --rm -p 8901:8901 -p 127.0.0.1:8099:8099 \
  -e IM_JWT_SECRET=... -e IM_INTERNAL_TOKEN=... zakchat/mobileimsdk-gateway:dev
curl -s http://127.0.0.1:8099/internal/healthz
```

Rust 侧启用：`IM_SIDECAR_URL=http://localhost:8099` + `INTERNAL_TOKEN=...`（`SIDECAR_RETRY_ATTEMPTS`/`SIDECAR_RETRY_BASE_MS` 控制重试）。

## 6. 清理

```sh
docker compose --profile app --profile im down       # 保留数据卷
docker compose --profile app --profile im down -v    # 同时删除 postgres/redis/minio 数据卷
# 清理残留沙箱容器/卷（删除虚拟联系人应已自动移除）：
docker ps -a --filter name=zakchat-vc -q | xargs -r docker rm -f
docker volume ls --filter name=vc-workspace -q | xargs -r docker volume rm
```

## 7. 生产部署（82.156.99.214，worker + sandbox-gateway + 持久工作区）

生产位于 `/opt/zakchat`（root 所有；Nginx 443 反代到 `127.0.0.1:19080`；DB/Redis/MinIO 数据与证书保持不动）。
服务拓扑：`api`（`APP_ROLE=api`，不挂 docker.sock，经 `SANDBOX_WORKER_URL=http://worker:8091` 代理沙箱操作）、
`worker`（`APP_ROLE=worker`，唯一挂 `/var/run/docker.sock`，运行 Reply/Distill worker + `DockerSandboxOrchestrator` +
`docker exec` agent CLI）、`sandbox-gateway`（持有 `SANDBOX_JWT_SECRET`/`INTERNAL_TOKEN`，按 run 注册创建者 BYOK key 并转发 LLM，
转发 `workspace_*` 到 worker）、`db/redis/minio`。新增内部网络 `zakchat_sandbox`（`internal: true`），沙箱容器仅接入该网络。

### 7.1 构建与传输镜像

```sh
# 本地 linux/amd64 构建（受限网络用镜像站 base image + APT 镜像参数）
docker buildx build --platform linux/amd64 --load \
  --build-arg DOCKER_CLI_IMAGE=docker.m.daocloud.io/library/docker:27-cli \
  --build-arg RUST_IMAGE=docker.m.daocloud.io/library/rust:1-bookworm \
  --build-arg RUNTIME_IMAGE=docker.m.daocloud.io/library/debian:bookworm-slim \
  --build-arg APT_MIRROR=mirrors.aliyun.com \
  --build-arg CARGO_MIRROR=https://rsproxy.cn/index \
  -t zakchat-local:0.1.4-hands server
docker buildx build --platform linux/amd64 --load \
  --build-arg BASE_IMAGE=docker.m.daocloud.io/library/debian:bookworm-slim \
  --build-arg APT_MIRROR=mirrors.aliyun.com \
  -t zakchat/sandbox-pi:0.1.4-hands infra/sandbox
docker save zakchat-local:0.1.4-hands | gzip > /tmp/zakchat-local-0.1.4-hands.tar.gz
docker save zakchat/sandbox-pi:0.1.4-hands | gzip > /tmp/zakchat-sandbox-pi-0.1.4-hands.tar.gz
scp -i ~/.ssh/usaco-cert /tmp/zakchat-*-0.1.4-hands.tar.gz ubuntu@82.156.99.214:/tmp/
ssh -i ~/.ssh/usaco-cert ubuntu@82.156.99.214 'docker load -i /tmp/zakchat-local-0.1.4-hands.tar.gz && docker load -i /tmp/zakchat-sandbox-pi-0.1.4-hands.tar.gz'
```

### 7.2 备份（改动前，可回滚）

```sh
TS=$(date -u +%Y%m%dT%H%M%SZ); D=/opt/zakchat/backup/pre-hands-$TS
sudo install -d -m 700 -o root -g root "$D"
sudo cp -a /opt/zakchat/compose.yaml /opt/zakchat/app.env /opt/zakchat/deploy.py /opt/zakchat/migrate.env "$D/"
sudo sh -c "cd /opt/zakchat && docker compose exec -T db pg_dump -U postgres zakchat | gzip > $D/zakchat-db.sql.gz"
sudo sh -c "docker save zakchat-local:0.1.3 | gzip > $D/zakchat-local-0.1.3.tar.gz"
```

### 7.3 切换 compose / env

```sh
# 复制 infra/scripts/provision-prod-hands.py 到服务器后以 root 执行：
sudo python3 /tmp/provision-prod-hands.py --dir /opt/zakchat \
  --server-image zakchat-local:0.1.4-hands \
  --sandbox-image zakchat/sandbox-pi:0.1.4-hands \
  --docker-gid "$(stat -c %g /var/run/docker.sock)"
sudo sh -c 'cd /opt/zakchat && docker compose config --quiet && docker compose up -d --pull never --remove-orphans'
sudo sh -c 'cd /opt/zakchat && docker compose ps && docker compose logs --tail=50 api worker sandbox-gateway'
curl -s http://127.0.0.1:19080/healthz && curl -s http://127.0.0.1:19080/readyz
```

脚本保留 `app.env` 中全部既有密钥/DB/S3/邮件/AI 配置，生成 `api.env`/`worker.env`/`gateway.env`（uid 10001 mode 400）、
`/opt/zakchat/workspaces`（uid 10001 mode 700）与新 `compose.yaml`，并复用/生成 `INTERNAL_TOKEN`。
`worker.env` 设置 `REPLY_ENGINE=pi`、`PI_CLI_COMMAND=pi-cli`、`SANDBOX_RUNNER=docker`；`gateway.env` 的
`LLM_*` 留空（模型 key 由每次 Run 从创建者 BYOK 配置经 worker→gateway 内部通道 `/internal/sandbox/v1/run-key`
按 run_id 短时注册，TTL 900s，不进入沙箱/日志/事件）。

### 7.4 生产冒烟与安全基线

```sh
# 1) 准备测试用户（MAIL_ENABLED=true 时预置 email_codes 行）并执行 prepare 阶段
CODE_HASH=$(printf '123456' | sha256sum | cut -d' ' -f1)
sudo sh -c "cd /opt/zakchat && docker compose exec -T db psql -U postgres -d zakchat -c \"INSERT INTO email_codes(email,purpose,code_hash,expires_at) VALUES ('hands-smoke-owner-$SMOKE_SUFFIX@gmail.com','register','$CODE_HASH', now()+interval '20 minutes'),('hands-smoke-other-$SMOKE_SUFFIX@gmail.com','register','$CODE_HASH', now()+interval '20 minutes');\""
PHASE=prepare API_BASE=http://127.0.0.1:19080 STATE_FILE=/tmp/zakchat-hands-smoke.json \
  python3 smoke_hands_prod.py
# 2) 容器安全基线（容器 ID = zakchat-vc-<vc_id>）
sudo docker inspect zakchat-vc-<vc_id> --format '{{.Config.User}} {{.HostConfig.ReadonlyRootfs}} {{json .HostConfig.CapDrop}} {{json .HostConfig.SecurityOpt}} {{.HostConfig.Memory}} {{.HostConfig.NanoCpus}} {{.HostConfig.PidsLimit}} {{.HostConfig.NetworkMode}}'
sudo docker exec zakchat-vc-<vc_id> sh -c 'id; touch /etc/x; curl -sS --max-time 3 http://example.com'
# 3) 临时 smoke CLI（不依赖付费模型）：备份 worker.env，换入 PI_CLI_COMMAND=/opt/pi/smoke-agent-cli 并重建 worker
sudo cp /opt/zakchat/worker.env /opt/zakchat/worker.env.real
sudo sed 's|^PI_CLI_COMMAND=.*|PI_CLI_COMMAND=/opt/pi/smoke-agent-cli|' /opt/zakchat/worker.env.real | sudo tee /opt/zakchat/worker.env >/dev/null
sudo chown 10001:10001 /opt/zakchat/worker.env && sudo chmod 400 /opt/zakchat/worker.env
sudo sh -c 'cd /opt/zakchat && docker compose up -d --force-recreate worker && until docker compose exec -T worker curl -fsS http://127.0.0.1:8091/internal/sandbox/healthz >/dev/null; do sleep 1; done'
PHASE=smoke API_BASE=http://127.0.0.1:19080 STATE_FILE=/tmp/zakchat-hands-smoke.json \
  python3 smoke_hands_prod.py
# 4) 恢复正式 worker（pi-cli）并验证健康
sudo mv /opt/zakchat/worker.env.real /opt/zakchat/worker.env
sudo sh -c 'cd /opt/zakchat && docker compose up -d --force-recreate worker && until docker compose exec -T worker curl -fsS http://127.0.0.1:8091/internal/sandbox/healthz >/dev/null; do sleep 1; done'
# 5) 清理测试数据：DELETE /virtual-contacts 已由脚本执行；再用 psql 清理测试用户及其关联行（见交付报告 SQL）
```

密钥泄露扫描（在服务器上用进程环境传入真实值，不落盘）：

```sh
sudo sh -c 'set -a; . /opt/zakchat/api.env; set +a; sh /opt/zakchat-check-secrets.sh zakchat-vc-<vc_id>'
```

### 7.5 回滚

```sh
D=/opt/zakchat/backup/pre-hands-<TS>
sudo cp -a "$D/compose.yaml" /opt/zakchat/compose.yaml
sudo cp -a "$D/app.env" /opt/zakchat/app.env
sudo sh -c 'cd /opt/zakchat && docker compose up -d --remove-orphans --pull never'
# 如旧镜像不在本地：sudo docker load -i "$D/zakchat-local-0.1.3.tar.gz"
# 数据库如需恢复：先停 api，再用 gunzip -c "$D/zakchat-db.sql.gz" | docker compose exec -T db psql -U postgres -d zakchat 恢复
```

回滚后旧的 `api`（`APP_ROLE=all`、`SANDBOX_RUNNER=stub`、BYOK 回复）恢复；`worker`/`sandbox-gateway` 被 `--remove-orphans` 移除，
`/opt/zakchat/workspaces` 与新增 env 文件保留可手动删除。DB 迁移 `20261227000001` 已由 0.1.3 应用，0.1.3 镜像兼容。
