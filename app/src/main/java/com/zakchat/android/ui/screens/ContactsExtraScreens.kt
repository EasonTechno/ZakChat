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
import com.zakchat.android.ui.glue.GroupAvatarFor
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatFullTime
import kotlinx.collections.immutable.persistentListOf
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.rememberMochiSheetState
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
import ui.feice.mochi.theme.emphasized

@Composable
fun FriendRequestsScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val requests by graph.contacts.requests.collectAsState()
    val sheet = rememberMochiSheetState()
    var name by rememberSaveable { mutableStateOf("") }
    var note by rememberSaveable { mutableStateOf("") }
    var submitting by remember { mutableStateOf(false) }
    var errorDialog by remember { mutableStateOf<String?>(null) }
    var loading by remember { mutableStateOf(true) }

    LaunchedEffect(Unit) {
        graph.contacts.refresh()
        graph.contacts.refreshRequests()
        loading = false
    }

    MochiLazyCompactTitleScaffold(
        title = "新的朋友",
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarButton(text = "添加好友", onClick = { sheet.show() })
        },
        onRefresh = {
            scope.launch {
                graph.contacts.refresh()
                graph.contacts.refreshRequests()
            }
        },
    ) {
        if (requests.isEmpty()) {
            item(key = "requests-empty") {
                MochiEmptyState(
                    title = if (loading) "正在加载…" else "暂无好友申请",
                    message = "输入好友的 ZakID 或昵称发送申请",
                    icon = { MochiLucideIcon("user-round-plus", size = 48.dp) },
                    action = {
                        MochiButton(onClick = { sheet.show() }) {
                            Text("添加好友")
                        }
                    },
                )
            }
        } else {
            mochiListSection(key = "requests", header = "好友申请") {
                rows(requests, key = { it.id }) { request ->
                    Column(Modifier.fillMaxWidth()) {
                        MochiListRow(
                            title = request.name,
                            subtitle = request.note.ifBlank {
                                when {
                                    request.outgoing -> "等待对方通过"
                                    else -> "请求添加你为好友"
                                }
                            },
                            leading = { MochiAvatarFor(request.name, null, 36.dp) },
                            status = {
                                MochiListStatusChip(
                                    text = when {
                                        request.status == FriendRequestStatus.Accepted -> "已通过"
                                        request.outgoing && request.status == FriendRequestStatus.Pending -> "已发送"
                                        else -> request.status.label
                                    },
                                    containerColor = MochiTheme.colorScheme.secondaryContainer,
                                    contentColor = MochiTheme.colorScheme.onSecondaryContainer,
                                )
                            },
                        )
                        if (request.status == FriendRequestStatus.Pending && !request.outgoing) {
                            Row(
                                modifier = Modifier.fillMaxWidth().padding(start = 58.dp, end = 14.dp, bottom = 10.dp),
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                MochiButton(onClick = {
                                    scope.launch {
                                        runCatching { graph.contacts.acceptRequest(request.id) }
                                            .onSuccess { toast.show("已添加「${request.name}」为好友") }
                                            .onFailure { e -> errorDialog = (e as? ApiException)?.userMessage() ?: e.message ?: "操作失败" }
                                    }
                                }) {
                                    Text("接受")
                                }
                                MochiButton(
                                    onClick = {
                                        scope.launch {
                                            runCatching { graph.contacts.rejectRequest(request.id) }
                                                .onSuccess { toast.show("已拒绝「${request.name}」的申请") }
                                                .onFailure { e -> errorDialog = (e as? ApiException)?.userMessage() ?: e.message ?: "操作失败" }
                                        }
                                    },
                                    style = MochiButtonStyle.Tonal,
                                ) {
                                    Text("拒绝")
                                }
                            }
                        }
                    }
                }
                row(key = "requests-add") {
                    MochiListButton(text = "添加好友", onClick = { sheet.show() })
                }
            }
        }
    }

    MochiSheet(state = sheet) {
        MochiSheetHeader(
            title = "添加好友",
            navigationIcon = {
                MochiBarIconButton(onClick = { sheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(footer = "ZakID / 昵称 / 用户 ID") {
                MochiListTextFieldRow(
                    value = name,
                    onValueChange = { name = it.take(64) },
                    label = "好友 ID",
                    placeholder = "ZakID / 昵称 / 用户 ID",
                )
                MochiListTextFieldRow(
                    value = note,
                    onValueChange = { note = it.take(60) },
                    label = "验证消息",
                    placeholder = "可选",
                )
            }
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                MochiLoadingButton(
                    onClick = {
                        val input = name.trim()
                        if (input.isEmpty() || submitting) return@MochiLoadingButton
                        if (input.equals("virtual", ignoreCase = true)) {
                            name = ""
                            note = ""
                            sheet.hide()
                            nav.push(Routes.VIRTUAL_NEW)
                            return@MochiLoadingButton
                        }
                        submitting = true
                        scope.launch {
                            runCatching { graph.contacts.sendFriendRequest(input, note) }
                                .onSuccess { (request, newContact) ->
                                    submitting = false
                                    name = ""
                                    note = ""
                                    sheet.hide()
                                    toast.show(
                                        when {
                                            newContact != null || request.status == FriendRequestStatus.Accepted -> "已添加为好友"
                                            request.status == FriendRequestStatus.Pending -> "好友申请已发送，等待对方通过"
                                            else -> "对方已在好友列表中"
                                        },
                                    )
                                }
                                .onFailure { error ->
                                    submitting = false
                                    errorDialog = (error as? ApiException)?.userMessage() ?: error.message ?: "发送失败"
                                }
                        }
                    },
                    text = "发送申请",
                    loading = submitting,
                    enabled = name.isNotBlank() && !submitting,
                )
            }
        }
    }

    MochiDialog(
        visible = errorDialog != null,
        onDismissRequest = { errorDialog = null },
        title = "操作失败",
        message = errorDialog.orEmpty(),
        actions = persistentListOf(
            MochiDialogAction("知道了", MochiDialogActionRole.Cancel) { errorDialog = null },
        ),
    )
}

@Composable
fun ContactProfileScreen(contactId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val contacts by graph.contacts.contacts.collectAsState()
    val contact = contacts.firstOrNull { it.id == contactId }
    if (contact == null) {
        MochiLazyCompactTitleScaffold(title = "好友资料", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "好友不存在",
                    message = "该好友可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    val sheet = rememberMochiSheetState()
    var confirmDelete by remember { mutableStateOf(false) }
    var editName by remember(contact.id, contact.name) { mutableStateOf(contact.name) }
    var editNote by remember(contact.id, contact.note) { mutableStateOf(contact.note) }
    var editBio by remember(contact.id, contact.bio) { mutableStateOf(contact.bio) }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val imported = graph.media.importImage(uri, 512)
                if (imported != null) {
                    graph.contacts.updateContact(contact.id, avatarPath = imported.path)
                    toast.show("头像已更新")
                } else {
                    toast.show("头像读取失败")
                }
            }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = contact.name,
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarButton(text = "编辑", onClick = { sheet.show() })
        },
    ) {
        item(key = "contact-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatarFor(contact.name, contact.avatarPath, 88.dp)
                Text(
                    text = contact.name,
                    style = MochiTheme.textStyles.headlineSmall.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                Text(
                    text = contact.note.ifBlank { contact.bio }.ifBlank { "好友" },
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.height(4.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    MochiButton(onClick = {
                        scope.launch {
                            runCatching {
                                graph.chat.ensureConversation(
                                    kind = ConversationKind.Direct,
                                    peerId = contact.id,
                                    title = contact.name,
                                    avatarPath = contact.avatarPath,
                                )
                            }.onSuccess { conversation ->
                                nav.push(Routes.chat(conversation.id))
                            }.onFailure { error ->
                                toast.show("无法发起会话：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
                            }
                        }
                    }) {
                        Text("发消息")
                    }
                    MochiButton(onClick = { sheet.show() }, style = MochiButtonStyle.Tonal) {
                        Text("编辑资料")
                    }
                }
            }
        }
        item(key = "contact-info") {
            MochiListSection(header = "资料") {
                MochiListRow(title = "昵称", value = contact.name)
                MochiListRow(title = "备注", value = contact.note.ifBlank { "未设置" })
                MochiListRow(title = "简介", value = contact.bio.ifBlank { "未设置" })
                MochiListRow(title = "添加时间", value = formatFullTime(contact.createdAt))
            }
        }
        item(key = "contact-danger") {
            MochiListSection(footer = "删除好友不会删除本机聊天记录。") {
                MochiListButton(text = "删除好友", destructive = true, onClick = { confirmDelete = true })
            }
        }
    }

    MochiSheet(state = sheet) {
        MochiSheetHeader(
            title = "编辑好友",
            navigationIcon = {
                MochiBarIconButton(onClick = { sheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection {
                MochiListRow(
                    title = "更换头像",
                    subtitle = "从系统相册选择",
                    leading = { MochiAvatarFor(contact.name, contact.avatarPath, 44.dp) },
                    chevron = true,
                    onClick = { avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                )
                MochiListTextFieldRow(value = editName, onValueChange = { editName = it.take(32) }, label = "昵称", placeholder = "好友昵称")
                MochiListTextFieldRow(value = editNote, onValueChange = { editNote = it.take(60) }, label = "备注", placeholder = "可选")
                MochiListTextFieldRow(value = editBio, onValueChange = { editBio = it.take(200) }, label = "简介", placeholder = "一句话介绍", singleLine = false, maxLines = 3)
            }
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                MochiButton(
                    onClick = {
                        if (editName.isBlank()) return@MochiButton
                        scope.launch {
                            graph.contacts.updateContact(contact.id, name = editName, note = editNote, bio = editBio)
                            sheet.hide()
                            toast.show("已保存")
                        }
                    },
                    enabled = editName.isNotBlank(),
                ) {
                    Text("保存")
                }
            }
        }
    }

    MochiDialog(
        visible = confirmDelete,
        onDismissRequest = { confirmDelete = false },
        title = "删除好友？",
        message = "删除后将从联系人列表移除，本机聊天记录仍保留。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("删除", MochiDialogActionRole.Destructive) {
                scope.launch {
                    runCatching { graph.contacts.removeContact(contact.id) }
                        .onSuccess {
                            toast.show("已删除好友")
                            nav.pop()
                        }
                        .onFailure { error ->
                            toast.show("删除失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
                        }
                }
            },
        ),
    )
}

private data class MemberItem(
    val id: String,
    val name: String,
    val avatarPath: String?,
    val isVirtual: Boolean,
)

@Composable
fun GroupCreateScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    var name by rememberSaveable { mutableStateOf("") }
    var announcement by rememberSaveable { mutableStateOf("") }
    val selected = remember { mutableStateListOf<String>() }
    var creating by remember { mutableStateOf(false) }

    val members = remember(contacts, virtuals) {
        buildList {
            virtuals.forEach { add(MemberItem(it.id, it.name, it.avatarPath, true)) }
            contacts.forEach { add(MemberItem(it.id, it.name, it.avatarPath, false)) }
        }
    }
    val selectedNames = remember(selected.toList(), members) {
        selected.toList().mapNotNull { id -> members.firstOrNull { it.id == id }?.name }
    }
    val previewNames = listOf(profile.nickname.ifBlank { "我" }) + selectedNames

    val canCreate = name.isNotBlank() && selected.isNotEmpty() && !creating

    fun create() {
        if (!canCreate) return
        creating = true
        scope.launch {
            runCatching {
                val group = graph.groups.createGroup(name.trim(), announcement.trim(), selected.toList())
                graph.chat.ensureConversation(
                    kind = ConversationKind.Group,
                    groupId = group.id,
                    title = group.name,
                )
            }.onSuccess { conversation ->
                creating = false
                nav.pop()
                nav.push(Routes.chat(conversation.id))
            }.onFailure { error ->
                creating = false
                toast.show("创建失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
            }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "发起群聊",
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarButton(text = "创建", enabled = canCreate, onClick = { create() })
        },
    ) {
        item(key = "group-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                GroupAvatarFor(memberNames = previewNames, size = 64.dp)
                Text(
                    text = if (selectedNames.isEmpty()) "选择成员后即可创建群聊" else "群头像由 ${previewNames.size} 位成员头像堆叠",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        item(key = "group-name") {
            MochiListSection(header = "群资料", footer = "群名称与群公告创建后仍可在群设置中修改。") {
                MochiListTextFieldRow(
                    value = name,
                    onValueChange = { name = it.take(32) },
                    label = "群名称",
                    placeholder = "输入群聊名称",
                )
                MochiListTextFieldRow(
                    value = announcement,
                    onValueChange = { announcement = it.take(500) },
                    label = "群公告",
                    placeholder = "可选，写一条群公告",
                    singleLine = false,
                    maxLines = 3,
                )
            }
        }
        item(key = "group-members") {
            MochiListSection(
                header = "选择成员",
                footer = if (members.isEmpty()) null else "已选 ${selected.size} 人，创建后将以你的身份成为群主。",
            ) {
                if (members.isEmpty()) {
                    MochiListRow(
                        title = "添加好友",
                        subtitle = "还没有联系人，先去添加好友",
                        leading = { MochiLucideIcon("user-round-plus") },
                        chevron = true,
                        onClick = { nav.push(Routes.CONTACT_REQUESTS) },
                    )
                } else {
                    members.forEach { member ->
                        MochiListRow(
                            title = member.name,
                            subtitle = "好友",
                            leading = { MochiAvatarFor(member.name, member.avatarPath, 36.dp) },
                            checked = member.id in selected,
                            onClick = {
                                if (member.id in selected) selected.remove(member.id) else selected.add(member.id)
                            },
                        )
                    }
                }
            }
        }
        item(key = "group-submit") {
            if (members.isNotEmpty()) {
                Box(Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 24.dp), contentAlignment = Alignment.Center) {
                    MochiLoadingButton(
                        onClick = { create() },
                        text = if (selected.isEmpty()) "创建群聊" else "创建群聊（${selected.size + 1} 人）",
                        loading = creating,
                        enabled = canCreate,
                    )
                }
            }
        }
    }
}
