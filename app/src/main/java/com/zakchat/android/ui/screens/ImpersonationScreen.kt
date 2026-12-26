package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.Routes
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiCardStack
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiSearchBar
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiTheme

/**
 * 以虚拟联系人视角使用 ZakChat（代发模式）。
 * - 好友列表来自服务端虚拟联系人视角好友接口（离线 / 服务端未同步该契约时回落到本机联系人）；
 * - 会话列表复用与正常「消息」页完全一致的 MochiLazyCompactTitleScaffold + MochiSearchBar +
 *   mochiListSection + ConversationRow；点进后仍是同一个 ChatScreen；
 * - 会话带 impersonatorId，发出的消息 senderId = 虚拟联系人、impersonation = true，
 *   不触发 AI 回复，并尽力调用服务端 `/virtual-contacts/{id}/impersonate`。
 */
@Composable
fun ImpersonationScreen(virtualId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()
    val virtual = virtuals.firstOrNull { it.id == virtualId }

    if (virtual == null) {
        MochiLazyCompactTitleScaffold(title = "代发模式", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "联系人不存在",
                    message = "该虚拟联系人可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    val localFriends = remember(contacts, virtuals, virtualId) { graph.virtualSocial.friendsOf(virtualId) }
    var remoteFriends by remember(virtualId) { mutableStateOf<List<VirtualFriend>?>(null) }
    var refreshing by remember(virtualId) { mutableStateOf(false) }
    var query by rememberSaveable(virtualId) { mutableStateOf("") }

    LaunchedEffect(virtualId) {
        refreshing = true
        graph.virtualSocial.refreshFriends(virtualId).onSuccess { remote ->
            if (remote.isNotEmpty()) remoteFriends = remote
        }
        graph.virtualSocial.refreshRequests(virtualId)
        refreshing = false
    }

    val friends = remoteFriends ?: localFriends
    // 为虚拟联系人的每位好友准备 POV 会话（impersonatorId = virtualId），与正常聊天同一套会话模型
    LaunchedEffect(friends, virtualId) {
        friends.forEach { friend ->
            graph.chat.ensureConversation(
                kind = if (friend.isVirtual) ConversationKind.Virtual else ConversationKind.Direct,
                peerId = friend.id,
                title = friend.name,
                avatarPath = friend.avatarPath,
                impersonatorId = virtualId,
            )
        }
    }

    val povConversations = remember(conversations, virtualId) {
        conversations.filter { it.impersonatorId == virtualId }
    }
    val filtered = remember(povConversations, query) {
        val keyword = query.trim()
        if (keyword.isEmpty()) povConversations
        else povConversations.filter { conv ->
            conv.title.contains(keyword, ignoreCase = true) ||
                conv.lastMessagePreview.orEmpty().contains(keyword, ignoreCase = true)
        }
    }
    val listState = rememberLazyListState()

    MochiLazyCompactTitleScaffold(
        title = "消息",
        subtitle = "以 ${virtual.name} 的身份",
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarButton(text = "退出", onClick = { nav.pop() })
        },
        listState = listState,
    ) {
        item(key = "pov-banner") {
            MochiListSection(
                header = "代发模式",
                footer = "界面与正常聊天完全一致；发出的消息以「${virtual.name}」身份落库（impersonation），不触发 AI 回复。",
            ) {
                MochiListRow(
                    title = "正在以 ${virtual.name} 的视角使用 ZakChat",
                    subtitle = "${friends.size} 位好友 · ${povConversations.size} 个会话",
                    leading = { MochiLucideIcon("user-round-check", tint = MochiTheme.colorScheme.primary) },
                )
            }
        }
        item(key = "pov-search") {
            MochiSearchBar(
                query = query,
                onQueryChange = { query = it },
                placeholder = "搜索好友或会话",
            )
        }
        if (povConversations.isEmpty()) {
            item(key = "pov-empty") {
                MochiEmptyState(
                    title = if (friends.isEmpty()) "还没有好友" else "正在准备好友会话…",
                    message = if (friends.isEmpty()) "在控制面板的好友页通过申请或主动加好友后，即可在这里以虚拟联系人视角聊天。"
                    else "好友列表已加载，会话将自动出现。",
                    icon = { MochiLucideIcon("message-circle", size = 48.dp) },
                    action = {
                        MochiButton(onClick = { nav.push(Routes.virtualPanel(virtual.id)) }) {
                            Text("好友与申请")
                        }
                    },
                )
            }
        } else if (filtered.isEmpty()) {
            item(key = "pov-no-result") {
                MochiEmptyState(
                    title = "没有匹配的会话",
                    message = "换一个关键词试试。",
                    icon = { MochiLucideIcon("search", size = 48.dp) },
                )
            }
        } else {
            mochiListSection(key = "pov-conversations", header = "好友会话", footer = "点头像进入与正常聊天完全相同的会话页。") {
                rows(filtered, key = { it.id }) { conversation ->
                    ConversationRow(conversation = conversation, graph = graph, nav = nav)
                }
            }
        }
        item(key = "pov-panel-entry") {
            Column(Modifier.fillMaxWidth().padding(top = 4.dp)) {
                MochiListSection(footer = "好友列表、好友申请与主动加好友都在控制面板「好友」页完成。") {
                    MochiListButton(
                        text = "好友与申请管理",
                        onClick = { nav.push(Routes.virtualPanel(virtual.id)) },
                    )
                }
                if (refreshing) {
                    Text(
                        text = "正在刷新虚拟联系人视角好友列表…",
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                    )
                }
            }
        }
        item(key = "pov-spacer") { Spacer(Modifier.height(24.dp)) }
    }
}
