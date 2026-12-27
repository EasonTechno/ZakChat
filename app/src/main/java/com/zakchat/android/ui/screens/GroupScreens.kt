package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.ui.glue.GroupAvatarFor
import com.zakchat.android.ui.glue.GroupAvatarMember
import com.zakchat.android.ui.glue.GroupMemberInfo
import com.zakchat.android.ui.glue.GroupMemberRole
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.launchRequest
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.groupMembersOf
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiIconDropdown
import ui.feice.mochi.basic.MochiItem
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiSearchBar
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSheetState
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

private fun groupConversationTitle(group: Group) = group.name.ifBlank { "群聊" }

private fun roleOf(group: Group, memberId: String): GroupMemberRole = when {
    memberId == group.ownerId -> GroupMemberRole.Owner
    memberId in group.adminIds -> GroupMemberRole.Admin
    else -> GroupMemberRole.Member
}

/** 群公告 / 群名修改后的系统消息（写入群会话）。 */
private suspend fun appendGroupSystemMessage(graph: com.zakchat.android.AppGraph, groupId: String, text: String) {
    val conversation = graph.chat.conversations.value.firstOrNull { it.groupId == groupId } ?: return
    graph.chat.appendSystemMessage(conversation.id, text)
}

// ------------------------------------------------------------------ 群设置页

@Composable
fun GroupSettingsScreen(groupId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val groups by graph.groups.groups.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()

    val group = groups.firstOrNull { it.id == groupId }
    if (group == null) {
        MochiLazyCompactTitleScaffold(title = "群聊设置", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "群聊不存在",
                    message = "群聊可能已解散或被移出。",
                    icon = { MochiLucideIcon("users-round", size = 48.dp) },
                )
            }
        }
        return
    }

    val members = remember(group, contacts, virtuals, profile) {
        groupMembersOf(group, contacts, virtuals, profile.nickname, profile.avatarPath)
    }
    val conversation = conversations.firstOrNull { it.groupId == group.id }
    val isOwner = group.ownerId == ME_ID
    val isAdmin = isOwner || ME_ID in group.adminIds
    val active = !group.dissolved
    val canEdit = isAdmin && active
    val canAdd = active

    val nameSheet = rememberMochiSheetState()
    val announcementSheet = rememberMochiSheetState()
    val addSheet = rememberMochiSheetState()
    val transferSheet = rememberMochiSheetState()
    var nameDraft by rememberSaveable(group.id, group.name) { mutableStateOf(group.name) }
    var announcementDraft by rememberSaveable(group.id, group.announcement) { mutableStateOf(group.announcement) }
    var savingName by remember { mutableStateOf(false) }
    var savingAnnouncement by remember { mutableStateOf(false) }
    var confirmDissolve by remember { mutableStateOf(false) }
    var confirmLeave by remember { mutableStateOf(false) }
    var pendingTransfer by remember { mutableStateOf<GroupMemberInfo?>(null) }

    MochiLazyCompactTitleScaffold(
        title = "群聊设置",
        subtitle = group.name,
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "group-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                GroupAvatarFor(members = members.map { GroupAvatarMember(it.name, it.avatarPath) }, size = 72.dp)
                Text(
                    text = group.name.ifBlank { "未命名群聊" },
                    style = MochiTheme.textStyles.headlineSmall.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    MochiListStatusChip(text = "${members.size} 人")
                    MochiListStatusChip(
                        text = when {
                            group.dissolved -> "已解散"
                            isOwner -> "我是群主"
                            isAdmin -> "我是管理员"
                            else -> "群成员"
                        },
                        containerColor = if (group.dissolved) {
                            MochiTheme.colorScheme.errorContainer
                        } else {
                            MochiTheme.colorScheme.secondaryContainer
                        },
                        contentColor = if (group.dissolved) {
                            MochiTheme.colorScheme.onErrorContainer
                        } else {
                            MochiTheme.colorScheme.onSecondaryContainer
                        },
                    )
                }
                Text(
                    text = "群头像由成员头像堆叠组成",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
            }
        }

        item(key = "group-info") {
            MochiListSection(
                header = "群资料",
                footer = when {
                    group.dissolved -> "群聊已解散，历史记录只读。"
                    canEdit -> "群主与管理员可修改群名称、群公告；点击成员进入成员管理。"
                    else -> "仅群主与管理员可修改群资料；任何成员都可以邀请好友入群。"
                },
            ) {
                MochiListRow(
                    title = "群名称",
                    value = group.name.ifBlank { "未设置" },
                    leading = { MochiLucideIcon("users-round") },
                    chevron = canEdit,
                    onClick = if (canEdit) {
                        {
                            nameDraft = group.name
                            nameSheet.show()
                        }
                    } else {
                        null
                    },
                )
                MochiListRow(
                    title = "群公告",
                    value = group.announcement.lineSequence().firstOrNull { it.isNotBlank() }?.take(22) ?: "未设置",
                    leading = { MochiLucideIcon("megaphone") },
                    chevron = true,
                    onClick = {
                        announcementDraft = group.announcement
                        announcementSheet.show()
                    },
                )
                MochiListRow(
                    title = "群成员",
                    value = "${members.size} 人",
                    leading = { GroupAvatarFor(members = members.map { GroupAvatarMember(it.name, it.avatarPath) }, size = 36.dp) },
                    chevron = true,
                    onClick = { nav.push(Routes.groupMembers(group.id)) },
                )
            }
        }

        item(key = "group-chat-switches") {
            MochiListSection(header = "群聊设置") {
                MochiListRow(
                    title = "置顶会话",
                    subtitle = "在消息列表优先显示",
                    leading = { MochiLucideIcon("pin") },
                    trailing = {
                        MochiSwitch(
                            checked = conversation?.pinned == true,
                            onCheckedChange = { checked ->
                                scope.launchRequest(toast) {
                                    val target = conversation ?: graph.chat.ensureConversation(
                                        kind = ConversationKind.Group,
                                        groupId = group.id,
                                        title = group.name,
                                    )
                                    graph.chat.setPinned(target.id, checked)
                                    toast.show(if (checked) "已置顶群聊" else "已取消置顶")
                                }
                            },
                        )
                    },
                )
                MochiListRow(
                    title = "消息免打扰",
                    subtitle = "新消息不提醒",
                    leading = { MochiLucideIcon("bell-off") },
                    trailing = {
                        MochiSwitch(
                            checked = conversation?.muted == true,
                            onCheckedChange = { checked ->
                                scope.launchRequest(toast) {
                                    val target = conversation ?: graph.chat.ensureConversation(
                                        kind = ConversationKind.Group,
                                        groupId = group.id,
                                        title = group.name,
                                    )
                                    graph.chat.setMuted(target.id, checked)
                                    toast.show(if (checked) "已开启免打扰" else "已关闭免打扰")
                                }
                            },
                        )
                    },
                )
            }
        }

        item(key = "group-member-actions") {
            MochiListSection(
                header = "成员与权限",
                footer = "权限与服务端一致：任何活跃成员可拉人；群主可设/撤管理员、转让群主、解散群聊；管理员可移除普通成员；群主需先转让才能退群。",
            ) {
                MochiListButton(
                    text = if (group.dissolved) "群聊已解散" else "邀请成员",
                    onClick = {
                        if (group.dissolved) {
                            toast.show("群聊已解散，无法邀请成员")
                        } else {
                            addSheet.show()
                        }
                    },
                )
                if (active) {
                    MochiListButton(
                        text = "管理成员（${members.size} 人）",
                        onClick = { nav.push(Routes.groupMembers(group.id)) },
                    )
                }
                if (isOwner && active) {
                    MochiListButton(text = "转让群主", onClick = { transferSheet.show() })
                    MochiListButton(text = "解散群聊", destructive = true, onClick = { confirmDissolve = true })
                    MochiListRow(
                        title = "退出群聊",
                        subtitle = "群主需先转让群主或解散群聊",
                        leading = { MochiLucideIcon("log-out") },
                        onClick = { toast.show("群主需先转让群主或解散群聊") },
                    )
                } else if (!isOwner && active) {
                    MochiListButton(text = "退出群聊", destructive = true, onClick = { confirmLeave = true })
                }
            }
        }
        item(key = "group-spacer") { Spacer(Modifier.height(16.dp)) }
    }

    // ---- 修改群名称
    MochiSheet(state = nameSheet) {
        MochiSheetHeader(
            title = "修改群名称",
            navigationIcon = {
                MochiBarIconButton(onClick = { nameSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(footer = "群名称 1–32 个字符。") {
                MochiListTextFieldRow(
                    value = nameDraft,
                    onValueChange = { nameDraft = it.take(32) },
                    label = "群名称",
                    placeholder = "输入群聊名称",
                    enabled = !savingName,
                )
            }
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                MochiLoadingButton(
                    onClick = {
                        val clean = nameDraft.trim()
                        if (clean.isEmpty() || savingName) return@MochiLoadingButton
                        savingName = true
                        scope.launchRequest(toast, onFinish = { savingName = false }) {
                            val updated = graph.groups.updateGroup(group.id, name = clean)
                            if (updated != null) {
                                if (conversation != null) {
                                    graph.chat.updateConversationMeta(conversation.id, title = clean)
                                    graph.chat.appendSystemMessage(conversation.id, "群名已改为「$clean」")
                                }
                                toast.show("群名称已更新")
                                nameSheet.hide()
                            } else {
                                toast.show("保存失败")
                            }
                        }
                    },
                    text = "保存",
                    loading = savingName,
                    enabled = nameDraft.trim().isNotEmpty() && nameDraft.trim() != group.name && !savingName,
                )
            }
        }
    }

    // ---- 群公告（管理员可编辑，普通成员只读）
    MochiSheet(state = announcementSheet) {
        MochiSheetHeader(
            title = if (canEdit) "编辑群公告" else "群公告",
            navigationIcon = {
                MochiBarIconButton(onClick = { announcementSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            if (canEdit) {
                MochiListSection(footer = "公告最多 500 字；保存后会写入一条系统消息并显示在群聊顶部。") {
                    MochiListTextFieldRow(
                        value = announcementDraft,
                        onValueChange = { announcementDraft = it.take(500) },
                        label = "公告",
                        placeholder = "写一条群公告",
                        singleLine = false,
                        maxLines = 6,
                        enabled = !savingAnnouncement,
                    )
                }
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    MochiLoadingButton(
                        onClick = {
                            if (savingAnnouncement) return@MochiLoadingButton
                            savingAnnouncement = true
                            scope.launchRequest(toast, onFinish = { savingAnnouncement = false }) {
                                val updated = graph.groups.updateGroup(group.id, announcement = announcementDraft)
                                if (updated != null) {
                                    if (updated.announcement.isNotBlank()) {
                                        appendGroupSystemMessage(graph, group.id, "群公告已更新：${updated.announcement.replace('\n', ' ').take(80)}")
                                    } else {
                                        appendGroupSystemMessage(graph, group.id, "群公告已清空")
                                    }
                                    toast.show("群公告已更新")
                                    announcementSheet.hide()
                                } else {
                                    toast.show("保存失败")
                                }
                            }
                        },
                        text = "保存群公告",
                        loading = savingAnnouncement,
                        enabled = announcementDraft.trim() != group.announcement.trim() && !savingAnnouncement,
                    )
                }
            } else {
                MochiListSection {
                    if (group.announcement.isBlank()) {
                        MochiEmptyState(
                            title = "暂无群公告",
                            message = "群主或管理员还没有发布群公告。",
                            icon = { MochiLucideIcon("megaphone", size = 40.dp) },
                        )
                    } else {
                        Column(Modifier.fillMaxWidth().padding(16.dp)) {
                            Text(
                                text = group.announcement,
                                style = MochiTheme.textStyles.body,
                                color = MochiTheme.colorScheme.onSurface,
                            )
                        }
                    }
                }
            }
        }
    }

    // ---- 邀请成员（任何活跃成员可拉人）
    AddMembersSheet(group = group, state = addSheet)

    // ---- 转让群主
    MochiSheet(state = transferSheet) {
        MochiSheetHeader(
            title = "转让群主",
            navigationIcon = {
                MochiBarIconButton(onClick = { transferSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            val candidates = members.filter { !it.isMe && it.id != group.ownerId }
            if (candidates.isEmpty()) {
                MochiEmptyState(
                    title = "暂无可转让成员",
                    message = "请先邀请其他成员入群。",
                    icon = { MochiLucideIcon("user-round-plus", size = 40.dp) },
                )
            } else {
                MochiListSection(footer = "转让后你将成为管理员，对方成为新群主。") {
                    candidates.forEach { member ->
                        MochiListRow(
                            title = member.name,
                            subtitle = member.role.label,
                            leading = { MochiAvatarFor(member.name, member.avatarPath, 36.dp) },
                            chevron = true,
                            onClick = {
                                transferSheet.hide()
                                pendingTransfer = member
                            },
                        )
                    }
                }
            }
        }
    }

    // ---- 确认对话框
    MochiDialog(
        visible = confirmDissolve,
        onDismissRequest = { confirmDissolve = false },
        title = "解散群聊？",
        message = "解散后所有成员将无法继续发言，历史记录仅保留为只读。此操作不可恢复。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("解散群聊", MochiDialogActionRole.Destructive) {
                confirmDissolve = false
                scope.launchRequest(toast) {
                    graph.groups.dissolveGroup(group.id)
                    appendGroupSystemMessage(graph, group.id, "群聊已解散")
                    toast.show("群聊已解散")
                }
            },
        ),
    )

    MochiDialog(
        visible = confirmLeave,
        onDismissRequest = { confirmLeave = false },
        title = "退出群聊？",
        message = "退出后将不再收到该群消息，群聊会从你的消息列表中移除。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("退出群聊", MochiDialogActionRole.Destructive) {
                confirmLeave = false
                scope.launchRequest(toast) {
                    val convId = conversation?.id
                    graph.groups.leaveGroup(group.id)
                    if (convId != null) graph.chat.deleteConversation(convId)
                    toast.show("已退出群聊")
                    nav.popToRootImmediately()
                }
            },
        ),
    )

    val transferTarget = pendingTransfer
    MochiDialog(
        visible = transferTarget != null,
        onDismissRequest = { pendingTransfer = null },
        title = "转让群主给「${transferTarget?.name.orEmpty()}」？",
        message = "转让后你将成为管理员，对方成为群主并拥有修改群资料、设管理员与解散群的权限。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) { pendingTransfer = null },
            MochiDialogAction("转让群主", MochiDialogActionRole.Destructive) {
                val target = transferTarget ?: return@MochiDialogAction
                pendingTransfer = null
                scope.launchRequest(toast) {
                    graph.groups.transferOwner(group.id, target.id)
                    appendGroupSystemMessage(graph, group.id, "${target.name} 成为新群主")
                    toast.show("已转让群主给「${target.name}」")
                }
            },
        ),
    )
}

// ------------------------------------------------------------------ 群成员列表

@Composable
fun GroupMembersScreen(groupId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val groups by graph.groups.groups.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()

    val group = groups.firstOrNull { it.id == groupId }
    if (group == null) {
        MochiLazyCompactTitleScaffold(title = "群成员", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "群聊不存在",
                    message = "群聊可能已解散或被移出。",
                    icon = { MochiLucideIcon("users-round", size = 48.dp) },
                )
            }
        }
        return
    }

    val members = remember(group, contacts, virtuals, profile) {
        groupMembersOf(group, contacts, virtuals, profile.nickname, profile.avatarPath)
    }
    val conversation = conversations.firstOrNull { it.groupId == group.id }
    val isOwner = group.ownerId == ME_ID
    val isAdmin = isOwner || ME_ID in group.adminIds
    val active = !group.dissolved

    val addSheet = rememberMochiSheetState()
    var query by rememberSaveable { mutableStateOf("") }
    var menuFor by remember { mutableStateOf<String?>(null) }
    var pendingRemove by remember { mutableStateOf<GroupMemberInfo?>(null) }
    var pendingTransfer by remember { mutableStateOf<GroupMemberInfo?>(null) }
    var confirmLeave by remember { mutableStateOf(false) }

    val filtered = members.filter {
        query.isBlank() || it.name.contains(query.trim(), ignoreCase = true) || it.role.label.contains(query.trim())
    }

    MochiLazyCompactTitleScaffold(
        title = "群成员",
        subtitle = "${group.name} · ${members.size} 人",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "members-search") {
            MochiSearchBar(
                query = query,
                onQueryChange = { query = it },
                placeholder = "搜索成员昵称或角色",
            )
        }
        if (group.dissolved) {
            item(key = "members-dissolved") {
                MochiListSection {
                    MochiListRow(
                        title = "群聊已解散",
                        subtitle = "成员列表仅供查看，历史记录只读。",
                        leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
                    )
                }
            }
        } else {
            item(key = "members-invite") {
                MochiListSection(header = "邀请", footer = "任何活跃成员可拉人入群；群主与管理员可管理成员角色。") {
                    MochiListButton(text = "邀请成员", onClick = { addSheet.show() })
                }
            }
        }
        if (filtered.isEmpty()) {
            item(key = "members-empty") {
                MochiEmptyState(
                    title = "没有匹配的成员",
                    message = "换一个关键词试试。",
                    icon = { MochiLucideIcon("search", size = 44.dp) },
                )
            }
        } else {
            item(key = "members-list") {
                MochiListSection(
                    header = "成员列表",
                    footer = "群主：${members.firstOrNull { it.role == GroupMemberRole.Owner }?.name ?: "未知"} · 共 ${members.size} 人（含 1 位群主${if (group.adminIds.isNotEmpty()) "、${group.adminIds.size} 位管理员" else ""}）",
                ) {
                    filtered.forEach { member ->
                        val canToggleAdmin = isOwner && active && !member.isMe && member.role != GroupMemberRole.Owner
                        val canRemove = active && !member.isMe && member.role != GroupMemberRole.Owner && (isOwner || (isAdmin && member.role == GroupMemberRole.Member))
                        val canTransfer = isOwner && active && !member.isMe && member.role != GroupMemberRole.Owner
                        val hasMenu = canToggleAdmin || canRemove || canTransfer
                        val menuItems = buildList<Pair<MochiItem, () -> Unit>> {
                            if (canToggleAdmin) {
                                add(
                                    MochiItem(
                                        label = if (member.role == GroupMemberRole.Admin) "取消管理员" else "设为管理员",
                                        icon = { tint -> MochiLucideIcon("shield", tint = tint) },
                                    ) to {
                                        scope.launchRequest(toast) {
                                            val updated = graph.groups.setAdmin(group.id, member.id, member.role != GroupMemberRole.Admin)
                                            if (updated != null) {
                                                val label = if (member.role == GroupMemberRole.Admin) "取消管理员" else "设为管理员"
                                                appendGroupSystemMessage(graph, group.id, "${member.name} $label")
                                                toast.show("已${label}：${member.name}")
                                            }
                                        }
                                    },
                                )
                            }
                            if (canTransfer) {
                                add(
                                    MochiItem(
                                        label = "转让群主",
                                        icon = { tint -> MochiLucideIcon("crown", tint = tint) },
                                    ) to { pendingTransfer = member },
                                )
                            }
                            if (canRemove) {
                                add(
                                    MochiItem(
                                        label = "移除成员",
                                        destructive = true,
                                        divider = canToggleAdmin || canTransfer,
                                        icon = { tint -> MochiLucideIcon("user-minus", tint = tint) },
                                    ) to { pendingRemove = member },
                                )
                            }
                        }
                        MochiListRow(
                            title = if (member.isMe) "${member.name}（我）" else member.name,
                            subtitle = when (member.role) {
                                GroupMemberRole.Owner -> "群主 · 可管理群资料与成员"
                                GroupMemberRole.Admin -> "管理员 · 可修改群资料与移除成员"
                                GroupMemberRole.Member -> if (member.isVirtual) "虚拟联系人" else "群成员"
                            },
                            leading = { MochiAvatarFor(member.name, member.avatarPath, 40.dp) },
                            status = {
                                MochiListStatusChip(
                                    text = member.role.label,
                                    containerColor = when (member.role) {
                                        GroupMemberRole.Owner -> MochiTheme.colorScheme.primaryContainer
                                        GroupMemberRole.Admin -> MochiTheme.colorScheme.secondaryContainer
                                        GroupMemberRole.Member -> MochiTheme.colorScheme.surfaceContainerHighest
                                    },
                                    contentColor = when (member.role) {
                                        GroupMemberRole.Owner -> MochiTheme.colorScheme.onPrimaryContainer
                                        GroupMemberRole.Admin -> MochiTheme.colorScheme.onSecondaryContainer
                                        GroupMemberRole.Member -> MochiTheme.colorScheme.onSurfaceVariant
                                    },
                                )
                            },
                            trailing = if (hasMenu) {
                                {
                                    MochiIconDropdown(
                                        expanded = menuFor == member.id,
                                        onExpandedChange = { expanded -> menuFor = if (expanded) member.id else null },
                                        items = menuItems.map { it.first }.toImmutableList(),
                                        onItemClick = { index ->
                                            menuFor = null
                                            menuItems.getOrNull(index)?.second?.invoke()
                                        },
                                    ) {
                                        MochiLucideIcon("ellipsis", contentDescription = "成员操作")
                                    }
                                }
                            } else {
                                null
                            },
                            onClick = if (!member.isMe && member.name != "已注销成员") {
                                {
                                    if (member.isVirtual) nav.push(Routes.virtualProfile(member.id))
                                    else nav.push(Routes.contact(member.id))
                                }
                            } else {
                                null
                            },
                        )
                    }
                }
            }
        }
        if (!isOwner && active) {
            item(key = "members-leave") {
                MochiListSection(footer = "退出后群聊会从消息列表移除，历史记录仍可重新加入后查看。") {
                    MochiListButton(text = "退出群聊", destructive = true, onClick = { confirmLeave = true })
                }
            }
        }
        if (isOwner && active) {
            item(key = "members-owner-hint") {
                MochiListSection(footer = "群主不可直接退群，需先在群设置中转让群主或解散群聊。") {
                    MochiListRow(
                        title = "群主权限",
                        subtitle = "可设/撤管理员、转让群主、移除成员与解散群聊",
                        leading = { MochiLucideIcon("crown") },
                    )
                }
            }
        }
        item(key = "members-spacer") { Spacer(Modifier.height(16.dp)) }
    }

    AddMembersSheet(group = group, state = addSheet)

    val removeTarget = pendingRemove
    MochiDialog(
        visible = removeTarget != null,
        onDismissRequest = { pendingRemove = null },
        title = "移除「${removeTarget?.name.orEmpty()}」？",
        message = "移除后对方将无法继续在群内发言，可再次邀请入群。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) { pendingRemove = null },
            MochiDialogAction("移除", MochiDialogActionRole.Destructive) {
                val target = removeTarget ?: return@MochiDialogAction
                pendingRemove = null
                scope.launchRequest(toast) {
                    graph.groups.removeMember(group.id, target.id)
                    appendGroupSystemMessage(graph, group.id, "${target.name} 被移出群聊")
                    toast.show("已移除「${target.name}」")
                }
            },
        ),
    )

    val transferTarget = pendingTransfer
    MochiDialog(
        visible = transferTarget != null,
        onDismissRequest = { pendingTransfer = null },
        title = "转让群主给「${transferTarget?.name.orEmpty()}」？",
        message = "转让后你将成为管理员，对方成为新群主。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) { pendingTransfer = null },
            MochiDialogAction("转让群主", MochiDialogActionRole.Destructive) {
                val target = transferTarget ?: return@MochiDialogAction
                pendingTransfer = null
                scope.launchRequest(toast) {
                    graph.groups.transferOwner(group.id, target.id)
                    appendGroupSystemMessage(graph, group.id, "${target.name} 成为新群主")
                    toast.show("已转让群主给「${target.name}」")
                }
            },
        ),
    )

    MochiDialog(
        visible = confirmLeave,
        onDismissRequest = { confirmLeave = false },
        title = "退出群聊？",
        message = "退出后将不再收到该群消息，群聊会从你的消息列表中移除。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("退出群聊", MochiDialogActionRole.Destructive) {
                confirmLeave = false
                scope.launchRequest(toast) {
                    val convId = conversation?.id
                    graph.groups.leaveGroup(group.id)
                    if (convId != null) graph.chat.deleteConversation(convId)
                    toast.show("已退出群聊")
                    nav.popToRootImmediately()
                }
            },
        ),
    )
}

// ------------------------------------------------------------------ 邀请成员 sheet（群设置 / 成员页共用）

@Composable
private fun AddMembersSheet(group: Group, state: MochiSheetState) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    var query by rememberSaveable { mutableStateOf("") }
    val selected = remember { mutableStateListOf<String>() }
    var inviting by remember { mutableStateOf(false) }

    MochiSheet(state = state) {
        MochiSheetHeader(
            title = "邀请成员",
            navigationIcon = {
                MochiBarIconButton(onClick = { state.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiSearchBar(
                query = query,
                onQueryChange = { query = it },
                placeholder = "搜索好友或虚拟联系人",
            )
            val existingIds = (group.memberIds + group.ownerId + selected).toSet()
            val keyword = query.trim()
            val candidates = buildList {
                contacts.forEach { add(Triple(it.id, it.name, it.avatarPath)) }
                virtuals.forEach { add(Triple(it.id, it.name, it.avatarPath)) }
            }.filter { it.first !in (group.memberIds + group.ownerId).toSet() }
                .filter { keyword.isEmpty() || it.second.contains(keyword, ignoreCase = true) }
            if (candidates.isEmpty()) {
                MochiEmptyState(
                    title = if (keyword.isEmpty()) "没有可邀请的联系人" else "没有匹配的联系人",
                    message = if (keyword.isEmpty()) "先在「新的朋友」添加好友，再邀请入群。" else "换一个关键词试试。",
                    icon = { MochiLucideIcon("user-round-plus", size = 44.dp) },
                )
            } else {
                MochiListSection(header = "选择成员", footer = "已选 ${selected.size} 人；邀请后对方直接加入群聊。") {
                    candidates.forEach { (id, name, avatar) ->
                        MochiListRow(
                            title = name,
                            subtitle = if (virtuals.any { it.id == id }) "虚拟联系人" else "好友",
                            leading = { MochiAvatarFor(name, avatar, 36.dp) },
                            checked = id in selected,
                            onClick = {
                                if (id in selected) selected.remove(id) else selected.add(id)
                            },
                        )
                    }
                }
            }
            Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                MochiLoadingButton(
                    onClick = {
                        if (inviting || selected.isEmpty()) return@MochiLoadingButton
                        inviting = true
                        scope.launchRequest(toast, onFinish = { inviting = false }) {
                            val ids = selected.toList()
                            val names = ids.mapNotNull { id ->
                                contacts.firstOrNull { it.id == id }?.name ?: virtuals.firstOrNull { it.id == id }?.name
                            }
                            graph.groups.addMembers(group.id, ids)
                            if (names.isNotEmpty()) {
                                appendGroupSystemMessage(graph, group.id, "邀请 ${names.joinToString("、")} 加入了群聊")
                                graph.chat.conversations.value.firstOrNull { it.groupId == group.id }?.let { conv ->
                                    graph.chat.appendSystemMessage(conv.id, "${names.size} 位新成员已加入群聊")
                                }
                            }
                            toast.show("已邀请 ${ids.size} 位成员加入群聊")
                            selected.clear()
                            query = ""
                            state.hide()
                        }
                    },
                    text = if (selected.isEmpty()) "邀请成员" else "邀请 ${selected.size} 位成员",
                    loading = inviting,
                    enabled = selected.isNotEmpty() && !inviting,
                )
            }
        }
    }
}
