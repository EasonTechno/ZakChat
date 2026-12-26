package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.zakchat.android.AppGraph
import com.zakchat.android.EditorTarget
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
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MediaImage
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.attachmentLabel
import com.zakchat.android.ui.glue.formatBytes
import com.zakchat.android.ui.glue.formatDuration
import com.zakchat.android.ui.glue.formatGroupStamp
import com.zakchat.android.ui.glue.hostOf
import com.zakchat.android.ui.glue.messagePreviewText
import com.zakchat.android.ui.glue.senderNameOf
import com.zakchat.android.ui.glue.shouldShowTimeStamp
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiCarousel
import ui.feice.mochi.basic.MochiChip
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
import ui.feice.mochi.basic.MochiShareAction
import ui.feice.mochi.basic.MochiShareContact
import ui.feice.mochi.basic.MochiSharePreview
import ui.feice.mochi.basic.MochiShareSheet
import ui.feice.mochi.basic.MochiShareTarget
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiWebPreviewCard
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiToolbarScaffold
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiLightboxSource
import ui.feice.mochi.basic.rememberMochiLightboxState
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.effect.content.MochiBlurRevealText
import ui.feice.mochi.effect.content.MochiBlurRevealUnit
import ui.feice.mochi.effect.content.MochiExpandableText
import ui.feice.mochi.effect.content.MochiMarqueeText
import ui.feice.mochi.effect.content.mochiBounce
import ui.feice.mochi.effect.glass.mochiBackdropSource
import ui.feice.mochi.effect.glass.rememberMochiBackdrop
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.withMochiItemAnimation
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.navigation.MochiTitleBar
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.LocalContentColor
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

private data class ChatMember(
    val id: String,
    val name: String,
    val avatarPath: String?,
    val subtitle: String,
)

private fun resolveMembers(group: Group?, contacts: List<Contact>, virtuals: List<VirtualContact>): List<ChatMember> {
    if (group == null) return emptyList()
    return group.memberIds.map { id ->
        virtuals.firstOrNull { it.id == id }?.let {
            ChatMember(it.id, it.name, it.avatarPath, it.note.ifBlank { it.bio }.ifBlank { "好友" })
        } ?: contacts.firstOrNull { it.id == id }?.let {
            ChatMember(it.id, it.name, it.avatarPath, it.note.ifBlank { it.bio }.ifBlank { "好友" })
        } ?: group.memberProfiles.firstOrNull { it.id == id }?.let {
            ChatMember(it.id, it.name, it.avatarUrl, "好友")
        } ?: ChatMember(id, "群成员", null, "好友")
    }
}

/**
 * 单聊 / 群聊共用页面。
 * 对照官方 ComposerBarPage / MessageBubbleDemo / ShareSheetPage：
 * MochiComposerBar（附件 tray 用 MochiListSection + MochiListRow，系统 Photo Picker/相机/文件选择器）、
 * MochiMessageRow + MochiMessageBubble + MochiContextMenu、多图 MochiCarousel + MochiLightbox、转发 MochiShareSheet。
 */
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
    val draftMap by graph.chatDrafts.attachments.collectAsState()

    val conversation = conversations.firstOrNull { it.id == conversationId }
    if (conversation == null) {
        MochiLazyCompactTitleScaffold(title = "会话", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "会话不存在",
                    message = "它可能已被删除。",
                    icon = { MochiLucideIcon("message-circle-off", size = 48.dp) },
                )
            }
        }
        return
    }

    val group = if (conversation.kind == ConversationKind.Group) groups.firstOrNull { it.id == conversation.groupId } else null
    val virtual = if (conversation.kind == ConversationKind.Virtual) virtuals.firstOrNull { it.id == conversation.peerId } else null
    val contact = if (conversation.kind == ConversationKind.Direct) contacts.firstOrNull { it.id == conversation.peerId } else null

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
    val members = remember(group, contacts, virtuals) { resolveMembers(group, contacts, virtuals) }
    val messages = remember(allMessages, conversationId) { allMessages.filter { it.conversationId == conversationId } }
    val attachments = draftMap[conversationId].orEmpty()
    val imageMap = remember(messages) {
        messages.flatMap { it.attachments }.filter { it.isImage }.associateBy { it.path }
    }
    val peerNote = (contact?.note ?: virtual?.note).orEmpty()
    val peerAvatar = when (conversation.kind) {
        ConversationKind.Group -> null
        ConversationKind.Virtual -> virtual?.avatarPath ?: conversation.avatarPath
        ConversationKind.Direct -> contact?.avatarPath ?: conversation.avatarPath
    }
    val subtitle = when (conversation.kind) {
        ConversationKind.Group -> "${members.size + 1} 人 / 群聊"
        ConversationKind.Direct, ConversationKind.Virtual -> peerNote.ifBlank { "好友" }
    }

    var draft by rememberSaveable(conversationId) { mutableStateOf(conversation.draft) }
    var trayExpanded by rememberSaveable(conversationId) { mutableStateOf(false) }
    var replyToId by rememberSaveable(conversationId) { mutableStateOf<String?>(null) }
    val mentionNames = remember(conversationId) { mutableStateListOf<String>() }
    var composerHeightPx by remember { mutableIntStateOf(0) }
    val density = LocalDensity.current
    val composerHeightDp = with(density) { composerHeightPx.toDp() }

    val listState = rememberLazyListState()
    val backdrop = rememberMochiBackdrop()
    val lightbox = rememberMochiLightboxState()
    val membersSheet = rememberMochiSheetState()
    val shareSheet = rememberMochiSheetState()
    var forwardMessage by remember { mutableStateOf<Message?>(null) }
    var aiNotice by remember(conversationId) { mutableStateOf<String?>(null) }
    var announcementDraft by remember(conversationId, group?.announcement) { mutableStateOf(group?.announcement.orEmpty()) }
    val replyTo = replyToId?.let { id -> messages.firstOrNull { it.id == id } }
    val openPeerProfile: () -> Unit = {
        when (conversation.kind) {
            ConversationKind.Virtual -> virtual?.let { nav.push(Routes.virtualProfile(it.id)) }
            ConversationKind.Direct -> contact?.let { nav.push(Routes.contact(it.id)) }
            ConversationKind.Group -> membersSheet.show()
        }
    }

    val mentionMatch = remember(draft) { Regex("@([\\p{L}\\p{N}_]*)$").find(draft) }
    val mentionQuery = mentionMatch?.groupValues?.getOrNull(1).orEmpty()
    val mentionActive = group != null && mentionMatch != null
    val mentionSuggestions = if (mentionActive) {
        members.filter { it.name.contains(mentionQuery, ignoreCase = true) && it.name !in mentionNames }
    } else {
        emptyList()
    }

    fun applyMention(name: String) {
        val match = Regex("@([\\p{L}\\p{N}_]*)$").find(draft) ?: return
        draft = draft.substring(0, match.range.first) + "@$name "
        if (name !in mentionNames) mentionNames.add(name)
    }

    fun openEditor(uris: List<Uri>) {
        if (uris.isEmpty()) return
        trayExpanded = false
        graph.editor.start(EditorTarget.Chat(conversationId), uris.map { it.toString() })
        nav.push(Routes.EDITOR)
    }

    val pickMultipleLauncher = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(9)) { uris: List<Uri> ->
        openEditor(uris)
    }

    val pickSingleLauncher = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) openEditor(listOf(uri))
    }

    var pendingCameraUri by remember { mutableStateOf<Uri?>(null) }
    val takePictureLauncher = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { success ->
        val uri = pendingCameraUri
        pendingCameraUri = null
        if (success && uri != null) openEditor(listOf(uri))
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
        val targetVirtual = virtual
        scope.launch {
            runCatching {
                graph.chat.sendMessage(
                    conversationId = conversationId,
                    senderId = profile.id.ifBlank { ME_ID },
                    senderName = profile.nickname.ifBlank { "我" },
                    outgoing = true,
                    kind = kind,
                    text = text,
                    attachments = pending,
                    replyToId = reply?.id,
                    mentions = activeMentions,
                )
            }.onSuccess { sent ->
                draft = ""
                replyToId = null
                mentionNames.clear()
                graph.chatDrafts.clear(conversationId)
                graph.chat.setDraft(conversationId, "")
                if (conversation.kind == ConversationKind.Virtual && text.isNotEmpty() && pending.isEmpty()) {
                    aiNotice = null
                    val sentAt = sent.createdAt
                    scope.launch {
                        delay(4500)
                        val replied = graph.chat.messages.value.any { m ->
                            m.conversationId == conversationId && !m.outgoing && m.kind != MessageKind.System &&
                                (targetVirtual == null || m.senderId == targetVirtual.id) && m.createdAt >= sentAt
                        }
                        if (!replied) {
                            val latest = targetVirtual?.let { v -> graph.virtualContacts.virtualContacts.value.firstOrNull { it.id == v.id } }
                            aiNotice = if (latest != null && !latest.autoReply) {
                                "自动回复已关闭（策略 auto_reply=false），对方未回复"
                            } else {
                                "服务端未返回回复：AI 运行时未配置或暂不可用（按服务端策略跳过）"
                            }
                        }
                    }
                }
            }.onFailure { error ->
                toast.show("发送失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
            }
        }
    }

    LaunchedEffect(conversationId) {
        runCatching { graph.chat.pullMessages(conversationId, 50) }
    }
    LaunchedEffect(draft) { graph.chat.setDraft(conversationId, draft) }
    LaunchedEffect(conversationId, conversation.unreadCount, messages.size) {
        if (conversation.unreadCount > 0) graph.chat.markRead(conversationId)
    }
    LaunchedEffect(virtual?.id, messages.lastOrNull()?.id) {
        val last = messages.lastOrNull()
        if (last != null && !last.outgoing && last.kind != MessageKind.System && (virtual == null || last.senderId == virtual.id)) {
            aiNotice = null
        }
    }
    LaunchedEffect(messages.size, conversationId) {
        if (messages.isNotEmpty()) listState.animateScrollToItem(0)
    }

    Box(Modifier.fillMaxSize()) {
        MochiToolbarScaffold(
            modifier = Modifier.fillMaxSize().mochiBackdropSource(backdrop),
            toolbar = {
                MochiComposerBar(
                    value = draft,
                    onValueChange = { draft = it },
                    onSend = { sendDraft() },
                    modifier = Modifier
                        .align(Alignment.BottomCenter)
                        .onSizeChanged { composerHeightPx = it.height },
                    placeholder = if (group != null) "发消息，输入 @ 提及成员" else "发消息…",
                    canSend = draft.isNotBlank() || attachments.isNotEmpty(),
                    trayExpanded = trayExpanded,
                    onTrayExpandedChange = { trayExpanded = it },
                    replyBanner = replyTo?.let { reply ->
                        {
                            MochiComposerReplyBanner(
                                sender = senderNameOf(reply, title),
                                previewText = messagePreviewText(reply),
                                onDismiss = { replyToId = null },
                            )
                        }
                    },
                    attachmentsRow = if (attachments.isNotEmpty() || (mentionActive && mentionSuggestions.isNotEmpty())) {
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
                                if (attachments.isNotEmpty()) {
                                    MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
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
                    secondaryAction = if (group != null) {
                        {
                            MochiComposerIconButton(onClick = {
                                if (draft.isNotEmpty() && !draft.endsWith(" ") && !draft.endsWith("\n")) draft += " "
                                draft += "@"
                            }) {
                                MochiLucideIcon("at-sign", contentDescription = "提及成员")
                            }
                        }
                    } else {
                        null
                    },
                    attachmentTray = {
                        MochiListSection {
                            MochiListRow(
                                title = "相册",
                                subtitle = "系统 Photo Picker / 多选最多 9 张",
                                leading = { MochiLucideIcon("images") },
                                onClick = { pickMultipleLauncher.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                            )
                            MochiListRow(
                                title = "图片",
                                subtitle = "选择单张图片",
                                leading = { MochiLucideIcon("image") },
                                onClick = { pickSingleLauncher.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                            )
                            MochiListRow(
                                title = "拍摄",
                                subtitle = "调用系统相机",
                                leading = { MochiLucideIcon("camera") },
                                onClick = {
                                    val uri = graph.media.createCameraOutputUri()
                                    pendingCameraUri = uri
                                    takePictureLauncher.launch(uri)
                                },
                            )
                            MochiListRow(
                                title = "文件",
                                subtitle = "系统文件选择器",
                                leading = { MochiLucideIcon("file-text") },
                                onClick = { pickFileLauncher.launch(arrayOf("*/*")) },
                            )
                        }
                    },
                )
            },
        ) {
            Column(Modifier.fillMaxSize()) {
                MochiTitleBar(
                    title = title,
                    subtitle = subtitle,
                    navigationIcon = {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            MochiBackButton()
                            if (conversation.kind != ConversationKind.Group) {
                                ChatHeaderAvatar(
                                    name = title,
                                    avatarPath = peerAvatar,
                                    enableFiveTap = virtual != null,
                                    onTap = openPeerProfile,
                                    onFiveTap = { virtual?.let { nav.push(Routes.virtualUnlock(it.id)) } },
                                )
                            }
                        }
                    },
                    actions = {
                        if (conversation.kind == ConversationKind.Group) {
                            MochiBarIconButton(onClick = { membersSheet.show() }) {
                                MochiLucideIcon("users-round", contentDescription = "群成员与群公告")
                            }
                        } else {
                            MochiBarIconButton(onClick = openPeerProfile) {
                                MochiLucideIcon("info", contentDescription = "资料")
                            }
                        }
                    },
                    backdrop = backdrop,
                )
                if (group != null && group.announcement.isNotBlank()) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 12.dp, vertical = 4.dp)
                            .clip(MochiRoundedRectangle(14.dp))
                            .background(MochiTheme.colorScheme.secondaryContainer)
                            .clickable { membersSheet.show() }
                            .padding(horizontal = 12.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        MochiLucideIcon("megaphone", size = 18.dp, tint = MochiTheme.colorScheme.onSecondaryContainer)
                        MochiMarqueeText(
                            text = "群公告 / ${group.announcement.replace('\n', ' ')}",
                            modifier = Modifier.weight(1f),
                            color = MochiTheme.colorScheme.onSecondaryContainer,
                            style = MochiTheme.textStyles.footnote,
                        )
                    }
                }
                if (aiNotice != null) {
                    Box(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        MochiListStatusChip(
                            text = aiNotice.orEmpty(),
                            containerColor = MochiTheme.colorScheme.secondaryContainer,
                            contentColor = MochiTheme.colorScheme.onSecondaryContainer,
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
                                group != null -> "在群里发第一条消息，@ 成员可提及。"
                                else -> "发一条消息开始聊天。"
                            },
                            icon = {
                                MochiLucideIcon(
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

                                Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                                    if (showStamp) {
                                        Text(
                                            text = formatGroupStamp(message.createdAt),
                                            style = MochiTheme.textStyles.footnote,
                                            color = MochiTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.padding(top = 10.dp, bottom = 6.dp),
                                        )
                                    }
                                    if (message.kind == MessageKind.System) {
                                        Text(
                                            text = message.text,
                                            style = MochiTheme.textStyles.footnote,
                                            color = MochiTheme.colorScheme.onSurfaceVariant,
                                            modifier = Modifier.padding(horizontal = 24.dp, vertical = 6.dp),
                                        )
                                    } else {
                                        MessageBubbleBlock(
                                            message = message,
                                            position = position,
                                            isLastOutgoing = message.id == lastOutgoingId,
                                            showSender = group != null && !message.outgoing && (position == MochiMessagePosition.Single || position == MochiMessagePosition.First),
                                            graph = graph,
                                            lightbox = lightbox,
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

        MochiLightbox(
            state = lightbox,
            backdrop = backdrop,
            caption = { key ->
                val path = key as? String
                val attachment = if (path != null) imageMap[path] else null
                if (attachment != null) {
                    Text(
                        text = attachment.name.ifBlank { "图片" },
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
                        modifier = Modifier.fillMaxSize(),
                        contentDescription = "图片预览",
                        contentScale = ContentScale.Fit,
                        maxSize = 1600,
                    )
                }
            }
        }
    }

    // ---------------------------------------------------------------- 群成员 / 群公告 sheet
    MochiSheet(state = membersSheet) {
        MochiSheetHeader(
            title = if (group != null) "群聊信息" else "会话",
            navigationIcon = {
                MochiBarIconButton(onClick = { membersSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            if (group != null) {
                MochiListSection(header = "群聊") {
                    MochiListRow(
                        title = group.name,
                        subtitle = "${members.size + 1} 人 / 群主：我",
                        leading = { MochiLucideIcon("users-round") },
                    )
                }
                if (group.announcement.isNotBlank()) {
                    MochiExpandableText(
                        text = group.announcement,
                        expandLabel = "展开",
                        collapseLabel = "收起",
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
                MochiListSection(header = "群公告") {
                    MochiListTextFieldRow(
                        value = announcementDraft,
                        onValueChange = { announcementDraft = it },
                        label = "公告",
                        placeholder = "写一条群公告",
                        singleLine = false,
                        maxLines = 4,
                    )
                    MochiListButton(
                        text = "保存群公告",
                        onClick = {
                            scope.launch {
                                runCatching { graph.groups.updateGroup(group.id, announcement = announcementDraft) }
                                    .onSuccess { updated ->
                                        if (updated != null) {
                                            if (updated.announcement.isNotBlank()) {
                                                runCatching { graph.chat.appendSystemMessage(conversationId, "群公告：${updated.announcement.take(80)}") }
                                            }
                                            toast.show("群公告已更新")
                                        }
                                    }
                                    .onFailure { error ->
                                        toast.show("保存失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
                                    }
                            }
                        },
                    )
                }
                Spacer(Modifier.height(4.dp))
                MochiListSection(header = "群成员", footer = "${members.size + 1} 位成员（含你）") {
                    MochiListRow(
                        title = profile.nickname.ifBlank { "我" },
                        subtitle = "群主 / 我",
                        leading = { MochiAvatarFor(profile.nickname.ifBlank { "我" }, profile.avatarPath, 36.dp) },
                    )
                    members.forEach { member ->
                        val isVirtual = virtuals.any { it.id == member.id }
                        MochiListRow(
                            title = member.name,
                            subtitle = member.subtitle,
                            leading = { MochiAvatarFor(member.name, member.avatarPath, 36.dp) },
                            chevron = true,
                            onClick = {
                                nav.push(if (isVirtual) Routes.virtualProfile(member.id) else Routes.contact(member.id))
                            },
                        )
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- 转发 share sheet（MochiShareSheet）
    val forward = forwardMessage
    MochiShareSheet(
        state = shareSheet,
        preview = MochiSharePreview(
            title = forward?.let { messagePreviewText(it) }?.take(28) ?: "转发消息",
            subtitle = forward?.let { message -> if (message.outgoing) "我发送的消息" else "${message.senderName.ifBlank { "对方" }} 的消息" } ?: "选择要转发到的会话",
            optionsLabel = "复制内容",
            onOptionsClick = {
                val msg = forward
                if (msg != null) {
                    clipboard.setText(AnnotatedString(msg.text.ifBlank { messagePreviewText(msg) }))
                    toast.show("已复制")
                }
            },
        ),
        contacts = conversations.filter { it.id != conversationId }.map { target ->
            val (targetTitle, targetAvatar) = conversationLabel(target)
            MochiShareContact(
                id = target.id,
                name = targetTitle,
                channelLabel = when (target.kind) {
                    ConversationKind.Group -> "群聊"
                    ConversationKind.Direct, ConversationKind.Virtual -> "好友"
                },
                avatar = { MochiAvatarFor(targetTitle, targetAvatar, 48.dp) },
                onClick = {
                    val msg = forward
                    shareSheet.hide()
                    if (msg != null) {
                        scope.launch {
                            runCatching {
                                graph.chat.sendMessage(
                                    conversationId = target.id,
                                    senderId = profile.id.ifBlank { ME_ID },
                                    senderName = profile.nickname.ifBlank { "我" },
                                    outgoing = true,
                                    kind = msg.kind,
                                    text = msg.text,
                                    attachments = msg.attachments,
                                )
                            }.onSuccess {
                                toast.show("已转发到「$targetTitle」")
                            }.onFailure { error ->
                                toast.show("转发失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
                            }
                        }
                    }
                },
            )
        }.toImmutableList(),
        targets = persistentListOf(
            MochiShareTarget(
                id = "copy",
                label = "复制文本",
                icon = { MochiLucideIcon("copy") },
                onClick = {
                    val msg = forward
                    if (msg != null) {
                        clipboard.setText(AnnotatedString(msg.text.ifBlank { messagePreviewText(msg) }))
                        toast.show("已复制")
                    }
                    shareSheet.hide()
                },
            ),
        ),
        actions = persistentListOf<MochiShareAction>(),
    )
}

@Composable
private fun MessageBubbleBlock(
    message: Message,
    position: MochiMessagePosition,
    isLastOutgoing: Boolean,
    showSender: Boolean,
    graph: AppGraph,
    lightbox: MochiLightboxState,
    onReply: (Message) -> Unit,
    onForward: (Message) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val toast = LocalToast.current
    val clipboard = LocalClipboardManager.current
    val bubbleShape = MochiMessageBubbleDefaults.shape(message.outgoing, position)
    val browser = LocalBrowser.current
    val firstImagePath = message.attachments.firstOrNull { it.isImage }?.path
    val linkUrl = remember(message.text) { Regex("https?://\\S+").find(message.text)?.value }

    val menuItems = remember(message.id, message.outgoing, message.kind, message.text, linkUrl, message.status, message.isLocalPending) {
        val list = mutableListOf<MochiItem>()
        if (linkUrl != null) {
            list += MochiItem(
                label = "在浏览器中打开",
                icon = { tint -> MochiLucideIcon("globe", tint = tint) },
                onClick = { browser.open(linkUrl) },
            )
        }
        list += MochiItem(
            label = "复制",
            icon = { tint -> MochiLucideIcon("copy", tint = tint) },
            onClick = {
                clipboard.setText(AnnotatedString(message.text.ifBlank { messagePreviewText(message) }))
                toast.show("已复制")
            },
        )
        list += MochiItem(
            label = "引用",
            icon = { tint -> MochiLucideIcon("reply", tint = tint) },
            onClick = { onReply(message) },
        )
        list += MochiItem(
            label = "转发",
            icon = { tint -> MochiLucideIcon("forward", tint = tint) },
            onClick = { onForward(message) },
        )
        if (message.outgoing && message.isLocalPending && message.status == MessageStatus.Failed) {
            list += MochiItem(
                label = "重新发送",
                icon = { tint -> MochiLucideIcon("rotate-ccw", tint = tint) },
                onClick = { scope.launch { graph.chat.retryMessage(message.id) } },
            )
        }
        if (message.outgoing) {
            list += MochiItem(
                label = "撤回",
                divider = true,
                icon = { tint -> MochiLucideIcon("rotate-ccw", tint = tint) },
                onClick = {
                    scope.launch {
                        graph.chat.recallMessage(message.id)
                        toast.show("已撤回消息")
                    }
                },
            )
        }
        list += MochiItem(
            label = "删除",
            destructive = true,
            divider = !message.outgoing,
            icon = { tint -> MochiLucideIcon("trash-2", tint = tint) },
            onClick = { scope.launch { graph.chat.deleteMessage(message.id) } },
        )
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
            horizontalAlignment = if (message.outgoing) Alignment.End else Alignment.Start,
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            if (showSender) {
                Text(
                    text = message.senderName.ifBlank { "群成员" },
                    style = MochiTheme.textStyles.footnote.emphasized(),
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.padding(horizontal = 8.dp),
                )
            }
            MochiContextMenu(
                items = menuItems,
                shape = bubbleShape,
                cornerRadius = 20.dp,
                previewCornerRadius = 24.dp,
                onPreviewClick = when {
                    firstImagePath != null -> ({ lightbox.open(firstImagePath) })
                    linkUrl != null -> ({ browser.open(linkUrl) })
                    else -> null
                },
                preview = when {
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
                        if (replyQuote == null) {
                            MochiMessageBubble(
                                outgoing = message.outgoing,
                                position = position,
                            ) {
                                if (message.outgoing) {
                                    Text(
                                        text = message.text,
                                        style = MochiTheme.textStyles.body,
                                        color = LocalContentColor.current,
                                    )
                                } else {
                                    MochiBlurRevealText(
                                        text = message.text,
                                        style = MochiTheme.textStyles.body,
                                        color = LocalContentColor.current,
                                        unit = MochiBlurRevealUnit.Character,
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
                                    if (message.outgoing) {
                                        Text(
                                            text = message.text,
                                            style = MochiTheme.textStyles.body,
                                            color = LocalContentColor.current,
                                        )
                                    } else {
                                        MochiBlurRevealText(
                                            text = message.text,
                                            style = MochiTheme.textStyles.body,
                                            color = LocalContentColor.current,
                                            unit = MochiBlurRevealUnit.Character,
                                        )
                                    }
                                }
                            }
                        }
                    }

                    MessageKind.Image -> {
                        MochiMessageBubble(
                            outgoing = message.outgoing,
                            position = position,
                            contentPadding = PaddingValues(4.dp),
                        ) {
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                replyQuote?.invoke()
                                val images = message.attachments.filter { it.isImage }
                                if (images.size == 1) {
                                    val att = images.first()
                                    Box(
                                        modifier = Modifier
                                            .size(width = 210.dp, height = 160.dp)
                                            .mochiLightboxSource(lightbox, key = att.path, cornerRadius = 14.dp)
                                            .clip(MochiRoundedRectangle(14.dp))
                                            .clickable { lightbox.open(att.path) },
                                    ) {
                                        MediaImage(
                                            path = att.path,
                                            modifier = Modifier.fillMaxSize(),
                                            contentDescription = "图片",
                                            maxSize = 512,
                                        )
                                    }
                                } else {
                                    MochiCarousel(
                                        pageCount = images.size,
                                        height = 204.dp,
                                        modifier = Modifier.width(236.dp),
                                        showPageControl = images.size > 1,
                                    ) { page ->
                                        val att = images[page]
                                        Box(
                                            modifier = Modifier
                                                .fillMaxSize()
                                                .mochiLightboxSource(lightbox, key = att.path, cornerRadius = 24.dp)
                                                .clickable { lightbox.open(att.path) },
                                        ) {
                                            MediaImage(
                                                path = att.path,
                                                modifier = Modifier.fillMaxSize(),
                                                contentDescription = "图片 ${page + 1}",
                                                maxSize = 512,
                                            )
                                        }
                                    }
                                }
                                if (message.text.isNotBlank()) {
                                    Text(
                                        text = message.text,
                                        style = MochiTheme.textStyles.body,
                                        color = LocalContentColor.current,
                                        modifier = Modifier.padding(horizontal = 6.dp, vertical = 4.dp),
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
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                                    ) {
                                        MochiLucideIcon("file-text", size = 28.dp, tint = LocalContentColor.current)
                                        Column(Modifier.widthIn(max = 190.dp)) {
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
                                    MochiLucideIcon("mic", size = 20.dp, tint = LocalContentColor.current)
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
