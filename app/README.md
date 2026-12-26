# ZakChat Android 客户端（app/）

独立于 RainChat 的 IM Android 客户端。UI 组件 **100% 来自 [mochi-compose](https://github.com/feice11/mochi-compose)**（`mochi-compose` / `mochi-icons` / `mochi-markdown`），无 `material3`、无 `material-icons`、无任何其它 UI 库；自写视觉部分仅限 owner 特批的 **G1 图片编辑 Canvas**（见 §4 豁免范围）。G2 已按 owner 决策引入 **Coil 2.7.0 仅作非 UI 图片加载基础设施**（下载/解码/缓存为 Bitmap，展示仍走 mochi 内容槽 / `MochiProgressiveImage` / `MochiLightbox`）。本地优先：SQLite + 应用私有媒体目录 + 内存草稿；远端保留指向未来 Rust 服务（REST + PostgreSQL 真相源，方案 A）的 `/api/v1` 契约占位，服务端未启动时所有页面正常运行并显示空态，**不内置任何示例/演示数据**。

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
// G2 决策：Coil 仅作非 UI 图片加载基础设施（下载/解码/缓存为 Bitmap）
implementation("io.coil-kt:coil:2.7.0")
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
- **图片加载（G2，owner 已批准）**：`io.coil-kt:coil:2.7.0` 仅作非 UI 基础设施：`AppGraph.imageLoader` 负责下载/解码/内存与磁盘缓存；`ui/glue/UiGlue.kt` 的 `loadMediaBitmap`/`rememberMediaBitmap` 把结果转为 `ImageBitmap`，由 mochi 的 `MochiProgressiveImage`（`MediaImage`）、`MochiAvatar` 等内容槽渲染；`MochiLightbox`/`MochiEditableGrid`/`MochiCarousel` 只接收加载后的 `ImageBitmap`。图片编辑页的来源图同样经 Coil 解码（`allowHardware(false)`）。
- **虚拟联系人规则引擎**：`autoReply` 开启时按 `persona` 前缀 + `replyStyle`（简洁/平衡/详尽）生成确定性本地回复，记录 `AI 自动` 来源记忆与活动日志；群聊中仅在被 `@` 时回复。`impersonation` 开启后可在控制面板以虚拟联系人身份发消息，消息气泡上方显示「代它说话」标签，并写入 `impersonation` 来源记忆与日志。

## 3. 页面与逐屏映射

主导航：`MochiTabScaffold` 四个底部 Tab（`MochiTabItem` + `MochiBadge` 角标，宽屏自动切 NavigationRail）：**主页 / 消息 / 朋友圈 / 我的**。
- **主页**：RainChat 风格 AI 建议卡片页，固定 5 张卡片（智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制），全部由本机真实状态派生，无演示数据，每张卡片都有 `MochiEmptyState` 空态；图标/配图全部 `MochiLucideIcon` / `MochiListIconTile`，不使用文字头像。
- **消息**：聊天与联系人合并页，标题栏下方为 `MochiSegmentedControl`（聊天 / 联系人）切换；两个页签各自保留搜索词与滚动位置，联系人页签保留字母索引 `MochiIndexBar`。
路由：`rememberMochiNavigator` + `MochiNavHost`（字符串路由；`mochi-nav-typed` 未使用，避免额外发布模块）。

| 路由 | 页面 | 使用的 mochi 组件（全部发布库） | 官方 demo 对照 |
| --- | --- | --- | --- |
| `main`(tab0) | 主页 AI 建议卡片 `HomeTab` | `MochiLazyLargeTitleScaffold`、`MochiListSection` 5 张固定卡片（`MochiEmptyState` 空态、`MochiListRow`、`MochiListStatusChip`、`MochiBadge`、`MochiStatRow`/`MochiStat`、`MochiBarChart`、`MochiSwitch`、`MochiButton`、`MochiLucideIcon` 图标配图），右上角 `MochiBarIconButton` 进通知设置，下拉刷新 | `StatDemo` / `ChartPage` / `ListPage` / `RefreshPage` / `EmptyState` |
| `main`(tab1) | 消息合并页 `MessagesTab`（聊天 / 联系人分页） | `MochiLazyCompactTitleScaffold` + 标题栏下方 `MochiSegmentedControl(["聊天","联系人"])`、`MochiSearchBar`、`MochiListSection`+`rows`、`MochiListRow`（`MochiAvatarFor`、`MochiAvatarGroup`、`MochiBadge`、`MochiListStatusChip`）、`Modifier.mochiEditMenu`（置顶/静音/已读/删除；发消息/删除好友）、`MochiSheet` 发起聊天、`MochiIndexBar`、`MochiEmptyState`、下拉刷新 | `ListPage` / `TabBarPage` / `IndexBarPage` / `ListEditPage` / `RefreshPage` / `SheetPage` |
| `main`(tab1 聊天页签) | 聊天列表 / 联系人 | 内容函数 `chatListItems` / `contactsListItems`（`ChatsTab.kt` / `ContactsTab.kt`），两个页签独立 `LazyListState`；联系人含好友申请、虚拟联系人、群聊、好友字母分组 | `ListPage` / `IndexBarPage` / `AvatarPage` |
| `chat/{id}` | 单聊 / 群聊 `ChatScreen` | `MochiToolbarScaffold`、`MochiTitleBar`、`MochiComposerBar`（`MochiComposerReplyBanner`、`attachmentsRow` `MochiChipGroup`+`MochiChip`+`MochiRemovableChip`、`attachmentTray` = `MochiListSection`+`MochiListRow`、`MochiComposerIconButton`）、`MochiMessageRow`/`MochiMessageBubble`/`MochiMessagePosition.of`、`withMochiItemAnimation`、`MochiContextMenu`（复制/引用/转发/撤回/删除）、`MochiCarousel` 多图 + `MochiLightbox`/`mochiLightboxSource`、`MochiShareSheet` 转发、`MochiSheet` 群成员/群公告（`MochiListTextFieldRow`、`MochiListButton`、`MochiExpandableText`）、`MochiMarqueeText` 群公告、`@` 提及候选 `MochiChipGroup`、系统消息；选图/拍摄后进入图片编辑页 | `ComposerBarPage`（主对照）、`MessageBubbleDemo`、`ContextMenuPage`、`CarouselPage`、`ShareSheetPage`、`EditMenuPage` |
| `editor` | 图片编辑 `ImageEditorScreen`（**G1 方案 C**） | **mochi 外壳**：`MochiTitleBar`、`MochiSegmentedControl`（裁剪/滤镜/调整/涂鸦/马赛克）、`MochiChipGroup`（裁剪比例、滤镜预设）、`MochiSlider`（亮度/对比度/饱和度/画笔粗细/马赛克颗粒）、`MochiIntensitySlider`（滤镜强度）、`MochiColorWell`→`MochiColorPickerSheet`（涂鸦颜色）、`MochiButtonGroup`+`MochiIconButton`（旋转/翻转/撤销/重做）、`MochiBottomToolbar`、`MochiButton`/`MochiLoadingButton`、`MochiSheet`（编辑说明/保存位置）、`MochiDialog`（重置确认）、`MochiEmptyState`、`MochiActivityIndicator`；**唯一自写视觉部分**：中间 Compose `Canvas` 编辑画布（裁剪框手势、3×3 网格、90° 旋转/翻转、滤镜矩阵、亮度/对比度/饱和度、涂鸦、马赛克、像素级导出渲染） | 外壳对照 `ToolbarPage` / `SheetPage` / `SliderPage` / `ChipPage` / `SegmentedPage` / `ColorPickerPage` / `DialogPage`；画布为 owner 特批豁免 |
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

- **只用 mochi（唯一豁免见 G1）**：源码无 `androidx.compose.material3` / `androidx.compose.material.icons` / 其它 UI 库 import；图标全部 `MochiLucideIcon`；形状全部 `MochiRoundedRectangle`；文字样式/颜色/间距全部 `MochiTheme.textStyles` / `MochiTheme.colorScheme` / `MochiDefaults`。`Box/Row/Column/LazyColumn/Image/Spacer` 仅作 mochi slot 内排布与图片承载（G10 允许边界）。
- **G1 App 内图片编辑：已实现（owner 决策方案 C）**。**豁免范围（仅此一处）**：`ui/screens/ImageEditorScreen.kt` 中间的 Compose `Canvas` 编辑画布与其位图像素处理/导出函数（`drawEditorStroke`、`processBase`、`orientBitmap`、`renderFinalBitmap`、`sampleMosaic`、`buildColorMatrix`、裁剪框手势 `computeCropDrag`）；**画布之外的页面外壳、控件、面板、弹层、提示、图标、底栏 100% 使用 mochi 发布组件**（`MochiTitleBar` / `MochiSegmentedControl` / `MochiChipGroup` / `MochiSlider` / `MochiIntensitySlider` / `MochiColorWell`→`MochiColorPickerSheet` / `MochiBottomToolbar` / `MochiButtonGroup` / `MochiIconButton` / `MochiLoadingButton` / `MochiSheet` / `MochiDialog` / `MochiEmptyState` / `MochiActivityIndicator`）。能力：裁剪比例（自由/1:1/4:3/3:4/16:9/9:16）+ 拖动四角/移动裁剪框、90° 左右旋转与水平翻转、6 种滤镜（原图/黑白/暖阳/冷调/复古/鲜明）+ `MochiIntensitySlider` 强度、亮度/对比度/饱和度 `MochiSlider`（亮度以 0 为 origin）、涂鸦（`MochiColorWell` 取色 + 粗细）、马赛克（颗粒大小）、撤销/重做（50 步）、重置确认、多张队列（保存并下一张）、导出 JPEG/PNG 到应用媒体目录并追加到聊天附件或朋友圈草稿；全程离线本机完成。入口：聊天 `MochiComposerBar` 相册/图片/拍摄与朋友圈发布页选图/拍摄后 `graph.editor.start(...)` → `editor` 路由。
- **G2 图片加载：已采用 owner 决策引入 Coil**（`io.coil-kt:coil:2.7.0`，仅非 UI 基础设施）：`AppGraph.imageLoader` + `ui/glue/UiGlue.kt` 的 `loadMediaBitmap`/`rememberMediaBitmap` 负责下载/解码/内存与磁盘缓存；`MediaImage` 用 mochi `MochiProgressiveImage` 承载，头像经 `MochiAvatar` 内容槽，图片编辑器经 Coil 解码来源图；`MochiLightbox`/`MochiEditableGrid`/`MochiCarousel` 仅接收 `ImageBitmap`。
- **G3 附件 tray**：使用发布组件 `MochiListSection` + `MochiListRow`（相册/图片/拍摄/文件），未复制官方 demo 的私有 `ComposerAttachmentGrid`。
- **G5 语音消息**：按 G5「不做，不出现入口」处理——`MochiComposerBar` 未放语音按钮，气泡仍保留 Voice 类型渲染（兼容未来历史数据）。
- **G8 文件预览**：文件消息显示文件名/大小（`MochiLucideIcon("file-text")`）；不自建预览器。
- **主题材质（液态玻璃默认开启）**：根 `MochiTheme(controller, materials = …)`；`AppSettings.liquidGlass` **默认 `true`**，按官方 demo 用法启用 `mochiGlassMaterials()`（`MochiGlassDefaults.Regular` + `MochiScrollEdge.Default`，API 33+ AGSL 液态玻璃，低版本自动回退）。**运行时自动回退**：`ZakChatApp.isSoftwareGpu()` 仅在检测到模拟器 / 软件 GPU（SwiftShader 上 AGSL 在 HWUI RenderThread 触发 SIGSEGV，已实测复现）时把材质降级为 `MochiMaterials(scrollEdge = null)` 实色；真机硬件 GPU 保持液态玻璃。外观页保留开关（默认开启，可手动关闭）与说明。`MochiPrivacyScreen` 保护后台切换，`ProvideMochiOverscroll` + `ProvideMochiTextToolbar` 根级接线；顶栏 `MochiTitleBar` 带 backdrop 采样。验证方式：设置项默认值/开关 UI 截图 + `isSoftwareGpu()` 逻辑审查 + 模拟器无崩溃运行；真机液态玻璃视觉效果需在硬件 GPU 真机上按同一开关验证（本环境禁止控制真机）。
- **实时方案 A（REST + PostgreSQL 真相源）**：客户端 `ZakChatApi`（`HttpZakChatApi`，baseUrl 可配）保持 `/api/v1` REST 契约占位与本地 SQLite 缓存优先；实时通道（MobileIMSDK 仅唤醒 + REST 拉取）与真实服务端联调属于 P2，本次未接真实服务端。
- **未使用 `mochi-nav-typed`**：路由为 `MochiNavHost` 字符串路由（mochi-compose 自带），未引入 `kotlinx-serialization`；如需要可后续切换为 typed routes。
- **深色/浅色/跟随系统**：外观页三张 `MochiSelectFrame` 实时 `MochiMiniature` 预览；真实切换由根 `ThemeController.colorSchemeMode`（Monet 模式）+ 种子色生效；已实机验证切到「深色」后全应用即时切换并带颜色动画。
- **验证记录（emulator-5554，API 35，2026-12-26 复测）**：`pm clear` 全新数据启动后：`HomeTab` 五张卡片空态全部显示（智能日程/待处理消息/今日总结/智能建议/智能控制，均图标插画 + `MochiEmptyState`，无文字头像/无演示数据）；底部 Tab 为 主页/消息/朋友圈/我的；消息页标题栏下方 `MochiSegmentedControl` 在 聊天/联系人 间切换正常；系统 Photo Picker 选图 → `ImageEditorScreen` 加载测试图（Coil）→ 1:1 裁剪 → 黑白滤镜 → 亮度滑块 +51 → 涂鸦红色笔迹 → 马赛克笔迹 → 撤销/重做 → 保存，返回朋友圈发布页出现裁剪后的编辑图（带涂鸦与马赛克）；发布后朋友圈 feed 显示该图，点击进入 `MochiLightbox` 正常；有真实动态后主页「智能日程/今日总结/智能建议」展示对应真实数据；外观页「液态玻璃」开关默认开启（模拟器自动回退实色）且无崩溃。截图存于 `~/orca-artifacts/zakchat-p1b/`（工作区外）。
- **已知限制**：`MochiIndexBar` 在联系人页为「按字母筛选」（而非滚动定位）；图片编辑裁剪框支持四角拖动与框内移动（无独立边中点手柄）；马赛克从处理后的底图采样、涂鸦/马赛克在裁剪改变后按输出归一化坐标缩放；朋友圈页作为 Tab 页时 `MochiLightbox` 层级在底部 TabBar 之下（TabBar 仍可见）；模拟器 SwiftShader 无法验证液态玻璃视觉效果（默认开启 + 运行时回退，真机生效）；`MochiComposerBar` 发送按钮在键盘弹起时随 IME 位置上移。
- `./gradlew assembleDebug lintDebug`：**BUILD SUCCESSFUL；lint 0 errors / 22 warnings / 9 hints**（依赖版本、GradleDependency、`MochiDefaultClickable` ×5、`UseKtx` 等 warning，无 error；`MochiDotJoinedText` 已清零）；无 `androidx.compose.material3` / `material.icons` / 其它 UI 库引用。

## 5. 第三轮修复（r3）与验证补充（覆盖上文相关描述）

- **虚拟联系人隐藏入口与普通联系人完全一致**：`VirtualContactCreateScreen` 仅能通过「消息 → 联系人 → 新的朋友 → 添加好友」输入好友 ID `virtual`（trim、大小写不敏感）进入「新建联系人」向导（昵称/头像/简介/4 位访问密码，`Passcode` 仅存 `salt::sha256`）。创建后在联系人列表、群聊成员、会话页、资料页与普通好友**使用同一套组件与文案**（无「虚拟联系人 / AI / 机器人 / 自动回复」等文字、徽标、分区或入口）。会话页顶部头像与普通联系人一致；普通联系人单击进资料页，虚拟联系人额外支持 **3 秒窗口内五连击头像** → 全屏口令验证 `VirtualUnlockScreen`（非弹窗）→ `VirtualControlPanelScreen`（策略 / 代发 / 记忆 / 日志 / 沙箱；沙箱入口进入 `VirtualSandboxScreen`）。
- **主页（RainChat 风格三层景深）**：`HomeTab` 改为非滚动卡片列表——一张前景大卡 + 四枚悬浮胶囊（`MochiButton` 胶囊 + 连续圆角 + 按压高光/缩放；前景 `MochiListCard` + `MochiButtonGroup` 融球按钮；`MochiBlurCrossfade` 焦点切换）。固定五卡：智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制；全部由本机真实数据派生、每卡均有 `MochiEmptyState`/紧凑空态，无演示数据；点胶囊即与前景互换。
- **消息页切换**：去掉标题栏下方宽 segmented；标题栏右上角改为紧凑 `MochiSegmentedControl` 小胶囊（聊天 / 联系人），右下角 `MochiFloatingActionButton` 发起聊天/添加好友；联系人页签合并普通联系人与虚拟联系人（同构 `ContactBookEntry`、同字母分组、同 `MochiEditMenu`）。
- **聊天页**：顶部头像（`ChatHeaderAvatar`，`MochiAvatarFor` + `mochiBounce`）；动态/资料/分享渠道文案对普通与虚拟联系人一致；对方文本消息用 `MochiBlurRevealText` 逐字渐显；长按消息/图片 `MochiContextMenu(preview=…)` 显示预览（图片预览→灯箱、链接→`MochiWebPreviewCard`、文本→预览卡），URL 菜单项「在浏览器中打开」；转发仍用官方分享面板 `MochiShareSheet`。
- **朋友圈**：顶部占位矩形改为可设置封面背景图——系统 Photo Picker 选图经 `graph.media.importImage` 导入并 `settings.setMomentsCover(path)`（SharedPreferences `moments_cover`）持久化；支持「更换封面」与「恢复默认」；无封面时显示主题渐变 + 图标的干净默认。单图/九宫格长按 `MochiContextMenu(preview=…)` 预览大图。
- **内置浏览器**：根级 `MochiBrowserState` + `ProvideMochiBrowserUriHandler` + `MochiBrowserSheet`（含 `mochiSheetBackdrop`）；「我的 → 内置浏览器」输入网址在面板内打开（实测 example.com 正常渲染）；URL 消息可长按菜单打开。
- **分步引导**：`MochiGuideHost` + `MochiGuideStep` + `Modifier.mochiGuideAnchor`（首次启动 `settings.guideSeen=false` 时依次高亮前景卡与胶囊；完成后写 `guide_seen=true`），「我的 → 新手引导」可回放。
- **官方 demo 复用核对**：mochi 仓库 `mochi-compose` / `example` / `docs` 中**没有**图片编辑面板（无 crop/filter/editor 页面或组件），G1 编辑器继续保留「mochi 外壳 + Compose Canvas」豁免；分享面板为官方 `MochiShareSheet`，聊天转发与朋友圈分享均复用。
- **闪退排查与修复**：模拟器（SwiftShader）历史 tombstone 指向 `libhwui RenderThread` `RenderNode::prepareTreeImpl` SIGSEGV（AGSL 着色器）；`ZakChatApp` 在软件 GPU 上改为**首次组合前同步**设置 `MochiGraphics.glslEnabled=false` 与 `MochiGraphics.level=Mid`（不再放 `LaunchedEffect`），并回退实色材质；实测从列表/主页/资料页/新建联系人进入虚拟联系人聊天、发送消息、长按菜单、五连击/口令/控制面板/沙箱、切换页签均无 FATAL / SIGSEGV。
- **实测记录（emulator-5554，API 35）**：截图见 `~/orca-artifacts/zakchat-r3/`（`01-guide-step1`、`02-guide-step2`、`03-home`、`04-home-focus-advice`、`05-messages-chat`、`06-messages-contacts`、`07-add-friend-sheet`、`08-create-contact`、`09-virtual-profile`、`10-virtual-chat`、`11-virtual-chat-reply`、`12-unlock-screen`、`13-unlock-error`、`14-panel-policy`、`15-panel-impersonation`、`16-panel-memory`、`17-panel-log`、`18-panel-sandbox`、`21-moments-default-cover`、`22-cover-photo-picker`、`23-moments-cover-set`、`24-moments-cover-restored`、`25-moment-image-longpress`、`26-chat-longpress-preview`、`27-browser-input-sheet`、`28-browser-sheet`、`29-appearance`、`30-contact-profile`、`31-contact-chat`、`32-share-sheet`）。`./gradlew assembleDebug lintDebug`：**BUILD SUCCESSFUL，lint 0 errors / 24 warnings / 12 hints**；无 `material3` / `material.icons` / `RoundedCornerShape` 引用。

## 6. 第四轮（P3）真实服务端接入

客户端已从本地占位改为真实接入 Rust 服务端（`docs/openapi.yaml`，含 main 合入的邮箱认证契约）：

- **真实 API 客户端**（`data/remote/`）：`SessionStore`（access/refresh token + 设备 id + 当前用户 + IM 凭证，SharedPreferences `zakchat_session`）、`HttpZakChatApi`（`HttpURLConnection` + `org.json`，`/api/v1` snake_case，401 单飞 refresh 重试，`ErrorEnvelope → ApiException` 按 code 映射中文文案，特判 403 `not_virtual_owner`、`email_taken`/`email_domain_not_allowed` 等）、`ApiCodec`、`MediaUploader`、`RealtimeClient`。覆盖认证（邮箱注册/登录/refresh/logout/me、`POST /auth/im-token`）、好友与申请（接受/拒绝）、会话/消息（`client_msg_id` 幂等、分页、撤回、已读）、群、朋友圈（发布/流/点赞/评论/媒体）、媒体预签名上传、虚拟联系人全部接口（创建/编辑/策略含按好友覆盖/代发/记忆/蒸馏/运行日志/沙箱 start/stop/restart/exec/logs）与 `sync/bootstrap` + `sync/events` 游标。
- **本地缓存与同步**（`data/sync/SyncManager.kt` + `data/repository/LocalRepositories.kt`）：SQLite 仍为唯一本地缓存（`(id, payload JSON)`，camelCase，epoch ms）；拉取后 upsert 并与服务端对齐；离线待发队列（乐观消息 `Sending` → `Failed(retryable)` → 重试/自动 outbox，`client_msg_id` 幂等替换为服务端消息，附件已上传的复用 `remoteId`）；登出清空 SQLite 全部业务表与 `files/media`、停止同步/WS，仅保留外观/服务端地址等设置；离线重启时从缓存进入应用并显示离线状态，恢复网络后自动重连并补齐事件。
- **实时**：默认使用 WS 开发通道 `ws://<baseUrl>/api/v1/realtime/ws?token=<access>`（JDK Socket 实现 RFC6455，断线指数退避重连）；信封仅作唤醒，统一调用 `GET /sync/events?cursor=` 增量拉取并推进游标，`cursor_expired` 自动重新 bootstrap；每 6 秒轮询兜底。保留 `MobileImSdkBridge` / `MobileImSdkRealtimeAdapter` 适配接口（登录时调用 `/auth/im-token` 更新设备级 IM 凭证，sidecar 收到信封可经 `onSidecarEnvelope` 复用同一唤醒链路）。
- **图片压缩与上传**：`MediaUploader` 将图片解码压缩为最长边 ≤1600px、JPEG 质量 85 后申请预签名 PUT 直传 MinIO/S3，再调用 `complete`；头像 512px；朋友圈/聊天/头像分别使用 `moment_image`/`chat_image`/`avatar` 用途；本地保留原图路径用于离线展示。
- **UI 接线（仍 100% mochi 组件，无 material3 等 UI 库）**：
  - 新增 `AuthScreen`：登录（邮箱/用户名/Rain ID）与邮箱注册，错误用 `MochiDialog` 展示；服务端地址可在登录页与「我的 → 服务端」配置/测试 `/healthz`。
  - 根 `ZakChatApp` 按 `AuthState` 门控（恢复会话 / 登录注册 / 主界面），登出后按 userId key 重置导航栈。
  - `MeTab` 显示 Rain ID/email/`profile_completed`、同步与实时状态，并提供退出登录（`MochiDialog` 确认）；`ProfileEditScreen` 真实 `PATCH /me`（头像上传为 avatar 附件）。
  - 聊天页：移除本地规则引擎假回复；失败/发送中/重试状态与「重新发送」菜单；进入会话拉取最新消息；虚拟联系人未回复时显示明确状态条（`自动回复已关闭（策略 auto_reply=false）` 或 `服务端未返回回复：AI 运行时未配置或暂不可用（按服务端策略跳过）`）；群聊成员/公告真实接口。
  - 好友申请页：真实申请列表、接受/拒绝、错误 `MochiDialog`；输入 `virtual` 仍进入隐藏新建联系人向导（`POST /virtual-contacts`，本地加盐口令存 `vc_local_<id>`）。
  - 虚拟联系人控制面板：真实策略开关（`PUT policies/default`）与按好友覆盖展示、记忆列表/新增/删除、代发（`/impersonate`）、人格蒸馏（`POST distillations` 轮询 + `apply`）、日志（合并服务端 runs/events/sandbox logs + 本地审计）、沙箱状态；沙箱页为服务端沙箱控制台（启动/停止/重启/exec/日志，`sandbox_unavailable` 等错误用 `MochiDialog` 明确提示）。
  - 朋友圈：真实发布/流/点赞/评论/删除，发布页移除服务端不支持的 location 字段，改为图片压缩上传说明。
- **本地联调启动**（详见 `server/README.md`、`infra/README.md`）：PostgreSQL 16+pgvector、Redis、MinIO（bucket `zakchat-media`）、`zakchat-server`（`--migrate` 后启动）。模拟器访问宿主机 `POSTGRES_PORT/REDIS_PORT/S3` 需：
  - 服务端 `S3_ENDPOINT=http://10.0.2.2:19000`（预签名 URL 需在模拟器内可达；MinIO 绑定 127.0.0.1:19000 经 10.0.2.2 映射可达）；
  - `REGISTER_GRANTS_ELITE=true` 以便创建虚拟联系人；
  - 可选 `SANDBOX_RUNNER=docker SANDBOX_IMAGE=zakchat/sandbox-pi:dev SANDBOX_NETWORK=zakchat_sandbox`（真实沙箱；镜像未安装 agent CLI 时回复任务会以 `llm_error` 失败并要求重试，UI 显示明确未回复状态）。
- **验证状态**：`./gradlew assembleDebug lintDebug` → **BUILD SUCCESSFUL，lint 0 errors / 39 warnings / 12 hints**；无 `material3`/`material.icons` 引用。服务端 API 契约测试（邮箱注册白名单/重复/登录、`profile_completed` + avatar 附件、好友申请/接受、虚拟联系人策略/按好友覆盖/代发/记忆/蒸馏/运行/沙箱 stub 503 与真实 Docker start/exec/logs/stop、群/朋友圈/媒体上传、sync bootstrap/events、WS 101 + connected 帧、IM token）全部通过。**emulator-5554 端到端实测与截图待 owner 允许后执行**（清单见 `~/orca-artifacts/zakchat-p3/VERIFY_CHECKLIST.md`）。

### 邮箱验证码与找回密码（服务端 main 合入后对齐）

- 客户端 `ZakChatApi`/`HttpZakChatApi` 新增 `requestEmailCode(email, purpose)`（`POST /api/v1/auth/email-code`，purpose `register`/`reset_password` → `202 {sent, expires_in=600, resend_after=60}`）、`register(..., code)`、`forgotPassword(email)`（`POST /api/v1/auth/password/forgot` → 202 防枚举）、`resetPassword(email, code, newPassword)`（`POST /api/v1/auth/password/reset` → 204，吊销全部 refresh token）。
- `ApiException` 映射：`code_required`、`code_invalid`、`code_expired`、`code_too_many_attempts`、`mail_disabled`、`mail_not_configured`、`mail_send_failed`、`rate_limited`（读取 `details.retry_after` 给出“请 N 秒后重试”）、`validation_error` 的 `code`/`purpose`/`new_password` 字段提示。
- `AuthScreen`：注册页含邮箱验证码输入与「发送邮箱验证码」（按 `resend_after` 倒计时冷却）；若服务端 `MAIL_ENABLED=false` 返回 503 `mail_disabled`，界面提示并切换为兼容模式（允许无码注册）；登录页新增「忘记密码？」`MochiSheet`（`forgotPassword` 发码 + `resetPassword` 重置，成功后回到登录页）。
- 契约测试：`app/scripts/p3_email_code_contract_test.py`（无第三方依赖；自动适配 `MAIL_ENABLED=false/true`；`MOCK_MAIL_LOG` 指向本地 mock Resend 日志时可自动提取验证码跑通注册/重置成功链路，并校验 `to/from/subject/html/text` 与 Bearer key；`TEST_CODE_ATTEMPTS=1` 验证 5 次错误后 `code_too_many_attempts`）。本地联调可用 `RESEND_API_URL=http://127.0.0.1:18099/emails` 指向 mock Resend 服务，避免真实发信。
- 实测：`MAIL_ENABLED=false` 模式 4 项 PASS；`MAIL_ENABLED=true` + 本地 mock Resend 模式 **26 项 PASS**（含 202/冷却 429+Retry-After/`email_domain_not_allowed`/防枚举 202/`code_required`/`code_invalid`×5→`code_too_many_attempts`/真实码注册 201/`email_taken`/重置 204/旧密码 401/新密码 200）。
