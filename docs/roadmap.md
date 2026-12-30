# ZakChat 路线图与验收标准（P0–P3）

> 状态：Draft v1.1（2026-12-29，WP-6 按 0.1.7 实现与 gap 报告回写；0.1.8 服务端能力见 §10）｜关联：[spec.md](spec.md)、[architecture.md](architecture.md)、[data-model.md](data-model.md)、[openapi.yaml](openapi.yaml)、[mochi-components.md](mochi-components.md)
>
> 质量总纲（owner 两条硬约束，贯穿所有里程碑）：
> 1. **UI 100% 使用 mochi 官方现成组件**（`mochi-compose:0.7.1` + 同项目官方模块），不引入其它 UI 库、不自写组件；mochi 缺口（见 `mochi-components.md` §6）必须由 owner 决策，未决策前不实现或仅用系统能力。
> 2. **效果与动效验收 = mochi 官方 demo app**（`mochi-showcase` / `example` / 官方 demo APK）：逐页对照官方 demo 的组件用法、动效与完成度；优先直接复用官方 demo 的组件组合；每屏交付必须有并排对照记录（截图/录屏）。

## 1. 里程碑总览

| 里程碑 | 目标 | 主要交付物 | 出口标准（Gate） | 预估 |
|---|---|---|---|---|
| **P0** | 方案与契约冻结 | `docs/` 6 份文档；OpenAPI 3.1 契约；组件映射与缺口清单 | 6 份文档合入仓库；`openapi.yaml` 可解析、引用完整、`not_virtual_owner` 等错误码全覆盖；三条文档交叉引用与枚举一致；owner 认领待决策项；工作树干净 | 已完成（本次提交） |
| **P1** | 壳 + 组件 Showcase + Rust 骨架 | 可安装 Android APK（showcase 全组件 + 主壳 + 静态页壳）；Rust workspace（api/worker/gateway 骨架 + 迁移 + 测试）；dev compose；CI | APK 可装且通过 lint/无 Material3 门禁；showcase 覆盖 §2 全组件并逐项对照官方 demo 截图通过；`cargo test`/`clippy`/`fmt` 绿；空库重放 `server/migrations` 成功；`/healthz` `/readyz` 200 | 约 8–12 人日 |
| **P2** | 业务主线 + 虚拟联系人闭环 | 全部 REST 接口 + 同步/实时通道 + 沙箱编排（现成 agent CLI 经适配器接入）+ 网关 + Android 业务页面（主页卡片堆叠 `HomeCardDeck`/消息页/聊天/群/朋友圈/分享/虚拟面板；**G1 图片编辑器 0.1.6 已移除**） | `spec.md` §2–§9 验收条目自动化/手工可复现通过（含 §9.12 全 19 条 + 0.1.7/0.1.8 补充 20–23）；所有控制面接口非 owner 403 `not_virtual_owner`；虚拟联系人端到端（加好友→发消息→AI 回复→多端同一条）在 staging 跑通；主页卡堆/重排与消息页右上角切换验收通过；默认液态玻璃验收通过 | 约 29–41 人日 |
| **P3** | 联调、逐屏走查与发布候选 | staging（82.156.99.214）稳定运行；RC APK；逐屏走查报告（官方 demo 并排对照 + spec 验收）；已知问题清单 | 逐屏走查全部通过（§5）；P0/P1 级缺陷为 0；性能指标达标（§6）；安全边界检查通过；契约测试与回归通过；文档与实现一致 | 约 10–15 人日 |

依赖顺序：P0 → P1 → P2 → P3；P2 内部按 `mochi-components.md` §7 顺序推进（认证→会话/单聊→通讯录→群→分享→朋友圈→虚拟面板→设置），P2 后端可与 Android 并行（契约优先，mock server 可先用 `openapi.yaml`）。

## 2. 全局 Definition of Done（每个增量适用）

- **契约优先**：所有接口先对齐 `docs/openapi.yaml`；实现与契约不一致时先改契约（经评审）再改两端；`Error.code`、枚举、字段名不得漂移。
- **UI 合规**：① 无 `androidx.compose.material3.*`、无 `androidx.compose.material.icons.*`、无白名单外 UI 库；② 可复用控件全部来自 mochi；③ `./gradlew :app:lint`（含 mochi `Mochi*` lint）0 error；④ 新增 UI 组合与官方 demo 对应页并排对照截图/录屏存档（`docs/walkthrough/` 或 PR 附件，P3 汇总）。
- **质量**：Rust `cargo fmt --check`、`cargo clippy -- -D warnings`、`cargo test` 全绿；Android 单元测试 + 关键路径 UI 测试通过；不提交明文密钥（`.env` 不入库）；迁移可空库重放。
- **可观测**：新增接口带 `request_id` 日志；关键路径指标（消息、sync、trigger、run、sandbox）有计数器/直方图。
- **文档同步**：行为/字段/枚举变更同步更新 `docs/`。
- **提交**：小步提交、信息清晰；CI 必过。

## 3. P0：方案与契约（本次交付）

### 3.1 交付物

| 文件 | 内容 | 完成标准 |
|---|---|---|
| `docs/spec.md` | 产品规格：账号、好友、会话消息、群、朋友圈、媒体、虚拟联系人（统一/持久唯一/像真人/可控/创建管理/记忆蒸馏/沙箱/权限矩阵/触发规则/状态机/空异常态/验收）、控制面板、错误码、NFR、范围边界、待确认问题 | 每条 owner 原始需求可追溯；枚举/字段/错误码/接口路径与其余文档一致；含两条 owner 硬约束 |
| `docs/architecture.md` | ADR-001..013；实时通信 A/B/C 评估与推荐（MobileIMSDK 方案 A 已确认、时序图：发送/群广播/虚拟回复/离线推送/多端同步、风险）；local-first 同步策略；虚拟执行架构与权限矩阵；ADR-013 图片编辑器特批豁免（历史，**0.1.6 已移除**，`architecture.md` 待 owner 回写）；部署拓扑（82.156.99.214 / compose 服务清单 / 网关 / 网络 / 环境变量）；风险与回退 | 推荐明确；时序图覆盖五个场景；沙箱与密钥边界可据此实现；ADR-003 含回退方案 B 触发条件；owner 决策已回写 |
| `docs/data-model.md` | 26 张表 DDL（users/devices/sessions/friendships/groups/group_members/conversations/conversation_members/messages/message_attachments/attachments/moments/moments_media/moment_likes/moment_comments/virtual_contacts/virtual_contact_policies/memories/persona_distillations/vc_runs/vc_triggers/vc_run_events/vc_audit_logs/sandbox_sessions/sandbox_logs/sync_events）、ER 图、索引对照、约束、软删与保留、事务边界 | 表/列/枚举与 spec、openapi 对齐；每表有索引与软删策略；`memories.source` 为 ENUM(`manual`,`impersonation`,`ai`)；`users` 含 `is_virtual/owner_id/deleted_at` |
| `docs/openapi.yaml` | OpenAPI 3.1：**当前 93 paths / 121 operations**（Auth/Me/Users/Friends/Conversations/Messages/Groups/Moments/Media/VirtualContacts/Sync/AI/App；0.1.10 WP-1 新增 `/me/devices`、`/me/account`、`/groups/search`、`/groups/{id}/mute-all`、`/groups/{id}/join`、加群申请列表/审批、群公告列表/已读/统计），含策略、代发、记忆、蒸馏、Runs/思考日志、沙箱日志/exec/工作区、AI 配置与建议、`/app/latest`、`403 not_virtual_owner` 与统一错误结构（`qa/check_doc_drift.py` 动态解析） | YAML 可解析；所有 `$ref` 可解析；operationId 唯一；路径/错误码与 spec 一致；`/virtual-login` 403 `virtual_login_forbidden`、自动通过 200/201、403 `not_virtual_owner` 示例齐全 |
| `docs/mochi-components.md` | 100% mochi 组件总表（55 篇组件文档逐项映射）、逐屏 S01–S14/S16 组合与验收点、多图堆叠专题、G1 图片编辑 **0.1.6 已移除**（§3.1/S15 标记作废）、官方 demo 对齐验收、mochi 缺口 G1–G11 与 owner 决策（G1 已移除/OD-02 待决、G2=Coil 已决，G3–G11 待定）、P1/P2 实现顺序、§9 实际接入组件回写 | 每屏有「官方 demo 对照」与验收点；缺口单独列出且未默认自写；引用官方文档路径/ demo 页真实存在；owner 决策已回写 |
| `docs/roadmap.md` | 本文件：P0–P3 里程碑、DoD、逐阶段验收、测试策略、风险与待决策 | 每条验收可测试（命令/断言/指标）；含「对齐官方 demo」验收标准 |

### 3.2 P0 验收清单

- [x] 6 份文档位于 `docs/`，中文、可执行、字段/枚举/错误码/路径具体。
- [x] 三份入口文档（spec/architecture/data-model）均声明两条 owner 硬约束。
- [x] `openapi.yaml` 通过语法与 `$ref` 完整性检查（脚本校验：0 missing refs，0 duplicate operationId）。
- [x] 已核实外部事实（2026-12-26 通过 `gh api`）：mochi-compose README/组件文档/源码（0.7.1、minSdk 23、compileSdk 36、Kotlin 2.3、组件与 demo 页名）；MobileIMSDK 开源服务端（`ServerLauncher`/`ServerEventListener`/`LocalSendHelper`/`QoS4SendDaemonS2C`，TCP 8901）与 Android 客户端（`ClientCoreSDK`/`ChatBaseEvent`/`ChatMessageEvent`/`MessageQoSEvent`/`LocalDataSender`）；方案 C 候选许可（WuKongIM Apache-2.0、Centrifugo Apache-2.0、Tinode GPL-3.0）。
- [x] owner 已确认（2026-12-26；WP-6 回写）：**G1 图片编辑曾 = 方案 C**（mochi 外壳 + 自写 Compose Canvas 画布，仅 `editor/canvas/`），但 **0.1.6 已整体移除**（见 `spec.md` §8.3；是否恢复 OD-02）；**G2 = Coil 仅作非 UI 图片加载基础设施**；**MobileIMSDK 方案 A**（Android 官方 SDK + Java/Netty sidecar 仅作 S2C 唤醒，Rust REST+Postgres+游标为真相源）；**Pi 运行时 = 现成 agent CLI**（已落地 `infra/sandbox/pi_cli.py`/`AgentCliPiAdapter`）。
- [ ] 其余待确认项（`spec.md` §14.2）：embedding 维度/预算、mochi 其余缺口（G3/G4/G10 与 G5–G9/G11）、离线推送通道、MobileIMSDK TLS/端口细节、服务器/域名/证书、群规则、数据保留、OD-01..14；**Elite 已取消**（0.1.2，`is_elite` 仅字段兼容）。
- [x] 2026-12-26 owner 追加三项需求已写入 `spec.md`（§1/§5.1/§7.5/§12）、`mochi-components.md`（§0/§1/§4 S03/S04/S10/S16/§8）、本文件与 `architecture.md`（ADR-010）：默认液态玻璃（仅模拟器 SwiftShader 启动时回退）、主页 AI 建议五卡（空态/图标头像/无演示数据）、聊天+联系人合并为「消息」页（底部 Tab = 主页/消息/朋友圈/我的）。

## 4. P1：Android 壳 + 组件 Showcase（可装 APK）+ Rust 骨架 + 迁移 + 测试

### 4.1 Android 交付与验收

**交付**：`app/` Gradle 多模块工程（`core/{model,network,database,datastore,realtime,sync,ui}`、`feature/{auth,home,chats,chat,contacts,groups,moments,virtual,profile,settings,media,showcase}`、`app`）；根接线（`mochiEnableEdgeToEdge` + `MochiTheme(materials = mochiGlassMaterials(...))` + `ProvideMochiOverscroll` + `mochi-nav-typed` 导航 + 全局宿主）；S01 Showcase 全组件；S02–S05、S11、S14、S16 的静态/可交互壳：**底部 Tab = 主页 / 消息 / 朋友圈 / 我的**；**主页 S16 五卡空态（无演示数据；0.1.3 起实现为可重排卡堆 `HomeCardDeck`）**；**消息页 S04 标题栏右上角紧凑 `MochiSegmentedControl` 切换 聊天/联系人（0.1.7 实现回写；早期草稿曾拟标题栏下方）**；**默认液态玻璃**（仅模拟器 SwiftShader 不可用时启动时运行时回退）；可安装 `app-debug.apk`（CI artifact 或 `app/build/outputs/apk/debug/`）。

**验收标准（逐条可验证）**：

1. `./gradlew :app:assembleDebug` 成功；APK 可安装到 API 23 / API 29 / API 34 模拟器；`compileSdk 36`、`minSdk 23`、Kotlin 2.3、`mochi-compose:0.7.1` 生效（`./gradlew :app:dependencies | grep mochi` 可见）。
2. `./gradlew :app:lint` 通过（0 error，含 mochi `Mochi*` lint）；源码 grep 无 `androidx.compose.material3`、`androidx.compose.material.icons`、白名单外 UI 库依赖（门禁脚本实为 `qa/check_ui_policy.sh` 退出码 0；**G1 图片编辑器 0.1.6 已移除、无自写 Canvas 白名单**；Coil 仅允许作为 G2 非 UI 图片加载依赖）。
3. Showcase 页覆盖 `mochi-components.md` §2 表格全部组件（提交打勾清单，逐项可交互）；每个 demo 与官方 demo APK 对应页并排截图/录屏一致（记录在 PR 附件或 `docs/walkthrough/p1-showcase.md`）。
4. 深色/浅色、`LocalMochiReduceMotion`、API 23–28 玻璃回退、≥600dp NavigationRail、≥840dp `MochiListDetailScaffold` 验证通过。
5. 主壳：底部 Tab = 主页 / 消息 / 朋友圈 / 我的 可切换，未读/申请角标、双击回到顶部、Tab 切换动效对齐官方 `TabBarPage.kt`；**主页（S16）** 五卡默认顺序（智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制）均呈现空态（`MochiEmptyState`，头像只用 `MochiLucideIcon`/`MochiListIconTile` 而非文字，**不得出现任何演示数据**）；0.1.3 起实现为 `HomeCardDeck` 卡堆（划动轮转/展开/排序 Sheet 持久化，`HomeDeckRepository`）；**消息页（S04）** **标题栏右上角**紧凑 `MochiSegmentedControl`（聊天/联系人）切换，各自保留滚动/搜索位置，默认选中「聊天」；聊天页静态骨架（可输入 mock 文本但不发送）、长按菜单/回应条/附件 tray 展开与官方 `ComposerBarPage.kt` 录屏对照通过；分享页可打开并展示 `MochiShareSheet`（mock 预览/联系人/目标/动作）对照 `ShareSheetPage.kt` 通过。
6. 默认液态玻璃：根 `MochiTheme(materials = mochiGlassMaterials(...))`；真机与支持 GL 的模拟器上 Tab 栏、工具栏、菜单、Sheet、Dialog 呈现液态玻璃并与官方 demo 并排对照一致；**仅当运行时检测到模拟器 SwiftShader 不可用时**在启动时回退为非玻璃材质（集中 `core/ui` 一处、打印回退日志）；页面内无外观/玻璃分支；`LocalMochiReduceMotion`、低端真机回退按 mochi 自身 `MochiGraphics` 规则生效。
6. 无网络依赖可运行；深色/浅色切换无崩溃；`adb shell dumpsys` / 截图无布局溢出（横屏/平板）。

### 4.2 Rust 骨架 + 迁移 + 测试

**交付**：`server/` Cargo workspace：`zakchat-shared`、`zakchat-db`、`zakchat-core`、`zakchat-api`（axum）、`zakchat-realtime`、`zakchat-virtual`（含 `pi` 模块：`PiRuntime` 适配器 trait、RunRequest / NDJSON 事件类型、`FakePiRuntime` 测试实现——owner 已决策使用现成 agent CLI、P2 定选型，P1 冻结该契约）、`zakchat-worker`、`zakchat-gateway`（后两者可为 P1 最小骨架：进程启动 + 健康检查 + 指标）；`server/migrations/0001_init.sql` 完整 DDL（与 `data-model.md` 一致）；`GET /healthz`、`GET /readyz`、`GET /metrics`；Dockerfile（api/worker/gateway 同镜像多二进制）；单元/集成测试骨架；dev compose。

**验收标准**：

1. `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --workspace` 全部通过。
2. `sqlx migrate run` 在空 PostgreSQL 16 + pgvector 容器上成功；迁移后存在全部 26 张表与全部 ENUM（脚本校验 `information_schema.tables` 数量与关键列：`users.is_virtual/owner_id/deleted_at`、`memories.source` ENUM 值 `manual/impersonation/ai`、`messages.sender_id/group_id/source`、`sandbox_sessions`、`sandbox_logs`、`attachments`、`devices`、`sessions`、`sync_events`）；重复运行幂等；`sqlx migrate info` 无 pending。
3. 迁移校验测试：约束测试（`users_shape` 拒绝虚拟账号带 username/password；`friendships_pair_key` 拒绝重复对；`messages_sender_client_msg_key` 幂等；`conversations_shape`；`vc_runs_one_running_per_contact`；`memories_contact_hash_key`；`sync_events_kind_check` 拒绝未知 kind）均以 `#[sqlx::test]` 或集成测试覆盖。
4. API 骨架：`GET /healthz` 返回 200 `{"status":"ok"}`；`GET /readyz` 检查 DB/Redis 返回 200/503；`/metrics` 暴露 Prometheus 指标；`request_id` 中间件与统一 `ErrorEnvelope` 序列化测试通过；`OpenAPI` 路由清单与 `docs/openapi.yaml` 的 `operationId` 对照测试（未实现路由返回 501 `not_implemented` 占位可接受，但路由表与契约一致）。
5. `zakchat-worker` 能连接 Redis Stream `zakchat:vc:trigger` 并优雅退出；`zakchat-gateway` `/internal/sandbox/v1/healthz` 返回 200（其余端点 P2 实现）；`zakchat-virtual::pi` 适配器契约测试通过：`FakePiRuntime` 解析 RunRequest、输出 `thought`/`tool_call`/`tool_result`/`final` NDJSON 并映射为 `vc_run_events` 结构（真实 agent CLI 选型与接入在 P2）。
6. `infra/docker-compose.dev.yml` 启动 `postgres(pgvector) + redis + minio + minio-init`，`infra/scripts/smoke-p1.sh` 退出码 0；`docker build` 生成 api/worker/gateway 镜像（P1 至少 api 镜像可跑 `/healthz`）。
7. CI（`.github/workflows/ci.yml`）包含：rust（fmt/clippy/test/migrate 重放）、android（assembleDebug + lint + UI policy grep）、openapi 校验；全部绿。

### 4.3 P1 出口 Gate

- [ ] APK 可装且 Showcase/主壳验收记录齐全（含官方 demo 并排对照）；
- [x] owner 决策已回写文档（WP-6 回写）：**G1 图片编辑 0.1.6 已移除**（历史方案 C 仅 `editor/canvas/`）、G2 = Coil（仅非 UI 基础设施）、MobileIMSDK 方案 A（S2C 唤醒）、Pi = 现成 agent CLI（已落地 `pi_cli.py`/`AgentCliPiAdapter`）；2026-12-26 追加：默认液态玻璃、主页 AI 卡片（空态/图标头像/无演示数据；0.1.3 起 `HomeCardDeck` 卡堆可重排）、聊天+联系人合并为「消息」页（底部 Tab = 主页/消息/朋友圈/我的，切换在标题栏右上角）；G3/G4/G10 等其余项仍待定，按默认行为执行不阻塞 P1；
- [ ] 默认液态玻璃（含模拟器 SwiftShader 启动时回退）验证通过；底部 Tab 为 主页/消息/朋友圈/我的；主页卡堆空态与「消息」页 右上角 聊天/联系人 切换完成（无演示数据）；
- [ ] Rust workspace 骨架、26 表迁移、测试、CI 全绿；
- [ ] dev compose 可用；`infra/.env.example` 完整且无真实密钥。

## 5. P2：虚拟联系人闭环 + 业务主线

### 5.1 后端交付与验收（按域）

**5.1.1 认证与账号（`/auth/*`、`/me*`）**

- 注册→登录→刷新→登出闭环；refresh 轮换 + 重用检测（旧 refresh 第二次使用返回 401 `refresh_token_reused` 并吊销 family）；access 过期刷新无感。
- **虚拟账号不可登录**：`users.is_virtual=true` 用 `zak_id` 调用 `/auth/login` → 403 `virtual_login_forbidden`；`/auth/refresh` 不产生虚拟用户会话；`POST /auth/register` 无法创建 `is_virtual=true` 用户。
- 多设备登录与移除设备（`DELETE /me/devices/{device_id}` 吊销会话并踢下线）；修改密码吊销其他设备。
- 验收：集成测试覆盖以上 + 登录限流 429（WP-1 补齐）；`zak_id` 唯一可查；设备管理 `GET /me/devices`、改密/重置吊销设备与账号注销（SET-01/02/03）按 gap 验收补齐。

**5.1.2 好友与自动通过（`/friends/*`）**

- 真人对真人：申请 201 `pending` → 接受/拒绝 → 列表同步；重复申请 409 `already_friends`；被拒后重申请复用原行。
- **虚拟联系人好友申请（0.1.2 调整）**：默认创建 `pending`（201，`auto_accepted=false`），创建者审批通过/拒绝；仅默认策略 `auto_accept_friends=true` 时自动通过 200 `{status:"accepted", auto_accepted:true}`；删除后 409 `virtual_contact_deleted`。
- 创建虚拟联系人时自动建立创建者↔虚拟联系人 accepted 关系。
- 验收：并发重复申请只产生一行（DB 唯一索引兜底测试）；`sync_events(friend.accepted)` 发给双方。

**5.1.3 会话、消息与同步（`/conversations/*`、`/messages*`、`/sync/*`）**

- 发消息幂等（同 `client_msg_id` 重发 10 次 → 1 条消息、1 次触发、1 条 `message.new`）；`seq` 严格递增；历史分页 `before_seq`/`after_seq` 无漏无重；已读 `last_read_seq` 单调；撤回规则（120s / 创建者不限时）。
- 附件：申请→PUT→complete→发送→签名 GET；未 ready 发送 422；复用/越权 422/403；超限 413。
- 同步：`/sync/bootstrap` 快照 + cursor；`/sync/events` 增量、分页、`cursor_expired` 409（保留窗口）；事件幂等应用测试。
- 验收：pytest/rust 集成测试：断线期间写入 50 条消息 → 新设备 bootstrap → 拉 events → 与云端一致；`message.new` 事件 payload 含完整 Message；虚拟联系人墓碑发送 409；群解散发送 403；禁言发送 403。

**5.1.4 群组（`/groups/*`）**

- 建群（owner + 系统消息 + 会话）、拉人（含虚拟联系人）、角色权限（owner/admin/member）、禁言、转让、退群、解散软删；`group_full` 上限（500 人 / 每群虚拟联系人 10）；`owner_must_transfer`。
- 验收：权限矩阵测试（成员/管理员/owner 各操作 200/403 表驱动）；解散后发消息 403 `group_dissolved`、历史可读；解散批处理 `left_at` 与系统消息（GRP-05 补齐）。

**5.1.5 朋友圈（`/moments/*`）**

- 发布（文字/0–9 图/可见范围）、feed 可见性（自己+好友 friends + 所有人 public）、删除、点赞幂等与计数、评论/回复/删除、不可见返回 404。
- 验收：A/B 好友关系下 feed 可见性矩阵测试；并发点赞计数正确（事务/行锁）；附件归属校验。

**5.1.6 实时通道（MobileIMSDK 方案 A 已确认：sidecar 仅 S2C 唤醒 + Rust 推送）**

- `mobileimsdk-gateway` Docker 镜像：`ServerLauncher` 子类仅开 TCP 8901；`onUserLoginVerify` 验签 `IM_JWT_SECRET`（`typ=im`），校验 `im_user_id` 与 `uid/did` 一致；`POST /internal/push` 通过 `LocalSendHelper.sendData` 发送信封（`typeu=1001`，`QoS=true`）；`POST /internal/kick` 踢下线；`/internal/healthz`。
- Rust `RealtimePublisher`：事务后 outbox 消费 → 调 sidecar；失败/离线写重试流；设备级 `im_user_id` 多设备互不踢线。
- 验收：Android 模拟器两个设备登录同账号，A 发消息 → B 设备 1.5 秒内收到 S2C 并拉取同步事件；杀 sidecar 重启后客户端自动重连（SDK 重连）并补齐；未送达目标标记 offline 并进入离线推送队列（`PushProvider=log` 记录）。
- 多端同步验收：同一账号手机+平板，消息/已读/会话变更在 2 秒内两端一致；离线 5 分钟后上线通过 `/sync/events` 补齐。

**5.1.7 媒体与对象存储**

- MinIO 桶 `zakchat-media` 私有；上传预签名 PUT（10 分钟）；0.1.5 起读取使用**稳定不过期内容 URL** `/api/v1/media/{id}/content?token=...`（API 流式代理，支持 HEAD/ETag/304/长缓存；0.1.7 头像公开可读）；`/complete` 校验对象大小/类型/孤儿清理为 WP-1 待补齐项（0.1.7 complete 未 HEAD 校验、孤儿清理未实现）。
- 验收：真实 PUT/GET 测试；无效/无权限 token 401/403；非法 MIME/大小 422/413；非上传者访问 403/404；撤回/删除后旧 token 403/404（CONV-07/MSG-09）。

**5.1.8 虚拟联系人控制面（核心，`/virtual-contacts/*`）**

- 创建：任意已登录用户可创建（0.1.2 起取消 Elite / `elite_required`）；`users(is_virtual)` + `virtual_contacts` + 默认策略 + 创建者好友 + 审计；`zakId` 生成。
- 编辑/删除：owner 校验；软删墓碑（`deleted_at`、取消触发/Run、沙箱清理、群系统消息、历史不悬空）；非 owner 一律 403 `not_virtual_owner`。
- 策略：默认 `auto_reply`/`allow_tools` + 按好友覆盖（null 继承）；有效策略解析函数（override 非空 > default > 代码默认）单元测试覆盖 9 种组合。
- 代发：owner + 会话成员校验（直接 POV 创建者无需在会话；**0.1.8 群聊代发要求创建者也在群**）；`sender_id=contact, source='impersonation', actor_id=owner`；支持 text/image/file（0.1.7/0.1.8）；不触发 AI；幂等。
- 记忆：列表/筛选/分页；手动新增 `source='manual'`；清空全部或按来源（物理删除 + 审计 + 并发抽取丢弃）；全局唯一（不同群/会话写入同一 `contact_id`，检索不按 group 过滤）；`source` 枚举 `manual/impersonation/ai`。
- 蒸馏：仅读 `source='impersonation' AND actor_id=owner AND content_type='text' AND deleted_at IS NULL`；样本 < 3 → 422；异步任务状态机；`apply` 写 `distilled_persona` + 审计 + sync 事件；测试验证 AI 消息/好友消息不改变 `message_count`。
- Runs/思考日志：Run 列表/详情/事件（`thought`/`tool_call`/`tool_result`/`llm_*`/`error`/`final`），仅 owner；事件不含密钥；分页/按 kind 过滤。
- 沙箱：状态/start/stop/restart/logs/exec；exec 自动启动、30s 超时（exit 124）、输出入库 + 审计；空闲 900s 回收；删除联系人移除容器与卷；持久工作区/双手 `workspace_*` 工具与 owner workspace API（0.1.8 `workspace_send_file`）。
- **权限矩阵测试**：对每个控制面路由表驱动断言「非 owner（好友/群友/其他普通用户）→ 403 `not_virtual_owner` 且不泄露数据；owner → 正常；群聊代发创建者离群 → 403 `not_in_conversation`」；未登录 401。

**5.1.9 虚拟联系人执行链路（核心）**

- 触发判定单元测试：① 仅 `source='user'` 且发送者为真人；② 直接会话触发；群内 `mention_only` 仅被 @ 触发、`all` 任意真人触发；③ `auto_reply=false` → `skipped(auto_reply_off)` 不产生 Run；④ 虚拟联系人消息/代发/系统消息不触发；⑤ 群内多个虚拟联系人独立触发。
- 执行：worker 消费 → 加锁串行（`vc_runs_one_running_per_contact` 兜底）→ 防抖合并（1.5s 内 3 条 → 1 次 Run、上下文含 3 条）→ 上下文组装（persona + distilled_persona + 全局记忆 + 最近消息，群名/成员/@ 信息）→ 沙箱调用 Pi → 宿主网关 LLM → 写回消息（`client_msg_id=run_id` 幂等，`source='ai'`，`sender_id=contact`，`group_id` 正确）→ `sync_events` + 实时推送 → 记忆抽取入队。
- 并发：10 个并发触发同一联系人按 FIFO 串行、不出现两个 `running` Run；不同联系人并行；写回前二次策略校验（Run 期间关闭 autoReply → `cancelled` 不写消息）。
- 故障注入：LLM 超时/5xx → 退避重试 3 次后 `failed`、不写半截消息；沙箱启动失败 → 重建重试、`sandbox_unavailable`；触发消息撤回 → 跳过/剔除；删除联系人 → 运行中 Run `cancelled`。
- 验收：集成测试（fake Pi runtime 可注入固定输出/延迟/失败 + fake LLM 网关或 Stub provider）覆盖以上全部场景；真实沙箱 smoke（`bash`、`allow_tools=false` 时请求带 `tools` 被网关 403 `tool_not_allowed`）。
- 运行时（owner 已决策 2026-12-26）：P2 确定**现成 agent CLI** 选型并接入 `zakchat/sandbox-pi` 镜像（经 `PiRuntime` 适配器封装，与 `FakePiRuntime` 共用同一契约测试）；适配器强制 CLI 仅通过 `GATEWAY_URL` 调用模型、不携带自带 API key/登录态、工具集受 `allowTools` 控制；`spec.md` §9.12 与 5.1.10 的沙箱安全验收对真实 CLI 同样适用。

**5.1.10 沙箱安全验收（对应 `spec.md` §9.12 第 18 条）**

- 容器内 `env`、`/proc/1/environ`、`/workspace`、`/proc/*/cmdline`、镜像层文件、`sandbox_logs`/`vc_run_events` 中检索不到 `LLM_API_KEY`、`DATABASE_URL` 密码、`REDIS_PASSWORD`、`JWT_SECRET`、`IM_JWT_SECRET`、`INTERNAL_TOKEN`（脚本 `infra/scripts/check-sandbox-secrets.sh` 遍历真实值断言 0 命中）。
- 网络：沙箱内 `curl https://example.com`（非白名单）失败/超时；`curl $LLM_BASE_URL` 经网关代理按白名单放行（或返回 LLM 网关响应）；`sandbox` 容器无默认路由（`ip route` 仅 `zakchat_sandbox` 网段）；容器 `read-only` 根文件系统、非 root UID、`cap_drop ALL`、`no-new-privileges`（`docker inspect` 断言）。
- 容错：沙箱内执行 `rm -rf /`（或写 `/etc`）失败；不能访问 docker socket / 宿主文件系统。

### 5.2 Android 交付与验收

- 交付：`mochi-components.md` §4 全部有效页面（S02–S14、S16；**S15 图片编辑器已随 G1 于 0.1.6 移除**）接通真实接口；SQLite 缓存 + Outbox + SyncEngine + WS（`MobileIMSDK`/sidecar 唤醒适配保留）；图片加载接入 Coil（G2 已批准，仅非 UI 基础设施：下载/解码/缓存为 `ImageBitmap`，展示一律走 mochi 内容槽）；**主页 S16**（`HomeCardDeck` 卡堆、默认五卡可重排、真实数据/空态、无演示数据）；**「消息」页合并**（**标题栏右上角** `MochiSegmentedControl` 在 聊天/联系人 间切换）；**虚拟联系人隐藏入口**（添加好友输入 `virtual` 创建；资料页头像 3 秒五连击 → 口令 → 控制面板 7 Tab；无独立列表/无普通 UI 入口）；默认液态玻璃（`mochiGlassMaterials`，仅模拟器 SwiftShader 启动时运行时回退）；可安装 debug APK。
- **逐页验收**：按 `mochi-components.md` §4 每屏「验收点」逐条通过，并逐屏与官方 demo 并排对照（截图/录屏记录）。
- 关键场景（对应 `spec.md` §9.12）：
  1. 创建虚拟联系人 → 好友申请由创建者审批（或 default policy `auto_accept_friends=true` 自动通过）→ 发消息 → 1 条 AI 回复出现并在第二台设备同一 `id/seq`；离线设备上线补齐同一条；
  2. 关闭 autoReply（全局 & 按好友）→ 好友发消息落库无回复、无 Run；重开恢复；
  3. 关闭 allowTools → Run 事件无 `tool_call`/`tool_result`；
  4. 代发文字/图片/文件 → 其他成员看到虚拟联系人消息，owner 见代发标记；不触发 AI；
  5. 记忆列表/新增/按来源筛选/清空；全局唯一（两个群/两个好友混合后仍一份）；
  6. 人格蒸馏预览→应用；样本不足报错文案；
  7. 思考日志实时增量、`MochiLogView` followTail；沙箱日志/exec；
  8. 删除虚拟联系人 → 墓碑展示、输入禁用、历史可读、列表「已注销」；
  9. 非创建者账号看不到控制面板入口；抓包重放控制面请求 403 `not_virtual_owner`。
  10. **图片编辑（G1，0.1.6 已移除）**：不再验收编辑器；改为验收「无编辑器入口/无 editor 路由/无自写 Canvas 豁免」（`qa/check_ui_policy.sh`）；选图直接走系统 Photo Picker/相机；是否恢复按 OD-02。
  11. **主页卡堆（S16）与「消息」页**：主页以 `HomeCardDeck` 卡堆展示 智能日程/待处理消息/今日总结/智能建议/智能控制（默认顺序，可划动轮转/展开/排序 Sheet 重排并持久化），每张卡片均有 加载/空/错误/数据 四态且头像一律 `MochiLucideIcon`（`MochiListIconTile`），无任何演示数据；「消息」页**右上角** `MochiSegmentedControl` 在 聊天/联系人 间切换并保留各自滚动/搜索，底部 Tab 为 主页/消息/朋友圈/我的；虚拟联系人隐藏入口（`virtual`+资料页五连击+口令）与面板 7 Tab 可用。
  12. **液态玻璃默认启用**：真机默认 `mochiGlassMaterials`（tabs/工具栏/菜单/Sheet/Dialog 等浮层呈现液态玻璃，官方 demo 对照一致）；仅当模拟器检测到 SwiftShader 不可用时在启动时运行时回退为非玻璃材质，真机不得回退；无页面级外观分支。
- UI 合规门禁同 P1（`qa/check_ui_policy.sh`；**G1 已移除，无自写 Canvas 白名单**；Coil 仅作非 UI 依赖）；每屏 lint 0 error；并排对照记录按 `docs/walkthrough/` 模板归档（`docs/walkthrough/journeys.md` + WP 验收表）。

### 5.3 P2 出口 Gate

- [ ] `openapi.yaml` 所有操作实现且契约测试通过（响应 schema 校验）；未实现项为 0（或经 owner 书面同意顺延）。
- [ ] `spec.md` §9.12 虚拟联系人 19 条验收全部通过（自动化测试或可复现脚本记录）。
- [ ] 权限矩阵表驱动测试通过（所有控制面路由 403 `not_virtual_owner`）。
- [ ] 沙箱安全验收（§5.1.10）通过。
- [ ] 全部业务页面接通并按 `mochi-components.md` §4/§9 验收点逐屏对照官方 demo 通过（含 S16 主页卡堆、消息页右上角 聊天/联系人 合并切换、虚拟联系人隐藏入口/面板；**S15 图片编辑器已移除不再验收**）。
- [ ] 默认液态玻璃生效（真机 `mochiGlassMaterials`；仅模拟器 SwiftShader 启动时运行时回退）；主页卡堆（含空态、无演示数据、可重排）与「消息」页验收通过。
- [ ] 沙箱 `sandbox-pi` 镜像接入 P2 选定的现成 agent CLI，经 `PiRuntime` 适配器契约测试与 5.1.10 安全验收。
- [ ] 无 Blocker/Critical 缺陷未关闭；staging compose 可一键起（`infra/docker-compose.yml`）。
- [ ] **2026-12-29 gap 补全（WP-1–6）**：`docs/walkthrough/wp/wp-*.md` 各 P0/P1 A/B 验收通过；J01–J33 走查证据归档；`qa/smoke_* --strict` 通过。

## 6. P3：联调与模拟器逐屏走查

### 6.1 环境与部署

- 服务器 `82.156.99.214` 按 `architecture.md` §7 部署：`docker compose -f infra/docker-compose.yml --env-file .env up -d --build`；服务：`caddy`、`api`、`worker`、`sandbox-gateway`、`mobileimsdk-gateway`、`postgres(pgvector)`、`redis`、`minio`、`minio-init`、`migrate`；`./scripts/smoke.sh` 退出码 0。
- 构建 `zakchat/sandbox-pi:<tag>` 镜像（内置 P2 选定的现成 agent CLI + `PiRuntime` 适配器，详见 `spec.md` §9.7）；网关注入真实 LLM key（仅 `.env`）；`IM_USE_TLS` 按决策启用（若启用需验证 TLS 握手与证书）。
- 测试账号：Creator（普通已登录用户；**0.1.2 起无 `is_elite` 门槛**）、FriendA、FriendB、NonOwner（普通好友）、群成员若干；虚拟联系人 V（由 Creator 输入 `virtual` 创建）；测试设备：Android 模拟器 API 23、API 29、API 34 各 1，真机至少 2 台；每账号 2 设备（手机+平板/第二模拟器）。
- 清理与可重复：`infra/scripts/seed-p3.sh` 创建测试账号/好友/群/虚拟联系人；`reset-p3.sh` 清库重建。

### 6.2 联调测试矩阵（必须执行并记录结果）

| # | 场景 | 步骤要点 | 通过标准 |
|---|---|---|---|
| E2E-01 | 注册/登录/刷新/登出 | 新账号注册；杀进程重启；access 过期；refresh 重用 | 无感刷新；重用 401 并登出；虚拟账号登录 403 `virtual_login_forbidden` |
| E2E-02 | 虚拟联系人好友申请审批 | FriendA 加虚拟联系人；重复加；创建者审批/拒绝；`auto_accept_friends=true` 后再加 | 默认 201 pending；审批通过 200；拒绝不建会话；自动通过 200 accepted；重复 409 `already_friends` |
| E2E-03 | 单聊与多端同步 | A 手机发 5 条（含 3 图 1 文件）；A 平板与 B 手机观察；B 标记已读 | 两端 2s 内一致；同一条消息 id/seq 相同；已读状态同步 |
| E2E-04 | 弱网/离线 | 飞行模式发 3 条 → 恢复；断网期间对方发 5 条 | Outbox 按序自动送达无重复；上线补齐 5 条无漏 |
| E2E-05 | 群聊与 @ | 建群（含 2 个虚拟联系人）；拉人；@ 其中一个；非 @ 消息；`group_reply_mode=all` | 仅被 @ 的（或 all 模式下全部）虚拟联系人回复；无虚拟-虚拟触发；系统消息正确 |
| E2E-06 | 朋友圈 | 发布 9 图/纯文/公开/好友；点赞/取消/评论/回复；非好友查看 | 可见性符合规则；计数正确；删除后消失 |
| E2E-07 | 分享/转发 | 长按消息 → 分享页 → 转发给好友/群/虚拟联系人；多选转发 | `MochiShareSheet` 正常；转发后新消息附件可用；不误触发虚拟联系人 |
| E2E-08 | 虚拟联系人全链路 | 记得/自动通过/发消息/观察回复/多端/离线设备上线 | 回复 P95 ≤ 8s（热）/ ≤ 20s（冷）；离线设备上线见同一条；面板 Run 状态成功 |
| E2E-09 | 策略控制 | 关全局 autoReply→发消息；按好友关闭→该好友无回复另一好友有；关 allowTools→触发 | 分别 `skipped(auto_reply_off)`、按好友覆盖生效、Run 事件无 tool_* |
| E2E-10 | 代发 | owner 代发文字/图片/文件到 1:1 与群（含 0.1.8 群聊规则：创建者须在群）；非 owner 尝试 | 消息来源 impersonation/actor=owner；非 owner 403 `not_virtual_owner`；创建者离群 403 `not_in_conversation`；不触发 AI；群成员可下载附件 |
| E2E-11 | 记忆与蒸馏 | 手动记忆/对话记忆/代发记忆；蒸馏（样本不足→补足→preview→apply）；清空 | `source` 正确；全局唯一跨群共享；蒸馏仅统计 impersonation；清空后无旧记忆 |
| E2E-12 | 日志与排障 | 看思考/调用日志；沙箱 start/stop/restart/logs/exec；exec 超时；删除联系人 | 日志实时/可暂停；exec 输出与 exit code/124 正确；删除后容器消失 |
| E2E-13 | 实时通道故障 | 重启 `mobileimsdk-gateway`；停 sidecar 期间发消息；恢复 | 客户端自动重连；停服期间消息经 REST 写入，恢复后 sync 补齐 |
| E2E-14 | 离线推送兜底 | 设备离线时虚拟联系人回复；上线打开 App | `PushProvider=log` 有记录；上线 `/sync/events` 拉到该回复 |
| E2E-15 | 沙箱安全边界 | 容器内 env/文件/网络探测；`allowTools=false` 伪造工具请求 | 0 密钥泄露；非白名单出网失败；工具请求 403 `tool_not_allowed` |
| E2E-16 | 故障注入 | 断 LLM（停网关出网/错 key）→ 观察重试与 Run failed；杀沙箱容器 | 3 次退避后 failed；不产生半截消息；恢复后新消息正常 |
| E2E-17 | 并发 | 10 个好友同时给同一虚拟联系人发消息（脚本） | 串行执行、无并发 Running、全部有回复/失败/跳过记录 |
| E2E-18 | 降级/重建 | 清空 `sync_events` 保留窗口外后带旧 cursor 拉取；卸载重装 | 409 `cursor_expired` → 自动 bootstrap 重建，数据与云端一致 |

### 6.3 逐屏走查（模拟器 + 真机，对照官方 demo）

对 `mochi-components.md` §4 的 **有效屏幕 S01–S14/S16** 执行并记录（**S15 图片编辑器已随 G1 于 0.1.6 移除，不再走查**；S16 主页为卡堆 `HomeCardDeck`）：

1. 真机/模拟器（API 23/29/34 各一遍，至少 1 真机 + 1 模拟器）横竖屏、深色/浅色截图；
2. 与官方 demo APK（或 `example` 对应页面）并排截图 + 10 秒动效录屏对照（转场/长按菜单/Sheet 拖拽/Lightbox/列表动画/Tab 切换）；
3. 对照该屏「验收点」逐条勾选（P2 功能 + 外观 + 动效 + 空/错/加载态 + 无障碍）；
4. 记录差异与结论（通过 / 缺陷单号）；差异仅允许数据文案与品牌种子色不同；
5. 走查记录写入 `docs/walkthrough/p3-<screen>.md`（模板：屏名、路由、官方 demo 参照文件、截图/录屏链接、验收点勾选、差异、结论、测试设备与 Android 版本）。

**逐屏出口标准**：S01–S14/S16 全部「通过」且无「明显低于官方 demo 质感」项；任一屏存在布局/动效/组件用法降级即判不通过，修复后复走。走查还须覆盖：① 真机默认液态玻璃（底栏/顶栏按钮/菜单/Sheet/Dialog）与官方 demo 并排一致；② 仅模拟器 SwiftShader 环境启动时自动回退非玻璃且日志有记录，真机无回退；③ 主页 `HomeCardDeck` 卡堆默认五卡/可划动/可展开/可排序并持久化、每卡空态与真实数据态均验证、无演示数据；④ 「消息」页**右上角**切换控件在 聊天/联系人 间切换正确、底部 Tab 为 主页/消息/朋友圈/我的；⑤ 虚拟联系人隐藏入口（添加好友输入 `virtual` 创建、资料页头像 3 秒五连击 + 4 位口令 → 7 Tab 面板）可用且普通 UI 无专属文案。

### 6.4 非功能与发布验收

- **性能**：冷启动到会话首帧（有缓存）≤ 1.5s；消息列表滑动 Jank < 1%；乐观气泡 ≤ 100ms；在线推送 P95 ≤ 1.5s；虚拟回复 P95 ≤ 8s（热）/ ≤ 20s（冷）；同步事件拉取 200 条 ≤ 500ms（staging 单机 4C8G 基线）。
- **稳定性**：24 小时 soak（脚本持续随机发送/点赞/触发/沙箱重启），无崩溃、无内存/连接泄漏（模拟器/真机 + 服务端容器 RSS 稳定）、无消息丢失或重复、Run 失败可观测。
- **安全**：`spec.md` §12 安全项逐条核对；`openssl s_client` 验证 TLS；密钥扫描（仓库 + 镜像 + 日志）0 命中；权限矩阵回归；限流生效。
- **契约与回归**：`openapi.yaml` 与实际响应契约测试通过（schemathesis 或自研 schema 校验）；全部自动化测试（Rust/Android/脚本）绿；空库迁移 + 备份恢复演练通过。
- **文档**：`spec/architecture/data-model/openapi/mochi-components/roadmap` 与实现一致（WP-6 已回写 G1 移除/主页卡堆/消息页右上角/虚拟入口/0.1.7–0.1.8；0.1.10 WP-1 回写 OpenAPI 93 paths / 121 operations、群运营/账号安全契约与数据模型；`architecture.md`/`data-model.md`/`openapi.yaml` 遗留见 `docs/walkthrough/doc-drift.md`）；已知问题与后续（P4 候选：推送厂商通道、图片编辑是否恢复 OD-02、E2EE 评估、消息搜索、分页归档）列入 release notes。
- **发布物**：`zakchat-rc.apk`（release 签名）、`infra/` 部署包与 `.env.example`、`docs/walkthrough/` 走查报告、`CHANGELOG.md`（或 release notes）。
- **出口 Gate**：Blocker/Critical 缺陷 0；Major 缺陷已修复或有 owner 书面豁免；`spec.md` §9.12 全部 19 条（+0.1.7/0.1.8 补充 20–23）+ 本文件 §6.2 全部 18 项 E2E 通过；逐屏走查 S01–S14/S16 全通过（S15 已移除）。

## 7. 测试策略

| 层 | 范围 | 工具/方式 | 门禁 |
|---|---|---|---|
| Rust 单元 | 有效策略解析、触发判定、权限判定、seq/幂等、蒸馏过滤、状态机 | `cargo test`（`#[cfg(test)]` + 表驱动） | P1 起 CI 必过 |
| Rust 集成 | DB 约束/事务、同步事件、消息并发、沙箱编排（fake runtime）、网关（stub LLM） | `#[sqlx::test]`/testcontainers（pgvector）、compose 测试环境、wiremock/stub | P2 CI 必过 |
| 契约 | `openapi.yaml` 合法性、`$ref`、operationId、路由对照、响应 schema 校验、错误码枚举 | 自研脚本（P1）+ schemathesis/dredd（P3） | P1 起 CI 必过 |
| Android 单元 | Room/SyncEngine/Outbox/状态映射/错误码文案 | JUnit + Robolectric/Coroutines test | P1 起 |
| Android UI | 关键页（聊天/分享/控制面板/朋友圈）Compose UI Test + 截图对照 | `androidx.compose.ui.test` + 截图对比（或人工并排记录） | P2 起 |
| 端到端 | §6.2 的 E2E-01..18 | 脚本（curl/`adb`/Rust e2e bin）+ 模拟器/真机手工 | P3 全部通过 |
| 安全 | 密钥边界、网络隔离、权限矩阵、依赖漏洞 | `check-sandbox-secrets.sh`、`cargo audit`、`trivy image`、路由表驱动测试 | P2/P3 |
| 性能/稳定 | 延迟指标、soak | 脚本 + 日志/指标采集 | P3 |

## 8. 风险、依赖与 owner 决策

| 项 | 状态 / 结论（截至 2026-12-26） | 影响里程碑 | 待办 / 未决时默认（不阻塞） |
|---|---|---|---|
| **mochi G1 图片编辑** | **0.1.6 已整体移除**（历史方案 C：mochi 外壳 + 自写 Compose Canvas，仅 `editor/canvas/`）；当前无 editor 路由/源码/Canvas 豁免；是否恢复待 OD-02 | 文档/后续版本 | 按 `spec.md` §8.3 记录移除；若恢复需重新评审 mochi 约束并另立验收 |
| **mochi G2 图片加载** | ✅ **已决：Coil 仅作非 UI 图片加载基础设施**（下载/解码/缓存为 `ImageBitmap`/`Painter`，展示走 mochi 内容槽） | P2 图片展示 | P1 引入依赖声明，P2 全量使用；不得用 Coil UI 组件替代 mochi 控件 |
| **MobileIMSDK 实时方案** | ✅ **已决：方案 A** — Android 官方 SDK + Java/Netty sidecar，仅作 S2C 唤醒/推送通道；Rust REST + PostgreSQL + `sync_events` 游标为真相源；版本锁 v6.4（Apache-2.0）。**TLS/端口细节待定** | P2 实时通道 | 按 `architecture.md` ADR-003 实施；内网明文 8901，TLS 按 `spec.md` §14.2-5 确认后启用 |
| **Pi 运行时** | ✅ **已决：使用现成 agent CLI**（具体 CLI 选型 P2 定；P1 冻结 `PiRuntime` 适配器契约 + `FakePiRuntime` 跑通链路） | P2 沙箱 | P1 交付适配器契约与 fake runtime；P2 选定并接入真实 CLI；**LLM 供应商/embedding 维度仍待定**（先用 OpenAI 兼容 stub，维度按 1536 预留） |
| **液态玻璃默认 + 主页卡片 + 消息页合并**（2026-12-26 新增；0.1.7 回写） | ✅ **已确认/已实现**：默认启用 mochi 液态玻璃（按官方 demo；仅模拟器 SwiftShader 不可用时启动时运行时回退，真机保持）；主页 Tab 实现为 `HomeCardDeck` 卡堆（默认 智能日程/待处理消息/今日总结/智能建议/智能控制，可划动轮转/展开/排序 Sheet 重排并持久化，每卡空态、图标头像、无演示数据）；聊天+联系人合并为「消息」页（**标题栏右上角**紧凑 segmented 切换）；底部 Tab = 主页/消息/朋友圈/我的；虚拟入口 = 添加好友输入 `virtual` + 资料页头像五连击 + 口令 | P1 壳 / P2 数据 | 按 `spec.md` §5.1/§7.5/§10、`mochi-components.md` S03/S04/S10/S16/§9 实现 |
| **mochi G3/G4/G10 与 G5–G9/G11** | ⏳ 待定（G1 已移除、G2 Coil 已生效） | P1/P2 | 按 `mochi-components.md` §6「未决时默认行为」执行（系统选择器/系统相机/布局原语默认放行/不做）；G1 见 `spec.md` §8.3 |
| **LLM 供应商/模型/embedding 维度/预算** | ⏳ 待定 | P2 触发闭环、记忆检索 | 网关接 OpenAI 兼容 stub；embedding 维度按 1536 预留（变更需迁移） |
| **群规则、注册策略、数据保留**（Elite 已取消） | ⏳ 待定（Elite 于 0.1.2 取消，无 `elite_required` 门槛；`is_elite` 仅兼容字段） | P2/P3 | 群免同意直接拉人；邮箱验证码注册已上线；30 天清理（sync_events 清理待实现，OD-10） |
| **离线推送通道（FCM/厂商）与账号证书** | ⏳ 待定 | P3 离线通知 | `PushProvider=log` 记录；离线消息靠 sync 拉取补齐 |
| **服务器 82.156.99.214 资源/域名/TLS/端口** | ⏳ 待定 | P3 部署 | 无域名时 `http://82.156.99.214`（80/443/8901/9000），P3 前切 HTTPS；按 4C8G 预估 `SANDBOX_MAX_ACTIVE=6` |

## 9. 排期建议（参考）

| 阶段 | 工作包 | 人日（参考） | 依赖 |
|---|---|---|---|
| P1 | Android 接入基线 + Showcase + 主壳（底部 4 Tab：主页/消息/朋友圈/我的）+ 静态页壳（消息页右上角 聊天/联系人 合并切换、主页卡堆空态、默认液态玻璃 + 模拟器 SwiftShader 回退；G1 编辑器 0.1.6 已移除）（1 前端） | 5–8 | owner 决策已回写（G1 已移除/G2/方案 A/Pi） |
| P1 | Rust workspace/迁移/测试/CI + dev compose + `PiRuntime` 适配器契约与 `FakePiRuntime`（1 后端） | 3–5 | — |
| P2 | 后端：auth/用户/好友/会话/消息/同步/媒体（1 后端） | 5–7 | P1 迁移 |
| P2 | 后端：群/朋友圈（1 后端） | 2–3 | 消息/同步 |
| P2 | 后端：虚拟联系人控制面 + 触发 worker + 沙箱编排 + 网关 + 记忆/蒸馏 + P2 选定现成 agent CLI 接入（1–2 后端） | 8–10 | Pi CLI 选型、LLM 决策 |
| P2 | 后端：sidecar 网关 + 实时发布 + 推送 outbox（1 后端/全栈） | 2–3 | MobileIMSDK 方案 A 已确认 |
| P2 | Android：全部业务页面接通 + 图片/多图/分享/朋友圈/控制面板（7 Tab） + 主页卡堆真实数据与排序（+1–2） + 消息页合并与右上角切换（+1） + 虚拟隐藏入口（`virtual`/五连击/口令）（1–2 前端；G1 编辑器已移除不计入） | 12–18 | 后端接口 |
| P3 | 部署 82.156.99.214 + E2E 18 项 + 逐屏走查 S01–S14/S16 + 液态玻璃/SwiftShader 验证 + 主页卡堆/消息页/虚拟入口回归 + 性能/安全/soak + RC（全员） | 10–15 | P2 出口 |
| 合计 | | **约 47–69 人日** | |

> 注：人日为单人估算参考，不含 owner 决策等待时间；若只有 1 名工程师，建议严格按 P1→P2→P3 串行并优先完成虚拟联系人闭环（P2 的 5.1.8/5.1.9 可与 UI 页面并行推进）。


---

## 10. 0.1.2–0.1.8 已交付与当前基线（WP-6 回写，2026-12-29）

> 本节以实际代码/发布基线为准，覆盖前文早期草稿中过时（仍属历史里程碑）的表述；文档细节以 `docs/spec.md`、`app/README.md`、`server/README.md` 为准。

| 版本 | 已交付要点 | 证据/备注 |
|---|---|---|
| 0.1.2 | ZakID 品牌统一（RainID→ZakID，`/users/by-zak-id/{zak_id}`，错误码 `zak_id_taken`）；**取消 Elite 门槛**（无 `elite_required`，`is_elite` 仅兼容）；虚拟联系人好友申请默认 `pending` + 创建者审批 + `auto_accept_friends`；POV/impersonate 代发；iOS 配色/生产默认地址 | `server/README.md` 0.1.2；`app/README.md` §6 |
| 0.1.3 | 主页五卡卡堆（`HomeCardDeck`，0.1.3 起）；五连击+口令控制面板；用户级 BYOK（AES-256-GCM）/智能建议/immortal 七维人格蒸馏/自动重蒸馏（`persona.rs`、`services/ai.rs`） | `server/README.md` 0.1.3；`app/README.md` |
| 0.1.4 | 液态玻璃修复；`HomeCardDeck` 手势/阴影/飞出/展开；面板代发页好友列表；POV 重复气泡自愈 | `docs/walkthrough/doc-drift.md` |
| 0.1.5 | 主页卡堆手势/底栏常驻；虚拟 UI 去标签；表情面板 8 类；撤回+删除（`delete_kind/deleted_by`/`message.deleted`）；稳定媒体内容 URL；`GET /app/latest` 软件内更新服务端 | `server/README.md` 0.1.5 |
| 0.1.6 | AI 设置页；主页智能建议接 `/ai/suggestions`；人格七维/蒸馏历史/立即蒸馏/应用；卡片顺序持久化（`HomeDeckRepository`）；**移除图片编辑（G1）**；多图照片叠放；消息多选（合并/逐条/复制/收藏/删除）；软件内更新（下载/SHA-256/安装权限） | `docs/walkthrough/doc-drift.md`；`qa/check_ui_policy.sh` |
| 0.1.7（当前 main 基线 `d36972a` / Android versionCode 8） | BYOK 配置/错误语义修复 + OpenCode Go 预设；头像稳定 URL/公开可读/403 恢复/磁盘缓存；朋友圈全宽封面；记忆来源区分（`manual/impersonation/ai`）+ 回填迁移；在线/离线重启恢复；**G1 仍为移除状态**；**消息页切换在标题栏右上角**；**虚拟入口 = 输入 `virtual` + 资料页头像五连击 + 4 位口令**；**控制面板 7 Tab（策略/人格/代发/好友/记忆/日志/沙箱）** | `app/build.gradle.kts:17-18`；`docs/openapi.yaml` 93 paths / 121 operations（0.1.10 WP-1 后） |
| 0.1.8（服务端分支 `455815a`，`verify/018-server` `ef747e5` 验证；未进 main） | AI 自由创作卡片（`cards:[{id,html,height?}]`、清洗/refresh/replace/限流）；AI 媒体消息（`workspace_send_file`、`reply_media.rs`、图像/文件 AI 回复）；群聊代发（`impersonate` 群会话、创建者须在群）；文案中性化；测试 `ai_suggestions_cards_flow.rs`/`vc_media_flow.rs`/`impersonation_group_media_flow.rs`/`smoke_prod_018.py` | `server/README.md` 0.1.8 小节；`docs/openapi.yaml` 0.1.8 diff（本工作树尚未合并） |

**当前质量门禁（WP-6 基线）**：`./qa/check_ui_policy.sh` PASS；`./qa/check_no_virtual_copy.sh --baseline` PASS（严格模式仅 `AiSettingsScreen.kt:283` 已知基线，WP-5 修复后须无参数 PASS）；`python3 qa/check_doc_drift.py` PASS（93 paths / 121 operations，0.1.10 WP-1）。

**本轮 QQ 差距补全（2026-12-29）**：`/tmp/zakchat-qq-gap.md` 80 项 / P0 15 / P1 36 / P2 29，拆为 6 个并行工作包（WP-1 服务端核心与安全、WP-2 Android 消息核心、WP-3 Android 关系/群/通知/设置、WP-4 Android 朋友圈、WP-5 Android 虚拟专项、WP-6 验收文档）；WP-6 已交付统一 A/B 验收模板、J01–J33 旅程、WP-1–5 验收骨架与 `qa/` 脚本/清单，详见 `docs/walkthrough/`。
