package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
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
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.Distillation
import com.zakchat.android.data.model.DistillationStatus
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.PersonaDims
import com.zakchat.android.data.model.PersonaView
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.SandboxExecResult
import com.zakchat.android.data.model.SandboxLog
import com.zakchat.android.data.model.SandboxStatus
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.data.model.VirtualLogKind
import com.zakchat.android.data.model.VirtualRequestDirection
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.domain.Passcode
import com.zakchat.android.domain.VirtualContactEngine
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.GroupAvatarFor
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatFullTime
import com.zakchat.android.ui.glue.formatLogTime
import com.zakchat.android.ui.glue.groupAvatarMembersOf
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
import ui.feice.mochi.basic.MochiActivityIndicator
import ui.feice.mochi.basic.MochiProgressBar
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
    var errorDialog by remember { mutableStateOf<String?>(null) }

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
            runCatching {
                graph.virtualContacts.create(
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
            }.onSuccess { created ->
                saving = false
                nav.pop()
                nav.push(Routes.virtualProfile(created.id))
            }.onFailure { error ->
                saving = false
                errorDialog = (error as? ApiException)?.userMessage() ?: error.message ?: "创建失败"
            }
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

    MochiDialog(
        visible = errorDialog != null,
        onDismissRequest = { errorDialog = null },
        title = "创建失败",
        message = errorDialog.orEmpty(),
        actions = persistentListOf(
            MochiDialogAction("知道了", MochiDialogActionRole.Cancel) { errorDialog = null },
        ),
    )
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

    var confirmDelete by remember { mutableStateOf(false) }
    var tapTimes by remember(virtual.id) { mutableStateOf(listOf<Long>()) }

    fun onAvatarTap() {
        val now = System.currentTimeMillis()
        val recent = (tapTimes.filter { now - it <= 3_000L } + now).takeLast(8)
        if (recent.size >= 5) {
            tapTimes = emptyList()
            nav.push(Routes.virtualUnlock(virtual.id))
        } else {
            tapTimes = recent
        }
    }

    MochiLazyCompactTitleScaffold(
        title = virtual.name,
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "contact-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(96.dp)
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = { onAvatarTap() },
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    MochiAvatarFor(virtual.name, virtual.avatarPath, 88.dp)
                }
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
                            runCatching {
                                graph.chat.ensureConversation(
                                    kind = ConversationKind.Virtual,
                                    peerId = virtual.id,
                                    title = virtual.name,
                                    avatarPath = virtual.avatarPath,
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

    MochiDialog(
        visible = confirmDelete,
        onDismissRequest = { confirmDelete = false },
        title = "删除好友？",
        message = "删除后将从联系人列表移除，本机聊天记录仍保留。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("删除", MochiDialogActionRole.Destructive) {
                scope.launch {
                    runCatching { graph.deleteVirtualContact(virtual.id) }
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
    val groups by graph.groups.groups.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val memoriesAll by graph.virtualContacts.memories.collectAsState()
    val logsAll by graph.virtualContacts.logs.collectAsState()
    val socialRequests by graph.virtualSocial.requests.collectAsState()
    val povFriendsMap by graph.virtualSocial.povFriends.collectAsState()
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
    var confirmClearLogs by remember { mutableStateOf(false) }
    var friendRequestName by rememberSaveable(virtual.id) { mutableStateOf("") }
    var friendRequestNote by rememberSaveable(virtual.id) { mutableStateOf("") }
    var sendingFriendRequest by remember { mutableStateOf(false) }
    val virtualFriends = povFriendsMap[virtual.id] ?: emptyList()
    val virtualRequests = socialRequests.filter { it.virtualId == virtual.id }
    var virtualGroups by remember(virtual.id) { mutableStateOf<List<Conversation>>(emptyList()) }
    var virtualGroupsLoading by remember(virtual.id) { mutableStateOf(false) }

    LaunchedEffect(virtual.id, tab) {
        if (tab == 2 || tab == 3) {
            graph.virtualSocial.refreshFriends(virtual.id)
            graph.virtualSocial.refreshRequests(virtual.id)
        }
        if (tab == 2) {
            virtualGroupsLoading = true
            graph.virtualSocial.fetchConversations(virtual.id).onSuccess { list ->
                virtualGroups = list.filter { it.kind == ConversationKind.Group && it.groupId != null }
                list.forEach { serverConv ->
                    runCatching {
                        graph.chat.ensureConversation(
                            kind = serverConv.kind,
                            peerId = serverConv.peerId,
                            groupId = serverConv.groupId,
                            title = serverConv.title,
                            avatarPath = serverConv.avatarPath,
                            impersonatorId = virtual.id,
                            povServerId = serverConv.id,
                        )
                    }
                }
                runCatching { graph.groups.refresh() }
            }
            virtualGroupsLoading = false
        }
    }
    val policiesMap by graph.virtualContacts.policies.collectAsState()
    val policies = policiesMap[virtual.id]
    val distillationsMap by graph.virtualContacts.distillations.collectAsState()
    var loadError by remember(virtual.id) { mutableStateOf<String?>(null) }
    var sandboxStatus by remember(virtual.id) { mutableStateOf<SandboxStatus?>(null) }
    var sandboxError by remember(virtual.id) { mutableStateOf<String?>(null) }
    var distillBusy by remember(virtual.id) { mutableStateOf(false) }
    var distillError by remember(virtual.id) { mutableStateOf<String?>(null) }
    var lastDistill by remember(virtual.id) { mutableStateOf<Distillation?>(null) }
    var selectedDistillId by remember(virtual.id) { mutableStateOf<String?>(null) }

    LaunchedEffect(virtual.id) {
        graph.virtualContacts.refreshOne(virtual.id)
        graph.virtualContacts.refreshPolicies(virtual.id).onFailure { e ->
            loadError = (e as? ApiException)?.userMessage() ?: e.message
        }
        graph.virtualContacts.refreshMemories(virtual.id)
        graph.virtualContacts.refreshLogs(virtual.id)
        graph.virtualContacts.fetchDistillations(virtual.id).onSuccess { list ->
            lastDistill = list.firstOrNull()
        }
    }
    LaunchedEffect(tab, virtual.id) {
        when (tab) {
            1 -> {
                graph.virtualContacts.refreshOne(virtual.id)
                graph.virtualContacts.fetchDistillations(virtual.id).onSuccess { list -> lastDistill = list.firstOrNull() }
            }
            4 -> {
                graph.virtualContacts.refreshMemories(virtual.id)
                graph.virtualContacts.fetchDistillations(virtual.id).onSuccess { list -> lastDistill = list.firstOrNull() }
            }
            5 -> graph.virtualContacts.refreshLogs(virtual.id)
            6 -> {
                graph.virtualContacts.fetchSandbox(virtual.id)
                    .onSuccess { sandboxStatus = it; sandboxError = null }
                    .onFailure { sandboxError = (it as? ApiException)?.userMessage() ?: it.message }
            }
        }
    }

    fun togglePolicy(updated: VirtualContact, description: String) {
        scope.launch {
            runCatching { graph.virtualContacts.update(updated) }
                .onSuccess {
                    runCatching { graph.virtualContacts.refreshPolicies(virtual.id) }
                    toast.show("策略已更新")
                }
                .onFailure { error ->
                    toast.show("保存失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
                }
        }
    }

    fun startDistill() {
        if (distillBusy) return
        distillBusy = true
        distillError = null
        scope.launch {
            runCatching {
                var task = graph.virtualContacts.startDistillation(virtual.id, "preview", force = true).getOrThrow()
                lastDistill = task
                selectedDistillId = task.id
                repeat(60) {
                    if (task.status == DistillationStatus.Pending || task.status == DistillationStatus.Running) {
                        delay(500)
                        task = graph.virtualContacts.getDistillation(virtual.id, task.id).getOrThrow()
                        lastDistill = task
                    }
                }
                task
            }.onSuccess { task ->
                distillBusy = false
                if (task.status == DistillationStatus.Failed) {
                    distillError = "蒸馏失败：${task.errorCode ?: "未知错误"}"
                }
            }.onFailure { error ->
                distillBusy = false
                distillError = (error as? ApiException)?.userMessage() ?: error.message ?: "蒸馏失败"
            }
        }
    }

    fun applyDistill(target: Distillation? = lastDistill) {
        val task = target ?: return
        if (task.status != DistillationStatus.Succeeded || distillBusy) return
        distillBusy = true
        scope.launch {
            runCatching { graph.virtualContacts.applyDistillation(virtual.id, task.id).getOrThrow() }
                .onSuccess {
                    distillBusy = false
                    distillError = null
                    runCatching { graph.virtualContacts.refreshOne(virtual.id) }
                    runCatching { graph.virtualContacts.fetchDistillations(virtual.id) }
                    toast.show("已应用蒸馏人格")
                }
                .onFailure { error ->
                    distillBusy = false
                    distillError = (error as? ApiException)?.userMessage() ?: error.message ?: "应用失败"
                }
        }
    }

    fun openAsVirtual(friend: VirtualFriend) {
        scope.launch {
            val existing = graph.chat.conversations.value.firstOrNull { c ->
                c.impersonatorId == virtual.id && c.peerId == friend.id &&
                    c.kind != ConversationKind.Group && c.groupId == null
            }
            if (existing != null) {
                nav.push(Routes.chat(existing.id))
                return@launch
            }
            graph.virtualSocial.startConversation(virtual.id, friend.id).fold(
                onSuccess = { serverConv ->
                    val conversation = graph.chat.ensureConversation(
                        kind = serverConv.kind,
                        peerId = serverConv.peerId ?: friend.id,
                        groupId = serverConv.groupId,
                        title = serverConv.title.ifBlank { friend.name },
                        avatarPath = serverConv.avatarPath ?: friend.avatarPath,
                        impersonatorId = virtual.id,
                        povServerId = serverConv.id,
                    )
                    nav.push(Routes.chat(conversation.id))
                },
                onFailure = { error -> toast.show(authErrorMessage(error)) },
            )
        }
    }

    fun openGroupAsVirtual(serverConv: Conversation) {
        scope.launch {
            val existing = graph.chat.conversations.value.firstOrNull { c ->
                c.impersonatorId == virtual.id && c.povServerId == serverConv.id
            }
            if (existing != null) {
                nav.push(Routes.chat(existing.id))
                return@launch
            }
            val groupId = serverConv.groupId
                ?: groups.firstOrNull { it.conversationId == serverConv.id }?.id
            if (groupId == null) {
                toast.show("群聊信息缺失，请刷新后重试")
                return@launch
            }
            runCatching {
                graph.chat.ensureConversation(
                    kind = ConversationKind.Group,
                    peerId = null,
                    groupId = groupId,
                    title = serverConv.title,
                    avatarPath = serverConv.avatarPath,
                    impersonatorId = virtual.id,
                    povServerId = serverConv.id,
                )
            }.onSuccess { conversation ->
                nav.push(Routes.chat(conversation.id))
            }.onFailure { error ->
                toast.show(authErrorMessage(error))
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
                tabs = persistentListOf("策略", "人格", "代发", "好友", "记忆", "日志", "沙箱"),
                selectedIndex = tab,
                onSelect = { tab = it },
                modifier = Modifier.fillMaxWidth(),
            )
        }
        if (loadError != null) {
            item(key = "panel-error") {
                Box(Modifier.fillMaxWidth().padding(vertical = 4.dp), contentAlignment = Alignment.Center) {
                    MochiListStatusChip(
                        text = "策略加载失败：${loadError.orEmpty().take(40)}",
                        containerColor = MochiTheme.colorScheme.errorContainer,
                        contentColor = MochiTheme.colorScheme.onErrorContainer,
                    )
                }
            }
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
                        MochiListRow(
                            title = "自动通过好友申请",
                            subtitle = "默认关闭",
                            trailing = {
                                MochiSwitch(
                                    checked = virtual.autoAcceptFriends,
                                    onCheckedChange = { checked ->
                                        togglePolicy(virtual.copy(autoAcceptFriends = checked), "自动通过好友申请 → ${if (checked) "开启" else "关闭"}")
                                    },
                                )
                            },
                        )
                    }
                }
                item(key = "policy-overrides") {
                    MochiListSection(
                        header = "按好友覆盖",
                        footer = "来自服务端 GET /virtual-contacts/{id}/policies；未覆盖的好友继承默认策略。",
                    ) {
                        val overrides = policies?.overrides.orEmpty()
                        if (overrides.isEmpty()) {
                            MochiListRow(
                                title = "暂无按好友覆盖",
                                subtitle = "所有好友使用默认策略",
                                leading = { MochiLucideIcon("users-round") },
                            )
                        } else {
                            overrides.forEach { override ->
                                MochiListRow(
                                    title = override.friendName.ifBlank { override.friendId.take(8) },
                                    subtitle = "自动回复=${if (override.effectiveAutoReply) "开启" else "关闭"} / 工具=${if (override.effectiveAllowTools) "开启" else "关闭"}",
                                    leading = { MochiAvatarFor(override.friendName.ifBlank { "好友" }, override.friendAvatarUrl, 36.dp) },
                                    status = {
                                        MochiListStatusChip(
                                            text = if (override.autoReply != null || override.allowTools != null) "覆盖" else "继承",
                                            containerColor = MochiTheme.colorScheme.tertiaryContainer,
                                            contentColor = MochiTheme.colorScheme.onTertiaryContainer,
                                        )
                                    },
                                )
                            }
                        }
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
                val history = distillationsMap[virtual.id].orEmpty().sortedByDescending { it.createdAt }
                val latest = history.firstOrNull() ?: lastDistill
                val selectedTask = history.firstOrNull { it.id == selectedDistillId } ?: latest
                val personaView = virtual.distilledPersonaData ?: selectedTask?.persona
                val personaTitle = if (virtual.distilledPersonaData != null) "当前蒸馏人格" else "最近蒸馏结果"
                fun personaDimLabel(key: String): String = when (key) {
                    "closeness" -> "亲近度"
                    "initiative" -> "主动度"
                    "stability" -> "情绪稳定"
                    "expressiveness" -> "表达能力"
                    "humor" -> "幽默感"
                    "boundaries" -> "边界感"
                    "routine" -> "生活规律"
                    else -> key
                }
                item(key = "persona-overview") {
                    MochiListSection(
                        header = personaTitle,
                        footer = if (personaView == null) "至少 3 条「代它说话」文字消息后可开始蒸馏；结果只读取创建者代发内容。" else null,
                    ) {
                        if (personaView == null) {
                            MochiEmptyState(
                                title = "还没有人格蒸馏",
                                message = "积累「代它说话」文字消息后即可生成七维人格。",
                                icon = { MochiLucideIcon("sparkles", size = 44.dp) },
                                action = {
                                    MochiLoadingButton(
                                        onClick = { startDistill() },
                                        text = "开始蒸馏",
                                        loading = distillBusy,
                                        enabled = !distillBusy,
                                    )
                                },
                            )
                        } else {
                            Column(
                                modifier = Modifier.fillMaxWidth().padding(14.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Text(
                                    text = buildString {
                                        if (personaView.name.isNotBlank()) append(personaView.name)
                                        if (personaView.tone.isNotBlank()) {
                                            if (isNotEmpty()) append(" · ")
                                            append(personaView.tone)
                                        }
                                    }.ifBlank { "七维人格" },
                                    style = MochiTheme.textStyles.subhead.emphasized(),
                                    color = MochiTheme.colorScheme.onSurface,
                                )
                                personaView.dims.entries.forEach { (key, value) ->
                                    val label = personaView.dimLabels[key]?.takeIf { it.isNotBlank() } ?: personaDimLabel(key)
                                    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                                        Row(
                                            modifier = Modifier.fillMaxWidth(),
                                            verticalAlignment = Alignment.CenterVertically,
                                            horizontalArrangement = Arrangement.SpaceBetween,
                                        ) {
                                            Text(
                                                text = label,
                                                style = MochiTheme.textStyles.footnote,
                                                color = MochiTheme.colorScheme.onSurface,
                                            )
                                            Text(
                                                text = String.format(java.util.Locale.US, "%.2f", value),
                                                style = MochiTheme.textStyles.footnote.emphasized(),
                                                color = MochiTheme.colorScheme.onSurfaceVariant,
                                            )
                                        }
                                        MochiProgressBar(progress = value.coerceIn(0f, 1f), modifier = Modifier.fillMaxWidth())
                                    }
                                }
                                if (personaView.summary.isNotBlank()) {
                                    MochiExpandableText(
                                        text = personaView.summary,
                                        initiallyExpanded = false,
                                        collapsedLines = 3,
                                        expandLabel = "展开",
                                        collapseLabel = "收起",
                                        style = MochiTheme.textStyles.footnote,
                                        color = MochiTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                if (personaView.quirks.isNotEmpty()) {
                                    Text("口头禅 / 怪癖", style = MochiTheme.textStyles.footnote.emphasized(), color = MochiTheme.colorScheme.onSurfaceVariant)
                                    MochiChipGroup(wrap = true, contentPadding = PaddingValues(0.dp)) {
                                        personaView.quirks.forEach { q -> MochiChip(label = q, selected = false, onClick = {}) }
                                    }
                                }
                                if (personaView.catchphrases.isNotEmpty()) {
                                    Text("口头禅", style = MochiTheme.textStyles.footnote.emphasized(), color = MochiTheme.colorScheme.onSurfaceVariant)
                                    MochiChipGroup(wrap = true, contentPadding = PaddingValues(0.dp)) {
                                        personaView.catchphrases.forEach { q -> MochiChip(label = q, selected = false, onClick = {}) }
                                    }
                                }
                                if (personaView.topics.isNotEmpty()) {
                                    Text("话题", style = MochiTheme.textStyles.footnote.emphasized(), color = MochiTheme.colorScheme.onSurfaceVariant)
                                    MochiChipGroup(wrap = true, contentPadding = PaddingValues(0.dp)) {
                                        personaView.topics.forEach { q -> MochiChip(label = q, selected = false, onClick = {}) }
                                    }
                                }
                                val stamp = selectedTask?.finishedAt ?: selectedTask?.createdAt ?: virtual.updatedAt
                                if (stamp > 0L) {
                                    Text(
                                        text = "更新时间 ${formatFullTime(stamp)}",
                                        style = MochiTheme.textStyles.footnote,
                                        color = MochiTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }
                }
                if (history.isNotEmpty()) {
                    item(key = "persona-history") {
                        MochiListSection(header = "蒸馏历史（${history.size}）") {
                            history.forEach { task ->
                                val isSelected = task.id == (selectedTask?.id)
                                val modeLabel = if (task.mode == "apply") "直接应用" else "预览"
                                MochiListRow(
                                    title = task.persona?.name?.takeIf { it.isNotBlank() } ?: "蒸馏结果",
                                    subtitle = "${formatRelativeTime(task.createdAt)} · 样本 ${task.messageCount} 条 · $modeLabel" +
                                        if (task.triggerSource == "auto") " · 自动" else "",
                                    leading = { MochiLucideIcon(if (task.triggerSource == "auto") "sparkles" else "history") },
                                    trailing = if (isSelected) {
                                        { MochiListStatusChip(text = "已选", containerColor = MochiTheme.colorScheme.primaryContainer, contentColor = MochiTheme.colorScheme.onPrimaryContainer) }
                                    } else null,
                                    status = {
                                        MochiListStatusChip(
                                            text = task.statusLabel,
                                            containerColor = when (task.status) {
                                                DistillationStatus.Succeeded -> MochiTheme.colorScheme.primaryContainer
                                                DistillationStatus.Failed -> MochiTheme.colorScheme.errorContainer
                                                else -> MochiTheme.colorScheme.secondaryContainer
                                            },
                                            contentColor = when (task.status) {
                                                DistillationStatus.Succeeded -> MochiTheme.colorScheme.onPrimaryContainer
                                                DistillationStatus.Failed -> MochiTheme.colorScheme.onErrorContainer
                                                else -> MochiTheme.colorScheme.onSecondaryContainer
                                            },
                                        )
                                    },
                                    onClick = { selectedDistillId = task.id },
                                )
                            }
                        }
                    }
                    item(key = "persona-history-detail") {
                        val task = selectedTask
                        if (task != null && task.status == DistillationStatus.Failed) {
                            MochiListSection(header = "选中结果") {
                                MochiListRow(
                                    title = "蒸馏失败",
                                    subtitle = task.errorCode?.let { "错误：$it" } ?: "模型未返回有效结果",
                                    leading = { MochiLucideIcon("circle-alert") },
                                )
                            }
                        }
                    }
                }
                if (distillError != null) {
                    item(key = "persona-error") {
                        MochiListSection(header = "任务状态") {
                            MochiListRow(
                                title = "蒸馏失败",
                                subtitle = distillError.orEmpty(),
                                leading = { MochiLucideIcon("circle-alert") },
                            )
                        }
                    }
                }
                item(key = "persona-actions") {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        MochiLoadingButton(
                            onClick = { startDistill() },
                            text = "立即蒸馏",
                            loading = distillBusy,
                            enabled = !distillBusy,
                        )
                        MochiButton(
                            onClick = { applyDistill(selectedTask) },
                            enabled = selectedTask?.status == DistillationStatus.Succeeded && !distillBusy,
                            style = MochiButtonStyle.Tonal,
                        ) {
                            Text("应用到人格")
                        }
                    }
                }
            }

            2 -> {
                item(key = "virtual-actas-pov-entry") {
                    MochiListSection {
                        MochiListRow(
                            title = "消息与会话",
                            subtitle = "以 ${virtual.name} 的身份查看会话与好友",
                            leading = { MochiLucideIcon("message-circle") },
                            chevron = true,
                            onClick = { nav.push(Routes.virtualActAs(virtual.id)) },
                        )
                    }
                }
                item(key = "virtual-actas-friends") {
                    MochiListSection(header = "好友列表（${virtualFriends.size}）") {
                        if (virtualFriends.isEmpty()) {
                            MochiListRow(
                                title = "还没有好友",
                                leading = { MochiLucideIcon("users-round") },
                            )
                        } else {
                            virtualFriends.forEach { friend ->
                                MochiListRow(
                                    title = friend.name,
                                    subtitle = friend.subtitle.ifBlank { null },
                                    leading = { MochiAvatarFor(friend.name, friend.avatarPath, 36.dp) },
                                    chevron = true,
                                    onClick = { openAsVirtual(friend) },
                                )
                            }
                        }
                    }
                }
                item(key = "virtual-actas-groups") {
                    MochiListSection(header = "群聊（${virtualGroups.size}）") {
                        if (virtualGroups.isEmpty()) {
                            MochiListRow(
                                title = if (virtualGroupsLoading) "正在加载群聊…" else "还没有群聊",
                                leading = { MochiLucideIcon("users-round") },
                            )
                        } else {
                            virtualGroups.forEach { conv ->
                                val group = groups.firstOrNull { it.id == conv.groupId || it.conversationId == conv.id }
                                val groupTitle = group?.name ?: conv.title.ifBlank { "群聊" }
                                val avatarMembers = group?.let {
                                    groupAvatarMembersOf(it, contacts, virtuals, profile.nickname, profile.avatarPath)
                                }.orEmpty()
                                MochiListRow(
                                    title = groupTitle,
                                    subtitle = "群聊",
                                    leading = { GroupAvatarFor(members = avatarMembers, size = 36.dp) },
                                    chevron = true,
                                    onClick = { openGroupAsVirtual(conv) },
                                )
                            }
                        }
                    }
                }
            }

            3 -> {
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
                    ) {
                        if (virtualFriends.isEmpty()) {
                            MochiListRow(
                                title = "还没有好友",
                                leading = { MochiLucideIcon("users-round") },
                            )
                        } else {
                            virtualFriends.forEach { friend ->
                                MochiListRow(
                                    title = friend.name,
                                    subtitle = friend.subtitle.ifBlank { "好友" },
                                    leading = { MochiAvatarFor(friend.name, friend.avatarPath, 36.dp) },
                                    chevron = true,
                                    onClick = { openAsVirtual(friend) },
                                )
                            }
                        }
                    }
                }
                item(key = "virtual-friend-requests") {
                    MochiListSection(
                        header = "好友申请",
                    ) {
                        if (incomingPending.isEmpty()) {
                            MochiListRow(
                                title = "暂无待处理的申请",
                                leading = { MochiLucideIcon("inbox") },
                            )
                        } else {
                            incomingPending.forEach { request ->
                                MochiListRow(
                                    title = request.name,
                                    subtitle = request.note.ifBlank { null },
                                    leading = { MochiAvatarFor(request.name, request.avatarUrl, 36.dp) },
                                    trailing = {
                                        Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                            MochiButton(
                                                onClick = {
                                                    scope.launch {
                                                        val result = graph.virtualSocial.respondRequest(request.id, true)
                                                        result.onSuccess {
                                                            graph.virtualSocial.refreshFriends(virtual.id)
                                                            graph.virtualSocial.refreshRequests(virtual.id)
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
                                                        result.onSuccess {
                                                            graph.virtualSocial.refreshRequests(virtual.id)
                                                            toast.show("已拒绝「${request.name}」的申请")
                                                        }.onFailure { toast.show(authErrorMessage(it)) }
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
                                subtitle = request.note.ifBlank { null },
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
                                subtitle = request.note.ifBlank { null },
                                leading = { MochiAvatarFor(request.name, request.avatarUrl, 36.dp) },
                                status = { MochiListStatusChip(text = request.status.label) },
                            )
                        }
                    }
                }
                item(key = "virtual-friend-add") {
                    MochiListSection(
                        header = "主动申请加好友",
                    ) {
                        MochiListTextFieldRow(
                            value = friendRequestName,
                            onValueChange = { friendRequestName = it.take(64) },
                            label = "好友 ID",
                            placeholder = "ZakID / 用户 ID / 昵称",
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
                }
                item(key = "virtual-friend-add-action") {
                    Box(Modifier.fillMaxWidth().padding(top = 10.dp), contentAlignment = Alignment.Center) {
                        MochiLoadingButton(
                            onClick = {
                                val target = friendRequestName.trim()
                                if (target.isEmpty() || sendingFriendRequest) return@MochiLoadingButton
                                sendingFriendRequest = true
                                scope.launch {
                                    val result = graph.virtualSocial.sendRequest(virtual.id, target, friendRequestNote)
                                    sendingFriendRequest = false
                                    result.onSuccess { request ->
                                        graph.virtualSocial.refreshRequests(virtual.id)
                                        graph.virtualSocial.refreshFriends(virtual.id)
                                        toast.show(
                                            if (request.status == FriendRequestStatus.Accepted) "已添加「${request.name}」为好友"
                                            else "已发送好友申请",
                                        )
                                        friendRequestName = ""
                                        friendRequestNote = ""
                                    }.onFailure { toast.show(authErrorMessage(it)) }
                                }
                            },
                            text = "发送申请",
                            loading = sendingFriendRequest,
                            enabled = friendRequestName.isNotBlank() && !sendingFriendRequest,
                        )
                    }
                }
            }

            4 -> {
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
                    MochiListSection(header = "记忆") {
                        MochiListInputRow(
                            title = "添加记忆",
                            value = "$totalMemories 条",
                            onConfirm = { content ->
                                scope.launch {
                                    runCatching { graph.virtualContacts.addMemory(virtual.id, content, MemorySource.Manual) }
                                        .onSuccess { toast.show("已添加记忆") }
                                        .onFailure { e -> toast.show("添加失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}") }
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
                        items = persistentListOf("全部", "手动", "代发", "AI 生成"),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (shownMemories.isEmpty()) {
                    item(key = "memory-empty") {
                        MochiEmptyState(
                            title = "没有记忆",
                            message = "手动添加，或通过代发 / AI 自动回复积累记忆。",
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
                                                runCatching { graph.virtualContacts.deleteMemory(memory.id) }
                                                    .onSuccess { toast.show("已删除记忆") }
                                                    .onFailure { e -> toast.show("删除失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}") }
                                            }
                                        },
                                    ),
                                ),
                            )
                        }
                    }
                }
            }

            5 -> {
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
                val sb = sandboxStatus
                item(key = "sandbox-section") {
                    MochiListSection(
                        header = "沙箱",
                        footer = "沙箱状态来自服务端 GET /virtual-contacts/{id}/sandbox；未配置沙箱运行时（SANDBOX_RUNNER=stub）会返回 sandbox_unavailable。",
                    ) {
                        MochiListRow(
                            title = "沙箱状态",
                            subtitle = sb?.let { "容器 ${it.containerName} / 空闲回收 ${it.idleTimeoutSeconds}s" }
                                ?: (sandboxError ?: "尚未获取"),
                            leading = { MochiLucideIcon("terminal") },
                            status = {
                                MochiListStatusChip(
                                    text = sb?.statusLabel ?: "未知",
                                    containerColor = if (sb?.status == "running") MochiTheme.colorScheme.primaryContainer else MochiTheme.colorScheme.secondaryContainer,
                                    contentColor = if (sb?.status == "running") MochiTheme.colorScheme.onPrimaryContainer else MochiTheme.colorScheme.onSecondaryContainer,
                                )
                            },
                        )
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
                            Text("打开沙箱")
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


/** 沙箱：真实服务端沙箱控制台（状态 / 启动 / 停止 / 重启 / exec / 日志）。 */
@Composable
fun VirtualSandboxScreen(virtualId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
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

    var status by remember(virtualId) { mutableStateOf<SandboxStatus?>(null) }
    var logs by remember(virtualId) { mutableStateOf<List<SandboxLog>>(emptyList()) }
    var execResult by remember(virtualId) { mutableStateOf<SandboxExecResult?>(null) }
    var command by rememberSaveable(virtualId) { mutableStateOf("") }
    var busy by remember { mutableStateOf(false) }
    var errorDialog by remember { mutableStateOf<String?>(null) }

    fun fail(error: Throwable) {
        errorDialog = (error as? ApiException)?.userMessage() ?: error.message ?: "沙箱操作失败"
    }

    fun refresh() {
        scope.launch {
            graph.virtualContacts.fetchSandbox(virtualId)
                .onSuccess { status = it }
                .onFailure { fail(it) }
            graph.virtualContacts.fetchSandboxLogs(virtualId)
                .onSuccess { logs = it }
        }
    }

    LaunchedEffect(virtualId) { refresh() }

    fun control(action: suspend () -> Result<SandboxStatus>) {
        if (busy) return
        busy = true
        scope.launch {
            action().onSuccess {
                busy = false
                status = it
                toast.show("沙箱状态：${it.statusLabel}")
                refresh()
            }.onFailure {
                busy = false
                fail(it)
            }
        }
    }

    fun exec() {
        val cmd = command.trim()
        if (cmd.isEmpty() || busy) return
        busy = true
        scope.launch {
            graph.virtualContacts.execSandbox(virtualId, cmd)
                .onSuccess {
                    busy = false
                    execResult = it
                    command = ""
                    graph.virtualContacts.fetchSandboxLogs(virtualId).onSuccess { list -> logs = list }
                    graph.virtualContacts.fetchSandbox(virtualId).onSuccess { st -> status = st }
                }
                .onFailure {
                    busy = false
                    fail(it)
                }
        }
    }

    val sb = status
    MochiLazyCompactTitleScaffold(
        title = "沙箱",
        subtitle = virtual.name,
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarButton(text = "刷新", onClick = { refresh() })
        },
    ) {
        item(key = "sandbox-status") {
            MochiListSection(
                header = "运行状态",
                footer = "容器只读根文件系统、非 root 用户在 /workspace 执行；单条命令超时上限 30 秒。",
            ) {
                MochiListRow(
                    title = "状态",
                    subtitle = sb?.let { "${it.containerName} / 空闲回收 ${it.idleTimeoutSeconds}s" } ?: "尚未获取",
                    leading = { MochiLucideIcon("terminal") },
                    status = {
                        MochiListStatusChip(
                            text = sb?.statusLabel ?: "未知",
                            containerColor = if (sb?.status == "running") MochiTheme.colorScheme.primaryContainer else MochiTheme.colorScheme.secondaryContainer,
                            contentColor = if (sb?.status == "running") MochiTheme.colorScheme.onPrimaryContainer else MochiTheme.colorScheme.onSecondaryContainer,
                        )
                    },
                )
                if (!sb?.stopReason.isNullOrBlank()) {
                    MochiListRow(title = "停止原因", value = sb?.stopReason.orEmpty())
                }
            }
        }
        item(key = "sandbox-controls") {
            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally),
            ) {
                MochiButton(
                    onClick = { control { graph.virtualContacts.startSandbox(virtualId) } },
                    enabled = !busy,
                ) {
                    Text("启动")
                }
                MochiButton(
                    onClick = { control { graph.virtualContacts.stopSandbox(virtualId) } },
                    enabled = !busy,
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text("停止")
                }
                MochiButton(
                    onClick = { control { graph.virtualContacts.restartSandbox(virtualId) } },
                    enabled = !busy,
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text("重启")
                }
            }
        }
        item(key = "sandbox-exec") {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                MochiTextField(
                    value = command,
                    onValueChange = { command = it.take(2000) },
                    placeholder = "在沙箱内执行命令，例如 id && ls -la /workspace",
                    leading = { MochiLucideIcon("square-terminal", size = 20.dp) },
                    modifier = Modifier.fillMaxWidth(),
                )
                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                    MochiLoadingButton(
                        onClick = { exec() },
                        text = "执行命令",
                        loading = busy,
                        enabled = command.isNotBlank() && !busy,
                    )
                }
            }
        }
        execResult?.let { result ->
            item(key = "sandbox-exec-result") {
                MochiListSection(
                    header = "执行结果",
                    footer = "exit=${result.exitCode} / ${result.durationMs}ms" +
                        (if (result.timedOut) " / 超时" else "") +
                        (if (result.truncated) " / 输出已截断" else ""),
                ) {
                    MochiLogView(
                        lines = buildList {
                            if (result.stdout.isNotBlank()) addAll(result.stdout.trimEnd().lines())
                            if (result.stderr.isNotBlank()) addAll(result.stderr.trimEnd().lines().map { "[stderr] $it" })
                            if (isEmpty()) add("(无输出)")
                        }.toImmutableList(),
                        modifier = Modifier.fillMaxWidth().height(160.dp),
                    )
                }
            }
        }
        item(key = "sandbox-logs") {
            MochiListSection(header = "沙箱日志", footer = "GET /virtual-contacts/{id}/sandbox/logs") {
                if (logs.isEmpty()) {
                    MochiEmptyState(
                        title = "暂无沙箱日志",
                        message = "启动沙箱或执行命令后，stdout / stderr / exec 记录会显示在这里。",
                        icon = { MochiLucideIcon("scroll-text", size = 44.dp) },
                    )
                } else {
                    MochiLogView(
                        lines = logs.map { log ->
                            val exit = log.exitCode?.let { " (exit=$it)" }.orEmpty()
                            "${formatLogTime(log.createdAt)} [${log.stream}] ${log.content.trimEnd()}$exit"
                        }.toImmutableList(),
                        followTail = true,
                        modifier = Modifier.fillMaxWidth().height(220.dp),
                    )
                }
            }
        }
        item(key = "sandbox-hint") {
            MochiListSection(footer = "服务端 SANDBOX_RUNNER=stub 时，启动 / exec 会返回 503 sandbox_unavailable，界面会给出明确错误提示。") {
                MochiListRow(
                    title = "当前联系人",
                    value = virtual.name,
                    leading = { MochiLucideIcon("user-round") },
                )
            }
        }
    }

    MochiDialog(
        visible = errorDialog != null,
        onDismissRequest = { errorDialog = null },
        title = "沙箱操作失败",
        message = errorDialog.orEmpty(),
        actions = persistentListOf(
            MochiDialogAction("知道了", MochiDialogActionRole.Cancel) { errorDialog = null },
        ),
    )
}
