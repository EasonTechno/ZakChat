package com.zakchat.android.ui.screens

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import com.zakchat.android.BuildConfig
import com.zakchat.android.data.model.Appearance
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.data.repository.SyncStatus
import com.zakchat.android.platform.ChatBackgrounds
import com.zakchat.android.platform.FontSizeOption
import com.zakchat.android.platform.UiPreferences
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatBytes
import com.zakchat.android.ui.glue.hostOf
import com.zakchat.android.ui.settings.ChatBackgroundPreview
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiMiniature
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiSelectionCheck
import ui.feice.mochi.basic.MochiSelectFrame
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.picker.MochiColorWell
import ui.feice.mochi.theme.ColorSchemeMode
import ui.feice.mochi.theme.MochiDefaults
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.ThemeController
import ui.feice.mochi.theme.emphasized
import ui.feice.mochi.utils.MochiPrerendered

@Composable
fun AppearanceScreen() {
    val graph = LocalGraph.current
    val context = LocalContext.current
    val settings by graph.settings.settings.collectAsState()
    val systemDark = isSystemInDarkTheme()
    val uiPreferences = remember { UiPreferences.of(context) }
    val uiState by uiPreferences.state.collectAsState()
    val darkMode = when (settings.appearance) {
        Appearance.System -> systemDark
        Appearance.Light -> false
        Appearance.Dark -> true
    }

    MochiLazyCompactTitleScaffold(
        title = "外观",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "appearance-modes") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "外观模式",
                    style = MochiTheme.textStyles.subhead,
                    color = MochiTheme.colorScheme.onSurface,
                    modifier = Modifier.padding(start = 4.dp, top = 6.dp),
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Appearance.entries.forEach { option ->
                        val selected = settings.appearance == option
                        val previewDark = when (option) {
                            Appearance.System -> systemDark
                            Appearance.Light -> false
                            Appearance.Dark -> true
                        }
                        val previewMode = when (option) {
                            Appearance.System -> if (systemDark) ColorSchemeMode.MonetDark else ColorSchemeMode.MonetLight
                            Appearance.Light -> ColorSchemeMode.MonetLight
                            Appearance.Dark -> ColorSchemeMode.MonetDark
                        }
                        Column(
                            modifier = Modifier.weight(1f),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            MochiSelectFrame(
                                selected = selected,
                                onClick = { graph.settings.setAppearance(option) },
                                modifier = Modifier.fillMaxWidth().aspectRatio(0.62f),
                                cornerRadius = 20.dp,
                            ) {
                                MochiPrerendered(
                                    key = "${option.name}-$previewDark",
                                    modifier = Modifier.fillMaxSize(),
                                ) {
                                    MochiTheme(controller = remember { ThemeController(colorSchemeMode = previewMode) }) {
                                        MochiMiniature(scale = 0.5f) {
                                            AppearancePreviewContent()
                                        }
                                    }
                                }
                            }
                            Text(
                                text = option.label,
                                style = MochiTheme.textStyles.subhead,
                                color = if (selected) MochiTheme.colorScheme.primary else MochiTheme.colorScheme.onSurfaceVariant,
                            )
                            MochiSelectionCheck(selected = selected)
                        }
                    }
                }
            }
        }
        item(key = "appearance-ios") {
            MochiListSection(header = "配色") {
                MochiListRow(
                    title = "iOS 配色",
                    subtitle = if (settings.iosTheme) "已开启" else "已关闭",
                    leading = { MochiLucideIcon("palette") },
                    trailing = {
                        MochiSwitch(
                            checked = settings.iosTheme,
                            onCheckedChange = { graph.settings.setIosTheme(it) },
                        )
                    },
                )
            }
        }
        item(key = "appearance-font") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "字体大小",
                    style = MochiTheme.textStyles.subhead,
                    color = MochiTheme.colorScheme.onSurface,
                    modifier = Modifier.padding(start = 4.dp, top = 6.dp),
                )
                MochiSegmentedControl(
                    selectedIndex = FontSizeOption.entries.indexOf(uiState.fontSize),
                    onSelect = { index ->
                        FontSizeOption.entries.getOrNull(index)?.let { uiPreferences.setFontSize(it) }
                    },
                    items = FontSizeOption.entries.map { it.label }.toImmutableList(),
                    modifier = Modifier.fillMaxWidth(),
                )
                MochiListSection {
                    MochiListRow(
                        title = "收到的消息",
                        subtitle = "你好，欢迎使用 ZakChat",
                        value = "12:30",
                        leading = { MochiLucideIcon("message-circle") },
                    )
                }
            }
        }
        item(key = "appearance-chat-background") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(
                    text = "聊天背景",
                    style = MochiTheme.textStyles.subhead,
                    color = MochiTheme.colorScheme.onSurface,
                    modifier = Modifier.padding(start = 4.dp, top = 6.dp),
                )
                ChatBackgrounds.options.chunked(4).forEach { rowOptions ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        rowOptions.forEach { option ->
                            val selected = uiState.chatBackground == option.id
                            Column(
                                modifier = Modifier.weight(1f),
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                MochiSelectFrame(
                                    selected = selected,
                                    onClick = { uiPreferences.setChatBackground(option.id) },
                                    modifier = Modifier.fillMaxWidth().aspectRatio(0.78f),
                                    cornerRadius = 18.dp,
                                ) {
                                    ChatBackgroundPreview(
                                        option = option,
                                        dark = darkMode,
                                        modifier = Modifier.fillMaxSize(),
                                    )
                                }
                                Text(
                                    text = option.label,
                                    style = MochiTheme.textStyles.footnote,
                                    color = if (selected) MochiTheme.colorScheme.primary else MochiTheme.colorScheme.onSurfaceVariant,
                                    maxLines = 1,
                                )
                                MochiSelectionCheck(selected = selected)
                            }
                        }
                        repeat(4 - rowOptions.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
        }
        item(key = "appearance-material") {
            MochiListSection(header = "材质", footer = "默认开启 AGSL 液态玻璃（MochiGlassDefaults.Regular + MochiScrollEdge.Default，API 33+ 硬件 GPU）；模拟器 / 软件 GPU 运行时自动回退为实色，真机保持液态玻璃。") {
                MochiListRow(
                    title = "液态玻璃（Liquid Glass）",
                    subtitle = if (settings.liquidGlass) "默认开启 / 模拟器自动回退实色" else "已手动关闭",
                    leading = { MochiLucideIcon("sparkles") },
                    trailing = {
                        MochiSwitch(
                            checked = settings.liquidGlass,
                            onCheckedChange = { graph.settings.setLiquidGlass(it) },
                        )
                    },
                )
            }
        }
        item(key = "appearance-seed") {
            MochiListSection(header = "主题色", footer = "Android 12+ 默认取系统壁纸主色；种子色在没有壁纸色时作为后备。") {
                MochiListRow(
                    title = "种子色",
                    subtitle = "点击色块打开 Mochi 取色面板",
                    leading = { MochiLucideIcon("palette") },
                    trailing = {
                        MochiColorWell(
                            color = Color(settings.seedColorArgb.toInt()),
                            onColorChange = { picked ->
                                graph.settings.setSeedColor(picked.toArgb().toLong() and 0xFFFFFFFFL)
                            },
                            title = "选择主题色",
                        )
                    },
                )
            }
        }
        item(key = "appearance-current") {
            MochiListSection(header = "当前生效") {
                MochiListRow(title = "外观", value = settings.appearance.label)
                MochiListRow(
                    title = "配色来源",
                    value = if (settings.iosTheme) "iOS 配色（mochi-ios）"
                    else if (settings.appearance == Appearance.System) "系统壁纸（Material You）" else "系统壁纸 / 种子色",
                )
                MochiListRow(title = "种子色", value = String.format("#%06X", settings.seedColorArgb.toInt() and 0xFFFFFF))
            }
        }
    }
}

@Composable
private fun AppearancePreviewContent() {
    Column(
        modifier = Modifier.fillMaxSize().background(MochiDefaults.groupedBackground()).padding(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        MochiListSection {
            MochiListRow(
                title = "消息",
                leading = { MochiLucideIcon("message-circle", size = 16.dp) },
                value = "3",
            )
        }
        MochiListSection {
            MochiListRow(
                title = "消息提醒",
                trailing = { MochiSwitch(checked = true, onCheckedChange = null) },
            )
        }
    }
}

@Composable
fun NotificationsScreen() {
    val graph = LocalGraph.current
    val context = LocalContext.current
    val settings by graph.settings.settings.collectAsState()
    val uiPreferences = remember { UiPreferences.of(context) }
    val uiState by uiPreferences.state.collectAsState()
    var resumeTick by remember { mutableIntStateOf(0) }
    val lifecycleOwner = context as? androidx.lifecycle.LifecycleOwner
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) resumeTick += 1
        }
        lifecycleOwner?.lifecycle?.addObserver(observer)
        onDispose { lifecycleOwner?.lifecycle?.removeObserver(observer) }
    }
    val runtimePermissionGranted = remember(resumeTick) {
        if (Build.VERSION.SDK_INT >= 33) {
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
        } else {
            true
        }
    }
    val notificationsEnabled = remember(resumeTick) { NotificationManagerCompat.from(context).areNotificationsEnabled() }
    val canNotify = runtimePermissionGranted && notificationsEnabled
    val permissionLauncher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { _ ->
        resumeTick += 1
        uiPreferences.markNotificationPrompted()
    }

    MochiLazyCompactTitleScaffold(
        title = "通知",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "notify-permission") {
            MochiListSection(header = "通知权限") {
                MochiListRow(
                    title = "系统通知",
                    subtitle = when {
                        !notificationsEnabled -> "已在系统设置中关闭"
                        Build.VERSION.SDK_INT >= 33 && !runtimePermissionGranted -> "未授予通知权限"
                        else -> "已允许发送新消息通知"
                    },
                    value = if (canNotify) "已开启" else "未开启",
                    leading = { MochiLucideIcon(if (canNotify) "bell" else "bell-off") },
                )
            }
        }
        if (!canNotify) {
            item(key = "notify-permission-actions") {
                MochiListSection {
                    if (Build.VERSION.SDK_INT >= 33 && !runtimePermissionGranted) {
                        MochiListButton(
                            text = "允许通知",
                            onClick = { permissionLauncher.launch(Manifest.permission.POST_NOTIFICATIONS) },
                        )
                    }
                    MochiListButton(
                        text = "系统通知设置",
                        onClick = { openAppNotificationSettings(context) },
                    )
                }
            }
        }
        item(key = "notify-messages") {
            MochiListSection(header = "消息通知") {
                MochiListRow(
                    title = "新消息通知",
                    subtitle = "收到新消息时提醒",
                    leading = { MochiLucideIcon("bell") },
                    trailing = {
                        MochiSwitch(
                            checked = settings.notifyMessages,
                            onCheckedChange = { graph.settings.setNotifyMessages(it) },
                        )
                    },
                )
                MochiListRow(
                    title = "提示音",
                    subtitle = "新消息到达时播放提示音",
                    leading = { MochiLucideIcon("volume-2") },
                    enabled = settings.notifyMessages,
                    trailing = {
                        MochiSwitch(
                            checked = settings.notifySound,
                            onCheckedChange = { graph.settings.setNotifySound(it) },
                            enabled = settings.notifyMessages,
                        )
                    },
                )
                MochiListRow(
                    title = "震动",
                    subtitle = "新消息到达时震动提醒",
                    leading = { MochiLucideIcon("smartphone") },
                    enabled = settings.notifyMessages,
                    trailing = {
                        MochiSwitch(
                            checked = settings.notifyVibrate,
                            onCheckedChange = { graph.settings.setNotifyVibrate(it) },
                            enabled = settings.notifyMessages,
                        )
                    },
                )
                MochiListRow(
                    title = "锁屏显示消息内容",
                    subtitle = "关闭后锁屏仅显示通用新消息提示",
                    leading = { MochiLucideIcon("eye-off") },
                    enabled = settings.notifyMessages,
                    trailing = {
                        MochiSwitch(
                            checked = uiState.lockScreenContent,
                            onCheckedChange = { uiPreferences.setLockScreenContent(it) },
                            enabled = settings.notifyMessages,
                        )
                    },
                )
            }
        }
        item(key = "notify-groups") {
            MochiListSection(header = "群聊") {
                MochiListRow(
                    title = "群消息免打扰",
                    subtitle = "默认关闭所有群聊的消息提醒",
                    leading = { MochiLucideIcon("users-round") },
                    trailing = {
                        MochiSwitch(
                            checked = settings.groupDnd,
                            onCheckedChange = { graph.settings.setGroupDnd(it) },
                        )
                    },
                )
            }
        }
    }
}

private fun openAppNotificationSettings(context: android.content.Context) {
    val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
            putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
    } else {
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
            data = Uri.parse("package:${context.packageName}")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
    }
    runCatching { context.startActivity(intent) }
}

@Composable
fun StorageScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val mediaRevision by graph.media.revision.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()
    val messages by graph.chat.messages.collectAsState()
    var mediaSize by remember { mutableStateOf(0L) }
    var cacheSize by remember { mutableStateOf(0L) }
    var refreshTick by remember { mutableStateOf(0) }

    LaunchedEffect(mediaRevision, refreshTick) {
        mediaSize = graph.media.mediaDirSizeBytes()
        cacheSize = graph.media.cacheSizeBytes()
    }

    MochiLazyCompactTitleScaffold(
        title = "缓存与存储",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "storage-usage") {
            MochiListSection(header = "本地存储") {
                MochiListRow(
                    title = "本地媒体",
                    subtitle = "聊天与朋友圈图片、文件",
                    value = formatBytes(mediaSize),
                    leading = { MochiLucideIcon("hard-drive") },
                )
                MochiListRow(
                    title = "临时缓存",
                    subtitle = "相机临时文件与图片内存缓存",
                    value = formatBytes(cacheSize),
                    leading = { MochiLucideIcon("database") },
                )
                MochiListRow(
                    title = "会话",
                    value = "${conversations.size} 个",
                    leading = { MochiLucideIcon("message-circle") },
                )
                MochiListRow(
                    title = "消息",
                    value = "${messages.size} 条",
                    leading = { MochiLucideIcon("message-square") },
                )
            }
        }
        item(key = "storage-clear") {
            MochiListSection(footer = "清理只删除相机临时文件与图片内存缓存，不删除聊天中的媒体。") {
                MochiListButton(
                    text = "清理临时缓存",
                    onClick = {
                        scope.launch {
                            graph.media.clearCaches()
                            refreshTick += 1
                            toast.show("临时缓存已清理")
                        }
                    },
                )
            }
        }
        item(key = "storage-location") {
            MochiListSection(header = "数据位置", footer = "数据库与媒体保存在应用私有目录；卸载应用即清除本机数据。") {
                MochiListRow(title = "数据库", value = "SQLite", leading = { MochiLucideIcon("database") })
                MochiListRow(title = "媒体目录", value = "files/media", leading = { MochiLucideIcon("folder") })
                MochiListRow(title = "设置", value = "SharedPreferences", leading = { MochiLucideIcon("settings-2") })
            }
        }
        item(key = "storage-back") {
            Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                MochiButton(onClick = { nav.pop() }, style = MochiButtonStyle.Tonal) {
                    Text("返回")
                }
            }
        }
    }
}

/** 与 launcher adaptive / legacy / round 图标同一几何路径的 Freebuff 风格 Z 标记（关于页使用）。 */
@Composable
private fun FreebuffZMark(size: androidx.compose.ui.unit.Dp) {
    Canvas(modifier = Modifier.size(size)) {
        val side = this.size.minDimension
        val s = side / 108f
        drawRoundRect(
            color = Color(0xFF1D4ED8),
            topLeft = Offset.Zero,
            size = Size(side, side),
            cornerRadius = CornerRadius(side * 0.22f),
        )
        val path = Path().apply {
            moveTo(33.5f * s, 35.5f * s)
            lineTo(74.5f * s, 35.5f * s)
            lineTo(33.5f * s, 72.5f * s)
            lineTo(74.5f * s, 72.5f * s)
        }
        drawPath(
            path = path,
            color = Color.White,
            style = Stroke(width = 11.2f * s, cap = StrokeCap.Round, join = StrokeJoin.Round),
        )
    }
}

@Composable
fun AboutScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val settings by graph.settings.settings.collectAsState()
    var checkingUpdate by remember { mutableStateOf(false) }

    MochiLazyCompactTitleScaffold(
        title = "关于 ZakChat",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "about-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                FreebuffZMark(size = 72.dp)
                Text(
                    text = "ZakChat",
                    style = MochiTheme.textStyles.largeTitle.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                Text(
                    text = "版本 ${com.zakchat.android.BuildConfig.VERSION_NAME} / Android",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    MochiListStatusChip(
                        text = "mochi-compose 0.7.1",
                        containerColor = MochiTheme.colorScheme.primaryContainer,
                        contentColor = MochiTheme.colorScheme.onPrimaryContainer,
                    )
                    MochiListStatusChip(
                        text = "P3",
                        containerColor = MochiTheme.colorScheme.secondaryContainer,
                        contentColor = MochiTheme.colorScheme.onSecondaryContainer,
                    )
                }
            }
        }
        item(key = "about-rows") {
            MochiListSection(header = "应用") {
                MochiListRow(title = "版本", value = "${com.zakchat.android.BuildConfig.VERSION_NAME}", leading = { MochiLucideIcon("info") })
                MochiListRow(title = "UI 组件库", value = "mochi-compose 0.7.1", leading = { MochiLucideIcon("palette") })
                MochiListRow(title = "图标", value = "mochi-icons / Lucide", leading = { MochiLucideIcon("sparkles") })
                MochiListRow(title = "本地缓存", value = "SQLite + 媒体目录", leading = { MochiLucideIcon("database") })
                MochiListRow(
                    title = "服务端",
                    value = hostOf(settings.apiBaseUrl).ifBlank { "未连接" },
                    leading = { MochiLucideIcon("server") },
                )
                MochiListRow(
                    title = "检查更新",
                    subtitle = if (checkingUpdate) "正在检查…" else "软件内下载并安装最新 APK",
                    value = com.zakchat.android.BuildConfig.VERSION_NAME,
                    leading = { MochiLucideIcon("refresh-cw") },
                    chevron = true,
                    enabled = !checkingUpdate,
                    onClick = {
                        if (checkingUpdate) return@MochiListRow
                        checkingUpdate = true
                        scope.launch {
                            val result = graph.appUpdate.checkNow(silent = false)
                            checkingUpdate = false
                            when (result) {
                                is com.zakchat.android.data.update.UpdateCheckResult.UpToDate -> toast.show("已是最新版本")
                                is com.zakchat.android.data.update.UpdateCheckResult.Available -> toast.show("发现新版本 ${result.info.versionName}")
                                is com.zakchat.android.data.update.UpdateCheckResult.Error -> toast.show("检查更新失败：${result.message}")
                            }
                        }
                    },
                )
            }
        }
        item(key = "about-dev") {
            MochiListSection(header = "开发者") {
                MochiListRow(
                    title = "组件展示 / 设计系统",
                    subtitle = "逐项验收 mochi 组件",
                    leading = { MochiLucideIcon("layout-grid") },
                    chevron = true,
                    onClick = { nav.push(Routes.SHOWCASE) },
                )
            }
        }
    }
}

@Composable
fun ServerConfigScreen() {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val settings by graph.settings.settings.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val syncStatus by graph.sync.status.collectAsState()
    val realtimeState by graph.sync.realtimeState.collectAsState()
    var url by rememberSaveable(settings.apiBaseUrl) { mutableStateOf(settings.apiBaseUrl) }
    var status by remember { mutableStateOf<String?>(null) }
    var testing by remember { mutableStateOf(false) }

    MochiLazyCompactTitleScaffold(
        title = "服务端",
        navigationIcon = { MochiBackButton() },
    ) {
        if (BuildConfig.DEBUG) item(key = "server-url") {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "API 地址",
                    style = MochiTheme.textStyles.subhead,
                    color = MochiTheme.colorScheme.onSurface,
                    modifier = Modifier.padding(start = 4.dp, top = 6.dp),
                )
                MochiTextField(
                    value = url,
                    onValueChange = { url = it.trim() },
                    placeholder = BuildConfig.ZAKCHAT_DEFAULT_API_BASE_URL,
                    leading = { MochiLucideIcon("server", size = 20.dp) },
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    text = "请输入包含协议的服务端地址，不需要添加 /api/v1。",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 4.dp),
                )
            }
        }
        item(key = "server-actions") {
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (BuildConfig.DEBUG) MochiButton(
                    onClick = {
                        graph.settings.setApiBaseUrl(url)
                        status = "已保存 / ${hostOf(url).ifBlank { "未配置" }}"
                        toast.show("服务端地址已保存")
                    },
                    enabled = url.isNotBlank(),
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text("保存")
                }
                MochiLoadingButton(
                    onClick = {
                        if (testing) return@MochiLoadingButton
                        testing = true
                        status = "正在测试连接…"
                        scope.launch {
                            if (BuildConfig.DEBUG) graph.settings.setApiBaseUrl(url)
                            val result = graph.api.health()
                            testing = false
                            if (result.isSuccess) {
                                status = "连接成功"
                                toast.show("连接成功")
                            } else {
                                val err = result.exceptionOrNull()
                                val message = (err as? ApiException)?.userMessage() ?: err?.message ?: "未知错误"
                                status = "连接失败：$message"
                                toast.show("连接失败：$message")
                            }
                        }
                    },
                    text = "测试连接",
                    loading = testing,
                    enabled = url.isNotBlank() && !testing,
                )
            }
        }
        item(key = "server-status") {
            MochiListSection(header = "连接状态", footer = "断网时本地缓存仍可用；恢复网络后每 6 秒自动重试同步并投递离线待发消息。") {
                MochiListRow(
                    title = "当前状态",
                    value = status ?: "未测试",
                    leading = { MochiLucideIcon("server") },
                )
                MochiListRow(
                    title = "服务端地址",
                    value = hostOf(settings.apiBaseUrl).ifBlank { "未配置" },
                    leading = { MochiLucideIcon("link") },
                )
                MochiListRow(
                    title = "同步状态",
                    value = when (val st = syncStatus) {
                        is SyncStatus.Online -> "在线 · 已同步"
                        is SyncStatus.Offline -> "离线：${st.message.take(32)}"
                        is SyncStatus.Syncing -> "同步中…"
                        SyncStatus.Idle -> "未启动"
                    },
                    leading = { MochiLucideIcon("refresh-cw") },
                )
                MochiListRow(
                    title = "实时通道",
                    value = when (realtimeState) {
                        "ws-connected" -> "实时通道已连接"
                        "ws-connecting" -> "实时通道连接中…"
                        "ws-disconnected" -> "实时通道等待重连"
                        "im-sidecar-unavailable" -> "MobileIMSDK sidecar 未启动（WS 通道工作）"
                        "im-credentials-failed" -> "IM 凭证获取失败"
                        else -> realtimeState
                    },
                    leading = { MochiLucideIcon("radio") },
                )
                MochiListRow(
                    title = "当前账号",
                    value = profile.email.ifBlank { profile.zakId.ifBlank { profile.id.take(8) } },
                    leading = { MochiLucideIcon("circle-user-round") },
                )
                MochiListRow(
                    title = "设备 ID",
                    value = graph.session.deviceId.take(8) + "…",
                    leading = { MochiLucideIcon("smartphone") },
                )
            }
        }
        item(key = "server-sync") {
            Box(Modifier.fillMaxWidth().padding(top = 4.dp), contentAlignment = Alignment.Center) {
                MochiButton(
                    onClick = {
                        graph.requestSync()
                        toast.show("已触发同步")
                    },
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text("立即同步")
                }
            }
        }
        item(key = "server-contract") {
            MochiListSection(header = "接口契约（真实服务端）") {
                MochiListRow(title = "健康检查", value = "GET /healthz · /readyz", leading = { MochiLucideIcon("circle-check") })
                MochiListRow(title = "认证", value = "POST /api/v1/auth/register · login · refresh", leading = { MochiLucideIcon("key-round") })
                MochiListRow(title = "同步", value = "GET /api/v1/sync/bootstrap · events?cursor=", leading = { MochiLucideIcon("refresh-cw") })
                MochiListRow(title = "会话与消息", value = "/api/v1/conversations · messages", leading = { MochiLucideIcon("message-circle") })
                MochiListRow(title = "实时", value = if (BuildConfig.DEBUG) "WS /api/v1/realtime/ws" else "WSS /api/v1/realtime/ws", leading = { MochiLucideIcon("radio") })
            }
        }
        item(key = "server-space") {
            Spacer(Modifier.height(24.dp))
        }
    }
}
