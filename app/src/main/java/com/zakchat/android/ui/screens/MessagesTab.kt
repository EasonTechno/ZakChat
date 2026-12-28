package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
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
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.Routes
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import ui.feice.mochi.basic.MochiButtonDefaults
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiFloatingActionButton
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiSegmentedDefaults
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.effect.glass.LocalMochiBackdrop
import ui.feice.mochi.effect.glass.mochiBackdropSource
import ui.feice.mochi.effect.glass.rememberMochiBackdrop
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiIndexBar
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold

/**
 * 合并后的「消息」页：聊天 / 联系人切换放在标题栏右上角的小胶囊（MochiSegmentedControl 紧凑档），
 * 标题栏下方不再有宽 segmented；两个页签各自保留搜索词、滚动位置与字母索引状态。
 */
@Composable
fun MessagesTab(page: Int, onPageChange: (Int) -> Unit) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current

    val allConversations by graph.chat.conversations.collectAsState()
    // 代发视角（impersonatorId != null）的会话只在虚拟联系人视角聊天列表里显示，不混入主消息列表
    val conversations = remember(allConversations) { allConversations.filter { it.impersonatorId == null } }
    val contacts by graph.contacts.contacts.collectAsState()
    val requests by graph.contacts.requests.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val groups by graph.groups.groups.collectAsState()

    var chatQuery by rememberSaveable { mutableStateOf("") }
    var contactsQuery by rememberSaveable { mutableStateOf("") }
    var activeLetter by rememberSaveable { mutableStateOf<String?>(null) }
    val chatListState = rememberLazyListState()
    val contactsListState = rememberLazyListState()
    val startSheet = rememberMochiSheetState()

    val safePage = page.coerceIn(0, 1)
    val keyword = contactsQuery.trim()

    val chatFiltered = remember(conversations, chatQuery, contacts, virtuals, groups) {
        val query = chatQuery.trim()
        if (query.isEmpty()) {
            conversations
        } else {
            conversations.filter { conversation ->
                val peerName = when (conversation.kind) {
                    ConversationKind.Group -> groups.firstOrNull { it.id == conversation.groupId }?.name
                    ConversationKind.Virtual -> virtuals.firstOrNull { it.id == conversation.peerId }?.name
                    ConversationKind.Direct -> contacts.firstOrNull { it.id == conversation.peerId }?.name
                } ?: conversation.title
                peerName.contains(query, ignoreCase = true) ||
                    conversation.lastMessagePreview.orEmpty().contains(query, ignoreCase = true)
            }
        }
    }

    val people = remember(contacts, virtuals) { mergeContactBook(contacts, virtuals) }
    val filteredPeople = remember(people, keyword) {
        if (keyword.isEmpty()) people
        else people.filter { it.name.contains(keyword, true) || it.subtitle.contains(keyword, true) }
    }
    val visibleGroups = remember(groups) {
        groups.filter { it.ownerId == com.zakchat.android.data.model.ME_ID || com.zakchat.android.data.model.ME_ID in it.memberIds }
    }
    val filteredGroups = remember(visibleGroups, keyword) {
        if (keyword.isEmpty()) visibleGroups
        else visibleGroups.filter { it.name.contains(keyword, true) || it.announcement.contains(keyword, true) }
    }
    val allLetters = remember(people) { people.map { indexLetter(it.name) }.distinct().sortedWith(indexLetterOrder) }
    val groupedPeople = remember(filteredPeople) {
        filteredPeople.groupBy { indexLetter(it.name) }.toSortedMap(indexLetterOrder)
    }
    val shownLetters = groupedPeople.keys.toList()
    val pendingCount = requests.count { it.status == FriendRequestStatus.Pending }

    val peopleCount = people.size
    val subtitle = if (safePage == 0) {
        if (conversations.isEmpty()) null else "${conversations.size} 个会话"
    } else {
        buildString {
            if (peopleCount > 0) append("$peopleCount 位好友")
            if (visibleGroups.isNotEmpty()) {
                if (isNotEmpty()) append(" / ")
                append("${visibleGroups.size} 个群聊")
            }
        }.ifBlank { null }
    }

    // 发起聊天 / 添加好友按钮：浮在底部液态玻璃标签栏正上方，右侧与底栏右缘（24dp 外边距）对齐，
    // 与底栏保持 14dp 间距；使用 MochiFloatingActionButton + 页面 backdrop，真机呈玻璃材质，模拟器回退实色。
    val fabBackdrop = rememberMochiBackdrop()
    val navBottom = WindowInsets.navigationBars.asPaddingValues().calculateBottomPadding()
    val fabBottomPadding = navBottom + 64.dp + 24.dp + 14.dp

    Box(Modifier.fillMaxSize()) {
        Box(Modifier.fillMaxSize().mochiBackdropSource(fabBackdrop)) {
        MochiLazyCompactTitleScaffold(
            title = "消息",
            subtitle = subtitle,
            listState = if (safePage == 0) chatListState else contactsListState,
            actions = {
                MochiSegmentedControl(
                    selectedIndex = safePage,
                    onSelect = { onPageChange(it) },
                    items = persistentListOf("聊天", "联系人"),
                    modifier = Modifier.width(132.dp).align(Alignment.CenterVertically),
                    behavior = MochiSegmentedDefaults.behavior(height = 30.dp, segmentPadding = 10.dp),
                )
            },
            onRefresh = {
                graph.requestSync()
                val r1 = graph.chat.refresh()
                val r2 = graph.contacts.refresh()
                val r3 = graph.groups.refresh()
                val r4 = graph.virtualContacts.refresh()
                if (r1.isFailure && r2.isFailure && r3.isFailure && r4.isFailure) {
                    val error = r1.exceptionOrNull()
                    toast.show("同步失败：${(error as? com.zakchat.android.data.remote.ApiException)?.userMessage() ?: error?.message ?: "未连接服务端"}")
                }
            },
        ) {
            item(key = "messages-search") {
                if (safePage == 0) {
                    ui.feice.mochi.basic.MochiSearchBar(
                        query = chatQuery,
                        onQueryChange = { chatQuery = it },
                        placeholder = "搜索会话或消息",
                    )
                } else {
                    ui.feice.mochi.basic.MochiSearchBar(
                        query = contactsQuery,
                        onQueryChange = { contactsQuery = it },
                        placeholder = "搜索好友或群聊",
                    )
                }
            }
            if (safePage == 0) {
                chatListItems(
                    conversationsEmpty = conversations.isEmpty(),
                    filtered = chatFiltered,
                    graph = graph,
                    nav = nav,
                    onStartChat = { startSheet.show() },
                )
            } else {
                contactsListItems(
                    peopleCount = peopleCount,
                    people = people,
                    requestsCount = requests.size,
                    pendingCount = pendingCount,
                    keyword = keyword,
                    activeLetter = activeLetter,
                    filteredPeople = filteredPeople,
                    filteredGroups = filteredGroups,
                    shownLetters = shownLetters,
                    groupedPeople = groupedPeople,
                    meName = profile.nickname,
                    meAvatarPath = profile.avatarPath,
                )
            }
            // 给悬浮在底栏上方的 FAB 留出空间，最后一项不会被遮挡
            item(key = "fab-clearance") {
                Spacer(Modifier.height(88.dp))
            }
        }
        }

        CompositionLocalProvider(LocalMochiBackdrop provides fabBackdrop) {
            MochiFloatingActionButton(
                onClick = {
                    if (safePage == 0) startSheet.show() else nav.push(Routes.CONTACT_REQUESTS)
                },
                colors = MochiButtonDefaults.colors(MochiButtonStyle.Filled),
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(end = 24.dp, bottom = fabBottomPadding),
            ) {
                MochiLucideIcon(
                    if (safePage == 0) "square-pen" else "user-round-plus",
                    contentDescription = if (safePage == 0) "发起聊天" else "添加好友",
                )
            }
        }

        if (safePage == 1 && allLetters.size > 1 && contactsQuery.isBlank()) {
            MochiIndexBar(
                labels = allLetters.toImmutableList(),
                onSelect = { index ->
                    val letter = allLetters.getOrNull(index)
                    if (letter != null) activeLetter = if (activeLetter == letter) null else letter
                },
                modifier = Modifier.align(Alignment.CenterEnd).padding(end = 2.dp),
            )
        }
    }

    ChatStartSheet(state = startSheet, graph = graph, nav = nav)
}
