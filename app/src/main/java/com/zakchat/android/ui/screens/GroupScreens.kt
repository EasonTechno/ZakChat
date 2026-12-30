package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.GroupAvatarMember
import com.zakchat.android.ui.glue.GroupMemberInfo
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.groupMembersOf
import com.zakchat.android.ui.groups.DEFAULT_MUTE_OPTION_INDEX
import com.zakchat.android.ui.groups.GroupAdminController
import com.zakchat.android.ui.groups.GroupAdminControllers
import com.zakchat.android.ui.groups.GroupAdminDetail
import com.zakchat.android.ui.groups.GroupAdminMember
import com.zakchat.android.ui.groups.GroupAvatarView
import com.zakchat.android.ui.groups.GroupNicknameSheet
import com.zakchat.android.ui.groups.GroupRoleFilter
import com.zakchat.android.ui.groups.MentionAllSheet
import com.zakchat.android.ui.groups.MuteDurationOptions
import com.zakchat.android.ui.groups.MuteDurationSheet
import com.zakchat.android.ui.groups.filterGroupMembers
import com.zakchat.android.ui.groups.formatMuteUntil
import com.zakchat.android.ui.groups.groupErrorMessage
import com.zakchat.android.ui.groups.isGroupAnnouncementUnread
import com.zakchat.android.ui.groups.isMutedAt
import com.zakchat.android.ui.groups.markGroupAnnouncementRead
import com.zakchat.android.ui.groups.memberSubtitle
import com.zakchat.android.ui.groups.sortedActiveMembers
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiIconDropdown
import ui.feice.mochi.basic.MochiItem
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiSearchBar
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiSegmentedDefaults
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSheetState
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.basic.MochiToastState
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

/** 页面停留期间定时刷新当前时间（用于禁言到期/剩余时间显示）。 */
@Composable
private fun rememberNow(intervalMs: Long = 15_000L): Long {
    var now by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(Unit) {
        while (true) {
            delay(intervalMs)
            now = System.currentTimeMillis()
        }
    }
    return now
}

private fun mergedGroupName(local: Group?, detail: GroupAdminDetail?): String =
    detail?.name?.trim()?.takeIf { it.isNotEmpty() }
        ?: local?.name?.trim()?.takeIf { it.isNotEmpty() }
        ?: "群聊"

private fun mergedAnnouncement(local: Group?, detail: GroupAdminDetail?): String =
    detail?.announcement ?: local?.announcement.orEmpty()

private fun mergedDissolved(local: Group?, detail: GroupAdminDetail?): Boolean =
    local?.dissolved == true || detail?.dissolved == true

private fun mergedRole(local: Group?, detail: GroupAdminDetail?): String =
    detail?.myRole?.trim()?.takeIf { it.isNotEmpty() }
        ?: local?.myRole?.trim()?.takeIf { it.isNotEmpty() }
        ?: "member"

private fun fallbackAvatars(
    adminMembers: List<GroupAdminMember>,
    localMembers: List<GroupMemberInfo>,
): List<GroupAvatarMember> {
    val fromAdmin = adminMembers
        .filter { it.leftAtMs == null }
        .map { GroupAvatarMember(it.groupDisplayName, it.avatarUrl) }
    return fromAdmin.ifEmpty { localMembers.map { GroupAvatarMember(it.name, it.avatarPath) } }
}

private fun existingMemberIds(
    adminMembers: List<GroupAdminMember>,
    local: Group?,
    selfId: String,
): Set<String> = buildSet {
    val activeAdmin = adminMembers.filter { it.leftAtMs == null }
    if (activeAdmin.isNotEmpty()) {
        activeAdmin.forEach { add(it.userId) }
    } else {
        local?.memberIds?.forEach { if (it != ME_ID) add(it) }
        local?.ownerId?.takeIf { it != ME_ID }?.let { add(it) }
    }
    if (selfId.isNotBlank()) add(selfId)
}

/** 在本机群会话写入系统消息（服务端系统消息契约落地前的客户端本地兜底）。 */
private suspend fun appendGroupSystemMessage(graph: AppGraph, groupId: String, text: String) {
    val conversation = graph.chat.conversations.value.firstOrNull { it.groupId == groupId } ?: return
    runCatching { graph.chat.appendSystemMessage(conversation.id, text) }
}

private fun runGroupAction(
    scope: CoroutineScope,
    toast: MochiToastState,
    failurePrefix: String,
    onBusy: (Boolean) -> Unit,
    block: suspend () -> Unit,
) {
    onBusy(true)
    scope.launch {
        try {
            block()
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            toast.show("$failurePrefix：${groupErrorMessage(e)}")
        } finally {
            onBusy(false)
        }
    }
}

@Composable
private fun rememberAdminController(graph: AppGraph, groupId: String): GroupAdminController {
    val controller = remember(graph, groupId) { GroupAdminControllers.of(graph, groupId) }
    LaunchedEffect(controller) { controller.load(showLoading = controller.state.detail == null) }
    return controller
}

@Composable
private fun AdminLoadFailureScaffold(
    title: String,
    loading: Boolean,
    error: String?,
    onRetry: () -> Unit,
) {
    MochiLazyCompactTitleScaffold(
        title = title,
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "admin-loading-state") {
            if (loading || error.isNullOrBlank()) {
                MochiListSection {
                    MochiListRow(
                        title = "正在加载…",
                        leading = { MochiLucideIcon("users-round") },
                    )
                }
            } else {
                MochiEmptyState(
                    title = "无法访问群聊",
                    message = error,
                    icon = { MochiLucideIcon("users-round", size = 48.dp) },
                    action = {
                        MochiButton(onClick = onRetry) {
                            Text("重试")
                        }
                    },
                )
            }
        }
    }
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

    val controller = rememberAdminController(graph, groupId)
    val adminState = controller.state
    val nowMs = rememberNow()

    val localGroup = groups.firstOrNull { it.id == groupId }
    val detail = adminState.detail
    if (localGroup == null && detail == null) {
        AdminLoadFailureScaffold(
            title = "群聊设置",
            loading = adminState.loading,
            error = adminState.error,
            onRetry = { scope.launch { controller.load() } },
        )
        return
    }

    val adminMembers = adminState.members
    val localMembers = remember(localGroup, contacts, virtuals, profile) {
        localGroup?.let { groupMembersOf(it, contacts, virtuals, profile.nickname, profile.avatarPath) }.orEmpty()
    }
    val fallbackMembers = remember(adminMembers, localMembers) { fallbackAvatars(adminMembers, localMembers) }

    val currentName = mergedGroupName(localGroup, detail)
    val currentAnnouncement = mergedAnnouncement(localGroup, detail)
    val dissolved = mergedDissolved(localGroup, detail)
    val myRole = mergedRole(localGroup, detail)
    val isOwner = myRole == "owner"
    val isAdmin = isOwner || myRole == "admin"
    val active = !dissolved
    val canEdit = isAdmin && active
    val self = adminMembers.firstOrNull { it.userId == profile.id }
    val selfMutedUntil = self?.mutedUntilMs?.takeIf { it > nowMs }
    val memberCount = detail?.memberCount
        ?: adminMembers.count { it.leftAtMs == null }.takeIf { it > 0 }
        ?: localMembers.size
    val conversation = conversations.firstOrNull { it.groupId == groupId }
        ?: conversations.firstOrNull { it.id == detail?.conversationId }
    val existingIds = remember(adminMembers, localGroup, profile.id) {
        existingMemberIds(adminMembers, localGroup, profile.id)
    }

    var announcementReadTick by remember { mutableIntStateOf(0) }
    val announcementUnread = remember(currentAnnouncement, announcementReadTick, groupId, profile.id) {
        isGroupAnnouncementUnread(graph, profile.id, groupId, currentAnnouncement)
    }
    fun markRead(text: String) {
        markGroupAnnouncementRead(graph, profile.id, groupId, text)
        announcementReadTick += 1
    }

    val nameSheet = rememberMochiSheetState()
    val announcementSheet = rememberMochiSheetState()
    val addSheet = rememberMochiSheetState()
    val transferSheet = rememberMochiSheetState()
    val nicknameSheet = rememberMochiSheetState()
    val mentionAllSheet = rememberMochiSheetState()

    var nameDraft by rememberSaveable(groupId, currentName) { mutableStateOf(currentName) }
    var announcementDraft by rememberSaveable(groupId, currentAnnouncement) { mutableStateOf(currentAnnouncement) }
    var mentionAllDraft by rememberSaveable(groupId) { mutableStateOf("") }
    var nicknameTargetName by remember { mutableStateOf("") }
    var nicknameInitial by remember { mutableStateOf("") }
    var nicknameDraft by remember { mutableStateOf("") }

    var savingName by remember { mutableStateOf(false) }
    var savingAnnouncement by remember { mutableStateOf(false) }
    var uploadingAvatar by remember { mutableStateOf(false) }
    var savingNickname by remember { mutableStateOf(false) }
    var sendingMentionAll by remember { mutableStateOf(false) }
    var actionInFlight by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    var confirmingDissolve by remember { mutableStateOf(false) }
    var confirmDissolve by remember { mutableStateOf(false) }
    var confirmLeave by remember { mutableStateOf(false) }
    var pendingTransfer by remember { mutableStateOf<GroupAdminMember?>(null) }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null && canEdit && !uploadingAvatar) {
            uploadingAvatar = true
            scope.launch {
                try {
                    val imported = graph.media.importImage(uri, 512)
                        ?: throw ApiException("file_missing", "图片读取失败")
                    val attachmentId = graph.uploader.uploadAvatar(imported.path)
                    controller.updateGroupAvatar(attachmentId)
                    toast.show("群头像已更新")
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    toast.show("群头像更新失败：${groupErrorMessage(e)}")
                } finally {
                    uploadingAvatar = false
                }
            }
        }
    }

    val announcementPreview = currentAnnouncement
        .lineSequence()
        .firstOrNull { it.isNotBlank() }
        ?.trim()
        ?.take(22)
        ?.takeIf { it.isNotEmpty() }
        ?: "未设置"

    MochiLazyCompactTitleScaffold(
        title = "群聊设置",
        subtitle = currentName,
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarIconButton(onClick = {
                if (!adminState.loading) scope.launch { controller.load(showLoading = false) }
            }) {
                MochiLucideIcon("refresh-cw", contentDescription = "刷新")
            }
        },
    ) {
        item(key = "group-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                GroupAvatarView(
                    name = currentName,
                    avatarUrl = detail?.avatarUrl,
                    fallbackMembers = fallbackMembers,
                    size = 72.dp,
                )
                Text(
                    text = currentName,
                    style = MochiTheme.textStyles.headlineSmall.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    MochiListStatusChip(text = "$memberCount 人")
                    MochiListStatusChip(
                        text = when {
                            dissolved -> "已解散"
                            isOwner -> "我是群主"
                            isAdmin -> "我是管理员"
                            else -> "群成员"
                        },
                        containerColor = if (dissolved) {
                            MochiTheme.colorScheme.errorContainer
                        } else {
                            MochiTheme.colorScheme.secondaryContainer
                        },
                        contentColor = if (dissolved) {
                            MochiTheme.colorScheme.onErrorContainer
                        } else {
                            MochiTheme.colorScheme.onSecondaryContainer
                        },
                    )
                    if (selfMutedUntil != null) {
                        MochiListStatusChip(
                            text = "已禁言",
                            containerColor = MochiTheme.colorScheme.errorContainer,
                            contentColor = MochiTheme.colorScheme.onErrorContainer,
                        )
                    }
                }
            }
        }

        if (selfMutedUntil != null) {
            item(key = "group-self-muted") {
                MochiListSection {
                    MochiListRow(
                        title = "你已被禁言",
                        subtitle = "解除时间：${formatMuteUntil(selfMutedUntil, nowMs)}",
                        leading = { MochiLucideIcon("clock", tint = MochiTheme.colorScheme.error) },
                    )
                }
            }
        }

        val adminError = adminState.error
        if (adminError != null) {
            item(key = "group-admin-error") {
                MochiListSection {
                    MochiListRow(
                        title = "群资料加载失败",
                        subtitle = adminError,
                        leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
                    )
                    MochiListButton(
                        text = "重试",
                        onClick = { scope.launch { controller.load() } },
                    )
                }
            }
        }

        item(key = "group-info") {
            MochiListSection(header = "群资料") {
                MochiListRow(
                    title = "群头像",
                    value = when {
                        uploadingAvatar -> "上传中…"
                        detail?.avatarUrl != null -> "已设置"
                        else -> "未设置"
                    },
                    leading = {
                        GroupAvatarView(
                            name = currentName,
                            avatarUrl = detail?.avatarUrl,
                            fallbackMembers = fallbackMembers,
                            size = 36.dp,
                        )
                    },
                    chevron = canEdit,
                    onClick = if (canEdit && !uploadingAvatar) {
                        {
                            avatarPicker.launch(
                                PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                            )
                        }
                    } else {
                        null
                    },
                )
                MochiListRow(
                    title = "群名称",
                    value = currentName,
                    leading = { MochiLucideIcon("users-round") },
                    chevron = canEdit,
                    onClick = if (canEdit) {
                        {
                            nameDraft = currentName
                            nameSheet.show()
                        }
                    } else {
                        null
                    },
                )
                MochiListRow(
                    title = "群公告",
                    value = announcementPreview,
                    leading = { MochiLucideIcon("megaphone") },
                    status = if (announcementUnread) {
                        {
                            MochiListStatusChip(
                                text = "未读",
                                containerColor = MochiTheme.colorScheme.errorContainer,
                                contentColor = MochiTheme.colorScheme.onErrorContainer,
                            )
                        }
                    } else {
                        null
                    },
                    chevron = true,
                    onClick = {
                        announcementDraft = currentAnnouncement
                        markRead(currentAnnouncement)
                        announcementSheet.show()
                    },
                )
                if (active && isAdmin) {
                    MochiListRow(
                        title = "@全体成员",
                        leading = { MochiLucideIcon("at-sign") },
                        chevron = true,
                        onClick = {
                            mentionAllDraft = ""
                            mentionAllSheet.show()
                        },
                    )
                }
                MochiListRow(
                    title = "我的群昵称",
                    value = self?.groupNickname?.trim()?.takeIf { it.isNotEmpty() } ?: "未设置",
                    leading = { MochiLucideIcon("user-round") },
                    chevron = active,
                    onClick = if (active) {
                        {
                            nicknameTargetName = profile.nickname.ifBlank { "我" }
                            nicknameInitial = self?.groupNickname.orEmpty()
                            nicknameDraft = self?.groupNickname.orEmpty()
                            nicknameSheet.show()
                        }
                    } else {
                        null
                    },
                )
                MochiListRow(
                    title = "群成员",
                    value = "$memberCount 人",
                    leading = {
                        GroupAvatarView(
                            name = currentName,
                            avatarUrl = detail?.avatarUrl,
                            fallbackMembers = fallbackMembers,
                            size = 36.dp,
                        )
                    },
                    chevron = true,
                    onClick = { nav.push(Routes.groupMembers(groupId)) },
                )
            }
        }

        item(key = "group-chat-switches") {
            MochiListSection(header = "群聊设置") {
                MochiListRow(
                    title = "置顶会话",
                    leading = { MochiLucideIcon("pin") },
                    trailing = {
                        MochiSwitch(
                            checked = conversation?.pinned == true,
                            onCheckedChange = { checked ->
                                scope.launch {
                                    try {
                                        val target = conversation ?: graph.chat.ensureConversation(
                                            kind = ConversationKind.Group,
                                            groupId = groupId,
                                            title = currentName,
                                        )
                                        graph.chat.setPinned(target.id, checked)
                                        toast.show(if (checked) "已置顶群聊" else "已取消置顶")
                                    } catch (e: CancellationException) {
                                        throw e
                                    } catch (e: Throwable) {
                                        toast.show("操作失败：${groupErrorMessage(e)}")
                                    }
                                }
                            },
                        )
                    },
                )
                MochiListRow(
                    title = "消息免打扰",
                    leading = { MochiLucideIcon("bell-off") },
                    trailing = {
                        MochiSwitch(
                            checked = conversation?.muted == true,
                            onCheckedChange = { checked ->
                                scope.launch {
                                    try {
                                        val target = conversation ?: graph.chat.ensureConversation(
                                            kind = ConversationKind.Group,
                                            groupId = groupId,
                                            title = currentName,
                                        )
                                        graph.chat.setMuted(target.id, checked)
                                        toast.show(if (checked) "已开启免打扰" else "已关闭免打扰")
                                    } catch (e: CancellationException) {
                                        throw e
                                    } catch (e: Throwable) {
                                        toast.show("操作失败：${groupErrorMessage(e)}")
                                    }
                                }
                            },
                        )
                    },
                )
            }
        }

        item(key = "group-member-actions") {
            MochiListSection(header = "成员与权限") {
                if (active) {
                    MochiListButton(text = "邀请成员", onClick = { addSheet.show() })
                    MochiListButton(text = "管理成员（$memberCount 人）", onClick = { nav.push(Routes.groupMembers(groupId)) })
                } else {
                    MochiListRow(
                        title = "群聊已解散",
                        subtitle = "仅可查看历史记录",
                        leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
                    )
                }
                if (isOwner && active) {
                    MochiListButton(text = "转让群主", onClick = { transferSheet.show() })
                    MochiListButton(text = "解散群聊", destructive = true, onClick = { confirmDissolve = true })
                    MochiListRow(
                        title = "退出群聊",
                        subtitle = "群主需先转让群主或解散群聊",
                        leading = { MochiLucideIcon("log-out") },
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
                MochiBarIconButton(onClick = { if (!savingName) nameSheet.hide() }) {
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
                        scope.launch {
                            try {
                                val updated = controller.setName(clean)
                                val title = updated.name.ifBlank { clean }
                                conversations.firstOrNull { it.groupId == groupId }?.let { conv ->
                                    graph.chat.updateConversationMeta(conv.id, title = title)
                                }
                                controller.appendSystemMessage("群名已改为「$title」")
                                toast.show("群名称已更新")
                                nameSheet.hide()
                            } catch (e: CancellationException) {
                                throw e
                            } catch (e: Throwable) {
                                toast.show("保存失败：${groupErrorMessage(e)}")
                            } finally {
                                savingName = false
                            }
                        }
                    },
                    text = "保存",
                    loading = savingName,
                    enabled = nameDraft.trim().isNotEmpty() && nameDraft.trim() != currentName && !savingName,
                )
            }
        }
    }

    // ---- 群公告（群主/管理员可编辑，其他成员只读）
    MochiSheet(state = announcementSheet) {
        MochiSheetHeader(
            title = if (canEdit) "编辑群公告" else "群公告",
            navigationIcon = {
                MochiBarIconButton(onClick = { if (!savingAnnouncement) announcementSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            if (canEdit) {
                MochiListSection(footer = "公告最多 500 字。") {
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
                Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                    MochiLoadingButton(
                        onClick = {
                            if (savingAnnouncement) return@MochiLoadingButton
                            savingAnnouncement = true
                            scope.launch {
                                try {
                                    val updated = controller.setAnnouncement(announcementDraft)
                                    val text = updated.announcement
                                    if (text.isNotBlank()) {
                                        controller.appendSystemMessage(
                                            "群公告已更新：${text.replace('\n', ' ').take(80)}",
                                        )
                                    } else {
                                        controller.appendSystemMessage("群公告已清空")
                                    }
                                    markRead(text)
                                    toast.show("群公告已更新")
                                    announcementSheet.hide()
                                } catch (e: CancellationException) {
                                    throw e
                                } catch (e: Throwable) {
                                    toast.show("保存失败：${groupErrorMessage(e)}")
                                } finally {
                                    savingAnnouncement = false
                                }
                            }
                        },
                        text = "保存群公告",
                        loading = savingAnnouncement,
                        enabled = announcementDraft.trim() != currentAnnouncement.trim() && !savingAnnouncement,
                    )
                }
            } else {
                MochiListSection {
                    if (currentAnnouncement.isBlank()) {
                        MochiEmptyState(
                            title = "暂无群公告",
                            message = "群主或管理员还没有发布群公告。",
                            icon = { MochiLucideIcon("megaphone", size = 40.dp) },
                        )
                    } else {
                        Column(Modifier.fillMaxWidth().padding(16.dp)) {
                            Text(
                                text = currentAnnouncement,
                                style = MochiTheme.textStyles.body,
                                color = MochiTheme.colorScheme.onSurface,
                            )
                        }
                    }
                }
            }
        }
    }

    // ---- @全体成员（群主/管理员可见）
    MentionAllSheet(
        state = mentionAllSheet,
        value = mentionAllDraft,
        onValueChange = { mentionAllDraft = it },
        sending = sendingMentionAll,
        onSend = {
            if (!sendingMentionAll && mentionAllDraft.trim().isNotEmpty()) {
                sendingMentionAll = true
                scope.launch {
                    try {
                        controller.sendMentionAll(mentionAllDraft)
                        mentionAllDraft = ""
                        mentionAllSheet.hide()
                        toast.show("已提醒全体成员")
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Throwable) {
                        toast.show("发送失败：${groupErrorMessage(e)}")
                    } finally {
                        sendingMentionAll = false
                    }
                }
            }
        },
    )

    // ---- 我的群昵称
    GroupNicknameSheet(
        state = nicknameSheet,
        targetName = nicknameTargetName,
        value = nicknameDraft,
        onValueChange = { nicknameDraft = it },
        initialValue = nicknameInitial,
        saving = savingNickname,
        onSave = {
            if (!savingNickname) {
                savingNickname = true
                scope.launch {
                    try {
                        controller.updateMemberNickname(profile.id, nicknameDraft.trim())
                        toast.show("群昵称已更新")
                        nicknameSheet.hide()
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Throwable) {
                        toast.show("保存失败：${groupErrorMessage(e)}")
                    } finally {
                        savingNickname = false
                    }
                }
            }
        },
    )

    // ---- 邀请成员（任何活跃成员可拉人）
    AddMembersSheet(
        groupId = groupId,
        existingIds = existingIds,
        state = addSheet,
        onChanged = { scope.launch { controller.reloadQuietly() } },
    )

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
            val candidates = remember(adminMembers, profile.id) {
                sortedActiveMembers(adminMembers).filter { it.userId != profile.id && it.role != "owner" }
            }
            if (candidates.isEmpty()) {
                MochiEmptyState(
                    title = if (adminState.loading) "正在加载…" else "暂无可转让成员",
                    message = if (adminState.loading) "请稍候。" else "请先邀请其他成员入群。",
                    icon = { MochiLucideIcon("user-round-plus", size = 40.dp) },
                )
            } else {
                MochiListSection(header = "选择新群主", footer = "转让后你将成为管理员。") {
                    candidates.forEach { member ->
                        MochiListRow(
                            title = member.groupDisplayName,
                            subtitle = memberSubtitle(member, nowMs),
                            leading = { MochiAvatarFor(member.groupDisplayName, member.avatarUrl, 36.dp) },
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
        onDismissRequest = { if (!confirmingDissolve) confirmDissolve = false },
        title = "解散群聊？",
        message = "解散后所有成员将无法继续发言，历史记录仅保留为只读。此操作不可恢复。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) {
                if (!confirmingDissolve) confirmDissolve = false
            },
            MochiDialogAction("解散群聊", MochiDialogActionRole.Destructive) {
                if (!confirmingDissolve) {
                    confirmDissolve = false
                    confirmingDissolve = true
                    scope.launch {
                        try {
                            controller.dissolveGroup()
                            controller.appendSystemMessage("群聊已解散")
                            toast.show("群聊已解散")
                            nav.popToRootImmediately()
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Throwable) {
                            toast.show("解散失败：${groupErrorMessage(e)}")
                        } finally {
                            confirmingDissolve = false
                        }
                    }
                }
            },
        ),
    )

    MochiDialog(
        visible = confirmLeave,
        onDismissRequest = { if (!leaving) confirmLeave = false },
        title = "退出群聊？",
        message = "退出后将不再收到该群消息，群聊会从你的消息列表中移除。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) {
                if (!leaving) confirmLeave = false
            },
            MochiDialogAction("退出群聊", MochiDialogActionRole.Destructive) {
                if (!leaving) {
                    confirmLeave = false
                    leaving = true
                    scope.launch {
                        try {
                            val convId = conversations.firstOrNull { it.groupId == groupId }?.id
                                ?: detail?.conversationId
                            controller.leaveGroup()
                            if (!convId.isNullOrBlank()) graph.chat.deleteConversation(convId)
                            toast.show("已退出群聊")
                            nav.popToRootImmediately()
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Throwable) {
                            toast.show("退出失败：${groupErrorMessage(e)}")
                        } finally {
                            leaving = false
                        }
                    }
                }
            },
        ),
    )

    val transferTarget = pendingTransfer
    MochiDialog(
        visible = transferTarget != null,
        onDismissRequest = { if (!actionInFlight) pendingTransfer = null },
        title = "转让群主给「${transferTarget?.groupDisplayName.orEmpty()}」？",
        message = "转让后你将成为管理员，对方成为群主并拥有修改群资料、设管理员与解散群的权限。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) {
                if (!actionInFlight) pendingTransfer = null
            },
            MochiDialogAction("转让群主", MochiDialogActionRole.Destructive) {
                val target = transferTarget
                if (target != null && !actionInFlight) {
                    pendingTransfer = null
                    runGroupAction(scope, toast, "转让失败", { actionInFlight = it }) {
                        controller.transferOwner(target.userId)
                        controller.appendSystemMessage("${target.groupDisplayName} 成为新群主")
                        toast.show("已转让群主给「${target.groupDisplayName}」")
                    }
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
    val profile by graph.auth.profile.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()

    val controller = rememberAdminController(graph, groupId)
    val adminState = controller.state
    val nowMs = rememberNow()

    val localGroup = groups.firstOrNull { it.id == groupId }
    val detail = adminState.detail
    if (localGroup == null && detail == null) {
        AdminLoadFailureScaffold(
            title = "群成员",
            loading = adminState.loading,
            error = adminState.error,
            onRetry = { scope.launch { controller.load() } },
        )
        return
    }

    val adminMembers = adminState.members
    val currentName = mergedGroupName(localGroup, detail)
    val dissolved = mergedDissolved(localGroup, detail)
    val myRole = mergedRole(localGroup, detail)
    val isOwner = myRole == "owner"
    val isAdmin = isOwner || myRole == "admin"
    val active = !dissolved
    val self = adminMembers.firstOrNull { it.userId == profile.id }
    val selfMutedUntil = self?.mutedUntilMs?.takeIf { it > nowMs }
    val memberCount = detail?.memberCount
        ?: adminMembers.count { it.leftAtMs == null }.takeIf { it > 0 }
        ?: 0
    val adminCount = adminMembers.count { it.leftAtMs == null && it.role == "admin" }
    val ownerName = adminMembers.firstOrNull { it.leftAtMs == null && it.role == "owner" }?.groupDisplayName
    val existingIds = remember(adminMembers, localGroup, profile.id) {
        existingMemberIds(adminMembers, localGroup, profile.id)
    }

    var query by rememberSaveable(groupId) { mutableStateOf("") }
    var roleFilterIndex by rememberSaveable(groupId) { mutableIntStateOf(0) }
    val roleFilter = GroupRoleFilter.entries.getOrElse(roleFilterIndex) { GroupRoleFilter.All }
    val filtered = remember(adminMembers, query, roleFilter) {
        filterGroupMembers(adminMembers, query, roleFilter)
    }

    val addSheet = rememberMochiSheetState()
    val muteSheet = rememberMochiSheetState()
    val nicknameSheet = rememberMochiSheetState()

    var menuFor by remember { mutableStateOf<String?>(null) }
    var muteTarget by remember { mutableStateOf<GroupAdminMember?>(null) }
    var muteOptionIndex by remember { mutableIntStateOf(DEFAULT_MUTE_OPTION_INDEX) }
    var muting by remember { mutableStateOf(false) }
    var nicknameTargetId by remember { mutableStateOf("") }
    var nicknameTargetName by remember { mutableStateOf("") }
    var nicknameInitial by remember { mutableStateOf("") }
    var nicknameDraft by remember { mutableStateOf("") }
    var nicknameSaving by remember { mutableStateOf(false) }
    var pendingRemove by remember { mutableStateOf<GroupAdminMember?>(null) }
    var pendingTransfer by remember { mutableStateOf<GroupAdminMember?>(null) }
    var confirmLeave by remember { mutableStateOf(false) }
    var leaving by remember { mutableStateOf(false) }
    var actionInFlight by remember { mutableStateOf(false) }

    fun openNicknameSheet(member: GroupAdminMember, isSelf: Boolean) {
        nicknameTargetId = member.userId
        nicknameTargetName = if (isSelf) profile.nickname.ifBlank { member.displayName.ifBlank { "我" } } else member.groupDisplayName
        nicknameInitial = member.groupNickname.orEmpty()
        nicknameDraft = member.groupNickname.orEmpty()
        nicknameSheet.show()
    }

    MochiLazyCompactTitleScaffold(
        title = "群成员",
        subtitle = currentName,
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarIconButton(onClick = {
                if (!adminState.loading) scope.launch { controller.load(showLoading = false) }
            }) {
                MochiLucideIcon("refresh-cw", contentDescription = "刷新")
            }
        },
    ) {
        item(key = "members-search") {
            MochiSearchBar(
                query = query,
                onQueryChange = { query = it },
                placeholder = "搜索群成员",
            )
        }
        item(key = "members-filter") {
            MochiSegmentedControl(
                selectedIndex = roleFilterIndex.coerceIn(0, GroupRoleFilter.entries.lastIndex),
                onSelect = { roleFilterIndex = it },
                items = remember { GroupRoleFilter.entries.map { it.label }.toImmutableList() },
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                behavior = MochiSegmentedDefaults.behavior(height = 32.dp, segmentPadding = 10.dp),
            )
        }
        if (selfMutedUntil != null) {
            item(key = "members-self-muted") {
                MochiListSection {
                    MochiListRow(
                        title = "你已被禁言",
                        subtitle = "解除时间：${formatMuteUntil(selfMutedUntil, nowMs)}",
                        leading = { MochiLucideIcon("clock", tint = MochiTheme.colorScheme.error) },
                    )
                }
            }
        }
        if (dissolved) {
            item(key = "members-dissolved") {
                MochiListSection {
                    MochiListRow(
                        title = "群聊已解散",
                        subtitle = "成员列表仅供查看",
                        leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
                    )
                }
            }
        }
        if (active) {
            item(key = "members-invite") {
                MochiListSection(header = "邀请") {
                    MochiListButton(text = "邀请成员", onClick = { addSheet.show() })
                }
            }
        }
        val adminError = adminState.error
        if (adminError != null && adminMembers.isNotEmpty()) {
            item(key = "members-refresh-error") {
                MochiListSection {
                    MochiListRow(
                        title = "刷新失败",
                        subtitle = adminError,
                        leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
                    )
                    MochiListButton(text = "重试", onClick = { scope.launch { controller.load() } })
                }
            }
        }
        when {
            adminState.loading && adminMembers.isEmpty() && adminError == null -> {
                item(key = "members-loading") {
                    MochiListSection {
                        MochiListRow(title = "正在加载…", leading = { MochiLucideIcon("users-round") })
                    }
                }
            }
            adminMembers.isEmpty() && adminError != null -> {
                item(key = "members-error") {
                    MochiEmptyState(
                        title = "群成员加载失败",
                        message = adminError,
                        icon = { MochiLucideIcon("circle-alert", size = 44.dp) },
                        action = {
                            MochiButton(onClick = { scope.launch { controller.load() } }) {
                                Text("重试")
                            }
                        },
                    )
                }
            }
            adminMembers.isEmpty() -> {
                item(key = "members-empty") {
                    MochiEmptyState(
                        title = "暂无成员",
                        message = "邀请联系人加入群聊。",
                        icon = { MochiLucideIcon("users-round", size = 44.dp) },
                    )
                }
            }
            filtered.isEmpty() -> {
                item(key = "members-no-match") {
                    MochiEmptyState(
                        title = "没有匹配的成员",
                        message = "换个关键词或筛选条件试试。",
                        icon = { MochiLucideIcon("search", size = 44.dp) },
                    )
                }
            }
            else -> {
                item(key = "members-list") {
                    MochiListSection(
                        header = "成员列表",
                        footer = buildString {
                            append("共 $memberCount 人")
                            if (!ownerName.isNullOrBlank()) append(" · 群主：$ownerName")
                            if (adminCount > 0) append(" · 管理员 $adminCount 位")
                        },
                    ) {
                        filtered.forEach { member ->
                            val isMe = member.userId == profile.id
                            val menuItems = buildList<Pair<MochiItem, () -> Unit>> {
                                val canEditNickname = active && !isMe && (isOwner || (isAdmin && member.role != "owner"))
                                val canToggleAdmin = active && isOwner && !isMe && member.role != "owner"
                                val canMute = active && !isMe && (isOwner || (isAdmin && member.role == "member"))
                                val canTransfer = active && isOwner && !isMe && member.role != "owner"
                                val canRemove = active && !isMe && member.role != "owner" &&
                                    (isOwner || (isAdmin && member.role == "member"))
                                if (canEditNickname) {
                                    add(
                                        MochiItem(
                                            label = "修改群昵称",
                                            icon = { tint -> MochiLucideIcon("user-round", tint = tint) },
                                        ) to { openNicknameSheet(member, isSelf = false) },
                                    )
                                }
                                if (canToggleAdmin) {
                                    val makingAdmin = member.role != "admin"
                                    add(
                                        MochiItem(
                                            label = if (makingAdmin) "设为管理员" else "取消管理员",
                                            icon = { tint -> MochiLucideIcon("shield", tint = tint) },
                                        ) to {
                                            if (!actionInFlight) {
                                                runGroupAction(
                                                    scope,
                                                    toast,
                                                    if (makingAdmin) "设置管理员失败" else "取消管理员失败",
                                                    { actionInFlight = it },
                                                ) {
                                                    val updated = controller.setAdmin(member.userId, makingAdmin)
                                                    controller.appendSystemMessage(
                                                        if (makingAdmin) {
                                                            "${updated.groupDisplayName} 被设为管理员"
                                                        } else {
                                                            "${updated.groupDisplayName} 不再担任管理员"
                                                        },
                                                    )
                                                    toast.show(
                                                        if (makingAdmin) {
                                                            "已设为管理员：${updated.groupDisplayName}"
                                                        } else {
                                                            "已取消管理员：${updated.groupDisplayName}"
                                                        },
                                                    )
                                                }
                                            }
                                        },
                                    )
                                }
                                if (canMute) {
                                    val muted = member.isMutedAt(nowMs)
                                    if (muted) {
                                        add(
                                            MochiItem(
                                                label = "解除禁言",
                                                icon = { tint -> MochiLucideIcon("volume-2", tint = tint) },
                                            ) to {
                                                if (!actionInFlight) {
                                                    runGroupAction(
                                                        scope,
                                                        toast,
                                                        "解除禁言失败",
                                                        { actionInFlight = it },
                                                    ) {
                                                        val updated = controller.setMemberMuted(member.userId, null)
                                                        controller.appendSystemMessage(
                                                            "${updated.groupDisplayName} 的禁言已解除",
                                                        )
                                                        toast.show("已解除「${updated.groupDisplayName}」的禁言")
                                                    }
                                                }
                                            },
                                        )
                                    } else {
                                        add(
                                            MochiItem(
                                                label = "禁言",
                                                icon = { tint -> MochiLucideIcon("clock", tint = tint) },
                                            ) to {
                                                muteTarget = member
                                                muteOptionIndex = DEFAULT_MUTE_OPTION_INDEX
                                                muteSheet.show()
                                            },
                                        )
                                    }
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
                                            label = "移出群聊",
                                            destructive = true,
                                            divider = canEditNickname || canToggleAdmin || canMute || canTransfer,
                                            icon = { tint -> MochiLucideIcon("user-minus", tint = tint) },
                                        ) to { pendingRemove = member },
                                    )
                                }
                            }
                            val muted = member.isMutedAt(nowMs)
                            MochiListRow(
                                title = if (isMe) "${member.groupDisplayName}（我）" else member.groupDisplayName,
                                subtitle = memberSubtitle(member, nowMs),
                                leading = { MochiAvatarFor(member.groupDisplayName, member.avatarUrl, 40.dp) },
                                status = {
                                    Row(
                                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        MochiListStatusChip(
                                            text = member.roleLabel,
                                            containerColor = when (member.role) {
                                                "owner" -> MochiTheme.colorScheme.primaryContainer
                                                "admin" -> MochiTheme.colorScheme.secondaryContainer
                                                else -> MochiTheme.colorScheme.surfaceContainerHighest
                                            },
                                            contentColor = when (member.role) {
                                                "owner" -> MochiTheme.colorScheme.onPrimaryContainer
                                                "admin" -> MochiTheme.colorScheme.onSecondaryContainer
                                                else -> MochiTheme.colorScheme.onSurfaceVariant
                                            },
                                        )
                                        if (muted) {
                                            MochiListStatusChip(
                                                text = "已禁言",
                                                containerColor = MochiTheme.colorScheme.errorContainer,
                                                contentColor = MochiTheme.colorScheme.onErrorContainer,
                                            )
                                        }
                                    }
                                },
                                trailing = if (menuItems.isNotEmpty()) {
                                    {
                                        MochiIconDropdown(
                                            expanded = menuFor == member.userId,
                                            onExpandedChange = { expanded ->
                                                menuFor = if (expanded) member.userId else null
                                            },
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
                                onClick = if (isMe) {
                                    if (active) {
                                        { openNicknameSheet(member, isSelf = true) }
                                    } else {
                                        null
                                    }
                                } else if (member.displayName.isNotBlank()) {
                                    {
                                        if (member.isVirtual) {
                                            nav.push(Routes.virtualProfile(member.userId))
                                        } else {
                                            nav.push(Routes.contact(member.userId))
                                        }
                                    }
                                } else {
                                    null
                                },
                            )
                        }
                    }
                }
            }
        }
        if (!isOwner && active) {
            item(key = "members-leave") {
                MochiListSection {
                    MochiListButton(text = "退出群聊", destructive = true, onClick = { confirmLeave = true })
                }
            }
        }
        if (isOwner && active) {
            item(key = "members-owner-hint") {
                MochiListSection {
                    MochiListRow(
                        title = "退出群聊",
                        subtitle = "群主需先转让群主或解散群聊",
                        leading = { MochiLucideIcon("log-out") },
                    )
                }
            }
        }
        item(key = "members-spacer") { Spacer(Modifier.height(16.dp)) }
    }

    AddMembersSheet(
        groupId = groupId,
        existingIds = existingIds,
        state = addSheet,
        onChanged = { scope.launch { controller.reloadQuietly() } },
    )

    // ---- 禁言时长选择
    MuteDurationSheet(
        state = muteSheet,
        targetName = muteTarget?.groupDisplayName.orEmpty(),
        selectedIndex = muteOptionIndex,
        onSelectedIndexChange = { muteOptionIndex = it },
        submitting = muting,
        onConfirm = {
            val target = muteTarget
            if (target != null && !muting) {
                muting = true
                scope.launch {
                    try {
                        val option = MuteDurationOptions.getOrElse(muteOptionIndex) {
                            MuteDurationOptions[DEFAULT_MUTE_OPTION_INDEX]
                        }
                        val until = System.currentTimeMillis() + option.millis
                        val updated = controller.setMemberMuted(target.userId, until)
                        controller.appendSystemMessage("${updated.groupDisplayName} 已被禁言（${option.label}）")
                        toast.show("已禁言「${updated.groupDisplayName}」")
                        muteSheet.hide()
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Throwable) {
                        toast.show("禁言失败：${groupErrorMessage(e)}")
                    } finally {
                        muting = false
                    }
                }
            }
        },
    )

    // ---- 群昵称编辑
    GroupNicknameSheet(
        state = nicknameSheet,
        targetName = nicknameTargetName,
        value = nicknameDraft,
        onValueChange = { nicknameDraft = it },
        initialValue = nicknameInitial,
        saving = nicknameSaving,
        onSave = {
            if (!nicknameSaving) {
                nicknameSaving = true
                scope.launch {
                    try {
                        controller.updateMemberNickname(nicknameTargetId, nicknameDraft.trim())
                        toast.show("群昵称已更新")
                        nicknameSheet.hide()
                    } catch (e: CancellationException) {
                        throw e
                    } catch (e: Throwable) {
                        toast.show("保存失败：${groupErrorMessage(e)}")
                    } finally {
                        nicknameSaving = false
                    }
                }
            }
        },
    )

    // ---- 移除成员确认
    val removeTarget = pendingRemove
    MochiDialog(
        visible = removeTarget != null,
        onDismissRequest = { if (!actionInFlight) pendingRemove = null },
        title = "移除「${removeTarget?.groupDisplayName.orEmpty()}」？",
        message = "移除后对方将无法继续在群内发言，可再次邀请入群。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) {
                if (!actionInFlight) pendingRemove = null
            },
            MochiDialogAction("移出群聊", MochiDialogActionRole.Destructive) {
                val target = removeTarget
                if (target != null && !actionInFlight) {
                    pendingRemove = null
                    runGroupAction(scope, toast, "移除成员失败", { actionInFlight = it }) {
                        controller.removeMember(target.userId)
                        controller.appendSystemMessage("${target.groupDisplayName} 被移出群聊")
                        toast.show("已移除「${target.groupDisplayName}」")
                    }
                }
            },
        ),
    )

    // ---- 转让群主确认
    val transferTarget = pendingTransfer
    MochiDialog(
        visible = transferTarget != null,
        onDismissRequest = { if (!actionInFlight) pendingTransfer = null },
        title = "转让群主给「${transferTarget?.groupDisplayName.orEmpty()}」？",
        message = "转让后你将成为管理员，对方成为新群主。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) {
                if (!actionInFlight) pendingTransfer = null
            },
            MochiDialogAction("转让群主", MochiDialogActionRole.Destructive) {
                val target = transferTarget
                if (target != null && !actionInFlight) {
                    pendingTransfer = null
                    runGroupAction(scope, toast, "转让失败", { actionInFlight = it }) {
                        controller.transferOwner(target.userId)
                        controller.appendSystemMessage("${target.groupDisplayName} 成为新群主")
                        toast.show("已转让群主给「${target.groupDisplayName}」")
                    }
                }
            },
        ),
    )

    // ---- 退出群聊确认
    MochiDialog(
        visible = confirmLeave,
        onDismissRequest = { if (!leaving) confirmLeave = false },
        title = "退出群聊？",
        message = "退出后将不再收到该群消息，群聊会从你的消息列表中移除。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel) {
                if (!leaving) confirmLeave = false
            },
            MochiDialogAction("退出群聊", MochiDialogActionRole.Destructive) {
                if (!leaving) {
                    confirmLeave = false
                    leaving = true
                    scope.launch {
                        try {
                            val convId = conversations.firstOrNull { it.groupId == groupId }?.id
                                ?: detail?.conversationId
                            controller.leaveGroup()
                            if (!convId.isNullOrBlank()) graph.chat.deleteConversation(convId)
                            toast.show("已退出群聊")
                            nav.popToRootImmediately()
                        } catch (e: CancellationException) {
                            throw e
                        } catch (e: Throwable) {
                            toast.show("退出失败：${groupErrorMessage(e)}")
                        } finally {
                            leaving = false
                        }
                    }
                }
            },
        ),
    )
}

// ------------------------------------------------------------------ 邀请成员 sheet（群设置 / 成员页共用）

@Composable
private fun AddMembersSheet(
    groupId: String,
    existingIds: Set<String>,
    state: MochiSheetState,
    onChanged: () -> Unit,
) {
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
                MochiBarIconButton(onClick = { if (!inviting) state.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiSearchBar(
                query = query,
                onQueryChange = { query = it },
                placeholder = "搜索联系人",
            )
            val keyword = query.trim()
            val candidates = remember(contacts, virtuals, existingIds, keyword) {
                buildList {
                    contacts.forEach { add(Triple(it.id, it.name, it.avatarPath)) }
                    virtuals.forEach { add(Triple(it.id, it.name, it.avatarPath)) }
                }
                    .filter { it.first !in existingIds }
                    .distinctBy { it.first }
                    .filter { keyword.isEmpty() || it.second.contains(keyword, ignoreCase = true) }
            }
            if (candidates.isEmpty()) {
                MochiEmptyState(
                    title = if (keyword.isEmpty()) "没有可邀请的联系人" else "没有匹配的联系人",
                    message = if (keyword.isEmpty()) "先在「新的朋友」添加好友，再邀请入群。" else "换一个关键词试试。",
                    icon = { MochiLucideIcon("user-round-plus", size = 44.dp) },
                )
            } else {
                MochiListSection(
                    header = "选择成员",
                    footer = if (selected.isEmpty()) null else "已选 ${selected.size} 人",
                ) {
                    candidates.forEach { (id, name, avatar) ->
                        MochiListRow(
                            title = name,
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
                        scope.launch {
                            try {
                                val ids = selected.toList()
                                val names = ids.mapNotNull { id ->
                                    contacts.firstOrNull { it.id == id }?.name
                                        ?: virtuals.firstOrNull { it.id == id }?.name
                                }
                                graph.groups.addMembers(groupId, ids)
                                if (names.isNotEmpty()) {
                                    appendGroupSystemMessage(graph, groupId, "${names.joinToString("、")} 加入了群聊")
                                }
                                toast.show("已邀请 ${ids.size} 位成员加入群聊")
                                selected.clear()
                                query = ""
                                state.hide()
                                onChanged()
                            } catch (e: CancellationException) {
                                throw e
                            } catch (e: Throwable) {
                                toast.show("邀请失败：${groupErrorMessage(e)}")
                            } finally {
                                inviting = false
                            }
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
