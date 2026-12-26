# ZakChat Android 客户端（app/）

独立于 RainChat 的 IM Android 客户端。UI 组件 **100% 来自 [mochi-compose](https://github.com/feice11/mochi-compose)**（`mochi-compose` / `mochi-icons` / `mochi-markdown`），无 `material3`、无 `material-icons`、无任何其它 UI 库、无自写可复用组件。本地优先：SQLite + 应用私有媒体目录 + 内存草稿；远端仅保留指向未来 Rust 服务的 API 契约占位，服务端未启动时所有页面正常运行并显示空态，**不内置任何示例/演示数据**。

## 1. 构建

环境：JDK 17、Android SDK（compileSdk 36）、Gradle Wrapper 8.14.3、Kotlin 2.3.21、AGP 8.13.1。`app/local.properties`（不入库）指向本机 SDK：

```properties
sdk.dir=/opt/homebrew/share/android-commandlinetools
```

依赖坐标（`app/build.gradle.kts`）：

```kotlin
implementation("io.github.feice11:mochi-compose:0.7.1")
implementation("io.github.feice11:mochi-icons:0.7.1")
implementation("io.github.feice11:mochi-markdown:0.7.1")
```

### 为什么需要先发布 mochi 到 mavenLocal

任务指定 `io.github.feice11:mochi-compose:0.7.1`，并明确聊天页要用 mochi 的 `MochiMessageRow / MochiMessageBubble / MochiComposerBar`、朋友圈用 `MochiExpandableText` 等——这些组件是 **0.7.1 新增**（见上游 `CHANGELOG.md` 的 `## 0.7.1`）。但核对发现（2026-12-26）：

- Maven Central 上 `io.github.feice11:mochi-compose` 最新公开版本是 `0.7.0`，`0.7.1` 的 POM 返回 404；
- GitHub 上也没有 `v0.7.1` tag，`main` 分支源码（commit `b3dd732`，`VERSION_NAME=0.7.2-SNAPSHOT`）已包含 0.7.1 全部组件。

因此仓库不改 mochi 源码，而是在 `scripts/publish-mochi-local.sh` 中从上游固定 commit 构建，并以 `0.7.1` 坐标发布到 `~/.m2`（`app/settings.gradle.kts` 已把 `mavenLocal()` 放在仓库列表首位）。在干净机器上首次构建前执行一次：

```bash
cd app
./scripts/publish-mochi-local.sh
```

> 如果之后 Maven Central 正式有了 0.7.1，可删除该脚本步骤，移除 settings 里的 `mavenLocal()` 即可。

### 编译 APK

```bash
cd app
./gradlew assembleDebug          # 根工程即 app 模块（:app 是根项目）
# 产物：app/build/outputs/apk/debug/ZakChat-debug.apk
```

`gradle/wrapper/gradle-wrapper.properties` 使用腾讯镜像分发 Gradle 8.14.3（本机 JDK 17 truststore 访问 services.gradle.org 出现 PKIX 失败）；`settings.gradle.kts` 中仓库顺序为 `mavenLocal → google → 阿里云镜像 → GCS Maven Central 镜像 → mavenCentral`。

### 安装与截图（仅 emulator-5554）

```bash
adb -s emulator-5554 install -r app/build/outputs/apk/debug/ZakChat-debug.apk
adb -s emulator-5554 shell am start -n com.zakchat.android/.MainActivity
adb -s emulator-5554 exec-out screencap -p > /tmp/zakchat-shots/01-chats.png
```

## 2. 架构与数据层

```
app/src/main/java/com/zakchat/android/
├── ZakChatApplication.kt / MainActivity.kt / AppGraph.kt
├── data/
│   ├── model/Models.kt          领域模型（UserProfile / Conversation / Message / Contact /
│   │                            FriendRequest / Group / Moment / VirtualContact / VirtualMemory / VirtualLogEntry）
│   ├── codec/Codec.kt           org.json 编解码（无额外序列化依赖）
│   ├── local/ZakDatabase.kt     SQLiteOpenHelper + LocalStore（10 张 (id, payload) 表，空库启动）
│   ├── remote/ZakChatApi.kt     ZakChatApi 接口 + HttpZakChatApi（HttpURLConnection，baseUrl 可配，/api/v1）
│   ├── media/LocalMediaRepository.kt  系统 Picker 导入 / 相机临时文件 / 图片解码 LruCache / 缓存统计
│   └── repository/              Auth / Chat / Contact / Group / Moment / VirtualContact / Media / Settings
│                                接口 + Local* 本地实现（StateFlow + SQLite 写穿）
├── domain/VirtualContactEngine.kt  本地规则自动回复 + 代它说话（impersonation）
└── ui/
    ├── ZakChatApp.kt            MochiTheme（外观/种子色/液态玻璃开关）+ MochiPrivacyScreen + MochiNavHost + MochiTabScaffold
    ├── glue/UiGlue.kt           Routes / 本地图片解码接线（BitmapFactory→ImageBitmap）/ 时间与字节格式化
    └── screens/                 全部页面
```

- **本地缓存**：`zakchat.db`（`kv / conversations / messages / contacts / friend_requests / groups / moments / virtual_contacts / virtual_memories / virtual_logs`），初始为空；`LocalSettingsRepository` 用 `SharedPreferences` 保存外观、通知、服务端地址、种子色。
- **远端占位**：`ZakChatApi` 定义 `/api/v1/health`、`/me`、`/conversations`、`/conversations/{id}/messages`、`/contacts`、`/friend-requests`、`/groups`、`/moments`、`/virtual-contacts`、`/memories`、`/logs`（JSON camelCase），`baseUrl` 可在「我的 → 服务端」配置并「测试连接」；未启动服务端时下拉刷新会提示失败，不影响本地数据。
- **图片加载（G2）**：未引入 Coil 或其它第三方库；当前用 Android 平台 `ImageDecoder/BitmapFactory` + `LruCache` 解码本地文件并放入 mochi 组件的内容槽（`Image` 仅作图片承载，符合 docs G2 未决策前不引入其它 UI 库的要求）。引入网络图片时再按 owner 决策替换为 Coil。
- **虚拟联系人规则引擎**：`autoReply` 开启时按 `persona` 前缀 + `replyStyle`（简洁/平衡/详尽）生成确定性本地回复，记录 `AI 自动` 来源记忆与活动日志；群聊中仅在被 `@` 时回复。`impersonation` 开启后可在控制面板以虚拟联系人身份发消息，消息气泡上方显示「代它说话」标签，并写入 `impersonation` 来源记忆与日志。

## 3. 页面与逐屏映射

主导航：`MochiTabScaffold` 四个底部 Tab（`MochiTabItem` + `MochiBadge` 角标，宽屏自动切 NavigationRail）：**聊天 / 联系人 / 朋友圈 / 我的**。路由：`rememberMochiNavigator` + `MochiNavHost`（字符串路由；`mochi-nav-typed` 未使用，避免额外发布模块）。

| 路由 | 页面 | 使用的 mochi 组件（全部发布库） | 官方 demo 对照 |
| --- | --- | --- | --- |
| `main`(tab0) | 聊天列表 `ChatsTab` | `MochiLazyLargeTitleScaffold`、`MochiSearchBar`、`MochiListSection`+`rows`、`MochiListRow`（`MochiAvatarFor`、`MochiAvatarGroup`、`MochiBadge`、`MochiListStatusChip`）、`Modifier.mochiEditMenu`（置顶/静音/已读/删除）、`MochiSheet` 发起聊天、`MochiEmptyState`、下拉刷新 | `ListPage` / `ListEditPage` / `RefreshPage` / `SheetPage` |
| `chat/{id}` | 单聊 / 群聊 `ChatScreen` | `MochiToolbarScaffold`、`MochiTitleBar`、`MochiComposerBar`（`MochiComposerReplyBanner`、`attachmentsRow` `MochiChipGroup`+`MochiChip`+`MochiRemovableChip`、`attachmentTray` = `MochiListSection`+`MochiListRow`、`MochiComposerIconButton`）、`MochiMessageRow`/`MochiMessageBubble`/`MochiMessagePosition.of`、`withMochiItemAnimation`、`MochiContextMenu`（复制/引用/转发/撤回/删除）、`MochiCarousel` 多图 + `MochiLightbox`/`mochiLightboxSource`、`MochiShareSheet` 转发、`MochiSheet` 群成员/群公告（`MochiListTextFieldRow`、`MochiListButton`、`MochiExpandableText`）、`MochiMarqueeText` 群公告、`@` 提及候选 `MochiChipGroup`、系统消息 | `ComposerBarPage`（主对照）、`MessageBubbleDemo`、`ContextMenuPage`、`CarouselPage`、`ShareSheetPage`、`EditMenuPage` |
| `main`(tab1) | 联系人 `ContactsTab` | `MochiLazyLargeTitleScaffold`、`MochiSearchBar`、`mochiListSection`+`MochiListRow`/`MochiListButton`、`MochiIndexBar`（字母索引筛选）、`MochiAvatarGroup`、`MochiListStatusChip`、`MochiEmptyState`、`Modifier.mochiEditMenu`（发消息/删除） | `ListPage`、`IndexBarPage`、`AvatarPage`、`RefreshPage` |
| `contacts/requests` | 新的朋友 `FriendRequestsScreen` | `MochiLazyCompactTitleScaffold`、`MochiListSection`+`rows`、`MochiSheet`+`MochiListTextFieldRow`、`MochiLoadingButton`、`MochiListStatusChip("自动通过")`、`MochiEmptyState` | `TextInputPage`、`SheetPage`、`ListPage`、`LoadingButtonDemo` |
| `contact/{id}` | 好友资料 `ContactProfileScreen` | `MochiLazyCompactTitleScaffold`、`MochiAvatarFor`、`MochiListSection`、`MochiSheet` 编辑（`MochiListTextFieldRow`、头像从系统 Photo Picker 选）、`MochiDialog` 删除确认、`MochiButton` | `AvatarPage`、`SheetPage`、`DialogPage` |
| `groups/new` | 发起群聊 `GroupCreateScreen` | `MochiLazyCompactTitleScaffold`、`MochiListSection`、`MochiListRow(checked=…)`、`MochiLoadingButton`、`MochiEmptyState` | `ListEditPage`、`LoadingButtonDemo` |
| `virtual/new`, `virtual/{id}/edit` | 新建/编辑虚拟联系人 `VirtualContactEditScreen` | `MochiLazyCompactTitleScaffold`、`MochiListSection`、`MochiListTextFieldRow`、`MochiSwitch`、`MochiSegmentedControl`（回复风格）、`MochiLoadingButton`、`MochiAvatarFor`（系统 Photo Picker 头像） | `TextInputPage`、`SegmentedPage`、`SwitchPage`、`LoadingButtonDemo` |
| `virtual/{id}` | 虚拟联系人资料 + 控制面板 `VirtualContactProfileScreen` | `MochiLazyCompactTitleScaffold`、`MochiTabRow`（资料/策略/记忆/日志）、`MochiListSection`/`MochiListRow`/`MochiListStatusChip`、`MochiSwitch`、`MochiSegmentedControl`、`MochiTextField`（代它说话）、`MochiListInputRow`（添加记忆）、`Modifier.mochiEditMenu`（删除记忆）、`MochiLogView`（followTail）、`MochiChipGroup` 日志筛选、`MochiDialog`（删除/清空日志确认）、`MochiExpandableText` 人格；非创建者只显示普通资料页 | `LogViewPage`、`StatDemo`、`SwitchPage`、`SegmentedPage`、`SliderPage`、`ContextMenuPage`、`DialogPage` |
| `virtual/{id}/sandbox` | 沙箱 `VirtualSandboxScreen` | `MochiToolbarScaffold`、`MochiTitleBar`、`MochiComposerBar`（快捷测试词 chips）、`MochiMessageRow`/`MochiMessageBubble`、`MochiLogView`、`MochiListSection` 配置、`MochiEmptyState`、`MochiListStatusChip("自动回复 · 本地")` | `ComposerBarPage`、`LogViewPage`、`MessageBubbleDemo` |
| `main`(tab2) | 朋友圈 `MomentsTab` | `MochiLazyLargeTitleScaffold`、`MochiListCard`、`MochiAvatarFor`、`MochiExpandableText`、`MochiEditableGrid(editing=false)` 1–9 图 + `MochiLightbox`/`mochiLightboxSource`、`MochiChip`（赞/评论）、`MochiIconButton`、`MochiIconDropdown`（复制/删除/分享）、`Modifier.mochiEditMenu`（评论回复/删除）、`MochiTextField` 评论、`MochiShareSheet`、`MochiEmptyState` | `ExpandableTextDemo`、`EditableGridPage`、`CardStackPage`、`SpotlightPage`、`ShareSheetPage`、`ListPage` |
| `moments/compose` | 发布动态 `MomentComposeScreen` | `MochiLazyCompactTitleScaffold`、`MochiTextField`（多行+字数）、`MochiEditableGrid`（拖拽排序）、`MochiChipGroup`+`MochiRemovableChip`（移除）、`MochiSegmentedControl`（可见范围）、`MochiLoadingButton`、系统 Photo Picker / 系统相机 | `EditableGridPage`、`TextInputPage`、`SegmentedPage`、`LoadingButtonDemo` |
| `main`(tab3) | 我的 `MeTab` | `MochiLazyLargeTitleScaffold`、`MochiAvatarFor`、`Modifier.mochiPrivacy`（ID 遮罩）、`MochiStatRow`/`MochiStat`、`MochiCardStack`（本地媒体/服务端/版本三张数据卡）、`MochiBarChart`（近 7 天消息，有数据时才显示）、`MochiListSection` 设置与开发者入口 | `StatDemo`、`CardStackPage`、`ChartPage`、`PrivacyPage` |
| `profile/edit` | 编辑资料 `ProfileEditScreen` | `MochiLazyCompactTitleScaffold`、`MochiListSection`、`MochiListTextFieldRow`、`MochiAvatarFor` + 系统 Photo Picker | `TextInputPage`、`AvatarPage` |
| `settings/appearance` | 外观 `AppearanceScreen` | `MochiSelectFrame` + `MochiMiniature` + `MochiPrerendered` + `MochiSelectionCheck`（浅色/深色/跟随系统三张实时预览卡）、`MochiListSection`、`MochiColorWell`（打开 `MochiColorPickerSheet` 选种子色） | `ColorPickerPage`、主题预览示例、`SelectFrame` 示例 |
| `settings/notifications` | 通知 `NotificationsScreen` | `MochiListSection`、`MochiSwitch` | `SwitchPage` |
| `settings/storage` | 缓存与存储 `StorageScreen` | `MochiListSection`、`MochiListRow`、`MochiListButton`（清理临时缓存，不删聊天媒体） | `ListPage`、`RefreshPage` |
| `settings/server` | 服务端 `ServerConfigScreen` | `MochiTextField`、`MochiButton`、`MochiLoadingButton`（测试连接）、`MochiListSection` | `TextInputPage`、`LoadingButtonDemo` |
| `settings/about` | 关于 `AboutScreen` | `MochiAvatar`、`MochiListStatusChip`、`MochiListSection`、`MochiMarkdown`（mochi-markdown 模块，无自写解析/WebView） | `MarkdownPage` |
| `showcase` | 组件展示 `ShowcaseScreen` | 按钮/图标按钮/按钮组/LabeledIconButton、Chip/RemovableChip、Segmented、Switch、Slider/StepSlider、Stepper、TextField/SuggestionField、Toast（show/showUndo）、Dialog、Sheet、ShareSheet、Tooltip、Dropdown、EditMenu、SwipeRow、ListRow/ListButton、Badge/BadgedBox/Avatar/AvatarGroup/Stat/StatRow、CardStack、EditableGrid、Carousel、Lightbox、WheelPicker、ColorWell、Calendar、ExpandableText、LogView、Markdown、Privacy、BarChart、EmptyState/ActivityIndicator/ProgressBar/LoadingButton | 各组件对应官方 demo 页 |

## 4. 约束与缺口说明（对照 docs/mochi-components.md §6）

- **只用 mochi**：源码无 `androidx.compose.material3` / `androidx.compose.material.icons` / 其它 UI 库 import；图标全部 `MochiLucideIcon`；形状全部 `MochiRoundedRectangle`；文字样式/颜色/间距全部 `MochiTheme.textStyles` / `MochiTheme.colorScheme` / `MochiDefaults`。`Box/Row/Column/LazyColumn/Image/Spacer` 仅作 mochi slot 内排布与图片承载（G10 允许边界）。
- **G1 App 内图片编辑：未实现（按 P0 决策 A）**。mochi 没有画布/裁剪/滤镜/涂鸦组件；按协调通知「owner 回复前不要自写图片编辑器」，P1 只做系统 Photo Picker / 系统相机选图并直接作为聊天附件或朋友圈草稿，不出现编辑入口。原任务中的「图片编辑页」待 owner 决策后再补（若选 B/C）。
- **G2 图片加载：未引入 Coil**（等 owner 决策）。当前为本地文件场景：平台 `ImageDecoder/BitmapFactory` + `LruCache` 解码到 mochi 内容槽；无网络图片下载。若 owner 批准 Coil，只需替换 `ui/glue/UiGlue.kt` 的 `rememberMediaBitmap` / `MediaImage` 实现，页面无需改动。
- **G3 附件 tray**：使用发布组件 `MochiListSection` + `MochiListRow`（相册/图片/拍摄/文件），未复制官方 demo 的私有 `ComposerAttachmentGrid`。
- **G5 语音消息**：按 G5「不做，不出现入口」处理——`MochiComposerBar` 未放语音按钮，气泡仍保留 Voice 类型渲染（兼容未来历史数据）。
- **G8 文件预览**：文件消息显示文件名/大小（`MochiLucideIcon("file-text")`）；不自建预览器。
- **主题材质**：根 `MochiTheme(controller, materials = …)` 默认使用实色材质（与官方 demo 默认 `glass=false` 一致，保留 G2 连续圆角、弹簧转场、列表项动画、`MochiToast`/`MochiDialog`/`MochiSheet` 动效与 `MochiTabs` morph）；在「我的 → 外观 → 材质 → 液态玻璃」开启后切换为 `mochiGlassMaterials()`（API 33+ AGSL 液态玻璃，低版本自动回退）。模拟器 SwiftShader 渲染 AGSL 会在 HWUI RenderThread 触发 SIGSEGV，因此 `ZakChatApp` 检测到模拟器时强制实色回退；真机硬件 GPU 可开启。`MochiPrivacyScreen` 保护后台切换，`ProvideMochiOverscroll` + `ProvideMochiTextToolbar` 根级接线；顶栏 `MochiTitleBar` 带 backdrop 采样。
- **未使用 `mochi-nav-typed`**：路由为 `MochiNavHost` 字符串路由（mochi-compose 自带），未引入 `kotlinx-serialization`；如需要可后续切换为 typed routes。
- **深色/浅色/跟随系统**：外观页三张 `MochiSelectFrame` 实时 `MochiMiniature` 预览；真实切换由根 `ThemeController.colorSchemeMode`（Monet 模式）+ 种子色生效；已实机验证切到「深色」后全应用即时切换并带颜色动画。
- **验证记录（emulator-5554，API 35）**：安装 `ZakChat-debug.apk` 后实测通过：四 Tab 切换与滚动收起/展开、新建虚拟联系人（表单校验/开关/回复风格）、资料页四个 Tab（策略/记忆/日志）、自动回复（本地规则 + AI 记忆 + 活动日志）、群聊创建 + 系统消息 + `@` 提及候选 + 群内自动回复、长按消息 `MochiContextMenu`（复制/引用/转发/撤回/删除）、附件 tray、朋友圈发布 + 点赞 + 评论、外观页三预览卡 + 深色切换 + 液态玻璃开关、`MochiCardStack` 数据卡、`MochiBarChart` 近 7 天统计、组件展示页（按钮/Chip/Segmented/Switch/Stepper/输入/反馈等）。截图存于 `~/orca-artifacts/zakchat-p1/`（工作区外）。
- **已知限制**：`MochiIndexBar` 在联系人页为「按字母筛选」（而非滚动定位）；`MochiComposerBar` 发送按钮在键盘弹起时随 IME 位置上移；系统相册/文件选择器导入并在 `MochiComposerBar` 生成附件 chip 已实测，但模拟器相册为空，多图 `MochiCarousel` + `MochiLightbox` 的真实图片消息与朋友圈多图网格未在模拟器走完（逻辑与聊天附件共用 `MediaRepository`，带图片时由 `MochiEditableGrid`/`MochiLightbox` 承载）。
- `./gradlew lintDebug`：**0 errors / 15 warnings**（仅依赖版本、GradleDependency、5 条 `MochiDefaultClickable` 提示等；`MochiDotJoinedText` 等 mochi lint 已清零）；无 `androidx.compose.material3` / `material.icons` / 其它 UI 库引用。
