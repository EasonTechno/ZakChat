package com.zakchat.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatGroupStamp
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonDefaults
import ui.feice.mochi.basic.MochiButtonGroup
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiStat
import ui.feice.mochi.basic.MochiStatRow
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.anim.MochiSprings
import ui.feice.mochi.basic.Text
import ui.feice.mochi.chart.MochiBarChart
import ui.feice.mochi.chart.MochiChartPoint
import ui.feice.mochi.effect.content.MochiBlurCrossfade
import ui.feice.mochi.effect.content.MochiBlurTransition
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListCard
import ui.feice.mochi.list.MochiListDefaults
import ui.feice.mochi.list.MochiListIconTile
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.navigation.MochiGuideHost
import ui.feice.mochi.navigation.MochiGuideStep
import ui.feice.mochi.navigation.MochiLargeTitleScaffold
import ui.feice.mochi.navigation.mochiGuideAnchor
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

private enum class HomeCardType(val title: String, val icon: String, val subtitle: String) {
    Schedule("智能日程", "calendar", "今天的安排一眼看懂"),
    Reply("待处理消息", "inbox", "未读会话与好友申请"),
    Summary("今日总结", "book-open", "今天的数据小结"),
    Advice("智能建议", "lightbulb", "基于当前状态的建议"),
    Control("智能控制", "sliders-horizontal", "快捷开关与常用操作"),
}

private fun startOfTodayMillis(): Long {
    val calendar = Calendar.getInstance()
    calendar.set(Calendar.HOUR_OF_DAY, 0)
    calendar.set(Calendar.MINUTE, 0)
    calendar.set(Calendar.SECOND, 0)
    calendar.set(Calendar.MILLISECOND, 0)
    return calendar.timeInMillis
}

@Composable
private fun homeCardAccent(type: HomeCardType): Color {
    val cs = MochiTheme.colorScheme
    return when (type) {
        HomeCardType.Schedule -> cs.primary
        HomeCardType.Reply -> cs.tertiary
        HomeCardType.Summary -> cs.secondary
        HomeCardType.Advice -> cs.primary
        HomeCardType.Control -> cs.onSurfaceVariant
    }
}

private data class AdviceItem(
    val title: String,
    val subtitle: String,
    val icon: String,
    val onClick: () -> Unit,
)

/**
 * 主页：RainChat 风格「三层景深」建议面板（非滚动卡片列表）。
 * 固定五张卡：智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制；
 * 当前焦点是一张前景大卡，其余四张是悬浮在四周的胶囊，轻点胶囊即与前景互换。
 * 全部内容由本机真实数据派生、无演示数据；每张卡都有空状态；全套 mochi 组件 + 连续圆角 + 按压高光 + 融球按钮组。
 */
@Composable
fun HomeTab(
    onOpenChats: () -> Unit,
    onOpenContacts: () -> Unit,
    onOpenMoments: () -> Unit,
) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()

    val allConversations by graph.chat.conversations.collectAsState()
    val conversations = remember(allConversations) { allConversations.filter { it.impersonatorId == null } }
    val messages by graph.chat.messages.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val requests by graph.contacts.requests.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val allGroups by graph.groups.groups.collectAsState()
    val groups = remember(allGroups) { allGroups.filter { it.ownerId == com.zakchat.android.data.model.ME_ID || com.zakchat.android.data.model.ME_ID in it.memberIds } }
    val moments by graph.moments.moments.collectAsState()
    val settings by graph.settings.settings.collectAsState()

    val todayStart = remember { startOfTodayMillis() }
    val dateLabel = remember { SimpleDateFormat("M月d日 EEEE", Locale.CHINA).format(Date()) }

    fun conversationTitle(conv: Conversation): String = when (conv.kind) {
        ConversationKind.Group -> groups.firstOrNull { it.id == conv.groupId }?.name ?: conv.title
        ConversationKind.Virtual -> virtuals.firstOrNull { it.id == conv.peerId }?.name ?: conv.title
        ConversationKind.Direct -> contacts.firstOrNull { it.id == conv.peerId }?.name ?: conv.title
    }.ifBlank { "未命名会话" }

    fun conversationIcon(conv: Conversation): String = if (conv.kind == ConversationKind.Group) "users-round" else "message-circle"

    val unreadConversations = conversations.filter { it.unreadCount > 0 }.sortedByDescending { it.lastMessageAt }
    val totalUnread = conversations.sumOf { it.unreadCount }
    val pendingRequests = requests.count { it.status == FriendRequestStatus.Pending }
    val peopleCount = contacts.size + virtuals.size

    val todayMessages = remember(messages, todayStart) { messages.filter { it.createdAt >= todayStart } }
    val todayActivity = remember(todayMessages, conversations) {
        todayMessages.groupBy { it.conversationId }.mapNotNull { (id, list) ->
            conversations.firstOrNull { it.id == id }?.let { conversation ->
                conversation to list.maxByOrNull { it.createdAt }!!
            }
        }.sortedByDescending { it.second.createdAt }
    }
    val todayMoments = remember(moments, todayStart) { moments.count { it.createdAt >= todayStart } }
    val todayContactsAdded = remember(contacts, virtuals, todayStart) {
        contacts.count { it.createdAt >= todayStart } + virtuals.count { it.createdAt >= todayStart }
    }
    val todaySent = todayMessages.count { it.outgoing }
    val todayReceived = todayMessages.size - todaySent

    val weekData = remember(messages) {
        val today = startOfTodayMillis()
        val labels = arrayOf("周日", "周一", "周二", "周三", "周四", "周五", "周六")
        val points = ArrayList<Pair<String, Int>>()
        var total = 0
        for (offset in 6 downTo 0) {
            val dayStart = today - offset * 86_400_000L
            val count = messages.count { it.createdAt >= dayStart && it.createdAt < dayStart + 86_400_000L }
            total += count
            val calendar = Calendar.getInstance().apply { timeInMillis = dayStart }
            points += labels[calendar.get(Calendar.DAY_OF_WEEK) - 1] to count
        }
        points to total
    }

    val scheduleEmpty = todayActivity.isEmpty() && todayMoments == 0
    val replyEmpty = unreadConversations.isEmpty() && pendingRequests == 0
    val summaryEmpty = todayMessages.isEmpty() && todayMoments == 0 && todayContactsAdded == 0
    val controlEmpty = conversations.isEmpty() && requests.isEmpty()

    val adviceItems: List<AdviceItem> = buildList {
        if (totalUnread > 0) {
            add(
                AdviceItem(
                    title = "回复 $totalUnread 条未读消息",
                    subtitle = "${unreadConversations.size} 个会话等待查看",
                    icon = "message-circle",
                    onClick = onOpenChats,
                ),
            )
        }
        if (pendingRequests > 0) {
            add(
                AdviceItem(
                    title = "处理 $pendingRequests 条好友申请",
                    subtitle = "在「新的朋友」查看申请记录",
                    icon = "user-round-plus",
                    onClick = { nav.push(Routes.CONTACT_REQUESTS) },
                ),
            )
        }
        if (peopleCount == 0) {
            add(
                AdviceItem(
                    title = "添加第一位好友",
                    subtitle = "在「新的朋友」输入好友 ID 即可添加",
                    icon = "user-round-plus",
                    onClick = { nav.push(Routes.CONTACT_REQUESTS) },
                ),
            )
        }
        if (todayMoments == 0) {
            add(
                AdviceItem(
                    title = "发布今日动态",
                    subtitle = "记录今天的生活，最多 9 张图片",
                    icon = "images",
                    onClick = { nav.push(Routes.MOMENT_COMPOSE) },
                ),
            )
        }
        if (groups.isEmpty() && peopleCount > 0) {
            add(
                AdviceItem(
                    title = "发起群聊",
                    subtitle = "邀请好友加入群聊",
                    icon = "users-round",
                    onClick = { nav.push(Routes.GROUP_NEW) },
                ),
            )
        }
    }

    val summaries = listOf(
        if (scheduleEmpty) "今日暂无日程" else "${todayActivity.size} 个会话 · ${todayMoments} 条动态",
        if (replyEmpty) "暂无待处理消息" else "$totalUnread 条未读 · $pendingRequests 条申请",
        if (summaryEmpty) "今天还没有记录" else "消息 ${todayMessages.size} · 动态 ${todayMoments} · 新增 ${todayContactsAdded}",
        if (adviceItems.isEmpty()) "暂时没有建议" else "${adviceItems.size} 条建议待查看",
        if (controlEmpty) "暂无可控制的会话" else "未读 $totalUnread · 通知${if (settings.notifyMessages) "开启" else "关闭"}",
    )
    val empties = listOf(scheduleEmpty, replyEmpty, summaryEmpty, adviceItems.isEmpty(), controlEmpty)

    var focusIndex by rememberSaveable { mutableIntStateOf(0) }
    var slideDirection by remember { mutableIntStateOf(1) }
    val types = HomeCardType.entries
    val focusType = types[focusIndex]
    val pillIndices = types.indices.filter { it != focusIndex }

    // 卡片 / 胶囊切换：mochi 官方模糊过渡 + 弹簧（MochiBlurCrossfade + MochiSprings），带轻微上/下方向滑动
    val cardTransition = remember {
        MochiBlurTransition(
            blur = 8.dp,
            scale = 0.92f,
            slide = 0.16f,
            enter = MochiSprings.smooth(440, visibilityThreshold = 0.001f),
            exit = MochiSprings.smooth(240, visibilityThreshold = 0.001f),
            overflow = 16.dp,
        )
    }
    val pillTransition = remember {
        MochiBlurTransition(
            blur = 6.dp,
            scale = 0.9f,
            slide = 0f,
            enter = MochiSprings.crisp(360, visibilityThreshold = 0.001f),
            exit = MochiSprings.smooth(200, visibilityThreshold = 0.001f),
            overflow = 14.dp,
        )
    }

    fun selectCard(index: Int) {
        if (index == focusIndex) return
        slideDirection = if (index > focusIndex) 1 else -1
        focusIndex = index
    }

    // 首次使用分步引导（MochiGuideHost）：先介绍前景卡，再介绍浮动玻璃胶囊。
    var guideStage by rememberSaveable { mutableIntStateOf(0) }
    val guideStep: MochiGuideStep? = when {
        settings.guideSeen -> null
        guideStage == 0 -> MochiGuideStep(
            anchorKey = "home-focus",
            title = "智能建议主页",
            message = "一张前景卡片加四枚悬浮玻璃胶囊，内容全部来自本机真实状态。",
        )
        guideStage == 1 -> MochiGuideStep(
            anchorKey = "home-pill",
            title = "轻点浮动胶囊切换",
            message = "点任意胶囊把它切到前景，卡片之间使用弹簧模糊过渡。",
        )
        else -> null
    }

    fun markAllRead() {
        scope.launch {
            conversations.filter { it.unreadCount > 0 }.forEach { graph.chat.markRead(it.id) }
            toast.show("已全部标为已读")
        }
    }

    MochiGuideHost(
        step = guideStep,
        onDismiss = {
            if (guideStage < 1) {
                guideStage += 1
            } else {
                guideStage = 0
                graph.settings.setGuideSeen(true)
            }
        },
        modifier = Modifier.fillMaxSize(),
    ) {
        MochiLargeTitleScaffold(
            title = "主页",
            subtitle = dateLabel,
            actions = {
                MochiBarIconButton(onClick = { nav.push(Routes.SETTINGS_NOTIFICATIONS) }) {
                    MochiLucideIcon("bell", contentDescription = "通知设置")
                }
            },
            onRefresh = {
                val r1 = graph.chat.refresh()
                val r2 = graph.contacts.refresh()
                val r3 = graph.moments.refresh()
                val r4 = graph.virtualContacts.refresh()
                if (r1.isFailure && r2.isFailure && r3.isFailure && r4.isFailure) {
                    toast.show("同步失败：${r1.exceptionOrNull()?.message ?: "未连接服务端"}")
                }
            },
        ) {
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(top = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "现在，最重要的是",
                        style = MochiTheme.textStyles.subhead.emphasized(),
                        color = MochiTheme.colorScheme.onSurface,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        text = "轻点浮动胶囊切换",
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }

                // 四枚浮动液态玻璃胶囊围绕主卡：上排两枚、主卡、下排两枚，互不重叠；胶囊用阴影 + 玻璃材质呈现悬浮层次
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    pillIndices.take(2).forEachIndexed { slot, index ->
                        Box(
                            modifier = Modifier.weight(1f).then(
                                if (slot == 0) Modifier.mochiGuideAnchor("home-pill") else Modifier,
                            ),
                        ) {
                            MochiBlurCrossfade(
                                targetState = index,
                                modifier = Modifier.fillMaxWidth(),
                                transition = pillTransition,
                            ) { shown ->
                                HomePill(
                                    index = shown,
                                    summary = summaries[shown],
                                    onClick = { selectCard(shown) },
                                )
                            }
                        }
                    }
                }

                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .mochiGuideAnchor("home-focus"),
                ) {
                    MochiBlurCrossfade(
                        targetState = focusIndex,
                        modifier = Modifier.fillMaxWidth(),
                        transition = cardTransition,
                        direction = slideDirection,
                        contentAlignment = Alignment.TopCenter,
                    ) { shownIndex ->
                        val shownType = types[shownIndex]
                        HomeFocusCard(
                            type = shownType,
                            positionLabel = "${shownIndex + 1} / ${types.size}",
                            weekPoints = weekData.first,
                            weekTotal = weekData.second,
                            todayMessageCount = todayMessages.size,
                            todayActivityCount = todayActivity.size,
                            todayMomentCount = todayMoments,
                            todayContactCount = todayContactsAdded,
                            todaySent = todaySent,
                            todayReceived = todayReceived,
                            unreadCount = totalUnread,
                            pendingRequests = pendingRequests,
                            notifyMessages = settings.notifyMessages,
                            notifySound = settings.notifySound,
                            groupDnd = settings.groupDnd,
                            activityRows = todayActivity.take(2).map { (conversation, lastMessage) ->
                                Triple(
                                    conversationTitle(conversation),
                                    conversationIcon(conversation),
                                    "${formatGroupStamp(lastMessage.createdAt)} · ${lastMessage.text.ifBlank { "新消息" }.take(18)}",
                                )
                            },
                            replyRows = buildList {
                                if (pendingRequests > 0) add(Triple("好友申请", "user-round-plus", "$pendingRequests 条等待处理"))
                                unreadConversations.take(2).forEach { conv ->
                                    add(Triple(conversationTitle(conv), "message-circle", conv.lastMessagePreview ?: "有新消息"))
                                }
                            },
                            advice = adviceItems.take(2),
                            secondaryActions = when (shownType) {
                                HomeCardType.Schedule -> listOf("去聊天" to onOpenChats, "看动态" to onOpenMoments)
                                HomeCardType.Reply -> listOf("去处理" to onOpenChats, "全部已读" to { markAllRead() })
                                HomeCardType.Summary -> listOf("发动态" to { nav.push(Routes.MOMENT_COMPOSE) }, "看消息" to onOpenChats)
                                HomeCardType.Advice -> listOf("去消息" to onOpenChats, "添加好友" to { nav.push(Routes.CONTACT_REQUESTS) })
                                HomeCardType.Control -> listOf("通知设置" to { nav.push(Routes.SETTINGS_NOTIFICATIONS) }, "全部已读" to { markAllRead() })
                            },
                            onNotifyMessages = { graph.settings.setNotifyMessages(it) },
                            onNotifySound = { graph.settings.setNotifySound(it) },
                            onGroupDnd = { graph.settings.setGroupDnd(it) },
                            onAdviceClick = { index -> adviceItems.getOrNull(index)?.onClick?.invoke() },
                        )
                    }
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    pillIndices.drop(2).forEachIndexed { slot, index ->
                        Box(modifier = Modifier.weight(1f)) {
                            MochiBlurCrossfade(
                                targetState = index,
                                modifier = Modifier.fillMaxWidth(),
                                transition = pillTransition,
                            ) { shown ->
                                HomePill(
                                    index = shown,
                                    summary = summaries[shown],
                                    onClick = { selectCard(shown) },
                                )
                            }
                        }
                    }
                }

                // 快捷入口：用真实计数把首页下半屏空间利用起来，并直达消息 / 联系人 / 朋友圈 / 外观
                MochiListSection(header = "快捷入口") {
                    MochiListRow(
                        title = "消息",
                        subtitle = if (conversations.isEmpty()) "还没有会话" else "${conversations.size} 个会话 · $totalUnread 条未读",
                        leading = { MochiLucideIcon("message-circle", tint = MochiTheme.colorScheme.primary) },
                        chevron = true,
                        onClick = onOpenChats,
                    )
                    MochiListRow(
                        title = "联系人与群聊",
                        subtitle = "${contacts.size + virtuals.size} 位好友 · ${groups.size} 个群聊",
                        leading = { MochiLucideIcon("users-round", tint = MochiTheme.colorScheme.secondary) },
                        chevron = true,
                        onClick = onOpenContacts,
                    )
                    MochiListRow(
                        title = "朋友圈",
                        subtitle = if (moments.isEmpty()) "还没有动态" else "${moments.size} 条动态 · 今天 $todayMoments 条",
                        leading = { MochiLucideIcon("images", tint = MochiTheme.colorScheme.tertiary) },
                        chevron = true,
                        onClick = onOpenMoments,
                    )
                    MochiListRow(
                        title = "外观与通知",
                        subtitle = "当前外观：${settings.appearance.label} · 通知${if (settings.notifyMessages) "开启" else "关闭"}",
                        leading = { MochiLucideIcon("palette", tint = MochiTheme.colorScheme.onSurfaceVariant) },
                        chevron = true,
                        onClick = { nav.push(Routes.SETTINGS_APPEARANCE) },
                    )
                }
            }
        }
    }
}

@Composable
private fun HomePill(
    index: Int,
    summary: String,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    val type = HomeCardType.entries[index]
    val cs = MochiTheme.colorScheme
    val accent = homeCardAccent(type)
    // 中性玻璃底：真机为 MochiGlass 液态玻璃（白/深灰染色的通透材质），模拟器回退为中性实色，避免主题容器色在 Monet 下偏紫
    val container = cs.surfaceContainerHigh
    val content = cs.onSurface
    val shape = remember { MochiRoundedRectangle(24.dp) }
    // 浮动玻璃胶囊：mochi 官方 ProminentGlass 按钮（MochiGlass 液态玻璃材质 + 折射高光 + 按压反馈），
    // 叠加阴影与压在主卡边缘上的层次；模拟器 SwiftShader 回退时自动变为实色。
    Box(modifier = modifier.shadow(elevation = 6.dp, shape = shape, clip = false)) {
        MochiButton(
            onClick = onClick,
            style = MochiButtonStyle.ProminentGlass,
            colors = MochiButtonDefaults.colors(MochiButtonStyle.ProminentGlass).copy(
                container = container,
                content = content,
                glow = Color.White.copy(alpha = 0.28f),
            ),
            cornerRadius = 24.dp,
            minHeight = 68.dp,
            contentPadding = PaddingValues(horizontal = 10.dp, vertical = 5.dp),
            modifier = Modifier.fillMaxWidth().height(68.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiListIconTile(
                    containerColor = accent.copy(alpha = 0.14f),
                    contentColor = accent,
                    size = 30.dp,
                    cornerRadius = 11.dp,
                ) {
                    MochiLucideIcon(type.icon, size = 16.dp, tint = accent)
                }
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(1.dp)) {
                    Text(
                        text = type.title,
                        style = MochiTheme.textStyles.subhead.emphasized(),
                        color = content,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = summary,
                        style = MochiTheme.textStyles.footnote,
                        color = content.copy(alpha = 0.66f),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@Composable
private fun HomeFocusCard(
    type: HomeCardType,
    positionLabel: String,
    weekPoints: List<Pair<String, Int>>,
    weekTotal: Int,
    todayMessageCount: Int,
    todayActivityCount: Int,
    todayMomentCount: Int,
    todayContactCount: Int,
    todaySent: Int,
    todayReceived: Int,
    unreadCount: Int,
    pendingRequests: Int,
    notifyMessages: Boolean,
    notifySound: Boolean,
    groupDnd: Boolean,
    activityRows: List<Triple<String, String, String>>,
    replyRows: List<Triple<String, String, String>>,
    advice: List<AdviceItem>,
    secondaryActions: List<Pair<String, () -> Unit>>,
    onNotifyMessages: (Boolean) -> Unit,
    onNotifySound: (Boolean) -> Unit,
    onGroupDnd: (Boolean) -> Unit,
    onAdviceClick: (Int) -> Unit,
) {
    val cs = MochiTheme.colorScheme
    val accent = homeCardAccent(type)
    val content = cs.onSurface
    val empty = when (type) {
        HomeCardType.Schedule -> activityRows.isEmpty() && todayMomentCount == 0
        HomeCardType.Reply -> replyRows.isEmpty() && pendingRequests == 0
        HomeCardType.Summary -> todayMessageCount == 0 && todayMomentCount == 0 && todayContactCount == 0
        HomeCardType.Advice -> advice.isEmpty()
        HomeCardType.Control -> false
    }
    // 官方默认分组卡片（中性表面色），不再整张铺主题容器色；强调色只用在图标 / 状态小区域
    MochiListCard(
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                MochiListIconTile(
                    containerColor = accent.copy(alpha = 0.14f),
                    contentColor = accent,
                    size = 34.dp,
                    cornerRadius = 12.dp,
                ) {
                    MochiLucideIcon(type.icon, size = 19.dp, tint = accent)
                }
                Column(Modifier.weight(1f)) {
                    Text(
                        text = type.title,
                        style = MochiTheme.textStyles.headlineSmall.emphasized(),
                        color = content,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        text = type.subtitle,
                        style = MochiTheme.textStyles.footnote,
                        color = cs.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                MochiListStatusChip(
                    text = positionLabel,
                    containerColor = cs.surfaceContainerHigh,
                    contentColor = cs.onSurfaceVariant,
                )
            }

            Box(
                modifier = Modifier.fillMaxWidth(),
                contentAlignment = Alignment.TopStart,
            ) {
                when (type) {
                    HomeCardType.Schedule -> ScheduleBody(
                        empty = empty,
                        activityRows = activityRows,
                        todayMomentCount = todayMomentCount,
                        content = content,
                    )
                    HomeCardType.Reply -> ReplyBody(
                        empty = empty,
                        replyRows = replyRows,
                        pendingRequests = pendingRequests,
                        content = content,
                    )
                    HomeCardType.Summary -> SummaryBody(
                        empty = empty,
                        todayMessageCount = todayMessageCount,
                        todayActivityCount = todayActivityCount,
                        todayMomentCount = todayMomentCount,
                        todayContactCount = todayContactCount,
                        todaySent = todaySent,
                        todayReceived = todayReceived,
                        weekPoints = weekPoints,
                        weekTotal = weekTotal,
                        content = content,
                    )
                    HomeCardType.Advice -> AdviceBody(
                        empty = empty,
                        advice = advice,
                        content = content,
                        onAdviceClick = onAdviceClick,
                    )
                    HomeCardType.Control -> ControlBody(
                        unreadCount = unreadCount,
                        notifyMessages = notifyMessages,
                        notifySound = notifySound,
                        groupDnd = groupDnd,
                        content = content,
                        onNotifyMessages = onNotifyMessages,
                        onNotifySound = onNotifySound,
                        onGroupDnd = onGroupDnd,
                    )
                }
            }

            MochiButtonGroup(modifier = Modifier.fillMaxWidth()) {
                secondaryActions.forEachIndexed { index, (label, action) ->
                    MochiButton(
                        onClick = action,
                        enabled = !(label == "全部已读" && unreadCount == 0),
                        style = MochiButtonStyle.Filled,
                        modifier = Modifier.weight(1f),
                    ) {
                        if (index == 0) {
                            Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        } else {
                            Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ScheduleBody(
    empty: Boolean,
    activityRows: List<Triple<String, String, String>>,
    todayMomentCount: Int,
    content: Color,
) {
    if (empty) {
        MochiEmptyState(
            title = "今日暂无日程",
            message = "今天的聊天、群聊与动态会汇总在这里。",
        )
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        activityRows.forEach { (title, icon, subtitle) ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(MochiRoundedRectangle(16.dp))
                    .background(content.copy(alpha = 0.10f))
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                MochiLucideIcon(icon, size = 18.dp, tint = content)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(title, style = MochiTheme.textStyles.subhead.emphasized(), color = content, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(subtitle, style = MochiTheme.textStyles.footnote, color = content.copy(alpha = 0.74f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        if (todayMomentCount > 0) {
            Text(
                text = "今日已发布 $todayMomentCount 条朋友圈",
                style = MochiTheme.textStyles.footnote,
                color = content.copy(alpha = 0.72f),
            )
        }
    }
}

@Composable
private fun ReplyBody(
    empty: Boolean,
    replyRows: List<Triple<String, String, String>>,
    pendingRequests: Int,
    content: Color,
) {
    if (empty) {
        MochiEmptyState(
            title = "没有待处理消息",
            message = "所有会话都已读，新的未读消息与好友申请会出现在这里。",
        )
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        replyRows.forEach { (title, icon, subtitle) ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(MochiRoundedRectangle(16.dp))
                    .background(content.copy(alpha = 0.10f))
                    .padding(horizontal = 12.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                MochiLucideIcon(icon, size = 18.dp, tint = content)
                Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(title, style = MochiTheme.textStyles.subhead.emphasized(), color = content, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(subtitle, style = MochiTheme.textStyles.footnote, color = content.copy(alpha = 0.74f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        if (pendingRequests > 0) {
            Text(
                text = "共 $pendingRequests 条好友申请等待处理",
                style = MochiTheme.textStyles.footnote,
                color = content.copy(alpha = 0.72f),
            )
        }
    }
}

@Composable
private fun SummaryBody(
    empty: Boolean,
    todayMessageCount: Int,
    todayActivityCount: Int,
    todayMomentCount: Int,
    todayContactCount: Int,
    todaySent: Int,
    todayReceived: Int,
    weekPoints: List<Pair<String, Int>>,
    weekTotal: Int,
    content: Color,
) {
    if (empty) {
        MochiEmptyState(
            title = "今天还没有记录",
            message = "发送消息、发布动态或新增联系人后，这里会生成今日总结。",
        )
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        MochiStatRow(Modifier.fillMaxWidth()) {
            MochiStat(value = todayMessageCount.toString(), label = "今日消息")
            MochiStat(value = todayActivityCount.toString(), label = "活跃会话")
            MochiStat(value = todayMomentCount.toString(), label = "今日动态")
            MochiStat(value = todayContactCount.toString(), label = "新增好友")
        }
        Text(
            text = "发送 $todaySent 条，接收 $todayReceived 条；近 7 天共 $weekTotal 条消息。",
            style = MochiTheme.textStyles.footnote,
            color = content.copy(alpha = 0.76f),
        )
        if (weekTotal > 0) {
            MochiBarChart(
                points = weekPoints.map { MochiChartPoint(it.first, it.second.toFloat()) }.toImmutableList(),
                modifier = Modifier.fillMaxWidth().height(74.dp),
            )
        }
    }
}

@Composable
private fun AdviceBody(
    empty: Boolean,
    advice: List<AdviceItem>,
    content: Color,
    onAdviceClick: (Int) -> Unit,
) {
    if (empty) {
        MochiEmptyState(
            title = "暂时没有建议",
            message = "当前状态良好，有新的建议时会出现在这里。",
        )
        return
    }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        advice.forEachIndexed { index, item ->
            MochiButton(
                onClick = { onAdviceClick(index) },
                style = MochiButtonStyle.Tonal,
                minHeight = 54.dp,
                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 8.dp),
                modifier = Modifier.fillMaxWidth(),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    MochiLucideIcon(item.icon, size = 18.dp)
                    Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                        Text(item.title, style = MochiTheme.textStyles.subhead.emphasized(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        Text(item.subtitle, style = MochiTheme.textStyles.footnote, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    MochiLucideIcon("chevron-right", size = 16.dp)
                }
            }
        }
    }
}

@Composable
private fun ControlBody(
    unreadCount: Int,
    notifyMessages: Boolean,
    notifySound: Boolean,
    groupDnd: Boolean,
    content: Color,
    onNotifyMessages: (Boolean) -> Unit,
    onNotifySound: (Boolean) -> Unit,
    onGroupDnd: (Boolean) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
        ControlRow("消息通知", "message-circle", notifyMessages, content, onNotifyMessages)
        ControlRow("通知声音", "volume-2", notifySound, content, onNotifySound)
        ControlRow("群聊免打扰", "bell-off", groupDnd, content, onGroupDnd)
        Text(
            text = if (unreadCount > 0) "当前有 $unreadCount 条未读，可在下方一键全部已读。" else "所有会话都已读。",
            style = MochiTheme.textStyles.footnote,
            color = content.copy(alpha = 0.72f),
        )
    }
}

@Composable
private fun ControlRow(
    title: String,
    icon: String,
    checked: Boolean,
    content: Color,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        MochiLucideIcon(icon, size = 18.dp, tint = content)
        Text(
            text = title,
            style = MochiTheme.textStyles.subhead,
            color = content,
            modifier = Modifier.weight(1f),
        )
        MochiSwitch(checked = checked, onCheckedChange = onCheckedChange)
    }
}
