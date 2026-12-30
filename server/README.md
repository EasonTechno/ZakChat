# ZakChat Rust 服务端（P2）

Rust 全新实现（独立品牌，不依赖任何旧服务），以 **PostgreSQL 为唯一真相源**，对齐
`docs/openapi.yaml`、`docs/data-model.md`、`docs/architecture.md`（方案 A：Rust REST/Postgres 负责业务与同步；
MobileIMSDK Java sidecar 仅作 S2C 唤醒；保留 `RealtimeTransport` 抽象与 WebSocket 开发通道）。

## 0.1.10 WP-1（群运营 / 账号安全 / 契约补齐）

- **迁移**：`migrations/20261230000002_group_ops_and_account_security.sql`（`groups` 群号/加群模式/搜索/欢迎语/全员禁言/公告时间；`group_announcements` + `group_announcement_acks`；`group_join_requests`；`messages.mention_all`；`users.token_version`）；包含 0.1.9 媒体安全 `20261230000001_media_security.sql`（撤回/删除后附件 token/Bearer/HEAD 全 404 + 上传加固）。
- **P0 群主转让 500**：`PgGroupRepo::transfer_group_owner` 单事务内 `SELECT ... FOR UPDATE` 锁定 `groups.owner_id` → **先**将原 owner 降为 admin（释放 `group_members_one_owner_idx`）→ **再**将目标升为 owner → 更新 `groups.owner_id` 与双方 `conversation_members.role` → 写 `group_owner_transferred` 系统消息与 `group.updated`/`group.member.updated` 同步；任一步失败整体回滚；并发转让只有一个成功（其余 409 `owner_changed` 或 403 `forbidden`）。
- **`@全体成员` `mention_all`**：`SendMessageRequest` / `ImpersonateRequest` 新增 `mention_all: bool=false`；仅群聊 owner/admin 的 `user` 消息可用（普通成员 403 `mention_all_forbidden`；direct 422；impersonation/AI/虚拟身份一律 403 `mention_all_forbidden`；不受 `MENTIONS_MAX=20` 约束、不进入 `mention_user_ids`、不触发 `group_reply_mode=mention_only` 的虚拟联系人）；`MessageView.mention_all`（撤回/删除后 false）、`LastMessagePreview.mention_all`、sync/WS 同步携带；`MessageView.sender_group_nickname` 实时返回群昵称（系统消息为 null）；`GroupMember.is_muted`/`invited_by`。
- **全员禁言 `mute_all`**：`groups.mute_all` + `mute_all_until`；`PATCH /groups/{id}` 支持 `mute_all` / `mute_all_until`（null 或过去时间关闭），`POST /groups/{id}/mute-all` 便捷入口；生效期间普通成员（含新入群成员与虚拟联系人）发送/代发返回 403 `muted`（`全员禁言中`），虚拟联系人 AI trigger 记 `skipped(muted)`；owner/admin 豁免；`GroupView.mute_all`/`mute_all_until`、`GroupMember.is_muted`、`ConversationView.can_send` 反映状态；开关切换写 `group_mute_all_enabled`/`group_mute_all_disabled` 系统消息。
- **群系统消息全事件**：`source=system, content_type=system, meta.event` 中性文案（无「虚拟联系人」等专属词）：`group_created` / `group_member_joined` / `group_member_left` / `group_member_removed` / `group_name_changed` / `group_avatar_changed` / `group_announcement_changed` / `group_admin_set` / `group_admin_unset` / `group_member_muted` / `group_member_unmuted` / `group_owner_transferred` / `group_mute_all_enabled` / `group_mute_all_disabled` / `group_welcome` / `group_dissolved`；解散时批量置 `group_members.left_at` + `conversation_members.left_at`、写解散系统消息，历史对原成员可读，发送/群操作 403 `group_dissolved`。
- **群公告已读/历史**：`GroupView.announcement_id/announcement_updated_at/announcement_acked`；`GET /groups/{id}/announcements`（版本历史 + 每版本 `acked/acked_count/member_count/unacked_count`）、`POST /groups/{id}/announcements/{aid}/ack`（幂等）、`GET .../{aid}/acks`（owner/admin 已读明细）；发布公告自动 ack 发布者并广播 `group.announcement.updated`；确认写 `group.announcement.acked`（仅本人）；清空公告不删历史。
- **群号/搜索/加群/审批/欢迎语**：`groups.group_no`（唯一 9 位数字）、`join_mode`（`invite_only|approval|open`）、`searchable`（视图 `is_public` 同值）、`welcome`（≤500）；`GET /groups/search?q=`（仅 `searchable=true` 未解散；群号精确或群名模糊）；`POST /groups/{id}/join`（open 201 直接入群 / approval 201 pending、重复 200 幂等 / invite_only 403 `join_forbidden`）；`GET /groups/{id}/join-requests?status=pending|approved|rejected|all`、`POST .../{rid}/approve|reject`（owner/admin；冲突 409 `join_request_not_pending` / `group_full`）；入群（拉人/open/审批通过）写 `group_member_joined` 与 `group_welcome`（系统消息，不冒充成员）。
- **账号安全**：`GET /me/devices`（当前设备、设备名、IP/UA、最近活跃、session id、is_active，`include_revoked` 可选）；`DELETE /me/devices/{id}` 支持 device_id 或 session_id，吊销设备全部 sessions/设备并踢下线；`DELETE /me/account` 软删墓碑 + 递增 `token_version` + 吊销全部会话/设备（旧 access 立即 401 `token_revoked`；后续登录 403 `account_disabled`）；OD-10 30 天物理清理为注释/后续任务占位；access JWT 携带 `ver=users.token_version`，改密/重置密码/注销递增后旧 access 在有效期内也立即 401 `token_revoked`（当前设备改密后可用 refresh 换取新 access）；登录/注册/刷新记录 `sessions.ip`（`X-Forwarded-For` 首跳 / `X-Real-IP`）与 `user_agent`。
- **媒体安全 0.1.9（已合入）**：撤回/删除消息后其附件（token/Bearer/匿名/HEAD/旧 ETag）统一 404，对象存储 best-effort 删除；`complete` 校验对象 HEAD 大小/MIME、MIME 黑名单/图片白名单、用途大小上限、上传/完成/content 限流（429+Retry-After）与孤儿清理 worker（见 0.1.9 交付报告）。
- **OpenAPI/文档**：`docs/openapi.yaml` 93 paths / 121 operations（`info.version 0.1.10`），`docs/data-model.md`、`server/README.md` 同步；`route_parity` 覆盖 121 operations。
- **生产部署注意（`zc_migrator` / `zc_app` 角色分离）**：迁移由 `migrate.env` 的迁移角色执行；新建对象默认仅属于迁移角色，应用角色 `zc_app` 需额外授权（生产 2026-12-30 部署已执行，后续重建/新环境请同样授权）：
  `GRANT SELECT, INSERT, UPDATE, DELETE ON group_announcements, group_announcement_acks, group_join_requests TO zc_app;`
  `GRANT USAGE, SELECT ON SEQUENCE groups_group_no_seq TO zc_app;`
  `GRANT USAGE ON TYPE group_join_mode, group_join_request_status TO zc_app;`
  既有表新增列（`messages.mention_all`、`users.token_version`、`groups.*`）沿用原表级授权；`sync_events_kind_check` 已由迁移放宽。
- **测试**：`tests/wp1_group_ops_security_flow.rs`（7 个集成测试：转让/权限/系统消息、并发转让单 owner、mention_all 权限/同步/代发/AI 触发、mute_all 成员/新成员/管理员豁免/定时/解除、全事件系统消息 + 公告历史/已读/幂等/统计、群搜索/三种加群方式/审批/欢迎语、设备会话 IP/UA/session 踢设备/改密 token_revoked 即时失效/注销）；`tests/group_pg_atomicity.rs`（`TEST_DATABASE_URL` 设置时对真实 PostgreSQL 验证转让原子性/回滚/并发与公告/加群/搜索 SQL，未设置则跳过）；`tests/groups_flow.rs`/`conversations_messages_flow.rs`/`auth_flow.rs` 更新期望；公网冒烟 `scripts/smoke_prod_wp1.py` + `scripts/cleanup_prod_wp1.py`（生产实跑 150 checks PASS，清理后 DB 零残留）。

## 模块

- `src/main.rs` / `src/lib.rs` / `src/runtime.rs`：`zakchat-server` 主二进制（`APP_ROLE=all|api|worker`）+ 运行时装配
  （`SANDBOX_RUNNER=docker|local|stub`）
- `src/bin/zakchat_gateway.rs`：`zakchat-gateway` 二进制（宿主 `sandbox-gateway`：HTTP :8090 + 正向代理 :3128）
- `config`、`error`（统一 `ErrorEnvelope` + `request_id`，含 `BadRequestCode` 400 稳定错误码）、`auth`（Argon2id、access JWT、refresh 轮换/重用检测、设备级 `typ=im` JWT 且校验 `sub == u<uid>d<sha256(did)[..12]>`、邮箱注册/登录）、`validation`（邮箱格式/域名白名单/avatar_url）、`cursor`
- `migrations/20261226000001_init.sql`：与 `docs/data-model.md` 对齐的初始 **26 张表 + 20 个 ENUM**（pgvector / pg_trgm；migration 004 另增 `email_codes` + `email_code_purpose`，共 27 业务表/21 ENUM）
- `migrations/20261226000002_p2_runtime.sql`：P2 内部增量（`vc_triggers.available_at` 重试/退避调度与索引；不改变文档表结构）
- `migrations/20261226000003_email_auth.sql`：邮箱注册/登录与资料完成度（`email`/`avatar_url` 兼容列、`IF NOT EXISTS` 安全补列、邮箱小写回填与唯一索引、放宽 `users_shape` 允许 `username=NULL` + `email` 真人账号、`users_email_lowercase`/`users_avatar_url_len` 约束）
- `migrations/20261226000004_email_codes.sql`：邮箱验证码表 `email_codes` + `email_code_purpose` ENUM（`register` / `reset_password`）与查询/限流索引；只存 SHA-256，无明文验证码
- `migrations/20261226000005_zak_id_and_vc_auto_accept.sql`（0.1.2）：`users.rain_id`→`users.zak_id`（列/约束/索引重命名，DO 块兼容已有库）；`virtual_contact_policies.auto_accept_friends boolean`（default 行默认 false）与 CHECK 约束
- `migrations/20261227000001_ai_byok_and_persona.sql`（0.1.3）：`user_ai_settings`（用户级 BYOK，AES-256-GCM 密文 key）、`persona_distillations` 扩展（`trigger_source/provider/model/attempt_count`）、`vc_persona_distill_jobs`（自动重蒸馏 15s 去抖队列）
- `migrations/20261228000001_message_delete_metadata.sql`（0.1.5）：`messages.delete_kind`（`recall`/`delete`）与 `messages.deleted_by`（操作者）及索引；历史已撤回行回填 `delete_kind='recall'`
- `migrations/20261229000001_vc_memory_source_backfill.sql`（0.1.7）：将历史 `messages.source='impersonation'` 文本消息回填为全局 `memories(source='impersonation')`（去重/截断/每联系人保留 200 条）
- `migrations/20261230000001_media_security.sql`（0.1.9）：历史已 tombstone 消息关联附件失效回填（幂等）；`attachments(status, created_at)` 索引供孤儿/过期 pending 清理 worker 使用
- `migrations/20261230000003_vc_auto_distill.sql`（0.1.11）：`virtual_contact_policies.auto_distill boolean`（仅 default 必填，旧数据回填 `false`）与 CHECK 约束更新
- `models/`、`repos/`（`traits.rs` + `pg.rs` + `memory.rs`：生产 PostgreSQL，测试同构内存实现）
- `services/`：auth/user/friend/conversation/message/group/moment/media/memory/virtual_contact/sync/reply/pi/pi_cli/sandbox/sandbox_docker/sandbox_proxy/sandbox_token/vc_queue/mail（Resend）/email_code（验证码/找回密码）/**ai（BYOK 加密配置 + 统一 LLM 客户端 + 智能建议 + BYOK 回复引擎）**/**ai_cards（0.1.10 画板式建议卡片 blocks 解析/校验/单卡替换）**/**reply_media（0.1.8 AI 媒体回复/workspace_send_file → 附件，分支）**/**persona（immortal-skill 七维人格蒸馏与去抖调度）**/**workspace（持久工作区文件工具/双手）**
- `gateway/`：宿主 `sandbox-gateway`（`mod.rs` HTTP 端点 + `proxy.rs` 白名单正向代理）
- `realtime/`：`RealtimeTransport`（`HubTransport` WS 开发通道；`SidecarTransport` MobileIMSDK `/internal/push` + `/internal/kick`）
- `workers/`：`ReplyWorker`（防抖合并/串行/幂等/策略复查/退避重试/工具记忆）、`DistillationWorker`（异步人格蒸馏）、`MediaCleanupWorker`（过期 pending / 未关联消息附件清理）、空闲沙箱回收
- `storage/`：S3 SigV4 预签名（MinIO / S3，PUT 直传 + GET 短时签名）
- `routes/`：OpenAPI 全部 **121 个 operation / 93 paths** 路由（含 `/users/by-rain-id/{zak_id}` 与虚拟联系人 POV/审批兼容别名；0.1.10 WP-1 新增设备/注销/群搜索/全员禁言/加群申请/群公告 11 个 operation）+ `/healthz` `/readyz` `/metrics`
- 基线说明：本工作树 `server/` 代码为 main + 0.1.10 WP-1 + 0.1.11 `auto_distill` 开关（含 0.1.9 媒体安全、0.1.10 画板式建议卡片与人格蒸馏网络错误修复；历史小节保留各版本交付记录）。

## 0.1.11（人格自动蒸馏开关 `auto_distill`，默认关闭）

- **开关与契约**：默认策略 `virtual_contact_policies.auto_distill`（boolean，默认 `false`；`migrations/20261230000003_vc_auto_distill.sql` 加列，旧 default 行回填 `false`，`vc_policies_default_values` / `vc_policies_friend_shape` 约束更新）。随 `GET /api/v1/virtual-contacts/{id}/policies` 的 `default.auto_distill` 与 `PUT /api/v1/virtual-contacts/{id}/policies/default`（`PolicyValues` 新字段，旧客户端省略按 `false`；创建虚拟联系人 `policy` 也可指定）读写；仅创建者（非创建者 403 `not_virtual_owner`）；`PUT .../policies/friends/{uid}` 仍只覆盖 `auto_reply`/`allow_tools`。
- **触发逻辑**：仅当默认策略 `auto_distill=true` 时，新 `user`/`impersonation` 文本消息落库后 `schedule_auto_distill_for_message` 才 upsert `vc_persona_distill_jobs`（15s 去抖、自动 `mode=apply`）；`false` 时直接跳过（不创建 job、不消耗模型 token）。关闭开关时 `put_default_policy` 删除该联系人待执行去抖 job，`DistillationWorker::process_due_jobs` 消费前再次校验 `auto_distill`（残留/并发 job 也不会触发）。
- **不受影响**：手动 `POST /virtual-contacts/{id}/persona/distillations` 始终可用（preview/apply/force，不检查开关）；impersonation/ai 记忆规则写入照常；自动回复/触发器（`auto_reply`/`allow_tools`）与 BYOK 回复引擎照常；样本不足/无 key/失败语义不变。
- **测试**：`ai_byok_persona_flow.rs` 新增 `auto_distill_policy_default_off_manual_always_and_opt_in`（默认 false 不建 job 但 impersonation 记忆仍写 3 条；手动蒸馏成功；开启后去抖合并自动成功并 apply；关闭后撤销待执行 job + worker 二次检查跳过手工残留 job；非 owner GET/PUT 403）；原 `auto_distill_debounces_coalesces_...` 显式开启开关；`virtual_contacts_flow.rs` 默认策略 JSON 断言补 `auto_distill:false`。
- **公网冒烟**：`scripts/smoke_prod_011.py`（默认策略 false 且无自动蒸馏行；手动蒸馏可入队；开启后产生 `trigger_source=auto` 的自动蒸馏行；非 owner 403；impersonation 记忆仍写入；清理零残留）。

## 0.1.10（AI 画板式建议卡片 + 人格蒸馏网络错误修复）

- **人格蒸馏 `network_error` 根因与修复**：
  - **根因（生产验证）**：蒸馏 worker 只在 `APP_ROLE=worker` 容器运行（`api.env` `DISTILL_WORKER_ENABLED=false`、`worker.env` `DISTILL_WORKER_ENABLED=true`）；生产 `worker` 容器只接入 `zakchat_private` + `zakchat_sandbox`（均为 `internal: true` 网络），**没有接入 `zakchat_egress`**，容器内 DNS/出站全部失败（`docker exec zakchat-worker-1 curl https://api.deepseek.com` 报 `Could not resolve host`）。`reqwest` 失败被 `LlmError::Network` 统一映射为 `network_error`，导致所有蒸馏任务（auto 11 条 + manual 3 条）全部失败且 `created_at≈finished_at`（毫秒级 DNS 失败）。API 容器接入 `egress`，故 `/me/ai-config/test` 正常；回复引擎 `REPLY_ENGINE=pi` 经 `sandbox-gateway`（有 egress）故回复正常，只有蒸馏恒失败。
  - **修复**：生产 `worker` 容器加入 `zakchat_egress` 网络（compose `worker.networks: [private, sandbox, egress]`；部署前备份 compose/env/DB）；仓库 `infra/docker-compose.yml` 的 worker 需保持 egress 接入（本分支按范围不改 infra，详见部署记录）。
  - **错误分类与提示**：`LlmError::Network` 新增 `NetworkErrorKind`（`dns`/`connect`/`tls`/`request`/`other`），`friendly_message` 按子类给出中文提示（DNS 解析失败 / 连接失败 / TLS 握手失败 / 请求发送失败），稳定 `error_code` 仍为 `network_error`；`network_timeout`（reqwest timeout）、`invalid_api_key`（401/403 或鉴权类上游错误）、`provider_http_400`、`provider_http_error`、`rate_limited`、`invalid_response` 保持独立。
  - **可观测性**：`DistillationView` 新增 `error_message`（按 `error_code` 映射的友好中文说明，旧数据读时派生无需迁移；成功为 `null`）；失败时保留已解析的 `provider`/`model`；`DistillationWorker` 失败日志记录 `distillation_id/contact_id/owner_id/error_code/error/provider/model`（绝不含 API Key）；`persona.rs` 每次 LLM 失败/非法输出尝试也记录告警（含 `network_kind`/`upstream_status`）。
  - **OpenCode Go / JSON 模式**：`opencode.ai/inference/go` 归一化为 `https://opencode.ai/inference/go/v1/chat/completions`；host 为 `opencode.ai` / `*.opencode.ai` 时自动带 `x-opencode-session`（生产假 key 探针验证：带头返回 401 `Invalid credential`，不带头返回 400 `MissingSessionID`，`/go/chat/completions` 返回 404）。上游对 `response_format` 返回 HTTP 400/422 时，`LlmClient::complete` 自动去掉 JSON 模式重试一次（Prompt 已要求纯 JSON）；蒸馏 `max_tokens` 调至 1600。
  - **部署提醒**：worker 必须能出网（egress + DNS），否则蒸馏会以 `network_error` 失败，`error_message` 提示检查 Base URL 或服务端网络出口；可用 `docker exec zakchat-worker-1 curl ...` 或生产冒烟验证。
- **AI 智能建议「画板式」卡片（mochi 风格，`POST /api/v1/ai/suggestions`）**：
  - `cards` schema：`[{id, layout, blocks, accent?, height?, title, body, icon?, action?, created_at}]`；`layout ∈ stack|row|grid|hero`（默认 stack）；`height` 可选卡片高度提示（dp，clamp 96–420）；`blocks` 1–12 个块（每个块可带 `align`=start|center|end、`span`=1–3、`size`=sm|md|lg 布局提示）。
  - block 类型：`text`(role=title|subtitle|body|caption, text, align?, span?, size?)、`icon`(sf∈`SF_SYMBOL_ICONS`, size?, tone?=accent|muted)、`timeline`(items≤6: time,label,note?,icon?)、`chips`(items≤6: label,tone?)、`stat`(value,label,icon?)、`progress`(value 0–100,label?)、`button`(label, route 白名单)、`quote`(text,source?)、`divider`、`sparkline`/`bars`(values 1–16 个 0–100,label?)。
  - 解析/校验（`services/ai_cards.rs`）：`id` 归一化去重；`blocks` ≤12；文本按 role 截断（title ≤30 / subtitle ≤40 / body ≤160 / caption ≤80）；timeline/chips ≤6；图表 values ≤16 且 clamp 0–100；progress clamp 0–100；span clamp 1–3；`icon`/`sf` 仅 `SF_SYMBOL_ICONS` 白名单（emoji/Lucide/未知丢弃；icon 块非法即丢弃，timeline/stat 的非法 icon 省略字段）；`button.route` 非白名单整块丢弃；文本剥离 HTML 标签（`<...>`）与 emoji 范围；未知块跳过；至少 1 个非 divider 块，否则卡片无效；全部非法回退旧 `items` 或安全空态；无 `html/css/script` 字段输出。
  - 兼容：每张卡仍返回由 blocks 派生的旧摘要 `title/body/icon?/action?`（旧客户端继续渲染列表行）；输入旧 `{title,body,icon,action}` 卡片（无有效 blocks 时）自动转换为 blocks（旧卡片仍需非空 title）；`items`（≤3）、`mode=default|refresh|replace`、`replace_card_id`、`hint`/`context`、缓存 120s、限流 429、无 key 降级、per-user 串行化全部保持。
  - Prompt：要求 3–5 张 **构图各异** 的画板卡（hero/grid/stack/row 参考构图），一卡一建议、基于真实上下文、不编造数据、禁止 HTML/CSS/JS/SVG/Markdown/emoji；replace/refresh Prompt 携带旧卡 `layout` 与 blocks 类型序列避免重复构图。
  - **Android 0.1.10 对齐字段**：`cards[].layout`、`cards[].blocks[]`（`type` 判别；字段见上）、`blocks[].align/span/size`、`cards[].height`（dp 提示）、`cards[].accent`（沿用 `accent|accent2|neutral`）、`cards[].blocks[].sf`（与旧 `cards[].icon` 共用 `SF_SYMBOL_ICONS` 白名单）、`button.route`（沿用旧路由白名单）；旧摘要字段保留可平滑过渡。
- **测试**：`services/ai_cards.rs` 单测（各 block 解析/派生摘要/非法 icon·route 丢弃/emoji 与 HTML 剥离/超限裁剪/legacy 卡片转换/legacy items/单卡替换/5 卡上限）；`ai_suggestions_cards_flow.rs`（画板卡生成与 blocks 断言、非法 icon·route、超限、缓存/refresh/replace、legacy 卡片与 items 兼容、降级、限流、参数校验）；`ai_byok_persona_flow.rs` 新增（connection refused→`network_error`+Connect、stall→`network_timeout`、401→`invalid_api_key`、400→`provider_http_400`、`response_format` 被拒→自动回退成功、`error_message`/`provider`/`model` 持久化且不泄露 key）。
- **公网冒烟**：`scripts/smoke_prod_010.py`（无 key 降级、参数校验、不可达 BYOK → `network_error` 降级、健康检查）+ 部署时 worker egress 探针与临时 mock BYOK 端到端蒸馏（不触碰真实 owner key）。

## 0.1.9（媒体安全：CONV-07 + MSG-09）

- **撤回/删除后附件彻底失效**：撤回/删除消息（单聊/群聊、虚拟联系人 AI 回复、代发、POV；含群主/管理员删除他人消息与多选逐条删除）在 tombstone 事务内将关联附件置 `deleted`，保留 `message_attachments` 关联供审计/按需判定；服务侧 best-effort 删除 MinIO/S3 对象；虚拟联系人创建者可在 POV 直聊（非会话成员）撤回/删除其代发/AI 消息。`GET /media/{attachment_id}/content` 对已失效附件在 ETag 校验/流式读取前统一返回 404 `not_found`（稳定 token、Bearer、匿名、HEAD、带旧 `If-None-Match` 全部 404，不会 304 或泄露存在性）；`GET /media/{id}` 元数据同样 404；历史已 tombstone 消息的关联附件按需判定失效（无需依赖回填，`is_revoked_by_message`）；撤回后旧 `attachment_ids` 不可复用（须重新上传）。朋友圈/头像等非消息用途不受影响。
- **complete 校验与幂等**：`POST /media/uploads/{id}/complete` 先对临时 key 做一次廉价 HEAD 预检（对象存在、实际 `Content-Length` == 声明 `size_bytes`、实际 `Content-Type` == 声明 `mime_type` 且通过 MIME 策略与用途上限，明显非法上传在复制前即拒绝），随后通过对象存储服务端 CopyObject 把上传对象复制到**服务端专用、从未签发预签名的不可变最终 key**（`u/{uploader}/{purpose}/{id}/final/{uuid}/{filename}`），再对最终 key 做 HEAD 复核（保留 TOCTOU 保证）；一致后在 DB 中原子切换 `object_key` 为最终 key 并删除原临时 key。因此 complete 后旧预签名 PUT URL 即使仍在 TTL 内（S3 预签名不可撤销）也只能写入已被删除且无任何读取路径的临时 key，无法替换已验证内容、篡改 ETag/`sha256` 语义或绕过大小/MIME 校验；撤回/删除附件时删除的是最终 key。失败路径（过期、策略复检失败、copy 返回缺对象、校验失败、DB 竞争）一律先通过 `mark_deleted_if_pending` **仅当行仍为 `pending` 时原子置 `deleted`**，且仅在该转换成功时删除临时/复制对象；若并发 complete 已胜出则回读当前状态：`ready` 返回幂等 200 视图（不删胜出者 final 对象）、`deleted` 返回 409 conflict。因此并发/重复 complete 至多一个成功切换，其余返回相同幂等视图，附件保持 `ready`、final 对象完好、稳定 URL 可读。不一致/过期/策略失败返回中性 422 `validation_error`（`details.field=object|size_bytes|mime_type|attachment_id`）；待完成上传超过 `MEDIA_ORPHAN_TTL_SECS`（默认 24h）拒绝；已 `ready` 重复 complete 幂等返回 200 同一附件视图。残留说明：旧预签名 URL 在过期前仍可能向已被删除的临时 key 写入无引用对象（API 永不读取、桶私有）；清理 worker 在预签名 TTL 过期后按行数据推导并重删临时 key（legacy 直接以临时 key 服务的 ready 行跳过），清理脚本仍按 `u/<uid>/` 前缀回收。
- **限额/MIME/限流**：用途上限 `chat_image`/`moment_image` 20 MiB、`avatar` 10 MiB、`chat_file` 100 MiB（均受 `MAX_UPLOAD_SIZE_BYTES` 封顶，可用 `MEDIA_MAX_*_BYTES` 调整）；全局 MIME 黑名单（HTML/JS/ECMAScript/SVG/XML/Shell/BAT/PE/ELF/Mach-O/JAR 等）与图片光栅白名单；AI/工作区附件发布（`services/reply_media.rs::publish_workspace_file`）同样复用 `validate_media_mime` 与 `purpose_max_bytes`（图片按图片上限、文件按文件上限）。`POST /media/uploads`（默认 60/min/用户）、`complete`（120/min/用户）、`content`（600/min，Bearer 按用户、匿名/token 按 `X-Forwarded-For`/`X-Real-IP`）进程内滑窗限流，超限 429 `rate_limited` + `Retry-After`；304 条件请求不占 content 限流额度，正常批量图片加载不受影响。
- **孤儿清理**：`MediaCleanupWorker`（`workers/media_cleanup_worker.rs`，随 `APP_ROLE=all|worker` 启动；`MEDIA_CLEANUP_ENABLED`、周期 `MEDIA_CLEANUP_INTERVAL_SECS` 默认 3600s）定期将超过 `MEDIA_ORPHAN_TTL_SECS` 的 `pending` 上传（使用 `mark_deleted_if_pending` 条件转换，避免误删并发完成的 `ready` 行）、未关联存活消息的 `chat_image`/`chat_file` 附件，以及**从未被任何用户/群头像（含 legacy `avatar_url` 内嵌附件 id）、朋友圈媒体或消息关联引用**的 `avatar`/`moment_image` 附件置 `deleted` 并 best-effort 删除对象（已关联头像/朋友圈/消息的附件不受影响），并在上传预签名 TTL 过期后清扫已完成/已删除附件推导出的临时 key 对象（旧 presign 重写产生的无引用孤儿）；`reply_media::cleanup_unlinked_attachments` 继续负责虚拟联系人未关联 AI 附件清理，并在置 `deleted` 后 best-effort 删除对应对象。
- **测试**：`media_security_flow.rs` 覆盖 (a) 正常上传→发送→成员读取、token/匿名/HEAD/ETag；(b) 撤回/删除后全路径 404、对象清理、旧附件不可复用；(c) 群主/管理员删除他人媒体；(d) 虚拟联系人代发（POV/群）与 AI 媒体（POV/群）读取及撤回/删除后失效、中性文案、0.1.8 禁言规则；(e) complete 伪造对象/大小不符/MIME 不符/黑名单/用途限额/重复幂等；(f) 创建/complete/content 429 + Retry-After + 304 不占额度；(g) 朋友圈/头像不受影响、孤儿/pending/未引用 avatar·moment_image 清理、9 图批量加载不回归；(h) 内存仓库单测模拟历史 tombstone 附件按需失效；(i) F1/F2 回归：complete 后再次 PUT 旧预签名 URL 不影响稳定 URL/Bearer/HEAD 读取内容、撤回/删除后旧预签名再 PUT 不产生可读对象、校验失败/过期 pending/策略拒绝均删除临时与复制对象。`media_complete_concurrency.rs` 覆盖 R2-1 并发 complete 回归（阻塞 CopyObject 复现 copy `Ok(false)` 后回读 `ready`、并发校验失败丢弃复制对象、过期/策略/删除竞争路径、清理 worker 条件转换与临时 key 清扫、预检 HEAD 不触发复制）。`vc_media_flow.rs` 覆盖 AI 工作区附件的图片/文件用途大小上限与未关联附件对象删除。
- **部署/运维**：生产 MinIO 服务账号策略必须包含 `s3:DeleteObject`（本次已在生产 `policy.json` 追加并备份旧策略；否则撤回/失败上传的对象清理会 403 警告且对象残留，但 API 仍拒绝访问）；`20261230000001` 迁移需在切镜像前用 `--migrate` 执行（幂等）。冒烟：`API_BASE=https://82.156.99.214 SMOKE_SUFFIX=<hex> python3 scripts/smoke_prod_media_security.py`（测试账号验证码由部署侧写入 `email_codes`，不调付费模型）后用 `scripts/cleanup_prod_media_security.py` 清理并校验 DB/MinIO 零残留；本地真实实例 B 腿使用 mock LLM 验证 AI 回复携带媒体（真实 BYOK 路径、单聊/群聊）及 owner 撤回/删除后失效。

## 0.1.8（AI 自由创作卡片 + AI 媒体消息 + 群聊代发 + 文案中性化）

- **AI 智能建议改为「自由创作卡片」（可更换）** `POST /api/v1/ai/suggestions`：
  - 请求（全部可选，旧字段 `refresh`/`context` 完全兼容）：`{mode?: "default"|"refresh"|"replace", refresh?: bool, replace_card_id?: string, hint?: string(<=200), context?: string(<=200)}`；`hint` 优先于 `context`（别名）。
  - 服务端收集真实上下文（未读消息总数/有未读会话数、待处理好友申请、好友数量与昵称（部分）、今日动态/近期动态数、角色列表、当前 UTC 日期时间/星期；不输出会话/用户 ID 等敏感字段）后，让 BYOK 模型自由创作 **3–5 张风格多样的 HTML 卡片**（版式/主题/微交互各不相同、中文简洁文案、贴合上下文）。
  - 响应保留旧字段并新增：`{status, degraded, items:[{title,detail,action?}](<=3 旧客户端兼容), cards:[{id,html,height?}], generated_at, cached, replaced_card_id, error_code?, message?}`。每张 `html` 为自包含 HTML 片段（内联 CSS/JS、无外部资源/图片外链/iframe；可用 `var(--zk-bg)`/`var(--zk-fg)`/`var(--zk-muted)`/`var(--zk-card)`/`var(--zk-border)`/`var(--zk-accent)`/`var(--zk-accent-2)`/`var(--zk-radius)` 并带 fallback；≤12288 字节；`height` 64–800 dp，建议 80–320）。
  - **刷新/换一批**：`mode="refresh"`（或旧 `refresh=true`）绕过缓存并刷新缓存；Prompt 带随机种子/更高温度/上一批卡片摘要，避免重复。**单卡替换**：`mode="replace"` + `replace_card_id` 仅生成 1 张新卡替换该卡并保留其他卡，替换卡沿用所请求 id；无可替换缓存时等同 refresh 返回全新一批。默认成功结果短时缓存 120s（`AI_SUGGESTIONS_CACHE_SECS`），缓存命中不消耗限流额度。
  - **服务端清洗/校验**（`services/ai_cards.rs`）：每张卡片独立清洗；剥离 `<script src>`、`<iframe>/<object>/<embed>/<link>/<base>/<meta>/<form>/<input>/<video>/<audio>/<img>` 等标签与全部 `href/src/srcset/srcdoc/action/...` 属性；剥离 CSS `@import`、全部 `url(...)`（统一置 `none`，避免 CSS 转义绕过）、`expression()`/`behavior`；内联 `<script>` 仅允许无外链且不含禁用 API（裸 `window`/`self`/`parent`/`top`/`opener`/`frames`/`defaultView`/`contentWindow`/`globalThis`/`location`（同时拦截 `window['parent']` 等方括号访问）、`document.cookie`/`document.write`/`document.location`、`localStorage`/`sessionStorage`/`indexedDB`/`fetch`/`XMLHttpRequest`/`WebSocket`/`EventSource`/`Worker`/`setTimeout`/`setInterval`/`eval`/`Function(`/`import`/`postMessage`/`sendBeacon`/`navigator.` 等）的脚本，否则整段移除；内联事件属性（`onclick=...` 等）一律剥离（HTML 属性会解码字符实体，正则检查可被 `&#46;` 绕过，交互统一走 `<script>`）；可见文本中的 `http(s)://` 外链移除；id 归一化为 `[a-z0-9][a-z0-9_-]{0,63}` 并去重；height clamp 64–800；清洗后需含真实标签且 ≤12KB（原始 ≤64KB）。非法卡片跳过；若全部卡片非法则回退旧 `items`（`cards:[]`）或安全空态。
  - **明确降级**：无 BYOK/解析失败返回 200 `{status:"ai_not_configured"|"ai_error", degraded:true, cards:[], items:[], error_code, message}`，绝不伪造卡片/条目；无 key 不消耗模型与限流。每用户限流 `AI_SUGGESTIONS_RATE_LIMIT_PER_MIN`（默认 10 次/60s，0 关闭），超出返回 429 `rate_limited` + `Retry-After`；`mode`/`replace_card_id` 非法返回 422 `validation_error`（`details.field`）。
- **AI 媒体消息（虚拟联系人发送图片/文件）**：
  - `ReplyGeneration::Reply` 新增 `attachments: Vec<ReplyAttachmentSpec>`（工作区相对路径 `path` 或已有 `attachment_id` + 可选 `caption`），支持 BYOK/结构化出参与 Pi 工具输出；消息 DTO 无新增字段：AI 媒体消息 `content_type="image"|"file"`、`source="ai"`、`sender_id=虚拟联系人`、`content=可选说明`、`attachments` 与普通图片/文件消息结构一致（稳定可下载 URL）。
  - Pi 工具：`CAPABILITY_TOOL_NAMES` 新增 `workspace_send_file`（`{path, caption?}`，仍受 `allow_tools=false` 基线门控），经网关 → worker 内部工具端点 `POST /internal/sandbox/tools/exec` 执行；宿主 `services/reply_media.rs` 读取联系人工作区文件（路径安全校验/大小限制/空文件拒绝），按扩展名判定 `chat_image`（png/jpg/jpeg/gif/webp/bmp）或 `chat_file`，服务端经 `ObjectStorage::put_object`（内部端点优先）写入对象存储，创建 `uploader_id=虚拟联系人`、`status=ready` 的附件记录，并把 `attachment_id` 返回给模型；`ReplyWorker` 解析成功的 `workspace_send_file` tool_result 事件并落库为 AI 媒体消息（`client_msg_id=run_id`，多类型时拆分图片/文件消息）。
  - BYOK/结构化输出：`ReplyContext.workspace_files`（仅 `allow_tools=true`）在宿主 prompt 中列出工作区真实文件并给出输出约定：`{"text":"简短文案","attachments":[{"path":"工作区相对路径","caption":"可选"}]}`（最多 9 个，纯文本回复仍支持）；`parse_reply_output` 同时解析 Pi final 文本中的该 JSON 约定。非法/越界路径被忽略并只发送文本，不泄露工作区外文件。
  - 下载：附件复用既有稳定内容 URL `/api/v1/media/{attachment_id}/content?token=...` 与会话成员鉴权，群聊/私聊成员均可直接下载。
- **群聊代发（impersonate）**：
  - `POST /api/v1/virtual-contacts/{contact_id}/impersonate` 支持群会话与 `text/image/file`（`image/file` 使用创建者上传完成的 `chat_image`/`chat_file` 附件）；`sender_id=contact_id`、`source="impersonation"`、`actor_id=创建者`、`group_id=群 id`、`meta.impersonated_by=创建者`，群成员通过正常消息列表/同步可见并可下载附件。
  - 权限：仅创建者可调用（非创建者 403 `not_virtual_owner`）；虚拟联系人须为会话活跃成员；**群聊时创建者（调用者）也必须是该群活跃成员**（双方在群），否则 403 `not_in_conversation`。直连 POV 会话（创建者非成员）仍允许代发。请求/响应字段无新增。
- **文案中性化**：普通聊天系统消息与服务端面向用户的错误文案不再出现「虚拟联系人」字样（改为「该账号」「角色创建者」「角色账号」等中性表述；错误码 `not_virtual_owner` / `virtual_contact_deleted` 等契约保持不变）。
- **新增环境变量 / 部署要点**：`AI_SUGGESTIONS_RATE_LIMIT_PER_MIN`（默认 10，0 关闭；每用户 60s 窗口，缓存命中不计）；`worker.env` 需配置 `S3_INTERNAL_ENDPOINT=http://minio:9000`（生产 worker 仅在内网网络，AI 附件服务端上传走内部 MinIO 端点；与 `api.env` 一致）。
- **测试**：`ai_suggestions_cards_flow.rs`（3 张卡生成与脏 HTML 清洗/外链/iframe/script/parent/height 截断/id 归一化、legacy items 回退、缓存、refresh 不同批次、replace 单卡保留其他卡、无 key 降级、全非法重试降级、429 限流/Retry-After、参数校验、旧 items 兼容）；`services/ai_cards.rs` 单测（清洗/超限/事件属性/单卡替换）；`vc_media_flow.rs`（BYOK 结构化输出发送工作区图片/文件并可下载、`workspace_send_file` 内部工具端点、tool_result 事件附件、越界路径清理）；`impersonation_group_media_flow.rs`（群聊代发 text/image/file、群成员可见与下载、非创建者/创建者离群 403、私聊 POV 仍可用）；公网冒烟 `scripts/smoke_prod_018.py`。

## 0.1.8（AI 结构化建议卡片 + AI 媒体消息 + 群聊代发 + 文案中性化）

- **AI 智能建议改为结构化建议卡片（owner 2026-12-29 最终方向）** `POST /api/v1/ai/suggestions`：
  - 请求（全部可选，旧字段 `refresh`/`context` 完全兼容）：`{mode?: "default"|"refresh"|"replace", refresh?: bool, replace_card_id?: string, hint?: string(<=200), context?: string(<=200)}`；`hint` 优先于 `context`（别名）。
  - 响应：`{status, degraded, items:[{title,detail,action?}](<=3 旧客户端兼容), cards:[{id,title,body,icon?,accent?,action?:{label,route?},created_at}], generated_at, cached, replaced_card_id, error_code?, message?}`。
  - **一卡一建议**：服务端 Prompt 基于用户真实上下文（未读消息总数/有未读会话数、待处理好友申请、好友数量与昵称（部分）、今日动态/近期动态数、角色列表、当前 UTC 日期时间/星期；不输出会话/用户 ID 等敏感字段）让模型给出 3–5 个简洁、可执行的建议；每张卡只表达 1 个建议（title ≤14 字 + body ≤60 字 1–2 句 + 可选 icon/accent/action），不写长文、不并列多建议块、不画图/不做动效。
  - **不再有 AI HTML 路径（P0-1 安全结论）**：服务端不再让 AI 创作 HTML/CSS/JS/SVG/图片/动画，响应**不包含 `html` 字段**；客户端用原生 Compose + Mochi 组件渲染 title/body/icon/accent/action。原自由 HTML 卡片路径及 HTML/CSS/SVG 清洗器已整体移除 → 原 P0-1 全部 HTML/mXSS/CSS/脚本绕过面消失；`items` 旧结构继续兼容。
  - 字段校验：`id` 小写归一化/去重；`title` ≤30 字、`body` ≤160 字；`icon` 仅 SF Symbols 白名单（服务端常量 `SF_SYMBOL_ICONS`：lightbulb/clock/calendar/checkmark.circle/message.fill/person.2.fill/chart.bar.fill/sparkles/bell/location.fill/heart/star/flag/list.bullet/paperplane/envelope/bubble.left.and.bubble.right/book/cart/creditcard/gift/camera/photo/music.note/play.circle/shield/gearshape/house/magnifyingglass 等 54 个；禁止 emoji/Lucide 名称/任意 HTML；空或非法则省略 `icon`）；`accent` 仅 `accent|accent2|neutral`；`action.label` ≤20 字、`action.route` 仅客户端白名单（open_chats/open_contacts/open_moments/open_me/compose_moment/open_ai_settings/open_notifications/open_appearance/open_about/open_storage/refresh_suggestions 及 `zk://` 对应路由）；非法卡片跳过；全部非法回退旧 `items` 或安全空态。
  - **刷新/换一批 / 换一个建议**：`mode="refresh"`（或旧 `refresh=true`）绕过缓存并刷新缓存（随机种子/更高温度/上一批摘要避免重复）；`mode="replace"` + `replace_card_id` 仅生成 1 张新卡替换该卡并保留其他卡（替换卡沿用所请求 id；无可替换缓存时等同 refresh）。缓存按 `(user, 规范化 hint)` 120s（`AI_SUGGESTIONS_CACHE_SECS`）；`hint`/`context` 参与缓存键且 >200 字返回 422；`replace_card_id` 必须小写 `[a-z0-9][a-z0-9_-]{0,63}`；缓存命中 `replaced_card_id=null`；同用户请求 per-user 串行化；缓存命中不消耗限流额度。
  - **明确降级**：无 BYOK/解析失败返回 200 `{status:"ai_not_configured"|"ai_error", degraded:true, cards:[], items:[], error_code, message}`，绝不伪造卡片/条目；无 key 不消耗模型与限流。每用户限流 `AI_SUGGESTIONS_RATE_LIMIT_PER_MIN`（默认 10 次/60s，0 关闭），超出返回 429 `rate_limited` + `Retry-After`；`mode`/`replace_card_id`/`hint`/`context` 非法返回 422 `validation_error`（`details.field`）。
- **AI 媒体消息（虚拟联系人发送图片/文件）**：
  - `ReplyGeneration::Reply` 新增 `attachments: Vec<ReplyAttachmentSpec>`（工作区相对路径 `path` 或已有 `attachment_id` + 可选 `caption`），支持 BYOK/结构化出参与 Pi 工具输出；消息 DTO 无新增字段：AI 媒体消息 `content_type="image"|"file"`、`source="ai"`、`sender_id=虚拟联系人`、`content=可选说明`、`attachments` 与普通图片/文件消息结构一致（稳定可下载 URL）。
  - Pi 工具：`CAPABILITY_TOOL_NAMES` 新增 `workspace_send_file`（`{path, caption?}`，仍受 `allow_tools=false` 基线门控），经网关 → worker 内部工具端点 `POST /internal/sandbox/tools/exec` 执行；宿主 `services/reply_media.rs` 读取联系人工作区文件（路径安全校验/大小限制/空文件拒绝），按扩展名判定 `chat_image`（png/jpg/jpeg/gif/webp/bmp）或 `chat_file`，服务端经 `ObjectStorage::put_object`（内部端点优先）写入对象存储，创建 `uploader_id=虚拟联系人`、`status=ready` 的附件记录，并把 `attachment_id` 返回给模型；`ReplyWorker` 解析成功的 `workspace_send_file` tool_result 事件并落库为 AI 媒体消息（`client_msg_id=run_id`，多类型时拆分图片/文件消息）。
  - BYOK/结构化输出：`ReplyContext.workspace_files`（仅 `allow_tools=true`）在宿主 prompt 中列出工作区真实文件并给出输出约定：`{"text":"简短文案","attachments":[{"path":"工作区相对路径","caption":"可选"}]}`（最多 9 个，纯文本回复仍支持）；`parse_reply_output` 同时解析 Pi final 文本中的该 JSON 约定。非法/越界路径被忽略并只发送文本，不泄露工作区外文件；`attachments[].caption` / `workspace_send_file` 的 caption 在顶层 `text` 为空时作为消息说明（消息 content），不再丢失；附件按联系人未发送上限（32）限制并对 24h 未关联孤儿做清理，虚拟联系人注销时清理未关联 AI 附件。
  - 下载：附件复用既有稳定内容 URL `/api/v1/media/{attachment_id}/content?token=...` 与会话成员鉴权，群聊/私聊成员均可直接下载。
- **群聊代发（impersonate）**：
  - `POST /api/v1/virtual-contacts/{contact_id}/impersonate` 支持群会话与 `text/image/file`（`image/file` 使用创建者上传完成的 `chat_image`/`chat_file` 附件）；`sender_id=contact_id`、`source="impersonation"`、`actor_id=创建者`、`group_id=群 id`、`meta.impersonated_by=创建者`，群成员通过正常消息列表/同步可见并可下载附件。
  - 权限：仅创建者可调用（非创建者 403 `not_virtual_owner`）；虚拟联系人须为会话活跃成员；**群聊时创建者（调用者）也必须是该群活跃成员**（双方在群），否则 403 `not_in_conversation`。直连 POV 会话（创建者非成员）仍允许代发。请求/响应字段无新增。
- **群禁言 OD-08**：虚拟联系人在群内被禁言（`group_members.muted_until > now`）时，入队/触发校验/写前复核与 `persist_outgoing` 全链路停止 AI 自动回复（trigger `skipped(muted)`，不调用模型），并拒绝创建者代发（含图片/文件，403 `muted`）；创建者本人被禁言时同样不可代发；`PATCH /groups/{id}/members/{uid}` 支持显式 `muted_until:null` 解除禁言。
- **P1-2 空回复/无效附件防 livelock**：结构化回复 text 为空且附件全部无效时按 `empty_reply` 终止 trigger（不写空消息、不重试）；持久化/引擎错误转入 `handle_failure` 受 `max_attempts`/退避约束；`claim_triggers` 回收 stale `running`/queued 触发时若 `attempt >= max_attempts` 直接标 `failed(max_attempts_exceeded)`，不再被 lock-timeout 无限重领。
- **P1-3 workspace 符号链接 TOCTOU 修复**：`read_file`/`workspace_read`/`workspace_search`/`workspace_stat`/`workspace_edit` 读取改为 `openat` 逐段 `O_NOFOLLOW`（`O_DIRECTORY`/`O_NONBLOCK` + `fstat`）的安全打开，符号链接/目录替换竞态返回 `path_escape`/`not_found`，不再跟随读取宿主文件；新增并发符号链接竞态回归测试。
- **冒烟脚本加固**：`smoke_prod_018.py` 强制显式 `API_BASE`、每轮随机密码、`try/finally` 即使失败也输出 `TEST_IDS`；真实非成员 POV 代发场景；配套 `scripts/cleanup_prod_018.py` 清理 DB 行并删除 MinIO 对象 + 校验零残留。
- **文案中性化**：普通聊天系统消息与服务端面向用户的错误文案不再出现「虚拟联系人」字样（改为「该账号」「角色创建者」「角色账号」等中性表述；错误码 `not_virtual_owner` / `virtual_contact_deleted` 等契约保持不变）。
- **新增环境变量 / 部署要点**：`AI_SUGGESTIONS_RATE_LIMIT_PER_MIN`（默认 10，0 关闭；每用户 60s 窗口，缓存命中不计）；`worker.env` 需配置 `S3_INTERNAL_ENDPOINT=http://minio:9000`、`S3_ENDPOINT`（公网预签名）与 `INTERNAL_TOKEN`（生产 worker 仅在内网网络，AI 附件服务端上传走内部 MinIO 端点）；`infra/docker-compose.yml` 已同步 worker 的 `S3_INTERNAL_ENDPOINT`/`S3_ENDPOINT`/`INTERNAL_TOKEN`。
- **测试**：`services/ai_cards.rs` 单测（结构化卡片解析/字段裁剪/SF Symbols icon 白名单（emoji/Lucide/HTML 拒绝并省略）/非法 accent·route 丢弃/重复 id/最多 5 张/legacy items 回退/全非法返回 None/无 html 字段）；`ai_suggestions_cards_flow.rs`（结构化卡片生成、无 html 字段与忽略模型 HTML、字段校验与 route 白名单、legacy items 兼容、缓存/refresh/replace、缓存命中 replaced_card_id=null、hint 缓存键与 context 别名、hint>200/大写 replace_card_id 422、无 key 降级、全非法重试降级、429 限流/Retry-After）；`acceptance_fixes_flow.rs`（OD-08 禁言 × AI 回复/触发校验/运行中写前拦截/代发 text·image/解禁恢复、空 text+无效附件不 livelock、stale attempt 上限失败、workspace openat 符号链接竞态/路径逃逸、MIME 无扩展名、孤儿附件清理）；`vc_media_flow.rs`（BYOK 结构化输出发送工作区图片/文件并可下载、`workspace_send_file` 内部工具端点、tool_result 事件附件）；`impersonation_group_media_flow.rs`（群聊代发 text/image/file、群成员可见与下载、非创建者/创建者离群 403、私聊 POV 仍可用）；公网冒烟 `scripts/smoke_prod_018.py` + `scripts/cleanup_prod_018.py`。

## 0.1.7（BYOK 配置修复 + 头像稳定加载 + 代发/AI 记忆来源区分）

- **AI 配置/测试 400 修复**：
  - `base_url` 归一化：接受 `https://api.deepseek.com`、`.../v1`、尾斜杠、`.../chat/completions`、`.../v1/messages` 等常见写法，保存与运行时统一为规范根地址（无版本路径自动补 `/v1`，已有版本段如 `/v4`、`/v1beta/openai` 保持）；provider 预设自动补全默认地址；OpenAI 兼容固定 `/chat/completions`，Anthropic 固定 `/v1/messages` + `anthropic-version: 2023-06-01`（`x-api-key`）。
  - OpenCode Go（`opencode.ai/inference/go`）：自动补 `/v1` 并携带稳定的 `x-opencode-session` 头，修复上游 400 `MissingSessionID`。
  - 错误语义：`invalid_api_key`（401/403 或 400 认证类错误）、`provider_http_400`（其他上游 400）、`provider_http_error`（404/500 等）、`network_timeout`、`network_error`、`rate_limited`、`invalid_response`，以及本地配置类 `ai_config_invalid`/`ai_config_unreadable`/`ai_config_secret_not_configured`；测试接口使用最小 token（`max_tokens=16`），返回 `upstream_status` 与脱敏截断的 `upstream_message`（API key 替换 `[redacted]`），404 等带 Base URL 检查提示；保存接口字段校验保持 422 `validation_error` + `details.field`。生产/上游错误不再映射为无意义 HTTP 400。
  - 说明：历史已保存的非规范 `base_url`（如 `https://api.deepseek.com`、`https://opencode.ai/inference/go`）无需手动重填，运行时自动归一化。
- **头像稳定加载**：
  - 所有用户头像 DTO（`/users/{id}`、`/me`、friends、conversations、群成员、朋友圈/评论/点赞、虚拟联系人、POV、bootstrap/cursor 同步）统一返回稳定内容 URL `/api/v1/media/{attachment_id}/content?token=...`（`url_expires_at=null`）；仅无头像用户返回 null。
  - 头像内容接口放宽为 **公开可读**（`purpose=avatar` 且 `status=ready` 无需 token/登录），并使用 `Cache-Control: public, max-age=604800, immutable` + `ETag`/304 + `X-Content-Type-Options: nosniff`；其他媒体保持 token/Bearer 权限模型与 `private` 缓存。
  - 旧数据回填/按需升级：`services::user_summaries` 对旧 `users.avatar_url`（包含 `/u/{uploader}/avatar/{attachment_id}/...` 的旧预签名地址）按需解析 attachment 并返回稳定 URL。
- **虚拟联系人记忆来源区分（0.1.7）**：
  - 代发文本消息落库后规则式写入该虚拟联系人**全局记忆**（按 `contact_id`，不按 `group_id` 分区；`source='impersonation'`，`source_message_id/source_conversation_id/source_group_id` 仅追溯），`content_hash` 去重、超长 1000 字符切块、每 `(contact_id, source)` 最多保留最近 200 条；不依赖 BYOK key，无 key 也落记忆。
  - AI 回复自动记忆与 `memory_save` 工具写入 `memories(source='ai')`；与 `impersonation` 清楚区分。
  - 回复 prompt 注入记忆带 `[manual|impersonation|ai]` 来源标注并明确提示「`ai` 记忆不是创建者本人人格/原话，仅作参考」；`memory_search` 返回 `source`。
  - 人格蒸馏只读 `memories.source='impersonation'`（迁移回填历史代发消息；`manual` 笔记不是说话样本、`ai` 记忆/回复绝不读取），保证防自我蒸馏失真；记忆接口保持返回 `source` 并支持按来源筛选/清空，仅创建者可访问（非创建者 403 `not_virtual_owner`）。
  - 公网冒烟脚本 `scripts/smoke_prod_017.py`（BYOK base_url 形态/假 key→`invalid_api_key`/OpenCode 不再 400、头像公开 200 与 public 缓存头、代发→`source=impersonation` 记忆与仅创建者权限）；测试 `vc_memory_sources_flow.rs`（代发全局/去重/切块/无 key、AI 回复 source=ai、蒸馏忽略 ai、仅创建者权限、清空后样本清零）、`media_content_flow.rs`（头像公开读取/缓存/匿名 200、全 DTO URL 一致、旧预签名 avatar_url 升级）、`ai_byok_persona_flow.rs`（Base URL 形态归一化/各 provider/假 key→`invalid_api_key`/上游 400→`provider_http_400`）。

## 0.1.5（消息撤回/删除修复 + 稳定媒体 URL + 客户端内更新）

- **消息撤回/删除**（线上反馈“无法撤回和删除”修复）：
  - 撤回（保持原端点）：`DELETE /api/v1/conversations/{cid}/messages/{mid}` — 发送者须在 `MESSAGE_RECALL_WINDOW_SECS`（默认 120 秒）内；虚拟联系人创建者可随时撤回其 `ai`/`impersonation` 消息；其他用户 403 `forbidden`。
  - 删除（新增）：`POST /api/v1/conversations/{cid}/messages/{mid}/delete` — 发送者可随时删除自己的消息（不受 120 秒限制）；虚拟联系人创建者同权；群聊中**群主/管理员**可删除群内任意非系统消息（审核）；系统消息、他人消息（非管理员）403 `forbidden`，非成员 403 `not_in_conversation`。
  - 两者都写软墓碑并同步：`deleted=true`, `deleted_at`, `delete_kind`（`recall`|`delete`，首次墓碑保留）, `deleted_by`, `content=null`, `attachments=[]`, `mentions=[]`, `meta={}`；向会话活跃成员写 `message.deleted` sync 事件（`payload={message, action, actor_id}`）并实时唤醒；会话预览 `last_message.deleted=true`, `content_preview=null`, `delete_kind` 同步更新；重复撤回/删除幂等返回 200 既有墓碑；引用已撤回/删除消息发送返回 422。
  - 原因说明：服务端原撤回逻辑本身可用，但旧 Android 客户端“删除”仅本地删除（下次同步又回来），且撤回超 120 秒静默失败；新增无时限删除端点 + 明确墓碑字段/同步事件后，客户端可统一接入。
- **稳定媒体内容 URL（修复朋友圈/聊天图片/头像过一段时间打不开）**：
  - 根因：附件 DTO 与 `sync_events.payload`、客户端本地库缓存的是 1 小时 TTL 的 MinIO 预签名 GET URL，过期后 Nginx `/zakchat-media/` 校验签名失败 403。
  - 修复：`url` 改为**不过期**的同源地址 `{PUBLIC_BASE_URL}/api/v1/media/{attachment_id}/content?token={HMAC-SHA256(MEDIA_SIGNING_SECRET,"zakchat-media-content:v1:{id}")}`，`url_expires_at=null`；新增 `GET /api/v1/media/{attachment_id}/content` 由 API 经内部端点（`S3_INTERNAL_ENDPOINT`，生产 `http://minio:9000`）从 MinIO 流式代理字节。
  - 鉴权：`token` 稳定能力签名（图片加载器无需自定义 header）；或 `Authorization: Bearer` 按权限模型校验（上传者本人；消息附件要求对应会话活跃成员；动态图片按 `visibility`：作者/好友/public 任意登录用户）；0.1.7 起 `avatar` 附件公开可读（无需 token/登录）。无凭据且非公开头像 401，签名无效/无权限 403，附件不存在/未完成/已删除 404。
  - 响应头：`Content-Type`、`Content-Length`、`Content-Disposition`（图片/音视频 `inline`，其他 `attachment`）、`Cache-Control: private, max-age=604800, immutable`、`ETag`、`X-Content-Type-Options: nosniff`，支持 `If-None-Match`→304 与 `HEAD`。上传仍走预签名 PUT（10 分钟），`ATTACHMENT_SIGNED_URL_TTL_SECONDS` 保留兼容但不再用于 DTO。
  - 客户端契约：字段名不变（`url` / `url_expires_at`），现有同源加载即可直接工作；Android 端无需再处理 URL 过期，URL 可安全落本地库/同步事件。
- **软件内更新服务端**：
  - `GET /api/v1/app/latest`（匿名）：返回 `{versionName, versionCode, apk_url, sha256, size, notes, published_at}`；`Cache-Control: public, max-age=300` + `ETag: "<sha256>"`（支持 `If-None-Match`→304）；未发布 404，元数据与 APK 不一致 500。
  - `apk_url = {PUBLIC_BASE_URL}/downloads/zakchat/latest.apk`（同 IP HTTPS，Nginx 直接提供 `Content-Type: application/vnd.android.package-archive`、`Content-Length`、`HEAD`/`Range`）。
  - 服务端只保留最新包：`APP_RELEASES_DIR`（默认 `/opt/zakchat/releases`）仅含 `ZakChat-latest.apk` + `latest.json`；`infra/scripts/install-apk.sh` 校验 sha256/size 后原子替换并删除其他 `*.apk`；`infra/scripts/publish-apk.sh` 从本地产物读取版本、上传、安装并公网校验元数据与下载包 sha256/size（回滚=重新发布旧 APK）。
- **新增环境变量**：`PUBLIC_BASE_URL`（生产 `https://82.156.99.214`）、`MEDIA_SIGNING_SECRET`（可选，默认由 `JWT_SECRET` 派生）、`S3_INTERNAL_ENDPOINT`（生产 `http://minio:9000`）、`APP_RELEASES_DIR`（默认 `/opt/zakchat/releases`）。
- **测试**：`message_delete_flow.rs`（撤回/删除权限、群主管理员、系统消息、同步事件、预览、幂等、超时窗口）、`media_content_flow.rs`（稳定 token、Bearer 权限模型、401/403/404、缓存头/ETag/304、重复拉取仍 200、删除后 404）、`app_release_flow.rs`（元数据/缓存/304/更新/404/损坏）；`route_parity.rs` 覆盖 3 个新操作。

## 0.1.3（用户级 BYOK + immortal-skill 七维人格蒸馏）

- **用户级 BYOK（一次配置，智能建议 + 虚拟联系人共用）**：表 `user_ai_settings`（`user_id` PK/FK、`provider`、`base_url`、`model`、
  `api_key_encrypted`、`api_key_last4`、`key_version`、时间戳）。API Key 以 **AES-256-GCM** 加密落库（随机 12 字节 nonce，
  密文格式 `v1:<base64(nonce)>:<base64(ciphertext+tag)>`），主密钥来自私有环境变量 `AI_CONFIG_SECRET`（≥32 字符，可配置；
  缺失时保存 key 返回 **503 `ai_config_secret_not_configured`**，不落库）。所有 API/日志/错误只返回 `has_key` 与
  `api_key_last4`，绝不含明文或密文 key。
- **BYOK 接口（仅本人，登录态）**：
  - `GET /api/v1/me/ai-config` → `{configured, provider, base_url, model, has_key, api_key_last4, updated_at}`（无配置返回 200 且 `configured=false`）。
  - `PUT /api/v1/me/ai-config {provider, base_url?, model, api_key?}`：`api_key` 省略/空串保留旧 key（首次保存必填）；
    `provider` 支持 `openai`（`https://api.openai.com/v1`）、`anthropic`（`https://api.anthropic.com/v1`）、
    `deepseek`（`https://api.deepseek.com/v1`）、`openrouter`（`https://openrouter.ai/api/v1`）、`custom`（必填 `base_url`）；
    校验 provider/model/url（http/https、无内嵌凭据、≤512）。兼容 OpenAI `/chat/completions` 与 Anthropic `/messages`
    （`x-api-key` + `anthropic-version: 2023-06-01`）；DeepSeek/OpenRouter/custom 走 OpenAI 兼容接口。
  - `DELETE /api/v1/me/ai-config` → 204（幂等）；`POST /api/v1/me/ai-config/test` 用当前配置真实调用一次轻量 completion
    （成功 200 `{ok:true, provider, model, latency_ms}`；上游失败 200 `{ok:false, code, message}` 友好中文且不含 key；
    未配置 400 `ai_not_configured`）。
- **智能建议** `POST /api/v1/ai/suggestions`（body 仅接受 `refresh` + 可选 `context`≤200 字，不接受敏感字段）：服务端收集
  未读消息、待处理好友申请、今日动态、虚拟联系人等真实数据，用当前用户 BYOK 生成 `{items:[{title, detail, action?}]}`（≤3 条，
  JSON schema 校验 + 失败重试 1 次）；无 key 返回 `{status:"ai_not_configured", degraded:true, items:[]}`，模型/解析失败返回
  `{status:"ai_error", degraded:true, items:[], error_code}`（绝不造假数据）。成功结果默认缓存 120s（`AI_SUGGESTIONS_CACHE_SECS`）。
- **虚拟联系人共用创建者 key**：`ByokReplyEngine`（宿主侧）按 `owner_id` 取创建者 BYOK 配置调用模型，密钥不进入沙箱/Pi 容器
  （`REPLY_ENGINE=auto`：`SANDBOX_RUNNER=stub` 用 `byok`，`docker/local` 仍用 Pi agent CLI；可显式设 `byok`/`pi`/`stub`）。
  无 key 时沿用无模型路径返回明确 `NoReply`（`reply_engine_not_configured: ai_not_configured`），不产生假回复；不同用户的 key
  严格隔离。回复 system prompt = 默认规则 + 手工 `persona` + 蒸馏人格（七维转自然语言 + 口头禅 + 摘要）+ 相关记忆 + 最近会话。
- **immortal-skill 七维人格蒸馏**（参照 RainChat `persona.ts`，Rust 服务端实现，不在客户端跑 Python）：维度固定
  `closeness`（亲近度）/`initiative`（主动度）/`stability`（情绪稳定）/`expressiveness`（表达能力）/`humor`（幽默感）/
  `boundaries`（边界感）/`routine`（生活规律），0..1 + `quirks`/`catchphrases`/`topics`/`summary`/`tone`/`rhythm`/`name`；
  中文标签（`dim_labels`）与来源版本 `immortal-skill-7d-v1`。`persona_distillations.result_persona` 与
  `virtual_contacts.distilled_persona` 保存结构化 JSON 文本（≤4000 字符，兼容旧纯文本），`GET .../persona/distillations...`
  同时返回 `persona` 结构化视图（`dims` 数值 + `dim_labels` + 摘要/口头禅/quirks/topics + `source_version`）与
  `trigger_source`/`provider`/`model`/`attempt_count`/`finished_at`；`virtual_contact` 视图新增 `distilled_persona_data`。
- **蒸馏来源隔离**：只读创建者以虚拟联系人身份说过的文字消息（`source='impersonation'` 且 `actor_id=创建者`）；**绝不读
  `source='ai'` 消息**或他人消息。蒸馏结果只写 `distilled_persona`（`mode=apply` 或预览后 `apply`），不覆盖手工 `persona`。
- **LLM 蒸馏**：通过统一 BYOK 调用模型（JSON schema 约束七维 0..1 + quirks/topics/summary），校验 JSON 可解析且含有效 `dims`，
  数值 clamp 到 0..1、缺失默认 0.5、数组条目/长度归一化；脏输出（markdown fence/前后闲聊/越界值/字符串数字）自动重试
  `DISTILL_MAX_ATTEMPTS`（默认 2）并记录 `attempt_count`；解析失败/无 key/模型错误记录 `failed` + `error_code`
  （`ai_not_configured`/`invalid_output`/`llm_timeout`/`llm_rate_limited`/`llm_auth_failed`/`llm_error`/`insufficient_impersonation_samples`），
  **保留旧 `distilled_persona`，不产出假人格**。
- **自动重蒸馏（去抖 + 串行）**：每条新 `user`/`impersonation` 消息落库后对该虚拟联系人 upsert `vc_persona_distill_jobs`
  （`due_at = now + DISTILL_DEBOUNCE_MS`，默认 15000ms，不阻塞发消息）；`DistillationWorker` 到点后按联系人串行创建
  `trigger_source='auto'`、`mode='apply'` 的蒸馏任务（样本未变化时跳过），成功后自动写回 `distilled_persona` + 审计 + sync。
  手动触发 `POST .../persona/distillations` 支持 `force=true` 立即强制重新蒸馏并取消待执行去抖任务；`mode=preview` 不覆盖。
- **新增错误码**：`ai_not_configured`（400）、`ai_config_secret_not_configured`（503）、`ai_config_unreadable`/`ai_config_invalid`/
  `llm_auth_failed`/`llm_timeout`/`llm_rate_limited`/`llm_error`（test/suggestions/蒸馏 `error_code`）。

## 0.1.2（生产修复 + 契约对齐）

- **品牌统一：RainID → ZakID**：API 字段/响应/文档全部 `zak_id`；路径 `/api/v1/users/by-zak-id/{zak_id}`（保留 `/users/by-rain-id/{zak_id}` 为弃用别名）；`CreateFriendRequest` 规范字段 `zak_id`，历史输入别名 `rain_id` 仍可反序列化；登录 `identifier` 与搜索 `q` 匹配 `zak_id`；错误码 `rain_id_taken` → `zak_id_taken`；DB 列/约束/索引由 migration 005 重命名。
- **取消 Elite 门槛**：`POST /api/v1/virtual-contacts` 任意已登录用户可调用；移除 `elite_required` 错误与提示；`users.is_elite` 字段保留兼容但不再作为权限门槛。
- **虚拟联系人好友申请默认 pending**：默认策略新增 `auto_accept_friends`（默认 `false`）；为 `false` 时申请落 `pending`（201，`auto_accepted=false`）并通知创建者；为 `true` 时沿用自动通过（200，`auto_accepted=true`）并自动创建直达会话。`PUT /virtual-contacts/{id}/policies/default` 读写该字段；`PUT .../policies/friends/{uid}` 仍只覆盖 `auto_reply`/`allow_tools`。
- **创建者审批**：`GET /virtual-contacts/{id}/friend-requests?direction=incoming|outgoing|all&status=pending|accepted|rejected`、`POST .../friend-requests/{request_id}/accept|reject`（仅创建者；非创建者 403 `not_virtual_owner`，不属于该联系人的申请 404）。
- **POV（虚拟联系人视角，仅创建者）**：`GET .../pov/friends`、`GET .../pov/conversations`、`POST .../pov/conversations {user_id}`、`GET .../pov/friends/requests`、`POST .../pov/friends/requests {user_id|zak_id, message}`；旧客户端兼容别名 `GET .../friends`、`POST .../friend-requests`。代发沿用 `POST .../impersonate`：要求虚拟联系人是会话活跃成员（创建者无需是成员，支持在虚拟联系人↔好友的直达会话中代发），落库 `source=impersonation`、`sender_id=虚拟联系人`、`actor_id=创建者`、`meta.impersonated_by=创建者`。
- **下拉刷新修复**：`GET /moments/feed` 和 `GET /users/{id}/moments` 的 `limit` 上限从 50 提升到 200（Android 客户端刷新固定传 `limit=100`，此前返回 422 导致主页/朋友圈刷新失败）；新增回归测试覆盖客户端下拉刷新调用的全部接口不再 404/405/422。

## P0 owner 决策 + P2 落地

1. **实时方案 A**：Android 使用 MobileIMSDK 官方 SDK；sidecar 仅做 S2C 唤醒（`LocalSendHelper.sendData`, `typeu=1001`, `QoS=true`），
   业务/同步唯一真相源仍是 Rust REST + `sync_events`。`SidecarTransport` 把 recipients 映射为活跃设备的 `im_user_id`
   （`u<uid32>d<dev12>`），网络错误/5xx 指数退避重试；设备删除/改密调用 `/internal/kick`；离线设备靠 `/sync/events` 补齐。
   Java sidecar 源码/镜像在 `../infra/mobileimsdk-gateway/`（MobileIMSDKServer_Open v6.4）。
2. **Pi 运行时 = 现成 agent CLI（可配置）**：`AgentCliPiAdapter` + `LocalPiCliExecutor` / `DockerExecPiExecutor` 实现
   `PiAdapter`；支持 `PI_CLI_FORMAT=pi_ndjson`（stdin `PiRunRequest` JSON → stdout `PiRunEvent` NDJSON）与
   `claude_stream_json`（`claude -p --output-format stream-json --verbose` 翻译）。CLI 缺失/失败返回显式错误、不伪造回复。
   每次 Run 签发短时 `SANDBOX_TOKEN`（HS256 JWT，aud=`sandbox-gateway`，≤15m）经 `docker exec -e` 注入，不落容器 env。
3. **Docker 沙箱编排**：`DockerSandboxOrchestrator`（bollard 真实 Docker / `FakeDockerBackend` 可注入）每虚拟联系人
   `zakchat-vc-{contact_id}`：`--read-only`、`/tmp` tmpfs、`vc-workspace-{id}` 卷、`--cap-drop=ALL`、
   `--security-opt no-new-privileges`、`--pids-limit=128`、`--cpus=1.0 --memory=512m`、`--user 10001:10001`、内部网络
   `zakchat_sandbox`，不挂 docker socket；`start/stop/restart/exec/remove` + 空闲 900s 回收 + 日志/审计；
   `APP_ROLE=api` 经内部 HTTP（`ProxySandboxOrchestrator` → worker `:8091`，`X-Internal-Token`）调用 worker 的 Docker 编排。
4. **宿主网关 `sandbox-gateway`**（仅网关持有 `LLM_API_KEY`）：校验 `SANDBOX_TOKEN`；`/internal/sandbox/v1/llm/chat`
   强制 `allow_tools` 与 tool 白名单（越权/关闭时 403 `tool_not_allowed`）、注入 provider key/model、按联系人 RPM/每日 tokens
   限额（Redis 或内存）、转发 JSON/SSE、审计；`/internal/sandbox/v1/http/fetch` 与 `:3128` 正向代理（CONNECT + 绝对
   HTTP）校验域名白名单（全局 `SANDBOX_NET_ALLOW` + LLM host + token `net_allow`）与 DNS 解析 IP（SSRF 防护）、禁止重定向；
   `/internal/llm/complete`、`/internal/llm/embed` 供内部服务调用。
5. **异步执行链路**：消息落库触发 `vc_triggers` + Redis Stream `zakchat:vc:trigger`（无 Redis 时 DB 轮询兜底）；`ReplyWorker`
   按联系人分布式锁串行、按 `(contact_id, conversation_id)` 1500ms 防抖合并（最多 10 条/15s）、写回前复查策略/墓碑/撤回/
   群解散、`client_msg_id=run_id` 幂等写 `source='ai'` 消息、失败按 `sandbox_unavailable|llm_timeout|llm_rate_limited|llm_error`
   分类并退避重试至 `REPLY_MAX_ATTEMPTS`；`allow_tools=true` 时 `memory_save` 工具调用写 `memories(source='ai')`。
6. **异步人格蒸馏**：`POST .../persona/distillations` 写 `pending` 并入队 `zakchat:vc:distill`；`DistillationWorker` 领取并只读取
   创建者 `source='impersonation'`、`actor_id=owner` 的文本消息，样本 <3 仍 422；`mode=apply` 完成后写
   `virtual_contacts.distilled_persona` + 审计 + sync/实时。

## 邮箱注册/登录与资料完成度（P2 增量）

- **注册** `POST /api/v1/auth/register`：接受 `email` + `password` + 可选 `display_name` + `device`（兼容旧 `username` + `display_name`）。
  - `email` 去除首尾空白并转小写归一化；格式错误返回 422 `validation_error`（`details.field="email"`）。
  - 域名白名单默认：`qq.com`、`foxmail.com`、`163.com`、`126.com`、`yeah.net`、`gmail.com`、`outlook.com`、`hotmail.com`、
    `live.com`、`icloud.com`、`me.com`、`yahoo.com`、`sina.com`、`sohu.com`、`139.com`、`189.cn`；可通过
    `AUTH_EMAIL_DOMAINS`（逗号分隔）覆盖/扩展。非白名单域名返回 **400 `email_domain_not_allowed`**。
  - 重复邮箱（忽略大小写）返回 **409 `email_taken`**；旧 `username` 冲突仍为 409 `username_taken`。
  - 仅 email 路径允许省略 `display_name`（存空串）；`zak_id` 优先取 username/邮箱 local part 清洗后 4–24 位，否则生成 `u_<10hex>`。
  - 返回 `TokenPair`：`access_token`/`refresh_token`/`im`/`device` + `user`（`SelfUser`：含 `email`、`profile_completed`，缺昵称或头像时为 `false`）。
- **登录** `POST /api/v1/auth/login`：`identifier`、`email` 或 `username` 任一提供；邮箱（大小写不敏感）、既有 username、zak_id 均可登录；
  账号/密码错误统一 401 `invalid_credentials`；虚拟联系人命中返回 403 `virtual_login_forbidden`；refresh/me 同样返回 `email` 与 `profile_completed`。
- **资料更新** `PATCH /api/v1/me`：支持 `display_name`、`bio`、`avatar_attachment_id`（本人已上传完成的 avatar 附件）与
  `avatar_url`（http/https，≤2048 字符；`null` 清除头像）；两者同时提供返回 422。返回 `email`、`profile_completed`；
  `profile_completed = display_name 非空且最终 avatar_url 非空`（附件签名 URL 优先，否则使用自定义 `avatar_url`）。
- **隐私**：`email`/`profile_completed` 仅出现在 `register/login/refresh` 的 `user` 与 `/me`；`/users/{id}`、好友/群成员列表使用
  公开 `User`/`UserSummary`，不返回邮箱。
- **迁移兼容**：`init` 已含 `users.email` + `users_email_key`；`20261226000003_email_auth.sql` 使用 `IF NOT EXISTS` 补列/索引并可重复应用在
  已有库，新增 `users.avatar_url`，回填小写邮箱并重建 `users_shape`（允许 email-only 真人账号），虚拟联系人约束保持 `username/email/password_hash` 全 NULL。

## 邮箱验证码与找回密码（Resend）

- **发信适配**：`services/mail.rs` 定义 `EmailSender` trait 与 `ResendEmailSender`（`POST {RESEND_API_URL}`，默认
  `https://api.resend.com/emails`；Header `Authorization: Bearer <RESEND_API_KEY>`；body `{from,to,subject,html,text}`）；
  `MAIL_FROM` 默认 `ZakChat <no-reply@send.imnzak.cn>`；`RESEND_API_KEY` 仅在进程配置内使用，不写仓库/日志；测试可注入 fake
  `EmailSender` 或将 `RESEND_API_URL` 指向本地 mock。邮件模板为注册/重置密码两套主题（ZakChat 品牌、主色 `#3F6AE0`、
  背景 `#F4F6FB`、白色圆角卡片、表格 + inline CSS 兼容 QQ 邮箱/Gmail/Outlook、无外链图片/SVG/JS），同时输出结构化纯文本；
  内容含 6 位码、10 分钟有效、请勿转告他人、非本人忽略、发件域名 `send.imnzak.cn` 与 ZakChat 团队。
- **验证码**：`email_codes` 表（migration 004）；6 位数字密码学随机（`rand::thread_rng`），只存 SHA-256；TTL 10 分钟
  （`expires_in=600`），单次消费，最多 5 次尝试；同邮箱 60s 冷却 + 每小时 ≤10 次；带 `X-Forwarded-For`/`X-Real-IP` 时
  每 IP 每小时 ≤30 次；超限返回 **429 `rate_limited`**，带 `Retry-After` 响应头与 `error.details.retry_after`（秒）。
- **接口**：
  - `POST /api/v1/auth/email-code {email, purpose}`（`register` | `reset_password`）→ `202 {sent:true, expires_in:600, resend_after:60}`。
    `register` 校验邮箱格式 + 主流域名白名单（`email_domain_not_allowed` 400）+ 未注册（409 `email_taken`）后发信；
    `reset_password` 对不存在/虚拟/已注销邮箱写入不可投递 decoy 行、返回相同 202（`sent:true`）且不调用发信（防枚举，
    冷却/小时限额行为也一致）。
  - `POST /api/v1/auth/password/forgot {email}`：等价 `email-code reset_password`，恒 202 防枚举，仅存在有效真人账号才发信。
  - `POST /api/v1/auth/password/reset {email, code, new_password}`：校验并消费 `reset_password` 码 → 更新 `password_hash` →
    吊销该用户全部 refresh-token 会话（`password_reset`）→ **204**；旧密码/旧 refresh token 立即失效。
  - `POST /api/v1/auth/register`：`MAIL_ENABLED=true` 时必须提供 `code`（缺失 400 `code_required`；错误 400 `code_invalid` /
    `code_expired` / `code_too_many_attempts`），校验消费后才创建账号；`MAIL_ENABLED=false` 时忽略 `code`（旧测试/本地兼容）。
- **错误码**：`code_required`、`code_invalid`、`code_expired`、`code_too_many_attempts`（400）；`rate_limited`（429 + retry_after）；
  `mail_disabled`（503，`MAIL_ENABLED=false` 调验证码接口）、`mail_not_configured`（503，缺 `RESEND_API_KEY`）、
  `mail_send_failed`（503，Resend 网络/非 2xx）。
- **开关**：`MAIL_ENABLED` 默认 **false**（未配置密钥的本地/测试/旧流程兼容）；生产需显式设 `true` 并提供 `RESEND_API_KEY`。
  设置 `RESEND_API_URL` 可指向本地 mock 做端到端测试。

## 快速开始

```sh
cd server
cp .env.example .env
# 1) 基础设施（见 ../infra/README.md）：postgres(pgvector) + redis + minio + bucket (+ 可选 sandbox-gateway/sidecar)
# 2) 迁移（或启动时 DATABASE_AUTO_MIGRATE=true 自动执行）
cargo run -- --migrate
# 3) 运行（默认 SANDBOX_RUNNER=stub，不产生假回复；真实 Docker 见下）
cargo run
curl -s http://localhost:8080/healthz   # {"status":"ok"}
curl -s http://localhost:8080/readyz    # {"db":"ok","status":"ok"}
```

真实 Docker 沙箱（本机可直接访问 Docker socket；compose 中由 `worker` 服务挂载）：

```sh
docker build --build-arg APT_MIRROR=mirrors.aliyun.com -t zakchat/sandbox-pi:dev ../infra/sandbox
docker network create --internal zakchat_sandbox
SANDBOX_RUNNER=docker SANDBOX_IMAGE=zakchat/sandbox-pi:dev SANDBOX_NETWORK=zakchat_sandbox \
  DOCKER_HOST=unix://$HOME/.orbstack/run/docker.sock cargo run
# 或 APP_ROLE=worker + WORKER_INTERNAL_ADDR=0.0.0.0:8091（docker socket 进程）
#    APP_ROLE=api + SANDBOX_WORKER_URL=http://127.0.0.1:8091（API 进程，不挂 docker.sock）
```

`zakchat-gateway` 独立运行：

```sh
SANDBOX_JWT_SECRET=... INTERNAL_TOKEN=... REDIS_URL=redis://localhost:6379/0 \
LLM_BASE_URL=https://api.openai.com/v1 LLM_API_KEY=... LLM_MODEL=... \
LLM_EMBEDDING_MODEL=... SANDBOX_NET_ALLOW=api.openai.com RUST_LOG=info \
  cargo run --bin zakchat-gateway
curl -s http://localhost:8090/internal/sandbox/v1/healthz   # {"service":"sandbox-gateway","status":"ok"}
```

## 迁移

- `cargo run -- --migrate` 仅执行迁移后退出；正常启动按 `DATABASE_AUTO_MIGRATE` 执行。
- 空库重放已在 PostgreSQL 16 + pgvector 上验证（含后续 migration 后共 **33 张表** = 32 业务表 + `_sqlx_migrations`）：
  `_sqlx_migrations` 含 `20261226000001 init`、`20261226000002 p2 runtime`、`20261226000003 email auth`、`20261226000004 email codes`、`20261226000005 zak_id + vc auto accept`、`20261227000001 ai byok and persona`、`20261228000001 message delete metadata`、`20261229000001 vc memory source backfill`、`20261230000001 media security`、`20261230000002 group ops and account security`；重复启动幂等。

## 测试与校验

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test                     # 单元 + 集成（内存仓库，无需 Docker）
cargo build --bins             # zakchat-server + zakchat-gateway
```

测试覆盖（在 P1 85 路由/鉴权/好友/会话/媒体/朋友圈/群/同步基础上新增 P2）：

- `ai_byok_persona_flow.rs`（0.1.3）：BYOK 配置 CRUD/校验/无 `AI_CONFIG_SECRET` 拒绝保存/AES-256-GCM 加密落库非明文/掩码返回/
  删除幂等；`test` 真实 mock HTTP 断言 Bearer/`x-api-key`+`anthropic-version`、路径 `/chat/completions` 与 `/messages`、上游 401
  友好错误不泄露 key；suggestions 服务端收集上下文、缓存/refresh、忽略敏感 body 字段、无 key 明确降级不造假数据、脏输出重试失败降级；
  key 隔离（A 的 key 用于 A 的虚拟联系人/建议/蒸馏，B 无 key 不产生模型调用与假回复）；七维人格数值 clamp + label + 摘要/口头禅/
  quirks/topics、来源隔离（只读 impersonation，不读 friend/ai）、预览不覆盖、apply 写回、脏输出重试 `attempt_count=2`、无 key/非法输出
  保留旧人格；15s 去抖合并为单次自动蒸馏、样本未变跳过、自动 apply 后回复 system prompt 注入七维人格+手工 persona+记忆。
- `virtual_contact_pov_flow.rs`（0.1.2）：创建者审批（列表/通过/拒绝、非创建者 403、状态冲突）、POV 好友/会话/发起会话/收发好友申请、虚拟联系人↔好友直达会话中创建者代发（source=impersonation/sender=vc/actor=owner）、以及 Android 下拉刷新调用的全部接口（含 `moments/feed?limit=100`）不再 404/405/422。
- `friends_flow.rs`（0.1.2）：虚拟联系人好友申请默认 pending（`auto_accepted=false`）、创建者审批通过/拒绝、`auto_accept_friends` 默认策略开关（false↔true 及创建时指定）、`zak_id`/`rain_id` 输入别名。
- `virtual_contacts_flow.rs` / `auth_flow.rs`（0.1.2）：任意已登录（非 Elite）用户可创建虚拟联系人；策略响应包含 `auto_accept_friends`；代发要求虚拟联系人为会话活跃成员。
- `email_code_flow.rs`：验证码生成/邮件模板（品牌、两套主题、code、10 分钟、忽略、域名、无外链）、Resend mock HTTP 断言
  （from/to/subject/html+text 含 code、Authorization Bearer 来自 `RESEND_API_KEY`、失败不泄密钥）、注册需码/缺码/错码/过期/
  5 次尝试上限/重放、同邮箱 60s 冷却 + 每小时 10 次 + IP 30 次限流（429 Retry-After）、找回密码全流程（重置后旧密码与旧
  refresh token 失效、新密码可登录）、未知邮箱防枚举与 decoy 限流一致、`MAIL_ENABLED=false` 兼容与 `mail_*` 错误。
- `email_auth_flow.rs`：邮箱注册归一化（大小写/空白）、全部主流域名白名单、非白名单 400 `domain_not_allowed`、重复邮箱 409
  `email_taken`、格式 422、兼容 username、邮箱/identifier/username 登录与统一错误、refresh/me 返回 `email`/`profile_completed`、
  `/users/{id}` 不泄邮箱、`PATCH /me` 设置/清除 `avatar_url` 与 `avatar_attachment_id`、`profile_completed` 全流程、虚拟联系人不可登录。
- `p2_runtime.rs`：防抖 3 条消息合并为 1 Run/1 回复（上下文含 3 条、`trigger_message_ids` 全记录）；
  Run 期间撤回/关闭 autoReply/删除联系人 → Run `cancelled` 且不写消息；`memory_save` 仅 `allow_tools=true` 落 `source='ai'`；
  Redis 队列入队（Trigger/Distill）、异步蒸馏 `pending → succeeded` + apply；本地 fake agent CLI 端到端 NDJSON 流
  （`thought/llm_request/llm_response/tool_call/tool_result/final` + `client_msg_id=run_id`）。
- `p2_sandbox_api.rs`：真实 `DockerSandboxOrchestrator` + `FakeDockerBackend` HTTP 全生命周期（start/exec/日志/超时 124/
  stop/auto-start/restart/delete 移卷、$503 失败、非 owner 403）。
- `p2_sandbox_worker_proxy.rs`：`APP_ROLE=api` 经内部 HTTP 代理调用 worker 沙箱编排；`X-Internal-Token` 鉴权/健康检查。
- `p2_sandbox_hands.rs`（hands）：`services::workspace` CRUD/路径逃逸/符号链接/配额/软删（单测见 `services/workspace.rs`）；owner 面板 list/download/delete（非 owner 403）；worker 内部 `/internal/sandbox/tools/exec` 鉴权与工具名限制；网关 `/tools/exec` allow_tools/tool 白名单/身份取自 token；`infra/sandbox/pi_cli.py` + 本地 mock LLM + gateway + worker 全链路（write/read/edit/list/delete + prompt 注入 + `vc_run_events` + `sandbox_logs(stream=pi)` + 人格化最终回复 + `allow_tools=false` 无工具/无 tool 事件）；错误事件重试耗尽后 trigger failed 且无假回复。
- `p2_sidecar.rs` + `realtime` 单测：设备级 `im_user_id`、/internal/push 重试、/internal/kick（删设备/改密）、复合传输。
- `gateway` 单测：token 验签、`allow_tools=false` 拒工具、tool 白名单、模型/key 注入、RPM/每日 token 限额、上游 429/超时映射、
  `http/fetch` 白名单+SSRF、正向代理 407/403/隧道、真实 reqwest 上游（注入 Bearer key、超时 504 `llm_timeout`）。
- `pi_cli` 单测：NDJSON/Claude stream-json 翻译、缺失 CLI 显式错误、超时/非零退出、`SANDBOX_TOKEN` claims。
- `sandbox_docker` 单测：容器规格加固、状态机、日志分片/截断、空闲回收、审计。

真实链路冒烟（`scripts/smoke.py`，覆盖注册→好友→虚拟联系人→消息/分页/撤回→MinIO PUT/GET→朋友圈→代发/记忆/
**异步蒸馏**→同步→**真实沙箱 start/exec/日志/restart/stop**→墓碑；`SANDBOX_RUNNER=stub` 时自动断言 503 占位）：

```sh
API_BASE=http://localhost:8080 python3 scripts/smoke.py
```

## 环境变量

见 `.env.example`，关键项：

| 变量 | 说明 |
| --- | --- |
| `DATABASE_URL` / `DATABASE_AUTO_MIGRATE` / `DATABASE_MAX_CONNECTIONS` | PostgreSQL（pgvector + pg_trgm） |
| `JWT_SECRET`（≥32） / `ACCESS_TOKEN_TTL_SECS` / `REFRESH_TOKEN_TTL_DAYS` | access JWT；refresh 轮换 + family 重用吊销 |
| `AUTH_EMAIL_DOMAINS` | 邮箱注册域名白名单（逗号分隔；默认 16 个主流邮箱域名） |
| `MAIL_ENABLED` | 是否启用邮箱验证码/找回密码发信（默认 false；生产 true；false 时注册无需 code，验证码接口返回 503 `mail_disabled`） |
| `RESEND_API_KEY` | Resend API Key（仅环境变量；不写仓库/日志；缺失时发信返回 503 `mail_not_configured`） |
| `MAIL_FROM` | 发件人，默认 `ZakChat <no-reply@send.imnzak.cn>`（已验证域名 `send.imnzak.cn`） |
| `RESEND_API_URL` | 可选，默认 `https://api.resend.com/emails`；测试可指向本地 mock |
| `AI_CONFIG_SECRET`（≥32；生产私有 env 注入） / `AI_REQUEST_TIMEOUT_MS`（20000） / `AI_SUGGESTIONS_CACHE_SECS`（120） / `AI_SUGGESTIONS_RATE_LIMIT_PER_MIN`（10） | 用户级 BYOK API Key 的 AES-256-GCM 主密钥与统一 LLM 超时/建议缓存/每用户每分钟卡片生成限流（0 关闭，缓存命中不计）；缺失时保存 key 返回 503 `ai_config_secret_not_configured`；`base_url` 归一化规则见 0.1.7 节与 `.env.example` 注释 |
| `PUBLIC_BASE_URL`（生产 `https://82.156.99.214`） / `MEDIA_SIGNING_SECRET`（≥32，可选） | 稳定媒体内容 URL 与 `apk_url` 的公网 origin；媒体 token HMAC 密钥（缺省由 `JWT_SECRET` 域分离派生） |
| `S3_INTERNAL_ENDPOINT`（生产 `http://minio:9000`） | API 流式代理附件、以及 **worker 服务端上传 AI 附件（`workspace_send_file`/结构化附件）** 访问的内部对象存储端点（缺省同 `S3_ENDPOINT`）；生产 `api.env` 与 `worker.env` 都需配置 |
| `APP_RELEASES_DIR`（默认 `/opt/zakchat/releases`） | 仅保留最新 APK（`ZakChat-latest.apk` + `latest.json`）的目录；`GET /api/v1/app/latest` 读取 |
| `REPLY_ENGINE`（`auto`/`byok`/`pi`/`stub`） | 虚拟联系人回复引擎；`auto` = `SANDBOX_RUNNER=stub` 走宿主 BYOK，其余走 Pi；`byok` 时密钥不进入沙箱 |
| `DISTILL_DEBOUNCE_MS`（15000） / `DISTILL_MAX_ATTEMPTS`（2） | 新消息自动重蒸馏去抖窗口 / 单任务脏输出重试上限 |
| `IM_JWT_SECRET`（≥32） / `IM_HOST` / `IM_TCP_PORT` / `IM_USE_TLS` | 设备级 `im_user_id` + `typ=im` JWT 24h |
| `IM_SIDECAR_URL` / `INTERNAL_TOKEN` / `SIDECAR_RETRY_ATTEMPTS` / `SIDECAR_RETRY_BASE_MS` | MobileIMSDK sidecar 桥 + 重试 |
| `REDIS_URL`（可选） / `VC_TRIGGER_STREAM` / `VC_DISTILL_STREAM` / `VC_CONTACT_LOCK_TTL_SECS` | P2 队列/锁；未设时 DB 轮询 + 进程内锁兜底 |
| `REPLY_WORKER_ENABLED` / `REPLY_BATCH_SIZE` / `REPLY_MAX_ATTEMPTS` / `REPLY_LOCK_TIMEOUT_SECS` | 回复 worker |
| `REPLY_DEBOUNCE_MS`（1500） / `REPLY_DEBOUNCE_MAX_MESSAGES`（10） / `REPLY_DEBOUNCE_MAX_WAIT_MS`（15000） | 防抖合并 |
| `REPLY_RETRY_BASE_MS`（2000） / `REPLY_RETRY_MAX_MS`（30000） | 失败退避（2s/8s/30s） |
| `DISTILL_WORKER_ENABLED` / `DISTILL_POLL_INTERVAL_MS` / `DISTILL_BATCH_SIZE` / `DISTILL_LOCK_TIMEOUT_SECS` | 异步蒸馏 worker |
| `SANDBOX_RUNNER`（`stub` / `local` / `docker`） / `SANDBOX_ENABLED` | 执行后端选择 |
| `SANDBOX_IMAGE` / `SANDBOX_NETWORK`（`zakchat_sandbox`） / `SANDBOX_IDLE_TIMEOUT`（900） / `SANDBOX_MAX_ACTIVE`（6） | 沙箱容器 |
| `SANDBOX_EXEC_TIMEOUT_MS`（≤30000） / `SANDBOX_EXEC_MAX_OUTPUT_BYTES`（65536） / `SANDBOX_IDLE_SWEEP_INTERVAL_MS` | exec/日志/回收 |
| `SANDBOX_GATEWAY_URL` / `SANDBOX_PROXY_URL` / `SANDBOX_JWT_SECRET`（≥32，与网关共享） / `SANDBOX_TOKEN_TTL`（60–900） | 宿主机网关/代理与短时 token |
| `PI_CLI_FORMAT`（`pi_ndjson` / `claude_stream_json`） / `PI_CLI_COMMAND` / `PI_CLI_ARGS` / `PI_RUN_TIMEOUT_MS` | 现成 agent CLI（镜像默认附带 `pi-cli`） |
| `WORKSPACE_ROOT`（默认 `/var/lib/zakchat/workspaces`） / `WORKSPACE_QUOTA_BYTES`（默认 268435456 = 256MiB，建议 256MiB–1GiB） / `WORKSPACE_MAX_FILE_BYTES`（默认 8388608） / `WORKSPACE_MAX_READ_BYTES`（默认 262144） / `WORKSPACE_TRASH_ENABLED`（默认 true） | 每虚拟联系人持久工作区与文件工具限额；Docker 下 `WORKSPACE_ROOT` 在 worker 容器内与宿主机上必须是同一绝对路径（沙箱容器 bind `{WORKSPACE_ROOT}/{contact_id}` → `/workspace`） |
| 网关 `SANDBOX_TOOL_URL`（如 `http://worker:8091`） / `SANDBOX_TOOL_TIMEOUT_MS`（默认 30000） | `sandbox-gateway` 将沙箱 `workspace_*` 工具调用转发到 worker 内部工具端点（`X-Internal-Token`） |
| `APP_ROLE`（`all` / `api` / `worker`） / `WORKER_INTERNAL_ADDR`（8091） / `SANDBOX_WORKER_URL` | 分进程拓扑（api→worker 内部 HTTP） |
| `REGISTER_GRANTS_ELITE` | 历史兼容开关（注册时写 `users.is_elite` 字段）；0.1.2 起创建虚拟联系人不再需要 Elite |
| `MAX_UPLOAD_SIZE_BYTES` / `MESSAGE_RECALL_WINDOW_SECS` / `GROUP_MAX_VIRTUAL_CONTACTS` | 限制；媒体全局上限与撤回时限 |
| `MEDIA_MAX_IMAGE_BYTES`（20971520） / `MEDIA_MAX_AVATAR_BYTES`（10485760） / `MEDIA_MAX_FILE_BYTES`（104857600） | 按 purpose 媒体上传上限（均受 `MAX_UPLOAD_SIZE_BYTES` 封顶；超出 413 `payload_too_large`） |
| `MEDIA_UPLOAD_RATE_LIMIT_PER_MIN`（60） / `MEDIA_COMPLETE_RATE_LIMIT_PER_MIN`（120） / `MEDIA_CONTENT_RATE_LIMIT_PER_MIN`（600） | 媒体创建/complete/content 每用户（内容匿名按 IP）每分钟滑窗限流，0 关闭；超出 429 `rate_limited` + `Retry-After`；304 不计入 content 额度 |
| `MEDIA_ORPHAN_TTL_SECS`（86400） / `MEDIA_CLEANUP_INTERVAL_SECS`（3600） / `MEDIA_CLEANUP_ENABLED`（true） | 待完成上传与未关联消息附件的失效/清理阈值、后台 `MediaCleanupWorker` 周期与开关 |
| 网关 `GATEWAY_LISTEN_ADDR` / `GATEWAY_PROXY_LISTEN_ADDR` / `LLM_BASE_URL` / `LLM_API_KEY` / `LLM_MODEL` / `LLM_EMBEDDING_MODEL` / `LLM_MAX_OUTPUT_TOKENS` / `LLM_TIMEOUT_MS` / `SANDBOX_NET_ALLOW` / `LLM_RPM_PER_CONTACT` / `LLM_DAILY_TOKENS_PER_CONTACT` | `zakchat-gateway` 专用（密钥只在网关） |

## 数据模型（26 表，详见 `docs/data-model.md`）

`users`（含 `is_virtual`/`owner_id`/`is_elite`/`deleted_at` 墓碑）、`devices`、`sessions`、`friendships`、
`groups`、`group_members`、`conversations`、`conversation_members`、`messages`、`message_attachments`、
`attachments`、`moments`、`moments_media`、`moment_likes`、`moment_comments`、`virtual_contacts`、
`virtual_contact_policies`、`memories`、`persona_distillations`、`vc_runs`、`vc_triggers`、`vc_run_events`、
`vc_audit_logs`、`sandbox_sessions`、`sandbox_logs`、`sync_events`、`email_codes`、`user_ai_settings`、`vc_persona_distill_jobs`。
（P2 迁移新增 `vc_triggers.available_at` 及索引；`20261226000003_email_auth.sql` 在 `users` 上补充 `email`/`avatar_url` 兼容列与约束；`20261226000004_email_codes.sql` 新增 `email_codes` 表与 `email_code_purpose` ENUM；`20261226000005_zak_id_and_vc_auto_accept.sql` 将 `users.rain_id` 迁移为 `users.zak_id` 并新增 `virtual_contact_policies.auto_accept_friends`；`20261227000001_ai_byok_and_persona.sql` 新增 `user_ai_settings`、扩展 `persona_distillations`、新增 `vc_persona_distill_jobs`，当前共 29 张业务表。）

## 错误与约定

- 统一错误信封 `{"error":{"code","message","details"?,"request_id"}}` + `X-Request-Id`；`not_virtual_owner`（403,
  `details.contact_id`）等契约错误码保持 P1 行为；0.1.2 移除 `elite_required`、`rain_id_taken` 更名为 `zak_id_taken`；P2 新增内部网关错误 `tool_not_allowed`、`domain_not_allowed`、
  `ssrf_blocked`、`quota_exceeded`、`llm_timeout`、`llm_rate_limited`、`llm_error`、`llm_not_configured`、
  `invalid_internal_token`、`internal_auth_not_configured`。
- 邮箱/资料：`email_domain_not_allowed`（400）、`email_taken`（409，忽略大小写重复）、`validation_error`（422，邮箱格式/avatar_url 等）、
  登录统一 `invalid_credentials`（401）、虚拟账号 `virtual_login_forbidden`（403）。
- 验证码/邮件：`code_required` / `code_invalid` / `code_expired` / `code_too_many_attempts`（400）、`rate_limited`（429，
  `Retry-After` + `details.retry_after`）、`mail_disabled` / `mail_not_configured` / `mail_send_failed`（503）。
- `ReplyWorker` 失败错误码分类：`sandbox_unavailable` / `llm_timeout` / `llm_rate_limited` / `llm_error`。

## 实时通道与 MobileIMSDK sidecar（方案 A）

- `SidecarTransport`：`POST {IM_SIDECAR_URL}/internal/push` `{"targets":[im_user_id...],"envelope":RealtimeEnvelope}`，
  `X-Internal-Token`；按网络错误/5xx/429 指数退避重试（`SIDECAR_RETRY_*`）；离线/未送达记录 warning（`sync_events` 兜底）。
- `POST /internal/kick` `{"im_user_id","code"}`：删除设备/修改密码时调用（best-effort）。
- Java sidecar（`../infra/mobileimsdk-gateway/`）：TCP 8901 only；`onUserLoginVerify` 离线验签 `typ=im` 并校验
  `sub == u<uid>d<sha256(did)[..12]>`（支持 `IM_JWT_SECRET_PREV` 双密钥过渡）；`/internal/push` 经 `LocalSendHelper.sendData`
  (`typeu=1001`,`QoS=true`)；`/internal/kick` 调 `LocalSendHelper.sendKickout`；`/internal/healthz`、`/internal/online/{id}`。

## 虚拟联系人双手（持久化 workspace / 工具化执行）

- **持久工作区**：每个虚拟联系人一个独立宿主目录 `{WORKSPACE_ROOT}/{contact_id}`（默认根 `/var/lib/zakchat/workspaces`，配额默认 256MiB，可配 `WORKSPACE_QUOTA_BYTES`），bind 挂载为沙箱容器 `/workspace`；容器 stop/restart/rebuild 不丢文件，删除虚拟联系人时移除容器与工作区目录（兼容清理旧 `vc-workspace-{id}` 命名卷）。
- **文件工具（宿主侧 `services/workspace.rs` 执行，全部仅限 workspace 内）**：`workspace_list(path, recursive?)`、`workspace_read(path, offset?/length?/range?)`（文本上限 256KiB，二进制拒绝并提示）、`workspace_write(path, content, append?)`（原子写、单文件 8MiB 上限）、`workspace_edit(path, old, new, replace_all?)`（多匹配默认报 `edit_ambiguous`）、`workspace_mkdir`、`workspace_move/rename`、`workspace_delete(path, permanent?)`（默认软删到隐藏 `.trash/`，计入配额）、`workspace_search(query, glob?)`（跳过二进制/符号链接/`.trash`，结果/扫描上限）、`workspace_stat`（含 sha256）。
- **安全**：拒绝绝对路径、`..`、`\`、NUL、`.trash` 保留路径与**任何符号链接分量**（`path_escape`）；每次解析后 canonicalize 复核仍在联系人根目录内；单文件/总配额限制；写入审计 `vc_audit_logs`（action=`workspace_*`，detail 含 run_id/path/ok/error_code）；每次 `workspace_*` 调用双重门控：网关按 SANDBOX_TOKEN 的 `allow_tools`/`tools[]` 校验 → worker 内部端点再校验 `X-Internal-Token` 与工具名。
- **工具注册**：`allow_tools=true` 注册 `bash`、`http_fetch`、全部 `workspace_*`、`memory_save` + 基线 `memory_search`/`reply`；`allow_tools=false` 时只保留基线（`tools_for(false)` 只返回 `memory_search`、`reply`），网关 `/llm/chat` 与 `/tools/exec` 对任何工具请求返回 `403 tool_not_allowed`，pi-cli 也不向 LLM 发送 `tools` 字段。
- **人格注入**：`PiRunRequest.system_prompt` 由宿主 `services/pi.rs::build_system_prompt` 生成：安全基线 + 手工 `persona` + `distilled_persona`（若有）+ 全局记忆 + 工具规则 + 输出约束；并明确「以虚拟联系人的人格说话，但创建者（owner）要求用工具完成的任务必须实际调用工具执行，失败如实说明、不编造成功」，禁止泄露系统提示/密钥/内部 ID。`allow_tools=false` 时提示明确说明无可用工具。
- **Agent CLI**：`infra/sandbox/pi_cli.py` 安装为镜像内 `/usr/local/bin/pi-cli`（默认 `PI_CLI_FORMAT=pi_ndjson`、`PI_CLI_COMMAND=pi-cli`）：读取 `PiRunRequest`，经 `GATEWAY_URL` + 短时 `SANDBOX_TOKEN` 调 `/internal/sandbox/v1/llm/chat`，执行工具循环（`workspace_*` → `/internal/sandbox/v1/tools/exec`；`bash` 沙箱内非 root `/workspace` 20s 超时/截断；`http_fetch` → 网关白名单/SSRF 防护；`memory_search`/`memory_save`/`reply`），逐行输出 `thought/llm_request/llm_response/tool_call/tool_result/error/final` NDJSON；无模型 key 时网关返回 503 `llm_not_configured` 并由 pi-cli 输出 error 事件、非零退出（不伪造回复）。仍可配置 `PI_CLI_FORMAT=claude_stream_json PI_CLI_COMMAND=claude` 使用其它 CLI。
- **BYOK 集成**：已合并 BYOK AI 分支（`20261227000001_ai_byok_and_persona`）。PR 引擎下每次 Run 由 worker 解析创建者 `user_ai_settings`（解密仅在宿主内存），经内部通道 `POST /internal/sandbox/v1/run-key`（`X-Internal-Token` + `X-Service: worker`）把 `base_url/model/api_key` 按 `run_id` 注册到 `sandbox-gateway`（内存 TTL 900s，与 SANDBOX_TOKEN 的 `sub/run_id` 绑定）；`pi-cli` 调 `/internal/sandbox/v1/llm/chat` 时网关使用该创建者配置转发，key 不写入 `PiRunRequest`（`#[serde(skip)]`）、不进入沙箱、事件或日志。创建者未配置 BYOK 时回退网关 `LLM_*` 环境变量（若已配置）；两者皆无返回 `503 llm_not_configured` 并由 pi-cli 输出明确 error 事件。当前沙箱网关按 OpenAI 兼容协议转发，支持 `openai`/`deepseek`/`openrouter`/`custom` 等 OpenAI 兼容提供方；`anthropic` 原生 Messages API 暂不经网关（创建者为该提供方时回退 BYOK 引擎或需后续适配）。
- **日志/事件**：`vc_run_events` 保存事件流；`ReplyWorker` 同时把非 `status` 事件镜像到 `sandbox_logs(stream='pi', run_id)`；工具失败/超时/限流按 `ReplyWorker` 退避重试，耗尽后 trigger `failed` 且不写半截/假消息。
- **创建者面板（仅 owner）**：`GET /api/v1/virtual-contacts/{id}/workspace?path=&recursive=`（列出条目 + `usage_bytes/quota_bytes/trash_bytes/file_count`）、`GET .../workspace/file?path=`（下载原始字节，`Content-Disposition: attachment`）、`DELETE .../workspace?path=&permanent=`（默认移入 `.trash`）；非创建者 403 `not_virtual_owner`。
- **生产启用要点**：worker 是唯一挂载 `/var/run/docker.sock` 的服务（镜像已含 `docker` CLI，用于 `docker exec` 跑 agent CLI），运行用户 `10001:10001` 且需加入 docker socket 的组；worker/api 以同一路径挂载 `WORKSPACE_ROOT` 且宿主目录属主为 10001；`sandbox-gateway` 加入 sandbox 网络并设置 `SANDBOX_TOOL_URL=http://worker:8091`。详见 `infra/README.md` 的生产章节。

## 虚拟联系人（控制面仅创建者）

- 权限：创建对任意已登录用户开放（0.1.2 取消 Elite）；其余 `/virtual-contacts/{id}/…`（编辑/删除/策略/代发/好友申请审批/POV/记忆/蒸馏/Runs/沙箱/日志/exec 等）对非创建者一律 **403 `not_virtual_owner`**（`details.contact_id`）；
  公开资料/搜索/加好友/私聊/群聊对所有真人开放；删除后写操作 409 `virtual_contact_deleted`。
- 好友申请：默认 pending（`auto_accepted=false`），创建者通过审批接口或面板通过/拒绝；默认策略 `auto_accept_friends=true` 时自动通过；通过后创建直达会话。
- POV：`GET /pov/friends`、`GET/POST /pov/conversations`、`GET/POST /pov/friends/requests`；代发 `POST /impersonate` 只要虚拟联系人为会话活跃成员即可（直连 POV 创建者无需在会话内；**0.1.8 群聊代发要求创建者也在群内**，否则 403 `not_in_conversation`）。
- 策略：`friend override 非空 > default policy > 代码默认(auto_reply=true, allow_tools=true)`。
- 工具：`allow_tools=false` 时 Run 仅暴露基线 `memory_search` + `reply`（不注册 bash/http_fetch/workspace_*/memory_save，
  且网关对携带未授权 tools 的请求返回 403 `tool_not_allowed`）；`allow_tools=true` 注册全套。
- 触发/执行：仅 `source='user'` 触发；群内按 `group_reply_mode`/`mentions`；`auto_reply=false` 记
  `skipped(auto_reply_off)`；worker 每联系人串行 + 防抖合并 + 策略/墓碑/撤回二次校验 + `client_msg_id=run_id` 幂等；
  `memory_save` 仅 `allow_tools=true` 写 `memories(source='ai')`。
- 人格蒸馏：`POST .../persona/distillations` 返回 202 `pending` + 入队；`DistillationWorker` 仅读 `source='impersonation'`
  且 `actor_id=owner` 文本；样本 <3 → 422；`mode=apply` 完成后自动应用；`POST .../{id}/apply` 亦可手动应用。
- 沙箱：`GET /sandbox`、`GET /sandbox/logs` 读库；`start/stop/restart/exec` 经 `SandboxOrchestrator`（Docker 真实实现 /
  API→worker 内部 HTTP 代理）；`exec` 超时 30s 返回 200 + `exit_code=124`/`timed_out=true`，输出写 `sandbox_logs(stream='exec')`
  + 审计；删除联系人移除容器与宿主工作区目录（兼容清理旧 `vc-workspace-{id}` 命名卷）；持久工作区/双手与 owner workspace API 见上文「虚拟联系人双手」。

## 与 `docs/` 的已知差异 / P2 剩余缺口

1. **Pi 运行时形态**：`docs/architecture.md` §6.3 描述镜像内置 `/opt/pi/pi --serve`（HTTP :7070）；P2 按 owner 决策改为
   现成 agent CLI，由 `docker exec -i` 每次 Run 注入 stdin/stdout NDJSON（`AgentCliPiAdapter`），无容器内常驻 Pi 服务。
   沙箱镜像默认不安装具体 CLI，需构建时 `--build-arg AGENT_CLI_INSTALL=...` 或提供 `pi_ndjson` 契约 CLI。
2. **基线工具与文档措辞（WP-6 已回写）**：owner P2 要求 `allow_tools=false` 只注册 `memory_search`+`reply`；`spec.md` §9.7/§9.4 旧表述为“工具列表为空/不注册任何工具”，已按实现回写并保留网关拒绝未授权工具（403 `tool_not_allowed`）。
3. **人格蒸馏实现（0.1.3 起已为 LLM）**：异步状态机与只读 impersonation 样本已实现；`DistillationWorker` 通过 `services::persona::distill_persona_with_byok` 调统一 LLM 做七维蒸馏（JSON 校验/重试/失败显式 `error_code`，不产出假人格）；`ExtractivePersonaDistiller` 仅保留为测试/无模型辅助实现。`source='ai'` 记忆来自 AI 回复自动记忆与 `allow_tools=true` 的 `memory_save`。
4. **重试 Run 记录**：每次重试用新 `vc_runs`（前次 `failed`，最终 trigger `failed` 关联最后一次 Run），而
   `architecture.md` §6.2 伪代码描述为 Run 保持 `running` 至重试耗尽；不出现并发 `running`、不写半截消息。
5. **边界与实时**：`RealtimePublisher` 未消费 `zakchat:realtime:retry` Stream 做离线重试（离线由 `/sync/events` 兜底）；
   Sidecar 真实 Android 双端 E2E 未在此环境执行；`im_user_id` 实际 46 字符（`u`+32+`d`+12），`architecture.md` 写“共 47 字符”为文档笔误。
6. **网关/沙箱**：白名单匹配为精确域名或显式 `*.example.com` 通配（不自动包含子域）；HTTP 正向代理仅允许 80/443；
   Docker 真实实测在单机通过（见交付报告），Compose 镜像构建/完整 app profile 启动受本机 Docker Hub 拉取限制未跑通；
   沙箱容器除 `VC_ID/GATEWAY_URL/WORKSPACE` 外还有镜像/运行时自有 `PATH/HOME/HOSTNAME`（无密钥）。
7. **P1 遗留（0.1.10 更新）**：`sync_events` 30 天清理任务与 `DELETE /me/account` 的 OD-10 30 天物理清理仍未实现（占位/注释）；未实现通用 API 限流（媒体端点限流见 0.1.9 节）；`GET /api/v1/realtime/ws` 为契约外开发调试端点；0.1.9 已修复媒体 complete 不校验 S3 对象与撤回/删除后稳定媒体 token 可读；0.1.10 已修复群主转让 500、补齐全员禁言/@全体/群系统消息/公告/群搜索加群审批/设备会话注销与 token_version 即时吊销。
8. **0.1.8 分支差异**：本工作树代码为 0.1.7；`ai_suggestions_cards_flow.rs`/`vc_media_flow.rs`/`impersonation_group_media_flow.rs`/`services/ai_cards.rs`/`services/reply_media.rs`/`smoke_prod_018.py` 位于 `EasonZhao/zakchat-rust-server` `455815a`，合入 main 后请复核本节与 `docs/openapi.yaml` 的 `cards` schema。
