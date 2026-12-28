package com.zakchat.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.ui.glue.MediaImage
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiCarousel
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSheetState
import ui.feice.mochi.basic.Text
import ui.feice.mochi.effect.shadow.drawMochiShadow
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme

/**
 * 「一打照片」堆叠视觉：多张照片像一摞照片错落叠放（露出边缘、轻微旋转、阴影与层叠），
 * 右下角胶囊显示总张数（如「3 张」），点击整摞展开查看全部。
 */
@Composable
fun PhotoStack(
    images: List<Attachment>,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    width: Dp = 236.dp,
    height: Dp = 184.dp,
) {
    val shadows = MochiTheme.shadows
    val darkTheme = MochiTheme.colorScheme.isDark
    val shadowColor = MochiTheme.colorScheme.shadow
    val corner = MochiRoundedRectangle(18.dp)
    val cornerPx = with(androidx.compose.ui.platform.LocalDensity.current) { 18.dp.toPx() }
    val layers = minOf(images.size, 3)
    Box(
        modifier = modifier
            .size(width = width, height = height)
            .clickable(onClick = onClick),
    ) {
        for (layer in layers - 1 downTo 0) {
            val att = images.getOrNull(layer) ?: continue
            val isFront = layer == 0
            val rotation = when (layer) {
                0 -> -1.2f
                1 -> -5.2f
                else -> 5.6f
            }
            val tx = when (layer) {
                0 -> 0f
                1 -> -10f
                else -> 12f
            }
            val ty = when (layer) {
                0 -> 0f
                1 -> -4f
                else -> -9f
            }
            val scale = when (layer) {
                0 -> 1f
                1 -> 0.955f
                else -> 0.92f
            }
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 22.dp, vertical = 14.dp)
                    .graphicsLayer {
                        transformOrigin = TransformOrigin(0.5f, 0.5f)
                        rotationZ = rotation
                        scaleX = scale
                        scaleY = scale
                        translationX = tx
                        translationY = ty
                    }
                    .drawWithCache {
                        val rect = Rect(0f, 0f, size.width, size.height)
                        onDrawBehind {
                            drawMochiShadow(
                                rect = rect,
                                cornerRadius = cornerPx.coerceAtMost(minOf(size.width, size.height) / 2f),
                                shadow = shadows.low.resolve(this, darkTheme, visibility = if (isFront) 0.9f else 0.7f),
                                color = shadowColor,
                            )
                        }
                    }
                    .clip(corner)
                    .background(MochiTheme.colorScheme.surfaceContainerHigh),
            ) {
                MediaImage(
                    path = att.path,
                    attachmentId = att.remoteId,
                    modifier = Modifier.fillMaxSize(),
                    contentDescription = if (isFront) "照片堆叠" else "照片 ${layer + 1}",
                    contentScale = ContentScale.Crop,
                    maxSize = 768,
                )
            }
        }
        MochiChip(
            label = "${images.size} 张",
            selected = false,
            onClick = onClick,
            modifier = Modifier.align(Alignment.BottomEnd).padding(end = 4.dp, bottom = 2.dp),
        )
    }
}

/** 点击照片堆叠后的全屏/面板查看：MochiCarousel 可左右滑动翻看全部照片。 */
@Composable
fun PhotoViewerSheet(
    state: MochiSheetState,
    images: List<Attachment>,
    title: String = "照片",
) {
    if (images.isEmpty()) return
    MochiSheet(state = state) {
        MochiSheetHeader(
            title = "$title · ${images.size} 张",
            navigationIcon = {
                MochiBarIconButton(onClick = { state.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            Column(
                modifier = Modifier.fillMaxWidth().padding(bottom = 20.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                MochiCarousel(
                    pageCount = images.size,
                    height = 360.dp,
                    modifier = Modifier.fillMaxWidth(),
                    showPageControl = true,
                ) { page ->
                    val att = images.getOrNull(page) ?: return@MochiCarousel
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(horizontal = 14.dp)
                            .clip(MochiRoundedRectangle(22.dp))
                            .background(MochiTheme.colorScheme.surfaceContainerHigh),
                        contentAlignment = Alignment.Center,
                    ) {
                        MediaImage(
                            path = att.path,
                            attachmentId = att.remoteId,
                            modifier = Modifier.fillMaxSize(),
                            contentDescription = "照片 ${page + 1}",
                            contentScale = ContentScale.Fit,
                            maxSize = 1600,
                        )
                    }
                }
            }
        }
    }
}
