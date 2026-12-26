# ZakChat Rust 服务端（P1）

Rust 全新实现（不依赖 rainchat-server），以 **PostgreSQL 为唯一真相源**，对齐
`docs/openapi.yaml`、`docs/data-model.md`、`docs/architecture.md`（方案 A：Rust REST/Postgres 负责业务与同步；
MobileIMSDK Java 网关仅作 S2C 唤醒 sidecar；保留 `RealtimeTransport` 抽象与 WebSocket 开发通道）。

- `src/main.rs` / `src/lib.rs`：bin + lib（集成测试直接复用 lib）
- `config`、`error`（统一 `ErrorEnvelope` + `request_id`）、`auth`（Argon2id、access JWT、refresh 轮换/重用检测、设备级 IM JWT）、`validation`、`cursor`
- `migrations/20261226000001_init.sql`：与 `docs/data-model.md` 对齐的 **26 张表 + 20 个 ENUM**（pgvector / pg_trgm）
- `models/`、`repos/`（`traits.rs` + `pg.rs` + `memory.rs`：生产用 PostgreSQL，测试用同构内存实现）
- `services/`：auth/user/friend/conversation/message/group/moment/media/virtual_contact/sync/reply/pi/sandbox（`pi.rs` = Pi agent CLI 适配器契约，`sandbox.rs` = 沙箱编排接口占位）
- `realtime/`：`RealtimeTransport`（`HubTransport` = WS 开发通道；`SidecarTransport` = MobileIMSDK `/internal/push` 桥）
- `workers/reply_worker.rs`：消费 `vc_triggers` → `ReplyEngine`（P1 为 `StubReplyEngine`，不产生假数据）
- `storage/`：S3 SigV4 预签名（MinIO / S3，PUT 直传 + GET 短时签名）
- `routes/`：OpenAPI 全部 85 个 operation 的路由 + `/healthz` `/readyz` `/metrics`

## P0 owner 决策落地（2026-12-26，仅服务端）

1. **实时方案 A 确认**：Android 使用 MobileIMSDK 官方 SDK，Java/Netty sidecar 仅作 S2C 唤醒；Rust REST + PostgreSQL
   + `sync_events` 游标为唯一真相源。服务端已保留 `RealtimeTransport` 抽象（`HubTransport` WS 开发通道 +
   `SidecarTransport` 调 sidecar `/internal/push`），业务写入只依赖 REST/Postgres，不依赖任何 IM SDK 语义。
2. **Pi 运行时 = 现成 agent CLI（Claude Code / OpenCode 等，P2 选型）**：P1 不内置/不启动任何 CLI，只固化
   `services/pi.rs` 的适配器契约（`PiRunRequest` → `PiRunEvent` NDJSON 事件流 → `PiRunResult`，`allow_tools=false`
   时 `tools` 必为空；`PlaceholderPiAdapter` 返回 `NotConfigured`，经 `PiReplyEngine` 映射为 `NoReply`，不产生假数据）
   与 `services/sandbox.rs` 的 `SandboxOrchestrator` 端口（`start/stop/restart/exec/remove`，P1 实现
   `UnimplementedSandboxOrchestrator` 统一返回 `503 sandbox_unavailable`）。P2 只需注入真实 `PiAdapter` 与
   `SandboxOrchestrator`，worker/触发器/策略/同步链路不变。
3. **G1 图片编辑（mochi 壳 + 自写画布）与 G2 Coil（仅图片加载基础设施）均为客户端决策**，服务端只需继续提供
   `POST /api/v1/media/uploads` 预签名上传、`complete` 与 DTO 内短时签名 URL，无额外改动。

## 快速开始

```sh
cd server
cp .env.example .env
# 1) 启动基础设施（见 ../infra/README.md）：postgres(pgvector) + redis + minio + 创建 bucket
# 2) 执行迁移（或启动时自动迁移，DATABASE_AUTO_MIGRATE=true）
cargo run -- --migrate
# 3) 运行
cargo run
curl -s http://localhost:8080/healthz   # {"status":"ok"}
curl -s http://localhost:8080/readyz    # {"db":"ok","status":"ok"}
```

## 迁移

- 迁移文件：`migrations/`，由 `sqlx::migrate!("./migrations")` 嵌入二进制。
- `cargo run -- --migrate`（或 `--migrate` 参数）仅执行迁移后退出；正常启动时按 `DATABASE_AUTO_MIGRATE` 自动执行。
- 空库重放已在 PostgreSQL 16 + pgvector 上验证（26 张业务表 + `_sqlx_migrations`；ENUM 20 个；`memories.source = manual/impersonation/ai`）。

## 测试与校验

```sh
cargo test                     # 单元 + 集成，全部走内存仓库，无需 Docker
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build
```

测试覆盖：路由与 `docs/openapi.yaml` 全部 85 个 operation 对照（未注册/方法缺失会失败）、统一错误信封与
`X-Request-Id`、认证/refresh 重用检测/设备管理、好友（含虚拟联系人自动通过 200、已删用户）、会话/消息
（幂等、`before_seq`/`after_seq` 分页、已读游标、撤回、附件校验、@提及、群解散/虚拟墓碑拦截）、同步
（bootstrap、增量事件、`cursor_expired`）、群（角色/禁言/转让/退群/解散）、朋友圈（可见性矩阵、点赞、评论/回复）、
媒体（预签名、完成、归属/删除）、虚拟联系人（owner-only `403 not_virtual_owner` 全矩阵、策略继承、代发、记忆
source/去重/按来源清空、蒸馏样本不足 422 与 apply、Runs/Events、沙箱占位 503）、`ReplyWorker`（stub 不造数据、
群内 mention_only/all、auto_reply off、失败重试 3 次）与 WS 开发通道端到端。

另：`scripts/smoke.py` 可在真实 compose（Postgres+MinIO）上跑注册→好友→虚拟联系人→会话消息→MinIO PUT/GET
→朋友圈→代发/记忆/蒸馏→同步→沙箱占位→墓碑的全链路冒烟：

```sh
API_BASE=http://localhost:8080 python3 scripts/smoke.py
```

## 环境变量

见 `.env.example`，关键项：

| 变量 | 说明 |
| --- | --- |
| `DATABASE_URL` / `DATABASE_AUTO_MIGRATE` / `DATABASE_MAX_CONNECTIONS` | PostgreSQL（需 pgvector + pg_trgm 扩展） |
| `JWT_SECRET`（≥32） / `ACCESS_TOKEN_TTL_SECS`（900） / `REFRESH_TOKEN_TTL_DAYS`（30） | access JWT（`typ=access`，带 `did`）；refresh 为 256-bit 随机串，DB 存 SHA-256，一次性轮换 + family 重用吊销 |
| `IM_JWT_SECRET`（≥32） / `IM_HOST` / `IM_TCP_PORT`（8901） / `IM_USE_TLS` | 设备级 IM 凭证：`im_user_id = u<uid32>d<sha256(device_id)[..12]>`，`typ=im` JWT 24h，供 MobileIMSDK sidecar 离线验签 |
| `IM_SIDECAR_URL` / `INTERNAL_TOKEN` | 可选：同时向 sidecar `POST /internal/push`（`X-Internal-Token`）推送 `RealtimeEnvelope` |
| `S3_ENDPOINT` / `S3_REGION` / `S3_BUCKET` / `S3_ACCESS_KEY_ID` / `S3_SECRET_ACCESS_KEY` / `S3_FORCE_PATH_STYLE` | MinIO/S3 预签名；`S3_ENDPOINT` 必须是客户端可达地址 |
| `S3_UPLOAD_PRESIGN_TTL_SECS`（600） / `ATTACHMENT_SIGNED_URL_TTL_SECONDS`（3600） | 上传 URL 10 分钟；DTO 内下载签名 URL 1 小时（可用 `GET /api/v1/media/{id}` 续签） |
| `REGISTER_GRANTS_ELITE`（默认 false） | 本地开发置 true，使新注册用户可创建虚拟联系人（规格要求 `is_elite`，否则 403 `elite_required`） |
| `REPLY_WORKER_ENABLED` / `REPLY_POLL_INTERVAL_MS` / `REPLY_BATCH_SIZE` / `REPLY_MAX_ATTEMPTS` / `REPLY_LOCK_TIMEOUT_SECS` | 虚拟联系人回复 worker |
| `MAX_UPLOAD_SIZE_BYTES` / `MESSAGE_RECALL_WINDOW_SECS`（120） / `GROUP_MAX_VIRTUAL_CONTACTS`（10） / `SANDBOX_*` | 限制与占位配置 |

## 数据模型（26 表，详见 `docs/data-model.md`）

`users`（含 `is_virtual`/`owner_id`/`is_elite`/`deleted_at` 墓碑）、`devices`、`sessions`、`friendships`、
`groups`、`group_members`、`conversations`、`conversation_members`、`messages`、`message_attachments`、
`attachments`、`moments`、`moments_media`、`moment_likes`、`moment_comments`、`virtual_contacts`、
`virtual_contact_policies`、`memories`、`persona_distillations`、`vc_runs`、`vc_triggers`、`vc_run_events`、
`vc_audit_logs`、`sandbox_sessions`、`sandbox_logs`、`sync_events`。

要点：
- 消息 `seq` 为会话内单调递增（`conversations.last_seq` 行锁分配），`(sender_id, client_msg_id)` 幂等。
- 同步 = `sync_events`（每受影响用户一行，事务内写入；`kind` 白名单；payload 按 data-model §3.6）。
  消息发送/撤回/群操作/朋友圈/虚拟联系人变更均写 `sync_events`；消息与 `message_attachments` 同事务。
- 撤回（`DELETE /messages/{id}`）：发送者 120s 内，或虚拟联系人创建者对其 `ai`/`impersonation` 消息不限时；置
  `deleted_at`、`content=NULL`、删除附件关联；DTO 返回 `deleted=true`。
- 虚拟联系人墓碑 = `users.deleted_at`；删除时取消 `vc_triggers`/`vc_runs`、移除活跃 `sandbox_sessions`；
  历史消息/会话/群成员保留；写操作 409 `virtual_contact_deleted`，owner 读接口保留（30 天只读导出窗口，清理任务 P2）。

## 错误与约定

- 统一结构：`{"error":{"code","message","details"?,"request_id"}}`；所有 4xx/5xx 带 `X-Request-Id` 响应头并回显客户端传入值。
- 错误码遵循 spec §11：`not_virtual_owner`（403，`details.contact_id`）、`elite_required`、`virtual_login_forbidden`、
  `invalid_credentials`、`refresh_token_invalid`/`refresh_token_reused`、`friend_required`、`not_in_conversation`、
  `not_group_member`、`group_dissolved`、`muted`、`virtual_contact_deleted`、`owner_must_transfer`、`group_full`、
  `cursor_expired`、`payload_too_large`/`too_many_attachments`、`validation_error`（`details.field` / `details.reason`）、
  `sandbox_unavailable`、`internal_error` 等。
- 请求体解析失败返回 400 `bad_request`；业务校验失败返回 422 `validation_error`。

## 实时通道与 MobileIMSDK 接入点（方案 A）

```
REST 写事务 ──► sync_events（权威增量流，GET /api/v1/sync/events?cursor=）
     └───────► RealtimeTransport.publish(recipients, RealtimeEnvelope)   // 提交后即时唤醒，best-effort
                     ├─ HubTransport: 进程内 WS 开发通道（/api/v1/realtime/ws?token=）
                     └─ SidecarTransport: POST {IM_SIDECAR_URL}/internal/push  (X-Internal-Token)
                            body: { "targets": [userId...], "envelope": RealtimeEnvelope }
```

- `RealtimeEnvelope`：`{"v":1,"event_id":"<uuid>","type":"message.new|message.deleted|...","ts":"...","data":{...}}`；
  `data` 与对应 `sync_events.payload` 一致（如 `message.new` 为 `{"message": Message}`）。
- WS 开发通道（非 OpenAPI 契约，仅开发/测试）：`GET /api/v1/realtime/ws?token=<access_token>`（或 `Authorization` 头）；
  连接后先收到 `{"type":"connected","user_id":"..."}`；客户端可发 `{"type":"ping"}` 得 `{"type":"pong"}`；只推送
  `recipients` 包含当前用户的事件，重连后用 sync 游标补齐。
- MobileIMSDK Java sidecar（P2 交付，本仓库提供接入点）：
  1. `POST /auth/register|login|refresh|im-token` 返回 `im` 凭证（设备级 `im_user_id` + `typ=im` JWT，`IM_JWT_SECRET` 共享密钥）；
     sidecar 的 `onUserLoginVerify` 离线验签即可，无需回调 Rust。
  2. 配置 `IM_SIDECAR_URL` + `INTERNAL_TOKEN` 后，Rust 将信封 `POST /internal/push`；sidecar 以 `targets` 映射活跃设备的
     `im_user_id`，调用 `LocalSendHelper.sendData(..., typeu=1001)` 推送；`/internal/kick` 由设备移除/密码变更触发（P2）。
  3. sidecar 未送达不影响正确性：客户端始终以 `/sync/events` 为准；P2 在 Rust 增加 Redis Stream 重试队列
     （`zakchat:realtime:retry`）与离线 push outbox。Redis 已由 compose 提供，P1 服务端不再连接 Redis。
  4. 回退方案 B：替换 `RealtimeTransport` 为内置 WS + Redis pub/sub 即可，sync/业务模型不变。

## 虚拟联系人（控制面仅创建者）

- 创建：`is_elite` 校验（非 Elite 403 `elite_required`）；写 `users(is_virtual)`、`virtual_contacts`、默认策略、
  owner↔虚拟联系人 accepted 好友、`vc_audit_logs`、`sync_events`。`rain_id` 形如 `vc_<12hex>`。
- 权限：编辑/删除/策略/代发/记忆/蒸馏/Runs/沙箱/日志对非创建者一律 **403 `not_virtual_owner`**
  （`details.contact_id`）；公开资料/搜索/加好友/聊天对所有真人开放。代发要求创建者是目标会话活跃成员。
- 策略：`virtual_contact_policies(scope='default'|'friend')`；按字段继承：friend override 非 NULL > default > 代码默认
  `auto_reply=true, allow_tools=true`（9 种组合单测覆盖）。`auto_reply=false` 时消息照常落库，触发记为
  `vc_triggers(status='skipped', skip_reason='auto_reply_off')`。
- 代发：`sender_id=虚拟联系人, source='impersonation', actor_id=创建者, meta.impersonated_by`，幂等键
  `(sender_id, client_msg_id)`，不触发 AI。
- 记忆：`memories` 按 `contact_id` 全局一份（无 group 分区）；`source = manual|impersonation|ai`；
  `content_hash=sha256(lower(trim(content)))` 去重（409）；支持 `source`/`q` 筛选、单条删除、清空（可带 `source`）。
- 人格蒸馏（P1 确定性抽取式）：只读 `sender_id=contact, source='impersonation', actor_id=owner, content_type='text',
  deleted_at IS NULL`；样本 < 3 → 422 `validation_error`（`details.reason="insufficient_impersonation_samples"`）；
  结果写 `persona_distillations`（同步完成 `succeeded`，接口返回 202），`apply` 写 `distilled_persona` + 审计 + sync。
  P2 用沙箱 LLM 替换 `PersonaDistiller`。
- 回复触发（消息落库后）：仅 `source='user'`；直接会话恒候选；群聊 `group_reply_mode='all'` 或被 @ 触发（否则
  `skipped/not_mentioned`）；`auto_reply=false` → `skipped/auto_reply_off`；否则 `queued`。
  `ReplyWorker` 领取 `vc_triggers` → 组装 `ReplyContext`（persona + distilled_persona + 记忆 12 条 + 最近 50 条 +
  `allow_tools` 策略过滤后的工具；`allow_tools=false` 工具列表为空）→ `ReplyEngine`：
  - P1 `StubReplyEngine` 返回 `NoReply` → trigger `skipped`，**不写任何假回复/假 Run**；
  - 真实引擎返回 `Reply` → 创建 `vc_runs` + `vc_run_events`，写回 `source='ai', sender_id=contact,
    client_msg_id=run_id` 消息 + sync + 实时唤醒，Run/Trigger `succeeded`；异常按 `attempt` 重试至 `REPLY_MAX_ATTEMPTS` 后 `failed`，绝不写半截回复。
  P2：Redis Stream 入队/防抖合并/全局串行锁/沙箱 Pi runtime（现成 agent CLI 经 `PiAdapter`/`PiReplyEngine` 接入）/
  SSE 流式事件/记忆抽取任务。
- 沙箱：`sandbox_sessions`/`sandbox_logs` 表与 `GET /sandbox`、`GET /sandbox/logs` 查询已实现；`start/stop/restart/exec`
  通过 `SandboxOrchestrator` 端口调用，P1 注入 `UnimplementedSandboxOrchestrator` 统一返回 503 `sandbox_unavailable`
  占位（P2 实现 Docker/Pi orchestrator，Pi runtime 使用现成 agent CLI）；日志/会话记录可通过仓储层或 P2 worker 写入。

## 与 `docs/openapi.yaml` 的已知差异 / P1 简化（P2 待办）

1. 额外保留开发端点 `GET /api/v1/realtime/ws`（OpenAPI 之外的 WS 开发通道，scheme A 回退/本地调试用）。
2. 沙箱 `start/stop/restart/exec` 为 503 `sandbox_unavailable` 占位；其余 81 个 operation 均有实际实现。
3. 人格蒸馏为同步确定性抽取（返回 202、状态直接 `succeeded`），尚未异步 worker + LLM；`mode=apply` 立即应用。
4. 虚拟联系人永不产生假回复：默认 `StubReplyEngine` 使触发 `skipped`；接入真实 Engine 后按上节写回。
5. 实时唤醒在提交后即时 best-effort 发布（不落 outbox 重试表）；`sync_events` 为事务内权威流，P2 增加
   Redis Stream 重试与离线 push；`sync_events` 保留窗口清理任务未实现（`cursor_expired` 目前对 `cursor=0` 与早于最小 id-1 生效）。
6. 媒体 `complete` 不向 S3 HEAD 校验对象大小/MIME（P1 信任客户端上报；P2 校验）；`GET /media/{id}` 仅上传者可读
   （消息/动态 DTO 内已带签名 URL）。
7. 未实现限流（429）、账号注销 API（契约无此接口）、群禁言自动解除任务、`/users/search` 的 pg_trgm 已建索引但查询用 ILIKE。
8. `REGISTER_GRANTS_ELITE=true` 仅用于本地开发；生产 Elite 开通/订阅流程待产品定义。
9. 契约中 `POST /friends/requests` 反向 pending 返回 409 `already_friends`（按 spec §4.1）；自动通过虚拟联系人返回 200。
10. 错误码 `not_implemented`（roadmap 提及）未列入 OpenAPI ErrorCode；沙箱占位统一使用契约内的 503 `sandbox_unavailable`。
