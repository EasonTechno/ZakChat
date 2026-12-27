# ZakChat 技术架构与关键决策（P0）

> 状态：Draft v1.0（2026-12-26）｜关联：[spec.md](spec.md)、[data-model.md](data-model.md)、[openapi.yaml](openapi.yaml)、[mochi-components.md](mochi-components.md)、[roadmap.md](roadmap.md)
>
> 外部事实核实（2026-12-26 通过 `gh api` 读取公开仓库）：`feice11/mochi-compose`（main，Maven `io.github.feice11:mochi-compose:0.7.1`，minSdk 23 / compileSdk 36 / Kotlin 2.3，Apache-2.0）；`JackJiang2011/MobileIMSDK`（master，开源版 `MobileIMSDKServer_Open` v6.4，Apache-2.0，Android TCP 客户端源码 `MobileIMSDK4a_tcp_Open`）。

## 1. 约束与目标

| 约束 | 来源 | 架构含义 |
|---|---|---|
| 独立品牌（历史背景：不再复用旧服务实现），服务端 Rust 全新实现 | owner | `server/` 下独立 Cargo workspace。 |
| UI 100% 使用 mochi-compose 现成组件 | owner | App 只依赖 `io.github.feice11:mochi-compose` 及其官方模块（icons/nav-typed/navigation3/markdown/ios/nothing），不引入 Material3 控件或其它 UI 库；缺口走决策流程（见 `mochi-components.md`）。 |
| 聊天基础设施用成熟开源 SDK | owner | 选型见 ADR-003。 |
| 云端数据 + 本地缓存，Android 先行 | owner | Room 本地缓存 + 云端真相源 + 增量同步游标（ADR-004、§5）。 |
| 虚拟联系人：统一用户、持久唯一、沙箱执行、密钥隔离 | owner | 执行与安全边界见 §6。 |
| 部署在单台服务器 `82.156.99.214`，docker-compose | owner | §7 拓扑；单机可横向演进为多机。 |

## 2. 系统总览

```
┌───────────────────────── Android App (Kotlin / Compose / mochi) ─────────────────────────┐
│  UI 层（100% mochi）   ViewModel/状态   Repository                              │
│  ┌──────────┐ ┌──────────────┐ ┌────────────┐ ┌─────────────────────────────┐ │
│  │ Room 缓存 │ │ Outbox 离线队列│ │ REST 客户端 │ │ RealtimeTransport 适配层     │ │
│  │          │ │              │ │ (Retrofit)  │ │ └─ MobileIMSDK4a_tcp (官方)  │ │
│  └──────────┘ └──────────────┘ └─────┬──────┘ └──────────────┬──────────────┘ │
└───────────────────────────────────────┼───────────────────────┼────────────────┘
                                        │ HTTPS /api/v1         │ TCP 8901 (登录/心跳/收 S2C)
                                        ▼                       ▼
                              ┌──────────────────┐   ┌──────────────────────────┐
                              │ Caddy 反向代理   │   │ mobileimsdk-gateway      │
                              │ :80/:443, S3 域名│   │ (Java/Netty sidecar)     │
                              └────────┬─────────┘   │ MobileIMSDKServer_Open   │
                                       │             │ :8901 TCP, :8099 内部HTTP │
                                       ▼             └────────────▲─────────────┘
                    ┌──────────────────────────────────┐          │ /internal/push
                    │ Rust 核心                        │──────────┘
                    │  zakchat-api (axum :8080)       │
                    │  zakchat-worker (后台任务)       │
                    │  zakchat-virtual (触发器/沙箱/记忆)│
                    └───┬──────────┬──────────┬────────┘
                        │          │          │
              ┌─────────▼──┐  ┌────▼────┐  ┌──▼──────────┐   ┌──────────────────────┐
              │ PostgreSQL │  │ Redis 7 │  │ MinIO (S3)  │   │ sandbox-gateway       │
              │ 16+pgvector│  │ Streams │  │ 私有桶       │   │ (Rust :8090 / proxy)  │
              └────────────┘  └─────────┘  └─────────────┘   └───────┬──────────────┘
                                                                     │ zakchat_sandbox(internal)
                                                           ┌─────────▼──────────┐
                                                           │ sandbox container   │
                                                           │ zakchat-vc-{id}     │
                                                           │ Pi runtime + tools  │
                                                           │ 无外网路由，无密钥   │
                                                           └────────────────────┘
```

核心思想：**一切以 Rust 核心 + Postgres 为真相源**；实时通道（MobileIMSDK sidecar）只负责「在线唤醒 + 可选快路径载荷」；离线靠同步游标补齐；虚拟联系人回复由后台 worker 以服务端身份写回同一条消息流，所有设备看到同一条消息。

## 3. Monorepo 结构

```
ZakChat/
├── README.md / .gitignore
├── docs/                              # 本目录（P0 交付）
│   ├── spec.md  architecture.md  data-model.md
│   ├── openapi.yaml  mochi-components.md  roadmap.md
├── app/                               # Android 客户端（Gradle 多模块，Kotlin 2.3）
│   ├── settings.gradle.kts / build.gradle.kts / gradle/libs.versions.toml
│   ├── core/
│   │   ├── model/                     # DTO、枚举、错误码（与 openapi 对齐）
│   │   ├── network/                   # Retrofit/OkHttp、鉴权拦截器、单飞 refresh
│   │   ├── database/                  # Room：缓存表、outbox_messages、sync_state
│   │   ├── datastore/                 # DataStore：token、device_id、会话设置
│   │   ├── realtime/                  # RealtimeTransport 接口 + MobileIMSDK 适配
│   │   ├── sync/                      # SyncEngine：bootstrap/events 拉取/应用
│   │   └── ui/                        # MochiTheme 根、通用 mochi 组合、格式化
│   ├── feature/
│   │   ├── auth/  home/  chats/  chat/  contacts/  groups/  moments/
│   │   ├── virtual/                   # 创建、控制面板、代发、记忆、日志、沙箱
│   │   ├── profile/  settings/  media/
│   │   └── showcase/                  # P1 组件 showcase（逐组件实机演示）
│   └── app/                           # Application、MainActivity、导航图
├── server/                            # Rust workspace（edition 2024，tokio + axum + sqlx）
│   ├── Cargo.toml
│   ├── migrations/                    # sqlx 迁移（与 docs/data-model.md 一致）
│   └── crates/
│       ├── zakchat-shared/            # 领域枚举、错误码、sync event 结构
│       ├── zakchat-db/                # sqlx 查询、事务边界、数据访问
│       ├── zakchat-api/               # axum 路由、中间件、DTO、SSE/WS 不提供的 REST
│       ├── zakchat-realtime/          # RealtimePublisher trait + sidecar HTTP + 重试
│       ├── zakchat-virtual/           # 触发判定、Run 编排、沙箱生命周期、记忆、蒸馏
│       ├── zakchat-worker/            # 触发消费、抽取、清理、重试、推送 outbox
│       └── zakchat-core/              # 鉴权、领域服务（auth/friend/msg/group/moment）
├── infra/
│   ├── docker-compose.yml             # 生产/staging（82.156.99.214）
│   ├── docker-compose.dev.yml         # 本地依赖（postgres/redis/minio，可选 sidecar）
│   ├── .env.example
│   ├── Caddyfile
│   ├── mobileimsdk-gateway/           # Dockerfile + Java 网关工程（依赖 MobileIMSDKServer_Open）
│   ├── sandbox/                       # Dockerfile（Pi 运行时镜像）、entrypoint、代理配置
│   ├── sandbox-gateway/               # Dockerfile（构建 server 的 gateway 二进制）
│   └── scripts/                       # backup.sh、restore.sh、smoke.sh
└── .github/workflows/                 # CI：rust fmt/clippy/test、android lint/unit、openapi lint
```

依赖方向（禁止反向）：`app` 只通过 REST + Realtime 与 `server` 交互；`zakchat-api`/`zakchat-worker` → `zakchat-virtual`/`zakchat-core` → `zakchat-db` → `zakchat-shared`；`zakchat-virtual` 不直接调用 `zakchat-api`（沙箱通过 `sandbox-gateway` 与内部 HTTP 交互）。

## 4. 架构决策记录（ADR）

| ADR | 决策 | 状态 |
|---|---|---|
| ADR-001 | Monorepo：`app/`（Kotlin Compose）+ `server/`（Rust axum）+ `infra/` + `docs/` | 已接受 |
| ADR-002 | 服务端技术栈：Rust + axum + sqlx + PostgreSQL 16（pgvector）+ Redis 7 + S3 兼容存储（MinIO） | 已接受 |
| ADR-003 | 实时通信：采用方案 A（MobileIMSDK Android SDK + Java/Netty sidecar），但**仅限定为 S2C 推送/唤醒通道** | 已接受（owner 2026-12-26 确认方案 A；附回退条件） |
| ADR-004 | 消息真相源与同步：REST 写入 + `sync_events` 事务外箱 + 游标增量拉取；推送只是唤醒/快路径 | 已接受 |
| ADR-005 | 多端：设备级 `im_user_id`（`u<uid32>d<dev12>`），同账号多设备不互踢；同设备重登互踢 | 已接受 |
| ADR-006 | 虚拟联系人触发与执行：Postgres 触发器表 + Redis Stream + 每联系人串行 + 防抖合并 + `client_msg_id=run_id` 幂等写回 | 已接受 |
| ADR-007 | 沙箱隔离：每联系人独立 Docker 容器；`internal` 网络 + 白名单代理；密钥只留 `sandbox-gateway`；`allowTools` 双重执行；Pi 运行时 = 现成 agent CLI（P2 选型，P1 冻结适配器契约） | 已接受（owner 2026-12-26 确认运行时方向） |
| ADR-008 | 记忆与人格：全局唯一 `memories`（来源枚举）+ pgvector 检索；蒸馏只读 `source='impersonation'` | 已接受 |
| ADR-009 | 媒体：私有 S3 桶 + 预签名 PUT/GET；附件状态机 `pending → ready → deleted` | 已接受 |
| ADR-010 | Android 客户端：单 Activity Compose + mochi 100% UI + Room + Outbox + `RealtimeTransport` 抽象 + Coil 仅作非 UI 图片加载基础设施 | 已接受（Coil 于 2026-12-26 获 owner 批准） |
| ADR-011 | 鉴权：JWT access 15m + 不透明 refresh 30d（轮换 + 重用检测）+ IM token 共享密钥验签 | 已接受 |
| ADR-012 | 可观测与运维：tracing JSON、Prometheus 指标、请求 ID、每日备份、单机 compose | 已接受 |
| ADR-013 | 图片编辑器（mochi 缺口 G1）：mochi 外壳控件 + 自写 Compose Canvas 编辑画布，作为**唯一特批豁免**，严格限定在 `app/feature/media/editor/canvas/` | 已接受（owner 2026-12-26 确认方案 C） |

### ADR-001：Monorepo 结构

- **决策**：单仓库四顶层目录：`app/`（Kotlin Compose）、`server/`（Rust axum workspace）、`infra/`（compose/网关/沙箱/脚本）、`docs/`（规格、架构、契约）。
- **理由**：P0–P3 由同一小团队推进，接口契约（`docs/openapi.yaml`）与两端代码同仓变更、原子提交；CI 可用路径过滤分别跑 Android 与 Rust；避免旧系统历史包袱（历史背景）。
- **后果**：Android Gradle 与 Cargo 各自独立构建目录；大型二进制/构建产物不入库（`.gitignore` 已覆盖 `app/build/`、`server/target/`）。

### ADR-002：服务端技术栈

- **决策**：Rust 2024 + `axum`（HTTP/JSON）+ `sqlx`（编译期 SQL 检查、内置迁移）+ `tokio`；PostgreSQL 16（镜像 `pgvector/pgvector:pg16`，用于记忆向量）；Redis 7（Streams 作触发/事件队列、限流计数、缓存）；S3 兼容对象存储（本地 `minio/minio`，生产可换腾讯云 COS / 阿里云 OSS）。
- **理由**：owner 指定 Rust 且全新实现；axum 轻量、tower 中间件鉴权清晰；sqlx 原生异步 + 事务 + 迁移；PG 的 JSONB/UUID/数组/部分索引/`NULLS NOT DISTINCT` 与约束能力适合 IM 与虚拟联系人；Redis Streams 提供消费组/ACK/重试，满足触发队列。
- **替代方案**：Diesel/SeaORM（编译期体验较弱或抽象重）；MySQL（JSON/部分索引/数组弱于 PG）；自建队列（运维成本高）。

### ADR-003：实时通信方案选型（核心决策）

#### 候选方案

| 维度 | 方案 A：MobileIMSDK（Android SDK + Java Netty sidecar） | 方案 B：Rust 自研 WebSocket/MQTT 网关（axum WS + Redis pub/sub） | 方案 C：其它开源 Rust/Go IM 基座 |
|---|---|---|---|
| 具体形态 | Android 用 `MobileIMSDK4a_tcp`（官方开源 TCP 客户端）；服务端跑 `MobileIMSDKServer_Open`（Netty，Java）sidecar，与 Rust 核心 HTTP/队列桥接 | `zakchat-api` 内置 `GET /ws`（axum `WebSocketUpgrade`），连接注册表 `device_id → session`，多实例用 Redis pub/sub 扇出；客户端自研重连/心跳/ACK | Go：WuKongIM（Apache-2.0，5.1k★，IM 专用）、Centrifugo（Apache-2.0，11.1k★，通用实时消息）、Tinode（GPL-3.0，13.6k★，IM 平台，Android 客户端）；Rust：无成熟的专用 IM 基座，多为 WebSocket 组件库 |
| 客户端成熟度 | 高：10 年+、Android SDK 50KB 级、自动重连/心跳/断网恢复/QoS 重传与去重（`ClientCoreSDK`、`ChatBaseEvent.onLinkClose`、`MessageQoSEvent.messagesLost/messagesBeReceived`） | 低：全部自写并自测（弱网、切网、厂商省电策略） | 中–高：Go 生态有商用案例（RainbowChat/RainbowTalk 基于 MobileIMSDK；WuKongIM 有社区版）；需引入 Go 运行时或考虑 GPL |
| 服务端成熟度 | 中–高：Netty 4.1、`ServerLauncher`/`GatewayTCP`/`GatewayWebsocket`/`OnlineProcessor`/`QoS4SendDaemonS2C`；但开源版**只提供传输层**，应用层协议/离线/群/多端需自建 | 低：自研连接管理、水平扩展、多端路由 | 中：基座自带连接/频道/离线消息；但业务模型（群、好友、虚拟联系人）仍需在 Rust 重建或与其耦合 |
| 与 Rust 核心集成 | 中：多一个 JVM sidecar；通过内部 HTTP/Redis 桥接；单向 S2C 推送封装很薄 | 高：单语言单进程，直接调 Rust 业务 | 低–中：Go 服务与 Rust 双栈，或把 Rust 降级为业务旁路 |
| 运维复杂度 | 中：多 JVM 容器（约 256–384MB 内存）；需要监控 GC/堆/连接数 | 低–中：单二进制；但故障排查面在自研代码 | 高：多一个完整 IM 系统（DB/存储/配置/升级） |
| 多端/群/离线语义 | SDK 无群/离线/多端语义：C2C 仅在线转发（离线回调 `onTransferMessage_RealTimeSendFaild`），需完全由 Rust 负责 | 完全自控 | 自带其模型，需适配/绕开 |
| 许可与合规 | Apache-2.0（开源版 v6.4；H5/小程序/鸿蒙端非开源，本项目仅用 Android TCP 端 + 服务端开源版即可） | 自有 | WuKongIM/Centrifugo Apache-2.0 可用；Tinode GPL-3.0 不适合闭源分发（除非隔离进程，仍有风险） |
| 交付速度（P1–P3） | 快：客户端连接层直接复用；sidecar 只做登录验签 + 推送发送 | 慢：需实现并验证重连/ACK/去重/多端 | 中：部署学习成本高，业务耦合返工风险 |

#### 推荐结论

**采用方案 A（MobileIMSDK Android SDK + Java/Netty sidecar），但限定为「只读的实时通知通道」**。**owner 已于 2026-12-26 确认方案 A**（版本锁定开源版 v6.4，Apache-2.0；TCP TLS/端口细节仍待定，见 `spec.md` §14.2）：

1. **发送不走 IM SDK**：所有业务写操作（发消息、已读、加好友、建群、朋友圈、虚拟联系人命令）只走 Rust REST `/api/v1/*`。客户端登录 IM 后不再调用 `LocalDataSender.sendCommonData` 发业务消息；服务端不实现 `onTransferMessage4C2C` 业务转发（保留默认日志/拒绝即可），`onTransferMessage4C2S` 仅处理内置协议与可选 ping。
2. **S2C 只推「信封」**：Rust `RealtimePublisher` 把 `SyncEvent` 封装为 `RealtimeEnvelope` JSON（`v/event_id/type/ts/data`），经内部 HTTP `POST /internal/push` 交给 sidecar；sidecar 调用 `LocalSendHelper.sendData(im_user_id, envelopeJson, QoS=true, typeu=1001, observer)` 发往该设备。在线则客户端 `ChatMessageEvent.onRecieveMessage` 收到并立即触发 `/sync/events` 拉取（快路径可直接插入 `data.message`，但不推进游标）。
3. **离线/多端/群/顺序/去重全部由 Rust + Postgres 负责**：离线设备靠 `sync_events` 游标补齐；群广播 = 对每个活跃成员（对其所有活跃设备）各发一次 S2C；多端 = 设备级 `im_user_id`；顺序 = `messages.seq` + `sync_events.id`。
4. **鉴权**：`onUserLoginVerify(userId, token, extra, session)` 在 sidecar 内用共享密钥 `IM_JWT_SECRET` 验签 `token`（HMAC-SHA256 JWT，`typ=im`、`sub=im_user_id`、`uid`、`did`、`exp` 24h），无需回调 Rust，避免登录路径跨服务故障；校验失败返回非 0 错误码拒绝登录。`userId` 使用设备级 `im_user_id`（ADR-005）。
5. **封装与可替换**：Rust 侧 `RealtimePublisher` trait（`HttpSidecarPublisher` / `NoopPublisher` 测试用）；Android 侧 `RealtimeTransport` 接口（`MobileImSdkTransport` / `NoopRealtimeTransport`）。未来切换到方案 B 只需替换这两个实现 + 下线 sidecar，消息/同步/业务不变。
6. **sidecar 内部 HTTP**：`POST /internal/push`（`X-Internal-Token` 校验），请求 `{"targets":["u…d…"],"envelope":{...}}`，响应 `{"results":[{"target":"…","online":true,"sent":true}]}`；`GET /internal/healthz`；`GET /internal/online/{im_user_id}`。未送达不重试到底——Rust 侧写 Redis Stream `zakchat:realtime:retry` 由 worker 指数退避重试（30s 内），最终由 sync 拉取兜底。

#### 为什么不选 B / C

- **不选 B 作为 P1–P3**：自研连接层在「弱网重连、心跳、QoS 重传/去重、厂商省电、多端连接管理」上需要大量可靠性测试，投入产出比低于复用 MobileIMSDK 客户端；且 owner 明确倾向成熟 SDK。但保留接口抽象，若 sidecar 运维/合规出现硬伤可切换（见风险 R1/R5 的触发条件）。
- **不选 C**：WuKongIM/Centrifugo 引入 Go 服务与另一套数据模型，群/离线/同步语义要么与 Rust 重复、要么放弃 Rust 真相源；Tinode 为 GPL-3.0；Centrifugo 是通用 pub/sub，不解决客户端弱网 SDK 问题（Android 仍要自写 WS 客户端），收益不如 A。

#### 消息时序图（Mermaid）

**1) 单聊发送与在线广播**

```mermaid
sequenceDiagram
    autonumber
    participant A as Android A(发送端)
    participant API as Rust API
    participant PG as PostgreSQL
    participant OUT as RealtimePublisher(Redis outbox)
    participant IM as mobileimsdk-gateway
    participant B as Android B(设备1)
    participant B2 as Android B(设备2)
    participant W as zakchat-worker

    A->>API: POST /api/v1/conversations/{id}/messages (client_msg_id, ...)
    API->>PG: BEGIN; 校验成员/附件/幂等; UPDATE conversations SET last_seq=last_seq+1 RETURNING seq
    API->>PG: INSERT messages(source=user, seq, group_id, ...), message_attachments
    API->>PG: INSERT sync_events (给 A 的其他设备 + B 的所有活跃设备)
    API->>PG: 触发器判定 → INSERT vc_triggers(status=queued|skipped) + INSERT outbox(realtime)
    API->>PG: COMMIT
    API-->>A: 201 Message(id, seq, ...)
    A->>A: 本地 optimistic 行按 (sender_id, client_msg_id) 合并为 sent
    API->>OUT: XADD zakchat:realtime:outbox (event_id, targets, envelope)
    W->>OUT: XREADGROUP
    W->>IM: POST /internal/push {targets:[im_user_id...], envelope:{v:1,event_id,type:"message.new",data:{message,conversation}}}
    IM->>IM: OnlineProcessor 查 Channel → LocalSendHelper.sendData(target, json, QoS=true, typeu=1001)
    IM-->>B: TCP S2C(bubble)
    IM-->>B2: TCP S2C(bubble)
    IM-->>W: results:[{target,online,sent}]
    W->>PG: 更新 outbox 状态; 未送达目标 → 离线推送 outbox(可选)
    B->>API: GET /api/v1/sync/events?cursor=<本机游标>
    API->>PG: SELECT sync_events WHERE user_id=$1 AND id>$cursor ORDER BY id LIMIT 200
    API-->>B: events(message.new, ... next_cursor)
    B->>B: 按 id upsert 消息/会话，更新游标（推送载荷与拉取结果去重）
    B->>API: POST /api/v1/conversations/{id}/read {seq}
    API->>PG: UPDATE conversation_members SET last_read_seq=GREATEST(...); INSERT sync_events(message.read)
    API->>IM: (异步) 向 A 设备推送 read 信封
```

**2) 群广播**

```mermaid
sequenceDiagram
    autonumber
    participant A as Android A
    participant API as Rust API
    participant PG as PostgreSQL
    participant W as zakchat-worker
    participant IM as mobileimsdk-gateway
    participant M as 群成员设备 B/C/D
    participant VC as 虚拟联系人触发器

    A->>API: POST /conversations/{group_conv_id}/messages (mentions:[...])
    API->>PG: BEGIN; 校验活跃成员/禁言/群未解散; 分配 seq; INSERT messages(group_id, mention_user_ids)
    API->>PG: INSERT sync_events 每位活跃成员(非发送设备)
    API->>PG: 对每个被 @ 或 group_reply_mode='all' 的虚拟联系人 INSERT vc_triggers(queued)
    API->>PG: COMMIT
    API-->>A: 201 Message
    API->>W: XADD zakchat:realtime:outbox (逐成员设备级 targets)
    W->>IM: POST /internal/push (批量 targets)
    IM-->>M: S2C message.new（B/C/D 全部在线设备）
    M->>API: GET /sync/events?cursor=...（各自游标）
    API-->>M: events(message.new)
    API->>VC: XADD zakchat:vc:trigger (每个命中虚拟联系人一条)
```

**3) 虚拟联系人异步回复**

```mermaid
sequenceDiagram
    autonumber
    participant A as 好友 Android A
    participant API as Rust API
    participant PG as PostgreSQL
    participant Q as Redis Stream zakchat:vc:trigger
    participant WK as zakchat-worker(vc)
    participant SBX as Docker 沙箱 zakchat-vc-{id} (Pi)
    participant GW as sandbox-gateway(宿主)
    participant LLM as LLM 提供方
    participant W as 推送 worker / IM sidecar

    A->>API: POST /conversations/{id}/messages (text)
    API->>PG: 事务: 落库消息 + sync_events + vc_triggers(queued)
    API-->>A: 201 Message
    API->>Q: XADD {trigger_id, contact_id, conversation_id, trigger_message_id}
    WK->>Q: XREADGROUP group vc-workers
    WK->>WK: 防抖 1500ms 合并; 获取 Redis 锁 vc:lock:{contact_id}; 重新校验策略(autoReply)
    WK->>PG: 创建 vc_runs(running), 载入人格/上下文(最近消息)/全局记忆(pgvector Top-K)
    WK->>PG: 读取/创建 sandbox_sessions; 必要时 docker run/start
    WK->>SBX: POST http://sandbox-gateway:8090/internal/sandbox/v1/run (SANDBOX_TOKEN, RunRequest JSON)
    SBX-->>WK: NDJSON/SSE 事件流 (thought / tool_call / tool_result / final)
    SBX->>GW: POST /internal/sandbox/v1/llm/chat (Bearer SANDBOX_TOKEN, messages, tools)
    GW->>GW: 验签 JWT; 校验 allow_tools 与 tools[] 白名单; 注入模型密钥; 限流/预算
    GW->>LLM: HTTPS (provider key 仅存在于 GW)
    LLM-->>GW: 响应/工具调用
    GW-->>SBX: 响应流
    SBX-->>WK: tool_call/tool_result/thought 事件（逐条入库 vc_run_events）
    WK->>PG: 单事务: 再次校验策略; INSERT messages(sender_id=vc, source='ai', client_msg_id=run_id, group_id=conv.group_id)
    WK->>PG: 更新 vc_runs(succeeded, output_message_id, tokens); vc_triggers(succeeded); INSERT sync_events
    WK->>W: XADD realtime outbox → S2C 给会话所有成员设备（含 A 的离线设备下次拉取）
    WK->>PG: 异步入队 memory_extract（抽取 ai 记忆，去重后写入 memories）
```

**4) 离线推送（无长连接时）**

```mermaid
sequenceDiagram
    autonumber
    participant A as 好友 Android A(离线)
    participant API as Rust API
    participant PG as PostgreSQL
    participant W as zakchat-worker
    participant WK as vc worker
    participant IM as mobileimsdk-gateway
    participant PUSH as PushProvider 适配器(FCM/厂商)
    participant P as 推送通道

    WK->>PG: 写入虚拟联系人回复消息 + sync_events(user_id=A)
    WK->>W: realtime outbox
    W->>IM: POST /internal/push {targets:[A 的 im_user_id]}
    IM-->>W: results:[{online:false, sent:false}]
    W->>PG: 查 devices(A, push_enabled, push_token, last_seen_at)（排除已读/免打扰会话）
    W->>PUSH: POST push {provider, token, title, body, collapse_key, data:{conversation_id, seq}}
    PUSH->>P: 厂商通道下发通知（仅摘要，不含敏感内容）
    Note over A: 用户点击通知 → 打开 App → 登录/恢复会话<br/>GET /sync/bootstrap (若首次) 或 GET /sync/events?cursor=本地游标
    A->>API: GET /sync/events?cursor=...
    API->>PG: 返回离线期间全部事件（消息、已读、好友、群、朋友圈）
    A->>A: 落库并按 seq 渲染完整历史（与在线设备看到同一条回复）
```

> 离线推送为 best-effort；**离线消息不丢的保证来自 sync 游标**，与推送是否到达无关。P2 未接入厂商通道时 `PushProvider = LogPushProvider`，仅记录日志（见 `spec.md` §14 问题 5）。

**5) 多端同步**

```mermaid
sequenceDiagram
    autonumber
    participant P1 as A 手机(device_id=d1)
    participant P2 as A 平板(device_id=d2)
    participant API as Rust API
    participant PG as PostgreSQL
    participant IM as mobileimsdk-gateway

    Note over P1,P2: 两设备各自登录：im_user_id=u<uid>d<d1> / u<uid>d<d2>，互不踢线
    P1->>API: POST /conversations/{id}/messages {client_msg_id=m1}
    API->>PG: 写 messages(seq=41) + sync_events(user=A: 所有设备) + sync_events(peer)
    API->>IM: push targets=[u…d1(非发起设备可跳过), u…d2]
    IM-->>P2: S2C message.new(seq=41)
    P2->>API: GET /sync/events?cursor=120
    API-->>P2: events [message.new seq=41, ...]
    P2->>P2: upsert，游标=新 id
    P2->>API: POST /conversations/{id}/read {seq:41}
    API->>PG: conversation_members(A).last_read_seq=41; sync_events(message.read)
    API->>IM: push 给 A 的全部设备（含 P1）与对端
    P1->>P1: 收到 read 事件 → 自己消息状态变「已读」，未读数减 1
    Note over P1,P2: 设备离线重连：先拉 /sync/events(cursor)，再连 IM；期间事件按 id 顺序补齐
```

#### 风险与缓解（方案 A）

| # | 风险 | 影响 | 缓解 | 触发回退到方案 B 的条件 |
|---|---|---|---|---|
| R1 | 双运行时（JVM sidecar + Rust），运维复杂 | 中 | sidecar 无状态化（只保留 OnlineProcessor 内存连接）、健康检查、compose 统一编排、日志集中；资源限制 384MB | sidecar 频繁 OOM/不可维护或需要水平扩展多实例而无法共享在线表 |
| R2 | SDK C2C 仅在线转发、无离线/群语义 | 高（若误用） | **架构上禁用 C2C 业务转发**；消息真相源在 Rust/Postgres；S2C 仅作唤醒 | 若业务强依赖 SDK 层 C2C（目前不需要） |
| R3 | MobileIMSDK 同一 userId 重复登录踢线 | 中 | 设备级 `im_user_id`，同账号多设备不冲突；同设备重登踢旧连接符合预期（`ChatBaseEvent.onKickout`） | — |
| R4 | SDK 无离线推送 | 中 | 自建 push outbox + `PushProvider` 适配（FCM/华为/小米/OPPO/vivo/荣耀）；sync 游标兜底 | — |
| R5 | Java/Netty 依赖安全更新（Netty 4.1.50、log4j2 2.23.1 等） | 中 | 构建时升级到同大版本安全补丁版本；镜像扫描（Trivy）；sidecar 不暴露公网 HTTP，仅 8901 对外且仅处理 SDK 协议 | 出现无法修补的高危漏洞且无上游支持 |
| R6 | 明文 TCP 8901 被窃听/劫持 | 高（若明文） | P2 内网/测试可用明文；上线前启用 `GatewayTCP.sslContext`（TLS）或 nginx `stream` SNI 终结；token 绑定设备且短时效 | TLS 无法在 sidecar 启用时（改用 nginx stream 终结） |
| R7 | sidecar 成为单点 | 中 | Docker `restart: unless-stopped`；sidecar 挂掉期间消息仍可经 REST 写入，客户端断线自动重连（SDK `AutoReLoginDaemon`）并靠 sync 游标补齐 | 需要多实例高可用时 |
| R8 | 应用层协议限制：`Protocal.dataContent` 为字符串 | 低 | 信封 JSON 控制在 64KB 内（消息载荷过大时只发 `event_id` 唤醒，完整数据走 sync 拉取）；`GatewayTCP.TCP_FRAME_MAX_BODY_LENGTH` 调大需评估 | — |
| R9 | 开源版与付费版功能差异（H5/小程序/鸿蒙端非开源） | 低 | 本项目仅用 Android TCP 端 + 服务端开源版（Apache-2.0）；不依赖其 Web/小程序端 | 未来要支持 Web 端时再评估 B |
| R10 | `int` 错误码/登录响应语义与 REST 不一致 | 低 | 客户端把 IM 登录仅当作「实时通道就绪」；IM 登录失败不阻塞 REST 使用，按退避重试 | — |

**回退路径（A → B）**：`RealtimeTransport`（Android）换成 `WebSocketTransport`；Rust `HttpSidecarPublisher` 换成内置 axum WS 网关 + Redis pub/sub（或同进程 `tokio::sync::broadcast` + 多实例 pub/sub）；信封格式与 `event_id` 不变；`sync_events`、REST、虚拟联系人、沙箱均无需改动；下线 sidecar 与 8901 端口。预计工作量 5–8 人日（含弱网测试）。

### ADR-004：消息真相源与同步模型

- **决策**：Postgres 是唯一真相源；所有影响多端可见状态的写操作在同一数据库事务内写 `sync_events`（每受影响用户一条，含 `payload`）；客户端通过 `GET /sync/bootstrap`（快照 + 初始游标）与 `GET /sync/events?cursor=`（有序增量，`id ASC`）同步；S2C 仅作唤醒与可选快路径载荷，不推进游标。
- **理由**：单一有序流覆盖消息、已读、会话、好友、群、朋友圈、虚拟联系人状态，天然支持离线补齐、多端一致、断点续传；推送丢失/乱序不影响正确性；事件与业务同事务保证不丢事件（transactional outbox 的 DB 内版本）。
- **约束**：
  - `sync_events.id` 为全局 `BIGINT GENERATED ALWAYS AS IDENTITY`；每个用户只读自己的行，游标只需 `id`。不同用户事件之间不要求连续，客户端只需单调递增即可（服务端返回 `next_cursor = 最后一条的事件 id`，无事件时返回原 cursor）。
  - 事件保留 `SYNC_EVENTS_RETENTION_DAYS=30`（可配）；清理任务按 `created_at` 删除；若请求 `cursor` 小于保留窗口内最小可用 `id - 1` 或 `cursor=0`（非 bootstrap 合法值）→ 409 `cursor_expired`，客户端走重建。
  - 事件 payload 为完整实体的最小必要字段（消息事件含完整 Message DTO；会话事件含 Conversation DTO；删除类事件含 `deleted=true` 标记）。客户端应用规则：upsert by id / 单调更新（`seq`、`last_read_seq` 取最大值）/ 删除标记覆盖。
  - `/sync/bootstrap` 在 `REPEATABLE READ` 事务内读取快照与 `SELECT COALESCE(MAX(id),0) FROM sync_events WHERE user_id=$1` 作为初始 cursor，保证快照与游标一致。
  - 事件 `kind` 枚举与 payload 结构定义见 `data-model.md` 与 `openapi.yaml` 的 `SyncEvent`。

### ADR-005：设备级 IM 身份

- **决策**：`im_user_id = "u" + hex(user_id)[no dash] + "d" + sha256(device_id)[0..12]`（共 47 字符），在 `devices.im_user_id` 唯一存储；登录/刷新/im-token 响应返回 `im:{im_user_id, token, host, tcp_port, use_tls}`。
- **理由**：MobileIMSDK 的 `OnlineProcessor` 以 `userId` 为键，同键登录会互踢（`PKickoutInfo`）；设备级 ID 允许同账号多设备同时在线；sidecar 无需理解用户模型，仅验签 JWT 即可。Rust 通过 `devices` 表把 `user_id → [im_user_id...]` 映射出来，用于扇出推送。
- **后果**：设备被删除/会话吊销时，Rust 从 `devices` 移除/置 `revoked_at` 并调用 sidecar `POST /internal/kick {im_user_id, code}`（sidecar 调 `LocalSendHelper.sendKickout` 或关闭 Channel）；客户端收到 `onKickout` 清会话跳登录。同设备重复登录：新连接踢旧连接（正常）。

### ADR-006：虚拟联系人触发与执行

- **决策**：消息落库事务内完成触发判定并写 `vc_triggers`；队列为 Redis Stream `zakchat:vc:trigger`（消费组 `vc-workers`，ACK + pending 重试）；worker 按 `contact_id` 获取 Redis 锁（`vc:lock:{contact_id}`，TTL 120s，自动续期）串行执行；按 `(contact_id, conversation_id)` 1500ms 防抖合并；Run 输出消息 `client_msg_id = run_id` 幂等；写回前二次校验策略。
- **理由**：见 `spec.md` §9.9；事务内写触发器避免「消息已存但没触发」或「重复触发」；Redis Stream + DB 触发器表双写需注意：**先写 PG 触发器表，提交后再 XADD**；worker 另有兜底轮询（每 10s 扫 `vc_triggers.status='queued' AND created_at < now()-5s` 补投），保证 XADD 失败不丢触发。
- **细节**：同一消息命中多个虚拟联系人（群内多个被 @）生成多条独立 `vc_triggers`，并行执行（不同 contact 锁不同），写回同一群会话各自分配 seq。Run 期间有新触发 → 新触发等待（同 contact 锁），当前 Run 结束后合并处理。

### ADR-007：沙箱隔离与密钥边界

- **决策**：每联系人一个 Docker 容器（`docker run` 由 `zakchat-worker` 内的 sandbox orchestrator 通过本机 `/var/run/docker.sock` 管理；仅 worker 容器可挂载 docker socket，api 与 gateway 不挂载）；容器网络仅 `zakchat_sandbox`（`internal: true`）；`sandbox-gateway` 双/三网络（`zakchat_internal` + `zakchat_sandbox` + `zakchat_egress`）；模型密钥仅存在于 `sandbox-gateway` 环境变量；沙箱通过带短时 JWT 的内部 HTTP 调用网关；网关内嵌 HTTP 正向代理（`CONNECT` 白名单）作为沙箱唯一外网出口。
- **理由**：即使模型被提示注入诱导执行 `bash`，攻击面被限制在单联系人容器 + 白名单域名内；密钥不可从容器、日志、进程中获取；`allowTools` 关闭时不仅不注册工具，网关也拒绝任何带工具定义的 LLM 请求（claims `allow_tools=false`）。
- **容器加固**：`--read-only`、`--tmpfs /tmp:rw,noexec,nosuid,size=64m`、`--cap-drop=ALL`、`--security-opt no-new-privileges`、`--pids-limit=128`、`--memory=512m`、`--cpus=1.0`、`--user 10001:10001`、`--ulimit nofile=1024:1024`；禁挂 docker.sock；宿主目录 `{WORKSPACE_ROOT}/{contact_id}` bind 挂载到 `/workspace`（持久化；旧命名卷 `vc-workspace-{contact_id}` 删除时兼容清理）；日志驱动 `json-file` 限制 `max-size=10m, max-file=3`。
- **Docker socket 风险**：worker 持有 docker.sock 等效 root；worker 不暴露公网端口、不解析用户输入为 docker 参数（容器名来自 UUID，命令固定）；所有 `exec` 通过 `docker exec` 参数数组执行（不经 shell 拼接），超时强杀。生产多机时可换独立 runner 服务，接口不变。

### ADR-008：记忆与人格

- **决策**：`memories(contact_id, content, source ENUM('manual','impersonation','ai'), importance, source_message_id, source_conversation_id, source_group_id, embedding VECTOR(1536) NULL, content_hash)`，全表按 `contact_id` 检索，无群/会话分区；`UNIQUE(contact_id, content_hash)` 去重；pgvector HNSW（`vector_cosine_ops`）索引；无 embedding 时退化为 `importance DESC, created_at DESC`。
- **蒸馏**：只读 `sender_id=contact_id AND source='impersonation' AND actor_id=owner_id AND content_type='text' AND deleted_at IS NULL`；结果写 `persona_distillations`，`apply` 更新 `virtual_contacts.distilled_persona` 并写审计日志。AI 消息（`source='ai'`）与好友消息（`source='user'`）不参与蒸馏。
- **记忆抽取**：Run 成功后异步入 `zakchat:vc:memory` 队列；输入为本次 Run 涉及的消息窗口；输出 JSON `[{content, importance, source}]`；`source` 按消息来源赋 `ai` 或 `impersonation`（仅当 context 包含 impersonation 消息时可产出 `impersonation` 记忆，且不覆盖 manual）；`content_hash = sha256(lower(trim(content)))`；清空记忆时记录 `vc_audit_logs(action='memory_clear', detail={source, cleared_at, run_cutoff_id})`，进行中 Run 的抽取若 `run.started_at < cleared_at` 则丢弃本次抽取。

### ADR-009：媒体存储

- **决策**：私有 S3 桶 `zakchat-media`；上传：客户端向 Rust 申请预签名 PUT（10min），直传对象存储，再调 `/complete` 置 `ready`；下载：DTO 中动态签发预签名 GET（1h），客户端在过期前通过 `GET /media/{id}` 续签；对象路径由服务端生成 `u/{uploader_id}/{purpose}/{attachment_id}/{sanitized_filename}`；发送消息/动态时校验附件归属、用途、状态与未被占用。
- **理由**：大文件不经过 Rust 进程，节省带宽与内存；私有桶避免内容公开可枚举；签名 URL 短时有效。
- **本地/无域名**：`S3_PUBLIC_ENDPOINT` 可为 `http://82.156.99.214:9000`（MinIO 直接发布）或 `https://s3.<domain>`（Caddy 反代到 `minio:9000`）；两者都要求客户端可访问该地址。

### ADR-010：Android 客户端

- **决策**：单 Activity + `MochiTheme` + `MochiNavHost`（`mochi-nav-typed` 类型安全路由）；UI 100% mochi 组件（`mochi-compose` + `mochi-icons` + `mochi-markdown` 等官方模块），**唯一例外**是图片编辑器的 Compose Canvas 画布（ADR-013）；状态：ViewModel + StateFlow + Repository；本地：Room（缓存/Outbox/同步游标）+ DataStore（token/device_id）；网络：OkHttp + Retrofit + kotlinx.serialization；实时：`RealtimeTransport` 接口，默认 `MobileImSdkTransport` 包装 `MobileIMSDK4a_tcp`；后台：WorkManager 做 outbox 重试、sync 追赶、媒体续传；图片解码/加载用 Coil（**仅非 UI 基础设施**：下载/解码/缓存为 `ImageBitmap`/`Painter`，展示一律走 mochi 内容槽；owner 2026-12-26 已批准，见 `mochi-components.md` §6 G2）。**默认液态玻璃（owner 2026-12-26）**：根 `MochiTheme(materials = mochiGlassMaterials(...))` 默认开启；仅当 `core/ui` 一处运行时检测到模拟器 SwiftShader（`Build` 字段 + `GL_RENDERER` 含 `SwiftShader`）不可用时启动阶段回退为 `MochiMaterials()` 并记录日志，真机始终保持液态玻璃；页面内禁止外观/玻璃分支；debug 可用 `BuildConfig` 覆盖 auto/on/off。**导航结构（owner 2026-12-26）**：底部 4 Tab = 主页（AI 建议五卡，规则聚合，无新后端接口，空态兜底，无演示数据）/ 消息（聊天 + 联系人合并，标题栏下 `MochiSegmentedControl`/`MochiTabRow` 切换）/ 朋友圈 / 我的。
- **理由**：mochi 自身基于 Compose/AndroidX，需要 compileSdk 36 / minSdk 23 / Kotlin 2.3；单 Activity 便于 mochi 导航过渡与共享工具栏；Room 缓存是 local-first 的基础。
- **模块约束**：`feature/*` 只能依赖 `core/*`；`core/ui` 封装 mochi 主题与通用组合；任何 `androidx.compose.material3.*` 控件引入会被 CI 静态检查（grep）拦截；mochi lint（`./gradlew :app:lint`）纳入门禁。
- **UI 质量基线**：所有页面以 mochi 官方 demo app（`mochi-showcase` / `example` 页与官方 demo APK，参考 `MochiAppStarter.kt` 与 `example/.../demo/pages/*`）为效果与动效基准；优先复用官方 demo 的组件组合与主题/材质接线（`MochiTheme` + `ProvideMochiOverscroll` + `rememberMochiNavigator`/`MochiNavHost` + `mochiEnableEdgeToEdge()`），逐页对照验收，详见 `mochi-components.md`。

### ADR-011：鉴权

- **决策**：接入 token 为 JWT（HS256/EdDSA，15m，含 `sub/did/typ/exp/jti`）；refresh token 为 32 字节随机值，DB 存 SHA-256，30d，一次性轮换；重用检测吊销 family；密码 Argon2id（memory 64MiB，iterations 3，parallelism 4）；IM token 与 access token 共密钥体系但 `typ=im` 且 audience 不同，sidecar 只验 `typ=im`；虚拟账号 `password_hash IS NULL`，登录路径先按 identifier 查用户，命中 `is_virtual` 直接 403 `virtual_login_forbidden`，不进行密码校验（恒定时间比较用于不存在的账号以防枚举）。
- **对象级授权**：路由层 extractor：`AuthUser` → 资源存在性（404）→ 成员/所有权（403）→ 业务状态（409/403）。控制面路由统一包 `require_virtual_owner`：`users.owner_id == auth.user_id`，否则 403 `not_virtual_owner`（即使调用者不是好友；先判存在再判所有权，避免 404 枚举；对已删除虚拟联系人：非 owner 也是 403/404，owner 写操作 409 `virtual_contact_deleted`）。

### ADR-012：可观测与运维

- **决策**：`tracing` + `tracing-subscriber` JSON 日志到 stdout；`tower-http` `TraceLayer` 生成/透传 `X-Request-Id`；`/metrics`（Prometheus，仅内网）暴露 `http_requests_total`、`http_request_duration_seconds`、`ws_connections`、`sync_events_total`、`vc_triggers_total{status}`、`vc_runs_total{status}`、`vc_run_duration_seconds`、`sandbox_sessions_active`、`sandbox_start_duration_seconds`、`llm_tokens_total{kind}`、`push_total{provider,result}`；`/healthz`（进程存活）与 `/readyz`（DB/Redis 可用）；每日 `pg_dump` + MinIO 版本化；日志驱动轮转。
- **监控栈**：`infra/docker-compose.yml` 默认不部署 Prometheus/Grafana（单机省内存），提供 `observability` profile 可选启用；P3 至少保证指标端点可抓取。

### ADR-013：图片编辑器（mochi 缺口 G1，唯一特批豁免）

- **背景**：mochi-compose 0.7.1 不含图片编辑组件（裁剪/旋转/滤镜/涂鸦）；owner 于 2026-12-26 决策采用方案 C。
- **决策**：图片编辑器采用「**mochi 外壳控件 + 自写 Compose Canvas 编辑画布**」：
  - 外壳 100% 使用 mochi 发布组件：`MochiToolbarScaffold`/`MochiTitleBar`、`MochiBottomToolbar`/`MochiBarGroup`/`MochiBarButton`/`MochiBarIconButton`、`MochiSegmentedControl`、`MochiChipGroup`/`MochiChip`、`MochiSlider`/`MochiIntensitySlider`、`MochiColorPickerSheet`、`MochiLoadingButton`、`MochiDialog`、`MochiToastHost`、`MochiActivityIndicator`；颜色/形状/文字样式/触感取 `MochiTheme`。
  - 自写范围**仅限** `app/feature/media/editor/canvas/` 包：`EditorCanvas`（裁剪框、涂鸦笔迹、预览合成，Compose `Canvas` + 手势）与 `EditorBitmapOps`（纯 Kotlin/Android `Bitmap` 位图运算：裁剪、90° 旋转、翻转、滤镜栅格化、涂鸦栅格化、EXIF 方向归一/剥离、降采样与导出）。
  - 其它任何包/页面**不得**出现自写可复用 UI 组件；不得引入第三方图片编辑库。
  - 入口：聊天附件预览、朋友圈发布已选图、头像选择（详见 `spec.md` §8.3、`mochi-components.md` §3.1）。
  - 数据流：Photo Picker/文件选择器 URI → 解码降采样到编辑分辨率 `Bitmap` → `EditorCanvas` 非破坏性编辑 → 导出新临时文件（长边 ≤ 2560、≤ 20MiB、剥离 GPS EXIF）→ 统一 `POST /media/uploads` 上传；原图不被覆盖、取消不产生附件。
- **CI 门禁**：UI 策略脚本只对 `app/feature/media/editor/canvas/` 放行自写 Canvas/位图代码；其它路径检测到自写可复用 `@Composable` 控件或白名单外 UI 库依赖即失败；依赖清单中不得出现图片编辑 SDK。
- **理由**：满足 owner「App 内图片编辑（裁剪/旋转/滤镜/涂鸦）」需求，同时把自写 UI 面积压到最小且可审计；外壳交互与视觉仍与官方 demo 一致。
- **后果**：`core/ui` 不新增通用自绘控件；`feature/media` 内的编辑器实现被限制在单一包内，测试（bitmap ops 单测 + UI 测试 + 官方 demo 外壳对照）覆盖；`showcase` 不收录 Canvas 画布（非 mochi 组件）。

## 5. 云端数据 + 本地缓存同步策略（local-first）

### 5.1 分层与不变量

| 层 | 内容 | 说明 |
|---|---|---|
| 云端真相源 | PostgreSQL（业务表 + `sync_events`） | 唯一权威；所有设备最终一致于它。 |
| 传输 | REST（写 + sync 拉取）+ S2C（唤醒/快路径） | 推送不可靠，拉取可靠。 |
| 本地缓存 | Room：`users_cache`、`conversations_cache`、`messages_cache`、`moments_cache`、`outbox_messages`、`sync_state`、`media_cache_index` | 读：缓存优先、后台刷新；写：乐观写入本地 + outbox。 |
| 会话状态 | DataStore：`device_id`、tokens、`sync_cursor` 备份、`current_user_id` | `device_id` 首次启动生成 UUIDv4 并持久化。 |

不变量：

1. 任何 UI 读操作只读本地 Room（Flow），不直接依赖网络返回；网络结果先落 Room 再驱动 UI。
2. 任何写操作先写本地（optimistic）+ `outbox_messages`（同一事务），再由 `OutboxWorker` 串行/按会话顺序提交 REST；成功回执替换本地行并删除 outbox。
3. 云端 `seq` 与 `sync_events.id` 单调递增；本地缓存记录 `server_seq` 与 `event_id` 或 `synced_at`；同一消息以服务端 `id` 唯一，`(sender_id, client_msg_id)` 唯一索引辅助合并。
4. **启动序列**：① 读本地 token/缓存 → 若已登录显示缓存界面 ② 若 `sync_state.cursor` 存在 → `GET /sync/events?cursor=...` 直至 `has_more=false`；若无（新设备/重装/被清理）→ `GET /sync/bootstrap` 得快照 + cursor → 写入缓存 → 再拉 events ③ 连接 `RealtimeTransport` ④ 处理 outbox ⑤ 刷新当前会话最近消息（`after_seq = 本地最大 seq`）。
5. **游标推进仅由 `/sync/events` 顺序应用完成**；收到 S2C 信封只触发立即拉取（若 `event_id == cursor + 1` 且 `payload.message` 完整，可直接落库并在下一次拉取时验证，不单独推进游标）。
6. **事件应用幂等**：消息 `INSERT ... ON CONFLICT(id) DO UPDATE`（仅当新事件更新或同值）；`conversation.updated` 比较 `last_seq` 取大；`message.read` 取 `MAX(last_read_seq)`；删除事件置 `deleted_at`。
7. **乱序与空洞**：若收到 `event_id > cursor + 1`（说明中间有事件未拉取），仍落库但游标不动，继续拉取直到连续后再推进（实现上按批次返回 `items` 与 `next_cursor`，应用完整个批次后一次性推进到该批最后一条；中途失败不推进，重拉幂等）。
8. **多端**：所有设备共享同一账号事件流；已读游标云端共享；会话置顶/免打扰等 `conversation_members` 字段按用户存储，事件同步到该用户全部设备。

### 5.2 事件类型与客户端处理

| `kind` | 触发 | 客户端动作 |
|---|---|---|
| `message.new` | 新消息（含 AI/代发/系统） | upsert messages + conversations 摘要/未读数重算（若本地已读、当前在会话内则立即上报已读） |
| `message.updated` / `message.deleted` | 撤回、编辑（预留） | 更新本地行；删除附件本地映射 |
| `conversation.updated` / `conversation.removed` | 新会话、群资料/摘要变更、成员变化 | upsert/移除本地会话 |
| `conversation.read` | 某成员已读游标推进 | 更新成员 `last_read_seq`；更新自己消息状态/群已读人数 |
| `friend.requested` / `friend.accepted` / `friend.rejected` / `friend.removed` | 好友关系变化 | 更新联系人缓存与申请列表角标 |
| `group.updated` / `group.dissolved` / `group.member.*` | 群变更 | 更新群缓存、成员列表、会话可发送状态 |
| `moment.new` / `moment.deleted` / `moment.liked` / `moment.unliked` / `moment.comment.created` / `moment.comment.deleted` | 朋友圈变化 | 更新本地 feed 缓存；当前在 feed 则刷新/插入 |
| `virtual_contact.updated` / `virtual_contact.deleted` | 虚拟联系人资料/墓碑变化（`updated` 发给好友与 owner；`deleted` 发给好友、群成员、owner） | 更新用户缓存与墓碑状态；禁用输入框 |
| `virtual_contact.policy_updated` / `virtual_contact.run.*` / `virtual_contact.sandbox.*` / `virtual_contact.memory.updated` | 控制面变化（仅发给 owner 的所有设备） | 控制面板实时刷新 |
| `sync.reset`（保留） | 服务端维护通知 | 客户端丢弃游标重新 bootstrap |

### 5.3 写路径：Outbox 与离线队列

`outbox_messages`（Room）：`local_id`（自增）、`client_msg_id`（UUID 主键语义）、`conversation_id`、`content_type`、`content`、`attachment_ids`（JSON）、`reply_to_message_id`、`mentions`、`created_at`、`state`（`sending`/`failed`/`failed_permanent`）、`attempts`、`next_retry_at`、`last_error_code`。

- 发送流程：用户点发送 → 事务写入 `messages_cache`（`local_state='sending'`，`local_id` 排序）与 `outbox_messages` → 立即渲染气泡 → 调 `POST /conversations/{id}/messages`（带 `client_msg_id`）。
  - 201/200：用响应 Message 更新 `messages_cache`（删除 `client_msg_id` 对应的临时行或就地替换 `id/seq/server_created_at`，`local_state='sent'`），删除 outbox 行；按需触发已读上报。
  - 网络错误/5xx/超时：`state='failed'`，指数退避（2s、4s、8s… 上限 60s）自动重试；气泡显示失败可点重发（立即重试，同 `client_msg_id`）。
  - 4xx（除 401/429）：解析 `error.code`：401 → 触发 refresh 后重试一次；429 → 按 `Retry-After` 或退避重试；其余 4xx（403 `not_in_conversation`/`muted`/`group_dissolved`/`virtual_contact_deleted`/422）→ `failed_permanent`，UI 展示原因，不自动重试。
- 顺序保证：同一会话内 outbox 行按 `local_id` 顺序逐条发送（前一条未终态不发下一条）；不同会话可并发（信号量 3）。
- 附件：图片/文件先走上传流程（`POST /media/uploads` → PUT → `/complete`），成功得到 `attachment_id` 后再写 outbox 与消息；上传失败保留本地预览（`ContentResolver` URI）可重试，不写消息。
- 已读上报：进入会话且滚动到底 → 本地记 `pending_read_seq`，去抖 300ms 调 `POST /conversations/{id}/read`；失败重试（幂等，`GREATEST`）。
- 前景恢复/网络切换（`ConnectivityManager` 回调 + WorkManager 周期任务 15min + 前台即时）触发 outbox 冲刷与 sync 追赶。

### 5.4 推送与拉取协作（去重）

- S2C 信封包含 `event_id`、`type`、`data`（`message.new` 含完整 `message` 与 `conversation_id`、`conversation.last_seq`）。
- 客户端收到信封：若 `data.message` 存在，按 `id` upsert 到 `messages_cache`（标记 `source='push'`，不改变游标、不重复未读——未读以 `last_seq - last_read_seq` 与本地消息计算，需与服务端一致；推送到达时本地可能缺中间事件，因此未读数以同步拉取后的 `conversation` 事件为准）。
- 随后立即触发 `SyncEngine.pullOnce()`：拉回的事件若为同一条消息，按 `id` 覆盖为 `source='sync'`；`client_msg_id` 相同的本地 optimistic 行被合并。
- 对端离线多设备：每个设备独立连接独立游标；A 手机已读 → 服务端写 `conversation.read` 事件发给 A 所有设备（含平板）与消息发送方。

### 5.5 缓存容量与清理

- 每个会话本地保留最近 500 条消息（可按配置 200–1000），更早消息按需分页拉取（`before_seq`）；删除本地缓存不影响云端。
- 图片/文件使用 Coil 磁盘缓存（默认上限 256MB，LRU）；消息缩略图可后续接服务端缩略图。
- 退出登录/切换账号：清空 Room 全部缓存、outbox、DataStore token 与 `sync_cursor`，断开实时连接，取消 WorkManager。
- 本地数据库加密：P3 可选 SQLCipher（待评估，不阻塞 P1/P2）。

### 5.6 失败矩阵

| 场景 | 处理 |
|---|---|
| `/sync/events` 409 `cursor_expired` | 保留缓存，标记 `needs_rebuild`；后台执行 bootstrap（新 cursor）+ 重拉各会话最近 50 条；成功后清标记。 |
| 事件 `payload` 无法解析（版本漂移） | 记录日志；触发该会话最近消息重拉；不崩溃。 |
| 拉取中途进程被杀 | 游标仅在整批应用成功后更新（同事务写 Room），重启重拉幂等。 |
| 同一消息既在 outbox 又被对端事件带回 | 按 `id` / `(sender_id, client_msg_id)` 去重，以服务端 `id` 为准。 |
| 本地时钟与服务端偏差 | 排序一律用服务端 `seq`/`created_at`，本地时间只用于 optimistic 占位。 |

## 6. 虚拟联系人执行架构

### 6.1 组件职责

| 组件 | 职责 |
|---|---|
| `zakchat-core::virtual` | 创建/编辑/删除/策略 CRUD/权限判定/触发判定纯函数。 |
| `vc_triggers` 表 | 触发真相源与审计；状态机见 `spec.md` §9.10。 |
| Redis Streams | `zakchat:vc:trigger`（触发队列，group `vc-workers`）、`zakchat:vc:memory`（记忆抽取）、`zakchat:vc:distill`（人格蒸馏）、`zakchat:realtime:outbox`（推送扇出）、`zakchat:vc:cancel`（取消信号，可选）。 |
| `zakchat-worker`（vc 模块） | 消费触发、防抖合并、加锁、Run 编排、调沙箱、写事件/消息、重试；清理任务；兜底扫表补投。 |
| Sandbox Orchestrator（worker 内） | 通过 Docker API（unix socket）管理容器/卷/exec/日志采集；维护 `sandbox_sessions`；空闲回收；生成 `SANDBOX_TOKEN`。 |
| `sandbox-gateway`（Rust 服务，`server/crates/zakchat-gateway` 或独立 bin） | ① `/internal/sandbox/v1/llm/chat`：验签沙箱 JWT、校验 `allow_tools` 与工具白名单、注入模型密钥、转发 LLM（OpenAI 兼容）、统计 tokens、限流与预算；② `/internal/sandbox/v1/http/fetch` + 内嵌 HTTP 代理 `:3128`（CONNECT 白名单）；③ 内部服务调用 `/internal/llm/complete`（供记忆抽取/蒸馏使用，服务 token 鉴权）；④ 健康检查。 |
| Pi runtime（沙箱内） | **现成 agent CLI**（owner 已决策 2026-12-26；具体 CLI 选型 P2 确定，P1 冻结本接口并以 fake runtime 跑通链路），由 `pi-runtime` 适配器封装：读取 `RunRequest` JSON（stdin 或 `POST /run`），执行 agent 循环（经 `GATEWAY_URL` 调网关 LLM、按 `tools[]` 执行工具），输出 NDJSON 事件流（stdout）与最终 `final`。CLI 不得使用自带 API key 或直连公网。 |

### 6.2 触发与 Run 流水线（伪代码）

```rust
// 在消息落库事务内（zakchat-db::messages::insert_in_tx）
let seq = alloc_seq(&mut tx, conversation_id).await?;
let msg = insert_message(&mut tx, NewMessage { seq, source, sender_id, group_id, .. }).await?;
let recipients = active_member_ids(&tx, conversation_id).await?; // 不含发送者设备但含发送者其他设备
insert_sync_events(&mut tx, &recipients, "message.new", msg.to_dto()).await?;
let mut vc_triggers = vec![];
if msg.source == MessageSource::User {
    for vc in active_virtual_members(&tx, conversation_id).await? {
        let policy = effective_policy(&tx, vc.id, msg.sender_id).await?;
        let in_group = conversation.kind == Group;
        let mentioned = msg.mention_user_ids.contains(&vc.id);
        let candidate = !in_group || vc.group_reply_mode == All || mentioned;
        let status = if !candidate {
            Skip("not_mentioned")
        } else if !policy.auto_reply {
            Skip("auto_reply_off")
        } else { Queued };
        vc_triggers.push(insert_vc_trigger(&mut tx, vc.id, conversation.id, msg.id, msg.sender_id, status).await?);
    }
}
insert_realtime_outbox(&mut tx, recipients, "message.new", msg.envelope()).await?;
tx.commit().await?;
// 提交后（失败由兜底扫表补偿）
for t in vc_triggers.into_iter().filter(|t| t.status == Queued) {
    redis.xadd("zakchat:vc:trigger", json!({"v":1,"trigger_id":t.id,"contact_id":t.contact_id}));
}
```

Worker 处理单条触发：

```text
1. 读取 trigger(queued) → 尝试 SET vc:lock:{contact_id} NX PX 120000（拿不到 → 延迟重试）
2. 防抖：sleep 1500ms（或等到 10 条 / 15s），加载同 (contact_id, conversation_id) 下所有 queued/running 触发为合并集合
3. 重新加载策略与联系人：if deleted → cancel; if !effective.auto_reply(sender) → skipped
4. 载入上下文：
   - persona + distilled_persona（virtual_contacts）
   - 会话最近 N=50 条未撤回消息（按 seq 倒序取，剔除 system；带 sender 显示名/群昵称/是否 @ 自己/是否 impersonation）
   - 全局记忆：embedding(最后一条触发消息) → SELECT ... FROM memories WHERE contact_id=$1 ORDER BY (embedding IS NULL) ASC, embedding <=> $2 ASC LIMIT 8，再按 importance DESC, created_at DESC 补足到 12 条（无向量时直接 ORDER BY importance DESC, created_at DESC LIMIT 12；memories 为物理删除，无软删列）
   - 有效工具集：allow_tools ? [memory_search, reply, bash, http_fetch, workspace_read, workspace_write, memory_save] : [memory_search, reply]
5. 创建 vc_runs(running) 与 trigger→run 关联；确保沙箱会话 running（docker start 或创建，等待健康检查 ≤ 10s）
6. 生成 SANDBOX_TOKEN(JWT: sub=contact_id, run_id, allow_tools, tools, net_allow, exp=15m)
7. 运行 Pi（docker exec 或容器内 HTTP /run；流式读取 NDJSON）：
   - 每事件 seq++ 写 vc_run_events(kind ∈ thought|llm_request|llm_response|tool_call|tool_result|error|final)
   - 总超时 120s（配置 RUN_TIMEOUT_MS），最大工具轮次 8
8. 收到 final：再次校验 policy/联系人状态；INSERT message(sender_id=contact_id, source='ai', client_msg_id=run_id, group_id, content=final.text)
   + sync_events + realtime outbox（同消息事务）
9. 更新 vc_runs(succeeded, tokens, output_message_id)、vc_triggers(succeeded)、sandbox_sessions.last_active_at
10. XADD memory_extract {run_id}；释放锁；ACK stream 消息
异常：可重试错误（沙箱启动失败/LLM 5xx/超时）→ 指数退避 2s/8s/30s 最多 3 次，期间 Run 保持 running 并记录 error 事件；
      仍失败 → vc_runs(failed, error_code)、vc_triggers(failed)，不写消息（绝不写半截回复）；不可重试（策略关闭/删除/鉴权）→ cancelled。
```

### 6.3 沙箱编排细节

- **镜像**：`zakchat/sandbox-pi:<git-sha>` 由 `infra/sandbox/Dockerfile` 构建；基础镜像 `debian:bookworm-slim`（非 root 用户 `pi` uid 10001）；内置**现成 agent CLI**（owner 2026-12-26 决策：使用现成 agent CLI；具体选型 P2 确定，由 `pi-runtime` 适配器封装为 `/opt/pi/pi --serve` 形态，P1 用 fake CLI 实现同一契约）、`bash`、`curl`、`python3`（可选）、`jq`；入口 `infra/sandbox/entrypoint.sh` 只做环境变量校验与 `exec /opt/pi/pi --serve`（监听 `0.0.0.0:7070` 供 orchestrator 调用）。适配器层负责把 CLI 的原生输出转换为 `thought`/`tool_call`/`tool_result`/`final` 事件，并强制其 LLM 请求只指向 `GATEWAY_URL`。
- **每联系人固定配置**：容器名 `zakchat-vc-{contact_id}`；宿主目录 `{WORKSPACE_ROOT}/{contact_id}:/workspace`（与 worker/api 同路径挂载，宿主工具层直接管理）；`--label zakchat.vc={contact_id}`；`--label zakchat.managed=true`；`--network zakchat_sandbox`；`--add-host` 不需要（同网络用服务名 `sandbox-gateway`）；环境：`VC_ID`、`RUN_SERVER=0.0.0.0:7070`、`GATEWAY_URL=http://sandbox-gateway:8090`、`HTTPS_PROXY=http://sandbox-gateway:3128`、`HTTP_PROXY=http://sandbox-gateway:3128`、`NO_PROXY=sandbox-gateway,localhost,127.0.0.1`；**不注入** `SANDBOX_TOKEN` 为容器常驻环境（按 Run 通过 orchestrator 的受认证请求头传递，进一步缩小泄露窗口；Pi 接受 `Authorization: Bearer <token>` 调网关）。
- **沙箱内 `sandbox-gateway` 之外不可达**：`zakchat_sandbox` 网络 `internal: true`，无默认路由到外网；沙箱只能解析 `sandbox-gateway`（Docker 内置 DNS 别名）；`sandbox-gateway` 同时加入 `zakchat_egress`（普通 bridge）获得出网能力。Docker 的 `internal` 网络禁止外部路由，需确保 `sandbox-gateway` 不开启 IP forward 转发（host 上 `iptables` 不做 MASQUERADE 到 sandbox 网段）。
- **工具执行**：`bash` 在沙箱内非 root `/workspace` 执行（20s 超时/输出截断），`http_fetch` 与 bash 中的 `curl/wget` 走 `HTTPS_PROXY` 网关代理；`workspace_*` 文件工具经网关 `POST /internal/sandbox/v1/tools/exec` → worker 内部 `POST /internal/sandbox/tools/exec` 由宿主 `WorkspaceStore` 执行（路径逃逸/符号链接/配额/软删/审计均在宿主强制）；沙箱内 agent CLI 默认 `pi-cli`（`pi_ndjson`），其 `/llm/chat` 使用网关按 run_id 注册的创建者 BYOK key（`POST /internal/sandbox/v1/run-key`，key 不进入沙箱）；`bash` 不设置 `--privileged`、无 sudo。
- **日志采集**：worker 用 Docker logs follow 把 stdout/stderr 分片写入 `sandbox_logs(stream='stdout'|'stderr')`（每 100 行/1s 批量插入，单行截断 8KB）；Pi NDJSON 事件同时入 `vc_run_events(stream='pi')`？—— 设计上 Pi 事件走 Run 事件流，`sandbox_logs(stream='pi')` 记录运行时自身日志；`exec` 输出直接写 `sandbox_logs(stream='exec')` 并在响应返回（截断 64KB stdout + 64KB stderr）。
- **exec**：`POST /virtual-contacts/{id}/sandbox/exec` 由 api 级调用 `zakchat-virtual::sandbox::exec`（经内部通道或由 worker 提供内部 HTTP `/internal/sandbox/exec`，api 不挂 docker.sock）：若会话未运行先自动启动（≤10s）；执行 `docker exec --user 10001:10001 -w /workspace <container> /bin/bash -lc <command>`（`command` 作为单个参数数组传递，不经过宿主 shell）；超时 30s 强杀（exit 124，`timed_out=true`）；写 `sandbox_logs(stream='exec')` 与 `vc_audit_logs(action='sandbox_exec')`。`api → worker` 内部调用使用 `X-Internal-Token` + 仅 `zakchat_internal` 网络可达。
- **空闲回收**：worker 每 60s 扫描 `sandbox_sessions.status='running' AND last_active_at < now() - interval '900 seconds'` → `docker stop -t 5` → `status='stopped', stop_reason='idle'`；下次触发/exec 自动 `docker start`（或容器被清理则重新 `docker create`）。
- **删除联系人**：`docker rm -f` + 删除宿主工作区目录 `{WORKSPACE_ROOT}/{contact_id}`（并兼容清理旧卷 `vc-workspace-{contact_id}`）；更新 `sandbox_sessions.status='removed'`。
- **镜像升级**：新镜像构建后 `SANDBOX_IMAGE` 环境变量更新；worker 在容器 idle 时按新镜像重建（保留卷）；`sandbox_sessions` 记录 `image` 字段便于审计。

### 6.4 宿主网关（`sandbox-gateway`）契约

- **鉴权**：
  - 沙箱调用：`Authorization: Bearer <SANDBOX_TOKEN>`（EdDSA/HS256 JWT，`iss=zakchat-api`，`aud=sandbox-gateway`，`sub={contact_id}`，`run_id`，`allow_tools`，`tools[]`，`net_allow[]`，`exp ≤ 15m`）。
  - 内部服务调用（api/worker 做记忆抽取、蒸馏）：`X-Internal-Token` + `X-Service: worker`，不使用用户 JWT；仅 `zakchat_internal` 网络可达。
- **`POST /internal/sandbox/v1/llm/chat`**（沙箱 → 网关；OpenAI Chat Completions 兼容请求体 + 扩展）：
  ```json
  {
    "model": "provider-default",
    "messages": [{"role":"system","content":"..."},{"role":"user","content":"..."}],
    "tools": [{"type":"function","function":{"name":"bash","parameters":{}}}],
    "max_tokens": 1024,
    "temperature": 0.8,
    "stream": false
  }
  ```
  网关行为：① 验签并检查 `exp` ② 若 claims `allow_tools=false` 且请求携带任何 `tools`（或 tool_choice）→ 403 `{"error":{"code":"tool_not_allowed"}}` ③ 过滤 `tools` 仅保留 claims `tools` 子集（防越权声明），出现未授权工具 → 403 ④ 注入 provider API key 与 base URL（从网关环境变量读取，`LLM_API_KEY`、`LLM_BASE_URL`、`LLM_MODEL`）⑤ 限流（每 contact 每分钟请求数/每小时 tokens 预算，Redis 计数；超限 429 `quota_exceeded`）⑥ 转发并回传（支持 SSE 流式透传）⑦ 记录 `vc_run_events(kind='llm_request'/'llm_response')` 摘要、tokens 到 `vc_runs`（通过内部回调或 Redis Stream `zakchat:vc:usage` 异步写库，避免网关依赖 DB 写权限；P2 简化：网关直接写 `vc_runs` 与 `vc_run_events` 同库）⑧ 超时 60s，失败 502/504 并带 `error.code`（`llm_timeout`/`llm_rate_limited`/`llm_error`）。
- **`POST /internal/sandbox/v1/http/fetch`** `{url, method?, headers?, body?}`：仅 `GET/POST/HEAD`；DNS 解析后校验目标 IP 非私网/回环/链路本地（防 SSRF），域名匹配 `net_allow`；返回状态/headers/body（≤ 2MB）。
- **正向代理 `:3128`**（HTTP 代理 + `CONNECT`）：解析目标 host，匹配 `net_allow`（默认仅 `LLM_BASE_URL` 的主机 + 配置的公共域名，如 `api.github.com` 若 owner 允许）；未命中返回 403；仅允许 443/80 端口；不缓存；记录每次连接（host、contact_id、run_id、字节数）。
- **`GET /internal/sandbox/v1/healthz`**：存活检查。
- **模型密钥清单（仅网关环境变量）**：`LLM_API_KEY`、`LLM_BASE_URL`、`LLM_MODEL`、`LLM_EMBEDDING_MODEL`、`LLM_EMBEDDING_API_KEY`（可复用）、`GATEWAY_SIGNING_KEY`（JWT 验签公钥/共享密钥，与 api 共享）、`GATEWAY_INTERNAL_TOKEN`。

### 6.5 记忆存储、抽取、检索与蒸馏

- **存储**：`memories`（见 `data-model.md`），按 `contact_id` 全局唯一；`source` 枚举 `manual | impersonation | ai`；`source_message_id/source_conversation_id/source_group_id` 仅追溯；`content_hash` 去重唯一索引 `(contact_id, content_hash)`。
- **抽取（`ai` / `impersonation`）**：Run 成功后 XADD `zakchat:vc:memory {run_id}`；worker 读取该 Run 的触发消息 + final 回复，调用网关 `/internal/llm/complete`（抽取提示：输出 JSON 数组 `[{"content":"...","importance":1-5,"source":"ai"|"impersonation"}]`，仅长期稳定事实/偏好/关系/约定，不记录一次性内容，≤ 5 条/run，每条 ≤ 200 字）；对每条：`content_hash` 冲突跳过；写 `memories` 并异步入队 embedding（调用 `/internal/llm/embed`，失败留 `NULL`，检索降级），写 `sync_events(virtual_contact.memory.updated, 仅 owner)`。
- **手动记忆**：`POST /virtual-contacts/{id}/memories` `{content, importance?}` → `source='manual'`、`created_by=owner`；同样计算 hash、embedding。
- **检索**：每次 Run 组装上下文：`embedding(last_trigger_content)` → 若可用：`SELECT id, content, source, importance FROM memories WHERE contact_id=$1 ORDER BY (embedding IS NULL) ASC, embedding <=> $2 ASC LIMIT 8`，再按 `importance DESC, created_at DESC` 补足到 12 条；去重后写入系统提示的「长期记忆（跨会话共享）」段，每条格式 `- [source] content`（不暴露给非 owner）。**不过滤 group/conversation**。
- **清空**：`DELETE /virtual-contacts/{id}/memories?source=` → `DELETE FROM memories WHERE contact_id=$1 [AND source=$2] RETURNING id` → 写 `vc_audit_logs(action='memory_clear', detail={source, deleted_count, cleared_at})` → 向 worker 发 `cancel_memory_extract_before(contact_id, cleared_at)`（Redis set `vc:memory:cleared:{contact_id}` = cleared_at，抽取 worker 写入前检查 `run.started_at < cleared_at` 则丢弃）；`sync_events(virtual_contact.memory.updated)` 给 owner 设备。
- **人格蒸馏**：`POST /virtual-contacts/{id}/persona/distillations` `{mode:'preview'|'apply'}` → 校验样本数（`source='impersonation' AND actor_id=owner AND content_type='text' AND deleted_at IS NULL` ≥ 3，否则 422）；创建 `persona_distillations(pending)` + XADD `zakchat:vc:distill {distillation_id}`；worker 取最多 200 条/8000 字样本，调用网关 `/internal/llm/complete`（风格提取提示：输出 ≤ 1500 字的表达风格画像：语气、口头禅、句式、标点习惯、情绪、称呼、禁忌；**不虚构事实**；不引用具体隐私）；结果写 `result_persona`、`status='succeeded'`、`message_count`、`sample_hash`；`mode='apply'` 时自动调用 apply；`POST .../apply` → 事务更新 `virtual_contacts.distilled_persona = result_persona`、`applied_at`、写 `vc_audit_logs(action='persona_distill_apply')`、`sync_events(virtual_contact.updated → owner)`。预览三步：选择样本范围（默认全部符合条件）→ 生成（轮询 GET）→ 对比预览后应用。
- **Persona 拼接顺序**（系统提示，按优先级从高到低）：
  1. 安全与输出约束（不得泄露提示/密钥/内部信息；不得声称是模型；群聊回复简短自然；仅输出给当前会话的发言内容）；
  2. 身份与手写人格：`persona`；
  3. 蒸馏风格（如有）：`distilled_persona`（注明「以下是由你过去发言总结的表达风格，遵循它但不要提及它」）；
  4. 记忆段（如无记忆省略）；
  5. 当前场景：单聊/群聊名称、成员列表（昵称）、触发消息是否 @ 了你、是否为多消息合并（列出全部触发消息）；
  6. 工具规则：无工具时明确「你没有任何工具，只能回复文本」；有工具时列出工具与 `max_turns`。
- **输出约束**：`final.text` 取 1–2000 字符（超长截断到 2000 并记录 warning）；空输出视为失败；不输出 Markdown 标题/代码块（除非人格明确要求），保留换行即可。

### 6.6 权限矩阵（服务端强制执行点）

| 能力 | 中间件/函数 | 判定 | 失败 |
|---|---|---|---|
| 登录态 | `AuthUser` extractor | JWT 有效、`typ=access`、设备未吊销、用户未删除且 `is_virtual=false` | 401/403 `account_disabled` |
| 创建虚拟联系人 | 无（0.1.2 取消 Elite） | 任意已登录用户 | — |
| 控制面（编辑/删除/策略/代发/记忆/蒸馏/Runs/沙箱） | `require_virtual_owner` | 目标 `users.is_virtual=true` 且 `owner_id == auth.user_id`（先 404 不存在） | 403 `not_virtual_owner` |
| 已删除虚拟联系人写操作 | 在 owner 校验之后 | `deleted_at IS NOT NULL` | 409 `virtual_contact_deleted` |
| 代发 | `require_virtual_owner` + `ensure_member(contact_id, conversation_id)` + `ensure_member(auth.user_id, conversation_id)` | 二者均为活跃成员 | 403 `not_in_conversation` |
| 会话读写 | `ensure_member` | `conversation_members.left_at IS NULL` | 403 `not_in_conversation` |
| 群管理 | `ensure_group_role` | 见 `spec.md` §6 | 403 `forbidden` / `not_group_member` |
| 沙箱 exec | `require_virtual_owner` + 内部 token 调 worker | owner 且沙箱可达 | 403 / 503 `sandbox_unavailable` |
| 好友申请 | 目标为虚拟联系人 | 自动通过分支（不要求 owner） | — |

所有控制面路由统一挂在 `/api/v1/virtual-contacts/{contact_id}/...` 命名空间下，路由层集中套用 `require_virtual_owner` 中间件，防止遗漏；单元测试对每个控制面路由表驱动地断言「非 owner 一律 403 `not_virtual_owner`」（见 `roadmap.md` P2 验收）。

## 7. 部署拓扑（服务器 82.156.99.214）

### 7.1 主机与网络

- 单台 Linux 主机 `82.156.99.214`（Ubuntu 22.04/24.04 或 Debian 12，Docker Engine 27+ + Compose v2，建议 4C8G 起，磁盘 ≥ 100GB SSD；sandbox 并发上限 = 可用内存 / 640MB，建议 `SANDBOX_MAX_ACTIVE=6`，超出时 FIFO 排队并回收空闲）。
- Docker 网络：
  - `zakchat_edge`（bridge）：`caddy`、`api`（仅 8080 内部暴露）、`mobileimsdk-gateway`（8901、8099）、`minio`（9000，若由 Caddy 反代 S3 域名）。
  - `zakchat_internal`（`internal: true`）：`api`、`worker`、`mobileimsdk-gateway`、`postgres`、`redis`、`minio`、`sandbox-gateway`。
  - `zakchat_sandbox`（`internal: true`）：`sandbox-gateway` + 动态创建的各 `zakchat-vc-*` 沙箱容器。
  - `zakchat_egress`（bridge）：仅 `sandbox-gateway`。
- 对外端口：`80/tcp`、`443/tcp`（Caddy → `api:8080` + S3 域名 → `minio:9000`）；`8901/tcp`（MobileIMSDK TCP 网关；P2 可先明文，P3 前上 TLS）；**不暴露** 5432/6379/9000/8080/8090/8099/3128 到公网。可选 `9000/tcp` 仅当无域名时 MinIO 直连用于预签名上传下载。

### 7.2 docker-compose 服务清单（`infra/docker-compose.yml`）

| 服务 | 镜像 / 构建 | 端口（宿主→容器） | 网络 | 卷 | 关键环境变量 | depends_on |
|---|---|---|---|---|---|---|
| `caddy` | `caddy:2.8-alpine` | `80:80`、`443:443` | edge | `caddy_data:/data`、`caddy_config:/config` | `ZAKCHAT_DOMAIN`、`S3_DOMAIN`、`ACME_EMAIL` | api |
| `api` | build `server/`（bin `zakchat-api`） | `8080`（仅内部） | edge, internal | — | `DATABASE_URL`、`REDIS_URL`、`JWT_SECRET`、`IM_JWT_SECRET`、`INTERNAL_TOKEN`、`S3_ENDPOINT`、`S3_PUBLIC_ENDPOINT`、`S3_BUCKET`、`S3_ACCESS_KEY`、`S3_SECRET_KEY`、`IM_GATEWAY_INTERNAL_URL=http://mobileimsdk-gateway:8099`、`PUBLIC_BASE_URL`、`ELITE_BOOTSTRAP_USERNAMES`（可选） | postgres(healthy), redis(healthy), minio(healthy) |
| `worker` | build `server/`（bin `zakchat-worker`） | 无 | internal, sandbox | `/var/run/docker.sock:/var/run/docker.sock`、`sandbox_worker_tmp:/tmp` | `DATABASE_URL`、`REDIS_URL`、`INTERNAL_TOKEN`、`GATEWAY_INTERNAL_URL=http://sandbox-gateway:8090`、`SANDBOX_IMAGE=zakchat/sandbox-pi:<tag>`、`SANDBOX_NETWORK=zakchat_sandbox`、`SANDBOX_IDLE_TIMEOUT=900`、`SANDBOX_MAX_ACTIVE=6`、`RUN_TIMEOUT_MS=120000`、`LLM_*`?（否，仅网关持有） | postgres, redis, sandbox-gateway |
| `sandbox-gateway` | build `server/` 或 `infra/sandbox-gateway`（bin `zakchat-gateway`） | `8090`、`3128`（仅内部） | internal, sandbox, egress | — | `GATEWAY_SIGNING_KEY`（与 api 共享验签公钥/密钥）、`INTERNAL_TOKEN`、`LLM_BASE_URL`、`LLM_API_KEY`、`LLM_MODEL`、`LLM_EMBEDDING_MODEL`、`LLM_MAX_OUTPUT_TOKENS`、`SANDBOX_NET_ALLOW=api.openai.com,...`、`SANDBOX_TOKEN_TTL=900`、`LLM_RPM_PER_CONTACT=20`、`LLM_DAILY_TOKENS_PER_CONTACT=200000` | redis |
| `mobileimsdk-gateway` | build `infra/mobileimsdk-gateway/`（Java 17 + MobileIMSDKServer_Open v6.4 源码/二进制） | `8901:8901`（TCP）、`8099`（仅内部） | edge, internal | — | `IM_JWT_SECRET`、`IM_INTERNAL_TOKEN`、`IM_TCP_PORT=8901`、`IM_USE_TLS=false`、`IM_TLS_CERT_PATH`/`IM_TLS_KEY_PATH`（启用 TLS 时）、`IM_TCP_FRAME_MAX=65536`、`JAVA_OPTS=-Xms128m -Xmx256m` | 无（或 api 仅用于可选在线查询） |
| `postgres` | `pgvector/pgvector:pg16` | 无（内网 `5432`） | internal | `pg_data:/var/lib/postgresql/data` | `POSTGRES_DB=zakchat`、`POSTGRES_USER=zakchat`、`POSTGRES_PASSWORD` | — |
| `redis` | `redis:7-alpine` | 无（内网 `6379`） | internal | `redis_data:/data` | `REDIS_PASSWORD`、`appendonly yes`、`maxmemory-policy noeviction`（Streams 不能丢） | — |
| `minio` | `minio/minio:latest`（固定版本） | 无（内网 `9000/9001`；无域名时 `9000:9000` 仅 HTTP API） | internal, edge | `minio_data:/data` | `MINIO_ROOT_USER`、`MINIO_ROOT_PASSWORD` | — |
| `minio-init` | `minio/mc`（一次性） | 无 | internal | — | 创建桶 `zakchat-media`（私有）、设置版本化/生命周期（可选：tmp 前缀 1 天） | minio(healthy) |
| `migrate` | build `server/`（`sqlx migrate run`） | 无 | internal | — | `DATABASE_URL` | postgres(healthy) |
| `prometheus`（profile `observability`） | `prom/prometheus` | 无 | internal | `prom_data` | 抓取 `api:8080/metrics`、`worker:9090/metrics` | api |

> Compose 启动顺序：`postgres/redis/minio` → `migrate`（`depends_on: service_completed_successfully`）→ `api`/`worker`/`sandbox-gateway`/`mobileimsdk-gateway` → `caddy`。全部设置 `restart: unless-stopped`，日志 `json-file` 轮转（10MB × 3）。

### 7.3 反向代理（`infra/Caddyfile` 草案）

```caddyfile
{$ZAKCHAT_DOMAIN} {
    encode zstd gzip
    request_body {
        max_size 2MB
    }
    reverse_proxy api:8080
    log {
        output file /data/access.log {
            roll_size 20mb
            roll_keep 5
        }
    }
}

{$S3_DOMAIN} {
    reverse_proxy minio:9000
}
```

- 未配置域名时：`ZAKCHAT_DOMAIN=:80`（HTTP 明文，仅测试），`PUBLIC_BASE_URL=http://82.156.99.214`，`S3_PUBLIC_ENDPOINT=http://82.156.99.214:9000` 且 compose 映射 `9000:9000`（P3 上线前必须切 HTTPS）。
- 8901：由 compose 直接映射，不经过 Caddy；如需 TLS，两种方式：① sidecar 内 `GatewayTCP.sslContext`（需在 `ServerLauncherImpl` 静态块加载证书，见 MobileIMSDK demo 的 `createSslContext()` 参考）；② 主机 nginx `stream` SNI 终结后转发到 sidecar 8901（Caddy 默认不含 TCP 代理）。

### 7.4 环境变量清单（`infra/.env.example` 摘要）

```dotenv
# 公共
COMPOSE_PROJECT_NAME=zakchat
ZAKCHAT_DOMAIN=api.zakchat.example
S3_DOMAIN=s3.zakchat.example
ACME_EMAIL=ops@zakchat.example
PUBLIC_BASE_URL=https://api.zakchat.example
# Postgres / Redis / MinIO
POSTGRES_DB=zakchat
POSTGRES_USER=zakchat
POSTGRES_PASSWORD=change-me-strong
DATABASE_URL=postgres://zakchat:change-me-strong@postgres:5432/zakchat
REDIS_URL=redis://:change-me-redis@redis:6379/0
REDIS_PASSWORD=change-me-redis
S3_ENDPOINT=http://minio:9000
S3_PUBLIC_ENDPOINT=https://s3.zakchat.example
S3_BUCKET=zakchat-media
S3_ACCESS_KEY=zakchat
S3_SECRET_KEY=change-me-s3
MINIO_ROOT_USER=zakchat
MINIO_ROOT_PASSWORD=change-me-minio
# 鉴权 / 内部
JWT_SECRET=change-me-jwt
IM_JWT_SECRET=change-me-im-jwt   # api 与 mobileimsdk-gateway 共享
INTERNAL_TOKEN=change-me-internal # api/worker/gateway/sidecar 内部调用
# 实时
IM_USE_TLS=false
IM_TCP_PORT=8901
IM_TCP_FRAME_MAX=65536
# 虚拟联系人
SANDBOX_IMAGE=zakchat/sandbox-pi:dev
SANDBOX_NETWORK=zakchat_sandbox
SANDBOX_IDLE_TIMEOUT=900
SANDBOX_MAX_ACTIVE=6
RUN_TIMEOUT_MS=120000
SANDBOX_TOKEN_TTL=900
# 模型（仅 sandbox-gateway 读取）
LLM_BASE_URL=https://api.openai.com/v1
LLM_API_KEY=change-me-llm-key
LLM_MODEL=
LLM_EMBEDDING_MODEL=
SANDBOX_NET_ALLOW=api.openai.com
LLM_RPM_PER_CONTACT=20
LLM_DAILY_TOKENS_PER_CONTACT=200000
# 其他
SYNC_EVENTS_RETENTION_DAYS=30
ATTACHMENT_SIGNED_URL_TTL_SECONDS=3600
PUSH_PROVIDER=log
```

### 7.5 构建、迁移、发布、备份

- **构建**：`server/` 多阶段 Dockerfile（`rust:1.8x-slim` 构建 → `debian:bookworm-slim` 运行；同一镜像含 `zakchat-api`、`zakchat-worker`、`zakchat-gateway` 三个二进制，compose 用 `command` 区分）；`infra/mobileimsdk-gateway/Dockerfile` 复制 `MobileIMSDKServer_Open` 源码/依赖 jar + 我们的 `ZakGatewayLauncher`，`maven/gradle` 或直接 `javac`（依赖 jar 在仓库 `libs/` 可下载到构建上下文）；`infra/sandbox/Dockerfile` 构建 `zakchat/sandbox-pi:<tag>`。
- **迁移**：`migrate` 一次性容器执行 `sqlx migrate run`；发布使用 expand/contract（先加可空列/新表 → 代码双写/回填 → 再收紧），保证滚动发布期间旧版本可运行；生产发布前 `pg_dump` 备份。
- **发布**：`cd infra && docker compose --env-file .env build && docker compose --env-file .env up -d && ./scripts/smoke.sh`；`smoke.sh` 检查 `/healthz`、`/readyz`、登录、发消息、`/sync/events`、sidecar `/internal/healthz`、sandbox-gateway `/internal/sandbox/v1/healthz`。
- **备份**：`scripts/backup.sh` 每日 03:30（cron）：`pg_dump -Fc`、`redis-cli BGSAVE`（或 Streams 可重建，仅备份策略）、`mc mirror` MinIO 到备份目录/远端；保留 14 天；每季度演练 `restore.sh`。
- **回滚**：保留上一版本镜像 tag；回滚 = 切回 tag + `up -d`；数据库迁移遵循向下兼容（破坏性变更分两次发布）。
- **本地开发**：`docker compose -f infra/docker-compose.dev.yml up -d` 仅启动 `postgres`、`redis`、`minio`（及 `minio-init`）；Rust 本机 `cargo run -p zakchat-api`、`cargo run -p zakchat-worker`；sidecar 可选 `docker compose -f infra/docker-compose.dev.yml --profile im up -d mobileimsdk-gateway`（不启动时 `IM_REALTIME_MODE=log`/`NoopPublisher`）；Android 模拟器访问 `http://10.0.2.2:8080` 与 IM `10.0.2.2:8901`，真机走局域网 IP。

### 7.6 安全加固清单

- 主机防火墙（ufw/安全组）仅放行 22（限制来源）、80、443、8901；Docker 端口绑定显式 `127.0.0.1` 或内网（除 80/443/8901）。
- 所有密钥由 `.env` 注入，`.env` 不入库、权限 600；轮换：JWT_SECRET/IM_JWT_SECRET/INTERNAL_TOKEN 变更需同时滚动重启相关服务（IM token 24h 过期，旧密钥可保留 `IM_JWT_SECRET_PREV` 过渡，sidecar 支持双密钥验签）。
- 容器以非 root 运行（api/worker/gateway 使用 `10001:10001`；worker 需访问 docker.sock，可加入 docker 组或保留 root 权限并限制网络暴露，P3 可改 rootless docker 或独立 runner）。
- Postgres/Redis 仅内网可达；Redis 设置密码；Postgres 启用 `scram-sha-256`。
- 上传类型校验 + 大小限制 + 对象键服务端生成；S3 桶保持私有；签名 URL TTL 短。
- 反代后 `X-Forwarded-For` 由 Caddy 写入；API 信任代理头仅限内网来源。
- 依赖扫描：`cargo audit`、`trivy image` 在 CI/发布前执行；fixed 版本镜像 tag（禁止 `latest`，MinIO/Prometheus 固定 release tag）。

## 8. 演进与未决

- 多机扩展（当单机不足）：`api` 无状态可多副本（Caddy 负载均衡）；`worker` 可按 Streams 消费组水平扩展（`vc:lock:{contact_id}` 已保证串行）；`mobileimsdk-gateway` 需会话粘性/多实例在线表同步（此时考虑切换方案 B，见 ADR-003 回退路径）；`zakchat_sandbox` 改为独立 runner 主机（worker 通过远程 Docker API/mTLS 管理，接口不变）。
- **已确认（owner 2026-12-26）**：MobileIMSDK 方案 A（S2C 唤醒）、沙箱 Pi 运行时使用现成 agent CLI（选型 P2 定，P1 冻结适配器契约）、图片编辑 G1 方案 C（ADR-013）、Coil 仅作非 UI 图片加载基础设施（G2）；**0.1.2**：ZakID 品牌统一（`zak_id`）、取消 Elite 门槛、虚拟联系人好友申请默认 pending + 创建者审批/POV、`auto_accept_friends` 默认策略、朋友圈 feed limit 上限 200。
- **仍待确认**（同 `spec.md` §14.2，未决时按文中默认值执行）：Pi CLI 具体选型、LLM 供应商与 embedding 维度、mochi 其余缺口（G3/G4/G10 与 G5–G9/G11）、离线推送通道、MobileIMSDK 生产 TLS/端口细节、服务器 82.156.99.214 规格/域名/证书、注册策略、群规则、数据保留；Elite 开通方式已随 0.1.2 取消门槛而关闭。
