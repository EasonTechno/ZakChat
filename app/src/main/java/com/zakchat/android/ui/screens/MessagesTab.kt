package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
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
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiIndexBar
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold

/**
 * 合并后的「消息」页：标题栏下方用 MochiSegmentedControl 在「聊天 / 联系人」两个页签间切换；
 * 两个页签各自保留搜索词、滚动位置与字母索引状态。
 */
@Composable
fun MessagesTab(page: Int, onPageChange: (Int) -> Unit) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current

    val conversations by graph.chat.conversations.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val requests by graph.contacts.requests.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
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

    val filteredVirtuals = remember(virtuals, keyword) {
        if (keyword.isEmpty()) virtuals
        else virtuals.filter { it.name.contains(keyword, true) || it.bio.contains(keyword, true) || it.persona.contains(keyword, true) }
    }
    val filteredGroups = remember(groups, keyword) {
        if (keyword.isEmpty()) groups
        else groups.filter { it.name.contains(keyword, true) || it.announcement.contains(keyword, true) }
    }
    val filteredContacts = remember(contacts, keyword) {
        if (keyword.isEmpty()) contacts
        else contacts.filter { it.name.contains(keyword, true) || it.note.contains(keyword, true) || it.bio.contains(keyword, true) }
    }
    val allLetters = remember(contacts) { contacts.map { indexLetter(it.name) }.distinct().sorted() }
    val groupedContacts = remember(filteredContacts) {
        filteredContacts.groupBy { indexLetter(it.name) }.toSortedMap()
    }
    val shownLetters = groupedContacts.keys.toList()
    val pendingCount = requests.count { it.status == FriendRequestStatus.Pending }

    val subtitle = if (safePage == 0) {
        if (conversations.isEmpty()) null else "${conversations.size} 个会话"
    } else {
        buildString {
            if (contacts.isNotEmpty()) append("${contacts.size} 位好友")
            if (virtuals.isNotEmpty()) {
                if (isNotEmpty()) append(" / ")
                append("${virtuals.size} 位虚拟联系人")
            }
            if (groups.isNotEmpty()) {
                if (isNotEmpty()) append(" / ")
                append("${groups.size} 个群聊")
            }
        }.ifBlank { null }
    }

    Box(Modifier.fillMaxSize()) {
        MochiLazyCompactTitleScaffold(
            title = "消息",
            subtitle = subtitle,
            listState = if (safePage == 0) chatListState else contactsListState,
            actions = {
                if (safePage == 0) {
                    MochiBarIconButton(onClick = { startSheet.show() }) {
                        MochiLucideIcon("square-pen", contentDescription = "发起聊天")
                    }
                } else {
                    MochiBarIconButton(onClick = { nav.push(Routes.VIRTUAL_NEW) }) {
                        MochiLucideIcon("user-round-plus", contentDescription = "新建虚拟联系人")
                    }
                }
            },
            onRefresh = {
                val r1 = graph.chat.refresh()
                val r2 = graph.contacts.refresh()
                val r3 = graph.groups.refresh()
                val r4 = graph.virtualContacts.refresh()
                if (r1.isFailure && r2.isFailure && r3.isFailure && r4.isFailure) {
                    toast.show("同步失败：${r1.exceptionOrNull()?.message ?: "未连接服务端"}")
                }
            },
        ) {
            item(key = "messages-page-switch") {
                MochiSegmentedControl(
                    selectedIndex = safePage,
                    onSelect = { onPageChange(it) },
                    items = persistentListOf("聊天", "联系人"),
                    modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
                )
            }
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
                        placeholder = "搜索好友、虚拟联系人或群聊",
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
                    contactsEmpty = contacts.isEmpty(),
                    requestsCount = requests.size,
                    pendingCount = pendingCount,
                    keyword = keyword,
                    activeLetter = activeLetter,
                    contacts = contacts,
                    virtuals = virtuals,
                    filteredVirtuals = filteredVirtuals,
                    filteredGroups = filteredGroups,
                    filteredContacts = filteredContacts,
                    shownLetters = shownLetters,
                    groupedContacts = groupedContacts,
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
