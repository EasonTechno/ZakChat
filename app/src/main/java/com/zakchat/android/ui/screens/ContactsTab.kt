package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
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
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.initialsOf
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBadge
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiEditMenuItem
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiSearchBar
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiIndexBar
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.navigation.MochiLazyLargeTitleScaffold
import ui.feice.mochi.theme.MochiTheme

private fun indexLetter(name: String): String {
    val first = name.trim().firstOrNull() ?: return "#"
    return if (first.isLetter()) first.uppercaseChar().toString() else "#"
}

@Composable
fun ContactsTab() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val contacts by graph.contacts.contacts.collectAsState()
    val requests by graph.contacts.requests.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val groups by graph.groups.groups.collectAsState()

    var query by rememberSaveable { mutableStateOf("") }
    var activeLetter by rememberSaveable { mutableStateOf<String?>(null) }
    val keyword = query.trim()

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

    Box(Modifier.fillMaxSize()) {
        MochiLazyLargeTitleScaffold(
            title = "联系人",
            subtitle = buildString {
                if (contacts.isNotEmpty()) append("${contacts.size} 位好友")
                if (virtuals.isNotEmpty()) {
                    if (isNotEmpty()) append(" / ")
                    append("${virtuals.size} 位虚拟联系人")
                }
                if (groups.isNotEmpty()) {
                    if (isNotEmpty()) append(" / ")
                    append("${groups.size} 个群聊")
                }
            }.ifBlank { null },
            actions = {
                MochiBarIconButton(onClick = { nav.push(Routes.VIRTUAL_NEW) }) {
                    MochiLucideIcon("user-round-plus", contentDescription = "新建虚拟联系人")
                }
            },
            searchBar = {
                MochiSearchBar(
                    query = query,
                    onQueryChange = { query = it },
                    placeholder = "搜索好友、虚拟联系人或群聊",
                )
            },
            onRefresh = {
                val r1 = graph.contacts.refresh()
                val r2 = graph.groups.refresh()
                val r3 = graph.virtualContacts.refresh()
                if (r1.isFailure && r2.isFailure && r3.isFailure) {
                    toast.show("同步失败：${r1.exceptionOrNull()?.message ?: "未连接服务端"}")
                }
            },
        ) {
            mochiListSection(key = "friend-requests") {
                row(key = "new-friends") {
                    MochiListRow(
                        title = "新的朋友",
                        subtitle = if (requests.isEmpty()) "好友申请自动通过" else "已记录 ${requests.size} 条申请 / 自动通过",
                        leading = { MochiLucideIcon("user-round-plus") },
                        trailing = if (pendingCount > 0) {
                            { MochiBadge(text = pendingCount.coerceAtMost(99).toString()) }
                        } else {
                            null
                        },
                        chevron = true,
                        onClick = { nav.push(Routes.CONTACT_REQUESTS) },
                    )
                }
            }

            mochiListSection(key = "virtual-contacts", header = "虚拟联系人") {
                if (filteredVirtuals.isEmpty()) {
                    row(key = "virtual-empty") {
                        MochiListRow(
                            title = if (keyword.isEmpty()) "新建虚拟联系人" else "没有匹配的虚拟联系人",
                            subtitle = if (keyword.isEmpty()) "设定姓名、头像、简介、人格与自动回复策略" else "换个关键词试试",
                            leading = { MochiLucideIcon("brain") },
                            chevron = keyword.isEmpty(),
                            onClick = if (keyword.isEmpty()) ({ nav.push(Routes.VIRTUAL_NEW) }) else null,
                        )
                    }
                } else {
                    rows(filteredVirtuals, key = { it.id }) { virtual ->
                        MochiListRow(
                            title = virtual.name,
                            subtitle = virtual.bio.ifBlank { virtual.persona.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty() }.ifBlank { "虚拟联系人" },
                            leading = { MochiAvatarFor(virtual.name, virtual.avatarPath, 42.dp) },
                            status = {
                                MochiListStatusChip(
                                    text = if (!virtual.isCreator) "虚拟联系人" else if (virtual.autoReply) "自动回复" else "手动",
                                    containerColor = MochiTheme.colorScheme.secondaryContainer,
                                    contentColor = MochiTheme.colorScheme.onSecondaryContainer,
                                )
                            },
                            chevron = true,
                            onClick = { nav.push(Routes.virtualProfile(virtual.id)) },
                        )
                    }
                    row(key = "virtual-add") {
                        MochiListButton(text = "新建虚拟联系人", onClick = { nav.push(Routes.VIRTUAL_NEW) })
                    }
                }
            }

            mochiListSection(key = "groups", header = "群聊") {
                rows(filteredGroups, key = { it.id }) { group ->
                    val initials = group.memberIds.mapNotNull { id ->
                        virtuals.firstOrNull { it.id == id }?.name ?: contacts.firstOrNull { it.id == id }?.name
                    }.map { initialsOf(it) }.toImmutableList()
                    MochiListRow(
                        title = group.name,
                        subtitle = "${group.memberIds.size + 1} 人",
                        leading = {
                            if (initials.size > 1) {
                                ui.feice.mochi.basic.MochiAvatarGroup(initials = initials, max = 4, size = 30.dp)
                            } else {
                                MochiAvatarFor(group.name, null, 42.dp)
                            }
                        },
                        chevron = true,
                        onClick = {
                            scope.launch {
                                val conversation = graph.chat.ensureConversation(
                                    kind = ConversationKind.Group,
                                    groupId = group.id,
                                    title = group.name,
                                )
                                nav.push(Routes.chat(conversation.id))
                            }
                        },
                    )
                }
                row(key = "group-new") {
                    MochiListButton(text = "发起群聊", onClick = { nav.push(Routes.GROUP_NEW) })
                }
            }

            if (contacts.isEmpty()) {
                item(key = "friends-empty") {
                    MochiEmptyState(
                        title = "还没有好友",
                        message = "添加好友时申请会自动通过，也可以先创建虚拟联系人。",
                        icon = { MochiLucideIcon("users-round", size = 48.dp) },
                        action = {
                            MochiButton(onClick = { nav.push(Routes.CONTACT_REQUESTS) }) {
                                Text("添加好友")
                            }
                        },
                    )
                }
            } else if (filteredContacts.isEmpty()) {
                item(key = "friends-no-result") {
                    MochiEmptyState(
                        title = "没有匹配的好友",
                        message = "换个关键词试试。",
                        icon = { MochiLucideIcon("search", size = 48.dp) },
                    )
                }
            } else {
                shownLetters.forEach { letter ->
                    if (activeLetter == null || activeLetter == letter) {
                        mochiListSection(key = "friends-$letter", header = letter) {
                            rows(groupedContacts[letter].orEmpty(), key = { it.id }) { contact ->
                                val menuItems = remember(contact.id, contact.name) {
                                    persistentListOf(
                                        MochiEditMenuItem(
                                            label = "发消息",
                                            icon = { tint -> MochiLucideIcon("message-circle", tint = tint, size = 18.dp) },
                                        ) {
                                            scope.launch {
                                                val conversation = graph.chat.ensureConversation(
                                                    kind = ConversationKind.Direct,
                                                    peerId = contact.id,
                                                    title = contact.name,
                                                    avatarPath = contact.avatarPath,
                                                )
                                                nav.push(Routes.chat(conversation.id))
                                            }
                                        },
                                        MochiEditMenuItem(
                                            label = "删除",
                                            destructive = true,
                                            icon = { tint -> MochiLucideIcon("trash-2", tint = tint, size = 18.dp) },
                                        ) {
                                            scope.launch {
                                                graph.contacts.removeContact(contact.id)
                                                toast.show("已删除好友")
                                            }
                                        },
                                    )
                                }
                                MochiListRow(
                                    title = contact.name,
                                    subtitle = contact.note.ifBlank { contact.bio }.takeIf { it.isNotBlank() },
                                    leading = { MochiAvatarFor(contact.name, contact.avatarPath, 42.dp) },
                                    chevron = true,
                                    modifier = Modifier.mochiEditMenu(items = menuItems),
                                    onClick = { nav.push(Routes.contact(contact.id)) },
                                )
                            }
                        }
                    }
                }
            }
        }

        if (allLetters.size > 1 && keyword.isEmpty()) {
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
}
