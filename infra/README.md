# ZakChat 基础设施（P1）

本目录提供本地开发/冒烟用的 Docker Compose 编排（对齐 `docs/architecture.md` §7 的服务清单子集）：

| 服务 | 镜像 | 默认端口 | 说明 |
| --- | --- | --- | --- |
| `postgres` | `pgvector/pgvector:pg16` | `5432` | PostgreSQL 16 + `vector`（pgvector）+ `pg_trgm`；schema 由服务端 sqlx migrations 管理 |
| `redis` | `redis:7-alpine` | `6379` | 预留给 P2 执行链/重试 Stream；P1 服务端不连接 Redis |
| `minio` | `minio/minio:latest` | `9000`（API）/ `9001`（控制台） | S3 兼容对象存储 |
| `minio-init` | `minio/mc:latest` | — | 一次性任务：创建 bucket `${S3_BUCKET:-zakchat-media}` |
| `server` | 本地 `../server/Dockerfile` 构建 | `8080` | 应用模板，位于 `app` profile，默认不随基础设施启动 |

默认账号均为本地开发占位值：PostgreSQL `zakchat/zakchat`（库 `zakchat`），MinIO `minioadmin/minioadmin`。

## 1. 启动基础设施

```sh
cd infra
docker compose up -d        # postgres + redis + minio + minio-init
docker compose ps           # 等 postgres/redis/minio healthy，minio-init exited (0)
```

MinIO 控制台：<http://localhost:9001>（`minioadmin` / `minioadmin`），bucket `zakchat-media` 会自动创建。

> 若 Docker Hub 拉取失败，可先从镜像代理拉取再打 tag（示例）：
> `docker pull docker.m.daocloud.io/pgvector/pgvector:pg16 && docker tag docker.m.daocloud.io/pgvector/pgvector:pg16 pgvector/pgvector:pg16`
> （`redis:7-alpine`、`minio/minio:latest`、`minio/mc:latest` 同理）。

### 端口冲突时覆盖

所有宿主端口都支持环境变量（可写在 `infra/.env`，或直接放在命令前）：

```sh
POSTGRES_PORT=15432 REDIS_PORT=16379 MINIO_PORT=19000 MINIO_CONSOLE_PORT=19001 \
  docker compose up -d
```

## 2. 运行数据库迁移

方式 A（原生运行服务端，推荐开发时使用）：

```sh
cd ../server
cp .env.example .env
# 如覆盖了端口，相应修改 DATABASE_URL / S3_ENDPOINT
cargo run -- --migrate      # 仅执行迁移后退出
```

方式 B（服务启动时自动迁移）：`DATABASE_AUTO_MIGRATE=true`（默认）时，`cargo run` 会先跑 `sqlx::migrate!("./migrations")`。

方式 C（容器内）：

```sh
docker compose --profile app run --rm server --migrate
```

验证 schema：

```sh
docker compose exec postgres psql -U zakchat -d zakchat -Atc \
  "select count(*) from information_schema.tables where table_schema='public';"
# 27（26 张业务表 + _sqlx_migrations）
docker compose exec postgres psql -U zakchat -d zakchat -c '\dt'
```

## 3. 运行服务端

### 原生运行

```sh
cd ../server
cargo run
curl -s http://localhost:8080/healthz   # {"status":"ok"}
curl -s http://localhost:8080/readyz    # {"db":"ok","status":"ok"}
curl -s http://localhost:8080/metrics
```

### 通过 Compose（server 模板）

```sh
cd infra
docker compose --profile app up -d --build
docker compose logs -f server
```

注意：`S3_ENDPOINT` 同时用于生成给客户端的预签名 URL，默认 `http://localhost:9000`（模拟器可用 `10.0.2.2:9000`，真机需改为宿主机局域网 IP）。
`REGISTER_GRANTS_ELITE=true` 仅在 dev compose 中开启，用于本地创建虚拟联系人；生产保持 false。
MobileIMSDK sidecar 与 sandbox-gateway 不在 P1 compose 中（`docs/architecture.md` §7 的 P2 服务）。

## 4. 端到端冒烟

服务端已启动后，执行：

```sh
cd ../server
API_BASE=http://localhost:8080 python3 scripts/smoke.py
```

脚本覆盖：注册/登录、好友申请与接受、创建虚拟联系人 + 自动通过好友、直接会话、发送/幂等/分页/已读/撤回、
MinIO 预签名 PUT/GET 真实上传下载、朋友圈发布/点赞/评论、群创建与拉群、代发（impersonation）、记忆、人格蒸馏
（样本不足 422 → 3 条样本成功并 apply）、owner-only 403 `not_virtual_owner`、同步 bootstrap/events/cursor_expired、
沙箱占位 503、refresh 重用检测、群解散与虚拟联系人墓碑；全部通过输出 `ALL PG+MINIO SMOKE CHECKS PASSED`。

## 5. 清理

```sh
docker compose --profile app down       # 保留数据卷
docker compose --profile app down -v    # 同时删除 postgres/redis/minio 数据卷
```
