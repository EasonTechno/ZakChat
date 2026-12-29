package com.zakchat.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.AiSuggestionsResult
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
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiActivityIndicator
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonGroup
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiIconButton
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.basic.MochiStat
import ui.feice.mochi.basic.MochiStatRow
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.basic.Text
import ui.feice.mochi.chart.MochiBarChart
import ui.feice.mochi.chart.MochiChartPoint
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.icons.rememberMochiLucideIcon
import ui.feice.mochi.list.MochiListCard
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListIconTile
import ui.feice.mochi.navigation.MochiLargeTitleScaffold
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

private enum class HomeCardType(val title: String, val icon: String) {
    Schedule("智能日程", "calendar"),
    Reply("待处理消息", "inbox"),
    Summary("今日总结", "book-open"),
    Advice("智能建议", "lightbulb"),
    Control("智能控制", "sliders-horizontal"),
}

private data class HomeAction(val label: String, val enabled: Boolean = true, val onClick: () -> Unit)

private enum class SuggestionRequestMode(val wire: String) {
    Default("default"),
    Refresh("refresh"),
    Replace("replace"),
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

/**
 * 主页：智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制五张卡片垂直堆叠。
 * 全部内容来自本机真实状态，每张卡片都有空状态。
 */
@Composable
fun HomeTab(
    onOpenChats: () -> Unit,
    onOpenContacts: () -> Unit,
    onOpenMoments: () -> Unit,
    onOpenMe: () -> Unit,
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
    val deck by graph.homeDeck.state.collectAsState()
    val aiConfig by graph.ai.config.collectAsState()
    var aiLoading by remember { mutableStateOf(false) }
    var aiRefreshing by remember { mutableStateOf(false) }
    var aiReplacingId by remember { mutableStateOf<String?>(null) }
    var aiResult by remember { mutableStateOf<AiSuggestionsResult?>(null) }
    var aiError by remember { mutableStateOf<String?>(null) }
    val orderSheet = rememberMochiSheetState()
    fun hasRenderableSuggestions(result: AiSuggestionsResult?): Boolean =
        result != null && result.status == "ok" &&
            (normalizeAiCards(result.cards).isNotEmpty() || result.items.isNotEmpty())
    fun loadSuggestions(
        mode: SuggestionRequestMode = SuggestionRequestMode.Default,
        replaceCardId: String? = null,
    ) {
        if (aiLoading) return
        aiLoading = true
        if (mode == SuggestionRequestMode.Refresh) aiRefreshing = true
        if (mode == SuggestionRequestMode.Replace) aiReplacingId = replaceCardId
        if (!hasRenderableSuggestions(aiResult)) aiError = null
        scope.launch {
            graph.ai.suggestions(
                refresh = mode == SuggestionRequestMode.Refresh || mode == SuggestionRequestMode.Replace,
                mode = mode.wire,
                replaceCardId = replaceCardId,
            ).onSuccess { result ->
                val renderable = hasRenderableSuggestions(result)
                when {
                    renderable -> {
                        aiResult = result
                        aiError = null
                    }
                    result.status == "ai_not_configured" -> {
                        aiResult = result
                        aiError = null
                    }
                    hasRenderableSuggestions(aiResult) -> {
                        // 刷新/单卡替换失败时保留当前卡片，仅提示错误
                        toast.show(result.message?.takeIf { it.isNotBlank() } ?: "刷新失败，请稍后重试")
                    }
                    else -> {
                        aiResult = result
                        aiError = result.message?.takeIf { it.isNotBlank() } ?: "暂时无法生成建议"
                    }
                }
                aiLoading = false
                if (mode == SuggestionRequestMode.Refresh) aiRefreshing = false
                if (mode == SuggestionRequestMode.Replace) aiReplacingId = null
            }.onFailure { error ->
                val message = (error as? com.zakchat.android.data.remote.ApiException)?.userMessage()
                    ?: error.message
                    ?: "暂时无法生成建议"
                if (hasRenderableSuggestions(aiResult)) {
                    toast.show(message)
                } else {
                    aiResult = null
                    aiError = message
                }
                aiLoading = false
                if (mode == SuggestionRequestMode.Refresh) aiRefreshing = false
                if (mode == SuggestionRequestMode.Replace) aiReplacingId = null
            }
        }
    }
    LaunchedEffect(aiConfig?.configured, aiConfig?.updatedAt) { loadSuggestions(SuggestionRequestMode.Default) }
    val onCardAction: (AiCardAction) -> Unit = { action ->
        when (action) {
            AiCardAction.OpenChats -> onOpenChats()
            AiCardAction.OpenContacts -> onOpenContacts()
            AiCardAction.OpenMoments -> onOpenMoments()
            AiCardAction.OpenMe -> onOpenMe()
            AiCardAction.ComposeMoment -> nav.push(Routes.MOMENT_COMPOSE)
            AiCardAction.OpenAiSettings -> nav.push(Routes.SETTINGS_AI)
            AiCardAction.OpenNotifications -> nav.push(Routes.SETTINGS_NOTIFICATIONS)
            AiCardAction.OpenAppearance -> nav.push(Routes.SETTINGS_APPEARANCE)
            AiCardAction.OpenAbout -> nav.push(Routes.SETTINGS_ABOUT)
            AiCardAction.OpenStorage -> nav.push(Routes.SETTINGS_STORAGE)
            AiCardAction.RefreshSuggestions -> loadSuggestions(SuggestionRequestMode.Refresh)
        }
    }

    val todayStart = remember { startOfTodayMillis() }
    val dateLabel = remember { SimpleDateFormat("M月d日 EEEE", Locale.CHINA).format(Date()) }
    var expanded by rememberSaveable { mutableStateOf(false) }
    val scrollState = rememberScrollState()
    // 收起回堆叠态时回到页顶，配合下方禁滚确保卡堆始终完整可见
    LaunchedEffect(expanded) {
        if (!expanded && scrollState.value != 0) scrollState.animateScrollTo(0)
    }
    // 堆叠态禁止页面滚动：任何方向的拖动都在 Initial 阶段被拦截消费，由卡堆手势接管；
    // 展开后的铺开列表模式不挂拦截器，正常滚动。
    val scrollBlockModifier = if (!expanded) {
        Modifier.pointerInput(Unit) {
            val slop = viewConfiguration.touchSlop
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false)
                val pointerId = down.id
                var total = Offset.Zero
                var exceeded = false
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    val change = event.changes.firstOrNull { it.id == pointerId } ?: break
                    if (!change.pressed) break
                    total += change.position - change.previousPosition
                    if (!exceeded && total.getDistance() > slop) exceeded = true
                    if (exceeded) event.changes.forEach { it.consume() }
                }
            }
        }
    } else {
        Modifier
    }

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

    fun markAllRead() {
        scope.launch {
            conversations.filter { it.unreadCount > 0 }.forEach { graph.chat.markRead(it.id) }
            toast.show("已全部标为已读")
        }
    }

    val cardActions: Map<HomeCardType, List<HomeAction>> = mapOf(
        HomeCardType.Schedule to listOf(
            HomeAction("去聊天", onClick = onOpenChats),
            HomeAction("看动态", onClick = onOpenMoments),
        ),
        HomeCardType.Reply to listOf(
            HomeAction("去处理", onClick = onOpenChats),
            HomeAction("全部已读", enabled = totalUnread > 0, onClick = { markAllRead() }),
        ),
        HomeCardType.Summary to listOf(
            HomeAction("发动态", onClick = { nav.push(Routes.MOMENT_COMPOSE) }),
            HomeAction("看消息", onClick = onOpenChats),
        ),
        HomeCardType.Advice to emptyList(),
        HomeCardType.Control to listOf(
            HomeAction("通知设置", onClick = { nav.push(Routes.SETTINGS_NOTIFICATIONS) }),
            HomeAction("全部已读", enabled = totalUnread > 0, onClick = { markAllRead() }),
        ),
    )

    val cardBody: @Composable (HomeCardType) -> Unit = { type ->
        when (type) {
            HomeCardType.Schedule -> ScheduleBody(
                empty = scheduleEmpty,
                activityRows = todayActivity.take(3).map { (conversation, lastMessage) ->
                    Triple(
                        conversationTitle(conversation),
                        conversationIcon(conversation),
                        "${formatGroupStamp(lastMessage.createdAt)} · ${lastMessage.text.ifBlank { "新消息" }.take(18)}",
                    )
                },
                todayMomentCount = todayMoments,
            )

            HomeCardType.Reply -> ReplyBody(
                empty = replyEmpty,
                replyRows = buildList {
                    if (pendingRequests > 0) add(Triple("好友申请", "user-round-plus", "$pendingRequests 条等待处理"))
                    unreadConversations.take(3).forEach { conv ->
                        add(Triple(conversationTitle(conv), "message-circle", conv.lastMessagePreview ?: "有新消息"))
                    }
                },
                pendingRequests = pendingRequests,
            )

            HomeCardType.Summary -> SummaryBody(
                empty = summaryEmpty,
                todayMessageCount = todayMessages.size,
                todayActivityCount = todayActivity.size,
                todayMomentCount = todayMoments,
                todayContactCount = todayContactsAdded,
                todaySent = todaySent,
                todayReceived = todayReceived,
                weekPoints = weekData.first,
                weekTotal = weekData.second,
            )

            HomeCardType.Advice -> AdviceBody(
                loading = aiLoading,
                replacingCardId = aiReplacingId,
                result = aiResult,
                error = aiError,
                onRetry = { loadSuggestions(SuggestionRequestMode.Refresh) },
                onReplaceCard = { id -> loadSuggestions(SuggestionRequestMode.Replace, id) },
                onAction = onCardAction,
                onOpenSettings = { nav.push(Routes.SETTINGS_AI) },
            )

            HomeCardType.Control -> ControlBody(
                unreadCount = totalUnread,
                notifyMessages = settings.notifyMessages,
                notifySound = settings.notifySound,
                groupDnd = settings.groupDnd,
                onNotifyMessages = { graph.settings.setNotifyMessages(it) },
                onNotifySound = { graph.settings.setNotifySound(it) },
                onGroupDnd = { graph.settings.setGroupDnd(it) },
            )
        }
    }

    val baseOrder = remember(deck.order) {
        val mapped = deck.order.mapNotNull { name -> HomeCardType.entries.firstOrNull { it.name == name } }.distinct()
        if (mapped.size == HomeCardType.entries.size) mapped else HomeCardType.entries.toList()
    }
    val orderedDeck = remember(baseOrder, deck.top) {
        val index = baseOrder.indexOfFirst { it.name == deck.top }.let { if (it >= 0) it else 0 }
        baseOrder.drop(index) + baseOrder.take(index)
    }

    MochiLargeTitleScaffold(
        title = "主页",
        subtitle = dateLabel,
        modifier = Modifier.fillMaxSize().then(scrollBlockModifier),
        scrollState = scrollState,
        actions = {
            MochiBarIconButton(onClick = { orderSheet.show() }) {
                MochiLucideIcon("arrow-up-down", contentDescription = "编辑卡片顺序")
            }
            MochiBarIconButton(onClick = { expanded = !expanded }) {
                MochiLucideIcon(
                    if (expanded) "chevron-up" else "chevrons-up-down",
                    contentDescription = if (expanded) "收起" else "展开",
                )
            }
            MochiBarIconButton(onClick = { nav.push(Routes.SETTINGS_NOTIFICATIONS) }) {
                MochiLucideIcon("bell", contentDescription = "通知设置")
            }
        },
        onRefresh = {
            val r1 = graph.chat.refresh()
            val r2 = graph.contacts.refresh()
            val r3 = graph.moments.refresh()
            val r4 = graph.virtualContacts.refresh()
            graph.bumpMediaReload()
            loadSuggestions(SuggestionRequestMode.Refresh)
            if (r1.isFailure && r2.isFailure && r3.isFailure && r4.isFailure) {
                val error = r1.exceptionOrNull()
                toast.show("同步失败：${(error as? com.zakchat.android.data.remote.ApiException)?.userMessage() ?: error?.message ?: "未连接服务端"}")
            }
        },
    ) {
        // 卡堆整体略向下移一点，视觉更居中舒适：一屏可见、底栏不遮挡、空态不截断
        Spacer(Modifier.height(28.dp))
        key(deck.order.joinToString(",")) {
            HomeCardDeck(
                items = orderedDeck,
                expanded = expanded,
                onExpandedChange = { expanded = it },
                key = { it.name },
                onTopChanged = { type -> graph.homeDeck.setTop(type.name) },
                modifier = Modifier.fillMaxWidth(),
            ) { type ->
            MochiListCard(modifier = Modifier.fillMaxWidth()) {
                HomeCardContent(
                    type = type,
                    actions = cardActions[type].orEmpty(),
                    headerTrailing = if (type == HomeCardType.Advice) {
                        {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                if (aiRefreshing) {
                                    Box(Modifier.size(32.dp), contentAlignment = Alignment.Center) {
                                        MochiActivityIndicator(size = 18.dp)
                                    }
                                } else {
                                    MochiIconButton(
                                        onClick = { loadSuggestions(SuggestionRequestMode.Refresh) },
                                        enabled = !aiLoading,
                                        size = 32.dp,
                                        style = MochiButtonStyle.Tonal,
                                    ) {
                                        MochiLucideIcon("refresh-cw", size = 15.dp, contentDescription = "换一批")
                                    }
                                }
                                MochiIconButton(
                                    onClick = { nav.push(Routes.SETTINGS_AI) },
                                    size = 32.dp,
                                    style = MochiButtonStyle.Tonal,
                                ) {
                                    MochiLucideIcon("sliders-horizontal", size = 15.dp, contentDescription = "AI 设置")
                                }
                            }
                        }
                    } else null,
                    modifier = Modifier.fillMaxWidth().heightIn(min = if (type == HomeCardType.Advice) 300.dp else 380.dp).padding(16.dp),
                ) { cardBody(type) }
            }
            }
        }
    }

    MochiSheet(state = orderSheet) {
        MochiSheetHeader(
            title = "编辑卡片顺序",
            navigationIcon = {
                MochiBarIconButton(onClick = { orderSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(footer = "顺序保存后立即生效。") {
                baseOrder.forEachIndexed { index, type ->
                    MochiListRow(
                        title = type.title,
                        leading = {
                            MochiListIconTile(containerColor = homeCardAccent(type).copy(alpha = 0.14f), contentColor = homeCardAccent(type), size = 32.dp, cornerRadius = 11.dp) {
                                MochiLucideIcon(type.icon, size = 18.dp, tint = homeCardAccent(type))
                            }
                        },
                        trailing = {
                            Row(horizontalArrangement = Arrangement.spacedBy(2.dp), verticalAlignment = Alignment.CenterVertically) {
                                MochiBarIconButton(
                                    onClick = {
                                        if (index > 0) {
                                            val next = baseOrder.toMutableList().apply { add(index - 1, removeAt(index)) }
                                            graph.homeDeck.setOrder(next.map { it.name })
                                        }
                                    },
                                    enabled = index > 0,
                                ) { MochiLucideIcon("chevron-up", contentDescription = "上移") }
                                MochiBarIconButton(
                                    onClick = {
                                        if (index < baseOrder.lastIndex) {
                                            val next = baseOrder.toMutableList().apply { add(index + 1, removeAt(index)) }
                                            graph.homeDeck.setOrder(next.map { it.name })
                                        }
                                    },
                                    enabled = index < baseOrder.lastIndex,
                                ) { MochiLucideIcon("chevron-down", contentDescription = "下移") }
                            }
                        },
                    )
                }
            }
            Box(Modifier.fillMaxWidth().padding(vertical = 4.dp), contentAlignment = Alignment.Center) {
                MochiButton(
                    onClick = {
                        graph.homeDeck.setOrder(listOf("Schedule", "Reply", "Summary", "Advice", "Control"))
                    },
                    style = MochiButtonStyle.Text,
                ) { Text("恢复默认顺序") }
            }
        }
    }
}

@Composable
private fun HomeCardContent(
    type: HomeCardType,
    actions: List<HomeAction>,
    headerTrailing: (@Composable () -> Unit)? = null,
    modifier: Modifier = Modifier,
    body: @Composable () -> Unit,
) {
    val cs = MochiTheme.colorScheme
    val accent = homeCardAccent(type)
    Column(
        modifier = modifier,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            MochiListIconTile(
                containerColor = accent.copy(alpha = 0.14f),
                contentColor = accent,
                size = 32.dp,
                cornerRadius = 11.dp,
            ) {
                MochiLucideIcon(type.icon, size = 18.dp, tint = accent)
            }
            Text(
                text = type.title,
                style = MochiTheme.textStyles.headlineSmall.emphasized(),
                color = cs.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            if (headerTrailing != null) headerTrailing()
        }
        Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.TopStart) {
            body()
        }
        if (actions.isNotEmpty()) {
            MochiButtonGroup(modifier = Modifier.fillMaxWidth()) {
                actions.forEach { action ->
                    MochiButton(
                        onClick = action.onClick,
                        enabled = action.enabled,
                        style = MochiButtonStyle.Tonal,
                        modifier = Modifier.weight(1f),
                    ) {
                        Text(action.label, maxLines = 1, overflow = TextOverflow.Ellipsis)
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
) {
    if (empty) {
        MochiEmptyState(
            title = "今日暂无日程",
            message = "今天的聊天、群聊与动态会汇总在这里。",
        )
        return
    }
    val content = MochiTheme.colorScheme.onSurface
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        activityRows.forEach { (title, icon, subtitle) ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(MochiRoundedRectangle(16.dp))
                    .background(content.copy(alpha = 0.08f))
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
) {
    if (empty) {
        MochiEmptyState(
            title = "没有待处理消息",
            message = "所有会话都已读，新消息和好友申请会出现在这里。",
        )
        return
    }
    val content = MochiTheme.colorScheme.onSurface
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        replyRows.forEach { (title, icon, subtitle) ->
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(MochiRoundedRectangle(16.dp))
                    .background(content.copy(alpha = 0.08f))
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
) {
    if (empty) {
        MochiEmptyState(
            title = "今天还没有记录",
            message = "有消息、动态或新增好友后会生成今日总结。",
        )
        return
    }
    val content = MochiTheme.colorScheme.onSurface
    Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
        MochiStatRow(Modifier.fillMaxWidth()) {
            MochiStat(value = todayMessageCount.toString(), label = "今日消息")
            MochiStat(value = todayActivityCount.toString(), label = "活跃会话")
            MochiStat(value = todayMomentCount.toString(), label = "今日动态")
            MochiStat(value = todayContactCount.toString(), label = "新增好友")
        }
        Text(
            text = "发送 $todaySent 条，接收 $todayReceived 条；近 7 天共 $weekTotal 条。",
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
    loading: Boolean,
    replacingCardId: String?,
    result: AiSuggestionsResult?,
    error: String?,
    onRetry: () -> Unit,
    onReplaceCard: (String) -> Unit,
    onAction: (AiCardAction) -> Unit,
    onOpenSettings: () -> Unit,
) {
    val status = result?.status
    val cards = remember(result?.cards) { normalizeAiCards(result?.cards.orEmpty()) }
    val items = result?.items.orEmpty()
    val hasContent = status == "ok" && (cards.isNotEmpty() || items.isNotEmpty())
    when {
        loading && !hasContent -> {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 16.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiActivityIndicator()
                Text("生成中…", style = MochiTheme.textStyles.footnote, color = MochiTheme.colorScheme.onSurfaceVariant)
            }
        }
        error != null && !hasContent -> {
            MochiEmptyState(
                title = "建议生成失败",
                message = error,
                icon = { MochiLucideIcon("circle-alert", size = 40.dp) },
                action = {
                    MochiButton(onClick = onRetry, style = MochiButtonStyle.Tonal) {
                        Text("重试")
                    }
                },
            )
        }
        status == "ai_not_configured" && !hasContent -> {
            MochiEmptyState(
                title = "尚未配置 AI",
                message = "在设置中填写 API Key 后生成建议。",
                icon = { MochiLucideIcon("sparkles", size = 40.dp) },
                action = {
                    MochiButton(onClick = onOpenSettings, style = MochiButtonStyle.Tonal) {
                        Text("去设置")
                    }
                },
            )
        }
        hasContent && cards.isNotEmpty() -> {
            AiCardsBody(
                cards = cards,
                replacingCardId = replacingCardId,
                onReplaceCard = onReplaceCard,
                onAction = onAction,
            )
        }
        hasContent -> {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                items.take(3).forEach { item ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(MochiRoundedRectangle(16.dp))
                            .background(MochiTheme.colorScheme.primary.copy(alpha = 0.08f))
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.Top,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        MochiLucideIcon("lightbulb", size = 18.dp, tint = MochiTheme.colorScheme.primary)
                        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                            Text(
                                text = item.title,
                                style = MochiTheme.textStyles.subhead.emphasized(),
                                color = MochiTheme.colorScheme.onSurface,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = item.detail,
                                style = MochiTheme.textStyles.footnote,
                                color = MochiTheme.colorScheme.onSurfaceVariant,
                                maxLines = 3,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }
        }
        status == "ok" -> {
            MochiEmptyState(
                title = "暂时没有建议",
                message = "有新消息或动态后会生成建议。",
                icon = { MochiLucideIcon("lightbulb", size = 40.dp) },
            )
        }
        else -> {
            val message = result?.message?.takeIf { it.isNotBlank() }
                ?: error?.takeIf { it.isNotBlank() }
                ?: "暂时无法生成建议"
            MochiEmptyState(
                title = "建议生成失败",
                message = message,
                icon = { MochiLucideIcon("circle-alert", size = 40.dp) },
                action = {
                    MochiButton(onClick = onRetry, style = MochiButtonStyle.Tonal) {
                        Text("重试")
                    }
                },
            )
        }
    }
}

@Composable
private fun AiCardsBody(
    cards: List<ResolvedAiCard>,
    replacingCardId: String?,
    onReplaceCard: (String) -> Unit,
    onAction: (AiCardAction) -> Unit,
) {
    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        cards.forEach { card ->
            key(card.id) {
                AiSuggestionCardRow(
                    card = card,
                    replacing = replacingCardId == card.id,
                    onAction = onAction,
                    onReplace = { onReplaceCard(card.id) },
                )
            }
        }
    }
}

@Composable
private fun AiSuggestionCardRow(
    card: ResolvedAiCard,
    replacing: Boolean,
    onAction: (AiCardAction) -> Unit,
    onReplace: () -> Unit,
) {
    val cs = MochiTheme.colorScheme
    val accent = when (card.accent) {
        AiCardAccent.Accent -> cs.primary
        AiCardAccent.Accent2 -> cs.tertiary
        AiCardAccent.Neutral -> cs.onSurfaceVariant
    }
    MochiListCard(
        modifier = Modifier.fillMaxWidth(),
        showDividers = false,
        animateHeight = false,
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().height(76.dp).padding(start = 12.dp, end = 8.dp, top = 10.dp, bottom = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            AiCardLeadingIcon(card.icon, accent)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Text(
                    text = card.title,
                    style = MochiTheme.textStyles.subhead.emphasized(),
                    color = cs.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (card.body.isNotBlank()) {
                    Text(
                        text = card.body,
                        style = MochiTheme.textStyles.footnote,
                        color = cs.onSurfaceVariant,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            if (card.action != null && card.actionLabel != null) {
                MochiButton(
                    onClick = { onAction(card.action) },
                    style = MochiButtonStyle.Tonal,
                    minHeight = 34.dp,
                    contentPadding = PaddingValues(horizontal = 10.dp, vertical = 0.dp),
                ) {
                    Text(card.actionLabel, style = MochiTheme.textStyles.footnote.emphasized(), maxLines = 1)
                }
            }
            if (replacing) {
                Box(Modifier.size(28.dp), contentAlignment = Alignment.Center) {
                    MochiActivityIndicator(size = 16.dp)
                }
            } else {
                MochiIconButton(
                    onClick = onReplace,
                    size = 28.dp,
                    style = MochiButtonStyle.Tonal,
                ) {
                    MochiLucideIcon("refresh-cw", size = 14.dp, contentDescription = "换一个")
                }
            }
        }
    }
}

@Composable
private fun AiCardLeadingIcon(icon: String?, accent: Color) {
    MochiListIconTile(
        containerColor = accent.copy(alpha = 0.14f),
        contentColor = accent,
        size = 34.dp,
        cornerRadius = 12.dp,
    ) {
        val raw = icon?.trim().orEmpty()
        if (aiCardIconIsEmoji(raw)) {
            Text(
                text = raw,
                style = MochiTheme.textStyles.headlineSmall.emphasized(),
                color = accent,
            )
        } else {
            val requested = raw.ifBlank { "lightbulb" }
            val vector = rememberMochiLucideIcon(requested)
            MochiLucideIcon(if (vector != null) requested else "lightbulb", size = 18.dp, tint = accent)
        }
    }
}

@Composable
private fun ControlBody(
    unreadCount: Int,
    notifyMessages: Boolean,
    notifySound: Boolean,
    groupDnd: Boolean,
    onNotifyMessages: (Boolean) -> Unit,
    onNotifySound: (Boolean) -> Unit,
    onGroupDnd: (Boolean) -> Unit,
) {
    val content = MochiTheme.colorScheme.onSurface
    Column(verticalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.fillMaxWidth()) {
        ControlRow("消息通知", "message-circle", notifyMessages, content, onNotifyMessages)
        ControlRow("通知声音", "volume-2", notifySound, content, onNotifySound)
        ControlRow("群聊免打扰", "bell-off", groupDnd, content, onGroupDnd)
        if (unreadCount > 0) {
            Text(
                text = "当前有 $unreadCount 条未读。",
                style = MochiTheme.textStyles.footnote,
                color = content.copy(alpha = 0.72f),
            )
        }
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
