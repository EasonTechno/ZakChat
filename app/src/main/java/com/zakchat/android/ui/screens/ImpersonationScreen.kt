package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import kotlinx.collections.immutable.persistentListOf
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiSearchBar
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiSegmentedDefaults
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold

/**
 * 以虚拟联系人视角使用 ZakChat（POV）。
 * - 好友列表来自服务端 `/virtual-contacts/{id}/pov/friends`；
 * - 会话列表来自服务端 `/virtual-contacts/{id}/pov/conversations`，并使用与普通「消息」页完全一致的
 *   ConversationRow 与 ChatScreen；
 * - 点击联系人通过 `POST /virtual-contacts/{id}/pov/conversations` 发起/打开直接会话；
 * - 发出的消息经服务端 `/virtual-contacts/{id}/impersonate` 以该身份落库（不触发 AI 回复），
 *   界面不出现任何区分性标签。
 */
@Composable
fun ImpersonationScreen(virtualId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()
    val virtual = virtuals.firstOrNull { it.id == virtualId }

    if (virtual == null) {
        MochiLazyCompactTitleScaffold(title = "消息", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "联系人不存在",
                    message = "该联系人可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    var page by rememberSaveable(virtualId) { mutableIntStateOf(0) } // 0 聊天，1 联系人
    var query by rememberSaveable(virtualId) { mutableStateOf("") }
    var friends by remember(virtualId) { mutableStateOf<List<VirtualFriend>>(emptyList()) }
    var loading by remember(virtualId) { mutableStateOf(true) }
    val listState = rememberLazyListState()

    suspend fun load() {
        graph.virtualSocial.refreshFriends(virtualId).onSuccess { remote -> friends = remote }
        graph.virtualSocial.fetchConversations(virtualId).onSuccess { remoteConversations ->
            remoteConversations.forEach { serverConv ->
                graph.chat.ensureConversation(
                    kind = serverConv.kind,
                    peerId = serverConv.peerId,
                    groupId = serverConv.groupId,
                    title = serverConv.title,
                    avatarPath = serverConv.avatarPath,
                    impersonatorId = virtualId,
                    povServerId = serverConv.id,
                )
            }
            runCatching { graph.groups.refresh() }
        }
        loading = false
    }

    LaunchedEffect(virtualId) { load() }

    val povConversations = remember(conversations, virtualId) {
        conversations.filter { it.impersonatorId == virtualId }
            .sortedByDescending { maxOf(it.lastMessageAt, it.updatedAt) }
    }
    val filteredConversations = remember(povConversations, query) {
        val keyword = query.trim()
        if (keyword.isEmpty()) povConversations
        else povConversations.filter { conv ->
            conv.title.contains(keyword, ignoreCase = true) ||
                conv.lastMessagePreview.orEmpty().contains(keyword, ignoreCase = true)
        }
    }
    val filteredFriends = remember(friends, query) {
        val keyword = query.trim()
        if (keyword.isEmpty()) friends
        else friends.filter { friend ->
            friend.name.contains(keyword, ignoreCase = true) ||
                friend.subtitle.contains(keyword, ignoreCase = true)
        }
    }

    val subtitle = if (page == 0) {
        if (povConversations.isEmpty()) null else "${povConversations.size} 个会话"
    } else {
        if (friends.isEmpty()) null else "${friends.size} 位好友"
    }

    MochiLazyCompactTitleScaffold(
        title = "消息",
        subtitle = subtitle,
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiSegmentedControl(
                selectedIndex = page,
                onSelect = { page = it },
                items = persistentListOf("聊天", "联系人"),
                modifier = Modifier.width(132.dp).align(Alignment.CenterVertically),
                behavior = MochiSegmentedDefaults.behavior(height = 30.dp, segmentPadding = 10.dp),
            )
        },
        listState = listState,
        onRefresh = { scope.launch { load() } },
    ) {
        item(key = "pov-search") {
            MochiSearchBar(
                query = query,
                onQueryChange = { query = it },
                placeholder = if (page == 0) "搜索会话或消息" else "搜索好友",
            )
        }
        if (page == 0) {
            if (povConversations.isEmpty()) {
                item(key = "pov-chat-empty") {
                    MochiEmptyState(
                        title = if (loading) "正在加载会话…" else "还没有会话",
                        message = "在「联系人」页选择好友开始聊天。",
                        icon = { MochiLucideIcon("message-circle", size = 48.dp) },
                        action = {
                            MochiButton(onClick = { page = 1 }) {
                                Text("选择好友")
                            }
                        },
                    )
                }
            } else if (filteredConversations.isEmpty()) {
                item(key = "pov-chat-no-result") {
                    MochiEmptyState(
                        title = "没有匹配的会话",
                        message = "换一个关键词试试。",
                        icon = { MochiLucideIcon("search", size = 48.dp) },
                    )
                }
            } else {
                mochiListSection(key = "pov-conversations") {
                    rows(filteredConversations, key = { it.id }) { conversation ->
                        ConversationRow(conversation = conversation, graph = graph, nav = nav)
                    }
                }
            }
        } else {
            if (friends.isEmpty()) {
                item(key = "pov-contacts-empty") {
                    MochiEmptyState(
                        title = if (loading) "正在加载联系人…" else "还没有好友",
                        message = "好友申请通过后会显示在这里。",
                        icon = { MochiLucideIcon("users-round", size = 48.dp) },
                    )
                }
            } else if (filteredFriends.isEmpty()) {
                item(key = "pov-contacts-no-result") {
                    MochiEmptyState(
                        title = "没有匹配的联系人",
                        message = "换一个关键词试试。",
                        icon = { MochiLucideIcon("search", size = 48.dp) },
                    )
                }
            } else {
                mochiListSection(key = "pov-contacts") {
                    rows(filteredFriends, key = { it.id }) { friend ->
                        MochiListRow(
                            title = friend.name,
                            subtitle = friend.subtitle.ifBlank { "好友" },
                            leading = { MochiAvatarFor(friend.name, friend.avatarPath, 42.dp) },
                            chevron = true,
                            onClick = {
                                scope.launch {
                                    val existing = graph.chat.conversations.value.firstOrNull { c ->
                                        c.impersonatorId == virtualId && c.peerId == friend.id &&
                                            c.kind != ConversationKind.Group && c.groupId == null
                                    }
                                    if (existing != null) {
                                        nav.push(Routes.chat(existing.id))
                                        return@launch
                                    }
                                    graph.virtualSocial.startConversation(virtualId, friend.id).fold(
                                        onSuccess = { serverConv ->
                                            val conversation = graph.chat.ensureConversation(
                                                kind = serverConv.kind,
                                                peerId = serverConv.peerId ?: friend.id,
                                                groupId = serverConv.groupId,
                                                title = serverConv.title.ifBlank { friend.name },
                                                avatarPath = serverConv.avatarPath ?: friend.avatarPath,
                                                impersonatorId = virtualId,
                                                povServerId = serverConv.id,
                                            )
                                            nav.push(Routes.chat(conversation.id))
                                        },
                                        onFailure = { error ->
                                            toast.show(authErrorMessage(error))
                                        },
                                    )
                                }
                            },
                        )
                    }
                }
            }
        }
        item(key = "pov-spacer") { Spacer(Modifier.height(24.dp)) }
    }
}
