package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualLogKind
import com.zakchat.android.data.model.VirtualRequestDirection
import com.zakchat.android.domain.Passcode
import com.zakchat.android.domain.VirtualContactEngine
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatFullTime
import com.zakchat.android.ui.glue.formatLogTime
import com.zakchat.android.ui.glue.formatRelativeTime
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiComposerBar
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiEditMenuItem
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiIconButton
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiLogView
import ui.feice.mochi.basic.MochiMessageBubble
import ui.feice.mochi.basic.MochiMessagePosition
import ui.feice.mochi.basic.MochiMessageRow
import ui.feice.mochi.basic.MochiMorphBox
import ui.feice.mochi.basic.MochiMorphBoxDefaults
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.basic.MochiTabRow
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.MochiToolbarScaffold
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.effect.content.MochiExpandableText
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListInputRow
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiCompactTitleScaffold
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.navigation.MochiTitleBar
import ui.feice.mochi.shape.MochiExpressiveShapes
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

/**
 * 隐藏创建流程（仅在「添加好友」输入好友 ID `virtual` 后进入）。
 * 界面按普通「新建联系人」呈现：头像、昵称、简介与 4 位访问密码；不出现「虚拟联系人 / AI / 机器人」等区分性文字。
 */
@Composable
fun VirtualContactCreateScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()

    var name by rememberSaveable { mutableStateOf("") }
    var bio by rememberSaveable { mutableStateOf("") }
    var passcode by rememberSaveable { mutableStateOf("") }
    var avatarPath by rememberSaveable { mutableStateOf<String?>(null) }
    var saving by remember { mutableStateOf(false) }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val imported = graph.media.importImage(uri, 512)
                if (imported != null) {
                    avatarPath = imported.path
                    toast.show("头像已更新")
                } else {
                    toast.show("头像读取失败")
                }
            }
        }
    }

    val canSave = name.isNotBlank() && Passcode.isValid(passcode) && !saving

    fun save() {
        if (!canSave) return
        saving = true
        scope.launch {
            val salt = Passcode.newSalt()
            val created = graph.virtualContacts.create(
                name = name.trim(),
                avatarPath = avatarPath,
                bio = bio.trim(),
                persona = bio.trim(),
                autoReply = true,
                allowTools = false,
                replyStyle = ReplyStyle.Balanced,
                impersonationEnabled = false,
                note = "",
                passcodeSalt = salt,
                passcodeHash = Passcode.hash(passcode, salt),
            )
            saving = false
            nav.pop()
            nav.push(Routes.virtualProfile(created.id))
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "新建联系人",
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarButton(text = "保存", enabled = canSave, onClick = { save() })
        },
    ) {
        item(key = "create-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatarFor(name.ifBlank { "?" }, avatarPath, 88.dp)
                Text(
                    text = if (avatarPath != null) "已设置头像" else "未设置头像",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        item(key = "create-basic") {
            MochiListSection(
                header = "基本资料",
                footer = "创建后按普通联系人展示；会话页连续轻点顶部头像 5 次并输入访问密码可打开控制面板。",
            ) {
                MochiListRow(
                    title = "头像",
                    subtitle = "从系统相册选择",
                    leading = { MochiAvatarFor(name.ifBlank { "?" }, avatarPath, 40.dp) },
                    value = if (avatarPath != null) "已设置" else "未设置",
                    chevron = true,
                    onClick = { avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                )
                MochiListTextFieldRow(
                    value = name,
                    onValueChange = { name = it.take(32) },
                    label = "昵称",
                    placeholder = "必填，1–32 字",
                )
                MochiListTextFieldRow(
                    value = bio,
                    onValueChange = { bio = it.take(120) },
                    label = "简介",
                    placeholder = "一句话介绍",
                )
            }
        }
        item(key = "create-passcode") {
            MochiListSection(
                header = "访问密码",
                footer = "4 位数字口令仅保存在本机（加盐哈希），用于控制面板验证。",
            ) {
                MochiListTextFieldRow(
                    value = passcode,
                    onValueChange = { input -> passcode = input.filter { it.isDigit() }.take(4) },
                    label = "访问密码",
                    placeholder = "4 位数字",
                    secure = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.NumberPassword),
                )
            }
        }
        item(key = "create-submit") {
            Box(Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 24.dp), contentAlignment = Alignment.Center) {
                MochiLoadingButton(
                    onClick = { save() },
                    text = "创建联系人",
                    loading = saving,
                    enabled = canSave,
                )
            }
        }
    }
}

/**
 * 联系人资料页（与普通好友资料页完全同一套版式与文案，不出现任何区分性标签/入口）。
 */
@Composable
fun VirtualContactProfileScreen(virtualId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val virtual = virtuals.firstOrNull { it.id == virtualId }
    if (virtual == null) {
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
    var editName by remember(virtual.id, virtual.name) { mutableStateOf(virtual.name) }
    var editNote by remember(virtual.id, virtual.note) { mutableStateOf(virtual.note) }
    var editBio by remember(virtual.id, virtual.bio) { mutableStateOf(virtual.bio) }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val imported = graph.media.importImage(uri, 512)
                if (imported != null) {
                    graph.virtualContacts.update(virtual.copy(avatarPath = imported.path, updatedAt = System.currentTimeMillis()))
                    toast.show("头像已更新")
                } else {
                    toast.show("头像读取失败")
                }
            }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = virtual.name,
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
                MochiAvatarFor(virtual.name, virtual.avatarPath, 88.dp)
                Text(
                    text = virtual.name,
                    style = MochiTheme.textStyles.headlineSmall.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                Text(
                    text = virtual.note.ifBlank { virtual.bio }.ifBlank { "好友" },
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.height(4.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    MochiButton(onClick = {
                        scope.launch {
                            val conversation = graph.chat.ensureConversation(
                                kind = ConversationKind.Virtual,
                                peerId = virtual.id,
                                title = virtual.name,
                                avatarPath = virtual.avatarPath,
                            )
                            nav.push(Routes.chat(conversation.id))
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
                MochiListRow(title = "昵称", value = virtual.name)
                MochiListRow(title = "备注", value = virtual.note.ifBlank { "未设置" })
                MochiListRow(title = "简介", value = virtual.bio.ifBlank { "未设置" })
                MochiListRow(title = "添加时间", value = formatFullTime(virtual.createdAt))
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
                    leading = { MochiAvatarFor(virtual.name, virtual.avatarPath, 44.dp) },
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
                            graph.virtualContacts.update(
                                virtual.copy(
                                    name = editName.trim(),
                                    note = editNote.trim(),
                                    bio = editBio.trim(),
                                    updatedAt = System.currentTimeMillis(),
                                ),
                            )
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
                    graph.virtualContacts.delete(virtual.id)
                    toast.show("已删除好友")
                    nav.pop()
                }
            },
        ),
    )
}

/**
 * 全屏访问口令验证（非弹窗）。通过后进入控制面板（策略 / 代发 / 记忆 / 日志 / 沙箱）。
 */
@Composable
fun VirtualUnlockScreen(virtualId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val virtual = virtuals.firstOrNull { it.id == virtualId }
    if (virtual == null) {
        MochiLazyCompactTitleScaffold(title = "访问验证", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "联系人不存在",
                    message = "它可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    var code by rememberSaveable(virtual.id) { mutableStateOf("") }
    var error by remember(virtual.id) { mutableStateOf<String?>(null) }
    val cs = MochiTheme.colorScheme
    val focusManager = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(virtual.id) {
        // 关闭聊天页残留的输入法焦点，保证全屏数字键盘完整可见。
        focusManager.clearFocus(force = true)
        keyboard?.hide()
    }

    fun trySubmit(input: String) {
        if (input.length < 4) return
        if (Passcode.verify(virtual, input)) {
            error = null
            code = ""
            nav.pop()
            nav.push(Routes.virtualPanel(virtual.id))
        } else {
            error = "访问密码不正确，请重试"
            code = ""
        }
    }

    fun append(digit: Char) {
        if (code.length >= 4) return
        error = null
        val next = code + digit
        code = next
        if (next.length == 4) trySubmit(next)
    }

    fun backspace() {
        error = null
        code = code.dropLast(1)
    }

    MochiCompactTitleScaffold(
        title = "访问验证",
        navigationIcon = { MochiBackButton() },
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            MochiAvatarFor(virtual.name, virtual.avatarPath, 76.dp)
            Text(
                text = virtual.name,
                style = MochiTheme.textStyles.headlineSmall.emphasized(),
                color = cs.onSurface,
            )
            Text(
                text = "输入 4 位访问密码以打开控制面板",
                style = MochiTheme.textStyles.footnote,
                color = cs.onSurfaceVariant,
            )
            Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                repeat(4) { index ->
                    val filled = index < code.length
                    MochiMorphBox(
                        shape = MochiExpressiveShapes.Circle,
                        colors = MochiMorphBoxDefaults.colors(
                            containerColor = if (filled) cs.primary else cs.surfaceContainerHighest,
                            contentColor = cs.onPrimary,
                            selectedContainerColor = cs.primary,
                            selectedContentColor = cs.onPrimary,
                            borderColor = if (filled) Color.Transparent else cs.outlineVariant,
                        ),
                        borderWidth = if (filled) 0.dp else 1.dp,
                        modifier = Modifier.size(16.dp),
                    ) {}
                }
            }
            Text(
                text = error.orEmpty(),
                style = MochiTheme.textStyles.footnote,
                color = cs.error,
                modifier = Modifier.height(20.dp),
            )
            Column(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                val rows = listOf(
                    listOf("1", "2", "3"),
                    listOf("4", "5", "6"),
                    listOf("7", "8", "9"),
                    listOf("清空", "0", "退格"),
                )
                rows.forEach { row ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        row.forEach { key ->
                            val isDigit = key.length == 1
                            MochiButton(
                                onClick = {
                                    when (key) {
                                        "清空" -> {
                                            code = ""
                                            error = null
                                        }
                                        "退格" -> backspace()
                                        else -> append(key.first())
                                    }
                                },
                                style = if (isDigit) MochiButtonStyle.Tonal else MochiButtonStyle.Text,
                                modifier = Modifier.weight(1f).height(54.dp),
                            ) {
                                if (isDigit) {
                                    Text(key, style = MochiTheme.textStyles.headlineSmall, color = cs.onSecondaryContainer)
                                } else {
                                    Text(key, style = MochiTheme.textStyles.footnote, color = cs.onSurfaceVariant)
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/**
 * 隐藏控制面板（全屏）。仅通过会话页顶部头像五连击 → 口令验证后进入。
 * 分区：策略 / 代发 / 记忆 / 日志 / 沙箱。
 */
@Composable
fun VirtualControlPanelScreen(virtualId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val memoriesAll by graph.virtualContacts.memories.collectAsState()
    val logsAll by graph.virtualContacts.logs.collectAsState()
    val socialRequests by graph.virtualSocial.requests.collectAsState()
    val virtual = virtuals.firstOrNull { it.id == virtualId }
    if (virtual == null) {
        MochiLazyCompactTitleScaffold(title = "控制面板", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "联系人不存在",
                    message = "它可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    var tab by rememberSaveable(virtual.id) { mutableIntStateOf(0) }
    var memoryFilter by rememberSaveable(virtual.id) { mutableIntStateOf(0) }
    var logFilterName by rememberSaveable(virtual.id) { mutableStateOf<String?>(null) }
    var impersonationText by rememberSaveable(virtual.id) { mutableStateOf("") }
    var confirmClearLogs by remember { mutableStateOf(false) }
    var friendRequestName by rememberSaveable(virtual.id) { mutableStateOf("") }
    var friendRequestNote by rememberSaveable(virtual.id) { mutableStateOf("") }
    var sendingFriendRequest by remember { mutableStateOf(false) }
    val virtualFriends = remember(contacts, virtuals, virtual.id) { graph.virtualSocial.friendsOf(virtual.id) }
    val virtualRequests = socialRequests.filter { it.virtualId == virtual.id }

    LaunchedEffect(virtual.id, tab) {
        if (tab == 1 || tab == 2) {
            graph.virtualSocial.refreshFriends(virtual.id)
            graph.virtualSocial.refreshRequests(virtual.id)
        }
    }

    fun togglePolicy(updated: VirtualContact, description: String) {
        scope.launch {
            graph.virtualContacts.update(updated.copy(updatedAt = System.currentTimeMillis()))
            graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.Policy, description)
            toast.show("策略已更新")
        }
    }

    fun sendAsVirtual() {
        val body = impersonationText.trim()
        if (body.isEmpty() || !virtual.impersonationEnabled) return
        scope.launch {
            val conversation = graph.chat.ensureConversation(
                kind = ConversationKind.Virtual,
                peerId = virtual.id,
                title = virtual.name,
                avatarPath = virtual.avatarPath,
            )
            val sent = graph.engine.sendAsVirtual(virtual.id, conversation.id, body)
            if (sent != null) {
                impersonationText = ""
                toast.show("已以 ${virtual.name} 身份发送")
            } else {
                toast.show("发送失败：请先开启代它说话")
            }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "控制面板",
        subtitle = virtual.name,
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "panel-tabs") {
            MochiTabRow(
                tabs = persistentListOf("策略", "代发", "好友", "记忆", "日志", "沙箱"),
                selectedIndex = tab,
                onSelect = { tab = it },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        when (tab) {
            0 -> {
                item(key = "policy-switches") {
                    MochiListSection(header = "策略", footer = "开关修改后立即生效并写入日志。") {
                        MochiListRow(
                            title = "自动回复",
                            subtitle = "收到消息后按人格与风格自动回复",
                            trailing = {
                                MochiSwitch(
                                    checked = virtual.autoReply,
                                    onCheckedChange = { checked ->
                                        togglePolicy(virtual.copy(autoReply = checked), "自动回复 → ${if (checked) "开启" else "关闭"}")
                                    },
                                )
                            },
                        )
                        MochiListRow(
                            title = "允许工具调用",
                            subtitle = "接入服务端后允许查询、搜索等工具",
                            trailing = {
                                MochiSwitch(
                                    checked = virtual.allowTools,
                                    onCheckedChange = { checked ->
                                        togglePolicy(virtual.copy(allowTools = checked), "允许工具调用 → ${if (checked) "开启" else "关闭"}")
                                    },
                                )
                            },
                        )
                    }
                }
                item(key = "policy-style") {
                    MochiListSection(header = "回复风格") {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            MochiSegmentedControl(
                                selectedIndex = virtual.replyStyle.ordinal,
                                onSelect = { index ->
                                    val style = ReplyStyle.entries[index]
                                    if (style != virtual.replyStyle) {
                                        togglePolicy(virtual.copy(replyStyle = style), "回复风格 → ${style.label}")
                                    }
                                },
                                items = persistentListOf("简洁", "平衡", "详尽"),
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Text(
                                text = virtual.replyStyle.hint,
                                style = MochiTheme.textStyles.footnote,
                                color = MochiTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
                item(key = "policy-persona") {
                    MochiListSection(header = "人格") {
                        if (virtual.persona.isBlank()) {
                            MochiEmptyState(
                                title = "还没有人格描述",
                                message = "人格会作为自动回复的语气与背景前缀。",
                                icon = { MochiLucideIcon("sparkles", size = 40.dp) },
                            )
                        } else {
                            Column(Modifier.fillMaxWidth().padding(14.dp)) {
                                MochiExpandableText(
                                    text = virtual.persona,
                                    initiallyExpanded = false,
                                    collapsedLines = 4,
                                    expandLabel = "展开",
                                    collapseLabel = "收起",
                                    style = MochiTheme.textStyles.body,
                                    color = MochiTheme.colorScheme.onSurface,
                                )
                            }
                        }
                    }
                }
            }

            1 -> {
                item(key = "impersonation-pov") {
                    MochiListSection(
                        header = "代发模式（虚拟联系人视角）",
                        footer = "使用「${virtual.name}」的好友列表与聊天列表，界面与正常聊天完全一样；发出的消息以虚拟联系人身份落库并标记 impersonation，不触发 AI 回复。",
                    ) {
                        MochiListRow(
                            title = "以 ${virtual.name} 的视角使用 ZakChat",
                            subtitle = "${virtualFriends.size} 位好友 · 与正常聊天同一套会话页",
                            leading = { MochiLucideIcon("user-round-check") },
                        )
                        MochiListButton(
                            text = "进入代发模式",
                            onClick = { nav.push(Routes.virtualActAs(virtual.id)) },
                        )
                    }
                }
                item(key = "impersonation-switch") {
                    MochiListSection(header = "快捷代发", footer = "开启后可在下方直接以该联系人身份向其自身会话发送消息，发送后气泡标记「代它说话」，并写入记忆与日志。") {
                        MochiListRow(
                            title = "代它说话",
                            subtitle = "允许以该联系人身份发送消息",
                            trailing = {
                                MochiSwitch(
                                    checked = virtual.impersonationEnabled,
                                    onCheckedChange = { checked ->
                                        togglePolicy(virtual.copy(impersonationEnabled = checked), "代它说话 → ${if (checked) "开启" else "关闭"}")
                                    },
                                )
                            },
                        )
                    }
                }
                item(key = "impersonation-compose") {
                    MochiListSection(header = "发送消息") {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            MochiTextField(
                                value = impersonationText,
                                onValueChange = { impersonationText = it.take(500) },
                                enabled = virtual.impersonationEnabled,
                                placeholder = "以 ${virtual.name} 的身份发送消息…",
                                singleLine = false,
                                maxLines = 4,
                                modifier = Modifier.fillMaxWidth(),
                                trailing = {
                                    MochiIconButton(
                                        onClick = { sendAsVirtual() },
                                        enabled = virtual.impersonationEnabled && impersonationText.isNotBlank(),
                                        style = MochiButtonStyle.Filled,
                                        size = 36.dp,
                                    ) {
                                        MochiLucideIcon("send", size = 16.dp, contentDescription = "以该联系人身份发送")
                                    }
                                },
                            )
                        }
                    }
                }
            }

            2 -> {
                val incomingPending = virtualRequests.filter {
                    it.direction == VirtualRequestDirection.Incoming && it.status == FriendRequestStatus.Pending
                }
                val outgoingRequests = virtualRequests.filter { it.direction == VirtualRequestDirection.Outgoing }
                val handledIncoming = virtualRequests.filter {
                    it.direction == VirtualRequestDirection.Incoming && it.status != FriendRequestStatus.Pending
                }
                item(key = "virtual-friends-list") {
                    MochiListSection(
                        header = "好友列表（${virtualFriends.size}）",
                        footer = "请求服务端虚拟联系人视角好友列表（/virtual-contacts/{id}/friends）；离线时回落为本机联系人。",
                    ) {
                        if (virtualFriends.isEmpty()) {
                            MochiListRow(
                                title = "还没有好友",
                                subtitle = "在下方通过申请或主动加好友后会出现在这里",
                                leading = { MochiLucideIcon("users-round") },
                            )
                        } else {
                            virtualFriends.forEach { friend ->
                                MochiListRow(
                                    title = friend.name,
                                    subtitle = friend.subtitle.ifBlank { if (friend.isVirtual) "虚拟联系人" else "好友" },
                                    leading = { MochiAvatarFor(friend.name, friend.avatarPath, 36.dp) },
                                    trailing = if (friend.isVirtual) {
                                        { MochiListStatusChip(text = "虚拟联系人") }
                                    } else {
                                        null
                                    },
                                    chevron = true,
                                    onClick = {
                                        scope.launch {
                                            val conversation = graph.chat.ensureConversation(
                                                kind = if (friend.isVirtual) ConversationKind.Virtual else ConversationKind.Direct,
                                                peerId = friend.id,
                                                title = friend.name,
                                                avatarPath = friend.avatarPath,
                                                impersonatorId = virtual.id,
                                            )
                                            nav.push(Routes.chat(conversation.id))
                                        }
                                    },
                                )
                            }
                        }
                    }
                }
                item(key = "virtual-friend-requests") {
                    MochiListSection(
                        header = "好友申请",
                        footer = if (incomingPending.isEmpty()) {
                            "暂无待处理的好友申请；服务端按虚拟联系人身份同步后会自动出现在这里。"
                        } else {
                            "以「${virtual.name}」身份通过或拒绝收到的申请（服务端好友接口）。"
                        },
                    ) {
                        if (incomingPending.isEmpty()) {
                            MochiListRow(
                                title = "暂无待处理的申请",
                                subtitle = "收到的好友申请会显示在这里",
                                leading = { MochiLucideIcon("inbox") },
                            )
                        } else {
                            incomingPending.forEach { request ->
                                MochiListRow(
                                    title = request.name,
                                    subtitle = request.note.ifBlank { "请求添加为好友" },
                                    leading = { MochiAvatarFor(request.name, null, 36.dp) },
                                    trailing = {
                                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                            MochiButton(
                                                onClick = {
                                                    scope.launch {
                                                        val result = graph.virtualSocial.respondRequest(request.id, true)
                                                        result.onSuccess {
                                                            graph.contacts.ensureContact(request.name, request.note)
                                                            toast.show("已通过「${request.name}」的好友申请")
                                                        }.onFailure { toast.show(authErrorMessage(it)) }
                                                    }
                                                },
                                                minHeight = 36.dp,
                                                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                                            ) {
                                                Text("通过")
                                            }
                                            MochiButton(
                                                onClick = {
                                                    scope.launch {
                                                        val result = graph.virtualSocial.respondRequest(request.id, false)
                                                        result.onSuccess { toast.show("已拒绝「${request.name}」的申请") }
                                                            .onFailure { toast.show(authErrorMessage(it)) }
                                                    }
                                                },
                                                style = MochiButtonStyle.Tonal,
                                                minHeight = 36.dp,
                                                contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                                            ) {
                                                Text("拒绝")
                                            }
                                        }
                                    },
                                )
                            }
                        }
                        outgoingRequests.forEach { request ->
                            MochiListRow(
                                title = request.name,
                                subtitle = request.note.ifBlank { "我发出的好友申请" },
                                leading = { MochiLucideIcon("send") },
                                status = {
                                    MochiListStatusChip(
                                        text = request.status.label,
                                        containerColor = if (request.status == FriendRequestStatus.Accepted) {
                                            MochiTheme.colorScheme.primaryContainer
                                        } else {
                                            MochiTheme.colorScheme.secondaryContainer
                                        },
                                        contentColor = if (request.status == FriendRequestStatus.Accepted) {
                                            MochiTheme.colorScheme.onPrimaryContainer
                                        } else {
                                            MochiTheme.colorScheme.onSecondaryContainer
                                        },
                                    )
                                },
                            )
                        }
                        handledIncoming.forEach { request ->
                            MochiListRow(
                                title = request.name,
                                subtitle = request.note.ifBlank { "已处理的好友申请" },
                                leading = { MochiAvatarFor(request.name, null, 36.dp) },
                                status = { MochiListStatusChip(text = request.status.label) },
                            )
                        }
                    }
                }
                item(key = "virtual-friend-add") {
                    MochiListSection(
                        header = "主动申请加好友",
                        footer = "以「${virtual.name}」的身份调用服务端好友接口（/virtual-contacts/{id}/friend-requests）发送申请；离线或服务端未同步该契约时保存为待通过记录。",
                    ) {
                        MochiListTextFieldRow(
                            value = friendRequestName,
                            onValueChange = { friendRequestName = it.take(64) },
                            label = "好友 ID",
                            placeholder = "rain_id / 用户 ID / 昵称",
                            enabled = !sendingFriendRequest,
                        )
                        MochiListTextFieldRow(
                            value = friendRequestNote,
                            onValueChange = { friendRequestNote = it.take(100) },
                            label = "验证消息",
                            placeholder = "可选",
                            enabled = !sendingFriendRequest,
                        )
                    }
                    Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                        MochiLoadingButton(
                            onClick = {
                                val target = friendRequestName.trim()
                                if (target.isEmpty() || sendingFriendRequest) return@MochiLoadingButton
                                sendingFriendRequest = true
                                scope.launch {
                                    val result = graph.virtualSocial.sendRequest(virtual.id, target, friendRequestNote)
                                    sendingFriendRequest = false
                                    result.onSuccess {
                                        toast.show("已以 ${virtual.name} 身份发送好友申请")
                                        friendRequestName = ""
                                        friendRequestNote = ""
                                    }.onFailure { toast.show(authErrorMessage(it)) }
                                }
                            },
                            text = "以 ${virtual.name} 身份发送申请",
                            loading = sendingFriendRequest,
                            enabled = friendRequestName.isNotBlank() && !sendingFriendRequest,
                        )
                    }
                }
            }

            3 -> {
                val sourceFilter = when (memoryFilter) {
                    1 -> MemorySource.Manual
                    2 -> MemorySource.Impersonation
                    3 -> MemorySource.Ai
                    else -> null
                }
                val shownMemories = memoriesAll.filter { it.virtualId == virtual.id && (sourceFilter == null || it.source == sourceFilter) }
                    .sortedByDescending { it.createdAt }
                val totalMemories = memoriesAll.count { it.virtualId == virtual.id }
                item(key = "memory-add") {
                    MochiListSection(header = "记忆", footer = "记忆来源分为手动、代它说话与自动；长按条目可删除。") {
                        MochiListInputRow(
                            title = "添加记忆",
                            value = "$totalMemories 条",
                            onConfirm = { content ->
                                scope.launch {
                                    graph.virtualContacts.addMemory(virtual.id, content, MemorySource.Manual)
                                    toast.show("已添加记忆")
                                }
                            },
                            placeholder = "例如：喜欢周末去爬山",
                            validate = { if (it.isBlank()) "内容不能为空" else null },
                            leading = { MochiLucideIcon("plus") },
                        )
                    }
                }
                item(key = "memory-filter") {
                    MochiSegmentedControl(
                        selectedIndex = memoryFilter,
                        onSelect = { memoryFilter = it },
                        items = persistentListOf("全部", "手动", "代它说话", "自动"),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (shownMemories.isEmpty()) {
                    item(key = "memory-empty") {
                        MochiEmptyState(
                            title = "没有记忆",
                            message = "手动添加，或通过代它说话 / 自动回复积累记忆。",
                            icon = { MochiLucideIcon("sparkles", size = 48.dp) },
                        )
                    }
                } else {
                    mochiListSection(key = "memories-$memoryFilter") {
                        rows(shownMemories, key = { it.id }) { memory ->
                            val cs = MochiTheme.colorScheme
                            val (container, content) = when (memory.source) {
                                MemorySource.Manual -> cs.primaryContainer to cs.onPrimaryContainer
                                MemorySource.Impersonation -> cs.tertiaryContainer to cs.onTertiaryContainer
                                MemorySource.Ai -> cs.secondaryContainer to cs.onSecondaryContainer
                            }
                            val sourceIcon = when (memory.source) {
                                MemorySource.Manual -> "pencil"
                                MemorySource.Impersonation -> "shield"
                                MemorySource.Ai -> "sparkles"
                            }
                            MochiListRow(
                                title = memory.content,
                                subtitle = formatRelativeTime(memory.createdAt),
                                leading = { MochiLucideIcon(sourceIcon) },
                                status = {
                                    MochiListStatusChip(
                                        text = memory.source.displayName,
                                        containerColor = container,
                                        contentColor = content,
                                    )
                                },
                                modifier = Modifier.mochiEditMenu(
                                    items = persistentListOf(
                                        MochiEditMenuItem(
                                            label = "删除",
                                            destructive = true,
                                            icon = { tint -> MochiLucideIcon("trash-2", tint = tint, size = 18.dp) },
                                        ) {
                                            scope.launch {
                                                graph.virtualContacts.deleteMemory(memory.id)
                                                toast.show("已删除记忆")
                                            }
                                        },
                                    ),
                                ),
                            )
                        }
                    }
                }
            }

            4 -> {
                val allLogs = logsAll.filter { it.virtualId == virtual.id }.sortedBy { it.createdAt }
                val selectedKind = logFilterName?.let { name -> VirtualLogKind.entries.firstOrNull { it.name == name } }
                val kinds = allLogs.map { it.kind }.distinct()
                val shownLogs = allLogs.filter { selectedKind == null || it.kind == selectedKind }
                item(key = "log-filter") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                            MochiChip(
                                label = "全部 ${allLogs.size}",
                                selected = selectedKind == null,
                                onClick = { logFilterName = null },
                            )
                            kinds.forEach { kind ->
                                MochiChip(
                                    label = "${kind.label} ${allLogs.count { it.kind == kind }}",
                                    selected = selectedKind == kind,
                                    onClick = { logFilterName = kind.name },
                                )
                            }
                        }
                        if (allLogs.isNotEmpty()) {
                            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
                                MochiButton(
                                    onClick = { confirmClearLogs = true },
                                    style = MochiButtonStyle.Tonal,
                                ) {
                                    Text("清空日志")
                                }
                            }
                        }
                    }
                }
                if (shownLogs.isEmpty()) {
                    item(key = "log-empty") {
                        MochiEmptyState(
                            title = "暂无日志",
                            message = "策略变更、记忆、自动回复与代它说话都会记录在这里。",
                            icon = { MochiLucideIcon("scroll-text", size = 48.dp) },
                        )
                    }
                } else {
                    item(key = "log-view") {
                        MochiLogView(
                            lines = shownLogs.map { "${formatLogTime(it.createdAt)} [${it.kind.label}] ${it.message}" }.toImmutableList(),
                            followTail = true,
                            modifier = Modifier.fillMaxWidth().height(360.dp),
                        )
                    }
                }
            }

            else -> {
                item(key = "sandbox-section") {
                    MochiListSection(
                        header = "沙箱",
                        footer = "沙箱只用于本地测试自动回复与工具开关，不写入正式会话与记忆。",
                    ) {
                        MochiListRow(title = "自动回复", value = if (virtual.autoReply) "开启" else "关闭")
                        MochiListRow(title = "允许工具调用", value = if (virtual.allowTools) "开启" else "关闭")
                        MochiListRow(title = "回复风格", value = virtual.replyStyle.label)
                        MochiListRow(
                            title = "人格",
                            value = virtual.persona.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty().ifBlank { "未设置" },
                        )
                    }
                }
                item(key = "sandbox-open") {
                    Box(Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 24.dp), contentAlignment = Alignment.Center) {
                        MochiButton(onClick = { nav.push(Routes.virtualSandbox(virtual.id)) }) {
                            Text("打开沙箱测试")
                        }
                    }
                }
            }
        }
    }

    MochiDialog(
        visible = confirmClearLogs,
        onDismissRequest = { confirmClearLogs = false },
        title = "清空日志？",
        message = "该联系人的全部活动日志将被删除，操作不可恢复。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("清空", MochiDialogActionRole.Destructive) {
                scope.launch {
                    graph.virtualContacts.clearLogs(virtual.id)
                    logFilterName = null
                    toast.show("日志已清空")
                }
            },
        ),
    )
}

/** 沙箱：本地测试自动回复 / 工具开关，不写入正式会话与记忆，只记录沙箱日志。 */
@Composable
fun VirtualSandboxScreen(virtualId: String) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val virtual = virtuals.firstOrNull { it.id == virtualId }
    if (virtual == null) {
        MochiLazyCompactTitleScaffold(title = "沙箱", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "联系人不存在",
                    message = "它可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    val sandboxMessages = remember(virtualId) { mutableStateListOf<Message>() }
    val sandboxLines = remember(virtualId) { mutableStateListOf<String>() }
    var draft by rememberSaveable(virtualId) { mutableStateOf("") }
    var nextId by remember(virtualId) { mutableIntStateOf(0) }
    val listState = rememberLazyListState()

    suspend fun sendSandbox() {
        val text = draft.trim()
        if (text.isEmpty()) return
        draft = ""
        val now = System.currentTimeMillis()
        sandboxMessages.add(
            Message(
                id = "sandbox-${nextId++}",
                conversationId = "sandbox",
                senderId = profile.id.ifBlank { ME_ID },
                senderName = profile.nickname.ifBlank { "我" },
                outgoing = true,
                text = text,
                createdAt = now,
            ),
        )
        sandboxLines.add("${formatLogTime(now)} [你] $text")
        graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.Sandbox, "沙箱测试：${text.take(40)}")
        if (!virtual.autoReply) {
            sandboxLines.add("${formatLogTime(System.currentTimeMillis())} [策略] autoReply=false，未生成回复")
            return
        }
        delay(VirtualContactEngine.AUTO_REPLY_DELAY_MS)
        val reply = graph.engine.buildReply(virtual, text)
        val replyAt = System.currentTimeMillis()
        sandboxMessages.add(
            Message(
                id = "sandbox-${nextId++}",
                conversationId = "sandbox",
                senderId = virtual.id,
                senderName = virtual.name,
                outgoing = false,
                text = reply,
                createdAt = replyAt,
                autoReply = true,
            ),
        )
        sandboxLines.add("${formatLogTime(replyAt)} [自动回复] $reply")
        val toolLike = text.startsWith("/") || listOf("查询", "搜索", "计算", "翻译", "天气").any { text.contains(it) }
        if (toolLike) {
            sandboxLines.add("${formatLogTime(System.currentTimeMillis())} [工具检查] allowTools=${virtual.allowTools}，本地沙箱未执行外部调用")
        }
    }

    LaunchedEffect(sandboxMessages.size) {
        if (sandboxMessages.isNotEmpty()) listState.animateScrollToItem(0)
    }

    MochiToolbarScaffold(
        modifier = Modifier.fillMaxSize(),
        toolbar = {
            MochiComposerBar(
                value = draft,
                onValueChange = { draft = it },
                onSend = { scope.launch { sendSandbox() } },
                modifier = Modifier.align(Alignment.BottomCenter),
                placeholder = "向 ${virtual.name} 发送沙箱测试消息…",
                attachmentsRow = {
                    MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                        persistentListOf("你好", "今天天气如何？", "/help").forEach { quick ->
                            MochiChip(label = quick, selected = false, onClick = { draft = quick })
                        }
                    }
                },
            )
        },
    ) {
        Column(Modifier.fillMaxSize()) {
            MochiTitleBar(
                title = "沙箱 / ${virtual.name}",
                subtitle = "本地测试，不写入正式会话与记忆",
                navigationIcon = { MochiBackButton() },
                actions = {
                    MochiBarIconButton(onClick = {
                        sandboxMessages.clear()
                        sandboxLines.clear()
                        scope.launch {
                            graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.Sandbox, "沙箱已重置")
                        }
                        toast.show("沙箱已重置")
                    }) {
                        MochiLucideIcon("rotate-ccw", contentDescription = "重置沙箱")
                    }
                },
            )
            LazyColumn(
                state = listState,
                reverseLayout = true,
                modifier = Modifier.fillMaxSize().weight(1f),
                contentPadding = PaddingValues(start = 10.dp, end = 10.dp, top = 12.dp, bottom = 120.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                items(count = sandboxMessages.size, key = { sandboxMessages[sandboxMessages.lastIndex - it].id }) { reverseIndex ->
                    val message = sandboxMessages[sandboxMessages.lastIndex - reverseIndex]
                    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                        if (message.autoReply) {
                            MochiListStatusChip(
                                text = "自动回复 / 本地",
                                containerColor = MochiTheme.colorScheme.secondaryContainer,
                                contentColor = MochiTheme.colorScheme.onSecondaryContainer,
                                modifier = Modifier.padding(vertical = 4.dp),
                            )
                        }
                        MochiMessageRow(outgoing = message.outgoing, position = MochiMessagePosition.Single) {
                            MochiMessageBubble(
                                text = message.text,
                                outgoing = message.outgoing,
                                position = MochiMessagePosition.Single,
                            )
                        }
                    }
                }
                if (sandboxMessages.isEmpty()) {
                    item(key = "sandbox-empty") {
                        MochiEmptyState(
                            title = "沙箱空对话",
                            message = "发送一条测试消息，观察自动回复、工具开关与过滤效果；沙箱不会写入真实会话或记忆。",
                            icon = { MochiLucideIcon("terminal", size = 48.dp) },
                        )
                    }
                }
                item(key = "sandbox-config") {
                    MochiListSection(header = "当前配置") {
                        MochiListRow(title = "自动回复", value = if (virtual.autoReply) "开启" else "关闭")
                        MochiListRow(title = "允许工具调用", value = if (virtual.allowTools) "开启" else "关闭")
                        MochiListRow(title = "回复风格", value = virtual.replyStyle.label)
                        MochiListRow(title = "人格", value = virtual.persona.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty().ifBlank { "未设置" })
                    }
                }
                if (sandboxLines.isNotEmpty()) {
                    item(key = "sandbox-log") {
                        MochiLogView(
                            lines = sandboxLines.toImmutableList(),
                            followTail = true,
                            modifier = Modifier.fillMaxWidth().height(180.dp),
                        )
                    }
                }
            }
        }
    }
}
