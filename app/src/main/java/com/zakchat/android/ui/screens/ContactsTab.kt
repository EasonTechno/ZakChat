package com.zakchat.android.ui.screens

import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.initialsOf
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiAvatarGroup
import ui.feice.mochi.basic.MochiBadge
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiEditMenuItem
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.theme.MochiTheme

internal fun indexLetter(name: String): String {
    val first = name.trim().firstOrNull() ?: return "#"
    return if (first.isLetter()) first.uppercaseChar().toString() else "#"
}

/** 合并页「消息」中的联系人页签内容（放到 MessagesTab 的 LazyListScope 中）。 */
fun LazyListScope.contactsListItems(
    contactsEmpty: Boolean,
    requestsCount: Int,
    pendingCount: Int,
    keyword: String,
    activeLetter: String?,
    contacts: List<Contact>,
    virtuals: List<VirtualContact>,
    filteredVirtuals: List<VirtualContact>,
    filteredGroups: List<Group>,
    filteredContacts: List<Contact>,
    shownLetters: List<String>,
    groupedContacts: Map<String, List<Contact>>,
) {
    mochiListSection(key = "friend-requests") {
        row(key = "new-friends") {
            val nav = LocalNav.current
            MochiListRow(
                title = "新的朋友",
                subtitle = if (requestsCount == 0) "好友申请自动通过" else "已记录 $requestsCount 条申请 / 自动通过",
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
                val nav = LocalNav.current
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
                val nav = LocalNav.current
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
                val nav = LocalNav.current
                MochiListButton(text = "新建虚拟联系人", onClick = { nav.push(Routes.VIRTUAL_NEW) })
            }
        }
    }

    mochiListSection(key = "groups", header = "群聊") {
        rows(filteredGroups, key = { it.id }) { group ->
            val graph = LocalGraph.current
            val nav = LocalNav.current
            val scope = rememberCoroutineScope()
            val initials = group.memberIds.mapNotNull { id ->
                virtuals.firstOrNull { it.id == id }?.name ?: contacts.firstOrNull { it.id == id }?.name
            }.map { initialsOf(it) }.toImmutableList()
            MochiListRow(
                title = group.name,
                subtitle = "${group.memberIds.size + 1} 人",
                leading = {
                    if (initials.size > 1) {
                        MochiAvatarGroup(initials = initials, max = 4, size = 30.dp)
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
            val nav = LocalNav.current
            MochiListButton(text = "发起群聊", onClick = { nav.push(Routes.GROUP_NEW) })
        }
    }

    if (contactsEmpty) {
        item(key = "friends-empty") {
            val nav = LocalNav.current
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
                        val graph = LocalGraph.current
                        val nav = LocalNav.current
                        val toast = LocalToast.current
                        val scope = rememberCoroutineScope()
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
