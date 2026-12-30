# ZakChat 产品规格（P0）

> 状态：Draft v1.1（2026-12-29，WP-6 按 0.1.7 实现与 gap 报告回写；0.1.8 服务端能力以 `server/README.md` 与 `EasonZhao/zakchat-rust-server` 分支为准）｜适用里程碑：P1–P3｜配套文档：[architecture.md](architecture.md)、[data-model.md](data-model.md)、[openapi.yaml](openapi.yaml)、[mochi-components.md](mochi-components.md)、[roadmap.md](roadmap.md)
>
> 本文档是 ZakChat 的功能与验收基线。字段名、枚举值、接口路径、错误码必须与 `openapi.yaml` 和 `data-model.md` 保持一致；如有冲突，以本文档的产品语义为准并同步修订其余文档。

## 0. 术语与约定

| 术语 | 定义 |
|---|---|
| 真人用户 | `users.is_virtual = false` 的账号，可登录、加好友、私聊、群聊、发朋友圈。 |
| 虚拟联系人 | `users.is_virtual = true` 的正式用户，拥有 `userId` 与 `zakId`，与真人共用 `users` 表、好友关系、会话、消息、群成员模型。唯一区别：**只有创建者能让它开口**；不能登录。 |
| 创建者（owner） | `users.owner_id = 创建者 userId` 的真人用户。 |
| Elite（历史字段） | `users.is_elite` 字段保留以兼容旧数据/响应，但 **0.1.2 起不再作为任何门槛**：创建虚拟联系人仅要求已登录。 |
| zakId | 每个用户（含虚拟联系人）唯一、不可变、可搜索的短 ID，格式 `^[a-z0-9_]{4,24}$`。 |
| 直接会话 | `conversations.type = 'direct'`，两个成员的一对一会话。 |
| 群会话 | `conversations.type = 'group'`，与 `groups` 一一对应。 |
| 代发（impersonation） | 创建者以虚拟联系人的身份发出消息，`messages.source = 'impersonation'`、`actor_id = 创建者 id`。 |
| 人格（persona） | `virtual_contacts.persona` 为创建者手写人设；`distilled_persona` 为从创建者代发语料蒸馏出的表达风格。 |
| 记忆（memory） | 虚拟联系人全局唯一的一份长期记忆，`memories.source ∈ {manual, impersonation, ai}`。 |
| 触发器（trigger） | 一条消息满足条件后生成的异步任务 `vc_triggers`。 |
| Run | 一次 AI 推理执行 `vc_runs`，包含若干 `vc_run_events`（思考、工具调用、LLM 调用、结果）。 |
| 沙箱 | 每个虚拟联系人独占的 Docker 容器，内含 Pi 运行时与可选工具，空闲回收。 |
| 撤回窗口 | 普通消息 120 秒；创建者撤回自己虚拟联系人的消息不受时间限制。 |

通用约定：

- 所有 ID 为 UUID（服务端生成 UUIDv7，客户端生成的 `client_msg_id` 为 UUIDv4/v7）。时间均为 UTC ISO-8601（`2026-12-26T10:00:00Z`）。
- 列表分页统一 `cursor`（不透明字符串）+ `limit`；消息历史用 `before_seq` / `after_seq` + `limit`。响应统一返回 `items`、`next_cursor`（或 `next_before_seq`/`next_after_seq`）、`has_more`。
- 错误响应统一 `{"error":{"code":"...","message":"...","details":{},"request_id":"..."}}`，完整错误码见 §11 与 `openapi.yaml`。
- 除特别说明外，「好友」指 `friendships.status = 'accepted'` 的双向关系；创建者与自己的虚拟联系人之间在建号时自动建立好友关系。
- 客户端 UI 100% 使用 mochi-compose 现成组件（硬约束），页面与组件映射见 [mochi-components.md](mochi-components.md)；mochi 缺口单独列出，未获 owner 决策前不实现、不自写组件。

## 1. 产品定位与原则

1. **独立产品**：ZakChat 为独立品牌（历史背景：自旧项目另起炉灶），全新服务端（Rust，不依赖外部旧服务）与全新 Android 客户端，云端数据 + 本地缓存，Android 先行。
2. **界面与交互**：全部界面由 mochi-compose 0.7.1 组件构建，强调协调、丝滑、深色/浅色与旧系统回退（Android 6+ / minSdk 23 / compileSdk 36 / Kotlin 2.3）。**质量验收标准：达到 mochi 官方 demo app（`mochi-showcase` / `example` / 官方 demo APK）同等效果**，逐页对照官方 demo 的组件用法、动效与完成度，优先直接复用官方 demo 的组件组合（逐屏验收见 [mochi-components.md](mochi-components.md)、[roadmap.md](roadmap.md)）。
3. **聊天基础设施**：采用成熟开源 IM SDK 的传输能力（推荐方案见 `architecture.md` ADR-003），消息真相源、业务、虚拟联系人全部在 Rust 核心。
4. **虚拟联系人是一等用户**：不是特殊会话、不是 bot 字段，而是 `users` 表中的正式用户；对外表现与真人一致（头像、气泡、群成员、好友、朋友圈可见作者资料），除「只有创建者能让它开口、不能登录」外不设差异。
5. **网络安全边界**：虚拟联系人的模型密钥只在宿主网关，沙箱内永远拿不到明文密钥。
6. **默认液态玻璃（owner 2026-12-26）**：默认启用 mochi 液态玻璃材质（`mochiGlassMaterials`，按官方 demo 效果渲染 Tab 栏、工具栏、菜单、Sheet、Dialog 等浮层）；**仅当运行时检测到模拟器 SwiftShader（软件 GL）不可用时**在启动阶段回退为非玻璃材质，**真机始终保持液态玻璃**；页面/组件不得各自判断外观或玻璃，回退逻辑集中在 `core/ui` 一处并记录日志。
7. **导航结构（owner 2026-12-26；0.1.7 实现回写）**：底部 4 个 Tab —— **主页 / 消息 / 朋友圈 / 我的**。主页为 AI 卡片堆叠页（`HomeCardDeck`：顶卡 + 4 张后叠，可划动轮转/点开展开五张竖卡；默认顺序 智能日程/待处理消息/今日总结/智能建议/智能控制，用户可在右上角排序 Sheet 重排并持久化；空态兜底、无演示数据，见 §7.5）；「消息」页合并聊天与联系人（**标题栏右上角**放置紧凑 `MochiSegmentedControl` 在 聊天/联系人 间切换，见 §5.1）；不再保留独立的「通讯录」底部 Tab。

## 2. 账号与认证

### 2.1 功能列表

| 功能 | 说明 |
|---|---|
| 注册 | `POST /api/v1/auth/register`：`username`（3–32，`[a-z0-9_]`）、`password`（8–72）、`display_name`（1–32）、设备信息；自动生成 `zakId`；首个设备自动登记。 |
| 登录 | `POST /api/v1/auth/login`：`identifier` 为 `username` 或 `zakId` + `password` + `device`。成功返回 `access_token`、`refresh_token`、`user`、`im` 凭证。 |
| 刷新 | `POST /api/v1/auth/refresh`：`refresh_token` + `device_id`。旋转 refresh token；检测到已使用过的旧 token 再次出现时判定重用，吊销整个 token family 并返回 401 `refresh_token_reused`。 |
| 登出 | `POST /api/v1/auth/logout`：吊销当前会话 refresh token 与设备会话，清理推送 token。 |
| IM 凭证 | `POST /api/v1/auth/im-token`：为当前设备重新签发 `im` 登录凭证（`im_user_id`、短期 `token`、网关地址），用于实时通道重连。 |
| 账号属性 | `is_elite`（兼容字段，不再作为权限门槛）、`zakId`、`displayName`、头像、简介。 |
| 虚拟账号限制 | 虚拟联系人无 `username`/`password_hash`，登录接口若命中虚拟账号一律 `403 virtual_login_forbidden`；不可调用注册/登录/刷新/登出之外的任何账号安全接口（改密码、设备管理等）。 |

### 2.2 状态机

```
[anonymous] --register/login--> [authenticated(access 15m, refresh 30d)]
[authenticated] --access 过期--> [needs_refresh] --refresh 成功--> [authenticated]
[needs_refresh] --refresh 失效/重用--> [signed_out]（清本地 token，跳登录页）
[authenticated] --logout / 设备被移除 / 账号被禁用--> [signed_out]
```

- `access_token` 为 JWT（HS256 或 EdDSA，15 分钟），claims：`sub`（userId）、`did`（device_id）、`typ=access`、`exp`、`iat`、`jti`。
- `refresh_token` 为 256-bit 随机不透明串，数据库只存 SHA-256 哈希；30 天有效；每设备一条会话链（`sessions.family_id`）。
- `im` 凭证：`im_user_id` 形如 `u<32位 userId hex>d<12位 device_id 摘要>`；`token` 为 HMAC-SHA256 JWT（`sub=im_user_id`、`uid`、`did`、`typ=im`、`exp` 24h），由 MobileIMSDK 网关用共享密钥离线验签（详见 `architecture.md` ADR-005）。

### 2.3 交互流程

1. 启动 → 读本地 DataStore：有 refresh token 则先展示缓存界面并后台刷新；无则进登录页。
2. 登录页：用户名/zakId + 密码，`MochiLoadingButton` 防连点；成功后写入 token、连接实时通道、拉取 `/sync/bootstrap`。
3. 刷新失败（401 `refresh_token_invalid`/`refresh_token_reused`）：清本地 token 与实时连接，`MochiToast` 提示「登录已失效，请重新登录」，跳转登录页。

### 2.4 空态 / 异常态

| 场景 | 期望表现 |
|---|---|
| 用户名/密码错误 | 401 `invalid_credentials`；不发散账号是否存在。 |
| 虚拟账号尝试登录 | 403 `virtual_login_forbidden`；客户端提示「虚拟联系人账号不能登录」。 |
| 账号已注销/禁用 | 403 `account_disabled`。 |
| 弱网/超时 | 输入保留，错误提示可重试；不自动重复提交密码。 |
| 刷新并发 | 单飞（single-flight）：同一时刻只发一次 refresh，其余请求等待结果；失败统一登出。 |
| 注册用户名/zakId 冲突 | 409 `username_taken` / `zak_id_taken`，表单内联报错。 |

### 2.5 验收标准

- 注册后自动登录并进入主壳；`zakId` 唯一且可被其他账号通过 `/users/by-zak-id/{zak_id}` 查到。
- 虚拟联系人凭 `zakId`（或任何标识）调用 `/auth/login` 返回 403 `virtual_login_forbidden`。
- 同一 refresh token 第二次使用返回 401 `refresh_token_reused`，该设备链下所有 refresh token 立即失效。
- access token 过期后首个请求自动 refresh 并无感重试，成功不跳登录页。
- 登出后 refresh token 失效、实时连接断开、该设备不再收到推送。

## 3. 个人资料、设备与多端

### 3.1 功能列表

| 功能 | 接口 |
|---|---|
| 读取自己 | `GET /api/v1/me`（含 `is_elite`、未读数汇总） |
| 修改资料 | `PATCH /api/v1/me`：`display_name`、`avatar_attachment_id`、`bio`（≤ 200） |
| 修改密码 | `PUT /api/v1/me/password`：`old_password`、`new_password`（成功后吊销其他设备会话） |
| 查看他人资料 | `GET /api/v1/users/{user_id}`、`GET /api/v1/users/by-zak-id/{zak_id}`；返回 `is_virtual`、`deleted_at`、与我的关系 `relationship`（`none|friend|pending_in|pending_out|self`） |
| 搜索用户 | `GET /api/v1/users/search?q=`：按 `zak_id` 精确或 `display_name` 前缀/包含（不区分大小写），排除 `deleted_at IS NOT NULL`；包含虚拟联系人 |
| 设备管理 | `PUT /api/v1/me/devices/{device_id}`（名称、`push_provider`、`push_token`）、`DELETE /api/v1/me/devices/{device_id}`（移除设备并踢下线） |

### 3.2 多端规则

- 同一真人账号可在多台设备同时在线（每设备独立 `device_id` 与 `im_user_id`）；所有设备共享同一份云端数据，通过 `sync_events` 游标同步。
- 每台设备本地缓存独立；消息已读游标按 `conversation_members.last_read_seq` 全局共享（任一设备读到 seq=N，其他设备未读数同步下降）。
- 虚拟联系人**没有**设备与登录会话，不存在「虚拟联系人自己的设备」。
- 删除设备 = 吊销该设备会话 + 断开对应 `im_user_id` 长连接 + 清除推送 token。

### 3.3 异常态与验收

- 修改资料时头像附件必须属于当前用户且 `status='ready'`、`purpose='avatar'`，否则 422 `validation_error`。
- 删除当前正在使用的设备后，本地收到 401 并被登出。
- 修改密码后其他设备 refresh 被吊销、实时连接收到 `kickout` 事件并回到登录页。
- 验收：A 手机与平板登录同一账号，A 手机发出的消息 1 秒内出现在平板；平板标记已读后 A 手机未读数归零。

## 4. 好友关系

### 4.1 功能列表

| 功能 | 接口 | 说明 |
|---|---|---|
| 发送好友申请 | `POST /api/v1/friends/requests`：`{user_id}` 或 `{zak_id}`（历史输入别名 `rain_id` 兼容），可选 `message`（≤ 100） | 唯一键 `(requester_id, addressee_id)` 活跃记录。 |
| 自动通过规则 | — | 0.1.2 起**默认创建 `pending`（201，`auto_accepted=false`）**；目标为虚拟联系人时，仅当该虚拟联系人默认策略 `auto_accept_friends=true` 才自动创建 `accepted`（200，`auto_accepted=true`）并创建直达会话；否则由创建者通过 `/virtual-contacts/{id}/friend-requests/{request_id}/accept|reject` 审批。创建者与自己的虚拟联系人建号时自动成为好友。 |
| 收到的申请 | `GET /api/v1/friends/requests?direction=incoming|outgoing&status=pending` | 分页。 |
| 接受 / 拒绝 | `POST /api/v1/friends/requests/{id}/accept`、`/reject` | 仅 `addressee_id == 自己` 且 `status='pending'` 可操作。 |
| 好友列表 | `GET /api/v1/friends?q=` | 返回 `user` 摘要 + `is_virtual` + `friend_since`；按 `display_name` 排序。 |
| 删除好友 | `DELETE /api/v1/friends/{user_id}` | 双向解除；历史会话保留但不再允许新消息（见 §5.5）。 |
| 关系查询 | `GET /api/v1/friends/status?user_id=` | `relationship` 字段。 |

规则细节：

- 不能加自己（422 `validation_error`）；目标不存在或已删除 → 404 `not_found`；目标虚拟联系人已删除 → 409 `virtual_contact_deleted`。
- 已有 `pending`（任一方向）或 `accepted` → 409 `already_friends`（若已有反向 `pending`，客户端应引导去「接受申请」）。
- 被拒绝后允许重新申请：复用原行，更新 `requester_id/addressee_id`、`status='pending'`、`responded_at=NULL`。
- 删除好友后 `DELETE /friends/{user_id}` 硬删关系行；再次申请需重新走流程（虚拟联系人仍按 `auto_accept_friends` 策略处理）。
- 虚拟联系人不能登录自行发起好友申请；创建者可通过 POV `POST /virtual-contacts/{id}/pov/friends/requests` 代其发起（目标收到正常的 pending 申请）。

### 4.2 状态机

```
none --发送申请(真人)--> pending --接受--> accepted --删除好友--> none
pending --拒绝--> rejected --重新申请--> pending
none --发送申请--> pending (201；目标为虚拟联系人且 default policy auto_accept_friends=false 时由创建者审批)
none --发送申请(目标虚拟联系人且 auto_accept_friends=true)--> accepted (auto_accepted=true, 200)
```

### 4.3 交互流程

1. 搜索页/资料页点击「加好友」→ 调 `POST /friends/requests`。
2. 若 `auto_accepted=true`（仅目标虚拟联系人开启 `auto_accept_friends=true`）：直接进入「已是好友」态，`MochiToast`「已添加，开始聊天吧」，并出现「发消息」按钮；同时服务端已建好（或复用）直接会话。默认 `pending` 时申请人等待对方/虚拟联系人创建者通过。
3. 若 `pending`：资料页按钮变「等待验证」，对方收到 `friend.requested` 同步事件与本地通知。

### 4.4 空态 / 异常态

- 好友列表为空：`MochiEmptyState`「还没有好友」+「搜索用户 / 通过 zakId 添加」按钮。
- 申请列表为空：`MochiEmptyState`「暂无好友申请」。
- 虚拟联系人已删除：资料页显示墓碑态（昵称 + 「该用户已注销」），「加好友」按钮禁用，直接调用接口返回 409 `virtual_contact_deleted`。
- 网络失败：按钮恢复可点，`MochiToast` 错误提示。

### 4.5 验收标准

- 任意真人用户对未删除的虚拟联系人发起好友申请：默认 `pending`（201，`auto_accepted=false`），创建者可用审批接口或面板通过/拒绝；仅当虚拟联系人默认策略 `auto_accept_friends=true` 时自动变为 `accepted`（200）。
- 同一对用户重复申请返回 409 `already_friends`，不产生重复行（数据库唯一索引兜底）。
- 接受申请后双方 `GET /friends` 均出现对方，且双方所有在线设备收到 `friend.accepted` 事件。
- 删除好友后 `relationship` 变 `none`；对虚拟联系人再次申请按当前 `auto_accept_friends` 策略处理（默认 pending）。

## 5. 会话与消息

### 5.1 功能列表

**「消息」页结构（owner 2026-12-26 新增：聊天 + 联系人合并）**：

- 底部 Tab 固定为 **主页 / 消息 / 朋友圈 / 我的**（共 4 个，见 §1 原则 7；主页规格见 §7.5）。
- 「消息」页（`main/messages`）标题栏（`MochiLazyCompactTitleScaffold(title = "消息")`）**右上角** `actions` 放置紧凑分段切换控件 `MochiSegmentedControl(["聊天","联系人"])`（`width=132dp`、高 30dp，`MessagesTab.kt:120-142`；0.1.7 实际实现；不再使用标题栏下方宽 segmented）。标题栏副标题显示「N 个会话」或「N 位好友 / N 个群聊」。
- 「聊天」子页：会话列表（下表全部功能、搜索、筛选 全部/未读/群；搜索占位「搜索会话或消息」，0.1.7 仅匹配会话名+最后消息预览，全文搜索由 MSG-01 补齐）。
- 「联系人」子页：好友列表、好友申请、群列表、添加好友入口（§4、§6、S10）；普通联系人与虚拟联系人同构 `ContactBookEntry`、同字母分组、同菜单，无分区/徽标/专属文案。
- 默认选中「聊天」；两子页各自保留滚动位置、搜索词与筛选状态（`rememberSaveable`/独立 `LazyListState`）；右下角 `MochiFloatingActionButton` 发起聊天/添加好友；底部「消息」Tab 未读角标 = 会话未读总数 + 待处理好友申请数。
- 平板/宽屏（≥840dp）保持 `MochiListDetailScaffold` 双栏：左栏为「消息」页（含切换控件），右栏为当前会话或联系人资料。
- **「消息」页验收**：① 底部 Tab 仅 4 个且为 主页/消息/朋友圈/我的；② 进入消息页默认显示聊天列表；③ 点**右上角**切换控件切到「联系人」再切回，两子页滚动位置/搜索词不丢；④ 好友申请入口/角标联动；⑤ 不存在独立「通讯录」底部 Tab；⑥ 普通联系人与虚拟联系人同构、无虚拟专属文案/徽标。

| 功能 | 接口 | 说明 |
|---|---|---|
| 创建/获取直接会话 | `POST /api/v1/conversations` `{type:"direct", peer_user_id}` | 幂等：存在则返回 200，新建 201。双方须为好友；若对方为虚拟联系人且未删除，要求已是好友（自动通过后即满足）。 |
| 会话列表 | `GET /api/v1/conversations` | 返回 `peer`（直接）或 `group` 摘要（群）、`last_message` 摘要、`last_seq`、`last_read_seq`、`unread_count`、`is_pinned`、`is_muted`；排序：置顶优先，其后按 `last_message_at DESC`。 |
| 会话详情 | `GET /api/v1/conversations/{id}` | 含成员/对方资料与我会话设置。 |
| 会话设置 | `PATCH /api/v1/conversations/{id}` `{is_pinned?, is_muted?}` | 仅影响自己。 |
| 消息历史 | `GET /api/v1/conversations/{id}/messages?before_seq=&after_seq=&limit=` | 默认 `limit=50`，最大 100；结果按 `seq DESC` 返回，`has_more`、`next_before_seq`（最旧 seq）、`next_after_seq`（最新 seq）。 |
| 发消息 | `POST /api/v1/conversations/{id}/messages` | 见 §5.2 请求体；幂等。 |
| 单条消息 | `GET /api/v1/conversations/{id}/messages/{message_id}` | 用于分享链接/跳转定位。 |
| 撤回 | `DELETE /api/v1/conversations/{id}/messages/{message_id}` | 发送者 120 秒内；或创建者撤回自己虚拟联系人的任何消息（不限时）。成功后 `deleted_at` 置位，DTO `deleted=true`、`content=null`、`attachments=[]`。 |
| 已读 | `POST /api/v1/conversations/{id}/read` `{seq}` | `last_read_seq = GREATEST(last_read_seq, seq)`；不能超过会话 `last_seq`。 |
| 已读状态 | `GET /api/v1/conversations/{id}/read-state` | 返回每位活跃成员的 `last_read_seq`；客户端据此渲染「已读/未读」与群成员已读人数。 |
| 清空本地历史 | `POST /api/v1/conversations/{id}/clear` | 仅当前用户：`cleared_before_seq = last_seq`；不删除对方数据；会话列表摘要同步清空。 |

### 5.2 发送消息请求与校验

```json
{
  "client_msg_id": "0193b8f2-...",
  "content_type": "text | image | file",
  "content": "文本内容（content_type=text 时必填，1–4000 字符）",
  "attachment_ids": ["uuid", "..."],
  "reply_to_message_id": "uuid|null",
  "mentions": ["user_id", "..."]
}
```

| 规则 | 说明 |
|---|---|
| 成员校验 | 发送者必须是会话活跃成员（`conversation_members.left_at IS NULL`）；否则 403 `not_in_conversation`。 |
| 幂等 | `UNIQUE(sender_id, client_msg_id)`；重复提交返回 200 + 已存在消息（不重复分配 `seq`、不重复触发虚拟联系人）。首次写入返回 201。 |
| 附件 | `image`：1–9 个附件，`purpose='chat_image'`、`status='ready'`、`uploader_id=发送者`、`mime_type` 以 `image/` 开头。`file`：1–9 个附件，`purpose='chat_file'`、`status='ready'`。附件不得被其他消息或朋友圈复用（`message_attachments` 唯一约束）。超限 413 `too_many_attachments` / 422 `validation_error`。 |
| 文本 | `text` 时 `content` 去首尾空白后 1–4000 字符，不能仅含控制字符；`image`/`file` 时 `content` 可为空或 ≤ 500 字符说明文字。 |
| 回复 | `reply_to_message_id` 必须是同一会话内未撤回消息；否则 422 `validation_error`。 |
| @ 提及 | `mentions` 去重，最多 20 个，且都必须是会话活跃成员；否则 422。群聊中用于触发虚拟联系人与高亮提醒。 |
| 对方状态检查 | 直接会话对方为已删除虚拟联系人 → 409 `virtual_contact_deleted`；对方为已删除/禁用真人 → 403 `account_disabled`；已非好友 → 403 `friend_required`。群会话 `deleted_at IS NOT NULL` → 403 `group_dissolved`；发送者被禁言 → 403 `muted`。 |
| 消息来源 | 真人正常发送 `source='user'`、`actor_id=发送者`。虚拟联系人消息只能由服务端产生：AI 回复 `source='ai'`；创建者代发 `source='impersonation'`、`actor_id=创建者`（走 `/virtual-contacts/{id}/impersonate`，也允许目标为群会话）。 |

### 5.3 消息状态机

服务端（`messages`）：

```
[persisted(seq 已分配, deleted_at NULL)] --发送者/创建者撤回--> [recalled(deleted_at 非空)]
```

客户端本地消息行（Room `local_state`）：

```
[optimistic] --用户点发送--> [sending] --201/200 且拿到 seq--> [sent]
[sending] --网络失败/超时--> [failed] --点击重发(同 client_msg_id)--> [sending]
[sending] --服务端明确 4xx(不可重试)--> [failed_permanent]（展示原因，可删除本地行）
[sent] --收到 sync/推送 中同一 id 或同 (sender_id, client_msg_id)--> 合并去重，状态不变
```

- 离线队列：所有 `sending/failed` 行持久化在 Room `outbox_messages`，按会话 FIFO 重试；网络恢复/前台恢复/WorkManager 触发。同一会话内严格按用户输入顺序重试，避免乱序。
- 送达与已读：`MochiMessageRow.status` 仅展示自己最后一条消息：`sending`（转圈）→ `sent`（已发送）→ `read`（对方 `last_read_seq >= 该消息 seq`）。群聊不展示逐条已读，按需在消息详情查看已读人数。

### 5.4 发送 / 广播 / 同步（产品级流程）

1. 用户 A 发消息 → 客户端写入本地 `optimistic` 行并显示，进入 `outbox`，调用 `POST /messages`。
2. 服务端单事务：校验 → 分配 `seq` → 写 `messages` + `message_attachments` → 更新 `conversations.last_seq/last_message_*` → 为每个活跃成员写 `sync_events(kind='message.new')` → 写实时 outbox。
3. 实时通道向会话所有活跃成员（除发起设备）推送 `message.new` 信封（快路径）。
4. 成员设备收到推送后立即从本机 `sync_cursor` 拉取 `/sync/events`，按序落库；推送与拉取重复的数据按消息 `id` 去重。
5. 离线成员下次上线/打开 App 时通过 `sync/events` 增量补齐，无需额外「离线消息」逻辑。

### 5.5 异常态

| 场景 | 期望表现 |
|---|---|
| 会话列表空 | `MochiEmptyState`「还没有会话」+ 引导去通讯录。 |
| 空会话（刚建未发消息） | 聊天页显示对方资料与 `greeting`（虚拟联系人）或「打个招呼吧」，输入框可用。 |
| 历史加载失败 | 列表顶部显示重试行；已缓存内容仍可见。 |
| 发送失败可重试 | 气泡保持 + 红色状态文字 + 点击重发（同 `client_msg_id`）；长按可删除本地行。 |
| 发送失败不可重试（403/409） | 气泡标记失败，提示原因（如「对方已注销」「群已解散」「你已被禁言」），不自动重试。 |
| 未登录/过期 | 自动 refresh；失败跳登录。 |
| 同步游标过期（`sync_events` 已清理） | `/sync/events` 返回 409 `cursor_expired`；客户端保留本地缓存，后台执行全量重建（bootstrap + 最近 50 条/会话），完成后刷新游标。 |
| 图片上传失败/附件过期 | 附件 `status='pending'` 或上传 URL 过期 → 重新申请上传；消息发送时附件未 `ready` → 422 `validation_error`，客户端提示重新上传。 |
| 对方已删除虚拟联系人 | 历史可读；输入框禁用并显示「该虚拟联系人已注销」；接口 409 `virtual_contact_deleted`。 |
| 非好友直接会话 | 输入框禁用，提示「你们还不是好友」；接口 403 `friend_required`。 |

### 5.6 验收标准

- 发出消息后 `< 300ms` 本机出现气泡（乐观 UI），`< 1.5s` 同账号其他设备与在线对方出现同一条消息；`seq` 严格递增无重复。
- 同一 `client_msg_id` 重发 10 次只产生 1 条消息、只触发 1 次虚拟联系人、只产生 1 条 `message.new` 事件。
- 断网发送 3 条 → 气泡显示失败但保留 → 恢复网络后按序自动送达，对端只看到 3 条且顺序一致。
- 分页拉取 200 条消息无遗漏无重复，`before_seq` 与 `after_seq` 均可正确衔接。
- 群聊未读数为「`seq > last_read_seq` 且 `sender_id != 自己` 且未撤回」的条数；进入会话并滚动到底后归零，其他设备同步归零。
- 撤回消息后所有在线设备即时替换为「消息已撤回」，历史接口 `deleted=true`、`content=null`。
- 创建者撤回虚拟联系人的 AI 回复不受 120 秒限制；其他用户尝试撤回返回 403 `forbidden`。

## 6. 群组

### 6.1 功能列表

| 功能 | 接口 | 说明 |
|---|---|---|
| 建群 | `POST /api/v1/groups` `{name, member_ids[], avatar_attachment_id?}` | 创建者为 `owner`；`member_ids` 1–499 个其他用户（真人或未删除虚拟联系人）；自动创建群会话与系统消息「X 创建了群聊」。无需对方同意（P2 简化）。 |
| 我的群 | `GET /api/v1/groups` | 分页，含成员数、我的角色、是否免打扰。 |
| 群详情 | `GET /api/v1/groups/{group_id}` | 名称、头像、公告、owner、成员数、我的角色。 |
| 修改群 | `PATCH /api/v1/groups/{group_id}` | `owner/admin` 可改 `name`、`avatar_attachment_id`、`announcement`（≤ 500）。 |
| 解散群 | `DELETE /api/v1/groups/{group_id}` | 仅 `owner`；软删 `groups.deleted_at`，所有成员 `left_at` 置位，系统消息「群聊已解散」，历史只读。 |
| 成员列表 | `GET /api/v1/groups/{group_id}/members` | 分页，含角色、群昵称、`muted_until`、用户摘要。 |
| 拉人 | `POST /api/v1/groups/{group_id}/members` `{user_ids[]}` | 任何活跃成员可拉人（真人或未删除虚拟联系人）；已在群内跳过；超过 500 人返回 409 `group_full`；虚拟联系人每群上限 10（超限 409 `group_full`，details 注明）。 |
| 修改成员 | `PATCH /api/v1/groups/{group_id}/members/{user_id}` | `owner` 可设/撤 `admin`、转让 `owner`；`owner/admin` 可设群昵称、禁言（`muted_until`）。 |
| 移除成员 | `DELETE /api/v1/groups/{group_id}/members/{user_id}` | `owner/admin` 移除他人；成员本人退群（见下）。`owner` 不能被移除，需先转让。 |
| 退群 | `POST /api/v1/groups/{group_id}/leave` | `owner` 退群前必须转让，否则 409 `owner_must_transfer`。 |

### 6.2 状态机

```
Group:   active --owner 解散--> dissolved(软删，只读)
Member:  joined --退群/被移除--> left (left_at 非空；重新拉回时清空 left_at 并复位 role='member')
Role:    member --owner 提升--> admin --owner 撤销--> member；owner --转让--> 目标成员变 owner，原 owner 降为 admin
```

### 6.3 交互流程

- 建群：通讯录多选（真人/虚拟联系人）→ 填群名 → `POST /groups` → 进入群聊。
- 群聊页：顶部显示群名 + 成员数；进入群设置可改公告/群昵称、开关免打扰、查看成员、拉人、退群/解散（按角色显隐）。
- 系统消息：`content_type='system'`、`source='system'`、`sender_id=NULL`（系统消息不设真实发送者，见 `data-model.md`）。事件：`group_created`、`group_renamed`、`member_joined`、`member_left`、`member_removed`、`member_role_changed`、`member_muted`、`group_announcement_updated`、`group_dissolved`、`virtual_contact_deleted`。

### 6.4 异常态

| 场景 | 期望表现 |
|---|---|
| 群满 / 虚拟联系人达上限 | 409 `group_full`，提示上限。 |
| 非成员访问群接口 | 403 `not_group_member`。 |
| 普通成员改群资料/踢人 | 403 `forbidden`。 |
| 群解散后发消息 | 输入框禁用显示「群聊已解散」；接口 403 `group_dissolved`。 |
| 被禁言 | 输入框禁用并显示解禁时间；接口 403 `muted`。 |
| 群内虚拟联系人已删除 | 成员列表墓碑显示；@ 它不触发；发送普通消息不受影响。 |

### 6.5 验收标准

- 建群后所有成员会话列表出现该群，`conversations.group_id` 与 `groups.id` 一一对应。
- 任一群成员可将未删除虚拟联系人拉入群；虚拟联系人立即出现在成员列表并可被 @。
- 权限矩阵：仅 owner 可踢 admin/成员、转让、解散；admin 可踢普通成员、改公告、禁言普通成员；普通成员仅可拉人、退群。
- 解散后所有成员历史可读、不能发送；`GET /groups/{id}` 返回 `deleted_at`。

## 7. 朋友圈

### 7.1 功能列表

| 功能 | 接口 | 说明 |
|---|---|---|
| 发布 | `POST /api/v1/moments` `{content?, media:[{attachment_id,width?,height?}], visibility}` | `content` 0–2000 字符；`media` 0–9（`purpose='moment_image'`、`status='ready'`）；`content` 与 `media` 至少其一；`visibility ∈ {friends, public}`，默认 `friends`。 |
| 流 | `GET /api/v1/moments/feed` | 自己 + 好友（`accepted`）的 `visibility='friends'` 内容，以及所有未删除真人用户的 `visibility='public'` 内容；按 `(created_at, id)` 倒序；每条含 `author`、`media`(url 签名)、`like_count`、`comment_count`、`liked_by_me`、`is_mine`、`created_at`。 |
| 某人的动态 | `GET /api/v1/users/{user_id}/moments` | 与当前用户可见性规则一致；已删除/不存在用户 404。 |
| 单条 | `GET /api/v1/moments/{moment_id}` | 同上可见性，不可见返回 404。 |
| 删除 | `DELETE /api/v1/moments/{moment_id}` | 仅作者；软删 `moments.deleted_at`，关联媒体标记清理。 |
| 点赞 | `PUT /api/v1/moments/{moment_id}/like`、`DELETE .../like` | 幂等；返回最新 `like_count`、`liked_by_me`。 |
| 点赞列表 | `GET /api/v1/moments/{moment_id}/likes` | 分页用户摘要。 |
| 评论 | `POST /api/v1/moments/{moment_id}/comments` `{content, reply_to_comment_id?}` | `content` 1–500 字符；仅可见者；回复必须属于同一动态。 |
| 评论列表 | `GET /api/v1/moments/{moment_id}/comments` | 按时间正序（旧→新）分页。 |
| 删除评论 | `DELETE /api/v1/moments/{moment_id}/comments/{comment_id}` | 评论作者或动态作者可删；软删 `deleted_at`，内容脱敏为 `deleted=true`。 |

### 7.2 状态机与计数

- Moment：`published → deleted`（软删）；Like：`none ↔ liked`（`moment_likes` 主键 `(moment_id, user_id)` 保证幂等）；Comment：`published → deleted`。
- `like_count`、`comment_count` 为 `moments` 上的反范式计数，在同一事务内增减；`liked_by_me` 查询时获取。

### 7.3 异常态

- 信息流空：`MochiEmptyState`「还没有动态」+「发布第一条」。
- 超限：图片 > 9 张、文本 > 2000 字 → 422 `validation_error`；附件未 ready/非本人上传 → 422。
- 不可见动态（非好友的 friends-only）：404 `not_found`（不暴露存在性）。
- 对已删除动态点赞/评论/查看：404 `not_found`。
- 媒体 URL：DTO `url` 为稳定不过期地址（`{PUBLIC_BASE_URL}/api/v1/media/{id}/content?token=...`）；旧预签名 `avatar_url` 由服务端按需升级；头像附件内容公开可读（无需 token/登录）。

### 7.4 验收标准

- 发布含 9 张图的动态后，好友流中立即可见（重新拉取 `/feed` 或收到 `moment.new` 后刷新），非好友在 `friends` 可见性下不可见、在 `public` 下可见。
- 重复点赞/取消点赞幂等，`like_count` 不出现负数或重复计数。
- 评论回复层级正确（`reply_to_comment_id`），删除父评论后子评论仍展示但引用标记为已删除。
- 删除动态后从所有列表消失，直接访问 404。

## 7.5 主页：AI 卡片堆叠（owner 2026-12-26 新增；0.1.3–0.1.7 实现回写）

- **定位**：底部第 1 个 Tab「主页」；所有 UI 100% 使用 mochi 现成组件；**实际形态为可重排卡片堆叠 `HomeCardDeck`**（`HomeCardDeck.kt` / `HomeTab.kt`），不是固定垂直五卡：
  - 折叠态：一张前景大卡（顶卡）+ 下方 4 张后叠卡片（`MochiCardStackDefaults.PeekOffset` 视差/压暗）；顶卡可按下抬起并全方向跟手拖动，松手按方向/速度飞出并轮转到堆底（下一张成为顶卡）。
  - 展开态：点击顶卡非按钮区域或右上角展开按钮，五张卡按层深错峰向下铺开为竖向列表；再点收起回卡堆。
  - 右上角 `arrow-up-down` 按钮打开「编辑卡片顺序」`MochiSheet`（上移/下移）并立即生效并持久化；顺序与上次停留的顶卡由 `HomeDeckRepository`（DataStore `zakchat_home_deck`）保存。
  - 默认顺序：① 智能日程 ② 待处理消息 ③ 今日总结 ④ 智能建议 ⑤ 智能控制（`DefaultHomeCardOrder = Schedule, Reply, Summary, Advice, Control`）；用户重排后以用户顺序为准，不隐藏任何卡片。
  - 顶部 `MochiLargeTitleScaffold(title="主页", subtitle=日期)`，右上角按钮：编辑卡片顺序 / 展开收起 / 通知设置；支持下拉刷新。
- **无演示数据（硬要求）**：任何构建（P1 静态壳到 release）都**不得**用假数据/示例日程/示例消息/示例建议填充；无真实数据或接口未接入时每卡显示空状态（`MochiEmptyState` 或紧凑空态）。`showcase` 组件演示区不属于主页业务数据。
- **卡片通用规范**：
  - 卡片头像/标识一律使用 mochi 图标（`MochiLucideIcon` 承托于 `MochiListIconTile`）；不得使用文字/首字母头像、emoji 或自绘图形。
  - 每张卡片必须实现四态：加载（`MochiSkeleton`/`MochiActivityIndicator`）、空态（`MochiEmptyState` + 图标 + 文案，可带 1 个行动 `MochiButton`）、错误态（卡内重试 `MochiButton` 或 `MochiToast`）、有数据态。
  - 卡片容器 `MochiListCard`；有数据时使用 `MochiListRow` / `MochiStatRow`+`MochiStat` / `MochiBarChart` / `MochiSwitch` / `MochiExpandableText` 等 mochi 组件。
- **卡片数据（P2 起，真实派生，零新增后端硬依赖）**：智能日程 = 今日含时间约定的消息/群公告规则提取；待处理消息 = 本地未读 + 被 @ + 好友申请；今日总结 = 本地真实统计（消息/动态/新联系人/近 7 天柱图）；智能建议 = 0.1.6 起接 `/ai/suggestions`（BYOK 生成的建议/0.1.10 画板 blocks 卡片；无 key 明确空态，不造假）；智能控制 = 本地设置开关（勿扰/免打扰概览）+ 虚拟联系人状态概览 + 创建入口（入口只在面板/创建流程，不在普通文案出现专属词）。

| # | 卡片 | 图标（`MochiLucideIcon` 建议名） | 有数据态内容 | 数据来源 | 空态文案与行动 | 点击行为 |
|---|---|---|---|---|---|---|
| 1 | **智能日程** | `calendar` | 今日日程/约定条目（时间、标题、来源会话） | 规则提取今日含时间约定的消息/群公告 | 「今天还没有日程」+ `MochiButton("去消息里看看")` → 切到消息 Tab | 点条目跳来源会话 |
| 2 | **待处理消息** | `message-circle`/`inbox` | 未读会话、被 @ 消息、待处理好友申请 | 本地缓存 + `/sync/*` | 「没有待处理的消息」 | 点条目跳会话/好友申请 |
| 3 | **今日总结** | `sparkles` | 今日收到/发出消息数、活跃会话数、新动态数（`MochiStatRow`/`MochiStat` + 近 7 天 `MochiBarChart`） | 本地缓存聚合 | 「今天还没有聊天记录」 | 展开今日摘要 |
| 4 | **智能建议** | `lightbulb` | 基于真实上下文的建议 ≤3 条；0.1.10 服务端返回画板式 `cards[].blocks` 块组合（text/icon/timeline/chips/stat/progress/button/quote/divider/sparkline/bars，客户端 0.1.10 用 Mochi 原生渲染） | 0.1.6 起 `/ai/suggestions`（BYOK；无 key 降级空态） | 「暂时没有建议」 | 点建议执行或跳转；可换一批/替换（0.1.10 客户端接入） |
| 5 | **智能控制** | `sliders-horizontal` | 快捷控制：勿扰/免打扰概览、虚拟联系人概览、创建入口 | 本地设置 + `/virtual-contacts/mine` | 「还没有可控制的智能功能」 | 切换开关/跳转 |

- **状态机**：每卡 `loading → (empty | data | error)`；下拉刷新重新进入 loading；无数据时保持 empty，**永不回退到演示数据**；网络失败且有缓存时展示缓存 + 顶部 `MochiNotificationHost` 提示；无缓存则 error 态可重试。
- **空态 / 异常态**：P1 静态壳五卡全部显示空态；离线且无缓存时显示空态或错误重试，不崩溃；未登录不进入主页（走登录流程）；展开/收起/划卡手势与 `LocalMochiReduceMotion` 行为对齐 mochi。
- **验收标准**：
  1. 底部 Tab 共 4 个且顺序为 主页 / 消息 / 朋友圈 / 我的；登录后默认进入主页；
  2. 主页以 `HomeCardDeck` 卡堆形式展示 5 张卡片（默认顺序 智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制），可划动轮转、点开展开、拖拽/划出切换；右上角排序 Sheet 可重排并持久化（重启后顺序/顶卡保持）；不可隐藏卡片；
  3. 卡片头像/标识仅使用 `MochiLucideIcon`（`MochiListIconTile`），无任何文字头像/字母头像/emoji/自绘图形；
  4. 全新账号、无网络、无任何数据时五卡全部显示空态，且代码/资源/接口响应中**不存在任何演示数据**（截图 + 代码审查 + 接口断言）；
  5. 每张卡片均验证四态（release 不内置假数据；debug 可注入 loading/error）；
  6. 有真实数据时：待处理消息计数与消息页未读/申请一致；今日总结统计值与本地/云端一致；智能建议与 `/ai/suggestions` 一致（降级不造假）；智能控制开关生效并持久化；
  7. 下拉刷新、卡片点击跳转、空态行动按钮均可用；平板/横屏不溢出，视觉与动效对齐 mochi 官方 demo（并排对照）；主页/卡片无虚拟联系人专属文案（除入口跳转）。

## 8. 媒体与文件

### 8.1 功能列表

| 功能 | 接口 | 说明 |
|---|---|---|
| 申请上传 | `POST /api/v1/media/uploads` `{purpose, filename, mime_type, size_bytes, sha256?}` | 返回 `attachment_id`、预签名 `upload_url`（PUT，10 分钟有效）、`headers[]`、`expires_at`。 |
| 完成上传 | `POST /api/v1/media/uploads/{attachment_id}/complete` | 服务端校验对象存在、大小与类型符合（`width/height` 可由客户端提交为展示元数据）；成功 `status='ready'`，返回附件 DTO（含**稳定不过期**内容 `url`：`{PUBLIC_BASE_URL}/api/v1/media/{id}/content?token=...`，`url_expires_at=null`）。 |
| 查看附件 | `GET /api/v1/media/{attachment_id}` | 仅上传者返回元数据与稳定内容 `url`（`url_expires_at=null`）。 |
| 读取内容 | `GET /api/v1/media/{attachment_id}/content?token=...` | 稳定 `token`、`Authorization: Bearer`（上传者 / 会话活跃成员 / 动态可见者）或 `purpose=avatar` 公开访问（无需 token/登录）；API 从对象存储流式代理字节，支持 ETag/304/HEAD 与长缓存头（头像 `Cache-Control: public, max-age=604800, immutable`，其他 `private`）。 |
| 删除附件 | `DELETE /api/v1/media/{attachment_id}` | 仅未绑定消息/动态的上传者；`status='deleted'` + 对象异步清理。 |

### 8.2 限制

| 用途 `purpose` | MIME | 大小上限 | 备注 |
|---|---|---|---|
| `chat_image` | `image/jpeg`, `image/png`, `image/webp`, `image/heic` | 20 MiB | 单条消息最多 9 张；客户端上传前可本地压缩到长边 ≤ 2560px（可选）。 |
| `chat_file` | 任意非可执行黑名单类型（禁止 `application/x-msdownload`、`.apk`、`.exe`、`.bat`、`.sh`、`.cmd` 等，服务端按扩展名 + MIME 双检） | 100 MiB | 单条消息最多 9 个。 |
| `avatar` | `image/jpeg`, `image/png`, `image/webp` | 5 MiB | 头像。 |
| `moment_image` | `image/jpeg`, `image/png`, `image/webp`, `image/heic` | 20 MiB | 单条动态最多 9 张。 |

- 存储：私有 S3 兼容桶（本地 MinIO，生产可换 COS/OSS）；**0.1.5 起 DTO `url` 为稳定不过期内容 URL `{PUBLIC_BASE_URL}/api/v1/media/{id}/content?token=...`**（HMAC 稳定能力签名；`url_expires_at=null`），上传仍走 10 分钟预签名 PUT；0.1.7 起 `avatar` 附件公开可读（无需 token/登录）+ `Cache-Control: public, max-age=604800, immutable`/ETag；其他媒体 `private` + token/Bearer 权限模型。
- 对象键：`u/{uploader_id}/{purpose}/{attachment_id}/{sanitized_filename}`；服务端生成，忽略客户端路径。
- 孤儿附件（`pending` 超过 24h）由清理任务标记 `deleted`（**0.1.7 现状：清理任务未实现，列入 WP-1 CONV-07 P1/P0 补齐**）。
- **0.1.7 现状差异**：`complete` 目前只记录元数据，尚未向对象存储 HEAD 校验大小/MIME/哈希；用途限额/MIME 黑名单/通用 API 限流亦未实现（WP-1 CONV-07 补齐）。

### 8.3 App 内图片编辑（G1：已于 0.1.6 整体移除）

- **现状（0.1.6 起，0.1.7 复核）**：**App 内图片编辑已彻底移除**——`app/src/main` 无 `ImageEditorScreen`/`editor` 路由/`editor/canvas` 源码/`ImageEditorScreen` 引用；`editor/canvas/` 自写 Canvas 特批豁免同步取消（`qa/check_ui_policy.sh` 断言：app/src 无 editor 源码/路由/引用）。选图统一走系统 Photo Picker / 系统相机，压缩后直接上传/发送；聊天附件预览、朋友圈发布、头像选择均不提供「编辑」入口。
- **文档历史**：0.1.0–0.1.5 曾按 owner 2026-12-26「方案 C（mochi 外壳 + 自写 Compose Canvas）」实现并记录于旧版 §8.3 / `mochi-components.md` §3.1/S15 / `architecture.md` ADR-013；0.1.6 移除后不再作为实现或验收基线（旧文档引用按本说明作废）。
- **是否恢复**：由 owner OD-02 决策；未决策前**不实现、无入口、无半成品残留**。若批准，需重新评审 mochi 约束（当前禁止自写可复用控件）并另立验收。

### 8.4 验收标准

- 申请上传返回的 `upload_url` 只能 PUT 到对应对象键，过期后返回 403；未完成上传的附件不能发送消息（422）。
- 图片消息发送后，对方设备可加载缩略/原图并在 `MochiLightbox` 中放大；签名 URL 过期前自动续签。
- 超限大小在申请阶段即返回 413 `payload_too_large`；非法 MIME 返回 422 `validation_error`。
- 非上传者调用 `DELETE /media/{id}` 返回 403 `forbidden`。

### 8.5 应用内更新 / 最新版（0.1.5 服务端 + 0.1.6 客户端）

- **接口**：`GET /api/v1/app/latest`（匿名）：返回 `{versionName, versionCode, apk_url, sha256, size, notes, published_at}`；`apk_url = {PUBLIC_BASE_URL}/downloads/zakchat/latest.apk`（同源 HTTPS，仅保留最新 APK，支持 HEAD/Range）；`Cache-Control: public, max-age=300` + `ETag: "<sha256>"`（`If-None-Match` → 304）；未发布返回 404，元数据与 APK 不一致返回 500。
- **客户端**：我的 → 关于 ZakChat → 「检查更新」：`AppUpdateManager` 拉取元数据、按 `versionCode` 比较、提示新版本/已是最新/失败可重试；下载 APK 后校验 SHA-256、拉起安装权限（`REQUEST_INSTALL_PACKAGES`）并安装；不自动安装未校验包。
- **服务端部署**：`APP_RELEASES_DIR`（默认 `/opt/zakchat/releases`）仅保留最新 `ZakChat-latest.apk` + `latest.json`；发布流程更新后自动生效。
- **验收**：见 J31；服务端测试 `app_release_flow.rs`；`qa/smoke_a_leg.py` §10。

## 9. 虚拟联系人（核心规格）

> 本章逐条保留 owner 原始需求，不删减、不弱化。字段名与接口以 `openapi.yaml` 为准。

### 9.1 统一定义

- 虚拟联系人**就是** `users` 表中的正式用户：拥有 `userId`（UUID）、`zakId`、`display_name`、头像（稳定媒体 URL；头像内容公开可读）、简介、`is_virtual = true`、`owner_id`（创建者 userId）、`deleted_at`（墓碑）。
- 与真人**唯一区别**：**只有创建者能让它开口**（AI 触发回复、代发）；不能登录。
- 和真人完全一样的能力：被搜索、加好友（默认 pending，由创建者审批或 `auto_accept_friends=true` 自动通过）、私聊、被拉进群、@、收发文字/图片/文件、被撤回、在群成员/好友/会话资料中展示；真人好友给它发消息、发图片、发文件、拉群均正常。创建者可通过 POV 接口以虚拟联系人视角查看好友/会话/申请、代其加好友与代发消息。
- 任何真人用户可加它为好友、私聊、拉群；给它发文字/图片/文件是好友/群成员的正常聊天能力。
- 创建者额外能力（其他人一律没有）：编辑资料/人格、策略配置、代发（impersonation）、查看思考/调用日志、沙箱查看与排障（exec）、人格蒸馏、记忆管理（列表/新增/清空）、删除；非创建者访问任何控制面接口返回 **403 `not_virtual_owner`**。

### 9.2 持久且唯一

- 每个虚拟联系人**只有一套人格**（`persona` + `distilled_persona`）和**一份记忆**（`memories` 按 `contact_id` 存储，无群/会话分区），存云端，跨设备、跨群、跨好友共享。
- 消息上的 `group_id` 仅用于追溯「这句话是在哪个群说的」以及会话归属；**记忆检索与生成不得按 `group_id` 或 `conversation_id` 过滤**。
- 任何设备（创建者的手机/平板、不同好友的设备）触发的回复都写回同一份云端 `messages` 与 `memories`；不会出现「每个设备一套人格/记忆」。

### 9.3 像真实的人

- 回复由 `persona` + `distilled_persona` + 全局记忆 + 当前会话上下文（最近消息）+ 群信息/成员昵称共同驱动。
- 持续累积记忆（0.1.7 落地）：创建者代发文本消息落库后规则式写入 `memories(source='impersonation')`（全局按 contact_id，不按群分区；content_hash 去重，超长切块，每来源最多保留最近 200 条；无需 BYOK key）；AI 回复自动记忆与 `memory_save` 写入 `memories(source='ai')`；创建者可手动添加/删除 `source='manual'` 记忆。回复 prompt 注入记忆带来源标注（不要把 ai 记忆当作创建者本人人格）；人格蒸馏只读 `source='impersonation'` 记忆，绝不读 `ai`（manual 笔记也不作为说话样本）。
- 回复语气、长度、分段参考人格；不得暴露系统提示、模型名、密钥、内部 ID；不得声称自己是 AI 模型或提及沙箱/日志（除非人格中明确设定为角色扮演）。安全拒答按统一安全策略输出自然语言。

### 9.4 可控（创建者专属）

| 控制项 | 说明 | 非创建者调用结果 |
|---|---|---|
| `autoReply` | 全局默认 + 按好友覆盖（`virtual_contact_policies`）。关闭后：消息**照常落库**，不触发推理/回复，不写记忆；下次开启后这些消息进入上下文。 | 403 `not_virtual_owner` |
| `allowTools` | 全局默认 + 按好友覆盖。关闭后：Run 只保留基线工具 `memory_search` + `reply`（不注册 bash/http_fetch/workspace_*/memory_save），宿主网关对任何工具请求返回 403 `tool_not_allowed`（双保险）。 | 403 `not_virtual_owner` |
| 代它说话（impersonation） | 创建者以虚拟联系人身份在 1:1 或群聊中发送文字/图片/文件；消息 `sender_id=虚拟联系人`、`source='impersonation'`、`actor_id=创建者`；不触发 AI 回复；对其他成员显示为虚拟联系人发言；创建者界面显示标记。 | 403 `not_virtual_owner` |
| 思考/调用日志 | 查看每次 Run 的 `thought`/`llm_request`/`llm_response`/`tool_call`/`tool_result`/`error`/`final` 事件流（`vc_run_events`）。若模型/运行时未返回原始思维链，则展示运行时暴露的推理摘要与全部工具调用参数/结果，不伪造。 | 403 `not_virtual_owner` |
| 沙箱排障 | 查看沙箱状态、Pi/容器日志（`sandbox_logs`），在沙箱内执行命令（`POST .../sandbox/exec`，超时 ≤ 30s），启动/停止/重启沙箱。 | 403 `not_virtual_owner` |
| 人格蒸馏 | 从创建者以它身份说过的话（仅 `source='impersonation'` 且 `actor_id=创建者` 的文字消息）生成表达风格摘要；可预览、应用、覆盖。AI 自己说过的话（`source='ai'`）与别人的话永不进入蒸馏。 | 403 `not_virtual_owner` |
| 清空记忆 | 清空全部或按来源（`manual`/`impersonation`/`ai`）删除；写审计日志；进行中的 Run 完成后不得再写回已清空的旧记忆（按 `memories.created_at/id` 生成批次隔离）。 | 403 `not_virtual_owner` |

### 9.5 创建与管理

- **创建（0.1.2 起任意已登录用户）**：`POST /api/v1/virtual-contacts`，无 Elite 门槛（`is_elite` 字段保留兼容但不再校验）。字段：`display_name`（1–32，必填）、`avatar_attachment_id?`、`persona`（1–8000，必填）、`tagline?`（≤ 80）、`greeting?`（≤ 500）、`group_reply_mode?`（`mention_only` 默认 | `all`）、`policy?`（`auto_reply=true`、`allow_tools=true`、`auto_accept_friends=false`、`auto_distill=false`）。服务端：
  1. 创建 `users` 行：`is_virtual=true`、`owner_id=创建者`、`username/email/password_hash=NULL`、生成唯一 `zakId`；
  2. 创建 `virtual_contacts` 行与默认策略行（`scope='default'`）；
  3. 自动建立创建者 ↔ 虚拟联系人的 `accepted` 好友关系；
  4. 写 `sync_events`（owner 设备可见）；
  5. 不预启动沙箱（首次触发时懒启动）。
- **好友申请（0.1.2 调整）**：默认**不自动通过**，创建 `pending` 申请；创建者可在虚拟联系人面板通过 `GET /virtual-contacts/{id}/friend-requests?direction=incoming&status=pending` 查看，并用 `POST /virtual-contacts/{id}/friend-requests/{request_id}/accept|reject` 处理。仅当默认策略 `auto_accept_friends=true` 时自动通过（`auto_accepted=true`、200），无人数上限（可配置）。
- **虚拟联系人视角（POV，仅创建者）**：`GET /virtual-contacts/{id}/pov/friends`、`GET/POST /virtual-contacts/{id}/pov/conversations`（`{user_id}` 打开/发起直达会话）、`GET/POST /virtual-contacts/{id}/pov/friends/requests`（以虚拟联系人身份收发申请）；代发沿用 `POST /virtual-contacts/{id}/impersonate`（虚拟联系人是会话成员即可，创建者无需是成员；落库 `source=impersonation`、`sender_id=虚拟联系人`、`actor_id=创建者`）。
- **私聊 / 拉群 / 发消息**：与真人一致；好友或群成员发给它的文字/图片/文件正常落库。
- **编辑（创建者）**：`PATCH /api/v1/virtual-contacts/{id}` 可改 `display_name`、`avatar_attachment_id`、`bio`、`tagline`、`greeting`、`persona`、`group_reply_mode`；修改写 `vc_audit_logs` 与 `sync_events`（好友看到昵称/头像变更）。
- **删除（创建者，软删墓碑）**：`DELETE /api/v1/virtual-contacts/{id}`：
  - `users.deleted_at = now()`；取消所有 `queued` 触发器；终止运行中的 Run（`cancelled`）；
  - 停止并移除沙箱容器与会话工作卷；
  - 历史消息、会话、群成员记录保留且不悬空（发送者仍可解析为墓碑用户：昵称 +「已注销」+ 墓碑标记）；
  - 资料页与好友列表显示墓碑态；发送消息 409 `virtual_contact_deleted`；加好友 409；不再触发任何 AI 回复；
  - 人格/记忆/日志等控制面数据保留 30 天供创建者只读导出/查看，之后由清理任务物理清除（P2 简化：删除后控制面写接口返回 409 `virtual_contact_deleted`，数据由 30 天后的清理任务清除）；
  - 不可通过 API 恢复（如需恢复由后台运维处理）。
- **异步触发 AI 回复**：好友（或群内满足条件）发消息且命中触发规则 → 异步回复；离线/多设备在历史中看到**同一条**回复（服务端唯一消息 + 同步游标 + 推送唤醒）。发送者不因离线而丢失回复。

### 9.6 人格与记忆规则

| 规则 | 说明 |
|---|---|
| 人格组成 | 系统提示 = 安全基线 + `persona` +（若存在）`distilled_persona` + 记忆检索结果 + 工具使用规则 + 输出格式约束。 |
| 记忆来源 `source` | `manual`：创建者手动新增；`impersonation`：创建者代发文本消息自动规则提取（去重 + 每来源≤200 条）；`ai`：AI 回复自动记忆 / `memory_save` 工具保存。回复 prompt 按来源标注；蒸馏只读 impersonation。 |
| 记忆全局检索 | 按 `(source='ai') ASC, importance DESC, created_at DESC` 取 Top-K（创建者记忆优先）；不按群/会话过滤；`source_conversation_id/source_group_id` 仅用于追溯展示与筛选；注入 prompt 时带 `[manual\|impersonation\|ai]` 来源标注与“ai 记忆不是创建者本人人格”提示。 |
| 记忆抽取时机 | 代发/AI 文本消息落库后同步规则式写入（best-effort，不阻塞/不回滚消息；无需 key 也可用）；每 `(contact_id, source)` 去重并保留最近 200 条；人格蒸馏只读 `source='impersonation'` 记忆。 |
| 蒸馏输入 | 仅 `SELECT content FROM messages WHERE sender_id = contact_id AND source = 'impersonation' AND actor_id = owner_id AND content_type = 'text' AND deleted_at IS NULL ORDER BY created_at`；样本不足 3 条时返回 422 `validation_error`（`details.reason="insufficient_impersonation_samples"`）。 |
| 蒸馏结果 | `persona_distillations.result_persona`（≤ 4000 字）；`apply` 写入 `virtual_contacts.distilled_persona`；可重复蒸馏，每次生成新记录，旧记录保留可追溯。 |
| 清空记忆 | `DELETE /virtual-contacts/{id}/memories`（可带 `?source=`）；物理删除对应行；写 `vc_audit_logs(action='memory_clear')`；返回 `deleted_count`。 |

### 9.7 执行后端（Docker 沙箱）

- **独立沙箱 + 持久工作区（双手）**：每个虚拟联系人独占一个 Docker 容器（`zakchat-vc-{contact_id}`），首次触发或创建者操作时懒启动；空闲 15 分钟自动停止（`SANDBOX_IDLE_TIMEOUT=900`），下次触发懒重启（冷启动目标 ≤ 10s，P95）；工作目录 `/workspace` 为按联系人隔离的宿主持久目录（`WORKSPACE_ROOT/{contact_id}`，bind 挂载，重启/重建容器不丢；配额可配，默认 256MiB）。宿主侧 `services/workspace.rs` 提供工作区文件工具（`workspace_list/read/write/edit/mkdir/move/delete/search/stat`，仅限联系人工作区内相对路径，拒绝绝对路径/`..`/NUL/`.trash`/符号链接逃逸，单文件 8MiB、总配额 256MiB、默认软删到 `.trash`，写入审计 `vc_audit_logs`）；创建者面板/接口提供工作区查看与下载：`GET /virtual-contacts/{id}/workspace?path=&recursive=`（条目 + `usage_bytes/quota_bytes/trash_bytes/file_count`）、`GET .../workspace/file?path=`、`DELETE .../workspace?path=&permanent=`，非创建者 403 `not_virtual_owner`。
- **运行时**：容器内为 Pi 运行时（`pi-runtime` 适配器，镜像 `zakchat/sandbox-pi:<tag>`，构建定义位于 `infra/sandbox/`）+ 可选工具（bash、文件读写、受限 HTTP 抓取）。owner 已决策（2026-12-26）：**使用现成 agent CLI** 实现 agent 循环，具体 CLI 选型在 P2 确定；P1 冻结并保留 `pi-runtime` 适配器契约（输入 JSON RunRequest；输出 NDJSON 事件流 `thought`/`tool_call`/`tool_result`/`final`；经宿主网关调用模型），P1 以 fake runtime 跑通链路。无论最终选型为何，都必须由适配器封装并满足：沙箱内不持有模型密钥、工具集受 `allowTools` 控制、只通过 `GATEWAY_URL` 访问模型、不直连公网、不把 CLI 自带 API key 或登录态写入镜像/容器。
- **网络白名单**：沙箱仅接入内部网络 `zakchat_sandbox`（`internal: true`，无外网路由），唯一可达目标是宿主 `sandbox-gateway`；所有外网访问必须经 `sandbox-gateway` 代理，按「全局白名单 + 联系人 `network_allowlist`」逐域名校验（默认仅允许 LLM 提供方域名；`bash` 的 curl/wget 同样只能走代理）。
- **密钥只留宿主**：沙箱常驻环境变量只有 `VC_ID`、`GATEWAY_URL`、`WORKSPACE=/workspace`（`SANDBOX_TOKEN` 短时 JWT 仅在每次 Run 经 `docker exec -e` 注入，不含任何模型 key）；模型 API key、数据库密码、Redis 密码、IM SDK 密钥等只在宿主进程/网关内。创建者 BYOK key 由 worker 在 Run 前经内部通道注册到 `sandbox-gateway`（按 `run_id`、TTL ≤ 15m、仅内存），网关用其为该 Run 转发 LLM；沙箱内任何文件、环境变量、日志与事件流均不含真实密钥。
- **工具注册**：基线可用：`memory_search`、`reply`（结构化最终回复）。`allowTools=true` 时额外注册：`bash`（容器内非 root、受限 shell，禁 `sudo`，20s 超时/输出截断）、`http_fetch`（经网关白名单/SSRF 防护）、`workspace_list`/`workspace_read`/`workspace_write`/`workspace_edit`/`workspace_mkdir`/`workspace_move`/`workspace_delete`（默认软删到 `.trash`）/`workspace_search`/`workspace_stat`（全部由宿主工具层执行，见 §9.7 双手/工作区）、`workspace_send_file`（0.1.8：`{path, caption?}`，把工作区文件发布为本条 AI 回复的图片/文件消息附件，经 `services/reply_media.rs` 写入对象存储并创建 `uploader_id=虚拟联系人` 附件）、`memory_save`（写 `source='ai'` 记忆）。`allowTools=false` 时不注册任何文件/命令/网络能力工具（只保留 `memory_search`+`reply`；宿主网关对带工具定义或工具执行请求一律 403 `tool_not_allowed`），Run 事件仅 `thought`/`llm_*`/`final`。
- **查看日志与排障**：创建者可在控制面板看沙箱状态、Pi 运行日志、容器 stdout/stderr、exec 记录；可执行单条排障命令（超时 30s，结果写 `sandbox_logs(stream='exec')` 与审计日志）。
- **资源限制**：`--cpus=1.0 --memory=512m --pids-limit=128 --read-only`（根文件系统只读，`/tmp` 与 `/workspace` 可写）、`--cap-drop=ALL --security-opt no-new-privileges`、非 root 用户；禁止挂载 docker socket。
- **生命周期**：`starting → running → stopped`（空闲/手动）`→ removed`（删除联系人/重建镜像）；容器崩溃 → `failed` 记录日志，下次触发自动重建（指数退避，最多 3 次/小时）。

### 9.8 权限矩阵

| 操作 | 未登录 | 普通真人用户 | 虚拟联系人的好友 | 与虚拟联系人同群的成员 | 创建者（owner） |
|---|---|---|---|---|---|
| 查看虚拟联系人公开资料（昵称/头像/tagline/greeting/是否已注销） | 401 | ✅ | ✅ | ✅ | ✅ |
| 搜索到虚拟联系人 / 加好友（默认 pending，由创建者审批） | 401 | ✅ | ✅（已好友返回 409 `already_friends`） | ✅ | ✅（已是好友） |
| 私聊 / 群聊给它发文字、图片、文件 | 401 | ❌ 需先成为好友（直接会话要求好友；群内需在群） | ✅ | ✅ | ✅ |
| 被它回复（命中 autoReply 与触发规则） | — | — | ✅ | ✅（群内按 `group_reply_mode`） | ✅ |
| 拉它进群 | 401 | ✅（任意群活跃成员可拉人） | ✅ | ✅ | ✅ |
| 查看它的 AI 回复、历史消息 | 401 | 仅所在会话历史 | ✅ | ✅ | ✅ |
| 创建虚拟联系人 | 401 | ✅ | ✅ | ✅ | ✅ |
| 编辑资料 / 人格 / 分组策略 | 401 | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ✅ |
| 代发（impersonation） | 401 | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ✅（虚拟联系人须为该会话活跃成员） |
| 好友申请审批 / POV 好友·会话·申请 | 401 | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ✅ |
| 看思考/调用日志、Run 列表 | 401 | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ✅ |
| 沙箱状态/日志/exec/启停 | 401 | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ✅ |
| 记忆列表 / 新增 / 清空 | 401 | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ✅ |
| 人格蒸馏 / 应用 | 401 | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ✅ |
| 删除（软删墓碑） | 401 | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ❌ 403 `not_virtual_owner` | ✅ |

> 核心原则：**控制的是「它怎么回复」，不是「谁能和它做朋友」。** 除控制面接口外，虚拟联系人对所有真人用户开放正常社交能力。

### 9.9 触发规则

一条新消息 `m`（`source ∈ {user, impersonation, system}`）落库后，对会话内每个活跃且未删除的虚拟联系人 `vc` 依次判断：

1. `m.source` 必须是 `user`（真人发出）且 `m.sender_id` 不是虚拟联系人（防止虚拟联系人之间互相触发/自循环）；`system`、`impersonation`、AI 自身消息永不触发。
2. 直接会话：满足 1 即候选。群会话：`vc.group_reply_mode = 'all'`，或 `m.mention_user_ids` 包含 `vc.id`（`mention_only` 模式）。
3. 计算有效策略：`friend_override = virtual_contact_policies(scope='friend', friend_user_id=m.sender_id)`，逐字段继承 `scope='default'`，再继承默认值（`auto_reply=true, allow_tools=true`）。
4. `effective.auto_reply = false` → 写 `vc_triggers(status='skipped', skip_reason='auto_reply_off')`，不触发。
5. 以上都满足 → 写 `vc_triggers(status='queued')`，`XADD zakchat:vc:trigger`；同一 `(trigger_message_id, contact_id)` 唯一，重复事件幂等。
6. Worker 消费：按 `(contact_id, conversation_id)` 串行化，1500ms 防抖窗口内合并多条触发为一次 Run（最多合并 10 条或 15s），上下文包含窗口内全部消息；每个虚拟联系人全局串行（同一时刻最多一个 `running` Run），不同虚拟联系人可并行。
7. Run 使用触发消息所在会话作为输出会话；写入 `messages` 时 `client_msg_id = run_id`（幂等，重试不重复发消息），`source='ai'`、`sender_id=vc.id`、`group_id=conversation.group_id`。写入前再次检查策略（若期间 `auto_reply` 被关闭或联系人被删除 → Run `cancelled`，不写消息）。
8. 若 Run 期间同一联系人又有新触发，按 FIFO 等当前 Run 结束；若触发消息已被撤回，则跳过该触发（`skip_reason='message_recalled'`）或从合并上下文中剔除。

### 9.10 核心状态机

**虚拟联系人生命周期**
```
[active] --owner 删除--> [tombstoned(deleted_at 非空)] --30 天后清理任务--> [purged(物理清理控制面数据)]
```
墓碑期间：历史可读、控制面写接口拒绝、不再创建触发器、沙箱已移除。

**触发器 `vc_triggers.status`**
```
queued --worker 领取--> running --写回消息成功--> succeeded
queued --策略关闭/撤回/联系人删除--> skipped | cancelled
running --重试耗尽/异常--> failed
queued --联系人删除--> cancelled（取消）
```

**Run `vc_runs.status`**
```
pending --worker 执行--> running --最终消息落库--> succeeded
running --LLM/沙箱异常且重试耗尽--> failed
running --删除联系人/策略关闭/撤回--> cancelled
```

**沙箱会话 `sandbox_sessions.status`**
```
not_created --首次触发/owner start--> starting --就绪--> running
running --空闲超时/手动 stop--> stopped --下次触发/start--> starting
starting/运行中异常--> failed --下次触发--> starting（重建容器）
running/stopped --删除联系人/镜像升级--> removed
```

**人格蒸馏 `persona_distillations.status`**
```
pending --worker--> running --成功--> succeeded --apply--> (写 distilled_persona, applied_at 置位)
running --失败--> failed
```

**策略生效优先级**
```
friend override 字段(非 NULL) > default policy 字段 > 代码默认值(auto_reply=true, allow_tools=true)
```

### 9.11 空态 / 异常态

| 场景 | 期望表现 |
|---|---|
| 创建面板无虚拟联系人 | `MochiEmptyState`「还没有虚拟联系人」+「创建」按钮（任意已登录用户均可创建，无 Elite 提示）。 |
| 好友列表为空（面板内） | 「还没有人添加它」。 |
| 无 Run / 无思考日志 / 无沙箱日志 / 无记忆 | 对应 Tab 内 `MochiEmptyState` + 说明文字（如「关闭 autoReply 时不会产生运行记录」）。 |
| `autoReply=false` | 聊天页正常收发文字（仅真人发），不出现「正在输入」；面板显示「自动回复已关闭」。 |
| `allowTools=false` | Run 事件中只有 `thought`/`llm_*`/`final`，无 `tool_call`/`tool_result`；面板显示「工具已关闭」。 |
| 沙箱不可用/启动失败 | Run 第 1 次失败触发重建并重试（指数退避 2s/8s/30s，最多 3 次）；仍失败则 Run `failed`、`error_code='sandbox_unavailable'`；触发者不收到错误消息（静默失败），创建者面板可见失败 Run 与日志；可手动「重启沙箱」。 |
| LLM 超时/限流 | 同退避重试；`failed` 时 `error_code ∈ {llm_timeout, llm_rate_limited, llm_error}`；不产生半截消息。 |
| 创建者无权限访问控制面 | 403 `not_virtual_owner`；客户端隐藏入口，直接调用亦被拒绝。 |
| 虚拟联系人已删除 | 资料页/聊天页/成员列表显示墓碑；输入框禁用；发送/加好友/触发接口返回 409 `virtual_contact_deleted`。 |
| 消息撤回在 Run 前/中 | 撤回消息不进入上下文；仅由它触发的触发被 `skipped`；若已生成回复中引用了该消息，仍正常写回（不回滚）。 |
| 并发多好友同时发消息 | 每个联系人全局串行，回复按触发 FIFO 依次写回各自会话；每条回复 `seq` 独立、不串会话。 |
| 群内多个虚拟联系人被 @ | 各自独立触发（互不阻塞），回复都写入同一群会话；任何虚拟联系人消息不触发其他虚拟联系人。 |
| 群内不满足 @ 条件（`mention_only`） | 写 `vc_triggers(status='skipped', skip_reason='not_mentioned')`（可选审计），不回复。 |
| 记忆为空 | 提示词中省略记忆段；面板显示「暂无记忆」。 |
| 蒸馏样本不足 | 422 `validation_error`（`insufficient_impersonation_samples`）。 |
| 沙箱 exec 超时 | 返回 200 + `timed_out=true`、`exit_code=124`（命令被终止）；容器异常返回 503 `sandbox_unavailable`。 |
| 记忆清空后并发 Run | 清空操作写审计并记录时间戳 `cleared_at`；进行中 Run 的抽取结果若 run 开始于清空前则丢弃本次抽取，确保「清空后没有旧内容复活」。 |

### 9.12 虚拟联系人验收标准

**统一与社交能力**
1. 创建出的虚拟联系人在 `users` 表可查到，`is_virtual=true`、`owner_id=创建者`、`zak_id` 合法；`GET /users/{id}` 返回与真人一致的字段结构。
2. 任意真人对其调用 `POST /friends/requests` 默认返回 201 `pending`（`auto_accepted=false`），由创建者审批通过/拒绝；仅当默认策略 `auto_accept_friends=true` 时自动通过返回 200 `accepted`；通过后可 `POST /conversations` 建直接会话并发送文字、图片、文件。
3. 任意群成员可把未删除虚拟联系人拉入群，成员列表可见，群消息可 @ 它。
4. 虚拟联系人调用 `/auth/login`、`/auth/refresh`、`/auth/register` 均无法获得会话（登录 403 `virtual_login_forbidden`）。

**持久唯一**
5. 同一虚拟联系人在两个不同的群被 @、以及被两个不同好友私聊后，`GET /virtual-contacts/{id}/memories` 只显示一份全局记忆（无 group/conversation 分区条件）；创建者任一设备修改人格后，另一设备与所有触发 Run 立即使用新人格。
6. 任意一条回复在所有在线设备上消息 id 与 `seq` 相同；离线设备上线后分页拉取到的是同一条消息而非重复副本。

**可控与权限**
7. 非创建者（包括好友、群友、其他用户）调用以下接口全部返回 403 且 `error.code='not_virtual_owner'`：`PATCH/DELETE /virtual-contacts/{id}`、`PUT/DELETE policies`、`POST impersonate`、`GET runs/events`、`GET sandbox`、`POST sandbox/exec/start/stop/restart`、`GET/POST/DELETE memories`、`POST persona distillations`、`apply`、`/friend-requests`（审批）、`/pov/friends`、`/pov/conversations`、`/pov/friends/requests`。返回体不得泄露任何控制面数据。
8. `autoReply=false`（全局或对某好友）时：好友发消息成功落库（201），1 分钟内无 AI 回复、无 Run、无新记忆、触发器 `skipped(auto_reply_off)`；重新开启后下一条消息正常触发。
9. `allowTools=false` 时：Run 的 `vc_run_events` 不出现 `tool_call`/`tool_result`；沙箱进程无法调用 bash 工具；直接向宿主网关伪造工具请求被拒绝（`403 tool_not_allowed`）。
10. 创建者代发文字/图片/文件：消息 `sender_id=虚拟联系人`、`source='impersonation'`、`actor_id=创建者`；其他成员看到的是虚拟联系人的普通消息；代发不触发 AI 回复；历史查询与同步事件一致。
11. 思考/调用日志：每次触发回复对应一条 `vc_runs` 记录，`GET /runs/{run_id}/events` 按序返回事件；不包含任何密钥明文；创建者可从面板进入沙箱日志与 exec 排障并看到输出。
12. 人格蒸馏：仅创建者的 `impersonation` 文字消息进入蒸馏（可通过注入 `source='ai'` 消息验证不改变输入条数 `message_count`）；样本 < 3 返回 422；`apply` 后 `distilled_persona` 更新并进入下一轮 Run 系统提示。
13. 清空记忆：`DELETE /memories` 返回 `deleted_count`，再次 `GET /memories` 为空；清空后下一次 Run 系统提示不含旧记忆，且旧记忆不会因进行中的 Run 复活。

**删除**
14. `DELETE /virtual-contacts/{id}` 后：`users.deleted_at` 非空；历史消息仍可读且发送者显示为墓碑昵称；新消息 409 `virtual_contact_deleted`；加好友 409；群成员列表保留墓碑条目；不再产生任何 Run；沙箱容器与卷被移除。

**执行质量**
15. 好友在线发送消息，P95 端到端回复时延 ≤ 8 秒（热沙箱，模型正常响应）；冷沙箱首次回复 ≤ 20 秒（P95）。
16. 同一虚拟联系人 10 个并发触发，全部按 FIFO 串行执行，不出现两个 `running` Run；每条触发恰有一条对应回复或明确的失败/跳过记录。
17. 同一虚拟联系人连续收到 3 条消息（间隔 < 1.5s），合并为一次 Run、一条回复，上下文包含 3 条。
18. 沙箱内 `env`、`/proc/1/environ`、`/workspace`、日志中检索不到任何模型 key、数据库密码、Redis 密码；沙箱不能直连公网（非白名单域名失败），能通过网关访问说明中列出的白名单域名与 LLM 接口。
19. 删除联系人后沙箱容器在 30 秒内消失；空闲 15 分钟后容器自动停止，下次消息自动拉起。
20. **记忆来源（0.1.7）**：创建者代发文本落库后规则写入 `memories(source='impersonation')`（全局按 `contact_id`、`content_hash` 去重、超长切块、每来源保留最近 200 条，无 BYOK key 也落记忆）；`AI 回复`/`memory_save` 写 `source='ai'`；手动新增 `source='manual'`；`GET/POST/DELETE .../memories` 返回并支持按来源筛选/清空；回复 prompt 注入带来源标注；蒸馏只读 `impersonation`，绝不读 `ai`/`manual`（对应 `vc_memory_sources_flow.rs`）。
21. **AI 媒体消息（0.1.8，OD-07）**：虚拟联系人 AI 回复支持 `content_type=image|file`（`source='ai'`、`sender_id=虚拟联系人`、附件结构与普通图片/文件完全一致、稳定可下载）；来源为工作区 `workspace_send_file` 或 BYOK 结构化输出 `{"text":"...","attachments":[{"path":"...","caption":"..."}]}`（最多 9 个）；越界/非法路径忽略只发文本；客户端渲染无 AI 专属标识/样式（对应 `vc_media_flow.rs`、`services/reply_media.rs`）。
22. **群聊代发（0.1.8）**：`POST /virtual-contacts/{contact_id}/impersonate` 支持群会话与 text/image/file；创建者与虚拟联系人均须为群活跃成员（否则 403 `not_in_conversation`）；`group_id` 正确、群成员可见并可下载；非创建者 403 `not_virtual_owner`；直连 POV 仍可用（对应 `impersonation_group_media_flow.rs`）。
23. **智能建议画板式卡片（0.1.10；取代 0.1.8 HTML 卡片）**：`POST /ai/suggestions` 保留旧 `items`（≤3）并返回 `cards:[{id,layout,blocks,accent?,height?,title,body,icon?,action?,created_at}]`（3–5 张、一卡一建议、构图各异；blocks 1–12 个：text/icon/timeline/chips/stat/progress/button/quote/divider/sparkline/bars，块可带 align/span/size；无 HTML/CSS/JS/emoji，内容由服务端校验/裁剪，icon 仅 SF Symbols 白名单，button route 仅白名单；旧 `{title,body,icon,action}` 卡片输入自动转 blocks，每卡保留派生摘要字段）；`mode=default|refresh|replace` + `replace_card_id`/`hint`；无 key/失败明确降级 `cards:[]`+`items:[]` 不造假；每用户限流 429 `rate_limited` + `Retry-After`（对应 `ai_suggestions_cards_flow.rs`、`services/ai_cards.rs`）。

### 9.13 AI 能力与配置（BYOK / 七维人格 / 记忆来源 / 智能建议 / AI 媒体，0.1.3–0.1.10 回写）

- **BYOK（0.1.3，0.1.7 修复）**：`user_ai_settings` 保存用户级 Provider/Base URL/模型/Key（Key 以 AES-256-GCM 密文存储，`AI_CONFIG_SECRET≥32` 主密钥；接口只返回掩码/`api_key_last4`）。接口：`GET/PUT/DELETE /api/v1/me/ai-config`、`POST /api/v1/me/ai-config/test`。Provider：OpenAI / Anthropic / DeepSeek / OpenRouter / OpenCode Go / 自定义；`base_url` 归一化（补/保留版本段、去 `/chat/completions` 等）；OpenCode Go 自动补 `/v1` 并带 `x-opencode-session`。测试/生成错误语义：`invalid_api_key`、`provider_http_400`、`provider_http_error`、`network_timeout`、`network_error`、`rate_limited`、`invalid_response`、`ai_config_invalid`、`ai_config_unreadable`、`ai_config_secret_not_configured`；不泄露 Key。无 BYOK/失败明确降级，不造假。
- **智能建议（0.1.6 items → 0.1.8 结构化卡片 → 0.1.10 画板式 blocks）**：`POST /api/v1/ai/suggestions` 收集当前用户真实上下文（未读/申请/好友/动态/虚拟联系人/时间；不泄露会话/用户 ID）生成；0.1.10 响应 `cards:[{id,layout,blocks,accent?,height?,title,body,icon?,action?,created_at}]`（`layout∈stack|row|grid|hero`；`blocks` 1–12 个，类型 text/icon/timeline/chips/stat/progress/button/quote/divider/sparkline/bars，可带 align/span/size；文本/数组超限裁剪、非法块丢弃；icon 仅 `SF_SYMBOL_ICONS` 白名单；无 HTML/CSS/JS/emoji）并保留 `items`（≤3）与派生摘要字段；`mode=default|refresh|replace` + `replace_card_id` + `hint`；`services/ai_cards.rs` 解析/校验；无 key/失败 `degraded:true, cards:[], items:[]`；每用户限流 `AI_SUGGESTIONS_RATE_LIMIT_PER_MIN`（默认 10/60s，缓存命中不计）→ 429 `rate_limited` + `Retry-After`。
- **immortal-skill 七维人格蒸馏（0.1.3）**：维度 `closeness/initiative/stability/expressiveness/humor/boundaries/routine`（0..1）+ `quirks/catchphrases/topics/summary`，标签与版本 `immortal-skill-7d-v1`；仅读创建者 `source='impersonation' AND actor_id=owner AND content_type='text' AND deleted_at IS NULL` 文本样本（绝不读 `ai` 与 `manual`）；样本 <3 → 422 `insufficient_impersonation_samples`；异步任务 `pending→running→succeeded/failed`，`preview`/`apply`；0.1.11 起默认策略 `auto_distill`（默认 false）为 true 时新代发消息 15s 去抖自动重蒸馏并 apply（false 不建自动 job，手动触发始终可用）；无 key/失败显式失败并保留旧人格；`distilled_persona` 注入下一轮 Run。0.1.10 修复：蒸馏 worker 必须有外网出口（生产 worker 容器缺 egress 曾导致 DNS/连接失败恒报 `network_error`）；错误细分（DNS/TLS/连接/超时/鉴权/HTTP）+ `error_message` + 失败时保留 `provider`/`model` + worker 结构化告警日志 + `response_format` 被拒自动回退。
- **记忆来源（0.1.7）**：`memory.source ∈ {manual, impersonation, ai}`；代发文本落库后写 `impersonation` 全局记忆（按 contact_id、去重/切块/每来源 200 条，无 key 也写）；AI 回复/`memory_save` 写 `ai`；手动 `manual`；prompt 注入带来源标注；`memory_search` 返回 source；记忆接口按来源筛选/清空（非创建者 403）。
- **AI 媒体消息（0.1.8 服务端，OD-07）**：AI 回复支持 `content_type=image|file`；来源为沙箱工作区 `workspace_send_file` 工具或 BYOK/结构化输出 `{"text":"...","attachments":[{"path":"...","caption":"..."}]}`（最多 9 个；非法/越界忽略仅发文本）；`services/reply_media.rs` 读取工作区文件→内部端点写入对象存储→创建 `uploader_id=虚拟联系人` 附件；`ReplyWorker` 以 `client_msg_id=run_id` 落库并拆分为图片/文件消息；附件复用稳定内容 URL 与会话成员鉴权；消息 DTO 无新增字段（`content_type/source/sender_id/attachments` 与普通图片/文件一致）。
- **沙箱/双手**：见 §9.7（持久工作区 + `workspace_*` + owner workspace API + `workspace_send_file`）。
- **客户端**：AI 设置页（Provider 预设/Base URL/模型/Key 掩码/测试/删除；0.1.7 页脚含「虚拟联系人」待 WP-5 修复）、主页智能建议卡、面板人格/记忆/日志（0.1.10 画板式 `cards[].blocks` 渲染与 AI 媒体气泡由客户端 0.1.10 接入）。

## 10. 控制面板（创建者 App 内；0.1.7 实现回写）

### 10.1 入口（隐藏入口，普通 UI 无入口/无文案）

- **无独立「我的虚拟联系人」列表入口，也无聊天页「控制面板」按钮**（0.1.3 起改为隐藏入口；0.1.7 复核）。
- **创建入口**：`消息 → 右上角切「联系人」→ 新的朋友/添加好友`，在「好友 ID」输入 `virtual`（trim、大小写不敏感；`ContactsExtraScreens.kt:205-211`）→ 进入「新建联系人」隐藏向导（`VirtualContactCreateScreen`：头像/昵称/简介/4 位访问密码；口令仅本地加盐 SHA-256 `salt::sha256` 保存，不上传服务端）。任意已登录用户均可创建（0.1.2 起无 Elite 门槛）。
- **控制面板入口**：创建后进入虚拟联系人**资料页**（`VirtualContactProfileScreen`）；在**资料页头像**上 **3 秒窗口内连续轻点 5 次**（`VirtualContactScreens.kt:298-332`）→ 全屏访问口令验证 `VirtualUnlockScreen`（非弹窗）→ 输入 4 位口令 → `VirtualControlPanelScreen`。会话页顶栏头像（`ChatHeaderAvatar`）单击只进入资料页（不触发五连击）；普通好友资料页无任何控制入口。
- 非创建者在任何入口都看不到控制面板/专属提示；直接调用控制面 API 一律 403 `not_virtual_owner`。
- 创建向导/口令页/控制面板/POV 视角页允许出现面板说明文案；**其余普通 UI 路径不得出现「虚拟联系人/AI/自动回复/代发/机器人」专属文案**（`qa/check_no_virtual_copy.sh`）。
- 注：0.1.7 创建页 footer 仍写「…会话页连续轻点顶部头像 5 次…」，与实际（资料页头像五连击）不一致，属 WP-5/VC-01 待修正文案（见 `docs/walkthrough/doc-drift.md`）。

### 10.2 页面结构（7 Tab；`MochiTabRow`）

1. **策略**（tab 0）：默认策略开关（自动回复 `autoReply`、允许工具调用 `allowTools`、自动通过好友申请 `autoAcceptFriends`）；「按好友覆盖」列表（`GET /policies` 展示，未覆盖继承默认；覆盖编辑/移除 UI 由 VC-06 补齐）；回复风格分段（简洁/平衡/详尽）；人格 `persona` 展示（`MochiExpandableText`）。
2. **人格**（tab 1）：当前蒸馏人格/最近结果（七维：亲近度、主动度、情绪稳定、表达能力、幽默感、边界感、生活规律 + 语气/名称/quirks/catchphrases/topics/summary）；蒸馏历史列表与详情；「开始蒸馏」/「应用」（preview→apply，样本 <3 报错）；自动重蒸馏（新代发消息 15s 去抖）结果展示。无 BYOK/失败显式失败不产出假人格。
3. **代发**（tab 2）：虚拟联系人好友列表 → 选择好友进入 POV 会话（`ChatScreen` 以虚拟联系人身份发言）；**0.1.7 仅好友列表，无群聊入口/无代发横幅**（VC-02/VC-03 由 WP-2/5 补齐：统一发送管线支持图片/文件/群聊、POV 横幅/退出、outbox/多端）。
4. **好友**（tab 3）：虚拟联系人 POV 好友列表、好友申请（incoming/outgoing）审批通过/拒绝、POV 发起好友申请/添加好友（`/pov/friends`、`/pov/friends/requests`、`/friend-requests`）。
5. **记忆**（tab 4）：按来源筛选（全部 / manual / impersonation / ai）+ 搜索；新增记忆（内容 + 重要度）；单条删除；清空全部/按来源（二次确认）；来源标签（0.1.7：手动/代发/AI 生成）与图标。
6. **日志**（tab 5）：活动日志/Run 事件列表（`MochiLogView`，`followTail` 可开关；筛选 chips）；清空日志（二次确认）；Run 详情/事件过滤由 VC-06 补齐。
7. **沙箱**（tab 6）：沙箱状态（`GET /virtual-contacts/{id}/sandbox`；`SANDBOX_RUNNER=stub` 时明确 `sandbox_unavailable`）；「打开沙箱」进入 `VirtualSandboxScreen`（启动/停止/重启/exec/日志/stream 过滤）；工作区列表/下载/软删通过接口与面板入口（VC-06 完善）。

### 10.3 控制面板验收

- 普通 UI 走查（J28）：除创建/口令/面板/POV 页外无任何虚拟联系人/AI/自动回复/代发/机器人文案、徽标、分区或样式；`qa/check_no_virtual_copy.sh`（WP-5 修复后无参数）PASS。
- 资料页头像 3 秒内五连击触发全屏口令页；口令错误有提示且不进入；正确进入面板；重启 App 后本地口令仍有效；普通好友 5 连击不触发任何页面。
- 面板 7 Tab 切换保留滚动位置；策略开关保存后立即生效并写日志/toast；人格蒸馏 preview→apply 正常（进行中/失败有态）；记忆来源筛选/新增/删除/按来源清空可用且有确认；日志跟随/筛选/清空正常；沙箱启停/重启/exec/日志可用；代发/好友 Tab 可用且 POV 不串会话。
- 用好友账号抓包重放控制面请求时返回 403 `not_virtual_owner`，客户端展示明确错误且不崩溃、不展示任何残留数据。
- 删除虚拟联系人二次确认后墓碑展示「已注销」/历史可读；群内系统消息与错误文案中性（0.1.8 服务端）。
- 面板允许专属文案；退出面板/返回普通界面后无残留提示或标签。

## 11. 全局错误码与 HTTP 状态码

| HTTP | `error.code` | 触发场景 |
|---|---|---|
| 400 | `bad_request` | 请求体不可解析、缺必填参数 |
| 401 | `unauthorized` | 无/非法 access token |
| 401 | `token_expired` | access token 过期（客户端应 refresh） |
| 401 | `invalid_credentials` | 登录账号或密码错误 |
| 401 | `refresh_token_invalid` / `refresh_token_reused` | refresh 失效/重用 |
| 403 | `forbidden` | 已登录但无权执行（非成员、非发送者撤回、普通成员改群等） |
| 403 | `not_virtual_owner` | 非创建者访问虚拟联系人控制面（含代发、策略、日志、沙箱、记忆、蒸馏、编辑、删除） |
| 403 | `virtual_login_forbidden` | 虚拟联系人尝试登录/刷新 |
| 403 | `account_disabled` | 账号已注销/禁用；目标用户不可用 |
| 403 | `not_in_conversation` | 非会话成员读写会话 |
| 403 | `friend_required` | 直接会话要求好友关系 |
| 403 | `not_group_member` | 非群成员访问群 |
| 403 | `muted` | 被禁言 |
| 403 | `group_dissolved` | 群已解散 |
| 404 | `not_found` | 资源不存在或不可见 |
| 409 | `conflict` | 通用状态冲突 |
| 409 | `username_taken` / `zak_id_taken` | 注册冲突 |
| 409 | `already_friends` / `friend_request_exists` | 好友关系已存在/申请中 |
| 409 | `already_member` | 已在群内/已是会话成员（幂等接口可返回 200 的场景除外） |
| 409 | `virtual_contact_deleted` | 虚拟联系人已软删墓碑 |
| 409 | `owner_must_transfer` | owner 未转让就退群 |
| 409 | `group_full` | 群成员或虚拟联系人数量达上限 |
| 409 | `cursor_expired` | `sync_events` 游标过旧，需重建 |
| 409 | `run_not_finished` / `distillation_not_ready` | 对未完成 Run/蒸馏的非法操作 |
| 413 | `payload_too_large` / `too_many_attachments` | 附件超限或数量超限 |
| 422 | `validation_error` | 字段格式/业务校验失败（`details.field` 指明字段） |
| 429 | `rate_limited` / `quota_exceeded` | 频率或配额超限（含虚拟联系人 Run 配额） |
| 500 | `internal_error` | 未预期异常 |
| 503 | `sandbox_unavailable` / `service_unavailable` | 沙箱不可用、依赖不可用 |
| 504 | `timeout` | 上游超时（非沙箱 exec 场景） |

补充约定：

- `403 not_virtual_owner` 响应体示例：
  ```json
  {"error":{"code":"not_virtual_owner","message":"只有该账号的创建者可以执行该操作","details":{"contact_id":"..."},"request_id":"req_..."}}
  ```
- 所有 4xx/5xx 带 `X-Request-Id` 响应头，且响应体 `error.request_id` 与之相同。
- 客户端按 `error.code` 映射文案，不直接展示服务端 message；`code` 稳定。
- 0.1.8 起服务端面向用户的系统消息/错误文案中性化：不含「虚拟联系人」字样（改用「该账号」「角色创建者」「角色账号」等），错误码 `not_virtual_owner`/`virtual_contact_deleted` 等保持不变。

## 12. 非功能需求

| 类别 | 要求 |
|---|---|
| 兼容性 | Android 6.0+（minSdk 23），compileSdk 36，Kotlin 2.3；mochi 0.7.1；深色/浅色与旧系统玻璃回退由 mochi 处理；底部 4 Tab（主页/消息/朋友圈/我的）；横屏/平板适配（`MochiTabScaffold` 在 ≥600dp 自动 NavigationRail，`MochiListDetailScaffold` ≥840dp）。 |
| 视觉与动效验收 | **效果对齐 mochi 官方 demo app**（`mochi-showcase`、`example` 及官方 demo APK）：每屏在真实设备/模拟器上并排对照官方 demo 对应页面，组件用法、动效（弹簧/过渡/玻璃回退/Liquid Glass 行为）、排版密度与完成度一致；不得出现「能用但明显低于官方 demo 质感」的页面；**默认启用 mochi 液态玻璃（`mochiGlassMaterials`，按官方 demo 效果），仅当运行时检测到模拟器 SwiftShader 不可用时启动阶段回退为非玻璃材质，真机始终保持液态玻璃**；P3 逐屏走查按 `mochi-components.md` §8 与 `roadmap.md` P3 清单执行。 |
| 性能 | 冷启动到会话列表首帧（有缓存）≤ 1.5s；消息列表滑动 60fps（Jank < 1%）；发送到本机乐观渲染 ≤ 100ms；推送在线送达 P95 ≤ 1.5s；虚拟联系人回复 P95 ≤ 8s（环境正常，见 §9.12）。 |
| 可靠性 | 消息至少一次投递 + 幂等去重 = 有效恰好一次；服务端持久化成功后才返回 201；离线消息不丢（sync 游标）；服务与数据库崩溃后 outbox 可恢复。 |
| 安全 | HTTPS（TLS 1.2+）；密码 Argon2id；refresh token 哈希存储 + 轮换 + 重用检测；最小权限；沙箱隔离与密钥边界（§9.7）；接口统一鉴权与对象级授权；上传类型/大小校验；防 IDOR（所有资源查询带成员/所有权检查）；请求限流（登录 10/min/IP+账号、消息 60/min/用户、媒体签名 60/h、sandbox exec 30/min）。 |
| 隐私 | 虚拟联系人控制面数据（记忆、人格、日志）仅创建者可读；安全策略由模型侧与系统提示共同约束；用户注销为软删 + 30 天物理清理；日志不落明文 token/密码/模型密钥。 |
| 可观测 | 结构化日志（`tracing` JSON）+ `request_id` 贯穿；Prometheus 指标（HTTP 时延、消息发送/秒、push 延迟、trigger 队列长度、Run 成功率/时延、sandbox 启动时延、LLM tokens、错误码分布）；健康检查 `/healthz` `/readyz`。 |
| 可维护 | 接口契约 `openapi.yaml` 为单一事实源；DB 迁移纳入版本控制并可在空库重放；核心业务规则有单元/集成测试（见 `roadmap.md`）。 |

## 13. 范围边界（不做 / 延后）

- **不做**：端到端加密（P0–P3 使用传输层加密 + 服务端可检索存储，便于记忆与多端；E2EE 作为后续评估项）、语音/视频通话、直播/短视频、红包/支付、小程序、Web/iOS 客户端（P3 仅 Android）。
- **不做**：虚拟联系人自主（无创建者操作）发起好友申请/私聊非好友/发朋友圈；虚拟联系人拥有自己的设备/登录态（0.1.2 起创建者可经 POV 接口代其发起申请/会话/发言）。
- **已决策/已淘汰（回写）**：App 内图片编辑（G1）曾按 owner 2026-12-26「方案 C」（mochi 外壳 + 自写 Compose Canvas）实现，**0.1.6 已整体移除**（见 §8.3；是否恢复见 OD-02）；图片加载允许 Coil 仅作非 UI 基础设施（G2）；实时通信采用 MobileIMSDK 方案 A（S2C 唤醒通道；当前实际 WS + 6s 轮询兜底）；沙箱 Pi 运行时使用现成 agent CLI（已落地 `infra/sandbox/pi_cli.py`/`AgentCliPiAdapter`）。
- **待 owner 决策前不做**：应用内相机拍摄 UI（G4）、语音消息录制/播放（G5）、视频消息（G6）、二维码/扫码（G7）、文件内嵌预览（G8）等（见 [mochi-components.md](mochi-components.md) §6；当前按「系统选择器/系统能力」执行，不自写组件）。
- **P2 简化**：群邀请无需对方同意（直接拉入）；朋友圈不含视频；账号注册已接入邮箱验证码（Resend）；0.1.2 起取消 Elite 创建门槛（`is_elite` 字段仅兼容保留）。
- **明确延后（0.1.7 现状）**：消息编辑；结构化转发（当前用 `MochiShareSheet` 选好友转发/合并文本 JSON）；消息搜索（服务端全文检索，gap MSG-01 P0）；端到端加密；离线推送厂商通道完整接入（当前 PushProvider=log/本地通知缺位，gap CONV-01/02 P0）；管理后台。**2026-12-29 新增**：QQ 差距补全（80 项/6 工作包，见 `/tmp/zakchat-qq-gap.md` 与 `docs/walkthrough/`）已排期，虚拟联系人 AI 媒体/群聊代发 0.1.8 服务端已交付。

## 14. owner 决策记录与待确认问题

### 14.1 已确认（owner，2026-12-26）

1. **mochi 缺口 G1 — App 内图片编辑（历史：方案 C；0.1.6 已移除）**：0.1.0–0.1.5 曾采用方案 C（mochi 外壳 + 自写 Compose Canvas），**0.1.6 整体移除**（无 editor 路由/源码/Canvas 豁免）；当前选图仅系统 Photo Picker/相机 + 直接压缩上传；是否恢复由 OD-02 决定。规格见 §8.3，`mochi-components.md` §3.1/S15 / §6 G1 已同步标记移除。
2. **mochi 缺口 G2 — 图片加载 = 允许 Coil（仅非 UI 基础设施）**：Coil 只做下载/解码/缓存为 `ImageBitmap`（或 `Painter`），展示一律走 mochi 内容槽（`MochiProgressiveImage` / `MochiLightbox` / `MochiCarousel` / `MochiEditableGrid` / `MochiAvatar` 等），不得用 Coil 自带 UI 组件替代 mochi 控件。
3. **实时通信 = MobileIMSDK 方案 A 确认**：Android 使用 MobileIMSDK 官方 SDK（`MobileIMSDK4a_tcp`）+ 服务端 Java/Netty sidecar（`MobileIMSDKServer_Open`），**仅作 S2C 唤醒/推送通道**；消息真相源为 Rust REST + PostgreSQL + `sync_events` 游标拉取（详见 `architecture.md` ADR-003）。版本锁定 v6.4 开源版（Apache-2.0）。**生产 TCP TLS 与端口细节仍待定**（见 §14.2）。
4. **沙箱 Pi 运行时 = 使用现成 agent CLI**：具体 CLI 选型在 **P2** 确定；**P1 保留并冻结 `pi-runtime` 适配器契约**（JSON RunRequest 输入 / NDJSON 事件流输出，fake runtime 跑通链路）。约束：CLI 必须被适配器封装、沙箱内无模型密钥、工具受 `allowTools` 控制、仅经 `GATEWAY_URL` 访问模型（详见 §9.7、`architecture.md` ADR-007）。
5. **默认启用 mochi 液态玻璃（2026-12-26）**：根 `MochiTheme(materials = mochiGlassMaterials(...))` 默认开启，按官方 demo 效果；仅当运行时检测到模拟器 SwiftShader 不可用时在启动阶段回退为非玻璃材质（`MochiMaterials()`），真机始终保持液态玻璃；页面不得做外观/玻璃分支。规格见 §1 原则 6、§12，组件接线见 `mochi-components.md` §1、`architecture.md` ADR-010。
6. **新增主页 Tab：AI 卡片页（2026-12-26；0.1.7 实现回写）**：独立品牌风格，UI 全部 mochi 组件；实现为可重排卡片堆叠 `HomeCardDeck`（默认顺序：智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制；划动轮转/点开展开/排序 Sheet 持久化）；每卡必须有加载/空/错误/数据四态；头像/标识只用 mochi 图标（`MochiLucideIcon` + `MochiListIconTile`），不用文字头像；**无演示数据**。规格见 §7.5，映射见 `mochi-components.md` S16。
7. **聊天与联系人合并为「消息」页（2026-12-26；0.1.7 实现回写）**：底部 Tab 改为 **主页 / 消息 / 朋友圈 / 我的**；「消息」页**标题栏右上角**放紧凑 `MochiSegmentedControl(["聊天","联系人"])` 在 聊天/联系人 间切换，各自保留滚动/搜索状态；右下角 FAB 发起聊天/添加好友。规格见 §5.1，映射见 `mochi-components.md` S03/S04/S10。

### 14.1.1 0.1.2 owner 决策

1. **ZakID 品牌统一（0.1.2）**：ZakChat 独立品牌，RainID / rainId / rain_id 全部改为 ZakID / zakId / zak_id；API 字段/响应/文档/错误码只用 `zak_id`（错误码 `zak_id_taken`），路径 `/users/by-zak-id/{zak_id}`；DB 列/约束/索引由 migration 005 迁移；旧输入别名 `rain_id` 与 `/users/by-rain-id/{zak_id}` 仅作历史兼容。
2. **删除 Elite 门槛（0.1.2）**：`users.is_elite` 字段保留兼容，但不再作为创建虚拟联系人或任何其他操作的权限门槛；移除 `elite_required` 错误与提示。
3. **虚拟联系人好友申请（0.1.2）**：不再默认自动通过；好友申请默认 `pending`，由创建者在面板/审批接口通过或拒绝；默认策略新增 `auto_accept_friends`（默认 false），开启后自动通过。创建者拥有虚拟联系人 POV 接口（好友/会话/好友申请）并可代其发起申请/私聊/代发。

### 14.1.2 0.1.3–0.1.10 已落地能力（回写）

1. **用户级 BYOK（0.1.3）**：`user_ai_settings` 表（API Key AES-256-GCM 加密，`AI_CONFIG_SECRET≥32` 主密钥）；`GET/PUT/DELETE /me/ai-config`、`POST /me/ai-config/test`（仅本人、Key 掩码、错误语义明确不泄露 Key）；支持 OpenAI/Anthropic/DeepSeek/OpenRouter/OpenCode Go/自定义 Provider；`base_url` 归一化与 OpenCode Go 会话头（0.1.7）；智能建议 + 虚拟联系人回复/蒸馏共用创建者 Key（Key 不进入沙箱/Pi）。
2. **智能建议（0.1.6 items → 0.1.8 结构化卡片 → 0.1.10 画板 blocks）**：`POST /ai/suggestions` 收集真实上下文由 BYOK 生成；0.1.10 新增画板式 `cards:[{id,layout,blocks,...}]`（blocks 1–12；text/icon/timeline/chips/stat/progress/button/quote/divider/sparkline/bars；服务端 `services/ai_cards.rs` 校验/裁剪、无 HTML/CSS/JS/emoji）、`mode=default|refresh|replace`、单卡替换、无 key/失败明确降级不造假、每用户限流 429；保留旧 `items` 兼容（详见 §9.13/§9.12 #23）。
3. **immortal-skill 七维人格蒸馏（0.1.3）**：维度固定 `closeness/initiative/stability/expressiveness/humor/boundaries/routine`（0..1）+ `quirks/catchphrases/topics/summary`，来源版本 `immortal-skill-7d-v1`；仅读创建者 `source='impersonation' AND actor_id=owner AND content_type='text'` 消息（绝不读 `ai`/`manual`）；样本 <3 → 422；异步 `DistillationWorker`（preview/apply）+ 默认策略 `auto_distill=true`（0.1.11，默认 false）时 15s 去抖自动重蒸馏并 apply；无 Key/失败保留旧人格。
4. **记忆来源区分（0.1.7）**：`memories.source ∈ {manual, impersonation, ai}`；代发文本自动落 `impersonation`（全局按 contact_id、去重/切块/每来源 200 条、无 key 也写）；AI 回复/`memory_save` 写 `ai`；手动 `manual`；回复 prompt 标注来源；蒸馏只读 impersonation；记忆接口支持按来源筛选/清空。
5. **沙箱双手/持久工作区（0.1.3–0.1.8）**：每联系人宿主目录 `{WORKSPACE_ROOT}/{contact_id}` 绑定 `/workspace`；宿主 `services/workspace.rs` 文件工具 + 面板/接口 `workspace` 列表/下载/软删；`allowTools=false` 仅保留 `memory_search`+`reply` 且网关 403 `tool_not_allowed`；0.1.8 `workspace_send_file` 支持 AI 回复把工作区文件发成图片/文件消息。
6. **软件内更新（0.1.5 服务端 + 0.1.6 客户端）**：`GET /api/v1/app/latest`（匿名，ETag/304）+ 客户端下载/SHA-256 校验/安装权限/检查更新（§8.5）。
7. **G1 图片编辑移除（0.1.6）**：见 §8.3；当前无 editor 路由/源码/Canvas 豁免，是否恢复 OD-02。
8. **0.1.8/0.1.10 服务端**：0.1.8 AI 媒体消息（`workspace_send_file`/`reply_media.rs`）、群聊代发（创建者须在群）、文案中性化（系统消息/错误不含「虚拟联系人」）；0.1.10 画板式建议卡片 blocks（取代 0.1.8 HTML 卡片）与人格蒸馏 `network_error` 修复（worker 容器须接入 egress 网络；错误细分/`error_message`/`response_format` 自动回退）；测试 `ai_suggestions_cards_flow.rs`、`ai_byok_persona_flow.rs`、`vc_media_flow.rs`、`impersonation_group_media_flow.rs`、`smoke_prod_010.py`。

### 14.2 仍待 owner 确认（保持待定）

1. **Pi 运行时/CLI 具体选型（已落地回写）**：已实现 `infra/sandbox/pi_cli.py` 安装为镜像内 `/usr/local/bin/pi-cli`（`PI_CLI_FORMAT=pi_ndjson`，经 `GATEWAY_URL`+短时 `SANDBOX_TOKEN` 调 `/internal/sandbox/v1/llm/chat`），由 `AgentCliPiAdapter` 经 `docker exec -i` 注入 NDJSON；仍可配置 `PI_CLI_FORMAT=claude_stream_json PI_CLI_COMMAND=claude`。是否需要更换/固定上游 CLI 版本待 owner 确认。
2. **模型供应商与配额（部分回落为 BYOK 决策）**：已支持用户级 BYOK（多 Provider）+ 服务端 `LLM_*` 回退；仍需 owner 确认：embedding 维度（迁移预留 `VECTOR(1536)`）、每联系人/每日 token 预算与限流策略、AI 媒体（0.1.8）类型/大小/审核/成本上限（OD-07）。
3. **Elite 开通方式（已决议，0.1.2）**：0.1.2 起 owner 决定删除 Elite 门槛，`users.is_elite` 仅保留字段兼容，不再影响任何权限。
4. **mochi 其余缺口决策**（`mochi-components.md` §6，G1 已移除、G2=Coil 已落地）：**G3** 附件 tray 组合（默认用发布库组件等价组合，不走 example 私有 helper）、**G4** 应用内相机（默认系统相机 Intent）、**G10** Compose 布局原语边界（默认按 P1 开工）、**G5–G9 / G11**（语音、视频、二维码、文件内嵌预览、地图、权限引导，默认不做/系统能力）；如 owner 有不同意见请逐项批注。
5. **离线推送通道**：国内厂商推送（华为/小米/OPPO/vivo/荣耀）与 FCM 的账号/证书由谁提供、先接哪一家？是否接受 P3 之前以「下次打开/重连拉取」兜底（无离线通知）。
6. **MobileIMSDK TLS 与部署细节**：生产是否启用 TCP TLS（证书与 8901 端口规划），还是先由内网/反代保护？single-host 部署的 sidecar 资源上限（默认 384MB）确认。
7. **服务器 82.156.99.214 条件**：是否允许直接暴露 80/443、8901 端口？是否已有域名与 TLS 证书？CPU/内存/磁盘规格（决定 sandbox 并发上限与 `--cpus/--memory`）、是否有对象存储（COS/OSS）可用或先用本地 MinIO。
8. **注册与账号**：0.1.2 已上线邮箱验证码注册/找回密码（Resend，生产 `MAIL_ENABLED=true`）；是否保留旧 username 注册兼容、是否需要邀请码待确认。
9. **群规则**：拉人是否免对方同意？虚拟联系人每群上限 10、群成员上限 500 是否合适？
10. **数据保留**：虚拟联系人删除后控制面数据 30 天物理清理、普通用户软删保留策略是否符合预期？
