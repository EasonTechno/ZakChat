package com.zakchat.android.ui.screens

import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.ui.glue.GroupAvatarFor
import com.zakchat.android.ui.glue.GroupAvatarMember
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.launchRequest
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import kotlinx.collections.immutable.persistentListOf
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBadge
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiEditMenuItem
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows

internal fun indexLetter(name: String): String {
    val first = name.trim().firstOrNull() ?: return "#"
    val initial = com.zakchat.android.ui.glue.latinInitialOfChar(first)
    return if (initial in 'A'..'Z') initial.toString() else "#"
}

/** 联系人索引排序：A–Z 在前，非字母 `#` 在最后 */
internal val indexLetterOrder: Comparator<String> = compareBy<String>(
    { if (it == "#") 1 else 0 },
    { it },
)

/** 联系人列表中与普通好友同构的一行；虚拟联系人与普通联系人使用完全相同的字段与渲染。 */
data class ContactBookEntry(
    val id: String,
    val name: String,
    val avatarPath: String?,
    val subtitle: String,
    val isVirtual: Boolean,
    val createdAt: Long,
)

internal fun mergeContactBook(contacts: List<Contact>, virtuals: List<VirtualContact>): List<ContactBookEntry> =
    (contacts.map { contact ->
        ContactBookEntry(
            id = contact.id,
            name = contact.name,
            avatarPath = contact.avatarPath,
            subtitle = contact.note.ifBlank { contact.bio },
            isVirtual = contact.isVirtual,
            createdAt = contact.createdAt,
        )
    } + virtuals.map { virtual ->
        ContactBookEntry(
            id = virtual.id,
            name = virtual.name,
            avatarPath = virtual.avatarPath,
            subtitle = virtual.note.ifBlank { virtual.bio },
            isVirtual = true,
            createdAt = virtual.createdAt,
        )
    }).sortedBy { it.name }

/** 合并页「消息」中的联系人页签内容（放到 MessagesTab 的 LazyListScope 中）。 */
fun LazyListScope.contactsListItems(
    peopleCount: Int,
    people: List<ContactBookEntry>,
    requestsCount: Int,
    pendingCount: Int,
    keyword: String,
    activeLetter: String?,
    filteredPeople: List<ContactBookEntry>,
    filteredGroups: List<Group>,
    shownLetters: List<String>,
    groupedPeople: Map<String, List<ContactBookEntry>>,
    meName: String = "我",
    meAvatarPath: String? = null,
) {
    val peopleById = people.associateBy { it.id }

    mochiListSection(key = "friend-requests") {
        row(key = "new-friends") {
            val nav = LocalNav.current
            MochiListRow(
                title = "新的朋友",
                subtitle = if (requestsCount == 0) "暂无好友申请" else if (pendingCount > 0) "$pendingCount 条待处理申请" else "共 $requestsCount 条申请",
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

    mochiListSection(key = "groups", header = "群聊") {
        rows(filteredGroups, key = { it.id }) { group ->
            val graph = LocalGraph.current
            val nav = LocalNav.current
            val toast = LocalToast.current
            val scope = rememberCoroutineScope()
            val members = (group.memberIds + group.ownerId).distinct().mapNotNull { id ->
                when {
                    id == "me" -> GroupAvatarMember(meName.ifBlank { "我" }, meAvatarPath)
                    else -> peopleById[id]?.let { GroupAvatarMember(it.name, it.avatarPath) }
                }
            }.ifEmpty { listOf(GroupAvatarMember(group.name, null)) }
            MochiListRow(
                title = group.name,
                subtitle = "${(group.memberIds + group.ownerId).distinct().size} 人",
                leading = {
                    GroupAvatarFor(members = members, size = 42.dp)
                },
                chevron = true,
                onClick = {
                    scope.launchRequest(toast) {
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

    if (peopleCount == 0) {
        item(key = "friends-empty") {
            val nav = LocalNav.current
            MochiEmptyState(
                title = "还没有好友",
                message = "添加好友后可以发起聊天或创建群聊。",
                icon = { MochiLucideIcon("users-round", size = 48.dp) },
                action = {
                    MochiButton(onClick = { nav.push(Routes.CONTACT_REQUESTS) }) {
                        Text("添加好友")
                    }
                },
            )
        }
    } else if (filteredPeople.isEmpty()) {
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
                    rows(groupedPeople[letter].orEmpty(), key = { it.id }) { person ->
                        val graph = LocalGraph.current
                        val nav = LocalNav.current
                        val toast = LocalToast.current
                        val scope = rememberCoroutineScope()
                        val menuItems = remember(person.id, person.name, person.isVirtual) {
                            persistentListOf(
                                MochiEditMenuItem(
                                    label = "发消息",
                                    icon = { tint -> MochiLucideIcon("message-circle", tint = tint, size = 18.dp) },
                                ) {
                                    scope.launch {
                                        runCatching {
                                            graph.chat.ensureConversation(
                                                kind = if (person.isVirtual) ConversationKind.Virtual else ConversationKind.Direct,
                                                peerId = person.id,
                                                title = person.name,
                                                avatarPath = person.avatarPath,
                                            )
                                        }.onSuccess { conversation ->
                                            nav.push(Routes.chat(conversation.id))
                                        }.onFailure { error ->
                                            toast.show("无法发起会话：${(error as? com.zakchat.android.data.remote.ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
                                        }
                                    }
                                },
                                MochiEditMenuItem(
                                    label = "删除",
                                    destructive = true,
                                    icon = { tint -> MochiLucideIcon("trash-2", tint = tint, size = 18.dp) },
                                ) {
                                    scope.launch {
                                        val ownedVirtual = graph.findVirtual(person.id) != null
                                        runCatching {
                                            if (ownedVirtual) {
                                                graph.deleteVirtualContact(person.id)
                                            } else {
                                                graph.contacts.removeContact(person.id)
                                            }
                                        }.onSuccess { toast.show("已删除好友") }
                                            .onFailure { error ->
                                                toast.show("删除失败：${(error as? com.zakchat.android.data.remote.ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
                                            }
                                    }
                                },
                            )
                        }
                        MochiListRow(
                            title = person.name,
                            subtitle = person.subtitle.takeIf { it.isNotBlank() },
                            leading = { MochiAvatarFor(person.name, person.avatarPath, 42.dp) },
                            chevron = true,
                            modifier = Modifier.mochiEditMenu(items = menuItems),
                            onClick = {
                                val ownedVirtual = graph.findVirtual(person.id) != null
                                nav.push(if (ownedVirtual) Routes.virtualProfile(person.id) else Routes.contact(person.id))
                            },
                        )
                    }
                }
            }
        }
    }
}
