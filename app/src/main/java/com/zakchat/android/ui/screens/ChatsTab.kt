package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatChatTime
import com.zakchat.android.ui.glue.initialsOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiAvatarGroup
import ui.feice.mochi.basic.MochiBadge
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiEditMenuItem
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSheetState
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.navigation.MochiNavigator
import ui.feice.mochi.theme.MochiTheme

/** 合并页「消息」中的聊天页签内容（放到 MessagesTab 的 LazyListScope 中）。 */
fun LazyListScope.chatListItems(
    conversationsEmpty: Boolean,
    filtered: List<Conversation>,
    graph: AppGraph,
    nav: MochiNavigator,
    onStartChat: () -> Unit,
) {
    if (conversationsEmpty) {
        item(key = "chats-empty") {
            MochiEmptyState(
                title = "还没有会话",
                message = "创建虚拟联系人或添加好友后，从第一段对话开始。",
                icon = { MochiLucideIcon("message-circle", size = 48.dp) },
                action = {
                    MochiButton(onClick = onStartChat) {
                        Text("发起聊天")
                    }
                },
            )
        }
    } else if (filtered.isEmpty()) {
        item(key = "chats-no-result") {
            MochiEmptyState(
                title = "没有匹配的会话",
                message = "换一个关键词试试。",
                icon = { MochiLucideIcon("search", size = 48.dp) },
            )
        }
    } else {
        mochiListSection(key = "conversations") {
            rows(filtered, key = { it.id }) { conversation ->
                ConversationRow(conversation = conversation, graph = graph, nav = nav)
            }
        }
    }
}

@Composable
fun ChatStartSheet(state: MochiSheetState, graph: AppGraph, nav: MochiNavigator) {
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val scope = rememberCoroutineScope()

    MochiSheet(state = state) {
        MochiSheetHeader(
            title = "发起聊天",
            navigationIcon = {
                MochiBarIconButton(onClick = { state.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            val peers = remember(contacts, virtuals) {
                buildList {
                    virtuals.forEach { add(StartPeer(it.id, it.name, it.avatarPath, ConversationKind.Virtual, "虚拟联系人 / 自动回复")) }
                    contacts.forEach { add(StartPeer(it.id, it.name, it.avatarPath, ConversationKind.Direct, it.note.ifBlank { "好友" })) }
                }
            }
            if (peers.isEmpty()) {
                MochiEmptyState(
                    title = "还没有联系人",
                    message = "创建一个虚拟联系人，设置人格与自动回复策略后即可开始对话。",
                    icon = { MochiLucideIcon("user-round-plus", size = 48.dp) },
                    action = {
                        MochiButton(onClick = {
                            state.hide()
                            nav.push(Routes.VIRTUAL_NEW)
                        }) {
                            Text("新建虚拟联系人")
                        }
                    },
                )
            } else {
                MochiListSection {
                    peers.forEach { peer ->
                        MochiListRow(
                            title = peer.name,
                            subtitle = peer.subtitle,
                            leading = { MochiAvatarFor(peer.name, peer.avatarPath, 36.dp) },
                            chevron = true,
                            onClick = {
                                state.hide()
                                scope.launch {
                                    val conversation = graph.chat.ensureConversation(
                                        kind = peer.kind,
                                        peerId = peer.id,
                                        title = peer.name,
                                        avatarPath = peer.avatarPath,
                                    )
                                    nav.push(Routes.chat(conversation.id))
                                }
                            },
                        )
                    }
                }
                Spacer(Modifier.height(12.dp))
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    MochiButton(
                        onClick = {
                            state.hide()
                            nav.push(Routes.VIRTUAL_NEW)
                        },
                        style = MochiButtonStyle.Tonal,
                    ) {
                        Text("新建虚拟联系人")
                    }
                }
            }
        }
    }
}

private data class StartPeer(
    val id: String,
    val name: String,
    val avatarPath: String?,
    val kind: ConversationKind,
    val subtitle: String,
)

@Composable
internal fun ConversationRow(conversation: Conversation, graph: AppGraph, nav: MochiNavigator) {
    val scope = rememberCoroutineScope()
    val toast = LocalToast.current
    val groups by graph.groups.groups.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()

    val group = if (conversation.kind == ConversationKind.Group) groups.firstOrNull { it.id == conversation.groupId } else null
    val virtual = if (conversation.kind == ConversationKind.Virtual) virtuals.firstOrNull { it.id == conversation.peerId } else null
    val contact = if (conversation.kind == ConversationKind.Direct) contacts.firstOrNull { it.id == conversation.peerId } else null
    val title = when (conversation.kind) {
        ConversationKind.Group -> group?.name ?: conversation.title
        ConversationKind.Virtual -> virtual?.name ?: conversation.title
        ConversationKind.Direct -> contact?.name ?: conversation.title
    }.ifBlank { "未命名会话" }
    val avatarPath = when (conversation.kind) {
        ConversationKind.Group -> null
        ConversationKind.Virtual -> virtual?.avatarPath ?: conversation.avatarPath
        ConversationKind.Direct -> contact?.avatarPath ?: conversation.avatarPath
    }
    val preview = conversation.draft.takeIf { it.isNotBlank() }?.let { "[草稿] $it" }
        ?: conversation.lastMessagePreview
        ?: "开始聊天"

    val menuItems = remember(conversation.id, conversation.pinned, conversation.muted, conversation.unreadCount) {
        val list = mutableListOf<MochiEditMenuItem>()
        list += MochiEditMenuItem(
            label = if (conversation.pinned) "取消置顶" else "置顶",
            icon = { tint -> MochiLucideIcon(if (conversation.pinned) "pin-off" else "pin", tint = tint, size = 18.dp) },
        ) { scope.launch { graph.chat.setPinned(conversation.id, !conversation.pinned) } }
        if (conversation.unreadCount > 0) {
            list += MochiEditMenuItem(
                label = "已读",
                icon = { tint -> MochiLucideIcon("check-check", tint = tint, size = 18.dp) },
            ) { scope.launch { graph.chat.markRead(conversation.id) } }
        }
        list += MochiEditMenuItem(
            label = if (conversation.muted) "取消静音" else "静音",
            icon = { tint -> MochiLucideIcon(if (conversation.muted) "bell" else "bell-off", tint = tint, size = 18.dp) },
        ) { scope.launch { graph.chat.setMuted(conversation.id, !conversation.muted) } }
        list += MochiEditMenuItem(
            label = "删除",
            destructive = true,
            icon = { tint -> MochiLucideIcon("trash-2", tint = tint, size = 18.dp) },
        ) {
            scope.launch {
                graph.chat.deleteConversation(conversation.id)
                toast.show("已删除会话")
            }
        }
        list.toImmutableList()
    }

    MochiListRow(
        title = title,
        subtitle = preview,
        modifier = Modifier.mochiEditMenu(items = menuItems),
        onClick = { nav.push(Routes.chat(conversation.id)) },
        status = if (conversation.pinned) {
            { MochiListStatusChip(text = "置顶") }
        } else {
            null
        },
        leading = {
            if (conversation.kind == ConversationKind.Group) {
                val initials = group?.memberIds.orEmpty().mapNotNull { id ->
                    virtuals.firstOrNull { it.id == id }?.name ?: contacts.firstOrNull { it.id == id }?.name
                }.map { initialsOf(it) }.toImmutableList()
                if (initials.size > 1) {
                    MochiAvatarGroup(initials = initials, max = 4, size = 30.dp)
                } else {
                    MochiAvatarFor(title, null, 42.dp)
                }
            } else {
                MochiAvatarFor(title, avatarPath, 42.dp)
            }
        },
        trailing = {
            Column(
                horizontalAlignment = Alignment.End,
                verticalArrangement = Arrangement.spacedBy(4.dp),
                modifier = Modifier.padding(start = 8.dp),
            ) {
                Text(
                    text = formatChatTime(conversation.lastMessageAt),
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
                when {
                    conversation.unreadCount > 0 -> MochiBadge(
                        text = if (conversation.muted) "" else conversation.unreadCount.coerceAtMost(99).toString(),
                    )
                    conversation.muted -> MochiLucideIcon(
                        "bell-off",
                        size = 16.dp,
                        tint = MochiTheme.colorScheme.onSurfaceVariant,
                        contentDescription = "已静音",
                    )
                }
            }
        },
    )
}
