# ZakChat × mochi-compose 组件映射与逐屏验收（P0）

> 状态：Draft v1.0（2026-12-26）｜mochi-compose 版本：`0.7.1`（Maven `io.github.feice11:mochi-compose:0.7.1`，Apache-2.0）（README 与 `docs/` 已通过 `gh api repos/feice11/mochi-compose` 核对）
> 关联：[spec.md](spec.md)、[architecture.md](architecture.md)、[roadmap.md](roadmap.md)、[openapi.yaml](openapi.yaml)
>
> 官方参考根路径（下文文档路径均相对于该仓库）：`https://github.com/feice11/mochi-compose/blob/main/`；官方 demo = `{repo}/example/`（Android/desktop 示例工程，`example/src/commonMain/kotlin/ui/feice/mochi/demo/pages/*.kt`）、`{repo}/mochi-showcase/`（Web showcase）、以及 GitHub Releases 的官方 demo APK；快速索引 `{repo}/llms.txt`；App 起步模板 `{repo}/example/src/main/java/ui/feice/mochi/starter/MochiAppStarter.kt`。

## 0. 两条 owner 硬约束（不可协商）

### 约束 A：100% mochi 现成组件（不自写、不用别的 UI 库）

- ZakChat 的所有 UI 必须完全来自 mochi 官方发布物：`io.github.feice11:mochi-compose:0.7.1` 及其同项目官方模块（`mochi-icons`、`mochi-nav-typed`、`mochi-navigation3`、`mochi-markdown`；`mochi-ios`/`mochi-nothing` 仅作可选外观主题；`mochi-material3` 仅迁移桥接、本项目不使用）。
- **禁止**：`androidx.compose.material3.*` 控件、`androidx.compose.material.icons.*`、任何其它第三方 UI 组件库（如 Accompanist、第三方输入/列表/弹窗库）；**禁止自写可复用 UI 组件、自绘控件、自定义图标路径**。
- **图标**只用 `MochiLucideIcon`（`mochi-icons`）；**形状**只用 `MochiRoundedRectangle` / `MochiCapsule` / `MochiTheme.shapes`；**文字样式/颜色/间距**只用 `MochiTheme.textStyles`、`MochiTheme.colorScheme`、`MochiDefaults.*`；**Web 内容**只用 `MochiBrowserSheet`（禁止自建 WebView）。
- **owner 已批准的两项边界（2026-12-26）**：
  - **G1 图片编辑 = 方案 C（唯一特批豁免）**：仅 `app/feature/media/editor/canvas/` 包内的编辑画布（裁剪框/涂鸦/预览合成）允许自写 Compose Canvas；编辑器所有外壳控件仍必须使用 mochi 发布组件；不得引入第三方图片编辑库。详见 §3.1、§6.1。
  - **G2 图片加载 = 允许 Coil，仅作非 UI 基础设施**：只做下载/解码/缓存为 `ImageBitmap`（或 `Painter`），展示一律走 mochi 内容槽；不得用 Coil 自带 UI 组件替代任何 mochi 控件。详见 §6.1。
- 允许的边界（**G10 仍待 owner 最终确认**，P1 期间按本行默认执行）：Compose 布局原语（`Box`/`Row`/`Column`/`LazyColumn`/`Spacer`/`Modifier`）与 `Image` 仅作为 mochi 提供的 scaffold/slot 内部的排布与图片承载手段；任何可见的可复用控件/样式必须来自 mochi。凡 mochi 无对应组件的功能 → 一律进入 **§6「mochi 缺口」**，由 owner 决策，**不得默认自写组件实现**，在决策前不实现或改用系统能力（系统 Photo Picker / 系统文件选择器 / 系统相机 / 系统分享面板，属于 OS 能力而非 UI 库）。
- **默认液态玻璃（owner 2026-12-26）**：根 `MochiTheme(materials = mochiGlassMaterials(...))` 默认启用液态玻璃（按官方 demo 的 bar/control/menu/alert/sheet 效果）；**仅当运行时检测到模拟器 SwiftShader（软件 GL）不可用时**在启动阶段回退为非玻璃材质（`MochiMaterials()`），**真机始终保持液态玻璃**；回退判断集中在 `core/ui` 一处（读取 `Build.FINGERPRINT`/`Build.HARDWARE` + `GL_RENDERER` 字符串，命中 `SwiftShader` 才回退并打日志），页面/组件内不得出现外观或玻璃分支。官方依据：`docs/guide/theme.md`（Materials: liquid glass and scroll edge）、`docs/guide/compatibility.md`、`MochiGraphics`；注意 `theme.md` 提示液态玻璃每帧采样 backdrop 更耗电，但 owner 明确默认开启，不做用户开关（调试可用 `BuildConfig` 覆盖，release 不暴露）。
- **导航结构（owner 2026-12-26）**：底部 4 Tab = **主页 / 消息 / 朋友圈 / 我的**；主页固定五卡 AI 建议页（S16，全空态兜底、无演示数据、头像只用 `MochiLucideIcon`+`MochiListIconTile`）；「消息」页（S04）= 聊天 + 联系人合并，顶部标题栏下方 `MochiSegmentedControl(["聊天","联系人"])` 或 `MochiTabRow` 切换；不再有独立「通讯录」底部 Tab。
- CI 静态门禁：`feature/*` 中出现 `androidx.compose.material3`、`androidx.compose.material.icons` 或白名单外的 UI 库依赖即失败（依赖白名单仅新增 Coil 图片加载基础设施，见 G2）；**唯一允许自写画布的路径白名单**为 `app/feature/media/editor/canvas/`（UI 策略脚本仅对该目录放行 Compose `Canvas`/`DrawScope`/位图运算代码，其它目录检测到自写可复用 `@Composable` 控件即失败）；`./gradlew :app:lint` 必须通过 mochi Lint（`Mochi*` 规则见 `docs/guide/lint.md`）。

### 约束 B：效果与动效质量 = mochi 官方 demo app

- **质量验收标准：达到 mochi 官方 demo app（`mochi-showcase` / `example` / 官方 demo APK）一样的效果。** 每一屏交付前必须在真机/模拟器上并排对照官方 demo 对应页面：
  1. **组件用法对照**：使用的组件、参数（`position`、`outgoing`、`trayExpanded`、`detents`、`followTail`、`style` 等）与官方 demo 一致；不出现「降级自己拼」的伪组件（例如用 `Row`+`clickable` 拼按钮/列表行/开关替代 `MochiButton`/`MochiListRow`/`MochiSwitch`）。
  2. **动效对照**：转场（`MochiNavHost` 共享工具栏 morph、push/pop 弹簧）、列表项动画（`withMochiItemAnimation`）、Sheet 拖拽与背景收缩（`Modifier.mochiSheetBackdrop`）、Lightbox morph（`Modifier.mochiLightboxSource`）、**默认液态玻璃**（`MochiGlass` 折射/高光/合并动画、滚动边缘模糊，以及模拟器 SwiftShader 不可用时的运行时回退）、`LocalMochiReduceMotion` 行为——录屏逐帧对照官方 demo APK 对应页面，不得有生硬跳变或缺失动效。
  3. **完成度对照**：空态、加载态（`MochiSkeleton`/`MochiActivityIndicator`）、错误态（`MochiToast`/`MochiNotificationHost`）、长按/滑动/撤销（`showUndo`）、无障碍（`contentDescription`、≥44dp 点击区、读屏语义）、横屏/平板（`MochiTabScaffold` 自动 NavigationRail、`MochiListDetailScaffold`）、深色/浅色主题与 `MochiNothing`/iOS 外观（如启用）逐项对齐官方 demo。
- **优先直接复用官方 demo 的组件组合**：官方 demo 页面源码（`example/.../demo/pages/<Name>Page.kt`）与 `docs/components/*.md` 中的 Usage 片段作为第一实现参考；除官方 demo 私有 helper（位于 `example/`、不随 Maven 发布，例如 `ComposerAttachmentGrid`）外，不另起炉灶；需要 demo 私有 helper 的效果时优先用发布库组件等价组合，无法等价则记入 §6 缺口。
- 验收结论记录方式（P3 逐屏走查表）：每屏记录「对照的官方 demo 页/文件 + 截图或录屏对照结果 + 差异项 + 结论」，无对照证据不得标为通过。

## 1. 接入基线

```kotlin
// app/build.gradle.kts（版本目录见 gradle/libs.versions.toml）
android {
    compileSdk = 36
    defaultConfig { minSdk = 23 }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
}
kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }

dependencies {
    implementation("io.github.feice11:mochi-compose:0.7.1")
    implementation("io.github.feice11:mochi-icons:0.7.1")
    implementation("io.github.feice11:mochi-nav-typed:0.7.1")   // 类型安全路由（@Serializable routes + MochiNavHost）
    // 可选：implementation("io.github.feice11:mochi-navigation3:0.7.1")
    implementation("io.github.feice11:mochi-markdown:0.7.1")     // 系统公告/协议/长文
    // 禁止：androidx.compose.material3 控件、material-icons、其它 UI 组件库
}
```

根接线（对照 `MochiAppStarter.kt` 与 `docs/guide/application-integration.md`，含 owner 2026-12-26 的默认液态玻璃要求）：

```kotlin
setContent {
    val materials = remember { zakchatMaterials() } // 默认 mochiGlassMaterials()；
    // 仅当 isSwiftShaderEmulator()==true（模拟器 SwiftShader 不可用）时运行时回退为 MochiMaterials() 并打日志；真机恒为液态玻璃
    MochiTheme(colors = ..., materials = materials) {
        ProvideMochiOverscroll {
            val navigator = rememberMochiNavigator(...)
            MochiNavHost(navigator) { /* 底部 4 Tab：主页 / 消息 / 朋友圈 / 我的；根宿主：Toast/Notification/TextToolbar/BrowserUriHandler/Privacy */ }
        }
    }
}
```

- `mochiEnableEdgeToEdge()` 在 `ComponentActivity.onCreate` 的 `super.onCreate` 之前调用；根级 `MochiToastHost` / `MochiNotificationHost` / `ProvideMochiTextToolbar` / `ProvideMochiBrowserUriHandler` / `MochiPrivacyScreen`；主壳 `MochiTabScaffold` 承载 4 个主 Tab（主页/消息/朋友圈/我的）。主题材质统一在根配置一次（`colors`、`LocalMochiControlPalette`、`materials`），页面内不得按外观分支或自带颜色；`isSwiftShaderEmulator()` 的检测（`Build` 字段 + `GL_RENDERER` 含 `SwiftShader`）与回退日志只存在于 `core/ui` 一处，并可通过 debug `BuildConfig` 强制 auto/on/off 用于测试。

## 2. 组件总表（mochi README Components → ZakChat 场景）

> 路径列省略前缀 `docs/`；中文镜像在同目录 `zh_CN/`（如 `zh_CN/components/list.md`）。优先级：`P1` = 组件 showcase 与壳层必须呈现；`P2` = 业务流程页面实际使用；`P1/P2` = 两者都有。

| 类别 | mochi 组件（Composable / API） | 官方文档路径 | ZakChat 场景 | 优先级 |
|---|---|---|---|---|
| Navigation | `MochiLargeTitleScaffold`、`MochiCompactTitleScaffold`、`MochiLazyLargeTitleScaffold`、`MochiLazyCompactTitleScaffold`、`MochiTitleBar`、`MochiSearchBar`、`MochiTopBarStyle`、`MochiScrollEdge` | `components/navbar.md` | 登录/聊天列表/朋友圈/联系人/设置/控制面板页标题与搜索；`MochiScrollEdge` 顶栏滚动模糊 | P1/P2 |
| Navigation | `MochiTabScaffold`、`MochiTabBar`、`MochiTabItem`、`MochiTabBarScrollBehavior`、`rememberMochiTabScaffoldState`、`MochiTabReselectHandler` | `components/tabbar.md` | 主壳 4 Tab（**主页 / 消息 / 朋友圈 / 我的**，owner 2026-12-26）；未读/申请角标、双击回到顶部、≥600dp 自动 NavigationRail；默认液态玻璃 Tab 栏 | P1/P2 |
| Navigation | `MochiTabRow` | `components/tab-row.md` | **「消息」页标题栏下方切换 聊天 / 联系人**（或 `MochiSegmentedControl`）；聊天列表筛选（全部/未读/群）；控制面板二级 Tab（概览/人格/策略/运行/记忆/沙箱） | P1/P2 |
| Navigation | `MochiSidebarLayout`、`MochiSidebarState`、`MochiSidebarItem`、`MochiSidebarSectionHeader`、`MochiSidebarHeader`、`MochiSidebarProfileRow` | `components/sidebar.md` | 平板/横屏宽屏导航（会话列表 + 聊天详情 / 控制面板分区） | P1/P2 |
| Navigation | `MochiNavigationRail`（及 `MochiNavigationRailItem`、`MochiNavigationRailDefaults`） | `components/navigation-rail.md` | 宽屏根导航（由 `MochiTabScaffold` 自动切换，showcase 需验证） | P1 |
| Navigation | `MochiListDetailScaffold`、`MochiListDetailDefaults` | `components/list-detail.md` | ≥840dp：会话列表 + 当前聊天；通讯录 + 联系人资料；虚拟联系人列表 + 控制面板 | P1/P2 |
| Navigation | `MochiGuideHost`、`MochiGuideStep`、`Modifier.mochiGuideAnchor` | `components/guide-host.md` | 首次进入聊天页/控制面板的引导（「长按消息回复」「这里进入控制面板」「代发入口」） | P1 |
| Navigation | `MochiToolbarScaffold`、`MochiBottomToolbar`、`MochiFloatingToolbar`、`MochiSelectionToolbar`、`MochiSearchToolbar`、`MochiKeyboardToolbar`、`MochiBarGroup`、`MochiBarGroupItem`、`MochiBarGroupDropdownItem`、`MochiBarButton`、`MochiBarIconButton`、`MochiBarIconDropdown`、`MochiBackButton`、`MochiHoldButton`、`MochiFloatingActionButton` | `components/toolbar.md`、`components/button.md` | 聊天页顶栏/底栏；多选转发 `MochiSelectionToolbar`；搜索 `MochiSearchToolbar`；沙箱 exec 命令输入 `MochiKeyboardToolbar`；删除/清空 `MochiHoldButton` | P1/P2 |
| Lists | `MochiListSection`、`MochiListCard`、`MochiListRow`、`MochiListButton`、`MochiSwipeRow`、`MochiSwipeAction`、`MochiListDisclosure`、`MochiListSliderRow`、`MochiListStatusChip`、`MochiListIconTile`、`MochiSelectableRow`、`MochiIndexBar` | `components/list.md` | 会话列表（滑动置顶/免打扰/删除）、**主页五卡（`MochiListCard` + `MochiListRow` + `MochiListIconTile` + `MochiEmptyState`）**、通讯录/好友/群成员、设置页、控制面板各区块、记忆/策略列表 | P1/P2 |
| Lists | `MochiLoadMore`、`MochiLoadMoreEffect` | `components/load-more.md` | 消息历史顶部分页、朋友圈流加载更多、记忆/日志分页 | P1/P2 |
| Lists | `MochiEditableGrid`、`MochiEditableGridDefaults`、`MochiGridActionLabels` | `components/editable-grid.md` | 朋友圈待发布图片宫格（排序编辑）、消息/朋友圈多图只读宫格（`editing=false` + `onItemClick` 开 `MochiLightbox`）、showcase 分类入口 | P1/P2 |
| Lists | `rememberMochiRefreshState`、`MochiRefreshIndicator`、`rememberMochiOverscrollEffect`、`MochiEmptyState`、`MochiActivityIndicator`、`MochiProgressBar`、`MochiProgressRing`、`MochiWavyProgressBar`、`MochiWavyProgressRing`、`MochiSkeleton` | `components/refresh.md` | 下拉刷新会话/朋友圈；空态（无会话/无好友/无动态/无记忆/无日志/无虚拟联系人）；图片/文件上传进度；首屏骨架 | P1/P2 |
| Lists | `MochiTaskProgressCard`、`MochiTaskProgressCardDefaults` | `components/task-progress-card.md` | 图片/文件上传进度卡、文件消息下载卡、AI Run 进行中卡片 | P1/P2 |
| Lists | `MochiMarqueeText`、`MochiMarqueeTextDefaults` | `components/marquee-text.md` | 群公告单行滚动、超长昵称 | P1/P2 |
| Lists | `Modifier.mochiScrollIndicator`、`Modifier.mochiScrollTransition`、`MochiStretchyHeader`、`Modifier.mochiVelocityBlur`、`MochiOverscroll`、`MochiOverscrollEffect` | `components/scroll-effects.md` | 聊天/朋友圈滚动效果、个人主页 stretchy header | P1 |
| Actions | `MochiButton`、`MochiIconButton`、`MochiHeroIconButton`、`MochiFloatingActionButton`、`MochiButtonGroup`、`MochiDownloadButton`、`MochiItem`、`MochiItemLayout` | `components/button.md` | 主操作（加好友/发消息/发布/保存/启动沙箱）、文件下载、空态按钮 | P1/P2 |
| Actions | `MochiLoadingButton` | `components/loading-button.md` | 登录/注册、创建虚拟联系人、应用蒸馏、发布动态的提交态 | P1/P2 |
| Actions | `MochiChip`、`MochiChipGroup`、`MochiRemovableChip` | `components/chip.md` | `MochiComposerBar` 附件条（官方组合）、@ 候选条、日志/记忆筛选、快捷回复 | P1/P2 |
| Actions | `MochiSegmentedControl`、`MochiSegmentedDefaults` | `components/segmented.md` | 朋友圈可见范围（friends/public）、群回复模式（mention_only/all）、隐私/外观设置、Run 事件过滤 | P1/P2 |
| Actions | `MochiSwitch`、`MochiCheckbox`、`MochiTriStateCheckbox`、`MochiSelectableRow` | `components/switch.md` | autoReply / allowTools 开关、免打扰/置顶、多选拉群成员、消息多选转发 | P1/P2 |
| Actions | `MochiRadioButton` | `components/radio-button.md` | 可见范围单选、蒸馏模式（preview/apply）、外观模式 | P1/P2 |
| Values | `MochiSlider`、`MochiStepSlider`、`MochiVerticalSlider`、`MochiListSliderRow` | `components/slider.md` | 记忆重要度（1–5，`MochiStepSlider`）、聊天文字大小/压缩质量设置；showcase | P1/P2 |
| Values | `MochiIntensitySlider` | `components/intensity-slider.md` | showcase；图片编辑器滤镜强度控制（G1 已批准，见 §3.1） | P1/P2 |
| Values | `MochiStepper` | `components/stepper.md` | 设置页数值项（图片压缩长边、最大工具轮次展示）；showcase | P1 |
| Input | `MochiTextField`、`MochiInlineTextField`、`MochiListTextFieldRow`、`MochiCodeField`、`MochiListFormRow` | `components/textfield.md` | 登录（`secure=true`）、昵称/签名、人格编辑、群公告/群昵称、评论、发消息输入、rainId 搜索 | P1/P2 |
| Input | `MochiIntField`、`MochiKeypad` | `components/int-field.md` | showcase；设置数值项；`MochiKeypad` 预留应用锁（P2 不启用） | P1 |
| Input | `MochiSuggestionField` | `components/suggestion-field.md` | 搜索建议、添加好友（rainId/昵称候选）、@ 提及候选、按好友选择策略覆盖 | P1/P2 |
| Input | `MochiComposerBar`、`MochiComposerReplyBanner`、`MochiComposerIconButton` | `components/composer-bar.md` | 单聊/群聊输入栏、朋友圈评论输入、代发模式输入（`MochiComposerReplyBanner` 显示「正在以 XX 身份发言」）；附件 tray 用 `MochiListSection`+`MochiListRow`（相册/拍照/文件） | P1/P2 |
| Input | `MochiMessageRow`、`MochiMessageBubble`、`MochiMessagePosition`、`MochiMessageBubbleDefaults`、`withMochiItemAnimation()` | `components/message-bubble.md` | 全部聊天消息（文字/图片/文件/系统/AI/代发）、长按 `MochiContextMenu` 包裹气泡 | P1/P2 |
| Input | `MochiEditMenu`、`Modifier.mochiEditMenu`、`MochiEditMenuBox`、`ProvideMochiTextToolbar`、`MochiTextToolbar`、`MochiEditMenuItem` | `components/edit-menu.md` | 消息长按横向快捷操作（复制/回复/转发/撤回）、全 App 文本选择 Mochi 工具栏 | P1/P2 |
| Menus | `MochiDropdown`、`MochiIconDropdown`、`MochiBarGroupDropdownItem`、`MochiBarIconDropdown` | `components/dropdown.md` | 聊天页「更多」菜单（群设置/搜索聊天/清空历史）、控制面板策略操作菜单、排序切换 | P1/P2 |
| Menus | `MochiContextMenu`、`MochiReactionBar`、`MochiReactionItem`、`MochiWebPreviewCard` | `components/context-menu.md` | 消息长按菜单 + 回应条（❤️/👍/😂…）；会话长按；记忆条目长按；策略覆盖移除 | P1/P2 |
| Menus | `MochiPopoverBox`、`MochiPopoverButton`、`MochiTipPopover`、`MochiRadialMenu`、`MochiRadialItem` | `components/popover.md` | 分享/群成员快捷 popover、控制面板入口提示、沙箱工具栏快捷菜单 | P1/P2 |
| Feedback | `MochiDialog`、`MochiConfirmationDialog`、`MochiDialogAction`、`MochiDialogTextField`、`MochiDialogScrollContent` | `components/dialog.md` | 删除好友/解散群/撤回确认、清空记忆/删除虚拟联系人二次确认、退出登录、删除动态 | P1/P2 |
| Feedback | `MochiToastHost`、`rememberMochiToastState`、`showUndo`、`MochiNotificationHost`、`rememberMochiNotificationState` | `components/toast.md` | 保存成功/失败、撤回后可撤销（`showUndo`）、断网横幅（`MochiNotificationHost`） | P1/P2 |
| Feedback | `MochiTooltip`、`MochiTooltipDefaults` | `components/tooltip.md` | 图标按钮说明（控制面板/沙箱工具栏/消息状态） | P1/P2 |
| Feedback | `MochiCardStack`、`MochiCardStackDefaults`、`MochiCardStackColors` | `components/card-stack.md` | 朋友圈多图堆叠预览（见 §3）；控制面板进行中/失败的 Run 堆叠卡片；通知中心 | P1/P2 |
| Sheets | `MochiSheet`、`rememberMochiSheetState`、`rememberSaveableMochiSheetState`、`MochiSheetHeader`、`MochiSheetContent`、`MochiSheetScaffold`、`MochiLazySheetScaffold`、`MochiSheetDetent`、`Modifier.mochiSheetBackdrop` | `components/sheet.md` | 消息/会话操作面板、群设置、策略按好友覆盖、记忆新增、蒸馏预览、分享多选、评论面板 | P1/P2 |
| Sheets | `MochiShareSheet`、`MochiSharePreview`、`MochiShareContact`、`MochiShareTarget`、`MochiShareAction`、`MochiShareSheetDefaults` | `components/share-sheet.md` | **分享页/转发面板（现成官方组件，直接用）**：转发消息/图片/文件/名片/朋友圈/虚拟联系人卡片、分享到好友/系统目标 | P1/P2 |
| Sheets | `MochiBrowserSheet`、`MochiBrowserState`、`rememberMochiBrowserState`、`MochiBrowserView`、`ProvideMochiBrowserUriHandler` | `components/browser-sheet.md` | 打开协议/隐私政策/LLM 提及的链接；禁止自建 WebView | P1/P2 |
| Pickers | `MochiWheelPicker`、`MochiDatePicker`、`MochiTimePicker`、`MochiDurationPicker`、`MochiListPickerRow`、`MochiDateField`、`MochiTimeField` | `components/picker.md` | 禁言时长（`MochiDurationPicker`）、群/聊天记录日期筛选、showcase | P1/P2 |
| Pickers | `MochiDateRangeField` | `components/date-range-field.md` | 聊天记录/朋友圈日期范围筛选（P2 可选）；showcase | P1 |
| Pickers | `MochiCalendar` | `components/calendar.md` | 朋友圈按日浏览（P2 可选）、showcase | P1 |
| Pickers | `MochiColorPickerSheet`、`MochiColorWell`、`MochiSeedPalette`、`MochiSeedPaletteDefaults` | `components/color-picker.md` | 设置页主题种子色选择（`MochiColorPickerSheet`）；图片编辑器涂鸦颜色（G1 已批准，见 §3.1） | P1/P2 |
| Pickers | `MochiSelectFrame`、`MochiMiniature`、`MochiSelectionCheck`、`MochiPrerendered` | `components/select-frame.md` | 虚拟联系人头像/外观选择、分享对象预览选择、showcase | P1/P2 |
| Display | `MochiCarousel`、`MochiPageControl`、`MochiCarouselDefaults` | `components/pager.md` | 聊天气泡内多图横滑（`MochiCarousel`）、图片查看器页码（`MochiPageControl` 绑定 `HorizontalPager`）、欢迎页 | P1/P2 |
| Display | `MochiLightbox`、`rememberMochiLightboxState`、`Modifier.mochiLightboxSource`、`MochiFocusLens`、`rememberMochiFocusLensState`、`MochiLightboxDefaults` | `components/spotlight.md` | 图片全屏查看（双击缩放/下拉关闭/morph 回缩略图）、头像查看、文件图片预览、`MochiFocusLens` 细节放大 | P1/P2 |
| Display | `MochiBadge`、`MochiBadgedBox`、`MochiAvatar`、`MochiAvatarGroup`、`MochiAvatarButton`、`MochiFramedAvatar`、`MochiGauge`、`MochiLinearGauge` | `components/badge.md` | 未读角标、好友申请角标、头像（真人/虚拟联系人/墓碑/群）、`MochiAvatarGroup` 群聊/点赞摘要、`MochiLinearGauge` Run token 配额 | P1/P2 |
| Display | `MochiLogView`、`MochiLogViewDefaults` | `components/log-view.md` | 控制面板：思考/调用日志（`followTail` 可开关）、Pi 日志、容器 stdout/stderr、exec 输出 | P1/P2 |
| Display | `MochiStat`、`MochiStatRow` | `components/stat.md` | 个人主页（动态/好友数）、控制面板概览（Run 数/成功率/tokens/好友数） | P1/P2 |
| Display | `MochiExpandableText` | `components/expandable-text.md` | 朋友圈长文展开、人格/蒸馏结果长文、记忆长文本、Run 错误详情 | P1/P2 |
| Display | `MochiMarkdown`、`parseMochiMarkdown`、`MochiMarkdownDefaults`（`mochi-markdown` 模块） | `components/markdown.md` | 系统公告/协议/隐私政策/更新日志/长系统消息；禁止自写 Markdown 解析或 WebView | P1/P2 |
| Display | `MochiBarChart`、`MochiLineChart`、`MochiSectorChart`、`MochiChartDefaults`、`MochiCounterText` | `components/chart.md` | 控制面板：tokens 趋势、Run 时延、事件/来源分布 | P1/P2 |
| Graphics | `MochiLucideIcon`、`MochiIconStyle`、`MochiIcon`、`MochiMorphIcon`、`MochiIcons`、`MochiIconDraw`（`mochi-icons` 模块） | `components/icons.md` | 全 App 唯一图标来源（Lucide 名称；`Outline`/`Filled`/`Sharp`）；**主页五卡头像/标识**（`MochiListIconTile` 内图标，禁止文字头像/emoji） | P1/P2 |
| Graphics | `MochiSymbol`、`Modifier.mochiSymbolEffect`、`MochiSymbolEffectOptions`、`MochiSymbolBounceDirection`、`MochiDiscreteSymbolEffect`、`MochiIndefiniteSymbolEffect`、`MochiVariableColorSymbol` | `components/symbol-effects.md` | 消息发送/已读状态图标、点赞/回应动效、AI 运行中指示、同步成功反馈 | P1/P2 |
| Graphics | `Modifier.mochiPrivacy`、`MochiPrivacyBox`、`MochiPrivacyScreen`、`MochiPrivacyStyle`、`MochiPrivacyDefaults` | `components/privacy.md` | 切后台隐藏聊天/人格/记忆内容（`MochiPrivacyScreen`）、记忆/人格/rainId 掩码（`MochiPrivacyBox`） | P1/P2 |
| Graphics | `MochiRoundedRectangle`、`MochiCapsule`、`MochiSuperellipse`、`MochiExpressiveShapes`、`MochiMorphBox`、`MochiMorphIndicator`、`MochiConcentricContainer`、`MochiPolygon`、`MochiAnimatedCornerShape` | `components/shapes.md` | 全 App 连续曲率形状；消息发送状态 morph 指示；控制面板图标 morph | P1/P2 |
| Graphics | `MochiSurface`、`MochiHorizontalDivider`、`MochiVerticalDivider`、`MochiSurfaceDefaults` | `components/surface.md` | 页面分组底色、卡片面、列表分隔线 | P1/P2 |
| Graphics | `MochiProgressiveImage`、`createMochiBlurThumbnail`、`MochiBlurCrossfade`、`MochiBlurVisibility`、`MochiStreamingText`、`MochiBlurText`、`MochiFlyInText`、`MochiCounterText`、`MochiBlurRevealText` | `guide/content-transitions.md`、`guide/effects.md` | 图片渐进清晰（朋友圈/头像/Lightbox）；AI 回复流式文字（`MochiStreamingText`）；数字滚动 | P1/P2 |

> 未列入上表的 mochi 组件（如 `MochiDesktopWindow`、`MochiWebPreviewCard`、`MochiIndexBar`、`MochiRadialMenu`、`MochiTextToolbar`、`MochiKeypad`、`MochiDateTime` 等）无需强上业务页，但 **P1 showcase 需覆盖全部**，并逐项对照官方 `example/.../demo/pages/` 对应页面。

## 3. 重点场景一：多图片堆叠与浏览（pager / spotlight / card-stack 组合）

所有组合只使用 mochi 发布组件 + 图片内容槽；图片加载使用已批准的 Coil 非 UI 基础设施（下载/解码/缓存为 `ImageBitmap`，见 §6 G2）：

| 组合 | 组件 | 用法要点 | 官方参考 |
|---|---|---|---|
| **A. 聊天气泡内多图横滑（主方案）** | `MochiMessageBubble`（`contentPadding = PaddingValues(0.dp)`）→ `MochiCarousel(pageCount = n, height = 220.dp, showPageControl = true)` → 每页图片 + 点击 `lightboxState.open(key)`；全屏 `MochiLightbox(state = lightboxState, backdrop = backdrop, caption = { "i / n" })` + `Modifier.mochiLightboxSource(state, key, cornerRadius)` 挂在缩略图/页上；可选 `MochiFocusLens` | 1–9 张；首张加载后其余懒加载；`MochiPageControl` 自带拖拽；`LocalMochiReduceMotion` 下动画直接切换 | `components/pager.md`、`components/spotlight.md`、`components/message-bubble.md`；demo `CarouselPage.kt`、`MessageBubbleDemo.kt` |
| **B. 朋友圈/消息宫格 + Lightbox morph** | `MochiEditableGrid(items = media, key = { it.id }, editing = false, onItemClick = { lightboxState.open(it.id) }, rowHeight = 104.dp)`（只读宫格，1–9 张；自带 26dp 连续圆角与分组底色，`editing=false` 不触发拖拽）；每格内容放图片；`MochiLightbox` 与 `Modifier.mochiLightboxSource(state, key, cornerRadius = 26.dp)` 配对，点按从格子 morph 放大、下拉关闭回原格 | 2×2/3×3 自适应；单图不走宫格（用 A 或单图 `MochiMessageBubble`） | `components/editable-grid.md`、`components/spotlight.md`；demo `EditableGridPage.kt` |
| **C. 多图堆叠预览（Card Stack + Lightbox）** | `MochiCardStack(items = photos, expanded, onExpandedChange, title = "N 张图片", collapseLabel = "收起", onCardClick = { openLightbox(it) }, key = { it.id }) { photo -> 叠放卡片内容（`MochiProgressiveImage` 或图片 + 说明） }`；折叠态只露首张 + 后两层 peek（`maxVisibleBackCards = 2`、`peekOffset = 9.dp`），点开展开为竖列，点卡片进 `MochiLightbox` | 用于：聊天「图片合集/多图文件包」、朋友圈多图折叠预览、收藏/转发预览、控制面板失败 Run 卡片堆叠；不用于普通 1–4 张聊天图（避免与 A 冲突） | `components/card-stack.md`、`components/spotlight.md`；demo `CardStackPage.kt` |
| **D. 全屏浏览（图片查看器）** | `MochiLightbox`：双击缩放（`DoubleTapZoom = 2.2f`）、拖动关闭（`DismissDragThreshold = 104.dp`）、`caption` 显示发送者/时间/页码；`MochiFocusLens` 放大细节（可选）；关闭按钮由 `MochiLightbox` 自绘，不自写按钮 | 放在页面兄弟节点（不能嵌在 `mochiBackdropSource` 内）；`backdrop = rememberMochiBackdrop()` 供背景模糊 | `components/spotlight.md`；demo `ComposerBarPage.kt`/`MessageBubbleDemo.kt` |
| **E. 待发送图片排序（发布前堆叠）** | `MochiEditableGrid(items = selected, editing = true, onMove = { from, to -> ... }, span = { 1 }, key = { it.id }) { photo, _ -> 图片 + 序号角标 }`；移除图片：`onItemClick` 打开 `MochiContextMenu`（`MochiItem("移除")`）或下方 `MochiChipGroup` + `MochiRemovableChip` 条；最多 9 张，达到上限追加按钮禁用 | 与 `MochiComposerBar` 的 `attachmentsRow`（`MochiChipGroup` + `MochiRemovableChip`，官方组合）二选一：≤4 张用 `attachmentsRow`，>4 张用 `MochiEditableGrid` | `components/editable-grid.md`、`components/composer-bar.md`、`components/chip.md`；demo `EditableGridPage.kt`、`ComposerBarPage.kt` |
| **F. 分页控件（独立）** | `HorizontalPager`（Compose Foundation）+ `MochiPageControl(state = pagerState)`（官方 pager 文档示例）用于全宽图片轮播（个人主页封面/朋友圈单条多图详情） | 仅当 `MochiCarousel` 内置 `MochiPageControl` 不满足布局时使用；不自写指示点 | `components/pager.md` |

**验收点（多图）**：① 9 张图消息在气泡与宫格两形态均正常渲染，`MochiPageControl` 拖动/点按换页与官方 demo 一致；② 点缩略图到 `MochiLightbox` 的 morph 过渡连续、下拉关闭回原位置，`LocalMochiReduceMotion` 开启时直接切换；③ 双击缩放 2.2x，拖动平移不误触关闭；④ 图片加载中显示 `MochiProgressiveImage` 模糊占位（若已提供缩略图，否则 `placeholderColor`）；⑤ 预发送网格长按拖拽排序、移除、9 张上限禁用状态正确；⑥ 对照官方 demo APK 的 Carousel / Lightbox / CardStack / EditableGrid 页录屏通过。

### 3.1 图片编辑器（G1 已批：mochi 外壳 + 自写 Compose Canvas 画布，唯一特批豁免）

> owner 决策（2026-12-26）：方案 C。**编辑器内除画布外的全部可见控件必须来自 mochi 发布库**；自写仅限 `app/feature/media/editor/canvas/` 包（`EditorCanvas` 画布 + `EditorBitmapOps` 位图运算），不进 `showcase` 的 mochi 组件清单；不得引入第三方图片编辑库。功能规格见 `spec.md` §8.3，架构决策见 `architecture.md` ADR-013。

| 编辑器区域 | mochi 组件（必须使用，不得自写） | 说明 / 官方参考 |
|---|---|---|
| 页面骨架与顶栏 | `MochiToolbarScaffold` + `MochiTitleBar`（`leading = MochiBackButton` 取消；`trailing`：`MochiBarGroup { MochiBarIconButton("undo") / MochiBarIconButton("redo") / MochiBarButton("完成") }`） | 撤销/重做禁用态用 `enabled = false`；图标用 `MochiLucideIcon("undo-2"/"redo-2"/"check")`；参考 `ToolbarPage.kt` |
| 工具切换 | `MochiBottomToolbar` + `MochiBarGroup`（裁剪/滤镜/涂鸦）或 `MochiSegmentedControl(["裁剪","滤镜","涂鸦"])` | 放于 `MochiToolbarScaffold(toolbar = { MochiBottomToolbar(...) })`；参考 `ToolbarPage.kt`、`SegmentedPage.kt` |
| 裁剪面板 | `MochiSegmentedControl(["自由","1:1","4:3","16:9"])` + `MochiButton("旋转 90°")` + `MochiButton("水平翻转")` + `MochiButton("重置", style = Text)` | 裁剪框/缩放手势在 `EditorCanvas`（自写）；参考 `SegmentedPage.kt`、`ButtonPage.kt` |
| 滤镜面板 | `MochiChipGroup { MochiChip("原图"/"黑白"/"暖色"/"冷色"/"胶片"/"鲜艳") }`（横滑 + `mochiScrollFadeMask`）+ `MochiIntensitySlider`（强度 0–100%） | 滤镜算法在 `EditorBitmapOps`（自写位图运算），面板控件 100% mochi；参考 `ChipPage.kt`、`IntensitySlider` 示例 |
| 涂鸦面板 | 颜色：`MochiColorPickerSheet`（由 `MochiButton`/色块触发）或预设色 `MochiChipGroup { MochiChip(...) }`；粗细：`MochiSlider`（2–40px）；清空：`MochiButton("清空", style = Destructive)` | 笔迹捕获/绘制在 `EditorCanvas`；参考 `ColorPickerPage.kt`、`SliderPage.kt` |
| 预览/导出反馈 | `MochiSkeleton` 或 `MochiActivityIndicator`（解码中）、`MochiLoadingButton`（导出中）、`MochiDialog`（放弃编辑确认）、`MochiToastHost`（解码/导出/权限错误） | 参考 `LoadingPage.kt`、`DialogPage.kt`、`ToastPage.kt` |
| 自写画布（唯一豁免） | `EditorCanvas`：`Canvas` 绘制预览位图、裁剪框与网格、涂鸦笔迹；手势：拖动/缩放裁剪框、单指涂鸦；`EditorBitmapOps`：裁剪、90° 旋转、翻转、滤镜栅格化、涂鸦栅格化、EXIF 方向归一/剥离、降采样与导出 | 仅 `app/feature/media/editor/canvas/`；颜色/圆角/文字取自 `MochiTheme`，视觉与 mochi 外壳协调；不引入自定义字体/图标 |

**验收点（对齐 `spec.md` §8.3）**：① 三个入口（聊天附件预览、朋友圈发布、头像选择）均可进入编辑器，取消零副作用；② 裁剪（4 比例 + 旋转 + 翻转）、≥5 种滤镜 + 强度、涂鸦（颜色/粗细/撤销 ≥ 20 步/清空）结果正确；③ 导出长边 ≤ 2560、≤ 20MiB、EXIF 无 GPS，发送/发布后对方拿到编辑后的图；④ 12MP 图片「裁剪+滤镜+涂鸦+导出」P95 ≤ 10s（中端真机）；⑤ 编辑器内除 `editor/canvas/` 外无任何自写可复用 Composable、无第三方编辑库（CI 策略脚本断言）；⑥ 外壳控件逐项对照官方 demo（Toolbar/BottomToolbar/Segmented/Chip/Slider/IntensitySlider/ColorPickerSheet/Dialog/Toast）并排一致；⑦ 旋转屏幕/重建不崩溃；⑧ `LocalMochiReduceMotion` 下工具切换无动画直切。

## 4. 逐屏映射与验收点

> 每屏字段：**路由**（`mochi-nav-typed` 的 `@Serializable` route）→ **mochi 组合** → **官方 demo 对照** → **验收点（P1/P2）**。所有页面公共要求：`MochiTheme` 根主题、无 Material3 控件、无自写组件、`./gradlew :app:lint` 通过、并排对照官方 demo 录屏/截图一致（约束 B）。

### S01 组件 Showcase（P1，先做）

- **路由**：`showcase` / `showcase/{componentId}`（开发入口，设置页可进入）
- **mochi 组合**：`MochiLazyCompactTitleScaffold(title = "组件")` + `MochiSidebarLayout`（宽屏分类）/ `MochiListSection` 分类索引 + 每组件一个 demo 区块（`MochiListCard`/`MochiSurface` + 组件实例 + `MochiListRow(title = 组件名, value = 所属类别)`）；导航 `MochiNavHost`。
- **覆盖范围**：§2 表格全部组件（Navigation/Lists/Actions/Values/Input/Menus/Feedback/Sheets/Pickers/Display/Graphics 及其变体/状态）；每个 demo 照搬官方 `example/.../demo/pages/<Name>Page.kt` 的用法与交互（如 `ComposerBarPage`、`MessageBubbleDemo`、`ShareSheetPage`、`LogViewPage`、`CardStackPage`、`CarouselPage`、`EditableGridPage`、`ChartPage`、`MarkdownPage`、`PrivacyPage`、`SymbolEffectPage`、`ToolbarPage`、`RefreshPage`、`ToastPage`、`DialogPage`、`SheetPage`、`PickerPage`、`ColorPickerPage`、`ShapesPage`、`NavBarPage`、`TabBarPage`、`SidebarPage`、`NavigationRailPage`、`WideScreenPage`、`TypedNavPage`）。
- **验收点**：
  1. 组件清单 100% 覆盖（逐项打勾表提交），每项至少 1 个可交互 demo；
  2. 每个 demo 在真机/模拟器渲染与官方 demo APK 同组件并排截图一致（允许数据文案差异，不允许布局/动效/材质差异）；
  3. 深色/浅色、`LocalMochiReduceMotion`、旧系统玻璃回退（API 23–28 实机或模拟器）、**默认液态玻璃**（真机 `mochiGlassMaterials` 生效；仅模拟器 SwiftShader 不可用时启动回退并记录日志）四项均验证；
  4. 页面内零 `material3`/`material.icons` 引用（CI grep 通过），mochi lint 0 error。

### S02 登录 / 注册（P1 UI 壳 + P2 接通）

- **路由**：`auth/login`、`auth/register`
- **mochi 组合**：`MochiLargeTitleScaffold(title = "ZakChat")` + `MochiListSection`（表单）内 `MochiListTextFieldRow`（用户名/rainId、密码 `MochiTextField(secure = true)`、昵称）+ `MochiLoadingButton`（登录/注册）+ `MochiButton(style = Text)`（切换注册）+ `MochiToastHost`（错误提示）+ `MochiPrivacyScreen`（后台遮罩）。
- **官方 demo 对照**：`TextInputPage.kt`、`LoadingButtonDemo.kt`、`ToastPage.kt`；起步参考 `MochiAppStarter.kt`。
- **验收点**：P1 静态可交互壳，视觉/动效对齐官方 demo；P2 真实接口：错误码映射（`invalid_credentials`、`virtual_login_forbidden`、`username_taken`、`rate_limited`），提交中 `MochiLoadingButton` 禁用防连点，刷新失败跳回并 `MochiToast` 提示，未输入时按钮禁用，键盘避让与 IME 动作正确，无障碍标签完整。

### S03 主壳与底部导航（P1 壳 + P2 接通；owner 2026-12-26 调整）

- **路由**：`main/home`、`main/messages`、`main/moments`、`main/me`（`MochiTabScaffold` 内嵌）；底部 Tab 固定 4 个：**主页 / 消息 / 朋友圈 / 我的**（不再有独立「通讯录」Tab）。
- **mochi 组合**：`MochiTabScaffold(items = [MochiTabItem("主页", ...home), MochiTabItem("消息", ...message-circle), MochiTabItem("朋友圈", ...aperture/users), MochiTabItem("我的", ...user)])` + `MochiBadgedBox`/`MochiBadge`（「消息」Tab 未读总数 + 好友申请数）+ `rememberMochiTabScaffoldState()` + `MochiTabReselectHandler`（双击回顶/刷新）+ `MochiNavHost` 嵌套 + `MochiNotificationHost`（断网/同步异常横幅）+ `MochiToastHost` 根级；根 `MochiTheme(materials = mochiGlassMaterials(...))` 使 Tab 栏默认呈现液态玻璃。
- **官方 demo 对照**：`TabBarPage.kt`、`MochiAppStarter.kt` 根接线、`NavigationRailPage.kt`（≥600dp 自动切换，4 项）、`WideScreenPage.kt`；液态玻璃 Tab 栏对照官方 demo 主题/材质页（`docs/guide/theme.md`）。
- **验收点**：P1 底部 4 Tab（主页/消息/朋友圈/我的）可切换、选中态/液态玻璃与动效对齐官方 demo、角标无数据时隐藏；登录后默认进入「主页」；P2 未读数与本地缓存同步、切 Tab 保留各自滚动位置、平板/横屏自动 NavigationRail、预测返回正确；主页内容见 S16、消息页见 S04。

### S04 消息页：聊天 / 联系人切换 + 会话列表（P1 壳 + P2 接通；owner 2026-12-26 合并）

- **路由**：`main/messages?tab=chats|contacts`（默认 `chats`）；`contacts/add`、`profile/{userId}` 仍为独立路由。
- **页面结构**：`MochiLargeTitleScaffold(title = "消息")`（或 `MochiLazyLargeTitleScaffold`）→ **顶部标题栏下方**放置切换控件 `MochiSegmentedControl(["聊天","联系人"])`（优先，2 项形态）或 `MochiTabRow`；「联系人」切换项上显示待处理好友申请 `MochiBadge`；两子页状态（滚动位置/搜索词/筛选）各自保存（`rememberSaveable`/DataStore）。
- **聊天子页 mochi 组合**：顶部 `MochiSearchToolbar`/`MochiSearchBar` + `MochiTabRow`（全部/未读/群）+ `rememberMochiRefreshState`/`MochiRefreshIndicator` + `MochiListSection` 内多行 `MochiSwipeRow`（`MochiSwipeAction`：置顶/免打扰/删除）包 `MochiListRow`（`leading = { MochiBadgedBox { MochiAvatar(...) } }`，`title`、`subtitle` 最后消息预览、`trailing` 时间 + `MochiBadge` 未读数）+ `MochiMarqueeText`（长昵称/群名）+ `MochiSkeleton` + `MochiLoadMore` + `MochiEmptyState` + `MochiContextMenu`（长按会话：标为已读/置顶/删除）+ `MochiListStatusChip("AI 回复中")`/`MochiListStatusChip("已注销")`。
- **联系人子页**：复用 S10 的组件组合（好友/申请/群列表 + 添加好友），作为「联系人」分段内容；P1 阶段为静态空态/骨架壳。
- **官方 demo 对照**：`ListPage.kt`、`ListEditPage.kt`、`RefreshPage.kt`、`TabBarPage.kt`、`AvatarPage.kt`、`LoadMoreDemo.kt`、`SegmentedPage.kt`、`SheetPage.kt`。
- **验收点**：① 标题栏下方切换控件在 聊天/联系人 间切换，默认「聊天」，两子页滚动位置/筛选不丢；② 好友申请数在「联系人」切换项显示 `MochiBadge`；③ 置顶排序（置顶优先→`last_message_at DESC`）与滑动操作动效对齐官方 demo；④ 未读 `MochiBadge` 显示与清零；⑤ 虚拟联系人会话显示「AI 回复中」状态；⑥ 墓碑会话不可发送标识；⑦ 断网显示缓存 + `MochiNotificationHost`；⑧ 空态/骨架/加载更多/错误重试齐全；⑨ ≥840dp 用 `MochiListDetailScaffold` 双栏（左：消息页含切换控件；右：当前会话或联系人资料）。

### S05 单聊（P2）

- **路由**：`chat/{conversationId}`
- **mochi 组合**：`MochiToolbarScaffold` + `MochiTitleBar`（标题：对方昵称；副标题：虚拟联系人「虚拟联系人」标识/在线状态；`leading = MochiBackButton`；`trailing = MochiBarIconDropdown` 更多菜单：搜索聊天/清空历史/查看资料/控制面板入口[仅 owner]）+ 消息区 `LazyColumn(reverseLayout = true)` + `withMochiItemAnimation()` + `MochiMessageRow(outgoing, position, status)` + `MochiMessagePosition.of(...)` + `MochiMessageBubble`：
  - 文本：`MochiMessageBubble(text, outgoing, position)`；
  - 图片/多图：`MochiMessageBubble(contentPadding = PaddingValues(0.dp)) { MochiCarousel / 宫格（见 §3） }`；选图后的附件预览提供「编辑」动作，进入图片编辑器（§3.1，G1 已批）；
  - 文件：`MochiMessageBubble(contentPadding = ...) { MochiTaskProgressCard(...) }`（或气泡内 `MochiListRow` 样式 + `MochiDownloadButton`）；
  - 系统消息：`MochiMessageRow(outgoing = false)` + `MochiListStatusChip`/小文本；撤回：气泡内斜体占位「消息已撤回」；
  - 长按：`MochiContextMenu(items = [MochiItem("回复"), MochiItem("复制"), MochiItem("转发"), MochiItem("撤回", destructive = true), ...], shape = MochiMessageBubbleDefaults.shape(outgoing, position)) { MochiMessageBubble(...) }` + `MochiReactionBar`/`MochiReactionItem` 回应条；
  - `MochiComposerBar`：`value/onValueChange/onSend/canSend`、`replyBanner = { MochiComposerReplyBanner(sender, previewText, onDismiss) }`、`attachmentsRow = { MochiChipGroup { MochiRemovableChip(...) } }`、`secondaryAction = MochiComposerIconButton`、`onTrayExpandedChange` + `attachmentTray = { MochiListSection { MochiListRow("相册", leading = MochiLucideIcon("image")); MochiListRow("拍照", ...); MochiListRow("文件", ...) } }`（官方 demo 的 `ComposerAttachmentGrid` 属于 example 私有 helper，不在发布库；用发布组件等价实现，见 §6 G3）；
  - 代发模式（仅 owner）：`MochiComposerBar` 的 `replyBanner = { MochiComposerReplyBanner(sender = "以 ${contact.displayName} 身份发言", ...) }`，退出代发 `MochiBarButton`；
  - 回复引用：`MochiMessageBubble(content)` 内 `Column { Text("回复 @xx：摘要", style = MochiTheme.textStyles.footnote, color = MochiTheme.colorScheme.onSurfaceVariant); Text(正文) }`（`Text` 为 `ui.feice.mochi.basic.Text`）；
  - 输入中：标题副标题 `MochiBlurText`/`MochiMarqueeText`「对方正在输入…」；AI 流式可选 `MochiStreamingText`（P2 默认整条落库后展示）。
- **官方 demo 对照**：`ComposerBarPage.kt`（**主对照页**：`MochiComposerBar` + `MochiMessageRow`/`MochiMessageBubble` + `MochiComposerReplyBanner` + `attachmentTray` + `mochiFadeMask` 顶部淡出）、`MessageBubbleDemo.kt`、`ContextMenuPage.kt`、`EditMenuPage.kt`、`CarouselPage.kt`、`ToastPage.kt`。
- **验收点**：① 发送后乐观气泡 <100ms 出现，状态文字 `sending→sent→read` 动画对齐官方 `MessageBubbleDemo`；② 连续消息 `MochiMessagePosition` 分组圆角与间距正确；③ 长按菜单与回应条位置/形状/弹簧动效对齐官方 demo；④ 回复横幅、附件 chips、附件 tray 展开/收起动效一致；⑤ 图片进 `MochiLightbox` 正常（§3）；⑥ 文件上传/下载进度 `MochiTaskProgressCard` 正确；⑦ 键盘弹起 `MochiComposerBar` 自动避让，列表顶部 `mochiFadeMask` 淡出；⑧ 空会话显示对方资料/`greeting`，输入可用；⑨ 墓碑对方输入禁用并显示「该虚拟联系人已注销」；⑩ 代发模式标记明确，发送后其他成员看到正常气泡、owner 可见代发标记。

### S06 群聊（P2）

- **路由**：`chat/{conversationId}?type=group`、`group/{groupId}/settings`、`group/{groupId}/members`
- **mochi 组合**：复用 S05 全部；额外：
  - 标题副标题「N 人」；群成员 `MochiAvatarGroup`；顶栏 `MochiBarIconDropdown`（群设置/搜索/清空/退出/解散）；
  - 气泡内显示发送者昵称（群聊连续消息首条，`Text(style = caption)`）；系统消息用 `MochiListStatusChip`/居中文本；
  - **@ 提及**：输入 `@` 时在 `MochiComposerBar` 上方展示 `MochiChipGroup { MochiChip("@昵称") }` 候选横条，或点击 `MochiBarIconButton("at-sign")` 打开 `MochiSheet`（`MochiLazySheetScaffold` + `MochiSearchBar` + `MochiListRow(leading = MochiAvatar)` 多选）；已选 mention 放 `attachmentsRow` 槽（`MochiChipGroup { MochiRemovableChip("@昵称") }`，与附件 chips 同一行）；正文 `@昵称` 用 `SpanStyle(color = MochiTheme.colorScheme.primary)` 高亮；
  - 群公告用 `MochiMarqueeText` 在会话顶部滚动；
  - 群设置页：`MochiCompactTitleScaffold` + `MochiListSection`：群名称/公告（`MochiListTextFieldRow`）、`MochiSwitch` 免打扰/置顶、成员入口（`MochiListRow(trailing = MochiAvatarGroup)`）、拉人（`MochiListButton("添加成员")` → `MochiSheet` + `MochiSearchBar` + `MochiCheckbox`/`MochiSelectableRow` 多选 + `MochiLoadingButton`）、退出/解散（`MochiButton(style = Destructive)` + `MochiDialog` 确认）；成员列表页：`MochiLazyCompactTitleScaffold` + `MochiListSection` + `MochiListRow(leading = MochiAvatar, trailing = MochiListStatusChip(role) / 禁言标记)` + `MochiSwipeRow`（设管理员/移除/禁言）+ `MochiDurationPicker` sheet 选禁言时长 + `MochiLoadMore`。
- **官方 demo 对照**：`ComposerBarPage.kt`（按 `message-bubble.md` 指南：用 sender id 比较、远间隔不 join 气泡）、`ChipPage.kt`、`SheetPage.kt`、`ListPage.kt`、`PickerPage.kt`、`DialogPage.kt`、`ToastPage.kt`。
- **验收点**：① 按 sender 判断 `MochiMessagePosition`（同一人连续消息紧贴，不同人断开）；② @ 候选条/面板可筛选成员、选中生成 mention chip、发送后 `mentions` 含虚拟联系人时触发 AI 回复；③ 被 @ 消息高亮与未读逻辑；④ 群公告 `MochiMarqueeText` 仅在溢出时滚动；⑤ 群设置/成员管理各角色显隐与权限一致；⑥ 解散/退出二次确认、解散后输入禁用；⑦ 群内虚拟联系人墓碑展示；⑧ 动效/密度对照官方 `ComposerBarPage`/`SheetPage` 通过。

### S07 分享页 / 转发（P2）

- **路由**：`share`（sheet，由消息长按/详情触发）、`forward/select`（多选转发）
- **mochi 组合**：**直接使用官方 `MochiShareSheet`**（`rememberMochiSheetState()`/`rememberSaveableMochiSheetState()`；页面根 `Modifier.mochiSheetBackdrop(shareSheet)`）：
  - `preview = MochiSharePreview(title = 消息/文件/图片标题, subtitle = 来源与大小, optionsLabel = "选项", onOptionsClick = ...)`
  - `contacts = persistentListOf(MochiShareContact(id, name, channelLabel = "最近聊天"/"好友", avatar = { MochiAvatar(...) }, onClick = { forwardToChat(...) }))`（最近会话/好友前 N）
  - `targets = persistentListOf(MochiShareTarget(id, label, icon = { MochiLucideIcon("link"/"clipboard"/"share") }, onClick = ...))`（复制链接、复制文本、系统分享（触发系统分享面板））
  - `actions = persistentListOf(MochiShareAction(id, label, icon, pinned, group, onClick))`（转发给…、复制文字、保存图片、撤回、删除…；`onActionsOrderChange` 持久化排序）
  - 多选转发：`MochiSelectionToolbar`（进入多选：`MochiBarButton("转发")` → `MochiSheet` + `MochiLazySheetScaffold` + `MochiSearchBar` + `MochiListRow(leading = MochiCheckbox)` + `MochiButton("发送(N)")`）。
- **官方 demo 对照**：`ShareSheetPage.kt`（**逐项对照**：预览、最近联系人条、目标横条、`MochiShareAction` 分组/置顶/编辑排序子页、`mochiSheetBackdrop`）。
- **验收点**：① 打开/关闭/上拉全屏/下拉收起的弹簧与背景收缩与官方 demo 一致；② 转发给虚拟联系人走普通发送（不自动触发 AI 回复）；③ 转发图片/文件后新会话出现新附件消息（P2 服务端复制附件记录，不复用同一 `attachment_id`）；④ 转发到多选会话时去重与按钮计数正确；⑤ 删除类动作 `MochiToastState.showUndo` 可撤销。

### S08 朋友圈流（P2）

- **路由**：`main/moments`、`moment/{momentId}`
- **mochi 组合**：`MochiLazyLargeTitleScaffold(title = "朋友圈")` + 顶栏 `MochiBarIconButton(camera)`（发布）+ `MochiRefreshIndicator` 下拉刷新 + `MochiLoadMore`/`MochiLoadMoreEffect`；每条动态（`MochiSurface`/`MochiListCard` 承载）：
  - 头部：`MochiAvatarButton`（进主页）+ 昵称 `Text(style = headline)` + 时间 `Text(style = footnote)` + `MochiIconDropdown`（`MochiLucideIcon("ellipsis")`：删除[自己的]/复制文字）；
  - 正文：`MochiExpandableText(text = content, maxLines = 6)`；
  - 图片：§3 组合 B（1–9 图 `MochiEditableGrid(editing=false, onItemClick = lightboxState.open(key))` + `MochiLightbox`/`mochiLightboxSource`）或组合 C（`MochiCardStack` 折叠预览）；`MochiLightbox` 的 `caption` 显示作者 + `i / N`；
  - 操作行：点赞（`MochiSymbol` + `Modifier.mochiSymbolEffect` bounce）、评论（`MochiIconButton("message-circle")`）、转发（`MochiIconButton("share")` → 打开 `MochiShareSheet`）；点赞摘要 `MochiAvatarGroup`；
  - 评论预览：最多 2 条 + 「查看全部 N 条评论」`MochiButton(style = Text)` → 打开 `MochiSheet`（`MochiLazySheetScaffold(header = MochiSheetHeader("评论"))` + `MochiListSection` + 评论行 `MochiListRow(leading = MochiAvatar, title = 昵称, subtitle = 内容)` + 回复引用 `MochiListStatusChip("回复 @xx")` + `MochiLoadMore` + 底部 `MochiComposerBar(placeholder = "写评论…", onSend = ...)`，不自写输入栏）；
  - 发布入口：`MochiFloatingActionButton` 或顶栏相机按钮。
- **官方 demo 对照**：`ExpandableTextDemo.kt`、`EditableGridPage.kt`、`CardStackPage.kt`、`CarouselPage.kt`、`ShareSheetPage.kt`、`ComposerBarPage.kt`（评论输入）、`SheetPage.kt`、`ListPage.kt`、`AvatarPage.kt`、`SymbolEffectPage.kt`（点赞动效）。
- **验收点**：① 发布后回 feed 首屏出现新动态并带列表项动画（`withMochiItemAnimation`）；② 9 图宫格布局/间距/圆角与官方 `EditableGridPage` 一致；③ 点赞/取消点赞乐观更新 + `MochiSymbol` 动效对齐 `SymbolEffectPage`；④ 评论 sheet 弹出/收起与 `MochiComposerBar` 键盘避让与官方 demo 一致；⑤ 长文 `MochiExpandableText` 展开/收起动效一致；⑥ 刷新、加载更多、空态、错误重试完整；⑦ 删除动态有确认与 `showUndo`。

### S09 朋友圈发布（P2）

- **路由**：`moment/compose`
- **mochi 组合**：`MochiCompactTitleScaffold(title = "发布动态", trailing = MochiBarButton("发布"))` 或底部 `MochiLoadingButton("发布")`；正文 `MochiTextField`（多行，`placeholder = "这一刻的想法..."`，2000 字计数）；已选图片 `MochiEditableGrid`（组合 E：拖拽排序、`onItemClick` 打开 `MochiContextMenu`（预览/编辑/移除），最多 9 张；「编辑」进入 §3.1 图片编辑器，导出结果替换该位置图片）；添加图片 `MochiButton("添加图片")`（系统 Photo Picker/系统相机/系统文件选择器）；可见范围 `MochiSegmentedControl(["好友可见", "公开"])`；移除确认 `MochiContextMenu`/`MochiDialog`；提交中 `MochiLoadingButton`；失败 `MochiToast` 且草稿保留在 Room。
- **官方 demo 对照**：`EditableGridPage.kt`、`TextInputPage.kt`、`SegmentedPage.kt`、`LoadingButtonDemo.kt`、`ComposerBarPage.kt`、`DialogPage.kt`。
- **验收点**：① 空正文且无图时发布按钮禁用；② 选图 9 张后添加按钮禁用并提示；③ 拖拽排序后发布顺序与网格顺序一致（`position` 正确）；④ 上传中每张图 `MochiTaskProgressCard`/骨架进度，失败可重试/移除；⑤ 发布成功返回并刷新；⑥ 可见范围切换动效对齐官方 `SegmentedPage`；⑦ 系统选择器/相机返回后 URI 权限持久化正确。

### S10 消息页 · 联系人子页：好友 / 申请 / 群 / 资料（P2；owner 2026-12-26 合并后）

- **路由**：`main/messages?tab=contacts`（消息页「联系人」分段内）、`contacts/add`、`profile/{userId}`、`virtual-contacts`；**不占独立底部 Tab**。
- **mochi 组合**：作为「联系人」分段内容渲染在消息页标题栏与切换控件下方：`MochiSearchBar`（点开 `MochiSearchToolbar`）+ `MochiTabRow`（好友/申请/群）+ `MochiListSection` + `MochiListRow(leading = MochiAvatar, title = 昵称, subtitle = rainId, trailing = MochiListStatusChip("虚拟联系人") / 申请状态)` + `MochiSwipeRow`（接受/拒绝申请、删除好友）+ `MochiLoadMore` + `MochiEmptyState`；添加好友：`MochiSheet` + `MochiSuggestionField`（rainId/昵称实时候选）+ `MochiTextField`（验证消息）+ `MochiLoadingButton("添加")` + `MochiToast`；个人主页：`MochiLargeTitleScaffold` + `MochiFramedAvatar` + `MochiStatRow`（动态/好友）+ `MochiButton("发消息")`/`MochiButton("加好友")` + `MochiListSection`（资料、`MochiListRow("rainId", value = ...)`、`MochiPrivacyBox`）+ 虚拟联系人「控制面板」入口（仅 `is_owner=true` → `MochiListButton`）。
- **官方 demo 对照**：`ListPage.kt`、`ListEditPage.kt`、`AvatarPage.kt`、`TextInputPage.kt`（SuggestionField）、`SheetPage.kt`、`TabBarPage.kt`、`StatDemo.kt`、`RefreshPage.kt`、`ToastPage.kt`。
- **验收点**：① 联系人分段展示好友/申请/群，好友申请角标与消息页切换项一致；② 对虚拟联系人点「加好友」直接变「发消息」并 `MochiToast`「已添加，开始聊天吧」（自动通过）；③ 申请接受/拒绝滑动动效对齐官方 `ListEditPage`；④ 搜索防抖与结果含虚拟联系人标识；⑤ 个人主页墓碑态（「该用户已注销」+ 按钮禁用）；⑥ 控制面板入口仅 owner 可见；⑦ 空态/骨架/错误态齐全。

### S11 我的 / 设置（P2）

- **路由**：`main/me`、`settings`、`settings/appearance`、`settings/about`
- **mochi 组合**：`MochiLargeTitleScaffold(title = "我")` + `MochiFramedAvatar` + 昵称/rainId（`MochiListRow`）+ `MochiListStatusChip("Elite")`；`MochiListSection` 分组行：我的虚拟联系人（trailing `MochiBadge` 数量）、编辑资料、外观（`MochiListRow` → `MochiColorPickerSheet` + `MochiSelectFrame`+`MochiMiniature`）、隐私（`MochiSwitch` 后台遮罩）、通知、设备管理（`MochiListSection` + `MochiListRow` + `MochiDialog` 确认）、关于/协议（`MochiListRow` → `MochiBrowserSheet` 或 `MochiMarkdown`）、退出登录（`MochiButton(style = Destructive)` + `MochiDialog`）；`MochiGuideHost` 可选引导。
- **官方 demo 对照**：`NavBarPage.kt`、`ListPage.kt`、`ColorPickerPage.kt`、`PrivacyPage.kt`、`BrowserPage.kt`、`MarkdownPage.kt`、`DialogPage.kt`、`SwitchPage.kt`、`AvatarPage.kt`、`StatDemo.kt`。
- **验收点**：① 主题切换过渡对齐官方 `ColorPickerPage`/主题示例；② 隐私遮罩切后台生效；③ 设备移除后本机登出；④ 协议页用 `MochiBrowserSheet` 或 `MochiMarkdown` 打开；⑤ 退出登录二次确认。

### S12 虚拟联系人列表与创建/编辑（P2）

- **路由**：`virtual-contacts`、`virtual-contacts/new`、`virtual-contacts/{id}/edit`
- **mochi 组合**：列表：`MochiLazyLargeTitleScaffold(title = "我的虚拟联系人")` + `MochiListSection` + `MochiListRow(leading = MochiAvatar, title = 昵称, subtitle = tagline/「已注销」, trailing = MochiListStatusChip("运行中"/"已注销") + chevron)` + `MochiFloatingActionButton("plus")` + `MochiEmptyState` + `MochiToastHost`；非 Elite 时 FAB 隐藏/禁用并说明「Elite 用户可用」；创建/编辑：`MochiLazyCompactTitleScaffold(title = "创建虚拟联系人")` + `MochiListSection`：头像（`MochiAvatarButton` → 系统 Photo Picker，选定后 `MochiContextMenu`「编辑」进入 §3.1 图片编辑器裁剪/旋转；或 `MochiSelectFrame` 预设头像）、昵称 `MochiListTextFieldRow`、一句话介绍 `MochiListTextFieldRow`、开场白 `MochiListTextFieldRow`、人格 `MochiTextField`（多行 + 字数）、群回复模式 `MochiSegmentedControl(["仅 @ 回复", "群内都回复"])`、默认策略 `MochiListRow(trailing = MochiSwitch)` × autoReply/allowTools、底部 `MochiLoadingButton("创建")` + `MochiDialog` 确认 + `MochiToast`。
- **官方 demo 对照**：`ListPage.kt`、`TextInputPage.kt`、`SegmentedPage.kt`、`SwitchPage.kt`、`AvatarPage.kt`、`SelectFrame` 示例、`LoadingButtonDemo.kt`、`RefreshPage.kt`（EmptyState）、`DialogPage.kt`。
- **验收点**：① 非 Elite 点击创建收到 403 `elite_required` 时有明确文案；② 创建成功进入控制面板/列表；③ 编辑保存后 `MochiToast` 并刷新；④ 校验：昵称 1–32、人格必填 1–8000；⑤ 仅 owner 可进入编辑；⑥ 已注销条目只读展示。

### S13 虚拟联系人控制面板（P2，核心）

- **路由**：`virtual-contacts/{contactId}/panel?tab=overview|persona|policy|runs|memory|sandbox`
- **mochi 组合**：
  - 骨架：`MochiToolbarScaffold` + `MochiCompactTitleScaffold(title = 昵称, subtitle = rainId, leading = MochiBackButton, trailing = MochiBarIconDropdown（重启沙箱/编辑资料/删除）)` + `MochiTabRow`（6 个 Tab 横滑：概览/人格/策略/运行/记忆/沙箱）+ 内容区 `MochiLazyCompactTitleScaffold` + `MochiToastHost` + `MochiSkeleton` + `MochiPrivacyScreen`/`MochiPrivacyBox`（记忆/人格/思考日志可开启隐私遮罩）。
  - **概览**：`MochiStatRow { MochiStat(好友数), MochiStat(总 Run), MochiStat(成功率, unit = "%"), MochiStat(tokens) }` + `MochiListSection`：`MochiListRow("自动回复", trailing = MochiSwitch)`、`MochiListRow("允许工具", trailing = MochiSwitch)`、`MochiListPickerRow("群回复模式", value)` → `MochiSheet` 选择；沙箱状态行（`MochiListStatusChip`）；最近 Run 用 `MochiCardStack`（进行中/失败卡片堆叠，点卡片进 Run 详情）。
  - **人格**：`MochiTextField`（persona 编辑）+ `MochiExpandableText`（distilled_persona 只读）+ `MochiLoadingButton("人格蒸馏")`（打开 `MochiSheet`：`MochiLazySheetScaffold` 选 preview/apply，提交后 `MochiTaskProgressCard`/`MochiActivityIndicator` 轮询，结果 `MochiExpandableText` + `MochiButton("应用")` + `MochiDialog` 确认）+ 蒸馏历史 `MochiListSection` + `MochiListRow(value = 时间, trailing = MochiListStatusChip(status))`。
  - **策略**：`MochiListSection`（好友覆盖列表）`MochiListRow(leading = MochiAvatar, title = 好友昵称, subtitle = 生效策略摘要, trailing = MochiIconDropdown)` → `MochiSheet`（`MochiLazySheetScaffold` + 每项 `MochiSegmentedControl(["跟随默认","开","关"])` 或 `MochiRadioButton` + `MochiButton("保存")` + `MochiButton("移除覆盖", Destructive)`）；添加覆盖：`MochiListButton("添加好友覆盖")` → `MochiSheet` + `MochiSuggestionField` 选好友。
  - **运行与思考日志**：`MochiListSection` Run 列表（`MochiListRow(leading = MochiListStatusChip(status), title = 触发摘要, subtitle = 时间 · tokens · 耗时)` → Run 详情：`MochiChipGroup`（`thought`/`tool_call`/`tool_result`/`llm`/`error` 过滤 chips）+ `MochiLogView(lines = 事件格式化文本, followTail = follow)` + 进行中顶部 `MochiTaskProgressCard` + `MochiStatRow`（tokens/耗时）+ `MochiBarIconButton("refresh")` + `MochiEmptyState`；Run 详情可全屏 `MochiCompactTitleScaffold` 或 Large sheet）。
  - **记忆**：`MochiChipGroup`（全部/manual/impersonation/ai）+ `MochiSearchBar` + `MochiListSection`：`MochiListRow(title = 内容, trailing = MochiListStatusChip(source), onClick = 展开)` 长按 `MochiContextMenu`（复制/删除）+ `MochiLoadMore` + `MochiEmptyState` + 底部 `MochiBottomToolbar`：`MochiBarButton("新增")`（`MochiSheet`：`MochiTextField` + `MochiStepSlider` 重要度 1–5 + `MochiLoadingButton("保存")`）与 `MochiBarButton("清空", Destructive)`（`MochiSheet` 选范围：全部/manual/impersonation/ai + `MochiHoldButton("按住清空")` 二次确认 + `MochiToast`）。
  - **沙箱**：`MochiListSection`：状态行（`MochiListStatusChip`）、镜像、会话时间、空闲回收秒数；操作组 `MochiButtonGroup`（`MochiLoadingButton("启动")`、`MochiButton("停止")`、`MochiButton("重启")`）；日志区 `MochiChipGroup` stream 过滤（`pi`/`stdout`/`stderr`/`exec`/`system`）+ `MochiLogView(lines, state, followTail, modifier = Modifier.height(360.dp))` + `MochiListRow("跟随最新", trailing = MochiSwitch)`；**排障命令**：`MochiTextField`（`leading = MochiLucideIcon("terminal")`）+ `MochiLoadingButton("执行")`（超时 30s 提示），输出追加到 `MochiLogView`（exit/stdout/stderr）；危险操作 `MochiDialog` 确认。
  - **危险区**：`MochiListSection(footer = ...)` + `MochiButton(style = Destructive, "删除虚拟联系人")` → `MochiDialog`（说明：历史保留、不可恢复、控制面数据 30 天后清除）→ `MochiHoldButton` 确认 → `MochiToast` 返回列表。
  - **代发**：面板内「代发」入口 `MochiListButton("以它身份发消息")` → `MochiSheet` 选最近会话（`MochiListRow(leading = MochiAvatar)`）→ 进入 S05 代发模式。
- **官方 demo 对照**：`StatDemo.kt`、`ChartPage.kt`、`LogViewPage.kt`、`SheetPage.kt`、`ListPage.kt`、`SwitchPage.kt`、`SegmentedPage.kt`、`SliderPage.kt`、`StepperPage.kt`、`ChipPage.kt`、`CardStackPage.kt`、`ToolbarPage.kt`（`MochiKeyboardToolbar`/`MochiBottomToolbar`）、`DialogPage.kt`、`PrivacyPage.kt`、`ExpandableTextDemo.kt`、`TextInputPage.kt`、`ContextMenuPage.kt`。
- **验收点**：① 6 个 Tab 切换与滚动位置保持对齐官方 demo；② 概览开关/分段控件保存后立即生效并有 `MochiToast`；③ 人格蒸馏 preview → 结果 → apply 全流程正常（进行中 `MochiTaskProgressCard`，失败可读）；④ 思考日志 `MochiLogView` 跟随最新/暂停/流式追加与官方 `LogViewPage` 一致，筛选 chips 生效，长文本可选中复制；⑤ 记忆来源筛选、搜索、新增（重要度 slider）、单条删除、按来源清空（`MochiHoldButton`）全部可用且有确认；⑥ 沙箱启动/停止/重启状态实时刷新，日志按 stream 过滤，exec 回显 exit code/超时；⑦ 删除二次确认后列表显示「已注销」；⑧ 非 owner 抓包重放控制面请求 403 `not_virtual_owner`，UI 不崩溃；⑨ 全部控件与官方 demo 页面并排对照一致。

### S14 全局组件宿主与空/异常态（P1 起）

- `MochiToastHost`（root，成功/失败/撤销）、`MochiNotificationHost`（root，断网/重连/同步重置横幅）、`MochiDialog`（全局确认）、`MochiSheet` 宿主、`MochiBrowserSheet`（`ProvideMochiBrowserUriHandler` 根级）、`MochiGuideHost`（按路由挂）、`MochiPrivacyScreen`（根级包内容，后台遮罩）、`MochiToastState.showUndo`（撤回消息/删除动态/移除好友/删除记忆后 5 秒内可撤销）。
- **验收点**：① Toast 队列串行展示、撤销生效；② 断网横幅出现/消失不抖动；③ 隐私遮罩在最近任务/切后台截图中不泄露内容（与 `PrivacyPage.kt` 一致）；④ 返回/预测返回与 Sheet 嵌套一致（先 pop 内层路由再关 Sheet）。

### S15 图片编辑器（P2，G1 已批准：mochi 外壳 + 自写 Compose Canvas 画布）

- **路由**：`media/editor?sourceUri=...&origin=chat|moment|avatar`
- **mochi 组合**：`MochiToolbarScaffold` + `MochiTitleBar`（取消 / 撤销 / 重做 / `MochiBarButton("完成")`）+ `MochiBottomToolbar` + `MochiBarGroup`（裁剪 / 滤镜 / 涂鸦，或 `MochiSegmentedControl`）；裁剪面板：`MochiSegmentedControl`（自由/1:1/4:3/16:9）+ `MochiButton("旋转 90°")` + `MochiButton("水平翻转")` + `MochiButton("重置")`；滤镜面板：`MochiChipGroup` + `MochiChip`（滤镜预设）+ `MochiIntensitySlider`；涂鸦面板：`MochiColorPickerSheet`/预设色 `MochiChipGroup` + `MochiSlider`（粗细）+ `MochiButton("清空", Destructive)`；`MochiLoadingButton`（导出）、`MochiActivityIndicator`（解码）、`MochiDialog`（放弃确认）、`MochiToastHost`（错误）；中间预览 = `EditorCanvas`（自写 Canvas，仅此一处豁免，位于 `app/feature/media/editor/canvas/`）。
- **官方 demo 对照**：外壳控件逐项对照 `ToolbarPage.kt`、`SegmentedPage.kt`、`ChipPage.kt`、`SliderPage.kt`、`IntensitySlider` 示例、`ColorPickerPage.kt`、`DialogPage.kt`、`ToastPage.kt`、`LoadingPage.kt`；画布组件非 mochi，不参与官方对照，但配色/圆角/文字必须取自 `MochiTheme`。
- **验收点**：见 §3.1「验收点」①–⑧（与 `spec.md` §8.3 一致）；补充：仅 `editor/canvas/` 出现自写 `Canvas`，其余文件零自写可复用 Composable（CI 断言）；无第三方图片编辑库依赖；三个入口返回后消息/朋友圈/头像使用编辑后文件。

### S16 主页：AI 建议卡片（P1 壳仅空态 + P2 接通；owner 2026-12-26 新增）

- **路由**：`main/home`（底部 Tab 第 1 项，登录后默认落点）。
- **mochi 组合**：`MochiLazyLargeTitleScaffold(title = "主页")` + `rememberMochiRefreshState`/`MochiRefreshIndicator`（下拉刷新）+ 垂直排列 **5 张 `MochiListCard`**，顺序固定：① 智能日程 ② 待处理消息 ③ 今日总结 ④ 智能建议 ⑤ 智能控制。每张卡片头部 `MochiListRow(leading = { MochiListIconTile { MochiLucideIcon(icon, size = 18.dp) } }, title = 卡片名, subtitle = 状态摘要)` — **头像/标识只用 `MochiLucideIcon` + `MochiListIconTile`**（图标建议：`calendar-days` / `inbox` / `sparkles` / `lightbulb` / `sliders-horizontal`），**不得用文字/首字母头像、emoji、`MochiAvatar` 文字头像或自绘图形**；有数据态按卡使用 `MochiListRow` / `MochiStatRow`+`MochiStat` / `MochiExpandableText` / `MochiSwitch`；每卡四态：加载（卡内 `MochiSkeleton`）→ 空态（`MochiEmptyState(icon = { MochiLucideIcon(...) }, title = 空态文案, action = 可选 MochiButton)`）→ 数据态 / 错误态（卡内 `MochiButton("重试")` + `MochiToastHost`）；页面级 `MochiNotificationHost` 提示离线/刷新失败。
- **无演示数据**：P1 壳与 release 构建五卡一律只显示空态（「今天还没有日程」/「没有待处理的消息」/「今天还没有聊天记录」/「暂时没有建议」/「还没有可控制的智能功能」），**禁止**硬编码任何示例日程/消息/总结/建议；debug 可注入 loading/error 开关但不得注入假内容。
- **卡片数据（P2，零新增后端硬依赖）**：智能日程 = 规则提取今日含时间约定的消息/群公告（无则空态）；待处理消息 = 本地 Room 未读 + 被 @ + 好友申请；今日总结 = 本地真实统计（`MochiStatRow`）；智能建议 = 规则推导 ≤3 条真实建议；智能控制 = 本地设置开关（勿扰/免打扰概览）+ `GET /virtual-contacts/mine` 概览 + 创建虚拟联系人入口。
- **官方 demo 对照**：`ListPage.kt`（`MochiListCard`/`MochiListRow`/`MochiListIconTile`）、`RefreshPage.kt`（`MochiEmptyState`/`MochiSkeleton`/下拉刷新）、`StatDemo.kt`、`SwitchPage.kt`、`ButtonPage.kt`、`LoadingButtonDemo.kt`。
- **验收点**：① 底部 Tab 第 1 项为「主页」，登录后默认进入；② 固定 5 卡且顺序为 智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制，不隐藏不重排；③ 卡片头像只出现 `MochiLucideIcon`（`MochiListIconTile`），无文字头像/字母头像/emoji；④ 全新账号/离线/无数据时五卡全部为空态，代码与资源中无任何演示数据；⑤ 四态（加载/空/错误/数据）逐卡验证；⑥ P2 真实数据：待处理消息数与消息页未读/申请一致、今日总结与本地统计一致、智能控制开关生效并持久化；⑦ 下拉刷新与空态行动按钮（「去消息里看看」切到消息 Tab；「创建虚拟联系人」跳虚拟联系人列表，仅 Elite）可用；⑧ 与官方 demo 并排对照通过，默认液态玻璃下 Tab 栏显示正常。

## 5. 分享页 / 聊天页 / 群聊 / 朋友圈：官方组件直用清单（速查）

| 页面 | 直接使用的 mochi 现成组件（不得替代） | 官方 demo/文档 |
|---|---|---|
| 分享页 | `MochiShareSheet` + `MochiSharePreview` + `MochiShareContact` + `MochiShareTarget` + `MochiShareAction` + `MochiAvatar` + `mochiSheetBackdrop` | `docs/components/share-sheet.md`、`ShareSheetPage.kt` |
| 聊天页（单聊/群聊） | `MochiMessageRow`、`MochiMessageBubble`、`MochiMessagePosition`、`MochiMessageBubbleDefaults`、`withMochiItemAnimation`、`MochiComposerBar`、`MochiComposerReplyBanner`、`MochiComposerIconButton`、`MochiChipGroup`、`MochiRemovableChip`、`MochiContextMenu`、`MochiReactionBar`、`MochiEditMenu`/`MochiEditMenuItem`、`MochiTitleBar`/`MochiToolbarScaffold`、`MochiCarousel`、`MochiLightbox`、`MochiTaskProgressCard` | `docs/components/message-bubble.md`、`composer-bar.md`、`context-menu.md`、`edit-menu.md`、`toolbar.md`、`pager.md`、`spotlight.md`、`task-progress-card.md`；demo `ComposerBarPage.kt`、`MessageBubbleDemo.kt`、`ContextMenuPage.kt`、`EditMenuPage.kt`、`ToolbarPage.kt` |
| 朋友圈 | `MochiLazyLargeTitleScaffold`、`MochiExpandableText`、`MochiEditableGrid`、`MochiCardStack`、`MochiCarousel`、`MochiLightbox` + `mochiLightboxSource`、`MochiSymbol` + `mochiSymbolEffect`、`MochiSheet` + `MochiLazySheetScaffold`、`MochiComposerBar`（评论）、`MochiShareSheet`、`MochiLoadMore`、`MochiRefreshIndicator`、`MochiEmptyState`、`MochiAvatar`/`MochiAvatarGroup` | `docs/components/editable-grid.md`、`expandable-text.md`、`card-stack.md`、`pager.md`、`spotlight.md`、`symbol-effects.md`、`sheet.md`、`composer-bar.md`、`share-sheet.md`、`load-more.md`、`refresh.md`；demo `EditableGridPage.kt`、`CardStackPage.kt`、`CarouselPage.kt`、`ExpandableTextDemo.kt`、`ShareSheetPage.kt`、`SymbolEffectPage.kt` |
| 消息页（聊天列表 + 联系人切换） | `MochiLargeTitleScaffold`（标题「消息」）、标题栏下方 `MochiSegmentedControl(["聊天","联系人"])` 或 `MochiTabRow`、`MochiSearchBar`/`MochiSearchToolbar`、`MochiListSection`、`MochiSwipeRow` + `MochiSwipeAction`、`MochiListRow`、`MochiBadgedBox`/`MochiBadge`、`MochiAvatar`、`MochiMarqueeText`、`MochiRefreshIndicator`、`MochiLoadMore`、`MochiEmptyState`、`MochiSkeleton`、`MochiListDetailScaffold` | `docs/components/list.md`、`navbar.md`、`segmented.md`、`tab-row.md`、`badge.md`、`marquee-text.md`、`refresh.md`、`load-more.md`、`list-detail.md`；demo `ListPage.kt`、`ListEditPage.kt`、`RefreshPage.kt`、`SegmentedPage.kt` |
| 主页（AI 建议卡片） | `MochiLazyLargeTitleScaffold`、`MochiListCard`、`MochiListRow`、`MochiListIconTile`、`MochiLucideIcon`、`MochiEmptyState`、`MochiSkeleton`、`MochiRefreshIndicator`、`MochiStatRow`/`MochiStat`、`MochiSwitch`、`MochiButton`、`MochiExpandableText`、`MochiToastHost`、`MochiNotificationHost` | `docs/components/list.md`、`icons.md`、`refresh.md`、`stat.md`、`switch.md`、`button.md`、`expandable-text.md`、`toast.md`；demo `ListPage.kt`、`RefreshPage.kt`、`StatDemo.kt`、`SwitchPage.kt` |
| 虚拟联系人控制面板 | `MochiToolbarScaffold`、`MochiCompactTitleScaffold`、`MochiTabRow`、`MochiListSection`、`MochiListRow`、`MochiSwitch`、`MochiSegmentedControl`、`MochiChipGroup`、`MochiSlider`/`MochiStepSlider`、`MochiStatRow`/`MochiStat`、`MochiBarChart`/`MochiLineChart`、`MochiLogView`、`MochiSheet`/`MochiLazySheetScaffold`、`MochiTaskProgressCard`、`MochiCardStack`、`MochiExpandableText`、`MochiHoldButton`、`MochiDialog`、`MochiToastHost`、`MochiContextMenu`、`MochiSkeleton`、`MochiPrivacyScreen`/`MochiPrivacyBox`、`MochiKeyboardToolbar`/`MochiBottomToolbar` | `docs/components/list.md`、`switch.md`、`segmented.md`、`chip.md`、`slider.md`、`stat.md`、`chart.md`、`log-view.md`、`sheet.md`、`task-progress-card.md`、`card-stack.md`、`expandable-text.md`、`toolbar.md`、`dialog.md`、`toast.md`、`context-menu.md`、`privacy.md`、`refresh.md`；demo `LogViewPage.kt`、`StatDemo.kt`、`ChartPage.kt`、`SheetPage.kt`、`SliderPage.kt`、`ToolbarPage.kt`、`CardStackPage.kt`、`ListPage.kt` |

## 6. mochi 缺口清单与 owner 决策（2026-12-26 更新）

> 核实方式：检索 `feice11/mochi-compose` 的 `docs/components/`（55 篇组件文档）、`llms.txt` 与源码树（关键词 `crop/filter/doodle/canvas/AudioRecord/QR/video/image edit`）。结论：mochi 是 UI 组件库，不含图片编辑器、异步图片加载器、相机/录音/视频/扫码组件。

### 6.1 已决策（owner，2026-12-26）

| # | 决策 | 落地要求 |
|---|---|---|
| G1 | **方案 C**：mochi 外壳控件 + 自写 Compose Canvas 编辑画布；作为**唯一**特批豁免，严格限定 `app/feature/media/editor/canvas/`；其余 UI 仍 100% mochi，禁止第三方图片编辑库 | 见 §3.1、§4 S15、`spec.md` §8.3、`architecture.md` ADR-013；P2 实现 |
| G2 | **方案 A**：允许 Coil **仅作非 UI 图片加载基础设施**（下载/解码/缓存为 `ImageBitmap`/`Painter`），展示一律走 mochi 内容槽 | 依赖白名单仅 Coil 加载器；不得用 Coil 自带 UI 组件替代 mochi 控件；P1 引入依赖声明，P2 全量使用 |

### 6.2 缺口详情与仍待决策项（G3–G11；G1/G2 已决，见 6.1）

| # | 缺口 | 现状（核实结论） | 影响 | 选项（owner 决策） | 决策状态 / 未决时默认行为（不阻塞 P1/P2） |
|---|---|---|---|---|---|
| G1 | **App 内图片编辑（裁剪/旋转/滤镜/涂鸦）** | mochi **没有**任何图片编辑组件；仅有可复用外壳控件（`MochiToolbarScaffold`/`MochiBottomToolbar`、`MochiSheet`、`MochiSlider`/`MochiIntensitySlider`、`MochiChipGroup`、`MochiSegmentedControl`、`MochiColorPickerSheet`、`MochiLoadingButton`），没有画布/裁剪框/涂鸦手势/位图滤镜管线 | `spec.md` §8.3 图片编辑需求 | A 砍掉编辑、仅系统选择器；B 引入成熟第三方图片编辑库；**C mochi 外壳 + 自写 Compose Canvas 画布** | **已批准方案 C（2026-12-26）**：唯一特批豁免，画布/位图运算限定 `app/feature/media/editor/canvas/`；按 §3.1、S15、`spec.md` §8.3 实现 |
| G2 | **异步图片加载 / 解码缓存** | mochi `MochiProgressiveImage` 只负责「已加载 `ImageBitmap` 从模糊缩略图渐进清晰」，**不负责下载/解码**（源码注释：组件不负责下载，图片由调用方加载好再传入）；`MochiLightbox`/`MochiCarousel`/`MochiEditableGrid` 的内容槽同样需调用方提供图片 | 所有图片展示（头像、聊天图、朋友圈、Lightbox、文件缩略图） | A 允许 Coil 仅作非 UI 基础设施；B 自研下载/解码/缓存；C 仅支持本地文件 | **已批准方案 A（2026-12-26）**：Coil 只做下载/解码/缓存为 `ImageBitmap`，展示一律走 mochi 内容槽；不得用 Coil 自带 UI 组件替代 mochi 控件 |
| G3 | **相册/相机/文件选择器与附件 tray 网格** | 系统 Photo Picker / `ACTION_OPEN_DOCUMENT` / `ACTION_IMAGE_CAPTURE` 属于 Android OS 能力（系统 UI，非第三方库）。官方 demo 的 `ComposerAttachmentGrid` 是 `example` 私有组合（自写 `Row`+`clickable`+`mochiPressDeform`），**不在 Maven 发布库**；官方 `MochiComposerBar` 的 `attachmentTray` 语义允许任意内容 | 发图/发文件/发朋友圈选图 | **A（推荐）**：选择器用系统 Intent；附件 tray 用发布库组件等价组合（`MochiListSection` + `MochiListRow(leading = MochiLucideIcon("image"/"camera"/"file"))` 或 `MochiEditableGrid`）；**B**：允许直接复制 `example` 的 demo helper 代码到 app（需 owner 明确认可其属于「mochi 同项目现成代码」） | 按 A 执行 |
| G4 | **应用内相机拍摄 UI** | mochi 无相机组件 | 拍照发图 | **A（推荐）**：系统相机 Intent（系统 UI）；**B**：CameraX + 自写预览 UI（违反硬约束，不推荐） | 按 A 执行，隐藏应用内相机 |
| G5 | **语音消息录制/播放与波形** | mochi 无音频录制/波形/播放控件 | 规格外（`spec.md` §13 明确不做） | A：不做；B：系统录音机 Intent（体验差）；C：批准第三方库 | 不做，不出现入口 |
| G6 | **视频消息 / 视频播放器** | mochi 无视频播放组件（`MochiWebPreviewCard` 仅网页） | 规格外（朋友圈不含视频、消息仅文字/图片/文件） | A：不做；B：批准第三方播放器库（Media3 + 自写控制条仍需特批） | 不做 |
| G7 | **二维码生成/扫描** | mochi 无 QR 组件 | 加好友/群/分享用 rainId 搜索与 `MochiShareSheet` 分享卡片即可 | A：不做扫码加好友；B：批准第三方 QR 库并限定 UI | 不做 |
| G8 | **文件/PDF/Office 内嵌预览** | mochi 无文档预览组件；`MochiBrowserSheet` 仅网页 | 文件消息仅显示 `MochiTaskProgressCard` 元信息 + 下载 | A（推荐）：下载后调用系统「打开方式」；B：内嵌预览需第三方库（待批） | 按 A |
| G9 | **地图/位置分享** | mochi 无地图组件 | 规格外 | 不做 | 不做 |
| G10 | **Compose Foundation 布局原语边界** | 任何真实页面都需要在 mochi slot 内用 `Box/Row/Column/LazyColumn/Image` 摆放 mochi 组件/图片 | 全部页面 | **A（推荐）**：确认「布局原语 + `Image` 承载」不属于自写 UI 组件；**B**：零排布（不现实） | 按 A 执行，CI 仅拦截其它 UI 库与自写可复用控件 |
| G11 | **应用内权限引导 UI** | Android 系统权限弹窗为 OS 组件；说明可用 `MochiDialog`/`MochiTipPopover` | 通知权限（P3 推送时） | A（推荐）：系统弹窗 + mochi 说明卡 | 按 A |

> 决策状态（2026-12-26）：G1 = 方案 C、G2 = Coil（非 UI 基础设施）**已获 owner 批准**；**G3/G4/G10 与 G5–G9/G11 仍待 owner 确认**（见 `roadmap.md` §8），未确认期间按「未决策时默认行为」列执行（不阻塞 P1），确认结果回写本节、`spec.md` §14 与 `roadmap.md`。

## 7. 实现顺序与每屏验收（P1 → P2）

### P1（Android 壳 + 组件 Showcase，可装 APK）

| 顺序 | 内容 | 依赖/说明 | 出口验收 |
|---|---|---|---|
| P1-1 | 接入基线：Gradle、`MochiTheme` 根、**默认液态玻璃**（`materials = mochiGlassMaterials(...)`；仅模拟器 SwiftShader 不可用时 `core/ui` 一处运行时回退并打日志；debug `BuildConfig` 可强制 auto/on/off）、`mochi-nav-typed` 导航、根宿主（Toast/Notification/Privacy/Browser/TextToolbar）、UI 策略脚本（白名单：`editor/canvas/` 与 Coil 依赖） | 参照 `MochiAppStarter.kt` 与 `docs/guide/theme.md`/`compatibility.md`；CI 拦截 material3/material.icons | `./gradlew :app:assembleDebug` 成功；`lint` 0 error；APK 可装；真机 demo 页演示液态玻璃生效、模拟器 SwiftShader 回退日志可见 |
| P1-2 | Showcase 基础：Navigation、Lists、Actions、Input、Feedback、Sheets | 每组件照官方 demo 页复刻 demo 区块 | 每组件可交互 demo；并排对照官方 demo APK 截图一致 |
| P1-3 | Showcase 进阶：Values、Menus、Pickers、Display、Graphics、内容过渡与动效 | 含 `MochiLightbox`/`MochiCarousel`/`MochiEditableGrid`/`MochiCardStack`/`MochiShareSheet`/`MochiLogView`/`MochiChart`/`MochiPrivacy`/`MochiSymbol` | 同上；覆盖清单打勾 ≥ 100%；API 23–28 模拟器玻璃回退正常 |
| P1-4 | 主壳：`MochiTabScaffold` 四 Tab（**主页 / 消息 / 朋友圈 / 我的**）+ 占位内容 + 角标 + 宽屏 NavigationRail；消息页标题栏下方切换控件（`MochiSegmentedControl(["聊天","联系人"])`） | 无网络依赖；**无演示数据**：主页五卡仅空态、消息页/联系人仅空态壳 | 底部 4 Tab 顺序正确、默认落「主页」；切换/角标/双击回顶/宽屏切换与官方 `TabBarPage` 一致；消息页切换控件在 聊天/联系人 间切换且状态保留；主页五卡按 S16 空态呈现（无假数据） |
| P1-5 | 静态页壳：登录/注册、主页（S16 五卡仅空态）、消息页（聊天列表空态/骨架 + 联系人空态壳）、聊天页（mock 3 条文本消息 + `MochiComposerBar` 可输入）、我的/设置 | 复用 showcase 验证过的组合；示例消息仅作为本地 mock 交互演示，**不得进入主页五卡** | 逐屏与官方 demo 并排对照通过（含液态玻璃默认效果）；录屏留档；`lint` 通过；APK 上传 artifact |

### P2（接通业务 + 虚拟联系人控制面板）

| 顺序 | 页面/能力 | 关键接口/数据 | 出口验收 |
|---|---|---|---|
| P2-1 | 认证与根数据：登录/注册/刷新、bootstrap/events、Outbox | `/auth/*`、`/me`、`/sync/*` | 登录/刷新/登出、断网重连、缓存优先渲染；S02 验收点全过 |
| P2-1b | 主页五卡真实数据（S16；规则聚合，零新增后端硬依赖，无演示数据） | 本地 Room + `/sync/*`、`/conversations`、`/friends/requests`、`/virtual-contacts/mine` | S16 验收点全过；五卡四态与空态行动可用；release 无任何演示数据 |
| P2-2 | 消息页（聊天/联系人切换）+ 会话列表 + 单聊（文字/图片/文件/系统/已读/撤回/多图）；接入 Coil（G2 已批准，仅非 UI 基础设施） | `/conversations/*`、`/messages`、`/media/*`、`/friends/*` | S04、S05、S10 验收点全过；图片加载全部走 mochi 内容槽 |
| P2-2b | 图片编辑器（G1 已批准方案 C：mochi 外壳 + 自写 Compose Canvas 画布：裁剪/旋转/翻转/滤镜/涂鸦/导出） | 客户端本地（`EditorCanvas` + `EditorBitmapOps`），产出走 `/media/uploads` | S15 与 §3.1 验收点全过；聊天/朋友圈/头像三个入口可用；CI 豁免白名单仅 `editor/canvas/`；外壳控件对照官方 demo 一致 |
| P2-3 | 通讯录/好友/资料页 + 自动通过 | `/friends/*`、`/users/*` | S10 验收点全过（虚拟联系人自动通过） |
| P2-4 | 群聊 + 群设置/@提及 + 群成员管理 | `/groups/*` | S06 验收点全过 |
| P2-5 | 分享页（`MochiShareSheet`）与转发 | 复用 `/messages`（服务端复制附件记录） | S07 验收点全过；与官方 `ShareSheetPage` 逐项一致 |
| P2-6 | 朋友圈流/发布/评论/点赞 | `/moments/*` | S08、S09 验收点全过 |
| P2-7 | 虚拟联系人：创建/编辑、列表、控制面板（概览/人格/策略/运行日志/记忆/沙箱/代发/删除） | `/virtual-contacts/*` | S12、S13 验收点全过；非 owner 403 场景 UI 正确；沙箱 exec/日志可见；Run 进行中实时刷新 |
| P2-8 | 设置/隐私/外观/关于 + 全局空态异常态 | `/me/devices`、`/me/password` | S11、S14 验收点全过 |
| P2-9 | P2 总验收 | 全部 | 每屏「官方 demo 并排对照记录」+ spec 验收勾选 + lint + 真机/模拟器 APK；未关闭项转入 P3 |

## 8. 验收方法与质量门禁（对齐官方 demo）

1. **并排对照**：每屏准备同一数据场景下的两张截图/两段 10 秒录屏——官方 demo APK 对应页面 vs ZakChat 实现；在 P3 逐屏走查表登记（屏 → 官方 demo 文件/页面 → 差异 → 结论）。差异只允许数据/文案与品牌色（种子色）不同。
2. **动效对照**：重点页（S05 聊天、S07 分享、S08 朋友圈、S13 控制面板、S03/S04 主壳与消息页切换）录屏 60fps 对比：转场 morph、长按菜单弹簧、Sheet 拖拽、Lightbox 缩放、Tab 切换/重选、列表项增删动画、**默认液态玻璃**（折射/高光/合并动画与滚动边缘模糊；模拟器 SwiftShader 不可用时的运行时回退）；`LocalMochiReduceMotion = true` 时全部退化为无动画直切（对齐官方）。
3. **完成度清单**：每屏核对空态/加载（`MochiSkeleton`）/错误（`MochiToast` 或 `MochiNotificationHost`）/撤销（`showUndo`）/长按/无障碍（`contentDescription`、44dp 最小点击区、读屏顺序）/深色浅色/竖横屏/平板；**主页 S16 专项**：固定五卡顺序、每卡四态、图标头像（`MochiLucideIcon`+`MochiListIconTile`）、无演示数据；**消息页 S04 专项**：标题栏下切换控件 聊天/联系人、状态保留、申请角标。
4. **静态门禁**：`./gradlew :app:lint`（含 mochi `Mochi*` lint）0 error；grep 检查无 `androidx.compose.material3`、`androidx.compose.material.icons`、白名单外 UI 库 import；新增可复用 Composable 必须先过 §6 缺口决策（未获批不得合入）；**唯一豁免白名单**为 `app/feature/media/editor/canvas/`（G1 图片编辑器画布），其它路径检测到自写可复用 `@Composable` 控件即失败；Coil 仅允许作为图片加载基础设施（G2），不得用其 UI 组件替代 mochi 控件；液态玻璃默认开启且仅允许 `core/ui` 一处做 SwiftShader 运行时回退（grep 禁止页面内出现 `MochiMaterials()`/玻璃分支；release 不提供关闭开关）。
5. **真机矩阵**：至少覆盖 Android 6（API 23，旧系统回退）、Android 10–11（GLSL）、Android 13+（AGSL/Liquid Glass）；**真机默认液态玻璃开启**；模拟器矩阵需明确包含 SwiftShader 场景并验证启动时自动回退且日志有记录；每屏至少 1 台真机 + 1 台模拟器通过。
6. **官方参考索引**：`README.md`（Components 表、模块清单）、`llms.txt`、`docs/components/*.md`（55 篇）、`docs/guide/application-integration.md`、`docs/guide/compatibility.md`、`docs/guide/theme.md`（Materials: liquid glass and scroll edge）、`docs/guide/navigation.md`、`docs/guide/typed-navigation.md`、`docs/guide/content-transitions.md`、`docs/guide/effects.md`、`docs/guide/lint.md`、`example/src/main/java/ui/feice/mochi/starter/MochiAppStarter.kt`、`example/src/commonMain/kotlin/ui/feice/mochi/demo/pages/*.kt`、`mochi-showcase/index.html`、Releases 官方 demo APK。
