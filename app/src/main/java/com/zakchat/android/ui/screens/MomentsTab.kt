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
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MediaImage
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatRelativeTime
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.launch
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
import ui.feice.mochi.basic.MochiSharePreview
import ui.feice.mochi.basic.MochiShareSheet
import ui.feice.mochi.basic.MochiShareTarget
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.basic.mochiLightboxSource
import ui.feice.mochi.basic.rememberMochiLightboxState
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.effect.content.MochiExpandableText
import ui.feice.mochi.effect.glass.mochiBackdropSource
import ui.feice.mochi.effect.glass.rememberMochiBackdrop
import ui.feice.mochi.icons.MochiIconStyle
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiEditableGrid
import ui.feice.mochi.list.MochiListCard
import ui.feice.mochi.navigation.MochiLazyLargeTitleScaffold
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
    var sharingMoment by remember { mutableStateOf<Moment?>(null) }
    val clipboard = LocalClipboardManager.current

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
    val captionMap = remember(moments) {
        moments.flatMap { moment ->
            moment.images.map { att -> att.path to "${moment.authorName.ifBlank { authorName }} / ${att.name.ifBlank { "图片" }}" }
        }.toMap()
    }

    Box(Modifier.fillMaxSize()) {
        MochiLazyLargeTitleScaffold(
            title = "朋友圈",
            modifier = Modifier.fillMaxSize().mochiBackdropSource(backdrop),
            subtitle = if (moments.isEmpty()) null else "${moments.size} 条动态",
            actions = {
                MochiBarIconButton(onClick = { nav.push(Routes.MOMENT_COMPOSE) }) {
                    MochiLucideIcon("camera", contentDescription = "发布动态")
                }
            },
            onRefresh = {
                graph.moments.refresh().onFailure { error ->
                    toast.show("同步失败：${error.message ?: "未连接服务端"}")
                }
            },
        ) {
            item(key = "moments-cover") {
                val coverPath = settings.momentsCoverPath
                Column(Modifier.fillMaxWidth()) {
                    Box(
                        Modifier
                            .fillMaxWidth()
                            .height(156.dp)
                            .clip(ui.feice.mochi.shape.MochiRoundedRectangle(24.dp))
                            .background(
                                if (coverPath == null) {
                                    Brush.linearGradient(listOf(cs.primaryContainer, cs.tertiaryContainer))
                                } else {
                                    Brush.linearGradient(listOf(cs.surfaceContainerHigh, cs.surfaceContainerHigh))
                                },
                            ),
                    ) {
                        if (coverPath != null) {
                            MediaImage(
                                path = coverPath,
                                modifier = Modifier.fillMaxSize(),
                                contentDescription = "朋友圈封面",
                                contentScale = ContentScale.Crop,
                                maxSize = 1200,
                            )
                        } else {
                            Column(
                                modifier = Modifier.align(Alignment.Center),
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                MochiLucideIcon("images", size = 30.dp, tint = cs.onPrimaryContainer.copy(alpha = 0.78f))
                                Text(
                                    text = "还没有封面背景",
                                    style = MochiTheme.textStyles.footnote.emphasized(),
                                    color = cs.onPrimaryContainer.copy(alpha = 0.78f),
                                )
                            }
                        }
                        Row(
                            modifier = Modifier.align(Alignment.BottomEnd).padding(10.dp),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            MochiButton(
                                onClick = {
                                    coverPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                                },
                                style = MochiButtonStyle.Tonal,
                            ) {
                                Text(if (coverPath == null) "设置封面" else "更换封面")
                            }
                            if (coverPath != null) {
                                MochiIconButton(
                                    onClick = {
                                        graph.settings.setMomentsCover(null)
                                        toast.show("已恢复默认封面")
                                    },
                                    style = MochiButtonStyle.Tonal,
                                    size = 40.dp,
                                ) {
                                    MochiLucideIcon("rotate-ccw", contentDescription = "恢复默认封面")
                                }
                            }
                        }
                    }
                    Row(
                        Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 4.dp),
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
                        icon = { MochiLucideIcon("images", size = 48.dp) },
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
                        contentScale = ContentScale.Fit,
                        maxSize = 1600,
                    )
                }
            }
        }
    }

    val sharing = sharingMoment
    MochiShareSheet(
        state = shareSheet,
        preview = MochiSharePreview(
            title = sharing?.text?.take(28)?.ifBlank { "图片动态" } ?: "分享动态",
            subtitle = sharing?.let { "${it.authorName.ifBlank { authorName }} / ${formatRelativeTime(it.createdAt)}" } ?: "分享到其他应用或复制内容",
            optionsLabel = "复制文字",
            onOptionsClick = {
                val moment = sharing
                if (moment != null) {
                    clipboard.setText(AnnotatedString(moment.text))
                    toast.show("已复制")
                }
            },
        ),
        targets = persistentListOf(
            MochiShareTarget(
                id = "copy",
                label = "复制文字",
                icon = { MochiLucideIcon("copy") },
                onClick = {
                    val moment = sharing
                    if (moment != null) {
                        clipboard.setText(AnnotatedString(moment.text))
                        toast.show("已复制")
                    }
                    shareSheet.hide()
                },
            ),
        ),
        actions = persistentListOf(),
    )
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
                            icon = { tint -> MochiLucideIcon("copy", tint = tint) },
                        ),
                        if (own) {
                            MochiItem(
                                label = "删除",
                                destructive = true,
                                divider = true,
                                icon = { tint -> MochiLucideIcon("trash-2", tint = tint) },
                            )
                        } else {
                            MochiItem(
                                label = "分享",
                                icon = { tint -> MochiLucideIcon("share-2", tint = tint) },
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
                    MochiLucideIcon("ellipsis", contentDescription = "更多操作")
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
                                icon = { tint -> MochiLucideIcon("image", tint = tint) },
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
                                    modifier = Modifier.fillMaxSize(),
                                    contentDescription = "图片预览",
                                    contentScale = ContentScale.Fit,
                                    maxSize = 1024,
                                )
                            }
                        },
                    ) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(190.dp)
                                .mochiLightboxSource(lightbox, key = att.path, cornerRadius = 20.dp)
                                .clip(ui.feice.mochi.shape.MochiRoundedRectangle(20.dp))
                                .clickable { lightbox.open(att.path) },
                        ) {
                            MediaImage(
                                path = att.path,
                                modifier = Modifier.fillMaxSize(),
                                contentDescription = "动态图片",
                                maxSize = 768,
                            )
                        }
                    }
                } else {
                    MochiEditableGrid(
                        items = moment.images.toImmutableList(),
                        key = { it.id },
                        onMove = { _, _ -> },
                        editing = false,
                        onItemClick = { att -> lightbox.open(att.path) },
                        minColumnWidth = 88.dp,
                        rowHeight = 96.dp,
                        spacing = 6.dp,
                    ) { att, _ ->
                        MochiContextMenu(
                            items = persistentListOf(
                                MochiItem(
                                    label = "查看大图",
                                    icon = { tint -> MochiLucideIcon("image", tint = tint) },
                                    onClick = { lightbox.open(att.path) },
                                ),
                            ),
                            shape = ui.feice.mochi.shape.MochiRoundedRectangle(26.dp),
                            cornerRadius = 26.dp,
                            previewCornerRadius = 26.dp,
                            onPreviewClick = { lightbox.open(att.path) },
                            preview = {
                                Box(
                                    modifier = Modifier
                                        .width(300.dp)
                                        .height(240.dp)
                                        .clip(ui.feice.mochi.shape.MochiRoundedRectangle(24.dp))
                                        .background(MochiTheme.colorScheme.surfaceContainerHighest),
                                ) {
                                    MediaImage(
                                        path = att.path,
                                        modifier = Modifier.fillMaxSize(),
                                        contentDescription = "图片预览",
                                        contentScale = ContentScale.Fit,
                                        maxSize = 1024,
                                    )
                                }
                            },
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxSize()
                                    .mochiLightboxSource(lightbox, key = att.path, cornerRadius = 26.dp),
                            ) {
                                MediaImage(
                                    path = att.path,
                                    modifier = Modifier.fillMaxSize(),
                                    contentDescription = "动态图片",
                                    maxSize = 512,
                                )
                            }
                        }
                    }
                }
            }

            if (!moment.location.isNullOrBlank()) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    MochiLucideIcon("map-pin", size = 14.dp, tint = MochiTheme.colorScheme.onSurfaceVariant)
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
                        MochiLucideIcon(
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
                    leadingIcon = { MochiLucideIcon("message-circle", size = 16.dp) },
                )
                Spacer(Modifier.weight(1f))
                MochiIconButton(onClick = { onShare(moment) }) {
                    MochiLucideIcon("share-2", contentDescription = "分享动态")
                }
            }

            if (moment.comments.isNotEmpty()) {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    moment.comments.forEach { comment ->
                        val deleteMenu = persistentListOf(
                            MochiEditMenuItem(
                                label = "回复",
                                icon = { tint -> MochiLucideIcon("reply", tint = tint, size = 18.dp) },
                            ) {
                                replyToName = comment.authorName
                                commenting = true
                            },
                            MochiEditMenuItem(
                                label = "删除",
                                destructive = true,
                                icon = { tint -> MochiLucideIcon("trash-2", tint = tint, size = 18.dp) },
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
                            MochiAvatarFor(comment.authorName, null, 22.dp)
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
                            MochiLucideIcon("send", size = 16.dp, contentDescription = "发送评论")
                        }
                    },
                )
            }
        }
    }
}
