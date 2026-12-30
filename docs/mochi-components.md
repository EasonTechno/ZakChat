# ZakChat × mochi-compose 组件映射与逐屏验收（P0）

> 状态：Draft v1.1（2026-12-29，WP-6 按 0.1.7 实现与 gap 报告回写；§9 为实际接入组件与实现现状）｜mochi-compose 版本：`0.7.1`（Maven `io.github.feice11:mochi-compose:0.7.1`，Apache-2.0）（README 与 `docs/` 已通过 `gh api repos/feice11/mochi-compose` 核对）
> 关联：[spec.md](spec.md)、[architecture.md](architecture.md)、[roadmap.md](roadmap.md)、[openapi.yaml](openapi.yaml)
>
> 官方参考根路径（下文文档路径均相对于该仓库）：`https://github.com/feice11/mochi-compose/blob/main/`；官方 demo = `{repo}/example/`（Android/desktop 示例工程，`example/src/commonMain/kotlin/ui/feice/mochi/demo/pages/*.kt`）、`{repo}/mochi-showcase/`（Web showcase）、以及 GitHub Releases 的官方 demo APK；快速索引 `{repo}/llms.txt`；App 起步模板 `{repo}/example/src/main/java/ui/feice/mochi/starter/MochiAppStarter.kt`。

## 0. 两条 owner 硬约束（不可协商）

### 约束 A：100% mochi 现成组件（不自写、不用别的 UI 库）

- ZakChat 的所有 UI 必须完全来自 mochi 官方发布物：`io.github.feice11:mochi-compose:0.7.1` 及其同项目官方模块（`mochi-icons`、`mochi-nav-typed`、`mochi-navigation3`、`mochi-markdown`；`mochi-ios`/`mochi-nothing` 仅作可选外观主题；`mochi-material3` 仅迁移桥接、本项目不使用）。
- **禁止**：`androidx.compose.material3.*` 控件、`androidx.compose.material.icons.*`、任何其它第三方 UI 组件库（如 Accompanist、第三方输入/列表/弹窗库）；**禁止自写可复用 UI 组件、自绘控件、自定义图标路径**。
- **图标**只用 `MochiLucideIcon`（`mochi-icons`）；**形状**只用 `MochiRoundedRectangle` / `MochiCapsule` / `MochiTheme.shapes`；**文字样式/颜色/间距**只用 `MochiTheme.textStyles`、`MochiTheme.colorScheme`、`MochiDefaults.*`；**Web 内容**只用 `MochiBrowserSheet`（禁止自建 WebView）。
- **owner 边界（2026-12-26；0.1.6/0.1.7 回写）**：
  - **G1 图片编辑：已于 0.1.6 整体移除**（历史方案 C：mochi 外壳 + 自写 Compose Canvas，仅 `editor/canvas/` 曾获特批）。当前 `app/src/main` 无 editor 路由/源码/Canvas 豁免，选图走系统 Photo Picker/相机后直接压缩上传；是否恢复由 owner OD-02 决定（未决定前不实现/无入口）。详见 §3.1、§6.1。
  - **G2 图片加载 = 允许 Coil，仅作非 UI 基础设施**：只做下载/解码/缓存为 `ImageBitmap`（或 `Painter`），展示一律走 mochi 内容槽；不得用 Coil 自带 UI 组件替代任何 mochi 控件。详见 §6.1。
- 允许的边界（**G10 仍待 owner 最终确认**，P1 期间按本行默认执行）：Compose 布局原语（`Box`/`Row`/`Column`/`LazyColumn`/`Spacer`/`Modifier`）与 `Image` 仅作为 mochi 提供的 scaffold/slot 内部的排布与图片承载手段；任何可见的可复用控件/样式必须来自 mochi。凡 mochi 无对应组件的功能 → 一律进入 **§6「mochi 缺口」**，由 owner 决策，**不得默认自写组件实现**，在决策前不实现或改用系统能力（系统 Photo Picker / 系统文件选择器 / 系统相机 / 系统分享面板，属于 OS 能力而非 UI 库）。
- **默认液态玻璃（owner 2026-12-26）**：根 `MochiTheme(materials = mochiGlassMaterials(...))` 默认启用液态玻璃（按官方 demo 的 bar/control/menu/alert/sheet 效果）；**仅当运行时检测到模拟器 SwiftShader（软件 GL）不可用时**在启动阶段回退为非玻璃材质（`MochiMaterials()`），**真机始终保持液态玻璃**；回退判断集中在 `core/ui` 一处（读取 `Build.FINGERPRINT`/`Build.HARDWARE` + `GL_RENDERER` 字符串，命中 `SwiftShader` 才回退并打日志），页面/组件内不得出现外观或玻璃分支。官方依据：`docs/guide/theme.md`（Materials: liquid glass and scroll edge）、`docs/guide/compatibility.md`、`MochiGraphics`；注意 `theme.md` 提示液态玻璃每帧采样 backdrop 更耗电，但 owner 明确默认开启，不做用户开关（调试可用 `BuildConfig` 覆盖，release 不暴露）。
- **导航结构（owner 2026-12-26；0.1.7 实现回写）**：底部 4 Tab = **主页 / 消息 / 朋友圈 / 我的**；主页为可重排卡片堆叠 `HomeCardDeck`（S16：顶卡+4 张后叠、划动轮转/点开展开/右上角排序 Sheet 持久化；默认五卡 智能日程/待处理消息/今日总结/智能建议/智能控制；全空态兜底、无演示数据、头像只用 `MochiLucideIcon`+`MochiListIconTile`）；「消息」页（S04）= 聊天 + 联系人合并，**标题栏右上角**紧凑 `MochiSegmentedControl(["聊天","联系人"])` 切换（`MessagesTab.kt:120-142`，`width=132dp`/高 30dp；不再用标题栏下方宽 segmented）；不再有独立「通讯录」底部 Tab。
- CI 静态门禁：`app/src/main` 中出现 `androidx.compose.material3`、`androidx.compose.material.icons` 或白名单外的 UI 库依赖即失败（依赖白名单仅 Coil 图片加载基础设施，见 G2）；**G1 图片编辑器已移除，无自写 Canvas 路径白名单**（`qa/check_ui_policy.sh` 断言 app/src 无 editor 源码/路由/引用）；`./gradlew :app:lint` 必须通过 mochi Lint（`Mochi*` 规则见 `docs/guide/lint.md`）。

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
| Navigation | `MochiTabRow` | `components/tab-row.md` | 控制面板 7 Tab（**策略/人格/代发/好友/记忆/日志/沙箱**）；聊天列表筛选（全部/未读/群）；「消息」页切换实际用紧凑 `MochiSegmentedControl` 放在**标题栏右上角** | P1/P2 |
| Navigation | `MochiSidebarLayout`、`MochiSidebarState`、`MochiSidebarItem`、`MochiSidebarSectionHeader`、`MochiSidebarHeader`、`MochiSidebarProfileRow` | `components/sidebar.md` | 平板/横屏宽屏导航（会话列表 + 聊天详情 / 控制面板分区） | P1/P2 |
| Navigation | `MochiNavigationRail`（及 `MochiNavigationRailItem`、`MochiNavigationRailDefaults`） | `components/navigation-rail.md` | 宽屏根导航（由 `MochiTabScaffold` 自动切换，showcase 需验证） | P1 |
| Navigation | `MochiListDetailScaffold`、`MochiListDetailDefaults` | `components/list-detail.md` | ≥840dp：会话列表 + 当前聊天；通讯录 + 联系人资料；虚拟联系人列表 + 控制面板 | P1/P2 |
| Navigation | `MochiGuideHost`、`MochiGuideStep`、`Modifier.mochiGuideAnchor` | `components/guide-host.md` | 首次进入聊天页/控制面板的引导（「长按消息回复」「这里进入控制面板」「代发入口」） | P1 |
| Navigation | `MochiToolbarScaffold`、`MochiBottomToolbar`、`MochiFloatingToolbar`、`MochiSelectionToolbar`、`MochiSearchToolbar`、`MochiKeyboardToolbar`、`MochiBarGroup`、`MochiBarGroupItem`、`MochiBarGroupDropdownItem`、`MochiBarButton`、`MochiBarIconButton`、`MochiBarIconDropdown`、`MochiBackButton`、`MochiHoldButton`、`MochiFloatingActionButton` | `components/toolbar.md`、`components/button.md` | 聊天页顶栏/底栏；多选转发 `MochiSelectionToolbar`；搜索 `MochiSearchToolbar`；沙箱 exec 命令输入 `MochiKeyboardToolbar`；删除/清空 `MochiHoldButton` | P1/P2 |
| Lists | `MochiListSection`、`MochiListCard`、`MochiListRow`、`MochiListButton`、`MochiSwipeRow`、`MochiSwipeAction`、`MochiListDisclosure`、`MochiListSliderRow`、`MochiListStatusChip`、`MochiListIconTile`、`MochiSelectableRow`、`MochiIndexBar` | `components/list.md` | 会话列表、**主页 `HomeCardDeck` 卡片（`MochiListCard` + `MochiListRow` + `MochiListIconTile` + `MochiEmptyState` + 排序 Sheet）**、通讯录/好友/群成员、设置页、控制面板各区块（策略/好友/记忆/日志/沙箱）、记忆/策略列表 | P1/P2 |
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
| Values | `MochiIntensitySlider` | `components/intensity-slider.md` | showcase；图片编辑器已于 0.1.6 移除（G1，无滤镜强度入口） | P1 |
| Values | `MochiStepper` | `components/stepper.md` | 设置页数值项（图片压缩长边、最大工具轮次展示）；showcase | P1 |
| Input | `MochiTextField`、`MochiInlineTextField`、`MochiListTextFieldRow`、`MochiCodeField`、`MochiListFormRow` | `components/textfield.md` | 登录（`secure=true`）、昵称/签名、人格编辑、群公告/群昵称、评论、发消息输入、zakId 搜索 | P1/P2 |
| Input | `MochiIntField`、`MochiKeypad` | `components/int-field.md` | showcase；设置数值项；`MochiKeypad` 预留应用锁（P2 不启用） | P1 |
| Input | `MochiSuggestionField` | `components/suggestion-field.md` | 搜索建议、添加好友（zakId/昵称候选）、@ 提及候选、按好友选择策略覆盖 | P1/P2 |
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
| Pickers | `MochiColorPickerSheet`、`MochiColorWell`、`MochiSeedPalette`、`MochiSeedPaletteDefaults` | `components/color-picker.md` | 设置页主题种子色选择（`MochiColorPickerSheet`）；图片编辑器已于 0.1.6 移除（G1） | P1/P2 |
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
| Graphics | `Modifier.mochiPrivacy`、`MochiPrivacyBox`、`MochiPrivacyScreen`、`MochiPrivacyStyle`、`MochiPrivacyDefaults` | `components/privacy.md` | 切后台隐藏聊天/人格/记忆内容（`MochiPrivacyScreen`）、记忆/人格/zakId 掩码（`MochiPrivacyBox`） | P1/P2 |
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

### 3.1 图片编辑器（G1：0.1.6 已整体移除，本节作废）

- **现状**：0.1.6 起 App 内图片编辑整体移除——无 `editor`/`ImageEditorScreen` 源码、无 `editor/canvas/` 自写 Canvas 豁免、无编辑入口；聊天/朋友圈/头像选图均走系统 Photo Picker/相机 → 压缩上传。`qa/check_ui_policy.sh` 断言 app/src 无 editor 源码/路由/引用。
- **历史**：0.1.0–0.1.5 曾按 owner 2026-12-26「方案 C（mochi 外壳 + 自写 Compose Canvas）」实现（旧表见 git 历史）；0.1.6 移除后不再作为实现/验收基线，旧版组件映射与 S15 验收点全部作废。
- **是否恢复**：owner OD-02 待决；未批准前不实现、无入口、无半成品；若批准需重新评审 mochi 约束并另立验收。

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
- **mochi 组合**：`MochiLargeTitleScaffold(title = "ZakChat")` + `MochiListSection`（表单）内 `MochiListTextFieldRow`（用户名/zakId、密码 `MochiTextField(secure = true)`、昵称）+ `MochiLoadingButton`（登录/注册）+ `MochiButton(style = Text)`（切换注册）+ `MochiToastHost`（错误提示）+ `MochiPrivacyScreen`（后台遮罩）。
- **官方 demo 对照**：`TextInputPage.kt`、`LoadingButtonDemo.kt`、`ToastPage.kt`；起步参考 `MochiAppStarter.kt`。
- **验收点**：P1 静态可交互壳，视觉/动效对齐官方 demo；P2 真实接口：错误码映射（`invalid_credentials`、`virtual_login_forbidden`、`username_taken`、`rate_limited`），提交中 `MochiLoadingButton` 禁用防连点，刷新失败跳回并 `MochiToast` 提示，未输入时按钮禁用，键盘避让与 IME 动作正确，无障碍标签完整。

### S03 主壳与底部导航（P1 壳 + P2 接通；owner 2026-12-26 调整）

- **路由**：`main/home`、`main/messages`、`main/moments`、`main/me`（`MochiTabScaffold` 内嵌）；底部 Tab 固定 4 个：**主页 / 消息 / 朋友圈 / 我的**（不再有独立「通讯录」Tab）。
- **mochi 组合**：`MochiTabScaffold(items = [MochiTabItem("主页", ...home), MochiTabItem("消息", ...message-circle), MochiTabItem("朋友圈", ...aperture/users), MochiTabItem("我的", ...user)])` + `MochiBadgedBox`/`MochiBadge`（「消息」Tab 未读总数 + 好友申请数）+ `rememberMochiTabScaffoldState()` + `MochiTabReselectHandler`（双击回顶/刷新）+ `MochiNavHost` 嵌套 + `MochiNotificationHost`（断网/同步异常横幅）+ `MochiToastHost` 根级；根 `MochiTheme(materials = mochiGlassMaterials(...))` 使 Tab 栏默认呈现液态玻璃。
- **官方 demo 对照**：`TabBarPage.kt`、`MochiAppStarter.kt` 根接线、`NavigationRailPage.kt`（≥600dp 自动切换，4 项）、`WideScreenPage.kt`；液态玻璃 Tab 栏对照官方 demo 主题/材质页（`docs/guide/theme.md`）。
- **验收点**：P1 底部 4 Tab（主页/消息/朋友圈/我的）可切换、选中态/液态玻璃与动效对齐官方 demo、角标无数据时隐藏；登录后默认进入「主页」；P2 未读数与本地缓存同步、切 Tab 保留各自滚动位置、平板/横屏自动 NavigationRail、预测返回正确；主页内容见 S16、消息页见 S04。

### S04 消息页：聊天 / 联系人切换 + 会话列表（P1 壳 + P2 接通；0.1.7 实现回写）

- **路由**：`main/messages?tab=chats|contacts`（默认 `chats`）；`contacts/add`、`profile/{userId}` 仍为独立路由。
- **页面结构（实际）**：`MochiLazyCompactTitleScaffold(title = "消息", subtitle = "N 个会话" / "N 位好友 / N 个群聊", actions = { MochiSegmentedControl(["聊天","联系人"], selectedIndex = page, width = 132.dp, behavior = height 30.dp) })`——**切换控件在标题栏右上角**（`MessagesTab.kt:120-142`）；下方首项为 `MochiSearchBar`（聊天占位「搜索会话或消息」/联系人占位「搜索好友或群聊」）；右下角悬浮 `MochiFloatingActionButton`（发起聊天/添加好友）；两子页各自 `LazyListState` 保留滚动与搜索词。
- **聊天子页 mochi 组合**：`MochiSearchBar` + `MochiListSection` + 会话行（`MochiAvatarFor`、`MochiBadge` 未读、`MochiListStatusChip` 置顶等、`Modifier.mochiEditMenu` 长按置顶/静音/已读/删除）+ `MochiSheet` 发起聊天 + `MochiEmptyState` + 下拉刷新；未读/静音/置顶状态真实来自本地缓存+同步。
- **联系人子页**：`chatListItems`/`contactsListItems`（`ContactsTab.kt`）；普通联系人与虚拟联系人合并为同构 `ContactBookEntry`、同字母分组（`MochiIndexBar` 字母筛选）、同 `MochiEditMenu`（发消息/删除）；含好友申请、群聊列表、添加好友 Sheet（输入 `virtual` 进入隐藏创建向导）；无虚拟联系人标签/分区/专属文案。
- **官方 demo 对照**：`ListPage.kt`、`IndexBarPage.kt`、`ListEditPage.kt`、`RefreshPage.kt`、`SegmentedPage.kt`、`SheetPage.kt`、`AvatarPage.kt`。
- **验收点**：① 标题栏**右上角**切换控件在 聊天/联系人 间切换，默认「聊天」，两子页滚动位置/搜索词不丢；② 好友申请入口/角标联动；③ 置顶排序（置顶优先→`last_message_at DESC`）与长按操作动效对齐官方 demo；④ 未读 `MochiBadge` 显示与清零；⑤ 虚拟联系人会话/联系人无 AI 标签/无专属文案；⑥ 墓碑会话不可发送标识；⑦ 断网显示缓存 + `MochiNotificationHost`；⑧ 空态/骨架/加载更多/错误重试齐全；⑨ ≥840dp 用 `MochiListDetailScaffold` 双栏（左：消息页含右上角切换；右：当前会话或联系人资料）。

### S05 单聊（P2；0.1.7 实现回写）

- **路由**：`chat/{conversationId}`
- **mochi 组合**：`MochiToolbarScaffold` + `MochiTitleBar`（`leading = ChatHeaderAvatar` 单击进资料页；标题：对方昵称；副标题：普通好友/虚拟联系人统一「好友」（或备注）——**不显示「虚拟联系人/AI」标签**；`trailing` 多选/信息/更多）；消息区 `LazyColumn(reverseLayout = true)` + `withMochiItemAnimation()` + `MochiMessageRow(outgoing, position, status)` + `MochiMessagePosition.of(...)` + `MochiMessageBubble`；对方文本可用 `MochiBlurRevealText`；长按 `MochiContextMenu(preview = …)` + 菜单（复制/引用/转发/撤回/删除，图片预览→灯箱、链接→`MochiWebPreviewCard`/内置浏览器、文本预览卡）；转发用官方 `MochiShareSheet`；多选用 `MochiSelectionToolbar`；`MochiComposerBar`（`attachmentsRow` `MochiChipGroup`+`MochiRemovableChip`、`attachmentTray` = `MochiListSection`+`MochiListRow`（相册/图片/拍摄/文件））；选图/拍摄后直接压缩导入附件（**无图片编辑，G1 0.1.6 移除**）；群/单聊共用。
- **代发模式（仅 owner，0.1.7 现状）**：聊天页未加独立「控制面板」入口（入口=资料页头像五连击+口令）；面板「代发」Tab 选择好友进入 POV 会话；0.1.7 代发仅支持文字（`ChatScreen.kt:467-491` 弹「目前仅支持文字消息」），无「以 XX 身份发言」横幅/退出；VC-02/VC-03 交付后由 WP-2/5 补齐图片/文件/群聊/横幅/退出（见 `spec.md` §10.2 与 `docs/walkthrough/wp/wp-5-virtual.md`）。
- **其他（0.1.7 回写）**：虚拟联系人未回复时显示状态条「自动回复已关闭（策略 auto_reply=false）」/「服务端未返回回复：AI 运行时未配置或暂不可用（按服务端策略跳过）」；本地规则引擎假回复已移除；墓碑对方输入禁用提示中性（「该用户已注销」）。
- **官方 demo 对照**：`ComposerBarPage.kt`（主对照）、`MessageBubbleDemo.kt`、`ContextMenuPage.kt`、`EditMenuPage.kt`、`CarouselPage.kt`、`ShareSheetPage.kt`、`ToastPage.kt`。
- **验收点**：① 乐观气泡 <100ms 出现，状态动画对齐官方 `MessageBubbleDemo`；② 连续消息圆角/间距正确；③ 长按菜单与预览/Card/灯箱/浏览器对齐官方 demo；④ 回复横幅、附件 chips、tray 展开/收起一致；⑤ 图片 `MochiLightbox`、多图 Carousel/宫格正常（§3）；⑥ 文件上传/下载进度（MSG-03 交付后）正确；⑦ 键盘避让、顶部淡出；⑧ 空会话正常；⑨ 墓碑禁用（中性文案）；⑩ 代发 POV 消息与普通气泡一致，owner 退出后无残留提示；普通界面无虚拟专属文案。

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
- **mochi 组合**：`MochiCompactTitleScaffold(title = "发布动态", trailing = MochiBarButton("发布"))` 或底部 `MochiLoadingButton("发布")`；正文 `MochiTextField`（多行，`placeholder = "这一刻的想法..."`，2000 字计数）；已选图片 `MochiEditableGrid`（组合 E：拖拽排序、`onItemClick` 打开 `MochiContextMenu`（预览/移除），最多 9 张；**G1 图片编辑已于 0.1.6 移除，无「编辑」入口**）；添加图片 `MochiButton("添加图片")`（系统 Photo Picker/系统相机/系统文件选择器）；可见范围 `MochiSegmentedControl(["好友可见", "公开"])`；移除确认 `MochiContextMenu`/`MochiDialog`；提交中 `MochiLoadingButton`；失败 `MochiToast` 且草稿保留在 Room。
- **官方 demo 对照**：`EditableGridPage.kt`、`TextInputPage.kt`、`SegmentedPage.kt`、`LoadingButtonDemo.kt`、`ComposerBarPage.kt`、`DialogPage.kt`。
- **验收点**：① 空正文且无图时发布按钮禁用；② 选图 9 张后添加按钮禁用并提示；③ 拖拽排序后发布顺序与网格顺序一致（`position` 正确）；④ 上传中每张图 `MochiTaskProgressCard`/骨架进度，失败可重试/移除；⑤ 发布成功返回并刷新；⑥ 可见范围切换动效对齐官方 `SegmentedPage`；⑦ 系统选择器/相机返回后 URI 权限持久化正确。

### S10 消息页 · 联系人子页：好友 / 申请 / 群 / 资料（P2；0.1.7 实现回写）

- **路由**：`main/messages?tab=contacts`（消息页「联系人」分段内）、`contacts/requests`、`group/{id}/settings`、`profile/{userId}`、`virtual/{userId}`（资料页）；**不占独立底部 Tab**。
- **mochi 组合（实际）**：作为「联系人」分段内容渲染在 `MochiSearchBar` 下方：`MochiListSection` + 行（`MochiAvatarFor`、昵称/备注、`MochiListStatusChip` 申请状态）+ `MochiEditMenu`（发消息/删除好友；申请接受/拒绝）+ `MochiIndexBar`（字母筛选）+ `MochiEmptyState` + 下拉刷新；新的朋友 `FriendRequestsScreen`（`MochiLazyCompactTitleScaffold`、`MochiListSection`、`MochiSheet`+`MochiListTextFieldRow`、`MochiLoadingButton`、`MochiListStatusChip("自动通过")`）；添加好友 Sheet：`MochiListTextFieldRow("好友 ID")` + 验证消息 + `MochiLoadingButton("发送申请")`；**输入 `virtual`（trim/大小写不敏感）→ 隐藏「新建联系人」向导**（`VirtualContactCreateScreen`）；普通好友资料页 `ContactProfileScreen`（`MochiLazyCompactTitleScaffold`、`MochiAvatarFor`、`MochiListSection`、`MochiSheet` 编辑、删除确认）；虚拟联系人资料页 `VirtualContactProfileScreen` 与普通资料页同构（头像/昵称/备注/简介/添加时间/发消息/删除好友），**无「控制面板」按钮、无虚拟标签**，**3 秒内连续轻点头像 5 次 → 全屏口令 → 控制面板**。
- **官方 demo 对照**：`ListPage.kt`、`ListEditPage.kt`、`AvatarPage.kt`、`TextInputPage.kt`、`SheetPage.kt`、`IndexBarPage.kt`、`RefreshPage.kt`、`ToastPage.kt`、`DialogPage.kt`。
- **验收点**：① 联系人分段展示好友/申请/群，申请入口与申请页一致；② 搜索按昵称/ZakID 过滤，普通/虚拟联系人同构无差异；③ 长按/滑动操作对齐官方 `ListEditPage`；④ 资料页墓碑态（「该用户已注销」+ 按钮禁用）；⑤ 虚拟联系人资料页无控制面板按钮/无专属文案，五连击头像+口令进入面板（仅 owner）；非 owner 无入口；⑥ 空态/骨架/错误态齐全；⑦ 无演示数据；⑧ 现有基线：无备注编辑/黑名单/分组（REL-01/02/03/05/06 由 WP-3 按验收补齐）。

### S11 我的 / 设置（P2；0.1.7 实现回写）

- **路由**：`main/me`、`profile/edit`、`settings/appearance`、`settings/ai`、`settings/notifications`、`settings/storage`、`settings/server`、`settings/about`。
- **mochi 组合（实际）**：`MochiLazyLargeTitleScaffold(title = "我的")` + 头像/昵称/ZakID/邮箱（`MochiAvatarFor`、`Modifier.mochiPrivacy`）+ `MochiStatRow`（会话/消息/联系人/动态）+ `MochiCardStack`（本地媒体/服务端/版本三张数据卡；可展开）+ `MochiBarChart`（近 7 天消息，有数据才显示）+ `MochiListSection` 设置行：**AI 设置**（Provider/模型/API Key → `AiSettingsScreen`）、外观（`MochiSelectFrame`+`MochiMiniature`+`MochiColorWell`→`MochiColorPickerSheet`）、通知（`MochiSwitch` 四开关）、缓存与存储（统计 + 清理临时缓存）、服务端（地址/测试连接/同步状态）、内置浏览器（`MochiBrowserSheet`）、新手引导（`MochiGuideHost` 回放）、关于 ZakChat（版本/UI 库/图标/缓存/服务端/**检查更新**/组件展示入口）、账号（邮箱/资料状态/退出登录 `MochiDialog` 确认）。**无「我的虚拟联系人」列表入口**（虚拟入口 = 添加好友输入 `virtual` + 资料页头像五连击+口令）。
- **官方 demo 对照**：`NavBarPage.kt`、`ListPage.kt`、`CardStackPage.kt`、`ChartPage.kt`、`ColorPickerPage.kt`、`PrivacyPage.kt`、`BrowserPage.kt`、`SwitchPage.kt`、`AvatarPage.kt`、`StatDemo.kt`、`DialogPage.kt`。
- **验收点**：① 我的页数据卡/统计/图表真实派生，无演示数据；② 外观主题切换/种子色/液态玻璃（默认开启，模拟器 SwiftShader 回退）与官方一致；③ 隐私遮罩切后台生效；④ AI 设置页无「虚拟联系人」文案（WP-5 修复后）；⑤ 通知/存储/服务端/内置浏览器/新手引导/关于/检查更新可用；⑥ 退出登录二次确认并清缓存；⑦ 普通界面无虚拟专属文案；⑧ SET-01/02/03/04/05/07/08/11 由 WP-3 按验收补齐。

### S12 虚拟联系人隐藏创建/编辑（P2；0.1.7 实现回写）

- **路由**：`virtual/new`（由 `消息→联系人→新的朋友/添加好友` 输入 `virtual` 进入）、`virtual/{id}`（资料页）；**无独立列表路由/底部入口**。
- **mochi 组合（实际）**：`VirtualContactCreateScreen`：`MochiLazyCompactTitleScaffold(title = "新建联系人", actions = MochiBarButton("保存"))` + 头部头像/头像状态（`MochiAvatarFor`，系统 Photo Picker，512px）+ `MochiListSection`：头像行、昵称 `MochiListTextFieldRow`（1–32）、简介 `MochiListTextFieldRow`（≤120）、4 位访问密码 `MochiListTextFieldRow`（`Passcode` 本地加盐 SHA-256）+ footer 提示（当前写「会话页连续轻点顶部头像 5 次」，实际为资料页头像五连击——待 WP-5 修正）；`MochiToast`/`MochiDialog` 错误提示；保存成功进入资料页。**创建界面不出现「虚拟联系人/AI/机器人」等区分性文字**（按「新建联系人」呈现）。
- **官方 demo 对照**：`TextInputPage.kt`、`AvatarPage.kt`、`LoadingButtonDemo.kt`、`SheetPage.kt`、`ToastPage.kt`、`DialogPage.kt`。
- **验收点**：① 仅输入 `virtual` 进入向导，其他输入走正常好友申请；任意已登录用户可创建（无 Elite 提示）；② 校验：昵称必填 1–32、4 位口令合法、头像可选；③ 创建成功 201 并进入资料页（`is_virtual=true`、`owner_id`、`zak_id`，自动好友）；④ 创建页/普通页面无多余解释文案；⑤ 取消/错误态友好；⑥ 资料页五连击头像+口令进面板；⑦ 无独立虚拟联系人列表入口；⑧ 普通界面无虚拟专属文案。

### S13 虚拟联系人控制面板（P2，核心；0.1.7 实现回写）

- **入口/路由**：`virtual/{contactId}/unlock`（全屏口令）→ `virtual/{contactId}/panel`（隐藏入口：**资料页头像 3 秒内连续轻点 5 次**）；`virtual/{contactId}/sandbox`；无独立列表。
- **mochi 组合（实际 7 Tab）**：`MochiLazyCompactTitleScaffold(title = "控制面板", subtitle = 虚拟联系人昵称)` + `MochiTabRow(tabs = ["策略","人格","代发","好友","记忆","日志","沙箱"])` + `MochiListSection`/`MochiListRow`/`MochiSwitch`/`MochiSegmentedControl`/`MochiChipGroup`/`MochiExpandableText`/`MochiLogView`/`MochiAvatarFor`/`MochiLoadingButton`/`MochiDialog`/`MochiToast`/`MochiEmptyState`：
  - **策略**：自动回复/允许工具调用/自动通过好友申请开关（保存到 `PUT policies/default` + 日志）；按好友覆盖列表（展示；编辑/移除 UI 由 VC-06 补齐）；回复风格分段（简洁/平衡/详尽）；人格展示。
  - **人格**：当前蒸馏人格/最近结果（七维标签 亲近度/主动度/情绪稳定/表达能力/幽默感/边界感/生活规律 + quirks/catchphrases/topics/summary）+ 蒸馏历史 + 开始蒸馏/应用（preview→poll→apply；样本 <3 报错；无 BYOK 显式失败不造假）。
  - **代发**：虚拟联系人好友列表 → 选择好友进入 POV 会话（`ChatScreen` 以虚拟联系人身份发言）；**0.1.7 仅好友、仅文字；群聊分区/图片文件/横幅/退出由 VC-02/VC-03（WP-2/5）补齐**。
  - **好友**：POV 好友列表、好友申请（incoming/outgoing）审批通过/拒绝、POV 添加好友/发起申请。
  - **记忆**：来源筛选（全部/手动/代发/AI 生成，`source=manual/impersonation/ai`）+ 搜索 + 新增（内容/重要度）+ 单条删除 + 按来源清空（二次确认）+ 来源标签/图标。
  - **日志**：活动日志/Run/沙箱日志合并视图（`MochiLogView` followTail、筛选 chips、清空确认）；Run 详情/事件过滤由 VC-06 补齐。
  - **沙箱**：状态（`GET /virtual-contacts/{id}/sandbox`；`SANDBOX_RUNNER=stub` 显示 `sandbox_unavailable`）+「打开沙箱」进入 `VirtualSandboxScreen`（启动/停止/重启/exec/日志 stream 筛选/快捷测试词）；工作区浏览/下载（VC-06）。
- **官方 demo 对照**：`LogViewPage.kt`、`SwitchPage.kt`、`SegmentedPage.kt`、`SheetPage.kt`、`ListPage.kt`、`ChipPage.kt`、`ExpandableTextDemo.kt`、`ToolbarPage.kt`、`DialogPage.kt`、`ToastPage.kt`、`EmptyState`。
- **验收点**：① 五连击→全屏口令→面板；口令错误提示；重启后本地口令有效；普通好友/非 owner 无入口且直调 403 `not_virtual_owner`；② 7 Tab 切换保留滚动/状态；③ 策略开关保存立即生效并 toast；按好友覆盖编辑（VC-06 后）生效；④ 人格 preview→apply 全流程（进行中/失败可读）；⑤ 日志 `MochiLogView` 跟随/暂停/筛选/清空；⑥ 记忆来源筛选/搜索/新增/删除/按来源清空全部可用且有确认；⑦ 沙箱启停/重启/exec/日志可用；⑧ 代发好友进 POV 不串会话（群代发 VC-03 后）；⑨ 全部控件与官方 demo 并排对照；面板内允许专属文案，普通界面无残留；⑩ 非 owner 抓包重放控制面 403 且 UI 不崩溃。

### S14 全局组件宿主与空/异常态（P1 起）

- `MochiToastHost`（root，成功/失败/撤销）、`MochiNotificationHost`（root，断网/重连/同步重置横幅）、`MochiDialog`（全局确认）、`MochiSheet` 宿主、`MochiBrowserSheet`（`ProvideMochiBrowserUriHandler` 根级）、`MochiGuideHost`（按路由挂）、`MochiPrivacyScreen`（根级包内容，后台遮罩）、`MochiToastState.showUndo`（撤回消息/删除动态/移除好友/删除记忆后 5 秒内可撤销）。
- **验收点**：① Toast 队列串行展示、撤销生效；② 断网横幅出现/消失不抖动；③ 隐私遮罩在最近任务/切后台截图中不泄露内容（与 `PrivacyPage.kt` 一致）；④ 返回/预测返回与 Sheet 嵌套一致（先 pop 内层路由再关 Sheet）。

### S15 图片编辑器（G1：0.1.6 已移除，本节作废/不验收）

- 0.1.6 起 App 内图片编辑整体移除：无 `media/editor` 路由/`ImageEditorScreen`/`editor/canvas` 豁免；选图走系统 Photo Picker/相机后直接压缩上传；`qa/check_ui_policy.sh` 断言无 editor 源码/路由/引用。是否恢复按 owner OD-02；未批准前无入口、无半成品。

### S16 主页：AI 卡片堆叠 `HomeCardDeck`（P1 壳仅空态 + P2 接通；0.1.7 实现回写）

- **路由**：`main/home`（底部 Tab 第 1 项，登录后默认落点）。
- **mochi 组合（实际）**：`MochiLargeTitleScaffold(title = "主页", subtitle = 日期)` + 右上角 `MochiBarIconButton`（编辑卡片顺序 `arrow-up-down` / 展开收起 / 通知设置）+ `rememberMochiRefreshState`/`MochiRefreshIndicator` 下拉刷新；主体为 `HomeCardDeck`（`HomeCardDeck.kt`，对齐 mochi `MochiCardStack` 视觉/动效语言但交互为可拿起拖动/飞出轮转/点击展开五张竖卡；卡片容器 `MochiListCard` + 卡内 `MochiListRow`/`MochiListIconTile`/`MochiLucideIcon`/`MochiEmptyState`/`MochiStatRow`/`MochiBarChart`/`MochiSwitch`/`MochiButton`/`MochiExpandableText`）；排序 Sheet：`MochiSheet` + `MochiListSection` + `MochiListRow`（上移/下移 `MochiBarIconButton`）；顺序/顶卡由 `HomeDeckRepository`（DataStore `zakchat_home_deck`）持久化。
- **默认顺序**：① 智能日程（`calendar`）② 待处理消息（`message-circle`/`inbox`）③ 今日总结（`sparkles`）④ 智能建议（`lightbulb`）⑤ 智能控制（`sliders-horizontal`）；**卡片不隐藏，可由用户重排**（默认顺序常量 `DefaultHomeCardOrder`）。卡片头像/标识只用 `MochiLucideIcon`+`MochiListIconTile`，不得文字头像/emoji/自绘。
- **无演示数据**：P1 壳与 release 五卡一律只显示空态（「今天还没有日程」/「没有待处理的消息」/「今天还没有聊天记录」/「暂时没有建议」/「还没有可控制的智能功能」）；禁止硬编码示例数据；debug 可注入 loading/error 开关但不注入假内容。
- **卡片数据（P2，真实派生）**：智能日程 = 规则提取今日含时间约定消息/群公告；待处理消息 = 本地未读 + 被 @ + 好友申请；今日总结 = 本地真实统计（`MochiStatRow` + 近 7 天 `MochiBarChart`）；智能建议 = 0.1.6 起 `/ai/suggestions`（BYOK；无 key 明确空态/降级；0.1.10 起服务端返回画板式建议卡 `cards[].blocks`（text/icon/timeline/chips/stat/progress/button/quote/divider/sparkline/bars），客户端 0.1.10 用 Mochi 组件 + SF Symbols 原生渲染）；智能控制 = 本地设置开关（勿扰/免打扰概览）+ `/virtual-contacts/mine` 概览 + 创建入口。
- **官方 demo 对照**：`CardStackPage.kt`（核心）、`ListPage.kt`、`RefreshPage.kt`（`MochiEmptyState`/`MochiSkeleton`）、`StatDemo.kt`、`ChartPage.kt`、`SwitchPage.kt`、`ButtonPage.kt`、`SheetPage.kt`。
- **验收点**：① 底部 Tab 第 1 项为「主页」，登录后默认进入；② 以 `HomeCardDeck` 卡堆展示 5 卡，默认顺序 智能日程/待处理消息/今日总结/智能建议/智能控制；可划动轮转、点开展开为竖卡、右上角排序 Sheet 重排并持久化（重启后顺序/顶卡保持）；不隐藏；③ 卡片头像只用 `MochiLucideIcon`（`MochiListIconTile`），无文字头像/emoji；④ 全新账号/离线/无数据时五卡全部空态，代码与资源无演示数据；⑤ 四态（加载/空/错误/数据）逐卡验证；⑥ 真实数据一致（待处理消息=未读/申请；今日总结=本地统计；智能建议=/ai/suggestions 且降级不造假；智能控制开关持久化）；⑦ 下拉刷新与空态行动按钮可用；⑧ 与官方 demo 并排对照通过；默认液态玻璃下 Tab 栏正常；⑨ 无虚拟专属文案（除入口跳转）。

## 5. 分享页 / 聊天页 / 群聊 / 朋友圈：官方组件直用清单（速查）

| 页面 | 直接使用的 mochi 现成组件（不得替代） | 官方 demo/文档 |
|---|---|---|
| 分享页 | `MochiShareSheet` + `MochiSharePreview` + `MochiShareContact` + `MochiShareTarget` + `MochiShareAction` + `MochiAvatar` + `mochiSheetBackdrop` | `docs/components/share-sheet.md`、`ShareSheetPage.kt` |
| 聊天页（单聊/群聊） | `MochiMessageRow`、`MochiMessageBubble`、`MochiMessagePosition`、`MochiMessageBubbleDefaults`、`withMochiItemAnimation`、`MochiComposerBar`、`MochiComposerReplyBanner`、`MochiComposerIconButton`、`MochiChipGroup`、`MochiRemovableChip`、`MochiContextMenu`、`MochiReactionBar`、`MochiEditMenu`/`MochiEditMenuItem`、`MochiTitleBar`/`MochiToolbarScaffold`、`MochiCarousel`、`MochiLightbox`、`MochiTaskProgressCard` | `docs/components/message-bubble.md`、`composer-bar.md`、`context-menu.md`、`edit-menu.md`、`toolbar.md`、`pager.md`、`spotlight.md`、`task-progress-card.md`；demo `ComposerBarPage.kt`、`MessageBubbleDemo.kt`、`ContextMenuPage.kt`、`EditMenuPage.kt`、`ToolbarPage.kt` |
| 朋友圈 | `MochiLazyLargeTitleScaffold`、`MochiExpandableText`、`MochiEditableGrid`、`MochiCardStack`、`MochiCarousel`、`MochiLightbox` + `mochiLightboxSource`、`MochiSymbol` + `mochiSymbolEffect`、`MochiSheet` + `MochiLazySheetScaffold`、`MochiComposerBar`（评论）、`MochiShareSheet`、`MochiLoadMore`、`MochiRefreshIndicator`、`MochiEmptyState`、`MochiAvatar`/`MochiAvatarGroup` | `docs/components/editable-grid.md`、`expandable-text.md`、`card-stack.md`、`pager.md`、`spotlight.md`、`symbol-effects.md`、`sheet.md`、`composer-bar.md`、`share-sheet.md`、`load-more.md`、`refresh.md`；demo `EditableGridPage.kt`、`CardStackPage.kt`、`CarouselPage.kt`、`ExpandableTextDemo.kt`、`ShareSheetPage.kt`、`SymbolEffectPage.kt` |
| 消息页（聊天列表 + 联系人切换） | `MochiLazyCompactTitleScaffold`（标题「消息」+ actions 右上角紧凑 `MochiSegmentedControl(["聊天","联系人"])`）、`MochiSearchBar`、`MochiListSection`、`MochiListRow`、`MochiAvatarFor`、`MochiBadge`、`MochiIndexBar`、`MochiFloatingActionButton`、`Modifier.mochiEditMenu`、`MochiSheet`、`MochiRefreshIndicator`、`MochiEmptyState`、`MochiListDetailScaffold` | `docs/components/list.md`、`navbar.md`、`segmented.md`、`badge.md`、`refresh.md`、`list-detail.md`；demo `ListPage.kt`、`IndexBarPage.kt`、`ListEditPage.kt`、`RefreshPage.kt`、`SegmentedPage.kt` |
| 主页（`HomeCardDeck` 卡片堆叠） | `MochiLargeTitleScaffold`、`MochiBarIconButton`、`HomeCardDeck`（自定义卡片堆叠容器，卡内全 mochi）、`MochiListCard`、`MochiListRow`、`MochiListIconTile`、`MochiLucideIcon`、`MochiEmptyState`、`MochiStatRow`/`MochiStat`、`MochiBarChart`、`MochiSwitch`、`MochiButton`、`MochiSheet`、`MochiRefreshIndicator`、`MochiNotificationHost` | `docs/components/list.md`、`card-stack.md`、`icons.md`、`refresh.md`、`stat.md`、`chart.md`、`switch.md`、`button.md`、`sheet.md`；demo `CardStackPage.kt`、`ListPage.kt`、`RefreshPage.kt`、`StatDemo.kt`、`ChartPage.kt` |
| 虚拟联系人控制面板 | `MochiToolbarScaffold`、`MochiCompactTitleScaffold`、`MochiTabRow`、`MochiListSection`、`MochiListRow`、`MochiSwitch`、`MochiSegmentedControl`、`MochiChipGroup`、`MochiSlider`/`MochiStepSlider`、`MochiStatRow`/`MochiStat`、`MochiBarChart`/`MochiLineChart`、`MochiLogView`、`MochiSheet`/`MochiLazySheetScaffold`、`MochiTaskProgressCard`、`MochiCardStack`、`MochiExpandableText`、`MochiHoldButton`、`MochiDialog`、`MochiToastHost`、`MochiContextMenu`、`MochiSkeleton`、`MochiPrivacyScreen`/`MochiPrivacyBox`、`MochiKeyboardToolbar`/`MochiBottomToolbar` | `docs/components/list.md`、`switch.md`、`segmented.md`、`chip.md`、`slider.md`、`stat.md`、`chart.md`、`log-view.md`、`sheet.md`、`task-progress-card.md`、`card-stack.md`、`expandable-text.md`、`toolbar.md`、`dialog.md`、`toast.md`、`context-menu.md`、`privacy.md`、`refresh.md`；demo `LogViewPage.kt`、`StatDemo.kt`、`ChartPage.kt`、`SheetPage.kt`、`SliderPage.kt`、`ToolbarPage.kt`、`CardStackPage.kt`、`ListPage.kt` |

## 6. mochi 缺口清单与 owner 决策（2026-12-26 更新）

> 核实方式：检索 `feice11/mochi-compose` 的 `docs/components/`（55 篇组件文档）、`llms.txt` 与源码树（关键词 `crop/filter/doodle/canvas/AudioRecord/QR/video/image edit`）。结论：mochi 是 UI 组件库，不含图片编辑器、异步图片加载器、相机/录音/视频/扫码组件。

### 6.1 已决策（owner，2026-12-26）

| # | 决策 | 落地要求 |
|---|---|---|
| G1 | **0.1.6 已整体移除**（历史方案 C：mochi 外壳 + 自写 Compose Canvas 画布，曾限定 `editor/canvas/`）；当前无 editor 路由/源码/Canvas 豁免，收/发选图仅系统 Photo Picker/相机；是否恢复待 OD-02 | 见 §3.1、§4 S15（作废）、`spec.md` §8.3；`qa/check_ui_policy.sh` 断言 |
| G2 | **方案 A**：允许 Coil **仅作非 UI 图片加载基础设施**（下载/解码/缓存为 `ImageBitmap`/`Painter`），展示一律走 mochi 内容槽 | 依赖白名单仅 Coil 加载器；不得用 Coil 自带 UI 组件替代 mochi 控件；P1 引入依赖声明，P2 全量使用 |

### 6.2 缺口详情与仍待决策项（G3–G11；G1/G2 已决，见 6.1）

| # | 缺口 | 现状（核实结论） | 影响 | 选项（owner 决策） | 决策状态 / 未决时默认行为（不阻塞 P1/P2） |
|---|---|---|---|---|---|
| G1 | **App 内图片编辑（裁剪/旋转/滤镜/涂鸦）** | mochi **没有**任何图片编辑组件；0.1.6 已移除 App 内编辑器（历史方案 C 实现随 `editor/canvas/` 一并删除） | `spec.md` §8.3（已改为「已移除」） | 当前：A 不做编辑、仅系统选择器（已执行）；若恢复：B 第三方库 / C mochi 外壳+自写 Canvas | **0.1.6 已移除**：是否恢复由 OD-02 待 owner 决策；当前无入口/无豁免 |
| G2 | **异步图片加载 / 解码缓存** | mochi `MochiProgressiveImage` 只负责「已加载 `ImageBitmap` 从模糊缩略图渐进清晰」，**不负责下载/解码**（源码注释：组件不负责下载，图片由调用方加载好再传入）；`MochiLightbox`/`MochiCarousel`/`MochiEditableGrid` 的内容槽同样需调用方提供图片 | 所有图片展示（头像、聊天图、朋友圈、Lightbox、文件缩略图） | A 允许 Coil 仅作非 UI 基础设施；B 自研下载/解码/缓存；C 仅支持本地文件 | **已批准方案 A（2026-12-26）**：Coil 只做下载/解码/缓存为 `ImageBitmap`，展示一律走 mochi 内容槽；不得用 Coil 自带 UI 组件替代 mochi 控件 |
| G3 | **相册/相机/文件选择器与附件 tray 网格** | 系统 Photo Picker / `ACTION_OPEN_DOCUMENT` / `ACTION_IMAGE_CAPTURE` 属于 Android OS 能力（系统 UI，非第三方库）。官方 demo 的 `ComposerAttachmentGrid` 是 `example` 私有组合（自写 `Row`+`clickable`+`mochiPressDeform`），**不在 Maven 发布库**；官方 `MochiComposerBar` 的 `attachmentTray` 语义允许任意内容 | 发图/发文件/发朋友圈选图 | **A（推荐）**：选择器用系统 Intent；附件 tray 用发布库组件等价组合（`MochiListSection` + `MochiListRow(leading = MochiLucideIcon("image"/"camera"/"file"))` 或 `MochiEditableGrid`）；**B**：允许直接复制 `example` 的 demo helper 代码到 app（需 owner 明确认可其属于「mochi 同项目现成代码」） | 按 A 执行 |
| G4 | **应用内相机拍摄 UI** | mochi 无相机组件 | 拍照发图 | **A（推荐）**：系统相机 Intent（系统 UI）；**B**：CameraX + 自写预览 UI（违反硬约束，不推荐） | 按 A 执行，隐藏应用内相机 |
| G5 | **语音消息录制/播放与波形** | mochi 无音频录制/波形/播放控件 | 规格外（`spec.md` §13 明确不做） | A：不做；B：系统录音机 Intent（体验差）；C：批准第三方库 | 不做，不出现入口 |
| G6 | **视频消息 / 视频播放器** | mochi 无视频播放组件（`MochiWebPreviewCard` 仅网页） | 规格外（朋友圈不含视频、消息仅文字/图片/文件） | A：不做；B：批准第三方播放器库（Media3 + 自写控制条仍需特批） | 不做 |
| G7 | **二维码生成/扫描** | mochi 无 QR 组件 | 加好友/群/分享用 zakId 搜索与 `MochiShareSheet` 分享卡片即可 | A：不做扫码加好友；B：批准第三方 QR 库并限定 UI | 不做 |
| G8 | **文件/PDF/Office 内嵌预览** | mochi 无文档预览组件；`MochiBrowserSheet` 仅网页 | 文件消息仅显示 `MochiTaskProgressCard` 元信息 + 下载 | A（推荐）：下载后调用系统「打开方式」；B：内嵌预览需第三方库（待批） | 按 A |
| G9 | **地图/位置分享** | mochi 无地图组件 | 规格外 | 不做 | 不做 |
| G10 | **Compose Foundation 布局原语边界** | 任何真实页面都需要在 mochi slot 内用 `Box/Row/Column/LazyColumn/Image` 摆放 mochi 组件/图片 | 全部页面 | **A（推荐）**：确认「布局原语 + `Image` 承载」不属于自写 UI 组件；**B**：零排布（不现实） | 按 A 执行，CI 仅拦截其它 UI 库与自写可复用控件 |
| G11 | **应用内权限引导 UI** | Android 系统权限弹窗为 OS 组件；说明可用 `MochiDialog`/`MochiTipPopover` | 通知权限（P3 推送时） | A（推荐）：系统弹窗 + mochi 说明卡 | 按 A |

> 决策状态（2026-12-29 回写）：**G1 图片编辑 0.1.6 已整体移除（无编辑器/无豁免；恢复与否 OD-02 待决）**；G2 = Coil（非 UI 基础设施）已获 owner 批准并落地；**G3/G4/G10 与 G5–G9/G11 仍按「未决策时默认行为」执行**（系统选择器/系统相机/布局原语默认放行/不做）；`workspace`/`workspace_*` 双手与 `workspace_send_file` 已落地（见 §9）。

## 7. 实现顺序与每屏验收（P1 → P2）

### P1（Android 壳 + 组件 Showcase，可装 APK）

| 顺序 | 内容 | 依赖/说明 | 出口验收 |
|---|---|---|---|
| P1-1 | 接入基线：Gradle、`MochiTheme` 根、**默认液态玻璃**（`materials = mochiGlassMaterials(...)`；仅模拟器 SwiftShader 不可用时启动时运行时回退并打日志）、`MochiNavHost` 字符串路由（实际未用 `mochi-nav-typed`）、根宿主（Toast/Notification/Privacy/Browser/TextToolbar）、UI 策略脚本 `qa/check_ui_policy.sh`（无 editor 白名单；仅 Coil 依赖） | 参照 `MochiAppStarter.kt` 与 `docs/guide/theme.md`/`compatibility.md`；CI 拦截 material3/material.icons | `./gradlew :app:assembleDebug` 成功；`lint` 0 error；APK 可装；真机 demo 页演示液态玻璃生效、模拟器 SwiftShader 回退日志可见 |
| P1-2 | Showcase 基础：Navigation、Lists、Actions、Input、Feedback、Sheets | 每组件照官方 demo 页复刻 demo 区块 | 每组件可交互 demo；并排对照官方 demo APK 截图一致 |
| P1-3 | Showcase 进阶：Values、Menus、Pickers、Display、Graphics、内容过渡与动效 | 含 `MochiLightbox`/`MochiCarousel`/`MochiEditableGrid`/`MochiCardStack`/`MochiShareSheet`/`MochiLogView`/`MochiChart`/`MochiPrivacy`/`MochiSymbol` | 同上；覆盖清单打勾 ≥ 100%；API 23–28 模拟器玻璃回退正常 |
| P1-4 | 主壳：`MochiTabScaffold` 四 Tab（**主页 / 消息 / 朋友圈 / 我的**）+ 占位内容 + 角标 + 宽屏 NavigationRail；消息页**标题栏右上角**紧凑 `MochiSegmentedControl(["聊天","联系人"])`（0.1.7 回写） | 无网络依赖；**无演示数据**：主页五卡仅空态、消息页/联系人仅空态壳 | 底部 4 Tab 顺序正确、默认落「主页」；切换/角标/双击回顶/宽屏切换与官方 `TabBarPage` 一致；消息页右上角切换在 聊天/联系人 间切换且状态保留；主页卡堆按 S16 空态呈现（无假数据） |
| P1-5 | 静态页壳：登录/注册、主页（S16 五卡仅空态）、消息页（聊天列表空态/骨架 + 联系人空态壳）、聊天页（mock 3 条文本消息 + `MochiComposerBar` 可输入）、我的/设置 | 复用 showcase 验证过的组合；示例消息仅作为本地 mock 交互演示，**不得进入主页五卡** | 逐屏与官方 demo 并排对照通过（含液态玻璃默认效果）；录屏留档；`lint` 通过；APK 上传 artifact |

### P2（接通业务 + 虚拟联系人控制面板）

| 顺序 | 页面/能力 | 关键接口/数据 | 出口验收 |
|---|---|---|---|
| P2-1 | 认证与根数据：登录/注册/刷新、bootstrap/events、Outbox | `/auth/*`、`/me`、`/sync/*` | 登录/刷新/登出、断网重连、缓存优先渲染；S02 验收点全过 |
| P2-1b | 主页卡堆真实数据与排序（S16；`HomeCardDeck` + `/ai/suggestions` + 规则聚合，无演示数据） | 本地缓存 + `/sync/*`、`/conversations`、`/friends/requests`、`/virtual-contacts/mine`、`/ai/suggestions`；`HomeDeckRepository` DataStore 持久化顺序/顶卡 | S16 验收点全过；卡堆手势/展开/重排可用；五卡四态与空态行动可用；release 无任何演示数据 |
| P2-2 | 消息页（聊天/联系人切换）+ 会话列表 + 单聊（文字/图片/文件/系统/已读/撤回/多图）；接入 Coil（G2 已批准，仅非 UI 基础设施） | `/conversations/*`、`/messages`、`/media/*`、`/friends/*` | S04、S05、S10 验收点全过；图片加载全部走 mochi 内容槽 |
| P2-2b | ~~图片编辑器（G1 方案 C）~~ **0.1.6 已移除，本轮无实现项** | — | 验收改为「无编辑器入口/无 editor 路由/无 Canvas 豁免」（`qa/check_ui_policy.sh`）；恢复与否 OD-02 |
| P2-3 | 通讯录/好友/资料页 + 自动通过 | `/friends/*`、`/users/*` | S10 验收点全过（虚拟联系人自动通过） |
| P2-4 | 群聊 + 群设置/@提及 + 群成员管理 | `/groups/*` | S06 验收点全过 |
| P2-5 | 分享页（`MochiShareSheet`）与转发 | 复用 `/messages`（服务端复制附件记录） | S07 验收点全过；与官方 `ShareSheetPage` 逐项一致 |
| P2-6 | 朋友圈流/发布/评论/点赞 | `/moments/*` | S08、S09 验收点全过 |
| P2-7 | 虚拟联系人：隐藏创建（`virtual` + 资料页五连击+口令）、资料页、控制面板 7 Tab（策略/人格/代发/好友/记忆/日志/沙箱）+ 预置 POV | `/virtual-contacts/*` | S12、S13 验收点全过；非 owner 无入口且 403；沙箱 exec/日志可见；普通 UI 无虚拟专属文案（`qa/check_no_virtual_copy.sh`） |
| P2-8 | 设置/隐私/外观/关于 + 全局空态异常态 | `/me/devices`、`/me/password` | S11、S14 验收点全过 |
| P2-9 | P2 总验收 | 全部 | 每屏「官方 demo 并排对照记录」+ spec 验收勾选 + lint + 真机/模拟器 APK；未关闭项转入 P3 |

## 8. 验收方法与质量门禁（对齐官方 demo）

1. **并排对照**：每屏准备同一数据场景下的两张截图/两段 10 秒录屏——官方 demo APK 对应页面 vs ZakChat 实现；在 P3 逐屏走查表登记（屏 → 官方 demo 文件/页面 → 差异 → 结论）。差异只允许数据/文案与品牌色（种子色）不同。
2. **动效对照**：重点页（S05 聊天、S07 分享、S08 朋友圈、S13 控制面板、S03/S04 主壳与消息页切换）录屏 60fps 对比：转场 morph、长按菜单弹簧、Sheet 拖拽、Lightbox 缩放、Tab 切换/重选、列表项增删动画、**默认液态玻璃**（折射/高光/合并动画与滚动边缘模糊；模拟器 SwiftShader 不可用时的运行时回退）；`LocalMochiReduceMotion = true` 时全部退化为无动画直切（对齐官方）。
3. **完成度清单**：每屏核对空态/加载（`MochiSkeleton`）/错误（`MochiToast` 或 `MochiNotificationHost`）/撤销（`showUndo`）/长按/无障碍（`contentDescription`、44dp 最小点击区、读屏顺序）/深色浅色/竖横屏/平板；**主页 S16 专项**：`HomeCardDeck` 卡堆（默认五卡顺序、可划动/展开/排序并持久化）、每卡四态、图标头像（`MochiLucideIcon`+`MochiListIconTile`）、无演示数据；**消息页 S04 专项**：**右上角**切换控件 聊天/联系人、状态保留、申请入口/角标；**虚拟入口专项**：添加好友输入 `virtual` 创建、资料页头像五连击+4 位口令→面板 7 Tab、普通 UI 无专属文案。
4. **静态门禁**：`./gradlew :app:lint`（含 mochi `Mochi*` lint）0 error；grep 检查无 `androidx.compose.material3`、`androidx.compose.material.icons`、白名单外 UI 库 import；新增可复用 Composable 必须先过 §6 缺口决策（未获批不得合入）；**G1 已移除、无 Canvas 白名单**（`qa/check_ui_policy.sh` 断言无 editor 源码/路由/引用），其它路径检测到自写可复用 `@Composable` 控件即失败；Coil 仅允许作为图片加载基础设施（G2），不得用其 UI 组件替代 mochi 控件；液态玻璃默认开启且仅允许 `core/ui` 一处做 SwiftShader 运行时回退（grep 禁止页面内出现 `MochiMaterials()`/玻璃分支；release 不提供关闭开关）。
5. **真机矩阵**：至少覆盖 Android 6（API 23，旧系统回退）、Android 10–11（GLSL）、Android 13+（AGSL/Liquid Glass）；**真机默认液态玻璃开启**；模拟器矩阵需明确包含 SwiftShader 场景并验证启动时自动回退且日志有记录；每屏至少 1 台真机 + 1 台模拟器通过。
6. **官方参考索引**：`README.md`（Components 表、模块清单）、`llms.txt`、`docs/components/*.md`（55 篇）、`docs/guide/application-integration.md`、`docs/guide/compatibility.md`、`docs/guide/theme.md`（Materials: liquid glass and scroll edge）、`docs/guide/navigation.md`、`docs/guide/typed-navigation.md`、`docs/guide/content-transitions.md`、`docs/guide/effects.md`、`docs/guide/lint.md`、`example/src/main/java/ui/feice/mochi/starter/MochiAppStarter.kt`、`example/src/commonMain/kotlin/ui/feice/mochi/demo/pages/*.kt`、`mochi-showcase/index.html`、Releases 官方 demo APK。


---

## 9. 实际接入组件与实现现状（0.1.7 回写，2026-12-29）

> 本节记录 0.1.7 代码实际接入（以 `app/src/main/java/com/zakchat/android` 为准），补充/校正 §2 的规划表；`qa/check_ui_policy.sh` 门禁持续校验 mochi 100% 与 G1 移除。未列出/标注 P1/P2 的组件属于规划或 showcase 范围，不代表 0.1.7 业务页全部接入。

| 页面/文件 | 实际组件（0.1.7） | 现状/缺口 |
|---|---|---|
| 根壳 `ZakChatApp.kt` | `MochiTheme`（外观/种子色/液态玻璃默认+软件 GPU 回退）、`MochiNavHost`、`MochiTabScaffold`、`MochiTabItem`/`MochiBadge`、`MochiPrivacyScreen`、`ProvideMochiOverscroll`/`ProvideMochiTextToolbar`/`ProvideMochiBrowserUriHandler`、`MochiBrowserSheet`、`MochiGuideHost`、`MochiToastHost`/`MochiNotificationHost` | 未用 `mochi-nav-typed`（字符串路由）；底部 4 Tab |
| 主页 `HomeTab.kt` / `HomeCardDeck.kt` | `MochiLargeTitleScaffold`、`MochiBarIconButton`、`HomeCardDeck`（卡堆容器，卡内 `MochiListCard`）、`MochiListRow`、`MochiListIconTile`、`MochiLucideIcon`、`MochiEmptyState`、`MochiStatRow`/`MochiStat`、`MochiBarChart`、`MochiSwitch`、`MochiButton`、`MochiSheet`（排序/通知）、`MochiRefreshIndicator`、`MochiDialog` | 排序/顶卡持久化 `HomeDeckRepository`（DataStore）；智能建议接 `/ai/suggestions`（0.1.10 blocks 画板卡，客户端 0.1.10 接入） |
| 消息页 `MessagesTab.kt`/`ChatsTab.kt`/`ContactsTab.kt` | `MochiLazyCompactTitleScaffold` + **右上角** `MochiSegmentedControl`、`MochiSearchBar`、`MochiListSection`/`MochiListRow`、`MochiAvatarFor`、`MochiAvatarGroup`、`MochiBadge`、`MochiListStatusChip`、`Modifier.mochiEditMenu`、`MochiIndexBar`、`MochiFloatingActionButton`、`MochiSheet`、`MochiEmptyState` | 无未读/群筛选 Tab（`MochiTabRow` 未接入此页）；搜索仅会话名/预览；长按操作（无左滑） |
| 聊天页 `ChatScreen.kt` | `MochiToolbarScaffold`/`MochiTitleBar`、`ChatHeaderAvatar`（`MochiAvatarButton`+`MochiAvatarFor`+`mochiBounce`）、`MochiComposerBar`（`MochiComposerReplyBanner`、`MochiComposerIconButton`、attachmentsRow `MochiChipGroup`/`MochiRemovableChip`、attachmentTray `MochiListSection`+`MochiListRow`）、`MochiMessageRow`/`MochiMessageBubble`/`MochiMessagePosition`、`withMochiItemAnimation`、`MochiContextMenu`（preview）、`MochiBlurRevealText`、`MochiCarousel`+`MochiLightbox`+`mochiLightboxSource`、`MochiShareSheet`、`MochiSelectionToolbar`、`MochiSheet`（群成员/公告）、`MochiMarqueeText`、`MochiListTextFieldRow`/`MochiListButton`/`MochiExpandableText`、系统消息 chip | 仅最近 50 条/无搜索/文件不可点（WP-2 补）；代发 POV 仅文字（VC-02 补）；无图片编辑入口 |
| 朋友圈 `MomentsTab.kt`/`MomentComposeScreen.kt` | `MochiLazyLargeTitleScaffold`、全宽封面、`MochiListCard`、`MochiAvatarFor`、`MochiExpandableText`、`MochiEditableGrid(editing=false)`+`MochiLightbox`、`MochiChip`、`MochiIconButton`/`MochiIconDropdown`、`MochiContextMenu`、`Modifier.mochiEditMenu`、`MochiTextField` 评论、`MochiShareSheet`、`MochiEmptyState`、发布页 `MochiTextField`/`MochiEditableGrid`/`MochiChipGroup`/`MochiSegmentedControl`/`MochiLoadingButton` | 仅好友/公开、无分页/乐观点赞/点赞列表/草稿持久化/动态卡片（WP-4 补） |
| 我的/设置 `MeTab.kt`/`SettingsScreens.kt`/`AiSettingsScreen.kt` | `MochiLazyLargeTitleScaffold`、`MochiAvatarFor`、`MochiStatRow`/`MochiStat`、`MochiCardStack`、`MochiBarChart`、`MochiListSection`/`MochiListRow`/`MochiListButton`、`MochiSwitch`、`MochiSelectFrame`/`MochiMiniature`/`MochiPrerendered`/`MochiSelectionCheck`、`MochiColorWell`→`MochiColorPickerSheet`、`MochiTextField`、`MochiLoadingButton`、`MochiMarkdown`、`MochiDialog`、`MochiBrowserSheet`、`MochiGuideHost`；AI 设置：`MochiChipGroup`/`MochiChip`（Provider）、`MochiListTextFieldRow`、`MochiLoadingButton`、`MochiDialog`、`MochiListStatusChip` | 通知 4 开关仍为本地设置未接系统通知（WP-3 CONV-01）；无设备管理/改密/注销 UI（WP-3 SET）；AI 页脚「虚拟联系人」待 WP-5 修；About 有 `FreebuffZMark` Canvas 品牌标识（待 owner 确认 G10 边界） |
| 虚拟创建/资料/面板 `VirtualContactScreens.kt` | `MochiLazyCompactTitleScaffold`、`MochiBarButton`、`MochiAvatarFor`、`MochiListSection`/`MochiListRow`/`MochiListTextFieldRow`、`MochiTabRow`（7 Tab）、`MochiSwitch`、`MochiSegmentedControl`、`MochiExpandableText`、`MochiChipGroup`、`MochiLogView`、`MochiLoadingButton`、`MochiDialog`、`MochiToast`、`MochiEmptyState`；沙箱页 `MochiToolbarScaffold`/`MochiTitleBar`/`MochiComposerBar`/`MochiMessageRow`/`MochiMessageBubble`/`MochiLogView`/`MochiListStatusChip` | 7 Tab：策略/人格/代发/好友/记忆/日志/沙箱；代发仅好友+文字（VC-03 补群聊/媒体/横幅）；无按好友策略编辑/人格编辑/Run 详情/工作区浏览（VC-06 补）；创建页 footer 五连击描述待修正 |
| 分享/转发 | `MochiShareSheet`（`MochiSharePreview`/`MochiShareContact`/`MochiShareTarget`/`MochiShareAction`）、`MochiSelectionToolbar`、`MochiSheet` 目标选择；合并记录卡片视图 | 合并转发为文本 JSON（MSG-06/17 补结构化）；附件转发重传 |
| 展示/辅助 | `MochiLucideIcon`（全部图标）、`MochiRoundedRectangle`/`MochiCapsule`（形状）、`MochiProgressiveImage`（`MediaImage`）、`MochiSkeleton`、`MochiActivityIndicator`、`MochiProgressBar`、`MochiTaskProgressCard`、`MochiToast`、`MochiNotificationHost`、`MochiShowcaseScreen`（组件展示） | Coil 仅 `AppGraph.imageLoader`/`UiGlue.loadMediaBitmap` 基础设施（G2）；无 material3/material.icons/第三方 UI |

**未接入/待交付（对应 gap 报告）示例**：`MochiSwipeRow`（会话/联系人左滑）、`MochiLoadMore`（历史/朋友圈分页）、`MochiTabRow` 会话筛选、评论/点赞 Sheet 权限、动态卡片、`MochiDurationPicker` 完整禁言时长（后端已支持，UI 由 WP-3 补齐）、`MochiSearchToolbar` 全文搜索（WP-2）、`MochiPrivacyBox` 面板隐私（部分）、`MochiKeyboardToolbar` 沙箱 exec。所有新增 UI 必须继续仅使用 mochi 发布组件（G10 边界：布局原语/Image 允许，自写可复用控件禁止，需 owner 特批）。

**LLM/AI 相关**：BYOK Provider 预设（OpenAI/Anthropic/DeepSeek/OpenRouter/OpenCode Go/自定义）在 `AiSettingsScreen.kt`；七维人格/蒸馏/记忆来源标签在 `VirtualContactScreens.kt`；主页智能建议卡片（`HomeTab.kt` `/ai/suggestions`）。0.1.10 服务端画板式 blocks 建议卡片（`cards[].blocks`，无 HTML，Android 0.1.10 接入）与 AI 媒体消息（`image|file`）的客户端渲染由 0.1.10 更新本节。
