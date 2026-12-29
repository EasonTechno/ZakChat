package com.zakchat.android.ui

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Appearance
import com.zakchat.android.data.repository.AuthState
import com.zakchat.android.notification.NotificationCenter
import com.zakchat.android.notification.NotificationRouter
import com.zakchat.android.platform.UiPreferences
import com.zakchat.android.ui.glue.LocalBrowser
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.screens.AboutScreen
import com.zakchat.android.ui.screens.AiSettingsScreen
import com.zakchat.android.ui.screens.AppUpdateHost
import com.zakchat.android.ui.screens.AppearanceScreen
import com.zakchat.android.ui.screens.AuthScreen
import com.zakchat.android.ui.screens.ChatScreen
import com.zakchat.android.ui.screens.ContactProfileScreen
import com.zakchat.android.ui.screens.FriendRequestsScreen
import com.zakchat.android.ui.screens.GroupCreateScreen
import com.zakchat.android.ui.screens.GroupMembersScreen
import com.zakchat.android.ui.screens.GroupSettingsScreen
import com.zakchat.android.ui.screens.HomeTab
import com.zakchat.android.ui.screens.ImpersonationScreen
import com.zakchat.android.ui.screens.MeTab
import com.zakchat.android.ui.screens.MessagesTab
import com.zakchat.android.ui.screens.MomentComposeScreen
import com.zakchat.android.ui.screens.MomentsTab
import com.zakchat.android.ui.screens.NotificationsScreen
import com.zakchat.android.ui.screens.OnboardingScreen
import com.zakchat.android.ui.screens.ProfileEditScreen
import com.zakchat.android.ui.screens.RestoringSessionScreen
import com.zakchat.android.ui.screens.ServerConfigScreen
import com.zakchat.android.ui.screens.ShowcaseScreen
import com.zakchat.android.ui.screens.StorageScreen
import com.zakchat.android.ui.screens.VirtualContactCreateScreen
import com.zakchat.android.ui.screens.VirtualContactProfileScreen
import com.zakchat.android.ui.screens.VirtualControlPanelScreen
import com.zakchat.android.ui.screens.VirtualSandboxScreen
import com.zakchat.android.ui.screens.VirtualUnlockScreen
import com.zakchat.android.ui.settings.AccountSecurityScreen
import com.zakchat.android.ui.settings.ChatBackgroundHost
import com.zakchat.android.ui.settings.ChangePasswordScreen
import com.zakchat.android.ui.settings.DeleteAccountScreen
import com.zakchat.android.ui.settings.DeviceManagementScreen
import com.zakchat.android.ui.settings.SettingsRoutes
import kotlinx.collections.immutable.persistentListOf
import ui.feice.mochi.basic.MochiBrowserSheet
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiTabItem
import ui.feice.mochi.basic.MochiToastHost
import ui.feice.mochi.basic.ProvideMochiBrowserUriHandler
import ui.feice.mochi.basic.ProvideMochiTextToolbar
import ui.feice.mochi.basic.mochiSheetBackdrop
import ui.feice.mochi.basic.rememberMochiBrowserState
import ui.feice.mochi.basic.rememberMochiToastState
import ui.feice.mochi.effect.overscroll.ProvideMochiOverscroll
import ui.feice.mochi.effect.privacy.MochiPrivacyScreen
import ui.feice.mochi.icons.MochiIconStyle
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.ios.MochiIosTheme
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.navigation.MochiNavHost
import ui.feice.mochi.navigation.MochiTabScaffold
import ui.feice.mochi.navigation.rememberMochiNavigator
import ui.feice.mochi.navigation.rememberMochiTabScaffoldState
import ui.feice.mochi.theme.ColorSchemeMode
import ui.feice.mochi.theme.MochiDefaults
import ui.feice.mochi.theme.MochiGraphics
import ui.feice.mochi.theme.MochiGraphicsLevel
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.ThemeController
import ui.feice.mochi.theme.defaultTextStyles
import ui.feice.mochi.theme.mochiGlassMaterials
import ui.feice.mochi.theme.withSerifDisplay

/**
 * ZakChat 应用根：MochiTheme（含 AGSL 液态玻璃材质）、越界回弹、Mochi 文本选择工具栏、
 * 字符串路由导航栈与全局 Toast。所有页面与浮层都来自 mochi-compose。
 */
@Composable
fun ZakChatApp(graph: AppGraph) {
    val settings by graph.settings.settings.collectAsState()
    val context = LocalContext.current
    val uiPreferences = remember { UiPreferences.of(context) }
    val uiState by uiPreferences.state.collectAsState()
    val baseDensity = LocalDensity.current
    val scaledDensity = remember(baseDensity.density, baseDensity.fontScale, uiState.fontSize) {
        Density(baseDensity.density, baseDensity.fontScale * uiState.fontSize.scale)
    }
    val controller = remember { ThemeController(colorSchemeMode = ColorSchemeMode.MonetSystem) }
    LaunchedEffect(settings.appearance) {
        controller.colorSchemeMode = when (settings.appearance) {
            Appearance.System -> ColorSchemeMode.MonetSystem
            Appearance.Light -> ColorSchemeMode.MonetLight
            Appearance.Dark -> ColorSchemeMode.MonetDark
        }
    }
    LaunchedEffect(settings.seedColorArgb) {
        controller.keyColor = Color(settings.seedColorArgb)
    }
    LaunchedEffect(Unit) {
        graph.boot()
        graph.appUpdate.checkSilent()
    }
    // 液态玻璃材质：按官方 demo 用法默认启用 mochiGlassMaterials()（MochiGlassDefaults.Regular + MochiScrollEdge.Default）。
    // 仅当运行在模拟器 / 软件 GPU（SwiftShader 下 AGSL 会在 HWUI RenderThread 触发 SIGSEGV）时运行时自动回退为实色材质；
    // 真机硬件 GPU 始终按用户设置（默认开启）使用液态玻璃。
    // 软件 GPU / 模拟器（SwiftShader）上同步关闭着色器与模糊，避免 AGSL 在 HWUI RenderThread 触发 SIGSEGV；
    // 必须在首次组合前生效（不能等 LaunchedEffect），否则聊天页等首帧仍可能触发 AGSL 崩溃。
    val softwareGpu = remember {
        isSoftwareGpu().also { software ->
            if (software) {
                MochiGraphics.glslEnabled = false
                MochiGraphics.level = MochiGraphicsLevel.Mid
            }
        }
    }
    val liquidGlass = settings.liquidGlass && !softwareGpu
    val materials = remember(liquidGlass) {
        if (liquidGlass) mochiGlassMaterials() else ui.feice.mochi.theme.MochiMaterials(scrollEdge = null)
    }

    // 对齐 mochi 官方 demo 外观：标题（largeTitle / navTitle / headline / display）使用系统衬线字体（中文为宋体），正文与列表不变
    val serifTextStyles = remember { defaultTextStyles().withSerifDisplay() }
    val darkMode = when (settings.appearance) {
        Appearance.System -> isSystemInDarkTheme()
        Appearance.Light -> false
        Appearance.Dark -> true
    }
    val appContent: @Composable () -> Unit = {
        val authState by graph.auth.state.collectAsState()
        val pendingConversation by NotificationRouter.pending.collectAsState()
        val nav = rememberMochiNavigator(Routes.MAIN)
        val toast = rememberMochiToastState()
        val browser = rememberMochiBrowserState()
        val permissionLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { _ ->
            uiPreferences.markNotificationPrompted()
        }
        val readyKey = (authState as? AuthState.Ready)?.profile?.id
        LaunchedEffect(readyKey) {
            if (readyKey != null && pendingConversation == null) nav.popToRootImmediately()
        }
        // Android 13+ 首次进入主界面时申请通知权限（总开关关闭时不打扰；设置页始终提供授权状态与引导）
        LaunchedEffect(authState is AuthState.Ready, settings.notifyMessages, uiState.notificationPrompted) {
            if (authState !is AuthState.Ready) return@LaunchedEffect
            if (!settings.notifyMessages || uiState.notificationPrompted) return@LaunchedEffect
            uiPreferences.markNotificationPrompted()
            if (Build.VERSION.SDK_INT >= 33 &&
                ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
            ) {
                permissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS)
            }
        }
        // 通知点击深链：冷启动/热启动统一经 NotificationRouter 消费并路由到 chat/{id}
        LaunchedEffect(authState, pendingConversation) {
            val conversationId = pendingConversation ?: return@LaunchedEffect
            when (authState) {
                is AuthState.Ready -> {
                    if (com.zakchat.android.BuildConfig.DEBUG) {
                        android.util.Log.d("ZakChatNotify", "route pending conversation=$conversationId")
                    }
                    NotificationRouter.consume()
                    NotificationCenter.cancelConversationNotification(conversationId)
                    nav.popToRootImmediately()
                    nav.push(Routes.chat(conversationId))
                }
                is AuthState.LoggedOut -> NotificationRouter.consume()
                else -> Unit
            }
        }
        CompositionLocalProvider(
            LocalGraph provides graph,
            LocalNav provides nav,
            LocalToast provides toast,
            LocalBrowser provides browser,
            LocalDensity provides scaledDensity,
        ) {
            ProvideMochiBrowserUriHandler(browser) {
                ProvideMochiOverscroll {
                    ProvideMochiTextToolbar {
                        MochiPrivacyScreen(enabled = true) {
                            Box(Modifier.fillMaxSize().background(MochiDefaults.groupedBackground())) {
                                Box(Modifier.fillMaxSize().mochiSheetBackdrop(browser.sheetState)) {
                                    when (authState) {
                                        AuthState.Restoring -> RestoringSessionScreen()
                                        is AuthState.LoggedOut -> AuthScreen()
                                        is AuthState.NeedsProfile -> OnboardingScreen()
                                        is AuthState.Ready -> MochiNavHost(navigator = nav, modifier = Modifier.fillMaxSize()) { route ->
                                            ZakChatRoute(route, chatBackgroundId = uiState.chatBackground)
                                        }
                                    }
                                    MochiToastHost(toast)
                                }
                                MochiBrowserSheet(state = browser)
                                AppUpdateHost(graph)
                            }
                        }
                    }
                }
            }
        }
    }
    if (settings.iosTheme) {
        // mochi-ios：iOS 26.5 系统语义色 + iOS 控件配色 + iosMaterials；保留当前深浅模式、液态玻璃与衬线标题
        MochiIosTheme(
            isDark = darkMode,
            textStyles = serifTextStyles,
            glass = liquidGlass,
            blur = liquidGlass,
        ) {
            appContent()
        }
    } else {
        MochiTheme(controller = controller, textStyles = serifTextStyles, materials = materials) {
            appContent()
        }
    }
}

internal fun isSoftwareGpu(): Boolean {
    val fp = Build.FINGERPRINT.lowercase()
    val hw = Build.HARDWARE.lowercase()
    val product = Build.PRODUCT.lowercase()
    val model = Build.MODEL.lowercase()
    val manufacturer = Build.MANUFACTURER.lowercase()
    val board = Build.BOARD.lowercase()
    return fp.startsWith("generic") || fp.contains("emulator") || fp.contains("sdk_gphone") || fp.contains("sdk_phone") ||
        hw.contains("ranchu") || hw.contains("goldfish") || hw.contains("vbox") || hw.contains("emulator") ||
        board.contains("goldfish") || board.contains("ranchu") || board.contains("vbox") ||
        product.contains("sdk") || product.contains("emulator") ||
        model.contains("emulator") || model.contains("android sdk built for") ||
        manufacturer.contains("genymotion") || manufacturer.contains("google") && model.contains("sdk")
}

@Composable
private fun ZakChatRoute(route: String, chatBackgroundId: String) {
    val graph = LocalGraph.current
    when {
        route == Routes.MAIN -> MainTabsScreen()
        route.startsWith("chat/") -> {
            val conversationId = route.removePrefix("chat/")
            ChatBackgroundHost(backgroundId = chatBackgroundId) {
                ChatScreen(conversationId = conversationId)
            }
        }
        route == Routes.VIRTUAL_NEW -> VirtualContactCreateScreen()
        route.startsWith("virtual/") && route.endsWith("/unlock") ->
            VirtualUnlockScreen(virtualId = route.removePrefix("virtual/").removeSuffix("/unlock"))
        route.startsWith("virtual/") && route.endsWith("/panel") ->
            VirtualControlPanelScreen(virtualId = route.removePrefix("virtual/").removeSuffix("/panel"))
        route.startsWith("virtual/") && route.endsWith("/actas") ->
            ImpersonationScreen(virtualId = route.removePrefix("virtual/").removeSuffix("/actas"))
        route.startsWith("virtual/") && route.endsWith("/sandbox") ->
            VirtualSandboxScreen(virtualId = route.removePrefix("virtual/").removeSuffix("/sandbox"))
        route.startsWith("virtual/") -> VirtualContactProfileScreen(virtualId = route.removePrefix("virtual/"))
        route == Routes.CONTACT_REQUESTS -> FriendRequestsScreen()
        route == Routes.GROUP_NEW -> GroupCreateScreen()
        route.startsWith("group/") && route.endsWith("/settings") ->
            GroupSettingsScreen(groupId = route.removePrefix("group/").removeSuffix("/settings"))
        route.startsWith("group/") && route.endsWith("/members") ->
            GroupMembersScreen(groupId = route.removePrefix("group/").removeSuffix("/members"))
        route.startsWith("contact/") -> ContactProfileScreen(contactId = route.removePrefix("contact/"))
        route == Routes.MOMENT_COMPOSE -> MomentComposeScreen()
        route == Routes.PROFILE_EDIT -> ProfileEditScreen()
        route == Routes.SETTINGS_APPEARANCE -> AppearanceScreen()
        route == Routes.SETTINGS_AI -> AiSettingsScreen()
        route == Routes.SETTINGS_NOTIFICATIONS -> NotificationsScreen()
        route == Routes.SETTINGS_STORAGE -> StorageScreen()
        route == Routes.SETTINGS_ABOUT -> AboutScreen()
        route == Routes.SETTINGS_SERVER -> ServerConfigScreen()
        route == SettingsRoutes.ACCOUNT_SECURITY -> AccountSecurityScreen()
        route == SettingsRoutes.DEVICE_MANAGEMENT -> DeviceManagementScreen()
        route == SettingsRoutes.CHANGE_PASSWORD -> ChangePasswordScreen()
        route == SettingsRoutes.DELETE_ACCOUNT -> DeleteAccountScreen()
        route == Routes.SHOWCASE -> ShowcaseScreen()
        else -> MochiLazyCompactTitleScaffold(title = "页面不存在", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "找不到这个页面",
                    message = "返回上一页继续使用 ZakChat。",
                    icon = { MochiLucideIcon("circle-alert", size = 48.dp) },
                )
            }
        }
    }
}

@Composable
fun MainTabsScreen() {
    val graph = LocalGraph.current
    val conversations by graph.chat.conversations.collectAsState()
    val tabState = rememberMochiTabScaffoldState()
    var messagesPage by rememberSaveable { mutableIntStateOf(0) }
    val unread = conversations.sumOf { it.unreadCount }

    val tabs = remember(unread) {
        persistentListOf(
            MochiTabItem(
                label = "主页",
                selectedIcon = { tint -> MochiLucideIcon("house", tint = tint, style = MochiIconStyle.Filled) },
            ) { tint -> MochiLucideIcon("house", tint = tint) },
            MochiTabItem(
                label = "消息",
                selectedIcon = { tint -> MochiLucideIcon("message-circle", tint = tint, style = MochiIconStyle.Filled) },
                badge = if (unread > 0) unread.coerceAtMost(99).toString() else null,
            ) { tint -> MochiLucideIcon("message-circle", tint = tint) },
            MochiTabItem(
                label = "朋友圈",
                selectedIcon = { tint -> MochiLucideIcon("images", tint = tint, style = MochiIconStyle.Filled) },
            ) { tint -> MochiLucideIcon("images", tint = tint) },
            MochiTabItem(
                label = "我的",
                selectedIcon = { tint -> MochiLucideIcon("circle-user-round", tint = tint, style = MochiIconStyle.Filled) },
            ) { tint -> MochiLucideIcon("circle-user-round", tint = tint) },
        )
    }

    // 底栏常驻：主页展开列表可滚动后若底栏随滚动收起，收起回堆叠态（禁滚）时无法再通过滚动唤回底栏
    MochiTabScaffold(items = tabs, state = tabState, collapseOnScroll = false) { page ->
        when (page) {
            0 -> HomeTab(
                onOpenChats = {
                    messagesPage = 0
                    tabState.select(1)
                },
                onOpenContacts = {
                    messagesPage = 1
                    tabState.select(1)
                },
                onOpenMoments = { tabState.select(2) },
            )
            1 -> MessagesTab(page = messagesPage, onPageChange = { messagesPage = it })
            2 -> MomentsTab()
            else -> MeTab(onReplayGuide = {
                graph.settings.setGuideSeen(false)
                tabState.select(0)
            })
        }
    }
}
