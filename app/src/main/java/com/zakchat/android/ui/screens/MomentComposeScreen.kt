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
import androidx.compose.ui.unit.dp
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MediaImage
import com.zakchat.android.ui.glue.Routes
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiRemovableChip
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiEditableGrid
import ui.feice.mochi.list.MochiListCard
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiTheme

/**
 * 朋友圈发布页：文字 + 最多 9 张图片（MochiEditableGrid 拖拽排序 / 移除）+ 定位 + 可见范围。
 * 图片来自系统 Photo Picker / 系统相机，选图后直接进入待发布草稿。
 */
@Composable
fun MomentComposeScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val images by graph.momentDrafts.images.collectAsState()

    var text by rememberSaveable { mutableStateOf("") }
    var visibility by rememberSaveable { mutableStateOf(0) }
    var publishing by remember { mutableStateOf(false) }

    fun importPicked(uris: List<Uri>) {
        if (uris.isEmpty()) return
        scope.launch {
            val current = graph.momentDrafts.images.value.size
            val remaining = (MAX_IMAGES - current).coerceAtLeast(0)
            if (remaining <= 0) {
                toast.show("最多选择 $MAX_IMAGES 张图片")
                return@launch
            }
            val picked = uris.take(remaining)
            if (uris.size > remaining) toast.show("最多选择 $MAX_IMAGES 张图片，已选取前 $remaining 张")
            val imported = picked.mapNotNull { uri -> runCatching { graph.media.importImage(uri, 1600) }.getOrNull() }
            if (imported.isNotEmpty()) graph.momentDrafts.add(imported)
            val failed = picked.size - imported.size
            if (failed > 0) toast.show("有 $failed 张图片读取失败")
        }
    }

    val pickMultiple = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(MAX_IMAGES)) { uris: List<Uri> ->
        importPicked(uris)
    }

    var pendingCameraUri by remember { mutableStateOf<Uri?>(null) }
    val takePicture = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { success ->
        val uri = pendingCameraUri
        pendingCameraUri = null
        if (success && uri != null) importPicked(listOf(uri))
    }

    val canPublish = (text.isNotBlank() || images.isNotEmpty()) && !publishing

    fun publish() {
        if (!canPublish) return
        publishing = true
        scope.launch {
            runCatching {
                graph.moments.publish(
                    text = text,
                    images = images,
                    visibility = if (visibility == 0) "friends" else "public",
                )
            }
                .onSuccess {
                    graph.momentDrafts.clear()
                    publishing = false
                    toast.show("已发布")
                    nav.pop()
                }
                .onFailure { error ->
                    publishing = false
                    toast.show("发布失败：${error.message ?: "未知错误"}")
                }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "发布动态",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "compose-text") {
            MochiTextField(
                value = text,
                onValueChange = { text = it.take(1000) },
                placeholder = "这一刻的想法…",
                singleLine = false,
                maxLines = 6,
                maxLength = 1000,
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item(key = "compose-images") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                if (images.isEmpty()) {
                    MochiListCard {
                        MochiEmptyState(
                            title = "添加图片",
                            message = "从系统相册选择最多 $MAX_IMAGES 张图片，可拖动排序。",
                            icon = { MochiLucideIcon("images", size = 48.dp) },
                            action = {
                                MochiButton(
                                    onClick = { pickMultiple.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                                    style = MochiButtonStyle.Tonal,
                                ) {
                                    Text("选择图片")
                                }
                            },
                        )
                    }
                } else {
                    MochiEditableGrid(
                        items = images.toImmutableList(),
                        key = { it.id },
                        onMove = { from, to -> graph.momentDrafts.move(from, to) },
                        editing = true,
                        minColumnWidth = 88.dp,
                        rowHeight = 96.dp,
                        spacing = 6.dp,
                    ) { att, _ ->
                        Box(
                            modifier = Modifier
                                .fillMaxSize()
                                .padding(0.dp),
                        ) {
                            MediaImage(
                                path = att.path,
                                modifier = Modifier.fillMaxSize(),
                                contentDescription = "待发布图片",
                                maxSize = 512,
                            )
                        }
                    }
                    MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                        images.forEachIndexed { index, att ->
                            MochiRemovableChip(
                                label = "图片 ${index + 1}",
                                onRemove = { graph.momentDrafts.remove(att.id) },
                            )
                        }
                    }
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    MochiButton(
                        onClick = { pickMultiple.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                        enabled = images.size < MAX_IMAGES,
                        style = MochiButtonStyle.Tonal,
                    ) {
                        Text(if (images.size >= MAX_IMAGES) "已达 $MAX_IMAGES 张上限" else "添加图片")
                    }
                    MochiButton(
                        onClick = {
                            if (images.size >= MAX_IMAGES) {
                                toast.show("最多选择 $MAX_IMAGES 张图片")
                            } else {
                                val uri = graph.media.createCameraOutputUri()
                                pendingCameraUri = uri
                                takePicture.launch(uri)
                            }
                        },
                        enabled = images.size < MAX_IMAGES,
                        style = MochiButtonStyle.Tonal,
                    ) {
                        Text("拍摄")
                    }
                }
            }
        }
        item(key = "compose-location") {
            MochiListSection(footer = "图片会先在本地压缩（最长边 1600px / JPEG 质量 85），再通过预签名 URL 直传对象存储。") {
                MochiListRow(
                    title = "图片上传",
                    subtitle = "压缩后直传 MinIO / S3",
                    leading = { MochiLucideIcon("cloud-upload") },
                )
            }
        }
        item(key = "compose-visibility") {
            MochiListSection(header = "可见范围", footer = "选择谁可以看到这条动态。") {
                Column(Modifier.fillMaxWidth().padding(14.dp)) {
                    MochiSegmentedControl(
                        selectedIndex = visibility,
                        onSelect = { visibility = it },
                        items = persistentListOf("好友可见", "公开"),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            }
        }
        item(key = "compose-submit") {
            Box(Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 24.dp), contentAlignment = Alignment.Center) {
                MochiLoadingButton(
                    onClick = { publish() },
                    text = if (images.isEmpty()) "发布动态" else "发布 ${images.size} 张图片",
                    loading = publishing,
                    enabled = canPublish,
                )
            }
        }
    }
}

private const val MAX_IMAGES = 9
