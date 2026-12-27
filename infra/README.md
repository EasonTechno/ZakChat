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
# 沙箱基础镜像（默认不装具体 agent CLI；按需注入，如 Claude Code）
docker build \
  --build-arg APT_MIRROR=mirrors.aliyun.com \
  --build-arg AGENT_CLI_INSTALL="npm install -g @anthropic-ai/claude-code" \
  -t zakchat/sandbox-pi:dev sandbox
# 若使用受限网络，可省略 --build-arg AGENT_CLI_INSTALL，通过 PI_CLI_COMMAND 指向 pi_ndjson 契约 CLI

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
