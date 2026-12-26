package com.zakchat.android.ui.screens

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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.Appearance
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.data.repository.SyncStatus
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatBytes
import com.zakchat.android.ui.glue.hostOf
import kotlinx.collections.immutable.persistentListOf
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiMiniature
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
import ui.feice.mochi.markdown.MochiMarkdown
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
    val nav = LocalNav.current
    val settings by graph.settings.settings.collectAsState()
    val systemDark = isSystemInDarkTheme()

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
                    value = if (settings.appearance == Appearance.System) "系统壁纸（Material You）" else "系统壁纸 / 种子色",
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
    val settings by graph.settings.settings.collectAsState()

    MochiLazyCompactTitleScaffold(
        title = "通知",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "notify-messages") {
            MochiListSection(header = "消息通知", footer = "本地设置，接入服务端推送后生效。") {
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
        item(key = "notify-note") {
            MochiListSection {
                MochiListRow(title = "系统通知权限", subtitle = "通知权限将在接入推送时通过系统弹窗申请", leading = { MochiLucideIcon("shield") })
            }
        }
    }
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
                MochiListRow(title = "数据库", value = "SQLite / zakchat.db", leading = { MochiLucideIcon("database") })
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

private const val ABOUT_MARKDOWN = """## ZakChat

独立于 RainChat 的即时通讯客户端。Android 端使用 **Kotlin + Jetpack Compose** 与 **mochi-compose** 构建。

### 设计原则

- UI 组件 100% 来自 mochi-compose 及同项目模块
- 云端（Rust + PostgreSQL）为真相源 + 本地 SQLite 缓存分层，断网可离线使用
- 本地优先，所有联系人统一展示与交互

### 真实服务端联调（P3）

邮箱注册/登录（`/api/v1/auth/register|login`，主流邮箱域名白名单）、refresh 轮换、`/sync/bootstrap` 与 `sync_events` 增量游标、
WebSocket 开发通道 `/api/v1/realtime/ws`（保留 MobileIMSDK sidecar 适配接口）、媒体预签名直传 MinIO/S3（图片先压缩）、
虚拟联系人策略 / 记忆 / 代发 / 人格蒸馏 / 运行日志 / 沙箱控制面。

| 模块 | 说明 |
| --- | --- |
| 聊天 | 单聊、群聊、多图、文件、撤回、转发、离线待发队列与失败重试 |
| 联系人 | 真实好友申请、接受/拒绝、虚拟联系人自动通过 |
| 朋友圈 | 文字、最多 9 图、点赞与评论、图片预签名上传 |
"""

@Composable
fun AboutScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val settings by graph.settings.settings.collectAsState()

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
                MochiAvatar(initials = "ZC", size = 72.dp)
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
            }
        }
        item(key = "about-markdown") {
            MochiListSection(header = "产品说明") {
                Column(Modifier.fillMaxWidth().padding(14.dp)) {
                    MochiMarkdown(text = ABOUT_MARKDOWN)
                }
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
        item(key = "server-url") {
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
                    placeholder = "http://10.0.2.2:8080",
                    leading = { MochiLucideIcon("server", size = 20.dp) },
                    modifier = Modifier.fillMaxWidth(),
                )
                Text(
                    text = "默认指向模拟器宿主机（http://10.0.2.2:8080）；真实 Rust 服务端接口前缀 /api/v1（snake_case JSON，见 docs/openapi.yaml）。",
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
                MochiButton(
                    onClick = {
                        graph.settings.setApiBaseUrl(url)
                        status = "已保存 / ${hostOf(url).ifBlank { "未配置" }}"
                        toast.show("服务端地址已保存")
                    },
                    enabled = url.isNotBlank(),
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text("保存地址")
                }
                MochiLoadingButton(
                    onClick = {
                        if (testing) return@MochiLoadingButton
                        testing = true
                        status = "正在测试连接…"
                        scope.launch {
                            graph.settings.setApiBaseUrl(url)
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
                    title = "已保存地址",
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
                        "ws-connected" -> "WS 开发通道已连接"
                        "ws-connecting" -> "WS 连接中…"
                        "im-sidecar-unavailable" -> "MobileIMSDK sidecar 未启动（WS 通道工作）"
                        "im-credentials-failed" -> "IM 凭证获取失败"
                        else -> realtimeState
                    },
                    leading = { MochiLucideIcon("radio") },
                )
                MochiListRow(
                    title = "当前账号",
                    value = profile.email.ifBlank { profile.rainId.ifBlank { profile.id.take(8) } },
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
                MochiListRow(title = "实时", value = "WS /api/v1/realtime/ws（+ IM sidecar 适配接口）", leading = { MochiLucideIcon("radio") })
                MochiListRow(title = "虚拟联系人", value = "/api/v1/virtual-contacts/…（策略/记忆/蒸馏/沙箱）", leading = { MochiLucideIcon("sparkles") })
            }
        }
        item(key = "server-space") {
            Spacer(Modifier.height(24.dp))
        }
    }
}
