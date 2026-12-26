package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.VirtualLogKind
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatGroupStamp
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBadge
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiStat
import ui.feice.mochi.basic.MochiStatRow
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.basic.Text
import ui.feice.mochi.chart.MochiBarChart
import ui.feice.mochi.chart.MochiChartPoint
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.navigation.MochiLazyLargeTitleScaffold
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

private data class HomeSuggestion(
    val title: String,
    val subtitle: String,
    val icon: String,
    val badge: String,
    val onClick: () -> Unit,
)

private fun startOfTodayMillis(): Long {
    val calendar = Calendar.getInstance()
    calendar.set(Calendar.HOUR_OF_DAY, 0)
    calendar.set(Calendar.MINUTE, 0)
    calendar.set(Calendar.SECOND, 0)
    calendar.set(Calendar.MILLISECOND, 0)
    return calendar.timeInMillis
}

/**
 * 主页：固定 5 张 AI 建议卡片（智能日程 / 待处理消息 / 今日总结 / 智能建议 / 智能控制）。
 * 全部数据由本机真实状态派生，不内置任何演示数据；每张卡片在无数据时显示 MochiEmptyState。
 * 所有图标/配图均使用 MochiLucideIcon，不使用文字头像。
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

    val conversations by graph.chat.conversations.collectAsState()
    val messages by graph.chat.messages.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val requests by graph.contacts.requests.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val groups by graph.groups.groups.collectAsState()
    val moments by graph.moments.moments.collectAsState()
    val settings by graph.settings.settings.collectAsState()

    val todayStart = remember { startOfTodayMillis() }
    val dateLabel = remember { SimpleDateFormat("M月d日 EEEE", Locale.CHINA).format(Date()) }

    fun conversationTitle(conv: Conversation): String = when (conv.kind) {
        ConversationKind.Group -> groups.firstOrNull { it.id == conv.groupId }?.name ?: conv.title
        ConversationKind.Virtual -> virtuals.firstOrNull { it.id == conv.peerId }?.name ?: conv.title
        ConversationKind.Direct -> contacts.firstOrNull { it.id == conv.peerId }?.name ?: conv.title
    }.ifBlank { "未命名会话" }

    fun conversationIcon(conv: Conversation): String = when (conv.kind) {
        ConversationKind.Group -> "users-round"
        ConversationKind.Virtual -> "brain"
        ConversationKind.Direct -> "user"
    }

    val unreadConversations = conversations.filter { it.unreadCount > 0 }.sortedByDescending { it.lastMessageAt }
    val totalUnread = conversations.sumOf { it.unreadCount }
    val pendingRequests = requests.count { it.status == FriendRequestStatus.Pending }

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

    val suggestions = mutableListOf<HomeSuggestion>()
    if (totalUnread > 0) {
        suggestions += HomeSuggestion(
            title = "处理 $totalUnread 条未读消息",
            subtitle = "${unreadConversations.size} 个会话等待查看",
            icon = "mail",
            badge = "查看",
        ) { onOpenChats() }
    }
    if (virtuals.isEmpty()) {
        suggestions += HomeSuggestion(
            title = "创建第一位虚拟联系人",
            subtitle = "设定人格、自动回复与工具策略",
            icon = "brain",
            badge = "新建",
        ) { nav.push(Routes.VIRTUAL_NEW) }
    } else {
        virtuals.firstOrNull { it.persona.isBlank() }?.let { v ->
            suggestions += HomeSuggestion(
                title = "完善 ${v.name} 的人格",
                subtitle = "填写人格后本地自动回复会更有风格",
                icon = "pencil",
                badge = "编辑",
            ) { nav.push(Routes.virtualEdit(v.id)) }
        }
        virtuals.firstOrNull { !it.autoReply }?.let { v ->
            suggestions += HomeSuggestion(
                title = "${v.name} 已关闭自动回复",
                subtitle = "需要时可在控制面板重新开启策略",
                icon = "bell-off",
                badge = "打开",
            ) { nav.push(Routes.virtualProfile(v.id)) }
        }
    }
    if (contacts.isEmpty()) {
        suggestions += HomeSuggestion(
            title = "添加第一位好友",
            subtitle = "本地策略会自动通过好友申请",
            icon = "user-round-plus",
            badge = "添加",
        ) { nav.push(Routes.CONTACT_REQUESTS) }
    }
    if (todayMoments == 0) {
        suggestions += HomeSuggestion(
            title = "发布今日动态",
            subtitle = "记录今天的生活，支持最多 9 张图片",
            icon = "images",
            badge = "发布",
        ) { nav.push(Routes.MOMENT_COMPOSE) }
    }
    val shownSuggestions = suggestions.take(3)
    val cs = MochiTheme.colorScheme

    MochiLazyLargeTitleScaffold(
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
        // 1. 智能日程
        item(key = "home-schedule") {
            MochiListSection(header = "智能日程") {
                if (todayActivity.isEmpty() && todayMoments == 0) {
                    MochiEmptyState(
                        title = "今日暂无日程",
                        message = "今天的聊天、群聊与动态会汇总在这里。",
                        icon = { MochiLucideIcon("calendar", size = 40.dp) },
                        action = {
                            MochiButton(onClick = onOpenChats, style = MochiButtonStyle.Tonal) {
                                Text("去聊天")
                            }
                        },
                    )
                } else {
                    todayActivity.take(3).forEach { (conversation, lastMessage) ->
                        MochiListRow(
                            title = conversationTitle(conversation),
                            subtitle = "${formatGroupStamp(lastMessage.createdAt)} 更新，${lastMessage.text.ifBlank { "新消息" }.take(18)}",
                            leading = { MochiLucideIcon(conversationIcon(conversation)) },
                            chevron = true,
                            onClick = { nav.push(Routes.chat(conversation.id)) },
                        )
                    }
                    if (todayMoments > 0) {
                        MochiListRow(
                            title = "今日动态",
                            subtitle = "已发布 $todayMoments 条朋友圈",
                            leading = { MochiLucideIcon("images") },
                            chevron = true,
                            onClick = onOpenMoments,
                        )
                    }
                }
            }
        }

        // 2. 待处理消息
        item(key = "home-pending") {
            MochiListSection(header = "待处理消息") {
                if (unreadConversations.isEmpty() && pendingRequests == 0) {
                    MochiEmptyState(
                        title = "没有待处理消息",
                        message = "所有会话都已读，新的未读消息与好友申请会出现在这里。",
                        icon = { MochiLucideIcon("circle-check", size = 40.dp) },
                    )
                } else {
                    if (pendingRequests > 0) {
                        MochiListRow(
                            title = "好友申请",
                            subtitle = "$pendingRequests 条等待处理",
                            leading = { MochiLucideIcon("user-round-plus") },
                            trailing = { MochiBadge(text = pendingRequests.coerceAtMost(99).toString()) },
                            chevron = true,
                            onClick = { nav.push(Routes.CONTACT_REQUESTS) },
                        )
                    }
                    unreadConversations.take(3).forEach { conversation ->
                        MochiListRow(
                            title = conversationTitle(conversation),
                            subtitle = conversation.lastMessagePreview ?: "有新消息",
                            leading = { MochiLucideIcon(conversationIcon(conversation)) },
                            trailing = { MochiBadge(text = conversation.unreadCount.coerceAtMost(99).toString()) },
                            chevron = true,
                            onClick = { nav.push(Routes.chat(conversation.id)) },
                        )
                    }
                    if (unreadConversations.size > 3) {
                        MochiListRow(
                            title = "查看全部未读",
                            subtitle = "${unreadConversations.size} 个会话，共 $totalUnread 条未读",
                            leading = { MochiLucideIcon("list") },
                            chevron = true,
                            onClick = onOpenChats,
                        )
                    }
                }
            }
        }

        // 3. 今日总结
        item(key = "home-summary") {
            MochiListSection(header = "今日总结") {
                if (todayMessages.isEmpty() && todayMoments == 0 && todayContactsAdded == 0) {
                    MochiEmptyState(
                        title = "今天还没有记录",
                        message = "发送消息、发布动态或新增联系人后，这里会生成今日总结。",
                        icon = { MochiLucideIcon("book-open", size = 40.dp) },
                    )
                } else {
                    Column(
                        modifier = Modifier.fillMaxWidth().padding(14.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        MochiStatRow(Modifier.fillMaxWidth()) {
                            MochiStat(value = todayMessages.size.toString(), label = "今日消息")
                            MochiStat(value = todayActivity.size.toString(), label = "活跃会话")
                            MochiStat(value = todayMoments.toString(), label = "今日动态")
                            MochiStat(value = todayContactsAdded.toString(), label = "新增联系人")
                        }
                        Text(
                            text = "发送 $todaySent 条，接收 $todayReceived 条；本周共 ${weekData.second} 条消息。",
                            style = MochiTheme.textStyles.footnote,
                            color = cs.onSurfaceVariant,
                        )
                        if (weekData.second > 0) {
                            MochiBarChart(
                                points = weekData.first.map { MochiChartPoint(it.first, it.second.toFloat()) }.toImmutableList(),
                                modifier = Modifier.fillMaxWidth().height(140.dp),
                            )
                        }
                    }
                }
            }
        }

        // 4. 智能建议
        item(key = "home-suggestions") {
            MochiListSection(header = "智能建议") {
                if (shownSuggestions.isEmpty()) {
                    MochiEmptyState(
                        title = "没有新的建议",
                        message = "当前状态良好，有新的智能建议时会出现在这里。",
                        icon = { MochiLucideIcon("lightbulb", size = 40.dp) },
                    )
                } else {
                    shownSuggestions.forEach { suggestion ->
                        MochiListRow(
                            title = suggestion.title,
                            subtitle = suggestion.subtitle,
                            leading = { MochiLucideIcon(suggestion.icon) },
                            status = {
                                MochiListStatusChip(
                                    text = suggestion.badge,
                                    containerColor = cs.secondaryContainer,
                                    contentColor = cs.onSecondaryContainer,
                                )
                            },
                            chevron = true,
                            onClick = suggestion.onClick,
                        )
                    }
                }
            }
        }

        // 5. 智能控制
        item(key = "home-control") {
            MochiListSection(header = "智能控制", footer = "开关修改即时生效；控制项来自本机虚拟联系人与通知设置。") {
                if (virtuals.isEmpty()) {
                    MochiEmptyState(
                        title = "暂无可控的虚拟联系人",
                        message = "创建虚拟联系人后，可在这里一键切换自动回复策略。",
                        icon = { MochiLucideIcon("zap", size = 40.dp) },
                        action = {
                            MochiButton(onClick = { nav.push(Routes.VIRTUAL_NEW) }, style = MochiButtonStyle.Tonal) {
                                Text("新建虚拟联系人")
                            }
                        },
                    )
                } else {
                    virtuals.take(3).forEach { virtual ->
                        MochiListRow(
                            title = virtual.name,
                            subtitle = "自动回复${if (virtual.autoReply) "开启" else "关闭"}，工具调用${if (virtual.allowTools) "开启" else "关闭"}",
                            leading = { MochiLucideIcon("brain") },
                            trailing = {
                                MochiSwitch(
                                    checked = virtual.autoReply,
                                    onCheckedChange = { checked ->
                                        scope.launch {
                                            graph.virtualContacts.update(virtual.copy(autoReply = checked, updatedAt = System.currentTimeMillis()))
                                            graph.virtualContacts.appendLog(
                                                virtual.id,
                                                VirtualLogKind.Policy,
                                                "自动回复 → ${if (checked) "开启" else "关闭"}",
                                            )
                                        }
                                    },
                                )
                            },
                            onClick = { nav.push(Routes.virtualProfile(virtual.id)) },
                        )
                    }
                    MochiListRow(
                        title = "新消息通知",
                        subtitle = "与「我的 / 通知」设置同步",
                        leading = { MochiLucideIcon("bell") },
                        trailing = {
                            MochiSwitch(
                                checked = settings.notifyMessages,
                                onCheckedChange = { graph.settings.setNotifyMessages(it) },
                            )
                        },
                    )
                }
            }
        }
        item(key = "home-bottom") {
            Spacer(Modifier.height(24.dp))
        }
    }
}
