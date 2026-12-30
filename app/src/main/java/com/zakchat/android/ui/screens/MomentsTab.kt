package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.Moment
import com.zakchat.android.ui.glue.GroupAvatarFor
import com.zakchat.android.ui.glue.GroupAvatarMember
import com.zakchat.android.ui.glue.LocalBrowser
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.launchRequest
import com.zakchat.android.ui.glue.MediaImage
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatFullTime
import com.zakchat.android.ui.glue.formatRelativeTime
import com.zakchat.android.ui.glue.hostOf
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiContextMenu
import ui.feice.mochi.basic.MochiEditMenuItem
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiIconButton
import ui.feice.mochi.basic.MochiIconDropdown
import ui.feice.mochi.basic.MochiItem
import ui.feice.mochi.basic.MochiLightbox
import ui.feice.mochi.basic.MochiRemovableChip
import ui.feice.mochi.basic.MochiShareAction
import ui.feice.mochi.basic.MochiShareContact
import ui.feice.mochi.basic.MochiSharePreview
import ui.feice.mochi.basic.MochiShareSheet
import ui.feice.mochi.basic.MochiShareSheetDefaults
import ui.feice.mochi.basic.MochiShareTarget
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.basic.mochiLightboxSource
import ui.feice.mochi.basic.mochiSheetBackdrop
import ui.feice.mochi.basic.rememberMochiLightboxState
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.effect.content.MochiExpandableText
import ui.feice.mochi.effect.glass.mochiBackdropSource
import ui.feice.mochi.effect.glass.rememberMochiBackdrop
import ui.feice.mochi.icons.MochiIconStyle
import com.zakchat.android.ui.icons.SfIcon
import ui.feice.mochi.list.MochiEditableGrid
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListCard
import ui.feice.mochi.list.MochiListIconTile
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.effect.shadow.drawMochiShadow
import ui.feice.mochi.navigation.MochiLazyLargeTitleScaffold
import ui.feice.mochi.theme.MochiDefaults
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

@Composable
fun MomentsTab() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val profile by graph.auth.profile.collectAsState()
    val moments by graph.moments.moments.collectAsState()
    val settings by graph.settings.settings.collectAsState()
    val cs = MochiTheme.colorScheme
    val backdrop = rememberMochiBackdrop()
    val lightbox = rememberMochiLightboxState()
    val shareSheet = rememberMochiSheetState()
    val shareOptionsSheet = rememberMochiSheetState()
    val photoViewer = rememberMochiSheetState()
    val coverSheet = rememberMochiSheetState()
    var viewerPhotos by remember { mutableStateOf<List<Attachment>>(emptyList()) }
    var sharingMoment by remember { mutableStateOf<Moment?>(null) }
    val clipboard = LocalClipboardManager.current
    val context = LocalContext.current
    val browser = LocalBrowser.current
    val favoriteIds by graph.favorites.ids.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()

    val coverPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val imported = graph.media.importImage(uri, 1600)
                if (imported != null) {
                    graph.settings.setMomentsCover(imported.path)
                    toast.show("封面已更新")
                } else {
                    toast.show("封面读取失败")
                }
            }
        }
    }

    val authorName = profile.nickname.ifBlank { "我" }
    val attachmentByPath = remember(moments) { moments.flatMap { it.images }.associateBy { it.path } }
    val captionMap = remember(moments, authorName) {
        moments.flatMap { moment ->
            val author = moment.authorName.ifBlank { authorName }
            moment.images.mapIndexed { index, att ->
                att.path to "${index + 1} / ${moment.images.size} · $author / ${att.name.ifBlank { "图片" }}"
            }
        }.toMap()
    }

    val density = LocalDensity.current
    val statusBarTop = with(density) { WindowInsets.statusBars.getTop(density).toDp() }
    val coverHeight = 276.dp + statusBarTop
    val coverSpacer = 102.dp
    // 登出会清空本地媒体；封面文件已不存在时按未设置封面处理，避免出现空白封面
    val coverPath = settings.momentsCoverPath?.takeIf { raw ->
        raw.startsWith("http://") || raw.startsWith("https://") || java.io.File(raw).exists()
    }
    val momentsListState = rememberLazyListState()
    val coverControlsVisible by remember {
        derivedStateOf {
            momentsListState.firstVisibleItemIndex == 0 && momentsListState.firstVisibleItemScrollOffset < 24
        }
    }
    // 顶部封面随滚动渐隐为页面底色，避免内容滑动到大标题下方时重叠
    val scrollFade by remember {
        derivedStateOf {
            val index = momentsListState.firstVisibleItemIndex
            val offset = momentsListState.firstVisibleItemScrollOffset
            if (index > 0) 1f else (offset / 120f).coerceIn(0f, 1f)
        }
    }
    val pageBackground = MochiDefaults.groupedBackground().copy(alpha = scrollFade)
    val currentCoverVisible by rememberUpdatedState(coverControlsVisible)
    val coverHeightPx = with(density) { coverHeight.toPx() }
    val coverTopGuardPx = with(density) { (statusBarTop + 56.dp).toPx() }

    Box(
        Modifier.fillMaxSize().pointerInput(Unit) {
            // 参考微信朋友圈：长按封面（非顶栏按钮区域）打开封面设置菜单
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                if (!currentCoverVisible || down.isConsumed) return@awaitEachGesture
                if (down.position.y < coverTopGuardPx || down.position.y > coverHeightPx) return@awaitEachGesture
                val pointerId = down.id
                val start = down.position
                val slop = viewConfiguration.touchSlop
                val timeout = viewConfiguration.longPressTimeoutMillis.coerceAtMost(500L)
                val finished = withTimeoutOrNull(timeout) {
                    var keepWaiting = true
                    while (keepWaiting) {
                        val event = awaitPointerEvent(PointerEventPass.Initial)
                        val change = event.changes.firstOrNull { it.id == pointerId }
                        if (change == null || !change.pressed || (change.position - start).getDistance() > slop) {
                            keepWaiting = false
                        }
                    }
                    true
                }
                if (finished == null) coverSheet.show()
            }
        },
    ) {
        MomentsCoverHeader(
            coverPath = coverPath,
            coverHeight = coverHeight,
        )
        MochiLazyLargeTitleScaffold(
            title = "朋友圈",
            background = pageBackground,
            listState = momentsListState,
            modifier = Modifier.fillMaxSize().mochiBackdropSource(backdrop).mochiSheetBackdrop(shareSheet),
            subtitle = if (moments.isEmpty()) null else "${moments.size} 条动态",
            actions = {
                MochiBarIconButton(onClick = { nav.push(Routes.MOMENT_COMPOSE) }) {
                    SfIcon("camera", contentDescription = "发布动态")
                }
            },
            onRefresh = {
                val result = graph.moments.refresh()
                graph.bumpMediaReload()
                result.onFailure { error ->
                    toast.show("同步失败：${(error as? com.zakchat.android.data.remote.ApiException)?.userMessage() ?: error.message ?: "未连接服务端"}")
                }
            },
        ) {
            item(key = "moments-cover") {
                Column(Modifier.fillMaxWidth()) {
                    Spacer(Modifier.height(coverSpacer))
                    Row(
                        Modifier.fillMaxWidth().padding(top = 14.dp, bottom = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        MochiAvatarFor(authorName, profile.avatarPath, 56.dp)
                        Column(Modifier.weight(1f)) {
                            Text(
                                text = authorName,
                                style = MochiTheme.textStyles.headlineSmall.emphasized(),
                                color = MochiTheme.colorScheme.onSurface,
                            )
                            Text(
                                text = profile.bio.ifBlank { "记录此刻，分享生活" },
                                style = MochiTheme.textStyles.footnote,
                                color = MochiTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                        MochiButton(
                            onClick = { nav.push(Routes.MOMENT_COMPOSE) },
                            style = MochiButtonStyle.Tonal,
                        ) {
                            Text("发布")
                        }
                    }
                }
            }
            if (moments.isEmpty()) {
                item(key = "moments-empty") {
                    MochiEmptyState(
                        title = "还没有动态",
                        message = "发布第一条朋友圈，图片与文字会保存在本机。",
                        icon = { SfIcon("images", size = 48.dp) },
                        action = {
                            MochiButton(onClick = { nav.push(Routes.MOMENT_COMPOSE) }) {
                                Text("发布动态")
                            }
                        },
                    )
                }
            } else {
                items(count = moments.size, key = { moments[it].id }) { index ->
                    MomentCard(
                        moment = moments[index],
                        profileName = authorName,
                        profileAvatar = profile.avatarPath,
                        profileId = profile.id,
                        graph = graph,
                        lightbox = lightbox,
                        onShare = {
                            sharingMoment = it
                            shareSheet.show()
                        },
                        onOpenStack = { photos ->
                            viewerPhotos = photos
                            photoViewer.show()
                        },
                    )
                }
            }
        }

        MochiLightbox(
            state = lightbox,
            backdrop = backdrop,
            caption = { key ->
                val path = key as? String
                val caption = if (path != null) captionMap[path] else null
                if (caption != null) {
                    Text(caption, color = Color.White, style = MochiTheme.textStyles.footnote)
                }
            },
        ) { key ->
            val path = key as? String
            if (path != null) {
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    MediaImage(
                        path = path,
                        modifier = Modifier.fillMaxSize(),
                        contentDescription = "动态图片",
                        contentScale = ContentScale.Crop,
                        maxSize = 1600,
                        attachmentId = attachmentByPath[path]?.remoteId,
                    )
                }
            }
        }
        PhotoViewerSheet(state = photoViewer, images = viewerPhotos, title = "照片")
        MochiSheet(state = coverSheet) {
            MochiSheetHeader(
                title = "朋友圈封面",
                navigationIcon = {
                    MochiBarIconButton(onClick = { coverSheet.hide() }) {
                        SfIcon("x", contentDescription = "关闭")
                    }
                },
            )
            MochiSheetContent {
                MochiListSection {
                    MochiListButton(
                        text = if (coverPath == null) "设置封面" else "更换封面",
                        onClick = {
                            coverSheet.hide()
                            coverPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                        },
                    )
                    if (coverPath != null) {
                        MochiListButton(
                            text = "恢复默认封面",
                            destructive = true,
                            onClick = {
                                coverSheet.hide()
                                graph.settings.setMomentsCover(null)
                                toast.show("已恢复默认封面")
                            },
                        )
                    }
                }
            }
        }
    }

    // ---------------------------------------------------------------- 朋友圈分享面板（MochiShareSheet）
    val sharing = sharingMoment
    val sharingText = sharing?.text.orEmpty()
    val sharingUrl = remember(sharing) { findFirstUrl(sharingText) }
    val sharingImages = sharing?.images.orEmpty()
    val favoriteKey = sharing?.let { "moment:${it.id}" }
    val isFavorited = favoriteKey != null && favoriteKey in favoriteIds

    fun copyMomentText() {
        clipboard.setText(AnnotatedString(sharingText))
        toast.show("已复制动态文字")
    }

    fun toggleMomentFavorite() {
        val key = favoriteKey ?: return
        val added = graph.favorites.toggle(key)
        toast.show(if (added) "已收藏" else "已取消收藏")
    }

    fun saveMomentImages() {
        val imageList = sharingImages
        if (imageList.isEmpty()) {
            toast.show("这条动态没有图片")
            return
        }
        scope.launch {
            val saved = withContext(Dispatchers.IO) {
                imageList.all { att -> saveImageToGallery(context, att.path, att.name.ifBlank { "zakchat_${System.currentTimeMillis()}.jpg" }) }
            }
            toast.show(if (saved) "已保存 ${imageList.size} 张图片到相册" else "保存失败")
        }
    }

    val momentCatalog: List<ShareActionMeta> = buildList {
        add(ShareActionMeta("copy", "复制文字", "复制这条动态的文字", group = 0, icon = "copy", defaultPinned = true))
        if (sharingImages.isNotEmpty()) {
            add(ShareActionMeta("save", "保存图片", "保存 ${sharingImages.size} 张图片到相册", group = 0, icon = "download", defaultPinned = true))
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
        if (sharingUrl != null) {
            add(ShareActionMeta("copy-link", "复制链接", sharingUrl.take(56), group = 1, icon = "link"))
            add(ShareActionMeta("open-browser", "在浏览器中打开", hostOf(sharingUrl), group = 1, icon = "globe"))
        }
        val author = sharing?.authorName.orEmpty().ifBlank { authorName }
        add(ShareActionMeta("author", "查看作者", author, group = 1, icon = "user-round", defaultPinned = false))
        if (sharing != null && sharing.authorId == profile.id) {
            add(ShareActionMeta("delete", "删除动态", "删除后不可恢复", group = 2, destructive = true, icon = "trash-2"))
        }
    }
    var momentOrder by remember(sharing?.id) {
        mutableStateOf(loadShareOrder(graph.store, "moment", momentCatalog))
    }
    val momentActions = momentOrder.mapNotNull { item ->
        val meta = momentCatalog.firstOrNull { it.id == item.id } ?: return@mapNotNull null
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
                    "copy" -> copyMomentText()
                    "save" -> saveMomentImages()
                    "bookmark" -> toggleMomentFavorite()
                    "copy-link" -> {
                        val url = sharingUrl
                        if (url != null) {
                            clipboard.setText(AnnotatedString(url))
                            toast.show("已复制链接")
                        }
                    }
                    "open-browser" -> sharingUrl?.let { browser.open(it) }
                    "author" -> {
                        val moment = sharing
                        if (moment != null && moment.authorId == profile.id) {
                            nav.push(Routes.PROFILE_EDIT)
                        } else {
                            toast.show("作者：${moment?.authorName.orEmpty().ifBlank { authorName }}")
                        }
                    }
                    "delete" -> sharing?.let { moment ->
                        scope.launchRequest(toast) {
                            graph.moments.deleteMoment(moment.id)
                            toast.show("已删除动态")
                        }
                    }
                }
            },
        )
    }.toImmutableList()

    fun groupAvatarMembersFor(groupId: String?): List<GroupAvatarMember> {
        val g = graph.findGroup(groupId) ?: return emptyList()
        return (g.memberIds + g.ownerId).distinct().mapNotNull { id ->
            when {
                id == ME_ID -> GroupAvatarMember(profile.nickname.ifBlank { "我" }, profile.avatarPath)
                else -> virtuals.firstOrNull { it.id == id }?.let { GroupAvatarMember(it.name, it.avatarPath) }
                    ?: contacts.firstOrNull { it.id == id }?.let { GroupAvatarMember(it.name, it.avatarPath) }
            }
        }.ifEmpty { listOf(GroupAvatarMember(g.name, null)) }
    }

    suspend fun forwardMomentTo(target: Conversation, targetTitle: String) {
        val moment = sharing ?: return
        val hasImages = moment.images.isNotEmpty()
        graph.chat.sendMessage(
            conversationId = target.id,
            senderId = profile.id.ifBlank { ME_ID },
            senderName = profile.nickname.ifBlank { "我" },
            outgoing = true,
            kind = if (hasImages) MessageKind.Image else MessageKind.Text,
            text = moment.text,
            attachments = moment.images,
        )
        toast.show("已转发动态到「$targetTitle」")
    }

    val momentContacts = buildList {
        conversations.filter { it.impersonatorId == null }.forEach { target ->
            val targetTitle = when (target.kind) {
                ConversationKind.Group -> graph.findGroup(target.groupId)?.name ?: target.title
                ConversationKind.Virtual -> graph.findVirtual(target.peerId)?.name ?: target.title
                ConversationKind.Direct -> graph.findContact(target.peerId)?.name ?: target.title
            }.ifBlank { "未命名会话" }
            val targetAvatar = when (target.kind) {
                ConversationKind.Group -> null
                ConversationKind.Virtual -> graph.findVirtual(target.peerId)?.avatarPath ?: target.avatarPath
                ConversationKind.Direct -> graph.findContact(target.peerId)?.avatarPath ?: target.avatarPath
            }
            add(
                MochiShareContact(
                    id = "conv:${target.id}",
                    name = targetTitle,
                    channelLabel = if (target.kind == ConversationKind.Group) "群聊" else "最近聊天",
                    avatar = {
                        if (target.kind == ConversationKind.Group) {
                            GroupAvatarFor(groupAvatarMembersFor(target.groupId), size = MochiShareSheetDefaults.ContactAvatarSize)
                        } else {
                            MochiAvatarFor(targetTitle, targetAvatar, MochiShareSheetDefaults.ContactAvatarSize)
                        }
                    },
                    onClick = {
                        shareSheet.hide()
                        if (sharing != null) scope.launchRequest(toast) { forwardMomentTo(target, targetTitle) }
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
                            scope.launchRequest(toast) {
                                val target = graph.chat.ensureConversation(
                                    kind = peerKind,
                                    peerId = peerId,
                                    title = peerName,
                                    avatarPath = peerAvatar,
                                )
                                forwardMomentTo(target, peerName)
                            }
                        },
                    ),
                )
            }
        }
    }.toImmutableList()

    val momentTargets = buildList {
        add(
            MochiShareTarget(
                id = "system",
                label = "系统分享",
                icon = { SfIcon("share-2", size = 24.dp, tint = MochiTheme.colorScheme.primary) },
                onClick = {
                    shareSheet.hide()
                    val first = sharingImages.firstOrNull()?.path
                    val text = sharingText.ifBlank { if (sharingImages.isNotEmpty()) "分享图片动态" else "分享动态" }
                    systemShareTextOrImage(context, "分享动态", text, first)
                },
            ),
        )
        add(
            MochiShareTarget(
                id = "copy-text",
                label = "复制文字",
                icon = { SfIcon("copy", size = 24.dp, tint = MochiTheme.colorScheme.secondary) },
                onClick = {
                    shareSheet.hide()
                    copyMomentText()
                },
            ),
        )
        if (sharingImages.isNotEmpty()) {
            add(
                MochiShareTarget(
                    id = "save",
                    label = "保存图片",
                    icon = { SfIcon("download", size = 24.dp, tint = MochiTheme.colorScheme.tertiary) },
                    onClick = {
                        shareSheet.hide()
                        saveMomentImages()
                    },
                ),
            )
        }
        if (sharingUrl != null) {
            add(
                MochiShareTarget(
                    id = "copy-link",
                    label = "复制链接",
                    icon = { SfIcon("link", size = 24.dp, tint = MochiTheme.colorScheme.primary) },
                    onClick = {
                        shareSheet.hide()
                        clipboard.setText(AnnotatedString(sharingUrl))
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
                        browser.open(sharingUrl)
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
                    toggleMomentFavorite()
                },
            ),
        )
    }.toImmutableList()

    MochiShareSheet(
        state = shareSheet,
        preview = MochiSharePreview(
            title = sharing?.let { moment ->
                moment.text.replace('\n', ' ').take(28).ifBlank {
                    if (moment.images.isNotEmpty()) "图片动态（${moment.images.size} 张）" else "我的动态"
                }
            } ?: "分享动态",
            subtitle = sharing?.let { moment ->
                val who = moment.authorName.ifBlank { authorName }
                "$who · ${formatRelativeTime(moment.createdAt)} · ${moment.likeCount} 赞 / ${moment.comments.size} 评论"
            } ?: "选择好友或操作",
            optionsLabel = "动态详情",
            onOptionsClick = {
                shareSheet.hide()
                shareOptionsSheet.show()
            },
            thumbnail = sharing?.let { moment ->
                {
                    val firstImage = moment.images.firstOrNull()
                    if (firstImage != null) {
                        Box(
                            modifier = Modifier
                                .size(MochiShareSheetDefaults.PreviewThumbnailSize)
                                .clip(ui.feice.mochi.shape.MochiRoundedRectangle(MochiShareSheetDefaults.PreviewThumbnailCorner)),
                        ) {
                            MediaImage(
                                path = firstImage.path,
                                attachmentId = firstImage.remoteId,
                                modifier = Modifier.fillMaxSize(),
                                contentDescription = "动态缩略图",
                                contentScale = ContentScale.Crop,
                                maxSize = 256,
                            )
                        }
                    } else {
                        MochiListIconTile(
                            containerColor = MochiTheme.colorScheme.primaryContainer,
                            contentColor = MochiTheme.colorScheme.onPrimaryContainer,
                            size = MochiShareSheetDefaults.PreviewThumbnailSize,
                            cornerRadius = MochiShareSheetDefaults.PreviewThumbnailCorner,
                        ) {
                            SfIcon("images", size = 22.dp, tint = MochiTheme.colorScheme.onPrimaryContainer)
                        }
                    }
                }
            },
        ),
        contacts = momentContacts,
        targets = momentTargets,
        actions = momentActions.toImmutableList(),
        onActionsOrderChange = { updated ->
            val items = updated.map { ShareOrderItem(it.id, it.pinned) }
            momentOrder = items
            saveShareOrder(graph.store, "moment", items)
        },
    )

    MochiSheet(state = shareOptionsSheet) {
        MochiSheetHeader(
            title = "动态详情",
            navigationIcon = {
                MochiBarIconButton(onClick = { shareOptionsSheet.hide() }) {
                    SfIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            val moment = sharing
            MochiListSection(header = "分享内容") {
                MochiListRow(
                    title = "作者",
                    value = moment?.authorName.orEmpty().ifBlank { authorName },
                    leading = { SfIcon("user-round") },
                )
                MochiListRow(
                    title = "发布时间",
                    value = if (moment != null) formatFullTime(moment.createdAt) else "-",
                    leading = { SfIcon("clock") },
                )
                MochiListRow(
                    title = "互动",
                    value = if (moment != null) "${moment.likeCount} 赞 · ${moment.comments.size} 条评论" else "-",
                    leading = { SfIcon("heart") },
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
                        toggleMomentFavorite()
                    },
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text(if (isFavorited) "取消收藏" else "收藏这条动态")
                }
            }
        }
    }
}

/** 朋友圈顶部全宽背景封面（非卡片）：真顶部通栏图 + 上下渐隐蒙层 + 底部投影，与昵称/动态列表区分。 */
@Composable
private fun MomentsCoverHeader(
    coverPath: String?,
    coverHeight: Dp,
    modifier: Modifier = Modifier,
) {
    val cs = MochiTheme.colorScheme
    val shadows = MochiTheme.shadows
    val darkTheme = cs.isDark
    val shadowColor = cs.shadow
    Box(
        modifier = modifier
            .fillMaxWidth()
            .height(coverHeight)
            .drawWithCache {
                val rect = Rect(0f, 0f, size.width, size.height)
                onDrawBehind {
                    drawMochiShadow(
                        rect = rect,
                        cornerRadius = 0f,
                        shadow = shadows.lifted.resolve(this, darkTheme, visibility = 0.95f),
                        color = shadowColor,
                    )
                }
            }
            .background(
                if (coverPath == null) {
                    Brush.verticalGradient(
                        listOf(
                            cs.primaryContainer.copy(alpha = 0.55f),
                            cs.tertiaryContainer.copy(alpha = 0.42f),
                            cs.surfaceContainerHigh,
                        ),
                    )
                } else {
                    Brush.verticalGradient(listOf(cs.surfaceContainerHigh, cs.surfaceContainerHigh))
                },
            ),
    ) {
        if (coverPath != null) {
            MediaImage(
                path = coverPath,
                modifier = Modifier.fillMaxSize(),
                contentDescription = "朋友圈封面",
                contentScale = ContentScale.Crop,
                maxSize = 1400,
            )
            // 顶部轻蒙层：保证大标题/状态栏在任意封面图上都可读
            Box(
                Modifier.matchParentSize().background(
                    Brush.verticalGradient(
                        0f to cs.background.copy(alpha = 0.88f),
                        0.50f to cs.background.copy(alpha = 0.78f),
                        0.66f to cs.background.copy(alpha = 0.28f),
                        0.78f to Color.Transparent,
                    ),
                ),
            )
            // 底部渐隐到页面背景色，图片边缘与下方昵称/动态柔和过渡
            Box(
                Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(84.dp).background(
                    Brush.verticalGradient(listOf(Color.Transparent, cs.background)),
                ),
            )
        } else {
            Column(
                modifier = Modifier.align(Alignment.Center),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                SfIcon("images", size = 30.dp, tint = cs.onSurfaceVariant.copy(alpha = 0.78f))
                Text(
                    text = "还没有封面背景",
                    style = MochiTheme.textStyles.footnote.emphasized(),
                    color = cs.onSurfaceVariant.copy(alpha = 0.78f),
                )
            }
        }
    }
}

@Composable
private fun MomentCard(
    moment: Moment,
    profileName: String,
    profileAvatar: String?,
    profileId: String,
    graph: AppGraph,
    lightbox: ui.feice.mochi.basic.MochiLightboxState,
    onShare: (Moment) -> Unit,
    onOpenStack: (List<Attachment>) -> Unit,
) {
    val scope = rememberCoroutineScope()
    val toast = LocalToast.current
    val clipboard = LocalClipboardManager.current
    val own = moment.isMine || moment.authorId == profileId
    val displayName = moment.authorName.ifBlank { if (own) profileName else "好友" }
    val avatar = moment.authorAvatarPath ?: if (own) profileAvatar else null
    var menuOpen by rememberSaveable(moment.id) { mutableStateOf(false) }
    var commenting by rememberSaveable(moment.id) { mutableStateOf(false) }
    var commentDraft by rememberSaveable(moment.id) { mutableStateOf("") }
    var replyToName by rememberSaveable(moment.id) { mutableStateOf<String?>(null) }

    MochiListCard(modifier = Modifier.fillMaxWidth().padding(bottom = 12.dp)) {
        Column(
            modifier = Modifier.fillMaxWidth().padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                MochiAvatarFor(displayName, avatar, 42.dp)
                Column(Modifier.weight(1f)) {
                    Text(
                        text = displayName,
                        style = MochiTheme.textStyles.subhead.emphasized(),
                        color = MochiTheme.colorScheme.onSurface,
                    )
                    Text(
                        text = formatRelativeTime(moment.createdAt),
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
                MochiIconDropdown(
                    expanded = menuOpen,
                    onExpandedChange = { menuOpen = it },
                    items = persistentListOf(
                        MochiItem(
                            label = "复制文字",
                            icon = { tint -> SfIcon("copy", tint = tint) },
                        ),
                        if (own) {
                            MochiItem(
                                label = "删除",
                                destructive = true,
                                divider = true,
                                icon = { tint -> SfIcon("trash-2", tint = tint) },
                            )
                        } else {
                            MochiItem(
                                label = "分享",
                                icon = { tint -> SfIcon("share-2", tint = tint) },
                            )
                        },
                    ),
                    onItemClick = { index ->
                        if (index == 0) {
                            clipboard.setText(AnnotatedString(moment.text))
                            toast.show("已复制")
                        } else if (own) {
                            scope.launch {
                                runCatching { graph.moments.deleteMoment(moment.id) }
                                    .onSuccess { toast.show("已删除动态") }
                                    .onFailure { e -> toast.show("删除失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}") }
                            }
                        } else {
                            onShare(moment)
                        }
                    },
                ) {
                    SfIcon("ellipsis", contentDescription = "更多操作")
                }
            }

            if (moment.text.isNotBlank()) {
                MochiExpandableText(
                    text = moment.text,
                    initiallyExpanded = false,
                    collapsedLines = 3,
                    expandLabel = "展开",
                    collapseLabel = "收起",
                    style = MochiTheme.textStyles.body,
                    color = MochiTheme.colorScheme.onSurface,
                )
            }

            if (moment.images.isNotEmpty()) {
                if (moment.images.size == 1) {
                    val att = moment.images.first()
                    MochiContextMenu(
                        items = persistentListOf(
                            MochiItem(
                                label = "查看大图",
                                icon = { tint -> SfIcon("image", tint = tint) },
                                onClick = { lightbox.open(att.path) },
                            ),
                        ),
                        shape = ui.feice.mochi.shape.MochiRoundedRectangle(20.dp),
                        cornerRadius = 20.dp,
                        previewCornerRadius = 20.dp,
                        onPreviewClick = { lightbox.open(att.path) },
                        preview = {
                            Box(
                                modifier = Modifier
                                    .width(300.dp)
                                    .height(240.dp)
                                    .clip(ui.feice.mochi.shape.MochiRoundedRectangle(20.dp))
                                    .background(MochiTheme.colorScheme.surfaceContainerHighest),
                            ) {
                                MediaImage(
                                    path = att.path,
                                    attachmentId = att.remoteId,
                                    modifier = Modifier.fillMaxSize(),
                                    contentDescription = "图片预览",
                                    contentScale = ContentScale.Fit,
                                    maxSize = 1024,
                                )
                            }
                        },
                    ) {
                        val rawRatio = if (att.width > 0 && att.height > 0) att.width.toFloat() / att.height.toFloat() else 4f / 3f
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .aspectRatio(rawRatio.coerceIn(0.8f, 1.7f))
                                .mochiLightboxSource(lightbox, key = att.path, cornerRadius = 20.dp)
                                .clip(ui.feice.mochi.shape.MochiRoundedRectangle(20.dp))
                                .clickable { lightbox.open(att.path) },
                        ) {
                            MediaImage(
                                path = att.path,
                                attachmentId = att.remoteId,
                                modifier = Modifier.fillMaxSize(),
                                contentDescription = "动态图片",
                                contentScale = ContentScale.Crop,
                                maxSize = 1024,
                            )
                        }
                    }
                } else {
                    // 多图：一打照片堆叠视觉 + 数量胶囊，点击展开 MochiCarousel 滑动查看全部
                    PhotoStack(
                        images = moment.images,
                        onClick = { onOpenStack(moment.images) },
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
            }

            if (!moment.location.isNullOrBlank()) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    SfIcon("map-pin", size = 14.dp, tint = MochiTheme.colorScheme.onSurfaceVariant)
                    Text(
                        text = moment.location.orEmpty(),
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiChip(
                    label = if (moment.likedByMe) "已赞 ${moment.likeCount}" else "赞 ${moment.likeCount}",
                    selected = moment.likedByMe,
                    onClick = {
                        scope.launch {
                            runCatching { graph.moments.toggleLike(moment.id) }
                                .onFailure { e -> toast.show("操作失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}") }
                        }
                    },
                    leadingIcon = {
                        SfIcon(
                            "heart",
                            size = 16.dp,
                            style = if (moment.likedByMe) MochiIconStyle.Filled else MochiIconStyle.Outline,
                        )
                    },
                )
                MochiChip(
                    label = "评论 ${moment.comments.size}",
                    selected = commenting,
                    onClick = {
                        commenting = !commenting
                        if (!commenting) replyToName = null
                    },
                    leadingIcon = { SfIcon("message-circle", size = 16.dp) },
                )
                Spacer(Modifier.weight(1f))
                MochiIconButton(onClick = { onShare(moment) }) {
                    SfIcon("share-2", contentDescription = "分享动态")
                }
            }

            if (moment.comments.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    moment.comments.forEach { comment ->
                        val deleteMenu = persistentListOf(
                            MochiEditMenuItem(
                                label = "回复",
                                icon = { tint -> SfIcon("reply", tint = tint, size = 18.dp) },
                            ) {
                                replyToName = comment.authorName
                                commenting = true
                            },
                            MochiEditMenuItem(
                                label = "删除",
                                destructive = true,
                                icon = { tint -> SfIcon("trash-2", tint = tint, size = 18.dp) },
                            ) {
                                scope.launch {
                                    runCatching { graph.moments.deleteComment(moment.id, comment.id) }
                                        .onFailure { e -> toast.show("删除失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}") }
                                }
                            },
                        )
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .mochiEditMenu(items = deleteMenu),
                            verticalAlignment = Alignment.Top,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            MochiAvatarFor(comment.authorName, comment.authorAvatarPath, 22.dp)
                            Column(Modifier.weight(1f)) {
                                Text(
                                    text = if (comment.replyToName != null) "${comment.authorName} 回复 ${comment.replyToName}" else comment.authorName,
                                    style = MochiTheme.textStyles.footnote.emphasized(),
                                    color = MochiTheme.colorScheme.primary,
                                )
                                Text(
                                    text = comment.text,
                                    style = MochiTheme.textStyles.footnote,
                                    color = MochiTheme.colorScheme.onSurface,
                                )
                            }
                        }
                    }
                }
            }

            if (commenting) {
                if (replyToName != null) {
                    MochiChipGroup(contentPadding = androidx.compose.foundation.layout.PaddingValues(0.dp)) {
                        MochiRemovableChip(
                            label = "回复 @${replyToName}",
                            onRemove = { replyToName = null },
                        )
                    }
                }
                MochiTextField(
                    value = commentDraft,
                    onValueChange = { commentDraft = it.take(500) },
                    placeholder = if (replyToName != null) "回复 ${replyToName}…" else "写评论…",
                    modifier = Modifier.fillMaxWidth(),
                    trailing = {
                        MochiIconButton(
                            onClick = {
                                val body = commentDraft.trim()
                                if (body.isEmpty()) return@MochiIconButton
                                val target = replyToName
                                scope.launch {
                                    runCatching { graph.moments.addComment(moment.id, body, target) }
                                        .onSuccess {
                                            commentDraft = ""
                                            replyToName = null
                                        }
                                        .onFailure { e -> toast.show("评论失败：${(e as? ApiException)?.userMessage() ?: e.message ?: "未知错误"}") }
                                }
                            },
                            enabled = commentDraft.isNotBlank(),
                            style = MochiButtonStyle.Filled,
                            size = 36.dp,
                        ) {
                            SfIcon("send", size = 16.dp, contentDescription = "发送评论")
                        }
                    },
                )
            }
        }
    }
}
