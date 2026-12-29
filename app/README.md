# ZakChat Android 客户端（app/）— 0.1.7

> 状态：**0.1.7**（`versionCode = 8`，`versionName = "0.1.7"`，`app/build.gradle.kts:17-18`）；本 README 由 WP-6 于 2026-12-29 按实际实现回写（修正旧版 G1 图片编辑/主页五卡/消息页切换/虚拟入口等漂移）。0.1.8 服务端已完成部分能力（AI 自由卡片/AI 媒体/群聊代发），客户端接入情况见 §7。
> 参考：[`docs/spec.md`](../docs/spec.md)、[`docs/mochi-components.md`](../docs/mochi-components.md)、[`docs/walkthrough/`](../docs/walkthrough/README.md)、[`server/README.md`](../server/README.md)

独立于 RainChat 的 IM Android 客户端。UI 组件 **100% 来自 [mochi-compose](https://github.com/feice11/mochi-compose)**（`mochi-compose` / `mochi-icons` / `mochi-markdown`），无 `material3`、无 `material-icons`、无任何其它 UI 库；**G1 图片编辑已于 0.1.6 整体移除，当前没有任何自写 Canvas/编辑器豁免**（`qa/check_ui_policy.sh` 校验）。G2 按 owner 决策引入 **Coil 2.7.0 仅作非 UI 图片加载基础设施**（下载/解码/内存与磁盘缓存为 Bitmap，展示仍走 mochi 内容槽 `MochiProgressiveImage` / `MochiLightbox` 等）。本地优先：SQLite + 应用私有媒体目录 + 草稿；接入 Rust 服务端（`/api/v1` REST + WS 唤醒 + sync 游标）；**不内置任何示例/演示数据**。

## 1. 构建与运行

环境：JDK 17、Android SDK（compileSdk 36）、Gradle Wrapper 8.14.3、Kotlin 2.3.21、AGP 8.13.1。`app/local.properties`（不入库）指向本机 SDK。

依赖坐标（`app/build.gradle.kts`）：

```kotlin
implementation("io.github.feice11:mochi-compose:0.7.1")
implementation("io.github.feice11:mochi-icons:0.7.1")
implementation("io.github.feice11:mochi-markdown:0.7.1")
// G2：Coil 仅作非 UI 图片加载基础设施
implementation("io.coil-kt:coil:2.7.0")
```

- `mochi-compose 0.7.1` 通过 `scripts/publish-mochi-local.sh` 从固定上游 commit 发布到 mavenLocal（`settings.gradle.kts` 将 `mavenLocal()` 置首）；干净机器首次构建前执行 `cd app && ./scripts/publish-mochi-local.sh`。Gradle 走腾讯镜像分发。
- 构建/安装：

```bash
cd app
./gradlew assembleDebug            # 产物 app/build/outputs/apk/debug/ZakChat-debug.apk
adb -s emulator-5554 install -r app/build/outputs/apk/debug/ZakChat-debug.apk
adb -s emulator-5554 shell am start -n com.zakchat.android/.MainActivity
```

- Debug 默认服务端 `http://10.0.2.2:8080`；Release 固定生产 `https://82.156.99.214`（`app/build.gradle.kts:43/47`）。服务端地址可在登录页与「我的 → 服务端」修改并测试 `/healthz`。
- 交互式验收/走查脚本见 [`qa/README.md`](../qa/README.md) 与 [`docs/walkthrough/README.md`](../docs/walkthrough/README.md)；**不要**在走查中指向生产/操作模拟器外设备。

## 2. 架构与数据层（当前代码）

```
app/src/main/java/com/zakchat/android/
├── ZakChatApplication.kt / MainActivity.kt / AppGraph.kt
├── data/
│   ├── model/Models.kt          领域模型（UserProfile / Conversation / Message / Contact / FriendRequest /
│   │                            Group / Moment / VirtualContact / VirtualMemory / AiConfig / AiSuggestion...）
│   ├── codec/Codec.kt           org.json 编解码
│   ├── local/ZakDatabase.kt     SQLiteOpenHelper + LocalStore（空库启动）
│   ├── remote/                  ZakChatApi / HttpZakChatApi / ApiCodec / SessionStore / MediaUploader / RealtimeClient
│   ├── media/LocalMediaRepository.kt  系统 Picker 导入 / 相机临时文件 / 图片解码缓存 / 缓存统计
│   ├── repository/              AiRepository / HomeDeckRepository / LocalRepositories / Repositories（Auth/Chat/Contact/Group/Moment/VirtualContact/Settings）
│   ├── sync/SyncManager.kt      bootstrap + events 游标、离线 outbox、实时重连
│   └── update/AppUpdateManager.kt  /app/latest 检查更新、下载/SHA-256/安装
├── domain/VirtualContactEngine.kt  本地规则引擎（离线兼容；真实 AI 回复由服务端产生）
└── ui/
    ├── ZakChatApp.kt            MochiTheme（外观/种子色/液态玻璃默认+软件 GPU 回退）+ 根宿主 + MochiNavHost + MochiTabScaffold
    ├── glue/UiGlue.kt           Routes / Coil→ImageBitmap 接线 / 格式工具
    └── screens/                 全部页面（见 §3）
```

- **本地缓存**：`zakchat.db` SQLite（空库启动）；`LocalSettingsRepository` 用 SharedPreferences/DataStore 保存外观、通知、服务端地址、种子色、引导状态、朋友圈封面；主页卡片顺序/顶卡用 DataStore `zakchat_home_deck`（`HomeDeckRepository`）。
- **真实服务端**：`HttpZakChatApi`（`/api/v1` snake_case，401 单飞 refresh，`ErrorEnvelope → ApiException` 映射中文文案）；`SyncManager` 做 `sync/bootstrap` + `sync/events` 游标、WS（`ws://<baseUrl>/api/v1/realtime/ws`，6 秒轮询兜底）、离线 outbox（`client_msg_id` 幂等）；登出清空本地业务表与媒体、保留设置。
- **图片加载（G2）**：Coil 仅在 `AppGraph.imageLoader` 下载/解码/缓存；`UiGlue.loadMediaBitmap`/`rememberMediaBitmap` 转 `ImageBitmap`，由 `MochiProgressiveImage`/`MochiAvatar` 等内容槽渲染；0.1.7 增加稳定 URL 磁盘缓存与 403 恢复（`attachmentIdFromUrl` 从 `/api/v1/media/{uuid}/content` 提取并重试）。
- **图片压缩上传**：`MediaUploader` 最长边 ≤1600px、JPEG 85（头像 512px），预签名 PUT → `complete`；purpose：`chat_image`/`chat_file`/`avatar`/`moment_image`。
- **AI/虚拟联系人（0.1.7）**：
  - **BYOK**：`AiSettingsScreen` 支持 OpenAI/Anthropic/DeepSeek/OpenRouter/OpenCode Go（`custom` + 固定 `https://opencode.ai/inference/go/v1`）/自定义；Base URL 归一化；Key 服务端 AES-256-GCM 存储只回掩码；测试/删除；错误语义映射。
  - **智能建议**：主页智能建议卡调用 `POST /ai/suggestions`（0.1.6 items；0.1.8 服务端 `cards` 自由卡片客户端待接入）；无 key/失败明确空态降级，不造假。
  - **记忆来源**：`manual / impersonation / ai`，控制面板记忆 Tab 带来源标签（手动/代发/AI 生成）与筛选/新增/删除/按来源清空；0.1.7 服务端代发自动写 `impersonation`、蒸馏只读 impersonation。
  - **七维人格蒸馏**：面板展示七维（亲近度/主动度/情绪稳定/表达能力/幽默感/边界感/生活规律）+ quirks/catchphrases/topics/summary；preview/poll/apply；样本不足/无 key 显式失败不造人格。
  - **AI 媒体（0.1.8 服务端）**：`workspace_send_file`/结构化回复可产出图片/文件消息；客户端当前按普通图片/文件消息渲染能力具备，AI 媒体提示/入口等由后续 WP-2/5 完整接入并验收。

## 3. 页面与组件映射（0.1.7 实际）

主导航：`MochiTabScaffold` 四个底部 Tab（`MochiTabItem` + `MochiBadge` 角标，宽屏自动 NavigationRail）：**主页 / 消息 / 朋友圈 / 我的**。

- **主页（`HomeTab` + `HomeCardDeck`）**：**卡片堆叠**——顶卡 + 4 张后叠（`HomeCardDeck.kt`，对齐 mochi `MochiCardStack` 视觉语言但支持实体卡片拿起拖动/松手飞出轮转、点按或右上角按钮展开为 5 张竖卡）；默认顺序 **智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制**；右上角 `arrow-up-down` 打开「编辑卡片顺序」`MochiSheet`（上移/下移），顺序与顶卡由 `HomeDeckRepository` 持久化；`MochiLargeTitleScaffold` + 通知设置按钮 + 下拉刷新；全部由本机真实状态/接口派生，无演示数据，每卡空态/加载/错误/数据态；图标/配图全部 `MochiLucideIcon` / `MochiListIconTile`。
- **消息（`MessagesTab`）**：聊天与联系人合并页；**标题栏右上角**紧凑 `MochiSegmentedControl(["聊天","联系人"])`（宽 132dp/高 30dp）切换；两页签各自保留搜索词与 `LazyListState`；聊天列表含会话行（头像/未读 badge/置顶 chip/长按 `mochiEditMenu`）；联系人页签合并普通联系人与虚拟联系人（同构 `ContactBookEntry`、同字母分组 `MochiIndexBar`、同菜单，无虚拟标签）；右下角 `MochiFloatingActionButton` 发起聊天/添加好友；联系人页提供好友申请与「添加好友」Sheet（输入 `virtual` 进入隐藏创建向导）。
- **聊天（`ChatScreen`）**：`MochiToolbarScaffold`/`MochiTitleBar`（`ChatHeaderAvatar` 单击进资料页；副标题统一「好友」或备注，不显示 AI/虚拟标签）；`MochiComposerBar`（回复横幅、附件 chips、附件 tray 相册/图片/拍摄/文件）；`MochiMessageRow`/`MochiMessageBubble`/`MochiMessagePosition`；长按 `MochiContextMenu(preview=…)`（图片预览/灯箱、链接 `MochiWebPreviewCard`/内置浏览器、文本预览）；多选 `MochiSelectionToolbar`；转发 `MochiShareSheet`；多图 `MochiCarousel`/叠放 + `MochiLightbox`；群成员/公告 `MochiSheet`；`@` 提及 `MochiChipGroup`；系统消息 chip/墓碑；对方文本 `MochiBlurRevealText`；选图直接导入附件（**无编辑入口**）。
- **虚拟联系人（隐藏入口）**：**无独立列表/无聊天页控制面板按钮**；`消息→联系人→新的朋友/添加好友` 输入好友 ID `virtual`（trim/大小写不敏感）→ `VirtualContactCreateScreen`「新建联系人」（头像/昵称 1–32/简介 ≤120/4 位访问密码；本地加盐 SHA-256）；创建后进入 `VirtualContactProfileScreen`（与普通好友资料页同构：头像/昵称/备注/简介/添加时间/发消息/删除好友，无标签）；**3 秒内连续轻点资料页头像 5 次** → 全屏 `VirtualUnlockScreen`（口令）→ `VirtualControlPanelScreen`（7 Tab：**策略/人格/代发/好友/记忆/日志/沙箱**；当前代发仅好友列表+文字，VC-03 后补群聊/媒体/横幅）；`VirtualSandboxScreen` 为沙箱控制台（启动/停止/重启/exec/日志）。非创建者无入口，直调控制面 403 `not_virtual_owner`。
- **朋友圈（`MomentsTab` / `MomentComposeScreen`）**：**全宽封面**（系统 Photo Picker 设置/恢复默认，主题渐变兜底）；`MochiExpandableText`、多图堆叠/九宫格 `MochiEditableGrid(editing=false)` + `MochiLightbox`、`MochiChip`、长按 `MochiContextMenu`、评论 `MochiTextField`、`MochiShareSheet`、发布页 `MochiEditableGrid` 拖拽排序 + `MochiSegmentedControl`（好友/公开）+ 系统 Picker/相机；无图片编辑。
- **我的/设置（`MeTab`/`SettingsScreens`/`AiSettingsScreen`）**：我的页有头像/昵称/ZakID/邮箱、统计、`MochiCardStack` 数据卡（本地媒体/服务端/版本）、近 7 天 `MochiBarChart`、设置入口（**AI 设置**、外观、通知、缓存与存储、服务端、内置浏览器、新手引导、关于 ZakChat）与账号（邮箱/资料状态/退出登录）；**无「我的虚拟联系人」列表入口**。AI 设置页含 Provider 胶囊（含 OpenCode Go 预设）、Base URL/模型/Key 掩码/更新/测试/删除；footer 当前仍含「虚拟联系人」文案（VC-01 待修）。关于页含版本/组件库/缓存/服务端/**检查更新**/组件展示；`AppUpdateManager` 走 `/app/latest` 下载/SHA-256/安装权限。
- **认证（`AuthScreens`）**：邮箱验证码注册（Resend；`MAIL_ENABLED=false` 时兼容无码）、邮箱/用户名/ZakID 登录、忘记密码表单（发码/重置）、注册/登录错误 `MochiDialog`。
- **路由**：`rememberMochiNavigator` + `MochiNavHost` 字符串路由（`UiGlue.Routes`：`main`、`chat/{id}`、`contact/{id}`、`virtual/{id}`、`virtual/{id}/unlock`、`virtual/{id}/panel`、`virtual/{id}/actas`（0.1.7 未接线，VC-03 补）、`virtual/{id}/sandbox`、`virtual/new`、`group/{id}/settings|members`、`contacts/requests`、`groups/new`、`moments/compose`、`profile/edit`、`settings/appearance|ai|notifications|storage|about|server`、`showcase`）；未使用 `mochi-nav-typed`。

### 路由/页面表（0.1.7）

| 路由 | 页面 | 主要 mochi 组件（全部发布库） | 官方 demo 对照 |
|---|---|---|---|
| `main`(tab0) | 主页 `HomeTab` + `HomeCardDeck` | `MochiLargeTitleScaffold`、`MochiBarIconButton`、`HomeCardDeck`（自研卡片堆叠容器，卡内全 mochi）、`MochiListCard` 内容（`MochiListRow`/`MochiListIconTile`/`MochiLucideIcon`/`MochiEmptyState`/`MochiStatRow`/`MochiStat`/`MochiBarChart`/`MochiSwitch`/`MochiButton`/`MochiExpandableText`）、`MochiSheet`（排序/通知）、`MochiRefreshIndicator` | `CardStackPage` / `ListPage` / `RefreshPage` / `StatDemo` / `ChartPage` |
| `main`(tab1) | 消息合并页 `MessagesTab`（聊天/联系人） | `MochiLazyCompactTitleScaffold` + 右上角 `MochiSegmentedControl`、`MochiSearchBar`、`MochiListSection`/`rows`、`MochiListRow`（`MochiAvatarFor`、`MochiAvatarGroup`、`MochiBadge`、`MochiListStatusChip`）、`Modifier.mochiEditMenu`、`MochiSheet` 发起聊天、`MochiIndexBar`、`MochiFloatingActionButton`、`MochiEmptyState`、下拉刷新 | `ListPage` / `IndexBarPage` / `ListEditPage` / `RefreshPage` / `SegmentedPage` / `SheetPage` |
| `chat/{id}` | 单聊/群聊 `ChatScreen` | `MochiToolbarScaffold`/`MochiTitleBar`、`ChatHeaderAvatar`、`MochiComposerBar`（`MochiComposerReplyBanner`、`MochiComposerIconButton`、`MochiChipGroup`/`MochiRemovableChip`、`MochiListSection`+`MochiListRow` tray）、`MochiMessageRow`/`MochiMessageBubble`/`MochiMessagePosition`、`withMochiItemAnimation`、`MochiContextMenu`（preview）、`MochiBlurRevealText`、`MochiCarousel`+`MochiLightbox`、`MochiShareSheet`、`MochiSelectionToolbar`、`MochiSheet`（群成员/公告）、`MochiMarqueeText`、`@` 提及 `MochiChipGroup`、系统消息；选图直接导入（无编辑） | `ComposerBarPage` / `MessageBubbleDemo` / `ContextMenuPage` / `CarouselPage` / `ShareSheetPage` / `EditMenuPage` |
| `contacts/requests` | 新的朋友 `FriendRequestsScreen` | `MochiLazyCompactTitleScaffold`、`MochiListSection`、`MochiSheet`+`MochiListTextFieldRow`、`MochiLoadingButton`、`MochiListStatusChip("自动通过")`、`MochiEmptyState` | `ListPage` / `SheetPage` / `LoadingButtonDemo` |
| `contact/{id}` | 好友资料 `ContactProfileScreen` | `MochiLazyCompactTitleScaffold`、`MochiAvatarFor`、`MochiListSection`、`MochiSheet` 编辑、`MochiDialog` 删除确认、`MochiButton` | `AvatarPage` / `SheetPage` / `DialogPage` |
| `groups/new` | 发起群聊 `GroupCreateScreen` | `MochiLazyCompactTitleScaffold`、`MochiListSection`、`MochiListRow(checked=…)`、`MochiLoadingButton`、`MochiEmptyState` | `ListEditPage` / `LoadingButtonDemo` |
| `virtual/new` | 隐藏新建联系人 `VirtualContactCreateScreen` | `MochiLazyCompactTitleScaffold`、`MochiBarButton`、`MochiAvatarFor`、`MochiListSection`、`MochiListTextFieldRow`、`MochiToast`/`MochiDialog` | `TextInputPage` / `AvatarPage` / `LoadingButtonDemo` |
| `virtual/{id}` | 虚拟联系人资料 `VirtualContactProfileScreen`（与普通资料页同构） | `MochiLazyCompactTitleScaffold`、`MochiAvatarFor`（五连击热区）、`MochiListSection`、`MochiListRow`、`MochiButton`、`MochiDialog` | `AvatarPage` / `ListPage` / `DialogPage` |
| `virtual/{id}/unlock` / `panel` | 口令 + 控制面板 `VirtualUnlockScreen`/`VirtualControlPanelScreen` | `MochiLazyCompactTitleScaffold`、`MochiTabRow`（7 Tab）、`MochiListSection`/`MochiListRow`、`MochiSwitch`、`MochiSegmentedControl`、`MochiChipGroup`、`MochiExpandableText`、`MochiLogView`、`MochiLoadingButton`、`MochiDialog`、`MochiToast`、`MochiEmptyState` | `LogViewPage` / `SwitchPage` / `SegmentedPage` / `ListPage` / `ChipPage` / `DialogPage` |
| `virtual/{id}/sandbox` | 沙箱 `VirtualSandboxScreen` | `MochiToolbarScaffold`、`MochiTitleBar`、`MochiComposerBar`、`MochiMessageRow`/`MochiMessageBubble`、`MochiLogView`、`MochiListSection`、`MochiEmptyState`、`MochiListStatusChip` | `ComposerBarPage` / `LogViewPage` / `MessageBubbleDemo` |
| `main`(tab2) | 朋友圈 `MomentsTab` | `MochiLazyLargeTitleScaffold`、全宽封面、`MochiListCard`、`MochiAvatarFor`、`MochiExpandableText`、`MochiEditableGrid(editing=false)` 1–9 图 + `MochiLightbox`/`mochiLightboxSource`、`MochiChip`、`MochiIconButton`/`MochiIconDropdown`、`MochiContextMenu`、`Modifier.mochiEditMenu`、`MochiTextField` 评论、`MochiShareSheet`、`MochiEmptyState` | `ExpandableTextDemo` / `EditableGridPage` / `CardStackPage` / `ShareSheetPage` |
| `moments/compose` | 发布动态 `MomentComposeScreen` | `MochiLazyCompactTitleScaffold`、`MochiTextField`、`MochiEditableGrid`（拖拽排序）、`MochiChipGroup`+`MochiRemovableChip`、`MochiSegmentedControl`（好友/公开）、`MochiLoadingButton`、系统 Photo Picker/相机 | `EditableGridPage` / `TextInputPage` / `SegmentedPage` |
| `main`(tab3) | 我的 `MeTab` | `MochiLazyLargeTitleScaffold`、`MochiAvatarFor`、`Modifier.mochiPrivacy`、`MochiStatRow`/`MochiStat`、`MochiCardStack`（本地媒体/服务端/版本）、`MochiBarChart`（近 7 天消息）、`MochiListSection` 设置/账号/开发者 | `StatDemo` / `CardStackPage` / `ChartPage` / `PrivacyPage` |
| `profile/edit` | 编辑资料 `ProfileEditScreen` | `MochiLazyCompactTitleScaffold`、`MochiListSection`、`MochiListTextFieldRow`、`MochiAvatarFor` + 系统 Photo Picker | `TextInputPage` / `AvatarPage` |
| `settings/appearance` | 外观 `AppearanceScreen` | `MochiSelectFrame` + `MochiMiniature` + `MochiPrerendered` + `MochiSelectionCheck`、`MochiListSection`、`MochiColorWell`→`MochiColorPickerSheet`、液态玻璃开关 | `ColorPickerPage` / 主题示例 |
| `settings/ai` | AI 设置 `AiSettingsScreen` | `MochiLazyCompactTitleScaffold`、`MochiListSection`、`MochiListRow`、`MochiListStatusChip`、`MochiChipGroup`/`MochiChip`（Provider）、`MochiListTextFieldRow`、`MochiLoadingButton`、`MochiButton`、`MochiDialog`、`MochiLucideIcon` | `TextInputPage` / `ChipPage` / `LoadingButtonDemo` / `DialogPage` |
| `settings/notifications` | 通知 `NotificationsScreen` | `MochiListSection`、`MochiSwitch`（4 开关；当前本地设置，系统通知/推送待 WP-3 CONV-01/02） | `SwitchPage` |
| `settings/storage` | 缓存与存储 `StorageScreen` | `MochiListSection`、`MochiListRow`、`MochiListButton`（清理临时缓存，不删聊天媒体） | `ListPage` / `RefreshPage` |
| `settings/server` | 服务端 `ServerConfigScreen` | `MochiTextField`、`MochiButton`、`MochiLoadingButton`（测试连接）、`MochiListSection` | `TextInputPage` / `LoadingButtonDemo` |
| `settings/about` | 关于 `AboutScreen` | `MochiAvatar`、`MochiListStatusChip`、`MochiListSection`（版本/UI 库/图标/缓存/服务端/**检查更新**）、`MochiMarkdown`、`MochiDialog`（更新提示/下载） | `MarkdownPage` / `ListPage` |
| `showcase` | 组件展示 `ShowcaseScreen` | 按钮/图标按钮/按钮组、Chip/RemovableChip、Segmented、Switch、Slider/StepSlider、Stepper、TextField/SuggestionField、Toast（show/showUndo）、Dialog、Sheet、ShareSheet、Tooltip、Dropdown、EditMenu、SwipeRow、ListRow/ListButton、Badge/BadgedBox/Avatar/AvatarGroup/Stat/StatRow、CardStack、EditableGrid、Carousel、Lightbox、WheelPicker、ColorWell、Calendar、ExpandableText、LogView、Markdown、Privacy、BarChart、EmptyState/ActivityIndicator/ProgressBar/LoadingButton | 各组件官方 demo 页 |

## 4. 约束与缺口说明

- **只用 mochi**：源码无 `androidx.compose.material3` / `androidx.compose.material.icons` / 其它 UI 库 import；图标全部 `MochiLucideIcon`；形状 `MochiRoundedRectangle`/`MochiCapsule`；文字/颜色/间距 `MochiTheme.textStyles`/`MochiTheme.colorScheme`/`MochiDefaults`。`Box/Row/Column/LazyColumn/Image` 仅作 mochi slot 内排布与图片承载（G10 边界）。
- **G1 图片编辑：已移除（0.1.6）**：无 `ImageEditorScreen`/editor 路由/`editor/canvas` 源码/引用；无任何编辑入口；选图走系统 Photo Picker/相机 → 压缩上传（聊天/朋友圈/头像一致）；**不存在自写 Canvas 豁免白名单**（`qa/check_ui_policy.sh` 验证）。是否恢复见 owner OD-02。旧版 README 中关于 G1 方案 C/编辑器验收/入口的内容已作废。
- **G2 图片加载（Coil 2.7.0，仅非 UI 基础设施）**：`AppGraph.imageLoader` + `UiGlue.loadMediaBitmap`/`rememberMediaBitmap`；`MediaImage` 用 `MochiProgressiveImage` 承载，头像经 `MochiAvatar` 内容槽，`MochiLightbox`/`MochiEditableGrid`/`MochiCarousel` 只接收 `ImageBitmap`。0.1.7 头像稳定 URL/公开读/403 恢复/磁盘缓存。
- **G3 附件 tray**：`MochiListSection`+`MochiListRow`（相册/图片/拍摄/文件），未复制官方 demo 私有 helper。
- **G5 语音**：不做、无入口（`RECORD_AUDIO` 权限残留待 WP-3 清理，OD-03）。
- **G8 文件预览**：文件消息显示文件名/大小（`MochiLucideIcon("file-text")`）；点击下载/系统打开待 WP-2 MSG-03 补齐。
- **液态玻璃默认开启**：根 `MochiTheme(controller, materials = mochiGlassMaterials())`；`AppSettings.liquidGlass` 默认 true，API 33+ AGSL，低版本自动回退；**软件 GPU/模拟器 SwiftShader 回退**（`ZakChatApp.isSoftwareGpu()` → `MochiGraphics.glslEnabled=false` + 实色材质，避免 HWUI SIGSEGV）；真机保持液态玻璃。外观页保留开关与说明；`MochiPrivacyScreen` 后台遮罩、`ProvideMochiOverscroll`/`ProvideMochiTextToolbar` 根级接线。
- **图片/朋友圈/虚拟联系人 0.1.7 细节**：朋友圈顶部全宽封面（Photo Picker → `graph.media.importImage` → `settings.setMomentsCover`，可更换/恢复默认，无封面主题渐变+图标）；聊天/朋友圈长按 `MochiContextMenu(preview=…)`（图片→灯箱、链接→`MochiWebPreviewCard`/`MochiBrowserSheet`）；`MochiGuideHost` 新手引导（首次启动高亮主页卡片，可回放）；虚拟联系人记忆来源标签（手动/代发/AI 生成）。

## 5. 虚拟联系人隐藏入口（实现细节，对照 `docs/spec.md` §10）

- **创建**：仅 `消息 → 右上角「联系人」→ 新的朋友/添加好友` 输入好友 ID `virtual`（`trim`、`equals("virtual", ignoreCase=true)`，`ContactsExtraScreens.kt:205-211`）进入 `VirtualContactCreateScreen`（「新建联系人」：头像 512px Photo Picker、昵称 1–32、简介 ≤120、4 位访问密码；口令 `Passcode` 本地 `salt::sha256` 存 `vc_local_<id>`，不上传服务端）。任意已登录用户可创建（**无 Elite 门槛**，0.1.2 起）。
- **创建后**：`POST /api/v1/virtual-contacts`（`display_name`/`persona`/`avatar_attachment_id?`/`bio?`/`tagline?`/`greeting?`/`policy?`）；自动生成 `is_virtual=true`、`owner_id`、`zak_id` 并建立创建者好友；进入资料页 `VirtualContactProfileScreen`，与普通好友同构展示（无 `虚拟联系人/AI` 标签、无控制面板按钮）。
- **控制面板**：在**资料页头像** 3 秒内连续轻点 5 次（`VirtualContactScreens.kt:298-332`）→ 全屏 `VirtualUnlockScreen` 输入 4 位口令 → `VirtualControlPanelScreen`（`MochiTabRow` 7 Tab：**策略 / 人格 / 代发 / 好友 / 记忆 / 日志 / 沙箱**）。普通联系人资料页头像单击仅进资料页；会话页顶栏 `ChatHeaderAvatar` 单击也进资料页（不触发五连击）。非创建者无入口，直调控制面（含 `/pov/*`、`/policies`、`/memories`、`/runs`、`/sandbox`、`/workspace`）一律 403 `not_virtual_owner`。
- **当前限制（WP-5/VC-02/03/06 待补）**：代发仅好友列表+纯文字（`ChatScreen.kt:467-491` 限制提示）；无群聊分区/无「以 XX 身份」横幅/无退出按钮；`ImpersonationScreen`/`Routes.virtualActAs` 未接线；面板缺按好友策略编辑/人格编辑/Run 详情/工作区浏览；创建页 footer 写「会话页…五连击」与实际资料页五连击不一致；`AiSettingsScreen.kt:283` 页脚仍写「…与虚拟联系人共用」（VC-01 待修）。
- **验证**：`qa/check_no_virtual_copy.sh --baseline`（0.1.7 基线唯一已知 `AiSettingsScreen.kt:283`；修复后须无参数 PASS）。

## 6. 验证与已知问题（0.1.7）

- **构建/单测**：`./gradlew :app:assembleDebug :app:lint :app:testReleaseUnitTest`（0.1.7 发布验证：单测 25 项通过；lint 0 errors / 60 warnings / 19 hints；Release APK versionCode 8/0.1.7 已签名；49 张发布截图，见发布报告/`~/orca-artifacts/zakchat-fix-017`）。
- **0.1.7 修复验证要点**：BYOK Base URL 归一化 + OpenCode Go 预设 + 错误语义（`server/README.md` 0.1.7 / `scripts/smoke_prod_017.py`）；头像稳定 URL/公开读/403 恢复/磁盘缓存；朋友圈全宽封面；记忆来源区分与回填（`vc_memory_sources_flow.rs`）；在线/离线重启恢复。
- **已知限制/待办（对应 gap 报告与 `docs/walkthrough/wp/`）**：
  - 消息：仅最近 50 条、无加载更多/日期跳转（MSG-02）；无搜索（MSG-01）；文件不可点/下载（MSG-03）；撤回后旧媒体 token 仍可读（服务端 CONV-07/MSG-09）；无收藏/草稿同步/结构化转发/多图 9 宫格/语音视频等（WP-2）。
  - 通知：无系统通知/推送（CONV-01/02）；通知 4 开关仅本地设置。
  - 关系链/群：无备注编辑/黑名单/分组星标/资料卡增强/添加候选（WP-3）；群禁言/群昵称/群头像/加群方式/系统消息 UI 缺口（WP-3/2）。
  - 朋友圈：仅好友/公开、一次全量、无乐观点赞/点赞列表/草稿持久化/动态卡片/互动通知（WP-4）。
  - 虚拟：VC-01 文案残留、VC-02/03 代发媒体/群聊、VC-04 AI 媒体客户端、VC-06 面板完善。
  - 设备/更新：无设备管理/改密/注销 UI（WP-3 SET）；软件内更新已具备（0.1.6）。
  - 无障碍/平板/字号/聊天背景/存储管理（WP-3 SET-05/07/08/11）；`AboutScreen` 有 `FreebuffZMark` Compose Canvas 品牌标识（待 owner 确认 G10 边界，见 `docs/walkthrough/doc-drift.md`）。
  - 构建/运行环境限制：模拟器 SwiftShader 无法验证液态玻璃视觉（默认开启+运行时回退，真机生效）。

## 7. 0.1.8 服务端能力与客户端待接入（不在 0.1.7 APK）

> 服务端分支 `EasonZhao/zakchat-rust-server` `455815a`（`verify/018-server` `ef747e5` 合并验证，尚未进 main）已提供；客户端接入由 WP-2/5 交付后更新本 README/`docs/mochi-components.md`。

- **AI 自由创作卡片**：`POST /api/v1/ai/suggestions` 响应新增 `cards:[{id,html,height?}]`（3–5 张自包含 HTML，服务端清洗/校验、`mode=refresh/replace`、限流 429）；客户端需渲染 HTML 卡片（沙箱 WebView 或后续实现）并保留旧 `items` 兼容；0.1.7 主页仍按 items/规则展示。
- **AI 媒体消息**：虚拟联系人 AI 回复可发送图片/文件（`workspace_send_file`/BYOK 结构化输出），消息结构与普通图片/文件一致；客户端按普通气泡渲染即可，需验收 J26/VC-04。
- **群聊代发**：`POST /virtual-contacts/{id}/impersonate` 支持群会话（创建者须在群内）与 text/image/file；客户端需面板群聊入口/POV 群会话/代发横幅/媒体发送（VC-02/03 UI）。
- **文案中性化**：服务端系统消息/错误文案不再含「虚拟联系人」；客户端提示由 WP-2/5 同步。
