package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import kotlinx.coroutines.launch
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.repository.SyncStatus
import com.zakchat.android.ui.glue.LocalBrowser
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatBytes
import com.zakchat.android.ui.glue.hostOf
import com.zakchat.android.ui.settings.SettingsRoutes
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiCardStack
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiStat
import ui.feice.mochi.basic.MochiStatRow
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.chart.MochiBarChart
import ui.feice.mochi.chart.MochiChartPoint
import ui.feice.mochi.effect.privacy.MochiPrivacyStyle
import ui.feice.mochi.effect.privacy.mochiPrivacy
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.navigation.MochiLazyLargeTitleScaffold
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized
import java.util.Calendar

private data class MeInfoCard(
    val id: String,
    val title: String,
    val subtitle: String,
    val value: String,
    val icon: String,
    val route: String,
)

@Composable
fun MeTab(onReplayGuide: () -> Unit = {}) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val clipboard = LocalClipboardManager.current
    val browser = LocalBrowser.current
    val scope = rememberCoroutineScope()
    val browserSheet = rememberMochiSheetState()
    var browserUrl by rememberSaveable { mutableStateOf("") }
    var confirmLogout by remember { mutableStateOf(false) }
    val syncStatus by graph.sync.status.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()
    val messages by graph.chat.messages.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val moments by graph.moments.moments.collectAsState()
    val settings by graph.settings.settings.collectAsState()
    val mediaRevision by graph.media.revision.collectAsState()

    var mediaSize by remember { mutableStateOf(0L) }
    var cacheSize by remember { mutableStateOf(0L) }
    LaunchedEffect(mediaRevision) {
        mediaSize = graph.media.mediaDirSizeBytes()
        cacheSize = graph.media.cacheSizeBytes()
    }

    var idHidden by rememberSaveable { mutableStateOf(true) }
    var cardsExpanded by rememberSaveable { mutableStateOf(false) }

    val displayName = profile.nickname.ifBlank { "未设置昵称" }
    val cards = remember(mediaSize, settings.apiBaseUrl) {
        persistentListOf(
            MeInfoCard(
                id = "storage",
                title = "本地媒体",
                subtitle = "图片与文件占用",
                value = formatBytes(mediaSize),
                icon = "hard-drive",
                route = Routes.SETTINGS_STORAGE,
            ),
            MeInfoCard(
                id = "server",
                title = "服务端",
                subtitle = "Rust 服务 API 地址",
                value = hostOf(settings.apiBaseUrl).ifBlank { "未配置" },
                icon = "server",
                route = Routes.SETTINGS_SERVER,
            ),
            MeInfoCard(
                id = "version",
                title = "ZakChat",
                subtitle = "Android / ${com.zakchat.android.BuildConfig.VERSION_NAME}",
                value = "mochi 0.7.1",
                icon = "info",
                route = Routes.SETTINGS_ABOUT,
            ),
        )
    }

    val weekData = remember(messages) {
        val calendar = Calendar.getInstance().apply {
            set(Calendar.HOUR_OF_DAY, 0)
            set(Calendar.MINUTE, 0)
            set(Calendar.SECOND, 0)
            set(Calendar.MILLISECOND, 0)
        }
        val todayStart = calendar.timeInMillis
        val labels = arrayOf("周日", "周一", "周二", "周三", "周四", "周五", "周六")
        val list = ArrayList<Pair<String, Int>>()
        var total = 0
        for (offset in 6 downTo 0) {
            val dayStart = todayStart - offset * 86_400_000L
            val count = messages.count { it.createdAt >= dayStart && it.createdAt < dayStart + 86_400_000L }
            total += count
            val dayCalendar = Calendar.getInstance().apply { timeInMillis = dayStart }
            list += labels[dayCalendar.get(Calendar.DAY_OF_WEEK) - 1] to count
        }
        list to total
    }

    MochiLazyLargeTitleScaffold(title = "我的") {
        item(key = "me-profile") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatarFor(displayName, profile.avatarPath, 88.dp)
                Text(
                    text = displayName,
                    style = MochiTheme.textStyles.titleLarge.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                Text(
                    text = profile.bio.ifBlank { "写一句个性签名，让好友认识你" },
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
                Text(
                    text = "ZakID / ${profile.zakId.ifBlank { profile.id.take(8) }}" +
                        if (profile.email.isNotBlank()) " · ${profile.email}" else "",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.mochiPrivacy(
                        hidden = idHidden,
                        style = MochiPrivacyStyle.Frosted,
                        shape = MochiRoundedRectangle(8.dp),
                        onClick = { idHidden = !idHidden },
                    ),
                )
                Row(
                    modifier = Modifier.padding(top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    MochiButton(onClick = { nav.push(Routes.PROFILE_EDIT) }) {
                        Text("编辑资料")
                    }
                    MochiButton(
                        onClick = {
                            clipboard.setText(AnnotatedString(profile.zakId.ifBlank { profile.id }))
                            toast.show("已复制 ZakID")
                        },
                        style = MochiButtonStyle.Tonal,
                    ) {
                        Text("复制 ID")
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    MochiListStatusChip(
                        text = when (val st = syncStatus) {
                            is SyncStatus.Online -> "在线 · 已同步"
                            is SyncStatus.Syncing -> "同步中…"
                            is SyncStatus.Offline -> "离线 · 本地缓存"
                            SyncStatus.Idle -> "未同步"
                        },
                        containerColor = if (syncStatus is SyncStatus.Online) MochiTheme.colorScheme.primaryContainer else MochiTheme.colorScheme.secondaryContainer,
                        contentColor = if (syncStatus is SyncStatus.Online) MochiTheme.colorScheme.onPrimaryContainer else MochiTheme.colorScheme.onSecondaryContainer,
                    )
                    MochiListStatusChip(
                        text = if (profile.profileCompleted) "资料完整" else "资料待完善",
                        containerColor = if (profile.profileCompleted) MochiTheme.colorScheme.tertiaryContainer else MochiTheme.colorScheme.errorContainer,
                        contentColor = if (profile.profileCompleted) MochiTheme.colorScheme.onTertiaryContainer else MochiTheme.colorScheme.onErrorContainer,
                    )
                    MochiListStatusChip(
                        text = settings.appearance.label,
                        containerColor = MochiTheme.colorScheme.secondaryContainer,
                        contentColor = MochiTheme.colorScheme.onSecondaryContainer,
                    )
                }
            }
        }
        item(key = "me-stats") {
            MochiStatRow(Modifier.fillMaxWidth()) {
                MochiStat(value = conversations.size.toString(), label = "会话")
                MochiStat(value = messages.size.toString(), label = "消息")
                MochiStat(value = (contacts.size + virtuals.size).toString(), label = "联系人")
                MochiStat(value = moments.size.toString(), label = "动态")
            }
        }
        item(key = "me-cards") {
            MochiCardStack(
                items = cards,
                expanded = cardsExpanded,
                onExpandedChange = { cardsExpanded = it },
                key = { it.id },
                title = "我的数据卡片",
                collapseLabel = "收起",
                onCardClick = { card -> nav.push(card.route) },
            ) { card ->
                Row(
                    modifier = Modifier.fillMaxWidth().padding(16.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    MochiLucideIcon(card.icon, size = 24.dp)
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = card.title,
                            style = MochiTheme.textStyles.subhead.emphasized(),
                            color = MochiTheme.colorScheme.onSurface,
                        )
                        Text(
                            text = card.subtitle,
                            style = MochiTheme.textStyles.footnote,
                            color = MochiTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Text(
                        text = card.value,
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        if (weekData.second > 0) {
            item(key = "me-chart") {
                val points = weekData.first.map { MochiChartPoint(it.first, it.second.toFloat()) }.toImmutableList()
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = "近 7 天消息",
                        style = MochiTheme.textStyles.subhead.emphasized(),
                        color = MochiTheme.colorScheme.onSurface,
                    )
                    MochiBarChart(
                        points = points,
                        modifier = Modifier.fillMaxWidth().height(170.dp),
                    )
                }
            }
        }
        item(key = "me-settings") {
            MochiListSection(header = "设置") {
                MochiListRow(
                    title = "AI 设置",
                    subtitle = "Provider、模型与 API Key",
                    leading = { MochiLucideIcon("sparkles") },
                    chevron = true,
                    onClick = { nav.push(Routes.SETTINGS_AI) },
                )
                MochiListRow(
                    title = "外观",
                    subtitle = "深浅色、字体大小、聊天背景与主题色",
                    value = settings.appearance.label,
                    leading = { MochiLucideIcon("palette") },
                    chevron = true,
                    onClick = { nav.push(Routes.SETTINGS_APPEARANCE) },
                )
                MochiListRow(
                    title = "通知",
                    subtitle = "消息提醒、权限、声音与群聊免打扰",
                    value = if (settings.notifyMessages) "已开启" else "已关闭",
                    leading = { MochiLucideIcon("bell") },
                    chevron = true,
                    onClick = { nav.push(Routes.SETTINGS_NOTIFICATIONS) },
                )
                MochiListRow(
                    title = "缓存与存储",
                    subtitle = "本地媒体与临时缓存",
                    value = formatBytes(mediaSize + cacheSize),
                    leading = { MochiLucideIcon("hard-drive") },
                    chevron = true,
                    onClick = { nav.push(Routes.SETTINGS_STORAGE) },
                )
                MochiListRow(
                    title = "服务端",
                    subtitle = when (val st = syncStatus) {
                        is SyncStatus.Online -> "在线 · ${st.realtime.ifBlank { "ws" }}"
                        is SyncStatus.Offline -> "离线：${st.message.take(28)}"
                        is SyncStatus.Syncing -> "同步中…"
                        SyncStatus.Idle -> "Rust 服务 API 地址与同步"
                    },
                    value = hostOf(settings.apiBaseUrl).ifBlank { "默认" },
                    leading = { MochiLucideIcon("server") },
                    chevron = true,
                    onClick = { nav.push(Routes.SETTINGS_SERVER) },
                )
                MochiListRow(
                    title = "内置浏览器",
                    subtitle = "在应用内打开网页链接",
                    leading = { MochiLucideIcon("compass") },
                    chevron = true,
                    onClick = { browserSheet.show() },
                )
                MochiListRow(
                    title = "新手引导",
                    subtitle = "重新查看主页建议面板的分步提示",
                    leading = { MochiLucideIcon("sparkles") },
                    chevron = true,
                    onClick = { onReplayGuide() },
                )
                MochiListRow(
                    title = "关于 ZakChat",
                    value = com.zakchat.android.BuildConfig.VERSION_NAME,
                    leading = { MochiLucideIcon("info") },
                    chevron = true,
                    onClick = { nav.push(Routes.SETTINGS_ABOUT) },
                )
            }
        }
        item(key = "me-account") {
            MochiListSection(header = "账号", footer = "退出登录会清空本账号的本地缓存与媒体文件，并停止同步与实时连接。") {
                MochiListRow(
                    title = "账号安全",
                    subtitle = "设备管理、修改密码与注销账号",
                    leading = { MochiLucideIcon("shield") },
                    chevron = true,
                    onClick = { nav.push(SettingsRoutes.ACCOUNT_SECURITY) },
                )
                MochiListRow(
                    title = "邮箱",
                    value = profile.email.ifBlank { "旧版本地账号" },
                    leading = { MochiLucideIcon("mail") },
                )
                MochiListRow(
                    title = "资料状态",
                    value = if (profile.profileCompleted) "已完成" else "待完善",
                    leading = { MochiLucideIcon("badge-check") },
                )
                MochiListButton(
                    text = "退出登录",
                    destructive = true,
                    centered = true,
                    onClick = { confirmLogout = true },
                )
            }
        }
        item(key = "me-developer") {
            MochiListSection(header = "开发者", footer = "组件展示用于逐项验收 mochi 组件与设计系统。") {
                MochiListRow(
                    title = "组件展示 / 设计系统",
                    subtitle = "Button / Chip / CardStack / Sheet / LogView / Markdown / Lightbox…",
                    leading = { MochiLucideIcon("layout-grid") },
                    chevron = true,
                    onClick = { nav.push(Routes.SHOWCASE) },
                )
            }
        }

        item(key = "me-spacer") {
            Spacer(Modifier.height(24.dp))
        }
    }

    MochiDialog(
        visible = confirmLogout,
        onDismissRequest = { confirmLogout = false },
        title = "退出登录？",
        message = "将清空本账号的聊天记录、联系人、朋友圈缓存与本地媒体，并停止同步。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("退出登录", MochiDialogActionRole.Destructive) {
                confirmLogout = false
                scope.launch { graph.logout() }
            },
        ),
    )

    MochiSheet(state = browserSheet) {
        MochiSheetHeader(
            title = "内置浏览器",
            navigationIcon = {
                MochiBarIconButton(onClick = { browserSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(footer = "输入 http(s) 网址后将在应用内浏览器面板（MochiBrowserSheet）打开。") {
                MochiListTextFieldRow(
                    value = browserUrl,
                    onValueChange = { browserUrl = it.take(500) },
                    label = "网址",
                    placeholder = "https://",
                )
            }
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                MochiButton(
                    onClick = {
                        val raw = browserUrl.trim()
                        val normalized = when {
                            raw.startsWith("http://", ignoreCase = true) || raw.startsWith("https://", ignoreCase = true) -> raw
                            raw.contains('.') && !raw.contains(' ') -> "https://$raw"
                            else -> ""
                        }
                        if (normalized.isEmpty()) {
                            toast.show("请输入 http(s) 网址")
                            return@MochiButton
                        }
                        browserSheet.hide()
                        browserUrl = ""
                        browser.open(normalized)
                    },
                    enabled = browserUrl.isNotBlank(),
                ) {
                    Text("打开")
                }
            }
        }
    }
}
