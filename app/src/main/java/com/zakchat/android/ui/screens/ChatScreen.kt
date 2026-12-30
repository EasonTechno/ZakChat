package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.ChatRecord
import com.zakchat.android.data.model.ChatRecordCodec
import com.zakchat.android.data.model.ChatRecordEntry
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.MessageStatus
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalBrowser
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.GroupAvatarFor
import com.zakchat.android.ui.glue.GroupAvatarMember
import com.zakchat.android.ui.glue.GroupMemberInfo
import com.zakchat.android.ui.glue.GroupMemberRole
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.launchRequest
import com.zakchat.android.ui.glue.MediaImage
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.attachmentLabel
import com.zakchat.android.ui.glue.formatBytes
import com.zakchat.android.ui.glue.formatDuration
import com.zakchat.android.ui.glue.formatFullTime
import com.zakchat.android.ui.glue.formatGroupStamp
import com.zakchat.android.ui.glue.groupAvatarMembersOf
import com.zakchat.android.ui.glue.groupMembersOf
import com.zakchat.android.ui.glue.hostOf
import com.zakchat.android.ui.glue.messagePreviewText
import com.zakchat.android.ui.glue.senderNameOf
import com.zakchat.android.ui.glue.shouldShowTimeStamp
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiBottomToolbar
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiCarousel
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiCheckbox
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiComposerBar
import ui.feice.mochi.basic.MochiComposerIconButton
import ui.feice.mochi.basic.MochiComposerReplyBanner
import ui.feice.mochi.basic.MochiContextMenu
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiIconButton
import ui.feice.mochi.basic.MochiItem
import ui.feice.mochi.basic.MochiLightbox
import ui.feice.mochi.basic.MochiLightboxState
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiMessageBubble
import ui.feice.mochi.basic.MochiMessageBubbleDefaults
import ui.feice.mochi.basic.MochiMessagePosition
import ui.feice.mochi.basic.MochiMessageRow
import ui.feice.mochi.basic.MochiRemovableChip
import ui.feice.mochi.basic.MochiSearchBar
import ui.feice.mochi.basic.MochiSelectionToolbar
import ui.feice.mochi.basic.MochiShareAction
import ui.feice.mochi.basic.MochiShareContact
import ui.feice.mochi.basic.MochiSharePreview
import ui.feice.mochi.basic.MochiShareSheet
import ui.feice.mochi.basic.MochiShareSheetDefaults
import ui.feice.mochi.basic.MochiShareTarget
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiWebPreviewCard
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiLightboxSource
import ui.feice.mochi.basic.mochiSheetBackdrop
import ui.feice.mochi.basic.rememberMochiLightboxState
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.effect.content.MochiExpandableText
import ui.feice.mochi.effect.content.MochiMarqueeText
import ui.feice.mochi.effect.content.mochiBounce
import ui.feice.mochi.effect.glass.LocalMochiBackdrop
import ui.feice.mochi.effect.glass.mochiBackdropSource
import ui.feice.mochi.effect.glass.rememberMochiBackdrop
import com.zakchat.android.ui.icons.SfIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListIconTile
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.withMochiItemAnimation
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.navigation.MochiTitleBar
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.LocalContentColor
import ui.feice.mochi.theme.MochiDefaults
import ui.feice.mochi.theme.MochiGraphics
import ui.feice.mochi.theme.MochiGraphicsLevel
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

private fun highlightMentions(text: String, mentions: List<String>, color: Color): AnnotatedString {
    val names = (mentions + Regex("@([\\p{L}\\p{N}_]+)").findAll(text).map { it.groupValues[1] })
        .filter { it.isNotBlank() }
        .distinct()
    if (names.isEmpty()) return AnnotatedString(text)
    val ranges = mutableListOf<Pair<Int, Int>>()
    names.forEach { name ->
        val token = "@$name"
        var from = 0
        while (true) {
            val at = text.indexOf(token, from)
            if (at < 0) break
            ranges += at to (at + token.length)
            from = at + token.length
        }
    }
    if (ranges.isEmpty()) return AnnotatedString(text)
    return buildAnnotatedString {
        append(text)
        ranges.forEach { (startIdx, endIdx) ->
            addStyle(SpanStyle(color = color, fontWeight = FontWeight.SemiBold), startIdx, endIdx)
        }
    }
}

/**
 * 单聊 / 群聊共用页面。
 * 对照官方 ComposerBarPage / MessageBubbleDemo / ShareSheetPage：
 * MochiComposerBar（附件 tray 用 MochiListSection + MochiListRow，系统 Photo Picker/相机/文件选择器）、
 * MochiMessageRow + MochiMessageBubble + MochiContextMenu、多图 MochiCarousel + MochiLightbox、转发 MochiShareSheet。
 */
private enum class BatchMode { Merge, OneByOne }

@Composable
fun ChatScreen(conversationId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val clipboard = LocalClipboardManager.current
    val scope = rememberCoroutineScope()

    val conversations by graph.chat.conversations.collectAsState()
    val allMessages by graph.chat.messages.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val groups by graph.groups.groups.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val settings by graph.settings.settings.collectAsState()
    val draftMap by graph.chatDrafts.attachments.collectAsState()

    val conversation = conversations.firstOrNull { it.id == conversationId }
    if (conversation == null) {
        MochiLazyCompactTitleScaffold(title = "会话", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "会话不存在",
                    message = "它可能已被删除。",
                    icon = { SfIcon("message-circle-off", size = 48.dp) },
                )
            }
        }
        return
    }

    val group = if (conversation.kind == ConversationKind.Group) groups.firstOrNull { it.id == conversation.groupId } else null
    LaunchedEffect(conversation.kind, conversation.groupId, group == null) {
        if (conversation.kind == ConversationKind.Group && group == null) runCatching { graph.groups.refresh() }
    }
    val virtual = if (conversation.kind == ConversationKind.Virtual) virtuals.firstOrNull { it.id == conversation.peerId } else null
    val contact = if (conversation.kind == ConversationKind.Direct) contacts.firstOrNull { it.id == conversation.peerId } else null
    val impersonator = remember(conversation.impersonatorId, virtuals) {
        conversation.impersonatorId?.let { id -> virtuals.firstOrNull { it.id == id } }
    }

    fun conversationLabel(conv: Conversation): Pair<String, String?> {
        val label = when (conv.kind) {
            ConversationKind.Group -> groups.firstOrNull { it.id == conv.groupId }?.name ?: conv.title
            ConversationKind.Virtual -> virtuals.firstOrNull { it.id == conv.peerId }?.name ?: conv.title
            ConversationKind.Direct -> contacts.firstOrNull { it.id == conv.peerId }?.name ?: conv.title
        }.ifBlank { "未命名会话" }
        val avatar = when (conv.kind) {
            ConversationKind.Group -> null
            ConversationKind.Virtual -> virtuals.firstOrNull { it.id == conv.peerId }?.avatarPath ?: conv.avatarPath
            ConversationKind.Direct -> contacts.firstOrNull { it.id == conv.peerId }?.avatarPath ?: conv.avatarPath
        }
        return label to avatar
    }

    val title = conversationLabel(conversation).first
    val members: List<GroupMemberInfo> = remember(group, contacts, virtuals, profile) {
        group?.let { groupMembersOf(it, contacts, virtuals, profile.nickname, profile.avatarPath) }.orEmpty()
    }
    val memberById = remember(members) { members.associateBy { it.id } }
    val groupDissolved = group?.dissolved == true
    val messages = remember(allMessages, conversationId) { allMessages.filter { it.conversationId == conversationId } }
    val attachments = draftMap[conversationId].orEmpty()
    val imageMap = remember(messages) {
        messages.flatMap { it.attachments }.filter { it.isImage }.associateBy { it.path }
    }
    val imageIndexMap = remember(messages) {
        val all = messages.flatMap { it.attachments }.filter { it.isImage }.distinctBy { it.path }
        all.mapIndexed { index, att -> att.path to (index + 1 to all.size) }.toMap()
    }
    val peerNote = (contact?.note ?: virtual?.note).orEmpty()
    val peerAvatar = when (conversation.kind) {
        ConversationKind.Group -> null
        ConversationKind.Virtual -> virtual?.avatarPath ?: conversation.avatarPath
        ConversationKind.Direct -> contact?.avatarPath ?: conversation.avatarPath
    }
    val subtitle = when {
        conversation.kind == ConversationKind.Group -> if (groupDissolved) "${members.size} 人 · 已解散" else "${members.size} 人 · 群聊"
        else -> peerNote.ifBlank { "好友" }
    }
    val groupAvatarMembers = remember(members, group) {
        members.map { GroupAvatarMember(it.name, it.avatarPath) }
            .ifEmpty { listOfNotNull(group?.name?.let { GroupAvatarMember(it) }) }
    }

    var draft by rememberSaveable(conversationId) { mutableStateOf(conversation.draft) }
    var trayExpanded by rememberSaveable(conversationId) { mutableStateOf(false) }
    var replyToId by rememberSaveable(conversationId) { mutableStateOf<String?>(null) }
    val mentionNames = remember(conversationId) { mutableStateListOf<String>() }
    var composerHeightPx by remember { mutableIntStateOf(0) }
    val density = LocalDensity.current
    val composerHeightDp = with(density) { composerHeightPx.toDp() }

    val listState = rememberLazyListState()
    // 仅当真机液态玻璃生效时才录制 backdrop：单个内容来源同时供输入栏玻璃与图片预览取样，
    // 避免 0.1.3 外层 scaffold + 内层 scaffold 双重整页录制导致首帧卡顿/白屏；
    // 模拟器 / 软件 GPU / 关闭液态玻璃时走纯实色背景，零离屏录制。
    val glassActive = settings.liquidGlass && MochiGraphics.level >= MochiGraphicsLevel.High
    val backdrop = rememberMochiBackdrop()
    val lightbox = rememberMochiLightboxState()
    val mentionSheet = rememberMochiSheetState()
    val emojiSheet = rememberMochiSheetState()
    val shareSheet = rememberMochiSheetState()
    val shareOptionsSheet = rememberMochiSheetState()
    var emojiPackIndex by remember { mutableIntStateOf(0) }
    val context = LocalContext.current
    val browser = LocalBrowser.current
    val favoriteIds by graph.favorites.ids.collectAsState()
    var forwardMessage by remember { mutableStateOf<Message?>(null) }
    var selectionMode by remember(conversationId) { mutableStateOf(false) }
    val selectedIds = remember(conversationId) { mutableStateListOf<String>() }
    val photoViewer = rememberMochiSheetState()
    var viewerPhotos by remember { mutableStateOf<List<Attachment>>(emptyList()) }
    val recordSheet = rememberMochiSheetState()
    var recordView by remember { mutableStateOf<ChatRecord?>(null) }
    val batchShareSheet = rememberMochiSheetState()
    var batchMode by remember { mutableStateOf<BatchMode?>(null) }
    val ownedVirtualIds = remember(virtuals) { virtuals.map { it.id }.toSet() }
    fun enterSelection(id: String? = null) {
        selectionMode = true
        selectedIds.clear()
        if (id != null) selectedIds.add(id)
        trayExpanded = false
    }
    fun exitSelection() {
        selectionMode = false
        selectedIds.clear()
    }
    fun toggleSelect(id: String) {
        if (id in selectedIds) selectedIds.remove(id) else selectedIds.add(id)
    }
    val selectedMessages = messages.filter { it.id in selectedIds }.sortedBy { it.createdAt }
    fun recordSender(message: Message): String = if (message.outgoing) "我" else message.senderName.ifBlank { title }
    fun recordText(message: Message): String = when (message.kind) {
        MessageKind.Image -> if (message.attachments.size > 1) "[图片 ×${message.attachments.size}]" else "[图片]"
        MessageKind.File -> "[文件] ${message.attachments.firstOrNull()?.name.orEmpty()}".trim()
        MessageKind.Voice -> "[语音]"
        MessageKind.System -> message.text
        MessageKind.Text -> message.text
    }
    fun buildChatRecord(list: List<Message>): ChatRecord {
        val entries = list.filter { !it.deleted && it.kind != MessageKind.System }.map { msg ->
            ChatRecordEntry(
                sender = recordSender(msg),
                text = recordText(msg),
                createdAt = msg.createdAt,
                outgoing = msg.outgoing,
                kind = msg.kind.name.lowercase(),
            )
        }.ifEmpty {
            list.map { msg -> ChatRecordEntry(recordSender(msg), recordText(msg), msg.createdAt, msg.outgoing, msg.kind.name.lowercase()) }
        }
        return ChatRecord(title = "${title}的聊天记录", createdAt = System.currentTimeMillis(), entries = entries)
    }
    suspend fun forwardSelectedTo(target: Conversation, targetTitle: String) {
        val mode = batchMode ?: return
        val list = selectedMessages
        if (list.isEmpty()) return
        when (mode) {
            BatchMode.Merge -> {
                val record = buildChatRecord(list)
                graph.chat.sendMessage(
                    conversationId = target.id,
                    senderId = profile.id.ifBlank { ME_ID },
                    senderName = profile.nickname.ifBlank { "我" },
                    outgoing = true,
                    kind = MessageKind.Text,
                    text = ChatRecordCodec.encode(record),
                )
            }
            BatchMode.OneByOne -> {
                list.forEach { msg ->
                    if (msg.kind == MessageKind.System || msg.isLocalPending) return@forEach
                    graph.chat.sendMessage(
                        conversationId = target.id,
                        senderId = profile.id.ifBlank { ME_ID },
                        senderName = profile.nickname.ifBlank { "我" },
                        outgoing = true,
                        kind = msg.kind,
                        text = msg.text,
                        attachments = msg.attachments,
                    )
                }
            }
        }
        toast.show("已转发到「$targetTitle」")
        batchShareSheet.hide()
        batchMode = null
        exitSelection()
    }
    val replyTo = replyToId?.let { id -> messages.firstOrNull { it.id == id } }
    val openPeerProfile: () -> Unit = {
        when (conversation.kind) {
            ConversationKind.Virtual -> virtual?.let { nav.push(Routes.virtualProfile(it.id)) }
            ConversationKind.Direct -> contact?.let { nav.push(Routes.contact(it.id)) }
            ConversationKind.Group -> group?.let { nav.push(Routes.groupSettings(it.id)) }
        }
    }

    val mentionMatch = remember(draft) { Regex("@([\\p{L}\\p{N}_]*)$").find(draft) }
    val mentionQuery = mentionMatch?.groupValues?.getOrNull(1).orEmpty()
    val mentionActive = group != null && impersonator == null && mentionMatch != null
    val mentionCandidates = remember(members) {
        members.filter { !it.isMe && it.name != "已注销成员" }
    }
    val mentionSuggestions = if (mentionActive) {
        mentionCandidates.filter { it.name.contains(mentionQuery, ignoreCase = true) && it.name !in mentionNames }
    } else {
        emptyList()
    }

    fun applyMention(name: String) {
        val match = Regex("@([\\p{L}\\p{N}_]*)$").find(draft)
        draft = if (match != null) {
            draft.substring(0, match.range.first) + "@$name "
        } else {
            val prefix = if (draft.isNotEmpty() && !draft.endsWith(" ") && !draft.endsWith("\n")) "$draft " else draft
            "$prefix@$name "
        }
        if (name !in mentionNames) mentionNames.add(name)
    }

    fun importPicked(uris: List<Uri>) {
        if (uris.isEmpty()) return
        trayExpanded = false
        scope.launch {
            val imported = uris.mapNotNull { uri -> runCatching { graph.media.importImage(uri, 2048) }.getOrNull() }
            if (imported.isNotEmpty()) graph.chatDrafts.add(conversationId, imported)
            val failed = uris.size - imported.size
            if (failed > 0) toast.show("有 $failed 张图片读取失败")
        }
    }

    val pickMultipleLauncher = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(9)) { uris: List<Uri> ->
        importPicked(uris)
    }

    val pickSingleLauncher = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) importPicked(listOf(uri))
    }

    var pendingCameraUri by remember { mutableStateOf<Uri?>(null) }
    val takePictureLauncher = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { success ->
        val uri = pendingCameraUri
        pendingCameraUri = null
        if (success && uri != null) importPicked(listOf(uri))
    }

    val pickFileLauncher = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) {
            trayExpanded = false
            scope.launch {
                val imported = graph.media.importFile(uri)
                if (imported != null) graph.chatDrafts.add(conversationId, listOf(imported)) else toast.show("无法读取文件")
            }
        }
    }

    fun sendDraft() {
        if (groupDissolved) return
        val text = draft.trim()
        val pending = attachments
        if (text.isEmpty() && pending.isEmpty()) return
        val reply = replyTo
        val activeMentions = mentionNames.filter { text.contains("@$it") }.mapNotNull { name ->
            members.firstOrNull { it.name == name }?.id
                ?: contacts.firstOrNull { it.name == name }?.id
                ?: virtuals.firstOrNull { it.name == name }?.id
        }
        val kind = when {
            pending.any { it.isImage } -> MessageKind.Image
            pending.any { it.isAudio } -> MessageKind.Voice
            pending.isNotEmpty() -> MessageKind.File
            else -> MessageKind.Text
        }
        // 普通会话以当前账号发送；代发视角（impersonatorId）以联系人身份经服务端 impersonation 接口落库（含群聊与图片/文件）
        val senderId = impersonator?.id ?: profile.id.ifBlank { ME_ID }
        val senderName = impersonator?.name ?: profile.nickname.ifBlank { "我" }
        scope.launch {
            runCatching {
                graph.chat.sendMessage(
                    conversationId = conversationId,
                    senderId = senderId,
                    senderName = senderName,
                    outgoing = true,
                    kind = kind,
                    text = text,
                    attachments = pending,
                    replyToId = reply?.id,
                    autoReply = false,
                    impersonation = impersonator != null,
                    mentions = if (impersonator == null) activeMentions else emptyList(),
                )
            }.onSuccess {
                draft = ""
                replyToId = null
                mentionNames.clear()
                graph.chatDrafts.clear(conversationId)
                graph.chat.setDraft(conversationId, "")
            }.onFailure { error ->
                toast.show("发送失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
            }
        }
    }

    var syncFailed by remember(conversationId) { mutableStateOf(false) }
    var syncAttempt by remember(conversationId) { mutableIntStateOf(0) }
    LaunchedEffect(conversationId, syncAttempt) {
        // 首屏始终先渲染本地缓存（空态也立刻出现）；远端历史异步补齐，失败快速返回并可点击重试。
        syncFailed = false
        if (conversation.impersonatorId == null || conversation.povServerId != null) {
            syncFailed = graph.chat.pullMessages(conversationId, 50).isFailure
        }
    }
    LaunchedEffect(draft) { graph.chat.setDraft(conversationId, draft) }
    LaunchedEffect(conversationId, conversation.unreadCount, messages.size) {
        if (conversation.unreadCount > 0) graph.chat.markRead(conversationId)
    }
    LaunchedEffect(messages.size, conversationId) {
        if (messages.isNotEmpty()) listState.animateScrollToItem(0)
    }

    Box(Modifier.fillMaxSize()) {
        // 注意：开启液态玻璃时，根节点的 mochiSheetBackdrop 与本页内容 backdrop 叠加会让整页在转场后
        // 变成白屏不可见（0.1.3 真机白屏根因），因此玻璃路径下只保留面板遮罩、不挂整页缩放退后背景。
        Box(
            Modifier
                .fillMaxSize()
                .background(MochiDefaults.groupedBackground())
                .then(if (glassActive) Modifier else Modifier.mochiSheetBackdrop(shareSheet)),
        ) {
            // 内容区只录制一份 backdrop（标题栏 + 消息列表），输入栏玻璃与图片预览共用；
            // 标题栏按钮不采样自身所在图层，沿实色回退，杜绝 0.1.2 的自引用 RenderNode 递归。
            Box(Modifier.fillMaxSize().then(if (glassActive) Modifier.mochiBackdropSource(backdrop) else Modifier)) {
            Column(Modifier.fillMaxSize()) {
                if (selectionMode) {
                    val allSelected = messages.isNotEmpty() && messages.all { it.id in selectedIds }
                    // 多选工具栏位于页面顶部，需避开状态栏（时间/电量/挖孔）；背景延伸到状态栏区域保持 edge-to-edge 一致
                    Box(Modifier.fillMaxWidth().background(MochiDefaults.groupedBackground())) {
                        MochiSelectionToolbar(
                            title = "已选 ${selectedIds.size} 条",
                            modifier = Modifier.fillMaxWidth().statusBarsPadding(),
                            windowInsets = WindowInsets(0),
                            leading = {
                                MochiBarIconButton(onClick = { exitSelection() }) {
                                    SfIcon("x", contentDescription = "退出多选")
                                }
                            },
                            trailing = {
                                MochiBarButton(
                                    text = if (allSelected) "取消全选" else "全选",
                                    onClick = {
                                        if (allSelected) {
                                            selectedIds.clear()
                                        } else {
                                            selectedIds.clear()
                                            selectedIds.addAll(messages.filter { it.kind != MessageKind.System }.map { it.id })
                                        }
                                    },
                                )
                            },
                        )
                    }
                } else {
                    MochiTitleBar(
                        title = title,
                        subtitle = subtitle,
                        navigationIcon = {
                            // 圆形返回按钮与头像之间留 10dp 间距，头像统一使用圆形 MochiAvatar / 群聊 MochiAvatarGroup
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                MochiBackButton()
                                if (conversation.kind == ConversationKind.Group) {
                                    MochiButton(
                                        onClick = openPeerProfile,
                                        style = MochiButtonStyle.Text,
                                        minHeight = 44.dp,
                                        contentPadding = PaddingValues(horizontal = 2.dp, vertical = 0.dp),
                                    ) {
                                        GroupAvatarFor(
                                            members = groupAvatarMembers,
                                            size = 36.dp,
                                            borderColor = MochiDefaults.groupedBackground(),
                                        )
                                    }
                                } else {
                                    ChatHeaderAvatar(
                                        name = title,
                                        avatarPath = peerAvatar,
                                        onTap = openPeerProfile,
                                    )
                                }
                            }
                        },
                        actions = {
                            MochiBarIconButton(onClick = { enterSelection() }) {
                                SfIcon("list-checks", contentDescription = "多选")
                            }
                            if (conversation.kind == ConversationKind.Group) {
                                MochiBarIconButton(onClick = { nav.push(Routes.groupSettings(conversation.groupId ?: group?.id ?: "")) }) {
                                    SfIcon("settings-2", contentDescription = "群设置")
                                }
                            } else {
                                MochiBarIconButton(onClick = openPeerProfile) {
                                    SfIcon("info", contentDescription = "资料")
                                }
                            }
                        },
                    )
                }
                if (group != null && (group.announcement.isNotBlank() || group.dissolved)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 12.dp, vertical = 4.dp)
                            .clip(MochiRoundedRectangle(14.dp))
                            .background(
                                if (group.dissolved) MochiTheme.colorScheme.errorContainer else MochiTheme.colorScheme.secondaryContainer,
                            )
                            .clickable { nav.push(Routes.groupSettings(group.id)) }
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        val bannerColor = if (group.dissolved) MochiTheme.colorScheme.onErrorContainer else MochiTheme.colorScheme.onSecondaryContainer
                        SfIcon(if (group.dissolved) "circle-alert" else "megaphone", size = 18.dp, tint = bannerColor)
                        if (group.dissolved) {
                            Text(
                                text = "群聊已解散 · 历史记录只读",
                                style = MochiTheme.textStyles.footnote.emphasized(),
                                color = bannerColor,
                                modifier = Modifier.weight(1f),
                            )
                        } else {
                            MochiMarqueeText(
                                text = "群公告 / ${group.announcement.replace('\n', ' ')}",
                                modifier = Modifier.weight(1f),
                                color = bannerColor,
                                style = MochiTheme.textStyles.footnote,
                            )
                        }
                    }
                }
                if (syncFailed) {
                    Box(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        MochiListStatusChip(
                            text = "消息同步失败，点击重试",
                            containerColor = MochiTheme.colorScheme.errorContainer,
                            contentColor = MochiTheme.colorScheme.onErrorContainer,
                            modifier = Modifier.clickable { syncAttempt++ },
                        )
                    }
                }
                if (messages.isEmpty()) {
                    Box(
                        modifier = Modifier.fillMaxWidth().weight(1f),
                        contentAlignment = Alignment.Center,
                    ) {
                        MochiEmptyState(
                            title = "还没有消息",
                            message = when {
                                group != null && impersonator != null -> "在群里发第一条消息。"
                                group != null -> "在群里发第一条消息，@ 成员可提及。"
                                else -> "发一条消息开始聊天。"
                            },
                            icon = {
                                SfIcon(
                                    if (group != null) "users-round" else "message-circle",
                                    size = 48.dp,
                                )
                            },
                        )
                    }
                } else {
                    val lastOutgoingId = remember(messages) { messages.lastOrNull { it.outgoing }?.id }
                    LazyColumn(
                        state = listState,
                        reverseLayout = true,
                        modifier = Modifier.fillMaxSize().weight(1f),
                        contentPadding = PaddingValues(
                            start = 10.dp,
                            end = 10.dp,
                            top = 12.dp,
                            bottom = (composerHeightDp + 12.dp).coerceAtLeast(72.dp),
                        ),
                    ) {
                        with(withMochiItemAnimation()) {
                            items(
                                count = messages.size,
                                key = { reverseIndex -> messages[messages.lastIndex - reverseIndex].id },
                            ) { reverseIndex ->
                                val index = messages.lastIndex - reverseIndex
                                val message = messages[index]
                                val previous = messages.getOrNull(index - 1)
                                val next = messages.getOrNull(index + 1)
                                val showStamp = shouldShowTimeStamp(previous?.createdAt, message.createdAt)
                                val joinsPrevious = previous != null &&
                                    previous.kind != MessageKind.System &&
                                    previous.senderId == message.senderId &&
                                    previous.outgoing == message.outgoing &&
                                    message.createdAt - previous.createdAt < 3 * 60_000L
                                val joinsNext = next != null &&
                                    next.kind != MessageKind.System &&
                                    next.senderId == message.senderId &&
                                    next.outgoing == message.outgoing &&
                                    next.createdAt - message.createdAt < 3 * 60_000L
                                val position = MochiMessagePosition.of(joinsPrevious = joinsPrevious, joinsNext = joinsNext)

                                Column(
                                    Modifier
                                        .fillMaxWidth()
                                        .background(
                                            if (selectionMode && message.id in selectedIds) MochiTheme.colorScheme.primary.copy(alpha = 0.08f)
                                            else Color.Transparent,
                                        ),
                                    horizontalAlignment = Alignment.CenterHorizontally,
                                ) {
                                    if (showStamp) {
                                        Text(
                                            text = formatGroupStamp(message.createdAt),
                                            style = MochiTheme.textStyles.footnote,
                                            color = MochiTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.padding(top = 10.dp, bottom = 6.dp),
                                        )
                                    }
                                    if (message.kind == MessageKind.System) {
                                        MochiListStatusChip(
                                            text = message.text,
                                            modifier = Modifier.padding(horizontal = 24.dp, vertical = 6.dp),
                                            containerColor = MochiTheme.colorScheme.surfaceContainerHigh,
                                            contentColor = MochiTheme.colorScheme.onSurfaceVariant,
                                        )
                                    } else {
                                        val senderInfo = memberById[message.senderId]
                                        MessageBubbleBlock(
                                            message = message,
                                            position = position,
                                            isLastOutgoing = message.id == lastOutgoingId,
                                            showSender = group != null && !message.outgoing && (position == MochiMessagePosition.Single || position == MochiMessagePosition.First),
                                            senderAvatarPath = senderInfo?.avatarPath,
                                            senderRole = senderInfo?.role,
                                            highlightMentionsInText = group != null,
                                            graph = graph,
                                            lightbox = lightbox,
                                            selectionMode = selectionMode,
                                            selected = message.id in selectedIds,
                                            onToggleSelect = { toggleSelect(message.id) },
                                            onEnterSelection = { enterSelection(message.id) },
                                            onOpenRecord = { record ->
                                                recordView = record
                                                recordSheet.show()
                                            },
                                            onOpenStack = { photos ->
                                                viewerPhotos = photos
                                                photoViewer.show()
                                            },
                                            canRecall = run {
                                                val nowMs = System.currentTimeMillis()
                                                val virtualOwned = message.senderId in ownedVirtualIds &&
                                                    message.source in setOf("ai", "impersonation")
                                                val callerInConversation = conversation.impersonatorId == null ||
                                                    conversation.kind == ConversationKind.Group ||
                                                    conversation.peerId == profile.id.ifBlank { ME_ID }
                                                if (virtualOwned) {
                                                    callerInConversation
                                                } else {
                                                    message.outgoing && message.source == "user" &&
                                                        nowMs >= message.createdAt &&
                                                        nowMs - message.createdAt <= 120_000L
                                                }
                                            },
                                            onReply = { replyToId = it.id },
                                            onForward = {
                                                forwardMessage = it
                                                shareSheet.show()
                                            },
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }
            }
            if (selectionMode) {
                Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth()) {
                    MochiBottomToolbar(modifier = Modifier.fillMaxWidth()) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 4.dp),
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            val actionModifier = Modifier.weight(1f)
                            val actionPadding = PaddingValues(horizontal = 2.dp, vertical = 0.dp)
                            MochiButton(
                                onClick = {
                                    batchMode = BatchMode.Merge
                                    batchShareSheet.show()
                                },
                                enabled = selectedMessages.isNotEmpty(),
                                style = MochiButtonStyle.Tonal,
                                minHeight = 42.dp,
                                contentPadding = actionPadding,
                                modifier = actionModifier,
                            ) { Text("合并转发", style = MochiTheme.textStyles.footnote, maxLines = 1) }
                            MochiButton(
                                onClick = {
                                    batchMode = BatchMode.OneByOne
                                    batchShareSheet.show()
                                },
                                enabled = selectedMessages.isNotEmpty(),
                                style = MochiButtonStyle.Tonal,
                                minHeight = 42.dp,
                                contentPadding = actionPadding,
                                modifier = actionModifier,
                            ) { Text("逐条转发", style = MochiTheme.textStyles.footnote, maxLines = 1) }
                            MochiButton(
                                onClick = {
                                    val text = selectedMessages.joinToString("\n") { "${recordSender(it)}：${recordText(it)}" }
                                    clipboard.setText(AnnotatedString(text))
                                    toast.show("已复制")
                                },
                                enabled = selectedMessages.isNotEmpty(),
                                style = MochiButtonStyle.Tonal,
                                minHeight = 42.dp,
                                contentPadding = actionPadding,
                                modifier = actionModifier,
                            ) { Text("复制", style = MochiTheme.textStyles.footnote, maxLines = 1) }
                            MochiButton(
                                onClick = {
                                    selectedMessages.forEach { graph.favorites.add("message:${it.id}") }
                                    toast.show("已收藏")
                                },
                                enabled = selectedMessages.isNotEmpty(),
                                style = MochiButtonStyle.Tonal,
                                minHeight = 42.dp,
                                contentPadding = actionPadding,
                                modifier = actionModifier,
                            ) { Text("收藏", style = MochiTheme.textStyles.footnote, maxLines = 1) }
                            MochiButton(
                                onClick = {
                                    scope.launch {
                                        var failed = 0
                                        var lastError: Throwable? = null
                                        val ids = selectedIds.toList()
                                        ids.forEach { id ->
                                            runCatching { graph.chat.deleteMessage(id) }.onFailure { e ->
                                                failed += 1
                                                lastError = e
                                            }
                                        }
                                        selectedIds.clear()
                                        if (failed > 0) {
                                            val msg = (lastError as? ApiException)?.userMessage() ?: lastError?.message ?: "未知错误"
                                            toast.show("有 $failed 条删除失败：$msg")
                                        } else {
                                            toast.show("已删除")
                                            exitSelection()
                                        }
                                    }
                                },
                                enabled = selectedMessages.isNotEmpty(),
                                style = MochiButtonStyle.Tonal,
                                minHeight = 42.dp,
                                contentPadding = actionPadding,
                                modifier = actionModifier,
                            ) { Text("删除", style = MochiTheme.textStyles.footnote, maxLines = 1) }
                        }
                    }
                }
            } else {
                CompositionLocalProvider(LocalMochiBackdrop provides if (glassActive) backdrop else null) {
                    MochiComposerBar(
                        value = draft,
                        onValueChange = { draft = it },
                        onSend = { sendDraft() },
                        modifier = Modifier
                            .align(Alignment.BottomCenter)
                            .onSizeChanged { composerHeightPx = it.height },
                        enabled = !groupDissolved,
                        placeholder = when {
                            groupDissolved -> "群聊已解散"
                            group != null && impersonator == null -> "发消息，输入 @ 提及成员"
                            else -> "发消息…"
                        },
                        canSend = !groupDissolved && (draft.isNotBlank() || attachments.isNotEmpty()),
                        trayExpanded = trayExpanded && !groupDissolved,
                        onTrayExpandedChange = if (groupDissolved) null else { { trayExpanded = it } },
                        replyBanner = if (replyTo != null) {
                            {
                                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                    replyTo?.let { reply ->
                                        MochiComposerReplyBanner(
                                            sender = senderNameOf(reply, title),
                                            previewText = messagePreviewText(reply),
                                            onDismiss = { replyToId = null },
                                        )
                                    }
                                }
                            }
                        } else {
                            null
                        },
                        attachmentsRow = if (
                            attachments.isNotEmpty() || mentionNames.isNotEmpty() || (mentionActive && mentionSuggestions.isNotEmpty())
                        ) {
                            {
                                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                    if (mentionActive && mentionSuggestions.isNotEmpty()) {
                                        MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                                            mentionSuggestions.forEach { member ->
                                                MochiChip(
                                                    label = "@${member.name}",
                                                    selected = false,
                                                    onClick = { applyMention(member.name) },
                                                )
                                            }
                                        }
                                    }
                                    if (mentionNames.isNotEmpty() || attachments.isNotEmpty()) {
                                        MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                                            mentionNames.toList().forEach { name ->
                                                MochiRemovableChip(
                                                    label = "@$name",
                                                    onRemove = { mentionNames.remove(name) },
                                                )
                                            }
                                            attachments.forEach { att ->
                                                MochiRemovableChip(
                                                    label = attachmentLabel(att),
                                                    onRemove = { graph.chatDrafts.remove(conversationId, att.id) },
                                                )
                                            }
                                        }
                                    }
                                }
                            }
                        } else {
                            null
                        },
                        secondaryAction = if (group != null && !groupDissolved && impersonator == null) {
                            {
                                MochiComposerIconButton(onClick = { mentionSheet.show() }) {
                                    SfIcon("at-sign", contentDescription = "提及成员")
                                }
                            }
                        } else {
                            null
                        },
                        attachmentTray = {
                            MochiListSection {
                                MochiListRow(
                                    title = "表情",
                                    subtitle = "选择表情并插入消息",
                                    leading = { SfIcon("face-grinning") },
                                    onClick = {
                                        trayExpanded = false
                                        emojiSheet.show()
                                    },
                                )
                                MochiListRow(
                                    title = "相册",
                                    subtitle = "系统 Photo Picker / 多选最多 9 张",
                                    leading = { SfIcon("images") },
                                    onClick = { pickMultipleLauncher.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                                )
                                MochiListRow(
                                    title = "图片",
                                    subtitle = "选择单张图片",
                                    leading = { SfIcon("image") },
                                    onClick = { pickSingleLauncher.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                                )
                                MochiListRow(
                                    title = "拍摄",
                                    subtitle = "调用系统相机",
                                    leading = { SfIcon("camera") },
                                    onClick = {
                                        val uri = graph.media.createCameraOutputUri()
                                        pendingCameraUri = uri
                                        takePictureLauncher.launch(uri)
                                    },
                                )
                                MochiListRow(
                                    title = "文件",
                                    subtitle = "系统文件选择器",
                                    leading = { SfIcon("file-text") },
                                    onClick = { pickFileLauncher.launch(arrayOf("*/*")) },
                                )
                            }
                        },
                    )
                }
            }
        }

        MochiLightbox(
            state = lightbox,
            backdrop = if (glassActive) backdrop else null,
            caption = { key ->
                val path = key as? String
                val attachment = if (path != null) imageMap[path] else null
                val position = if (path != null) imageIndexMap[path] else null
                if (attachment != null) {
                    Text(
                        text = buildString {
                            if (position != null) append("${position.first} / ${position.second} · ")
                            append(attachment.name.ifBlank { "图片" })
                        },
                        color = Color.White,
                        style = MochiTheme.textStyles.footnote,
                    )
                }
            },
        ) { key ->
            val path = key as? String
            if (path != null) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    MediaImage(
                        path = path,
                        attachmentId = imageMap[path]?.remoteId,
                        modifier = Modifier.fillMaxSize(),
                        contentDescription = "图片预览",
                        contentScale = ContentScale.Crop,
                        maxSize = 1600,
                    )
                }
            }
        }
    }

    PhotoViewerSheet(state = photoViewer, images = viewerPhotos, title = "照片")
    ChatRecordViewerSheet(state = recordSheet, record = recordView)

    // ---------------------------------------------------------------- 群聊 @ 提及成员选择 sheet
    MochiSheet(state = mentionSheet) {
        MochiSheetHeader(
            title = "提及成员",
            navigationIcon = {
                MochiBarIconButton(onClick = { mentionSheet.hide() }) {
                    SfIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            if (mentionCandidates.isEmpty()) {
                MochiEmptyState(
                    title = "没有可提及的成员",
                    message = "先邀请好友加入群聊。",
                    icon = { SfIcon("at-sign", size = 44.dp) },
                )
            } else {
                MochiListSection(header = "群成员", footer = "选择后将在输入框插入 @昵称 并加入提及列表。") {
                    mentionCandidates.forEach { member ->
                        MochiListRow(
                            title = member.name,
                            subtitle = member.role.label,
                            leading = { MochiAvatarFor(member.name, member.avatarPath, 36.dp) },
                            trailing = if (member.name in mentionNames) {
                                { MochiListStatusChip(text = "已提及") }
                            } else {
                                null
                            },
                            chevron = true,
                            onClick = {
                                applyMention(member.name)
                                mentionSheet.hide()
                            },
                        )
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- 表情选择 sheet
    MochiSheet(state = emojiSheet) {
        MochiSheetHeader(
            title = "表情",
            navigationIcon = {
                MochiBarIconButton(onClick = { emojiSheet.hide() }) {
                    SfIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                EmojiPacks.forEachIndexed { index, pack ->
                    MochiChip(
                        label = pack.first,
                        selected = emojiPackIndex == index,
                        onClick = { emojiPackIndex = index },
                    )
                }
            }
            MochiChipGroup(wrap = true, contentPadding = PaddingValues(0.dp)) {
                EmojiPacks.getOrNull(emojiPackIndex)?.second?.forEach { emoji ->
                    MochiChip(
                        label = emoji,
                        selected = false,
                        onClick = {
                            if (!groupDissolved) draft = draft + emoji
                        },
                    )
                }
            }
        }
    }

    // ---------------------------------------------------------------- 转发 / 分享面板（MochiShareSheet）
    // 对照官方 ShareSheetPage：MochiSharePreview + MochiShareContact 最近联系人 + MochiShareTarget 目标条
    // + MochiShareAction 分组/置顶/拖拽排序（顺序持久化）+ mochiSheetBackdrop 背景收缩。
    val forward = forwardMessage
    val forwardText = forward?.let { msg ->
        if (msg.kind == MessageKind.Text) {
            ChatRecordCodec.decode(msg.text)?.let { ChatRecordCodec.toPlainText(it) } ?: msg.text.ifBlank { messagePreviewText(msg) }
        } else {
            msg.text.ifBlank { messagePreviewText(msg) }
        }
    }.orEmpty()
    val forwardUrl = remember(forward) {
        if (forward?.kind == MessageKind.Text && ChatRecordCodec.isRecord(forward.text)) null else findFirstUrl(forward?.text.orEmpty())
    }
    val forwardImages = forward?.attachments?.filter { it.isImage }.orEmpty()
    val favoriteKey = forward?.let { "message:${it.id}" }
    val isFavorited = favoriteKey != null && favoriteKey in favoriteIds

    fun copyForwardText() {
        clipboard.setText(AnnotatedString(forwardText))
        toast.show("已复制文本")
    }

    fun toggleForwardFavorite() {
        val key = favoriteKey ?: return
        val added = graph.favorites.toggle(key)
        toast.show(if (added) "已收藏" else "已取消收藏")
    }

    fun saveForwardAttachments() {
        val msg = forward ?: return
        scope.launch {
            val saved = if (forwardImages.isNotEmpty()) {
                forwardImages.all { att -> saveAttachmentToGallery(context, graph, att) }
            } else {
                msg.attachments.isNotEmpty() && msg.attachments.all { att -> saveAttachmentToDownloads(context, graph, att) }
            }
            toast.show(if (saved) (if (forwardImages.isNotEmpty()) "已保存图片到相册" else "已保存文件到下载目录") else "没有可保存的内容或保存失败")
        }
    }

    // 与官方 AllActionCatalog 对应的操作目录（按当前消息内容动态筛选，保证每一项都真实可用）
    val messageCatalog: List<ShareActionMeta> = buildList {
        add(ShareActionMeta("copy", "复制文本", "复制这条消息的文字", group = 0, icon = "copy", defaultPinned = true))
        if (forwardImages.isNotEmpty()) {
            add(ShareActionMeta("save", "保存图片", "保存到相册 Pictures/ZakChat", group = 0, icon = "download", defaultPinned = true))
        } else if (!forward?.attachments.isNullOrEmpty()) {
            add(ShareActionMeta("save", "保存文件", "保存到下载目录 ZakChat", group = 0, icon = "download", defaultPinned = true))
        }
        add(
            ShareActionMeta(
                "bookmark",
                if (isFavorited) "取消收藏" else "收藏",
                if (isFavorited) "从本机收藏移除" else "收藏到本机列表",
                group = 0,
                icon = "bookmark",
                defaultPinned = true,
            ),
        )
        if (forwardUrl != null) {
            add(ShareActionMeta("copy-link", "复制链接", forwardUrl.take(56), group = 1, icon = "link"))
            add(ShareActionMeta("open-browser", "在浏览器中打开", hostOf(forwardUrl), group = 1, icon = "globe"))
        }
        add(ShareActionMeta("pin", if (conversation.pinned) "取消置顶会话" else "置顶会话", "当前会话", group = 1, icon = "pin"))
        add(ShareActionMeta("mute", if (conversation.muted) "取消静音" else "会话静音", "当前会话", group = 1, icon = "bell-off"))
        add(ShareActionMeta("read", "标为已读", "当前会话", group = 1, icon = "check-check"))
        add(ShareActionMeta("quote", "引用回复", "回到输入框引用这条消息", group = 1, icon = "reply"))
        if (forward?.outgoing == true) {
            add(ShareActionMeta("recall", "撤回消息", "撤回我发出的消息", group = 2, icon = "rotate-ccw"))
        }
        add(ShareActionMeta("delete", "删除消息", "从双方会话中删除", group = 2, destructive = true, icon = "trash-2"))
    }
    var messageOrder by remember(forward?.id) {
        mutableStateOf(loadShareOrder(graph.store, "message", messageCatalog))
    }
    val messageActions = messageOrder.mapNotNull { item ->
        val meta = messageCatalog.firstOrNull { it.id == item.id } ?: return@mapNotNull null
        MochiShareAction(
            id = meta.id,
            label = meta.label,
            subtitle = meta.subtitle,
            destructive = meta.destructive,
            pinned = item.pinned,
            group = meta.group,
            icon = { tint -> SfIcon(meta.icon, tint = tint) },
            onClick = {
                when (meta.id) {
                    "copy" -> copyForwardText()
                    "save" -> saveForwardAttachments()
                    "bookmark" -> toggleForwardFavorite()
                    "copy-link" -> {
                        val url = forwardUrl
                        if (url != null) {
                            clipboard.setText(AnnotatedString(url))
                            toast.show("已复制链接")
                        }
                    }
                    "open-browser" -> forwardUrl?.let { browser.open(it) }
                    "pin" -> scope.launch {
                        graph.chat.setPinned(conversationId, !conversation.pinned)
                        toast.show(if (conversation.pinned) "已取消置顶" else "已置顶会话")
                    }
                    "mute" -> scope.launch {
                        graph.chat.setMuted(conversationId, !conversation.muted)
                        toast.show(if (conversation.muted) "已取消静音" else "已静音会话")
                    }
                    "read" -> scope.launch {
                        graph.chat.markRead(conversationId)
                        toast.show("已标为已读")
                    }
                    "quote" -> forward?.let {
                        replyToId = it.id
                        toast.show("已引用，回到输入框回复")
                    }
                    "recall" -> forward?.let { msg ->
                        scope.launch {
                            runCatching { graph.chat.recallMessage(msg.id) }
                                .onSuccess { toast.show("已撤回消息") }
                                .onFailure { e -> toast.show("撤回失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}") }
                        }
                    }
                    "delete" -> forward?.let { msg ->
                        scope.launch {
                            runCatching { graph.chat.deleteMessage(msg.id) }
                                .onSuccess { toast.show("已删除消息") }
                                .onFailure { e -> toast.show("删除失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}") }
                        }
                    }
                }
            },
        )
    }.toImmutableList()

    fun groupAvatarMembersForGroupId(groupId: String?): List<GroupAvatarMember> {
        val g = groups.firstOrNull { it.id == groupId } ?: return emptyList()
        return groupAvatarMembersOf(g, contacts, virtuals, profile.nickname, profile.avatarPath)
    }

    suspend fun forwardToConversation(target: Conversation, targetTitle: String) {
        val msg = forward ?: return
        graph.chat.sendMessage(
            conversationId = target.id,
            senderId = profile.id.ifBlank { ME_ID },
            senderName = profile.nickname.ifBlank { "我" },
            outgoing = true,
            kind = msg.kind,
            text = msg.text,
            attachments = msg.attachments,
        )
        toast.show("已转发到「$targetTitle」")
    }

    val shareContacts = buildList {
        conversations.filter { it.impersonatorId == null && it.id != conversationId }.forEach { target ->
            val (targetTitle, targetAvatar) = conversationLabel(target)
            add(
                MochiShareContact(
                    id = "conv:${target.id}",
                    name = targetTitle,
                    channelLabel = when (target.kind) {
                        ConversationKind.Group -> "群聊"
                        ConversationKind.Direct, ConversationKind.Virtual -> "最近聊天"
                    },
                    avatar = {
                        if (target.kind == ConversationKind.Group) {
                            GroupAvatarFor(
                                members = groupAvatarMembersForGroupId(target.groupId),
                                size = MochiShareSheetDefaults.ContactAvatarSize,
                            )
                        } else {
                            MochiAvatarFor(targetTitle, targetAvatar, MochiShareSheetDefaults.ContactAvatarSize)
                        }
                    },
                    onClick = {
                        shareSheet.hide()
                        if (forward != null) scope.launchRequest(toast) { forwardToConversation(target, targetTitle) }
                    },
                ),
            )
        }
        if (size < 12) {
            val existingPeers = conversations.mapNotNull { it.peerId }.toSet()
            val extra = buildList {
                contacts.forEach { add(Triple(it.id, it.name, it.avatarPath)) }
                virtuals.forEach { add(Triple(it.id, it.name, it.avatarPath)) }
            }.filter { it.first !in existingPeers }
            for (peer in extra) {
                if (size >= 12) break
                val (peerId, peerName, peerAvatar) = peer
                val peerKind = if (virtuals.any { it.id == peerId }) ConversationKind.Virtual else ConversationKind.Direct
                add(
                    MochiShareContact(
                        id = "friend:$peerId",
                        name = peerName,
                        channelLabel = "好友",
                        avatar = { MochiAvatarFor(peerName, peerAvatar, MochiShareSheetDefaults.ContactAvatarSize) },
                        onClick = {
                            shareSheet.hide()
                            val msg = forward
                            if (msg != null) {
                                scope.launchRequest(toast) {
                                    val target = graph.chat.ensureConversation(
                                        kind = peerKind,
                                        peerId = peerId,
                                        title = peerName,
                                        avatarPath = peerAvatar,
                                    )
                                    forwardToConversation(target, peerName)
                                }
                            }
                        },
                    ),
                )
            }
        }
    }.toImmutableList()

    val shareTargets = buildList {
        add(
            MochiShareTarget(
                id = "system",
                label = "系统分享",
                icon = { SfIcon("share-2", size = 24.dp, tint = MochiTheme.colorScheme.primary) },
                onClick = {
                    shareSheet.hide()
                    systemShareTextOrImage(context, "分享消息", forwardText, forwardImages.firstOrNull()?.path)
                },
            ),
        )
        add(
            MochiShareTarget(
                id = "copy-text",
                label = "复制文本",
                icon = { SfIcon("copy", size = 24.dp, tint = MochiTheme.colorScheme.secondary) },
                onClick = {
                    shareSheet.hide()
                    copyForwardText()
                },
            ),
        )
        if (forwardImages.isNotEmpty() || !forward?.attachments.isNullOrEmpty()) {
            add(
                MochiShareTarget(
                    id = "save",
                    label = if (forwardImages.isNotEmpty()) "保存图片" else "保存文件",
                    icon = { SfIcon("download", size = 24.dp, tint = MochiTheme.colorScheme.tertiary) },
                    onClick = {
                        shareSheet.hide()
                        saveForwardAttachments()
                    },
                ),
            )
        }
        if (forwardUrl != null) {
            add(
                MochiShareTarget(
                    id = "copy-link",
                    label = "复制链接",
                    icon = { SfIcon("link", size = 24.dp, tint = MochiTheme.colorScheme.primary) },
                    onClick = {
                        shareSheet.hide()
                        clipboard.setText(AnnotatedString(forwardUrl))
                        toast.show("已复制链接")
                    },
                ),
            )
            add(
                MochiShareTarget(
                    id = "browser",
                    label = "浏览器",
                    icon = { SfIcon("globe", size = 24.dp, tint = MochiTheme.colorScheme.tertiary) },
                    onClick = {
                        shareSheet.hide()
                        browser.open(forwardUrl)
                    },
                ),
            )
        }
        add(
            MochiShareTarget(
                id = "favorite",
                label = if (isFavorited) "已收藏" else "收藏",
                icon = { SfIcon("bookmark", size = 24.dp, tint = MochiTheme.colorScheme.secondary) },
                onClick = {
                    shareSheet.hide()
                    toggleForwardFavorite()
                },
            ),
        )
    }.toImmutableList()

    MochiShareSheet(
        state = shareSheet,
        preview = MochiSharePreview(
            title = forward?.let { msg ->
                when {
                    msg.kind == MessageKind.Text && ChatRecordCodec.isRecord(msg.text) -> ChatRecordCodec.previewTitle(msg.text) ?: "聊天记录"
                    msg.text.isNotBlank() -> msg.text.replace('\n', ' ').take(28)
                    msg.attachments.isNotEmpty() -> "${attachmentLabel(msg.attachments.first())}（${msg.attachments.size}）"
                    else -> messagePreviewText(msg)
                }
            } ?: "转发消息",
            subtitle = forward?.let { msg ->
                val sender = if (msg.outgoing) "我发送的" else "${msg.senderName.ifBlank { "对方" }} 的"
                val kindLabel = when (msg.kind) {
                    MessageKind.Image -> "图片消息"
                    MessageKind.File -> "文件消息"
                    MessageKind.Voice -> "语音消息"
                    else -> "消息"
                }
                "$sender$kindLabel · ${formatFullTime(msg.createdAt)}"
            } ?: "选择好友或操作",
            optionsLabel = "消息详情",
            onOptionsClick = {
                shareSheet.hide()
                shareOptionsSheet.show()
            },
            thumbnail = forward?.let { msg ->
                {
                    val firstImage = msg.attachments.firstOrNull { it.isImage }
                    if (firstImage != null) {
                        Box(
                            modifier = Modifier
                                .size(MochiShareSheetDefaults.PreviewThumbnailSize)
                                .clip(MochiRoundedRectangle(MochiShareSheetDefaults.PreviewThumbnailCorner)),
                        ) {
                            MediaImage(
                                path = firstImage.path,
                                attachmentId = firstImage.remoteId,
                                modifier = Modifier.fillMaxSize(),
                                contentDescription = "预览缩略图",
                                contentScale = ContentScale.Crop,
                                maxSize = 256,
                            )
                        }
                    } else {
                        val icon = when (msg.kind) {
                            MessageKind.Image -> "image"
                            MessageKind.File -> "file-text"
                            MessageKind.Voice -> "mic"
                            else -> "message-circle"
                        }
                        MochiListIconTile(
                            containerColor = MochiTheme.colorScheme.primaryContainer,
                            contentColor = MochiTheme.colorScheme.onPrimaryContainer,
                            size = MochiShareSheetDefaults.PreviewThumbnailSize,
                            cornerRadius = MochiShareSheetDefaults.PreviewThumbnailCorner,
                        ) {
                            SfIcon(icon, size = 22.dp, tint = MochiTheme.colorScheme.onPrimaryContainer)
                        }
                    }
                }
            },
        ),
        contacts = shareContacts,
        targets = shareTargets,
        actions = messageActions.toImmutableList(),
        onActionsOrderChange = { updated ->
            val items = updated.map { ShareOrderItem(it.id, it.pinned) }
            messageOrder = items
            saveShareOrder(graph.store, "message", items)
        },
    )

    val batchContacts = buildList {
        conversations.filter { it.impersonatorId == null && it.id != conversationId }.forEach { target ->
            val (targetTitle, targetAvatar) = conversationLabel(target)
            add(
                MochiShareContact(
                    id = "batch-conv:${target.id}",
                    name = targetTitle,
                    channelLabel = when (target.kind) {
                        ConversationKind.Group -> "群聊"
                        ConversationKind.Direct, ConversationKind.Virtual -> "最近聊天"
                    },
                    avatar = {
                        if (target.kind == ConversationKind.Group) {
                            GroupAvatarFor(
                                members = groupAvatarMembersForGroupId(target.groupId),
                                size = MochiShareSheetDefaults.ContactAvatarSize,
                            )
                        } else {
                            MochiAvatarFor(targetTitle, targetAvatar, MochiShareSheetDefaults.ContactAvatarSize)
                        }
                    },
                    onClick = {
                        scope.launchRequest(toast) { forwardSelectedTo(target, targetTitle) }
                    },
                ),
            )
        }
        if (size < 12) {
            val existingPeers = conversations.mapNotNull { it.peerId }.toSet()
            val extra = buildList {
                contacts.forEach { add(Triple(it.id, it.name, it.avatarPath)) }
                virtuals.forEach { add(Triple(it.id, it.name, it.avatarPath)) }
            }.filter { it.first !in existingPeers }
            for (peer in extra) {
                if (size >= 12) break
                val (peerId, peerName, peerAvatar) = peer
                val peerKind = if (virtuals.any { it.id == peerId }) ConversationKind.Virtual else ConversationKind.Direct
                add(
                    MochiShareContact(
                        id = "batch-friend:$peerId",
                        name = peerName,
                        channelLabel = "好友",
                        avatar = { MochiAvatarFor(peerName, peerAvatar, MochiShareSheetDefaults.ContactAvatarSize) },
                        onClick = {
                            if (selectedMessages.isNotEmpty()) {
                                scope.launchRequest(toast) {
                                    val target = graph.chat.ensureConversation(
                                        kind = peerKind,
                                        peerId = peerId,
                                        title = peerName,
                                        avatarPath = peerAvatar,
                                    )
                                    forwardSelectedTo(target, peerName)
                                }
                            }
                        },
                    ),
                )
            }
        }
    }.toImmutableList()

    val batchText = selectedMessages.joinToString("\n") { "${recordSender(it)}：${recordText(it)}" }
    val batchFirstImage = selectedMessages.flatMap { it.attachments }.firstOrNull { it.isImage }?.path
    val batchTitle = if (batchMode == BatchMode.OneByOne) {
        selectedMessages.firstOrNull()?.let { messagePreviewText(it) } ?: "转发消息"
    } else {
        "聊天记录（${selectedMessages.size} 条）"
    }

    MochiShareSheet(
        state = batchShareSheet,
        preview = MochiSharePreview(
            title = batchTitle,
            subtitle = if (batchMode == BatchMode.OneByOne) "逐条转发已选消息" else "合并为聊天记录卡片",
            optionsLabel = "取消",
            onOptionsClick = {
                batchShareSheet.hide()
                batchMode = null
            },
        ),
        contacts = batchContacts,
        targets = persistentListOf(
            MochiShareTarget(
                id = "system",
                label = "系统分享",
                icon = { SfIcon("share-2", size = 24.dp, tint = MochiTheme.colorScheme.primary) },
                onClick = {
                    batchShareSheet.hide()
                    systemShareTextOrImage(context, "分享聊天记录", batchText, batchFirstImage)
                    batchMode = null
                    exitSelection()
                },
            ),
            MochiShareTarget(
                id = "copy-text",
                label = "复制文本",
                icon = { SfIcon("copy", size = 24.dp, tint = MochiTheme.colorScheme.secondary) },
                onClick = {
                    batchShareSheet.hide()
                    clipboard.setText(AnnotatedString(batchText))
                    toast.show("已复制")
                },
            ),
        ),
        actions = persistentListOf(),
    )

    MochiSheet(state = shareOptionsSheet) {
        MochiSheetHeader(
            title = "消息详情",
            navigationIcon = {
                MochiBarIconButton(onClick = { shareOptionsSheet.hide() }) {
                    SfIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            val msg = forward
            MochiListSection(header = "分享内容") {
                MochiListRow(
                    title = "发送者",
                    value = if (msg?.outgoing == true) "我" else msg?.senderName?.ifBlank { title } ?: "-",
                    leading = { SfIcon("user-round") },
                )
                MochiListRow(
                    title = "时间",
                    value = if (msg != null) formatFullTime(msg.createdAt) else "-",
                    leading = { SfIcon("clock") },
                )
                MochiListRow(
                    title = "类型",
                    value = when (msg?.kind) {
                        MessageKind.Image -> "图片 · ${msg.attachments.size} 张"
                        MessageKind.File -> "文件 · ${msg.attachments.size} 个"
                        MessageKind.Voice -> "语音"
                        MessageKind.System -> "系统消息"
                        else -> "文字"
                    },
                    leading = { SfIcon("file-text") },
                )
                MochiListRow(
                    title = "收藏状态",
                    value = if (isFavorited) "已收藏" else "未收藏",
                    leading = { SfIcon("bookmark") },
                )
            }
            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                MochiButton(
                    onClick = {
                        shareOptionsSheet.hide()
                        toggleForwardFavorite()
                    },
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text(if (isFavorited) "取消收藏" else "收藏这条消息")
                }
            }
        }
    }
}

@Composable
private fun MessageBubbleBlock(
    message: Message,
    position: MochiMessagePosition,
    isLastOutgoing: Boolean,
    showSender: Boolean,
    senderAvatarPath: String?,
    senderRole: GroupMemberRole?,
    highlightMentionsInText: Boolean,
    graph: AppGraph,
    lightbox: MochiLightboxState,
    selectionMode: Boolean = false,
    selected: Boolean = false,
    onToggleSelect: (() -> Unit)? = null,
    onEnterSelection: (() -> Unit)? = null,
    onOpenRecord: (ChatRecord) -> Unit = {},
    onOpenStack: (List<Attachment>) -> Unit = {},
    canRecall: Boolean = true,
    onReply: (Message) -> Unit,
    onForward: (Message) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val toast = LocalToast.current
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    val bubbleShape = MochiMessageBubbleDefaults.shape(message.outgoing, position)
    val browser = LocalBrowser.current
    val firstImagePath = message.attachments.firstOrNull { it.isImage }?.path
    val linkUrl = remember(message.text) { Regex("https?://\\S+").find(message.text)?.value }
    val mentionColor = MochiTheme.colorScheme.primary
    val highlightedText = remember(message.text, message.mentions, highlightMentionsInText, mentionColor) {
        if (!highlightMentionsInText) null else highlightMentions(message.text, message.mentions, mentionColor)
    }
    val hasMentionSpans = highlightedText != null && highlightedText.spanStyles.isNotEmpty()
    val chatRecord = remember(message.text, message.kind) {
        if (message.kind == MessageKind.Text) ChatRecordCodec.decode(message.text) else null
    }
    val saveableAttachments = message.attachments.filter { !message.deleted }
    val allAttachmentsAreImages = saveableAttachments.isNotEmpty() && saveableAttachments.all { it.isImage }
    fun saveMessageAttachments() {
        val list = saveableAttachments
        if (list.isEmpty()) return
        scope.launch {
            val ok = if (allAttachmentsAreImages) {
                list.all { saveAttachmentToGallery(context, graph, it) }
            } else {
                list.all { saveAttachmentToDownloads(context, graph, it) }
            }
            toast.show(if (ok) (if (allAttachmentsAreImages) "已保存图片到相册" else "已保存文件到下载目录") else "保存失败，请重试")
        }
    }

    val menuItems = remember(
        message.id, message.outgoing, message.kind, message.text, linkUrl, message.status,
        message.isLocalPending, message.deleted, selectionMode, canRecall, chatRecord,
        saveableAttachments,
    ) {
        val list = mutableListOf<MochiItem>()
        if (linkUrl != null && !message.deleted && chatRecord == null) {
            list += MochiItem(
                label = "在浏览器中打开",
                icon = { tint -> SfIcon("globe", tint = tint) },
                onClick = { browser.open(linkUrl) },
            )
        }
        if (chatRecord != null) {
            list += MochiItem(
                label = "查看聊天记录",
                icon = { tint -> SfIcon("messages-square", tint = tint) },
                onClick = { onOpenRecord(chatRecord) },
            )
        }
        list += MochiItem(
            label = "复制",
            icon = { tint -> SfIcon("copy", tint = tint) },
            onClick = {
                val copied = when {
                    chatRecord != null -> ChatRecordCodec.toPlainText(chatRecord)
                    message.deleted -> message.text
                    else -> message.text.ifBlank { messagePreviewText(message) }
                }
                clipboard.setText(AnnotatedString(copied))
                toast.show("已复制")
            },
        )
        if (!message.deleted) {
            list += MochiItem(
                label = "引用",
                icon = { tint -> SfIcon("reply", tint = tint) },
                onClick = { onReply(message) },
            )
            list += MochiItem(
                label = "转发",
                icon = { tint -> SfIcon("forward", tint = tint) },
                onClick = { onForward(message) },
            )
            if (saveableAttachments.isNotEmpty()) {
                list += MochiItem(
                    label = if (allAttachmentsAreImages) "保存图片" else "保存文件",
                    icon = { tint -> SfIcon("download", tint = tint) },
                    onClick = { saveMessageAttachments() },
                )
            }
        }
        if (onEnterSelection != null) {
            list += MochiItem(
                label = "多选",
                icon = { tint -> SfIcon("list-checks", tint = tint) },
                onClick = { onEnterSelection() },
            )
        }
        if (message.outgoing && message.isLocalPending && message.status == MessageStatus.Failed) {
            list += MochiItem(
                label = "重新发送",
                icon = { tint -> SfIcon("rotate-ccw", tint = tint) },
                onClick = { scope.launch { graph.chat.retryMessage(message.id) } },
            )
        }
        if (canRecall && !message.deleted) {
            list += MochiItem(
                label = "撤回",
                divider = true,
                icon = { tint -> SfIcon("rotate-ccw", tint = tint) },
                onClick = {
                    scope.launch {
                        runCatching { graph.chat.recallMessage(message.id) }
                            .onSuccess { toast.show("已撤回消息") }
                            .onFailure { e ->
                                toast.show("撤回失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}")
                            }
                    }
                },
            )
        }
        if (!message.deleted) {
            list += MochiItem(
                label = "删除",
                destructive = true,
                divider = !(canRecall),
                icon = { tint -> SfIcon("trash-2", tint = tint) },
                onClick = {
                    scope.launch {
                        runCatching { graph.chat.deleteMessage(message.id) }
                            .onSuccess { toast.show("已删除消息") }
                            .onFailure { e ->
                                toast.show("删除失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}")
                            }
                    }
                },
            )
        }
        list.toImmutableList()
    }

    val rowStatus = when {
        !message.outgoing -> null
        message.status == MessageStatus.Sending -> "发送中…"
        message.status == MessageStatus.Failed -> "发送失败" + (message.errorMessage?.take(24)?.let { " · $it" } ?: "")
        isLastOutgoing -> "已发送"
        else -> null
    }
    MochiMessageRow(
        outgoing = message.outgoing,
        position = position,
        status = rowStatus,
    ) {
        Column(
            modifier = Modifier.clickable(enabled = selectionMode) { onToggleSelect?.invoke() },
            horizontalAlignment = if (message.outgoing) Alignment.End else Alignment.Start,
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            if (selectionMode) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = if (message.outgoing) Arrangement.End else Arrangement.Start,
                ) {
                    MochiCheckbox(
                        checked = selected,
                        onCheckedChange = { onToggleSelect?.invoke() },
                    )
                }
            }
            if (showSender) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier.padding(horizontal = 4.dp),
                ) {
                    MochiAvatarFor(message.senderName.ifBlank { "群成员" }, senderAvatarPath, 20.dp)
                    Text(
                        text = message.senderName.ifBlank { "群成员" },
                        style = MochiTheme.textStyles.footnote.emphasized(),
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                    if (senderRole != null && senderRole != GroupMemberRole.Member) {
                        MochiListStatusChip(
                            text = senderRole.label,
                            containerColor = if (senderRole == GroupMemberRole.Owner) {
                                MochiTheme.colorScheme.primaryContainer
                            } else {
                                MochiTheme.colorScheme.secondaryContainer
                            },
                            contentColor = if (senderRole == GroupMemberRole.Owner) {
                                MochiTheme.colorScheme.onPrimaryContainer
                            } else {
                                MochiTheme.colorScheme.onSecondaryContainer
                            },
                        )
                    }
                }
            }
            MochiContextMenu(
                items = if (selectionMode) emptyList<MochiItem>().toImmutableList() else menuItems,
                shape = bubbleShape,
                cornerRadius = 20.dp,
                previewCornerRadius = 24.dp,
                onPreviewClick = when {
                    selectionMode -> null
                    chatRecord != null -> null
                    firstImagePath != null -> ({ lightbox.open(firstImagePath) })
                    linkUrl != null -> ({ browser.open(linkUrl) })
                    else -> null
                },
                preview = when {
                    chatRecord != null -> ({
                        Column(
                            modifier = Modifier
                                .width(300.dp)
                                .clip(MochiRoundedRectangle(24.dp))
                                .background(MochiTheme.colorScheme.surfaceContainerHigh)
                                .padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Text(
                                text = chatRecord.title.ifBlank { "聊天记录" },
                                style = MochiTheme.textStyles.subhead.emphasized(),
                                color = MochiTheme.colorScheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = "${chatRecord.entries.size} 条聊天记录",
                                style = MochiTheme.textStyles.footnote,
                                color = MochiTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    })
                    firstImagePath != null -> ({
                        Box(
                            modifier = Modifier
                                .width(280.dp)
                                .height(240.dp)
                                .clip(MochiRoundedRectangle(24.dp))
                                .background(MochiTheme.colorScheme.surfaceContainerHighest),
                        ) {
                            MediaImage(
                                path = firstImagePath,
                                attachmentId = message.attachments.firstOrNull { it.isImage }?.remoteId,
                                modifier = Modifier.fillMaxSize(),
                                contentDescription = "图片预览",
                                contentScale = ContentScale.Fit,
                                maxSize = 1024,
                            )
                        }
                    })
                    linkUrl != null -> ({ MochiWebPreviewCard(url = linkUrl, title = hostOf(linkUrl), width = 300.dp) })
                    message.kind == MessageKind.Text && message.text.isNotBlank() -> ({
                        Column(
                            modifier = Modifier
                                .width(300.dp)
                                .clip(MochiRoundedRectangle(24.dp))
                                .background(MochiTheme.colorScheme.surfaceContainerHigh)
                                .padding(14.dp),
                        ) {
                            Text(
                                text = message.text,
                                style = MochiTheme.textStyles.body,
                                color = MochiTheme.colorScheme.onSurface,
                            )
                        }
                    })
                    else -> null
                },
            ) {
                val replyQuote: (@Composable () -> Unit)? = if (message.replyPreview != null) {
                    {
                        Column(Modifier.padding(bottom = 4.dp)) {
                            Text(
                                text = message.replySender ?: "引用",
                                style = MochiTheme.textStyles.footnote.emphasized(),
                                color = LocalContentColor.current.copy(alpha = 0.72f),
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                text = message.replyPreview.orEmpty(),
                                style = MochiTheme.textStyles.footnote,
                                color = LocalContentColor.current.copy(alpha = 0.72f),
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                } else {
                    null
                }

                when (message.kind) {
                    MessageKind.Text -> {
                        val highlighted = highlightedText
                        if (chatRecord != null) {
                            MochiMessageBubble(
                                outgoing = message.outgoing,
                                position = position,
                            ) {
                                Column {
                                    replyQuote?.invoke()
                                    ChatRecordCard(
                                        record = chatRecord,
                                        onClick = { onOpenRecord(chatRecord) },
                                    )
                                }
                            }
                        } else if (replyQuote == null) {
                            MochiMessageBubble(
                                outgoing = message.outgoing,
                                position = position,
                            ) {
                                if (hasMentionSpans && highlighted != null) {
                                    BasicText(
                                        text = highlighted,
                                        style = MochiTheme.textStyles.body.copy(color = LocalContentColor.current),
                                    )
                                } else if (message.outgoing) {
                                    Text(
                                        text = message.text,
                                        style = MochiTheme.textStyles.body,
                                        color = LocalContentColor.current,
                                    )
                                } else {
                                    // 直接用 mochi Text 渲染，避免逐字模糊显现产生的大量离屏模糊层拖慢真机首帧
                                    Text(
                                        text = message.text,
                                        style = MochiTheme.textStyles.body,
                                        color = LocalContentColor.current,
                                    )
                                }
                            }
                        } else {
                            MochiMessageBubble(
                                outgoing = message.outgoing,
                                position = position,
                            ) {
                                Column {
                                    replyQuote.invoke()
                                    if (hasMentionSpans && highlighted != null) {
                                        BasicText(
                                            text = highlighted,
                                            style = MochiTheme.textStyles.body.copy(color = LocalContentColor.current),
                                        )
                                    } else if (message.outgoing) {
                                        Text(
                                            text = message.text,
                                            style = MochiTheme.textStyles.body,
                                            color = LocalContentColor.current,
                                        )
                                    } else {
                                        Text(
                                            text = message.text,
                                            style = MochiTheme.textStyles.body,
                                            color = LocalContentColor.current,
                                        )
                                    }
                                }
                            }
                        }
                    }

                    MessageKind.Image -> {
                        // 对齐官方 MessageBubbleDemo / CarouselPage：气泡 contentPadding=0，1 张走 4:3 单图，
                        // 多张走 MochiCarousel 默认参数（相邻卡片 peek、28dp 连续圆角、底部 MochiPageControl），每页均可 morph 进 Lightbox。
                        MochiMessageBubble(
                            outgoing = message.outgoing,
                            position = position,
                            contentPadding = PaddingValues(0.dp),
                        ) {
                            Column(verticalArrangement = Arrangement.spacedBy(0.dp)) {
                                if (replyQuote != null) {
                                    Box(Modifier.padding(start = 10.dp, end = 10.dp, top = 8.dp)) {
                                        replyQuote.invoke()
                                    }
                                }
                                val images = message.attachments.filter { it.isImage }
                                if (images.size == 1) {
                                    val att = images.first()
                                    Box(
                                        modifier = Modifier
                                            .size(width = 220.dp, height = 160.dp)
                                            .mochiLightboxSource(lightbox, key = att.path, cornerRadius = 16.dp)
                                            .clip(MochiRoundedRectangle(16.dp))
                                            .clickable {
                                                if (selectionMode) onToggleSelect?.invoke() else lightbox.open(att.path)
                                            },
                                    ) {
                                        MediaImage(
                                            path = att.path,
                                            attachmentId = att.remoteId,
                                            modifier = Modifier.fillMaxSize(),
                                            contentDescription = "图片",
                                            contentScale = ContentScale.Crop,
                                            maxSize = 768,
                                        )
                                    }
                                } else {
                                    // 一打照片堆叠视觉 + 数量胶囊，点击展开查看全部
                                    PhotoStack(
                                        images = images,
                                        onClick = {
                                            if (selectionMode) onToggleSelect?.invoke() else onOpenStack(images)
                                        },
                                    )
                                }
                                if (message.text.isNotBlank()) {
                                    Text(
                                        text = message.text,
                                        style = MochiTheme.textStyles.body,
                                        color = LocalContentColor.current,
                                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                                    )
                                }
                            }
                        }
                    }

                    MessageKind.File -> {
                        MochiMessageBubble(
                            outgoing = message.outgoing,
                            position = position,
                        ) {
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                replyQuote?.invoke()
                                message.attachments.forEach { att ->
                                    Row(
                                        modifier = Modifier
                                            .clip(MochiRoundedRectangle(12.dp))
                                            .clickable {
                                                if (selectionMode) {
                                                    onToggleSelect?.invoke()
                                                } else {
                                                    scope.launch {
                                                        val ok = saveAttachmentToDownloads(context, graph, att)
                                                        toast.show(if (ok) "已保存到下载目录" else "保存失败，请重试")
                                                    }
                                                }
                                            }
                                            .padding(horizontal = 2.dp, vertical = 2.dp),
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                                    ) {
                                        SfIcon("file-text", size = 28.dp, tint = LocalContentColor.current)
                                        Column(Modifier.widthIn(max = 180.dp)) {
                                            Text(
                                                text = att.name.ifBlank { "文件" },
                                                style = MochiTheme.textStyles.body,
                                                color = LocalContentColor.current,
                                                maxLines = 1,
                                                overflow = TextOverflow.Ellipsis,
                                            )
                                            Text(
                                                text = formatBytes(att.sizeBytes),
                                                style = MochiTheme.textStyles.footnote,
                                                color = LocalContentColor.current.copy(alpha = 0.7f),
                                            )
                                        }
                                        SfIcon("download", size = 18.dp, tint = LocalContentColor.current.copy(alpha = 0.72f))
                                    }
                                }
                                if (message.text.isNotBlank()) {
                                    Text(
                                        text = message.text,
                                        style = MochiTheme.textStyles.body,
                                        color = LocalContentColor.current,
                                    )
                                }
                            }
                        }
                    }

                    MessageKind.Voice -> {
                        MochiMessageBubble(
                            outgoing = message.outgoing,
                            position = position,
                        ) {
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                replyQuote?.invoke()
                                val att = message.attachments.firstOrNull()
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    SfIcon("mic", size = 20.dp, tint = LocalContentColor.current)
                                    Text(
                                        text = "语音 ${formatDuration(att?.durationMs ?: 0L)}",
                                        style = MochiTheme.textStyles.body,
                                        color = LocalContentColor.current,
                                    )
                                }
                            }
                        }
                    }

                    MessageKind.System -> Unit
                }
            }
        }
    }
}

/** 表情面板分类与表情（常用 / 笑脸 / 手势 / 爱心 / 动物 / 食物 / 活动 / 自然）。 */
private val EmojiPacks: List<Pair<String, List<String>>> = listOf(
    "常用" to listOf(
        "😀", "😂", "🤣", "😊", "😍", "🥰", "😘", "😎", "🤩", "🥳",
        "😅", "😭", "😡", "🤔", "🙃", "😴", "🤗", "🤯", "😱", "👍",
        "👏", "🙏", "💪", "❤️", "🔥", "✨", "🎉", "🌟", "👌", "🤝",
        "😉", "🥺", "😇", "🙂", "🤪", "😋",
    ),
    "笑脸" to listOf(
        "😀", "😃", "😄", "😁", "😆", "😅", "😂", "🤣", "☺️", "😊",
        "😇", "🙂", "🙃", "😉", "😌", "😍", "🥰", "😘", "😗", "😙",
        "😚", "😋", "😛", "😝", "😜", "🤪", "🤨", "🧐", "🤓", "😎",
        "🥳", "🤗", "🤭", "🤫", "🤔", "😐", "😴", "🥺", "😢", "😭",
    ),
    "手势" to listOf(
        "👋", "🤚", "🖐️", "✋", "🖖", "👌", "🤌", "🤏", "✌️", "🤞",
        "🫰", "🤟", "🤘", "🤙", "👈", "👉", "👆", "👇", "☝️", "👍",
        "👎", "✊", "👊", "🤛", "🤜", "👏", "🙌", "👐", "🤲", "🤝",
        "🙏", "💪",
    ),
    "爱心" to listOf(
        "❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "🤍", "🤎", "💔",
        "❣️", "💕", "💞", "💓", "💗", "💖", "💘", "💝", "💟", "😻",
    ),
    "动物" to listOf(
        "🐶", "🐱", "🐭", "🐹", "🐰", "🦊", "🐻", "🐼", "🐨", "🐯",
        "🦁", "🐮", "🐷", "🐸", "🐵", "🐔", "🐧", "🐦", "🐤", "🦄",
        "🐝", "🐢", "🐙", "🦋", "🐳", "🐬", "🐘", "🦒", "🦊", "🐿️",
    ),
    "食物" to listOf(
        "🍎", "🍊", "🍋", "🍉", "🍇", "🍓", "🍒", "🥭", "🍍", "🥥",
        "🍕", "🍔", "🍟", "🌭", "🍿", "🍰", "🍩", "🍪", "🍫", "🍬",
        "🍭", "🧋", "☕", "🍵", "🍺", "🥂", "🍜", "🍣", "🍚", "🥗",
    ),
    "活动" to listOf(
        "⚽", "🏀", "🏈", "⚾", "🎾", "🏐", "🎱", "🏓", "🏸", "🥅",
        "🏆", "🥇", "🎮", "🎯", "🎲", "🎸", "🎹", "🎤", "🎧", "🎬",
        "🎨", "🎁", "🎈", "🎉", "🎊", "🎭", "🎪", "🎳", "🏹", "🎿",
    ),
    "自然" to listOf(
        "🌞", "🌝", "🌚", "🌙", "⭐", "🌟", "✨", "⚡", "🔥", "💥",
        "❄️", "🌈", "☁️", "⛅", "🌧️", "⛈️", "🌊", "🍀", "🌸", "🌹",
        "🌺", "🌻", "🌼", "🌴", "🌵", "🍁", "🍂", "🍃", "🌲", "🌳",
    ),
)
