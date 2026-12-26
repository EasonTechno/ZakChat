package com.zakchat.android.ui.screens

import android.graphics.Bitmap
import android.graphics.Canvas as AndroidCanvas
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import android.graphics.RectF
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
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
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.zakchat.android.EditorRequest
import com.zakchat.android.EditorTarget
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.loadMediaBitmap
import kotlinx.collections.immutable.persistentListOf
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import ui.feice.mochi.basic.MochiActivityIndicator
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiBottomToolbar
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonGroup
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiIconButton
import ui.feice.mochi.basic.MochiIntensitySlider
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSlider
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.navigation.MochiTitleBar
import ui.feice.mochi.picker.MochiColorWell
import ui.feice.mochi.theme.MochiDefaults
import ui.feice.mochi.theme.MochiTheme
import java.util.Locale
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt

/**
 * G1 图片编辑页（owner 批准的方案 C 唯一豁免）：
 * - 外壳控件 100% 使用 mochi 发布组件（MochiTitleBar / MochiSegmentedControl / MochiChipGroup /
 *   MochiSlider / MochiIntensitySlider / MochiColorWell → MochiColorPickerSheet / MochiBottomToolbar /
 *   MochiButtonGroup / MochiLoadingButton / MochiSheet / MochiDialog / MochiEmptyState）；
 * - 仅中间的「编辑画布」为自写 Compose Canvas（裁剪框手势、旋转/翻转、滤镜与亮度对比度、
 *   涂鸦与马赛克、导出渲染），是本项目唯一允许自写的视觉部分；
 * - 处理完全离线在本机完成，导出 JPEG/PNG 到应用媒体目录，并加入聊天附件或朋友圈草稿。
 */

private enum class EditorTool(val label: String, val icon: String) {
    Crop("裁剪", "crop"),
    Filter("滤镜", "sparkles"),
    Adjust("调整", "sliders-horizontal"),
    Doodle("涂鸦", "brush"),
    Mosaic("马赛克", "grid-3x3"),
}

private enum class CropRatio(val label: String, val ratio: Float?) {
    Free("自由", null),
    Square("1:1", 1f),
    FourThree("4:3", 4f / 3f),
    ThreeFour("3:4", 3f / 4f),
    Wide("16:9", 16f / 9f),
    Portrait("9:16", 9f / 16f),
}

private enum class FilterPreset(
    val label: String,
    val saturation: Float,
    val tintR: Float,
    val tintG: Float,
    val tintB: Float,
    val contrast: Float = 1f,
) {
    Original("原图", 1f, 0f, 0f, 0f),
    Mono("黑白", 0f, 0f, 0f, 0f, contrast = 1.06f),
    Warm("暖阳", 1.08f, 14f, 4f, -10f),
    Cool("冷调", 1.05f, -8f, 2f, 14f),
    Vintage("复古", 0.72f, 18f, 8f, -12f, contrast = 0.96f),
    Vivid("鲜明", 1.45f, 2f, 0f, -2f, contrast = 1.08f),
}

private enum class StrokeTool { Doodle, Mosaic }

private data class DrawStroke(
    val tool: StrokeTool,
    val colorArgb: Int,
    val widthNorm: Float,
    val points: List<Offset>,
)

private data class EditState(
    val rotationQuarterTurns: Int = 0,
    val flipHorizontal: Boolean = false,
    val crop: RectF? = null,
    val ratio: CropRatio = CropRatio.Free,
    val filter: FilterPreset = FilterPreset.Original,
    val filterIntensity: Float = 1f,
    val brightness: Float = 0f,
    val contrast: Float = 1f,
    val saturation: Float = 1f,
    val strokes: List<DrawStroke> = emptyList(),
) {
    val hasEdits: Boolean
        get() = rotationQuarterTurns != 0 || flipHorizontal || crop != null ||
            filter != FilterPreset.Original || filterIntensity != 1f ||
            brightness != 0f || contrast != 1f || saturation != 1f || strokes.isNotEmpty()
}

private data class PreviewParams(
    val rotation: Int,
    val flip: Boolean,
    val crop: RectF?,
    val filter: FilterPreset,
    val filterIntensity: Float,
    val brightness: Float,
    val contrast: Float,
    val saturation: Float,
    val applyCrop: Boolean,
)

private class MosaicSample(val pixels: IntArray, val cols: Int, val rows: Int) {
    fun colorAt(nx: Float, ny: Float): Int {
        val x = (nx.coerceIn(0f, 0.9999f) * cols).toInt().coerceIn(0, cols - 1)
        val y = (ny.coerceIn(0f, 0.9999f) * rows).toInt().coerceIn(0, rows - 1)
        return pixels[y * cols + x] or (0xFF shl 24)
    }
}

private data class RenderData(
    val image: ImageBitmap,
    val bitmapWidth: Int,
    val bitmapHeight: Int,
    val sample: MosaicSample,
)

private sealed interface SourceState {
    data object Loading : SourceState
    data class Ready(val image: ImageBitmap, val bitmap: Bitmap) : SourceState
    data object Failed : SourceState
}

@Composable
fun ImageEditorScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    val density = LocalDensity.current
    val request = graph.editor.request.collectAsState().value

    BackHandler(enabled = true) {
        graph.editor.finish()
        nav.pop()
    }

    if (request == null) {
        MochiLazyCompactTitleScaffold(title = "编辑图片", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "没有待编辑的图片",
                    message = "请从聊天输入栏或朋友圈发布页选择图片。",
                    icon = { MochiLucideIcon("image", size = 48.dp) },
                    action = {
                        MochiButton(onClick = { nav.pop() }) {
                            Text("返回")
                        }
                    },
                )
            }
        }
        return
    }

    EditorContent(
        request = request,
        graph = graph,
        nav = nav,
        toast = toast,
        scope = scope,
        context = context,
        density = density,
    )
}

@Composable
private fun EditorContent(
    request: EditorRequest,
    graph: com.zakchat.android.AppGraph,
    nav: ui.feice.mochi.navigation.MochiNavigator,
    toast: ui.feice.mochi.basic.MochiToastState,
    scope: kotlinx.coroutines.CoroutineScope,
    context: android.content.Context,
    density: androidx.compose.ui.unit.Density,
) {
    val sources = request.sources
    var currentIndex by rememberSaveable(request) { mutableIntStateOf(0) }
    val safeIndex = currentIndex.coerceIn(0, (sources.size - 1).coerceAtLeast(0))
    val currentSource = sources.getOrNull(safeIndex).orEmpty()

    var savedCount by remember(request) { mutableIntStateOf(0) }
    var tool by remember(request, safeIndex) { mutableStateOf(EditorTool.Crop) }
    var state by remember(request, safeIndex) { mutableStateOf(EditState()) }
    val undoStack = remember(request, safeIndex) { mutableStateListOf<EditState>() }
    val redoStack = remember(request, safeIndex) { mutableStateListOf<EditState>() }
    var cropDraft by remember(request, safeIndex) { mutableStateOf<RectF?>(null) }
    var inkColor by remember(request, safeIndex) { mutableStateOf(Color(0xFFE53935)) }
    var brushWidthDraft by remember(request, safeIndex) { mutableFloatStateOf(0.016f) }
    var mosaicSizeDraft by remember(request, safeIndex) { mutableFloatStateOf(0.05f) }
    var brightnessDraft by remember(request, safeIndex) { mutableFloatStateOf(0f) }
    var contrastDraft by remember(request, safeIndex) { mutableFloatStateOf(1f) }
    var saturationDraft by remember(request, safeIndex) { mutableFloatStateOf(1f) }
    var filterIntensityDraft by remember(request, safeIndex) { mutableFloatStateOf(1f) }
    var currentStroke by remember(request, safeIndex) { mutableStateOf<DrawStroke?>(null) }
    val activePoints = remember(request, safeIndex) { mutableListOf<Offset>() }
    var activeStrokeTool by remember(request, safeIndex) { mutableStateOf(StrokeTool.Doodle) }
    var activeStrokeWidth by remember(request, safeIndex) { mutableFloatStateOf(0.016f) }
    var stageSize by remember { mutableStateOf(IntSize.Zero) }
    var saving by remember { mutableStateOf(false) }
    var resetDialog by remember { mutableStateOf(false) }
    val infoSheet = rememberMochiSheetState()

    fun commit(next: EditState) {
        if (next == state) return
        undoStack.add(state)
        if (undoStack.size > 50) undoStack.removeAt(0)
        redoStack.clear()
        state = next
    }

    fun undo() {
        if (undoStack.isEmpty()) return
        val previous = undoStack.removeAt(undoStack.lastIndex)
        redoStack.add(state)
        cropDraft = null
        state = previous
    }

    fun redo() {
        if (redoStack.isEmpty()) return
        val next = redoStack.removeAt(redoStack.lastIndex)
        undoStack.add(state)
        cropDraft = null
        state = next
    }

    fun commitAdjust() {
        commit(
            state.copy(
                brightness = brightnessDraft,
                contrast = contrastDraft,
                saturation = saturationDraft,
                filterIntensity = filterIntensityDraft,
            ),
        )
    }

    // 撤销 / 重做 / 外部状态变化后同步滑块草稿
    LaunchedEffect(state.brightness, state.contrast, state.saturation, state.filterIntensity) {
        brightnessDraft = state.brightness
        contrastDraft = state.contrast
        saturationDraft = state.saturation
        filterIntensityDraft = state.filterIntensity
    }

    // 滤镜强度使用 MochiIntensitySlider（无 finished 回调）：停止拖动 280ms 后写入一次撤销点
    LaunchedEffect(filterIntensityDraft) {
        if (abs(filterIntensityDraft - state.filterIntensity) > 0.001f) {
            delay(280)
            if (abs(filterIntensityDraft - state.filterIntensity) > 0.001f) {
                commit(state.copy(filterIntensity = filterIntensityDraft))
            }
        }
    }

    // 来源图：G2 决策后的 Coil 负责解码 / 缓存，编辑器内转为 android Bitmap 处理
    val sourceState by produceState<SourceState>(SourceState.Loading, currentSource) {
        value = withContext(Dispatchers.Default) {
            if (currentSource.isBlank()) {
                SourceState.Failed
            } else {
                val image = loadMediaBitmap(context, graph, currentSource, 2048)
                val bitmap = image?.let { runCatching { it.asAndroidBitmap() }.getOrNull() }
                if (image != null && bitmap != null) SourceState.Ready(image, bitmap) else SourceState.Failed
            }
        }
    }
    val sourceBitmap = (sourceState as? SourceState.Ready)?.bitmap

    // 预览源（限制到 960px，拖动滑块时保持流畅）；导出仍用完整分辨率 sourceBitmap
    val previewSource by produceState<Bitmap?>(initialValue = null, sourceBitmap) {
        value = withContext(Dispatchers.Default) { sourceBitmap?.let { limitBitmap(it, 960) } }
    }

    val previewParams = remember(
        state.rotationQuarterTurns,
        state.flipHorizontal,
        state.crop,
        state.filter,
        filterIntensityDraft,
        brightnessDraft,
        contrastDraft,
        saturationDraft,
        tool,
    ) {
        PreviewParams(
            rotation = state.rotationQuarterTurns,
            flip = state.flipHorizontal,
            crop = state.crop,
            filter = state.filter,
            filterIntensity = filterIntensityDraft,
            brightness = brightnessDraft,
            contrast = contrastDraft,
            saturation = saturationDraft,
            applyCrop = tool != EditorTool.Crop,
        )
    }

    val renderData by produceState<RenderData?>(initialValue = null, previewSource, previewParams) {
        val src = previewSource
        if (src == null) {
            value = null
            return@produceState
        }
        value = withContext(Dispatchers.Default) {
            val params = previewParams
            val renderState = state.copy(
                rotationQuarterTurns = params.rotation,
                flipHorizontal = params.flip,
                crop = params.crop,
                filter = params.filter,
                filterIntensity = params.filterIntensity,
                brightness = params.brightness,
                contrast = params.contrast,
                saturation = params.saturation,
            )
            val processed = runCatching { processBase(src, renderState, params.applyCrop) }.getOrNull()
            if (processed == null) {
                null
            } else {
                RenderData(
                    image = processed.asImageBitmap(),
                    bitmapWidth = processed.width,
                    bitmapHeight = processed.height,
                    sample = sampleMosaic(processed),
                )
            }
        }
    }

    val paddingPx = with(density) { 14.dp.toPx() }
    val displayRect = remember(stageSize, renderData?.bitmapWidth, renderData?.bitmapHeight, paddingPx) {
        val data = renderData
        if (data == null || data.bitmapWidth <= 0 || data.bitmapHeight <= 0 || stageSize.width <= 0 || stageSize.height <= 0) {
            Rect.Zero
        } else {
            fitRect(stageSize, data.bitmapWidth.toFloat() / data.bitmapHeight.toFloat(), paddingPx)
        }
    }
    val imageAspect = if (renderData != null && renderData!!.bitmapHeight > 0) {
        renderData!!.bitmapWidth.toFloat() / renderData!!.bitmapHeight.toFloat()
    } else {
        1f
    }
    val accentColor = MochiTheme.colorScheme.primary
    val inkColorArgb = inkColor.toArgb()

    fun selectRatio(ratio: CropRatio) {
        if (ratio.ratio == null) {
            commit(state.copy(ratio = ratio))
        } else {
            val rect = ratioCropRect(ratio, imageAspect) ?: return
            commit(state.copy(ratio = ratio, crop = rect))
        }
    }

    fun rotateImage(delta: Int) {
        val turns = ((state.rotationQuarterTurns + delta) % 4 + 4) % 4
        commit(state.copy(rotationQuarterTurns = turns, crop = null, ratio = CropRatio.Free))
    }

    fun flipImage() {
        commit(state.copy(flipHorizontal = !state.flipHorizontal, crop = null, ratio = CropRatio.Free))
    }

    fun resetCrop() {
        commit(state.copy(crop = null, ratio = CropRatio.Free, rotationQuarterTurns = 0, flipHorizontal = false))
    }

    fun saveCurrent() {
        val src = sourceBitmap ?: return
        if (saving) return
        saving = true
        val snapshot = state
        val isLast = safeIndex >= sources.lastIndex
        scope.launch {
            val exported = runCatching {
                withContext(Dispatchers.Default) { renderFinalBitmap(src, snapshot) }
            }.getOrNull()
            if (exported == null) {
                saving = false
                toast.show("导出失败，请重试")
                return@launch
            }
            val attachment = runCatching { graph.media.saveEditedBitmap(exported, "edited") }.getOrNull()
            if (attachment == null) {
                saving = false
                toast.show("保存图片失败")
                return@launch
            }
            graph.editor.addResult(request.target, attachment)
            savedCount += 1
            saving = false
            if (!isLast) {
                toast.show("已保存第 ${safeIndex + 1} 张，继续编辑下一张")
                currentIndex = safeIndex + 1
            } else {
                graph.editor.finish()
                toast.show(
                    when (request.target) {
                        is EditorTarget.Chat -> "已保存 $savedCount 张图片到聊天附件"
                        EditorTarget.Moments -> "已保存 $savedCount 张图片到朋友圈草稿"
                    },
                )
                nav.pop()
            }
        }
    }

    Box(Modifier.fillMaxSize().background(MochiDefaults.groupedBackground())) {
        Column(Modifier.fillMaxSize()) {
            MochiTitleBar(
                title = "编辑图片",
                subtitle = "${safeIndex + 1} / ${sources.size} / ${tool.label}",
                navigationIcon = {
                    MochiBackButton(onClick = {
                        graph.editor.finish()
                        nav.pop()
                    })
                },
                actions = {
                    MochiBarIconButton(onClick = { infoSheet.show() }) {
                        MochiLucideIcon("info", contentDescription = "编辑说明")
                    }
                },
            )

            // ---- 唯一的自写视觉部分：Compose Canvas 编辑画布 ----
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .onSizeChanged { stageSize = it }
                    .background(MochiTheme.colorScheme.surfaceContainerLowest),
            ) {
                when {
                    sourceState is SourceState.Loading -> {
                        Column(
                            modifier = Modifier.fillMaxSize(),
                            horizontalAlignment = Alignment.CenterHorizontally,
                            verticalArrangement = Arrangement.Center,
                        ) {
                            MochiActivityIndicator(size = 28.dp)
                            Spacer(Modifier.height(10.dp))
                            Text(
                                text = "正在读取图片…",
                                style = MochiTheme.textStyles.footnote,
                                color = MochiTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }

                    sourceState is SourceState.Failed || renderData == null -> {
                        Box(Modifier.fillMaxSize().padding(24.dp), contentAlignment = Alignment.Center) {
                            MochiEmptyState(
                                title = "无法读取图片",
                                message = "图片可能已被移动或删除，请返回重新选择。",
                                icon = { MochiLucideIcon("circle-alert", size = 48.dp) },
                                action = {
                                    MochiButton(onClick = {
                                        graph.editor.finish()
                                        nav.pop()
                                    }, style = MochiButtonStyle.Tonal) {
                                        Text("返回")
                                    }
                                },
                            )
                        }
                    }

                    else -> {
                        val data = renderData!!
                        Canvas(
                            modifier = Modifier
                                .fillMaxSize()
                                .then(
                                    if (displayRect.width > 0f) {
                                        if (tool == EditorTool.Crop) {
                                            Modifier.pointerInput(tool, displayRect, state.ratio, state.crop, safeIndex) {
                                                val touchRadius = 34.dp.toPx()
                                                var dragMode = -1
                                                var startRect = RectF()
                                                var totalDelta = Offset.Zero
                                                detectDragGestures(
                                                    onDragStart = { offset ->
                                                        if (displayRect.width <= 0f) return@detectDragGestures
                                                        val current = cropDraft ?: state.crop ?: RectF(0f, 0f, 1f, 1f)
                                                        val r = current.toPixelRect(displayRect)
                                                        val corners = listOf(
                                                            Offset(r.left, r.top),
                                                            Offset(r.right, r.top),
                                                            Offset(r.right, r.bottom),
                                                            Offset(r.left, r.bottom),
                                                        )
                                                        val idx = corners.indexOfFirst { (it - offset).getDistance() <= touchRadius }
                                                        dragMode = when {
                                                            idx >= 0 -> idx
                                                            offset.x in r.left..r.right && offset.y in r.top..r.bottom -> 4
                                                            else -> -1
                                                        }
                                                        if (dragMode >= 0) {
                                                            startRect = RectF(current)
                                                            totalDelta = Offset.Zero
                                                            cropDraft = RectF(current)
                                                        }
                                                    },
                                                    onDrag = { change, dragAmount ->
                                                        if (dragMode < 0 || displayRect.width <= 0f || displayRect.height <= 0f) {
                                                            return@detectDragGestures
                                                        }
                                                        change.consume()
                                                        totalDelta += dragAmount
                                                        val dx = totalDelta.x / displayRect.width
                                                        val dy = totalDelta.y / displayRect.height
                                                        cropDraft = computeCropDrag(
                                                            startRect,
                                                            dragMode,
                                                            dx,
                                                            dy,
                                                            state.ratio,
                                                            imageAspect,
                                                        )
                                                    },
                                                    onDragEnd = {
                                                        if (dragMode >= 0) {
                                                            val finalRect = cropDraft
                                                            if (finalRect != null) {
                                                                commit(state.copy(crop = RectF(finalRect)))
                                                            }
                                                        }
                                                        cropDraft = null
                                                        dragMode = -1
                                                    },
                                                    onDragCancel = {
                                                        cropDraft = null
                                                        dragMode = -1
                                                    },
                                                )
                                            }
                                        } else {
                                            Modifier.pointerInput(tool, displayRect, state.strokes.size, safeIndex, inkColorArgb, brushWidthDraft, mosaicSizeDraft) {
                                                detectDragGestures(
                                                    onDragStart = { offset ->
                                                        val norm = displayRect.normalized(offset) ?: return@detectDragGestures
                                                        activeStrokeTool = if (tool == EditorTool.Mosaic) StrokeTool.Mosaic else StrokeTool.Doodle
                                                        activeStrokeWidth = if (activeStrokeTool == StrokeTool.Mosaic) mosaicSizeDraft else brushWidthDraft
                                                        activePoints.clear()
                                                        activePoints.add(norm)
                                                        currentStroke = DrawStroke(
                                                            tool = activeStrokeTool,
                                                            colorArgb = if (activeStrokeTool == StrokeTool.Doodle) inkColorArgb else 0,
                                                            widthNorm = activeStrokeWidth,
                                                            points = listOf(norm),
                                                        )
                                                    },
                                                    onDrag = { change, _ ->
                                                        if (currentStroke == null) return@detectDragGestures
                                                        change.consume()
                                                        val norm = displayRect.normalized(change.position) ?: return@detectDragGestures
                                                        val last = activePoints.lastOrNull()
                                                        if (activePoints.size < 600 && (last == null || (last - norm).getDistance() > 0.0035f)) {
                                                            activePoints.add(norm)
                                                            currentStroke = DrawStroke(
                                                                tool = activeStrokeTool,
                                                                colorArgb = if (activeStrokeTool == StrokeTool.Doodle) inkColorArgb else 0,
                                                                widthNorm = activeStrokeWidth,
                                                                points = activePoints.toList(),
                                                            )
                                                        }
                                                    },
                                                    onDragEnd = {
                                                        val finished = currentStroke
                                                        currentStroke = null
                                                        activePoints.clear()
                                                        if (finished != null && finished.points.isNotEmpty()) {
                                                            commit(state.copy(strokes = state.strokes + finished))
                                                        }
                                                    },
                                                    onDragCancel = {
                                                        currentStroke = null
                                                        activePoints.clear()
                                                    },
                                                )
                                            }
                                        }
                                    } else {
                                        Modifier
                                    },
                                ),
                        ) {
                            val rect = displayRect
                            if (rect.width <= 0f || rect.height <= 0f) return@Canvas
                            drawImage(
                                image = data.image,
                                dstOffset = IntOffset(rect.left.roundToInt(), rect.top.roundToInt()),
                                dstSize = IntSize(rect.width.roundToInt().coerceAtLeast(1), rect.height.roundToInt().coerceAtLeast(1)),
                                filterQuality = FilterQuality.Medium,
                            )

                            if (tool == EditorTool.Crop) {
                                val crop = cropDraft ?: state.crop ?: RectF(0f, 0f, 1f, 1f)
                                val r = crop.toPixelRect(rect)
                                val scrim = Color.Black.copy(alpha = 0.55f)
                                if (r.top > rect.top) drawRect(scrim, Offset(rect.left, rect.top), Size(rect.width, r.top - rect.top))
                                if (r.bottom < rect.bottom) drawRect(scrim, Offset(rect.left, r.bottom), Size(rect.width, rect.bottom - r.bottom))
                                if (r.left > rect.left) drawRect(scrim, Offset(rect.left, r.top), Size(r.left - rect.left, r.height))
                                if (r.right < rect.right) drawRect(scrim, Offset(r.right, r.top), Size(rect.right - r.right, r.height))

                                val gridColor = Color.White.copy(alpha = 0.45f)
                                for (i in 1..2) {
                                    val gx = r.left + r.width * i / 3f
                                    drawLine(gridColor, Offset(gx, r.top), Offset(gx, r.bottom), strokeWidth = 1f)
                                    val gy = r.top + r.height * i / 3f
                                    drawLine(gridColor, Offset(r.left, gy), Offset(r.right, gy), strokeWidth = 1f)
                                }
                                drawRect(
                                    color = Color.White,
                                    topLeft = Offset(r.left, r.top),
                                    size = Size(r.width, r.height),
                                    style = Stroke(width = 2.dp.toPx()),
                                )
                                val handleRadius = 6.dp.toPx()
                                listOf(
                                    Offset(r.left, r.top),
                                    Offset(r.right, r.top),
                                    Offset(r.right, r.bottom),
                                    Offset(r.left, r.bottom),
                                ).forEach { corner ->
                                    drawCircle(Color.White, radius = handleRadius, center = corner)
                                    drawCircle(accentColor, radius = handleRadius * 0.55f, center = corner)
                                }
                            } else {
                                clipRect(rect.left, rect.top, rect.right, rect.bottom) {
                                    state.strokes.forEach { stroke ->
                                        drawEditorStroke(stroke, data.sample, rect)
                                    }
                                    currentStroke?.let { stroke ->
                                        drawEditorStroke(stroke, data.sample, rect)
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // ---- 编辑控件面板：全部 mochi 组件 ----
            Column(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiSegmentedControl(
                    selectedIndex = tool.ordinal,
                    onSelect = { index ->
                        tool = EditorTool.entries[index]
                        cropDraft = null
                        currentStroke = null
                    },
                    items = persistentListOf("裁剪", "滤镜", "调整", "涂鸦", "马赛克"),
                    enabled = sourceState is SourceState.Ready && !saving,
                    modifier = Modifier.fillMaxWidth(),
                )

                when (tool) {
                    EditorTool.Crop -> {
                        MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                            CropRatio.entries.forEach { ratio ->
                                MochiChip(
                                    label = ratio.label,
                                    selected = state.ratio == ratio,
                                    onClick = { selectRatio(ratio) },
                                )
                            }
                        }
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            MochiButtonGroup {
                                MochiIconButton(onClick = { rotateImage(-1) }) {
                                    MochiLucideIcon("rotate-ccw", contentDescription = "向左旋转 90°")
                                }
                                MochiIconButton(onClick = { rotateImage(1) }) {
                                    MochiLucideIcon("rotate-cw", contentDescription = "向右旋转 90°")
                                }
                                MochiIconButton(onClick = { flipImage() }) {
                                    MochiLucideIcon("flip-horizontal", contentDescription = "水平翻转")
                                }
                            }
                            MochiButton(
                                onClick = { resetCrop() },
                                enabled = state.crop != null || state.ratio != CropRatio.Free ||
                                    state.rotationQuarterTurns != 0 || state.flipHorizontal,
                                style = MochiButtonStyle.Tonal,
                            ) {
                                Text("重置裁剪")
                            }
                        }
                    }

                    EditorTool.Filter -> {
                        MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                            FilterPreset.entries.forEach { preset ->
                                MochiChip(
                                    label = preset.label,
                                    selected = state.filter == preset,
                                    onClick = { commit(state.copy(filter = preset)) },
                                )
                            }
                        }
                        MochiIntensitySlider(
                            value = filterIntensityDraft,
                            onValueChange = { filterIntensityDraft = it },
                            enabled = state.filter != FilterPreset.Original,
                            startIcon = { tint -> MochiLucideIcon("sun", size = 18.dp, tint = tint) },
                            endIcon = { tint -> MochiLucideIcon("sparkles", size = 18.dp, tint = tint) },
                        )
                    }

                    EditorTool.Adjust -> {
                        AdjustSliderRow(
                            label = "亮度",
                            valueText = String.format(Locale.getDefault(), "%+d", (brightnessDraft * 100).roundToInt()),
                            value = brightnessDraft,
                            range = -1f..1f,
                            origin = 0f,
                            onChange = { brightnessDraft = it },
                            onFinished = { commitAdjust() },
                        )
                        AdjustSliderRow(
                            label = "对比度",
                            valueText = String.format(Locale.getDefault(), "%.2fx", contrastDraft),
                            value = contrastDraft,
                            range = 0.5f..1.5f,
                            onChange = { contrastDraft = it },
                            onFinished = { commitAdjust() },
                        )
                        AdjustSliderRow(
                            label = "饱和度",
                            valueText = String.format(Locale.getDefault(), "%.2fx", saturationDraft),
                            value = saturationDraft,
                            range = 0f..2f,
                            onChange = { saturationDraft = it },
                            onFinished = { commitAdjust() },
                        )
                    }

                    EditorTool.Doodle -> {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            MochiColorWell(
                                color = inkColor,
                                onColorChange = { inkColor = it },
                                title = "画笔颜色",
                                supportsAlpha = false,
                                size = 40.dp,
                            )
                            Column(Modifier.weight(1f)) {
                                Text(
                                    text = "画笔粗细",
                                    style = MochiTheme.textStyles.footnote,
                                    color = MochiTheme.colorScheme.onSurfaceVariant,
                                )
                                MochiSlider(
                                    value = brushWidthDraft,
                                    onValueChange = { brushWidthDraft = it },
                                    valueRange = 0.004f..0.05f,
                                    modifier = Modifier.fillMaxWidth(),
                                )
                            }
                        }
                        Text(
                            text = "在画布上拖动绘制涂鸦，松开后自动记录可撤销。",
                            style = MochiTheme.textStyles.footnote,
                            color = MochiTheme.colorScheme.onSurfaceVariant,
                        )
                    }

                    EditorTool.Mosaic -> {
                        Column(Modifier.fillMaxWidth()) {
                            Text(
                                text = "马赛克颗粒大小",
                                style = MochiTheme.textStyles.footnote,
                                color = MochiTheme.colorScheme.onSurfaceVariant,
                            )
                            MochiSlider(
                                value = mosaicSizeDraft,
                                onValueChange = { mosaicSizeDraft = it },
                                valueRange = 0.02f..0.12f,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        Text(
                            text = "在画布上涂抹生成马赛克，松开后自动记录可撤销。",
                            style = MochiTheme.textStyles.footnote,
                            color = MochiTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }

            MochiBottomToolbar(
                modifier = Modifier.fillMaxWidth(),
                edgeColor = MochiDefaults.groupedBackground(),
            ) {
                MochiButtonGroup {
                    MochiIconButton(onClick = { undo() }, enabled = undoStack.isNotEmpty() && !saving) {
                        MochiLucideIcon("undo-2", contentDescription = "撤销")
                    }
                    MochiIconButton(onClick = { redo() }, enabled = redoStack.isNotEmpty() && !saving) {
                        MochiLucideIcon("redo-2", contentDescription = "重做")
                    }
                }
                Spacer(Modifier.weight(1f))
                MochiButton(
                    onClick = { resetDialog = true },
                    enabled = state.hasEdits && !saving,
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text("重置")
                }
                Spacer(Modifier.width(8.dp))
                MochiLoadingButton(
                    onClick = { saveCurrent() },
                    text = if (safeIndex < sources.lastIndex) "保存并下一张" else "保存",
                    loading = saving,
                    enabled = sourceState is SourceState.Ready && !saving,
                )
            }
        }
    }

    // ---- 编辑说明 / 导出信息 sheet ----
    MochiSheet(state = infoSheet) {
        MochiSheetHeader(
            title = "图片编辑",
            navigationIcon = {
                MochiBarIconButton(onClick = { infoSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(header = "工具") {
                MochiListRow(
                    title = "裁剪",
                    subtitle = "拖动裁剪框四角，支持自由 / 1:1 / 4:3 / 3:4 / 16:9 / 9:16 与旋转翻转",
                    leading = { MochiLucideIcon("crop") },
                )
                MochiListRow(
                    title = "滤镜与调整",
                    subtitle = "6 种滤镜与强度、亮度 / 对比度 / 饱和度",
                    leading = { MochiLucideIcon("sliders-horizontal") },
                )
                MochiListRow(
                    title = "涂鸦与马赛克",
                    subtitle = "可调画笔颜色 / 粗细与马赛克颗粒，支持撤销重做",
                    leading = { MochiLucideIcon("brush") },
                )
            }
            MochiListSection(header = "保存") {
                MochiListRow(
                    title = "本次待编辑",
                    value = "${sources.size} 张",
                    leading = { MochiLucideIcon("images") },
                )
                MochiListRow(
                    title = "本次已保存",
                    value = "$savedCount 张",
                    leading = { MochiLucideIcon("circle-check") },
                )
                MochiListRow(
                    title = "保存位置",
                    value = if (request.target is EditorTarget.Chat) "聊天附件草稿" else "朋友圈草稿",
                    leading = { MochiLucideIcon("folder") },
                )
                MochiListRow(
                    title = "离线处理",
                    subtitle = "全部在本机完成，导出为 JPEG 保存在应用媒体目录",
                    leading = { MochiLucideIcon("lock") },
                )
            }
            MochiListSection(footer = "编辑画布为 owner 特批的唯一自写视觉部分（G1 方案 C），其余控件全部来自 mochi-compose。返回将丢弃当前未保存的编辑，已保存图片保留在草稿中。") {
                MochiListRow(
                    title = "编辑范围",
                    value = "G1 方案 C",
                    leading = { MochiLucideIcon("sparkles") },
                )
            }
        }
    }

    MochiDialog(
        visible = resetDialog,
        onDismissRequest = { resetDialog = false },
        title = "重置所有调整？",
        message = "裁剪、滤镜、调整、涂鸦与马赛克都会被清除；重置后可再点撤销恢复。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("重置", MochiDialogActionRole.Destructive) {
                commit(EditState())
                cropDraft = null
            },
        ),
    )
}

@Composable
private fun AdjustSliderRow(
    label: String,
    valueText: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    onChange: (Float) -> Unit,
    onFinished: () -> Unit,
    origin: Float? = null,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = label,
            style = MochiTheme.textStyles.footnote,
            color = MochiTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(44.dp),
        )
        MochiSlider(
            value = value,
            onValueChange = onChange,
            valueRange = range,
            origin = origin,
            onValueChangeFinished = onFinished,
            modifier = Modifier.weight(1f),
        )
        Text(
            text = valueText,
            style = MochiTheme.textStyles.footnote,
            color = MochiTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(48.dp),
        )
    }
}

// ------------------------------------------------------------------ 几何辅助（画布交互）

private fun fitRect(container: IntSize, aspect: Float, padding: Float): Rect {
    val availW = (container.width - padding * 2f).coerceAtLeast(1f)
    val availH = (container.height - padding * 2f).coerceAtLeast(1f)
    val safeAspect = aspect.coerceIn(0.05f, 20f)
    var w = availW
    var h = w / safeAspect
    if (h > availH) {
        h = availH
        w = h * safeAspect
    }
    val left = (container.width - w) / 2f
    val top = (container.height - h) / 2f
    return Rect(left, top, left + w, top + h)
}

private fun Rect.normalized(offset: Offset): Offset? {
    if (width <= 0f || height <= 0f) return null
    val nx = (offset.x - left) / width
    val ny = (offset.y - top) / height
    if (nx < -0.08f || nx > 1.08f || ny < -0.08f || ny > 1.08f) return null
    return Offset(nx.coerceIn(0f, 1f), ny.coerceIn(0f, 1f))
}

private fun RectF.toPixelRect(rect: Rect): Rect {
    val w = rect.width
    val h = rect.height
    return Rect(
        rect.left + left * w,
        rect.top + top * h,
        rect.left + right * w,
        rect.top + bottom * h,
    )
}

private fun ratioCropRect(ratio: CropRatio, imageAspect: Float): RectF? {
    val r = ratio.ratio ?: return null
    val k = r / imageAspect.coerceAtLeast(0.001f)
    val wN: Float
    val hN: Float
    if (k <= 1f) {
        hN = 1f
        wN = k
    } else {
        wN = 1f
        hN = 1f / k
    }
    val left = (1f - wN) / 2f
    val top = (1f - hN) / 2f
    return RectF(left, top, left + wN, top + hN)
}

private fun computeCropDrag(
    start: RectF,
    mode: Int,
    dx: Float,
    dy: Float,
    ratio: CropRatio,
    imageAspect: Float,
): RectF {
    val minN = 0.06f
    if (mode == 4) {
        val w = start.width()
        val h = start.height()
        val left = (start.left + dx).coerceIn(0f, 1f - w)
        val top = (start.top + dy).coerceIn(0f, 1f - h)
        return RectF(left, top, left + w, top + h)
    }
    // mode: 0=TL, 1=TR, 2=BR, 3=BL；对角为锚点
    val anchorX = if (mode == 0 || mode == 3) start.right else start.left
    val anchorY = if (mode == 0 || mode == 1) start.bottom else start.top
    val cornerX0 = if (mode == 0 || mode == 3) start.left else start.right
    val cornerY0 = if (mode == 0 || mode == 1) start.top else start.bottom
    val dirX = if (mode == 0 || mode == 3) -1f else 1f
    val dirY = if (mode == 0 || mode == 1) -1f else 1f
    val cx = (cornerX0 + dx).coerceIn(0f, 1f)
    val cy = (cornerY0 + dy).coerceIn(0f, 1f)
    var wN = ((cx - anchorX) * dirX).coerceAtLeast(0f)
    var hN = ((cy - anchorY) * dirY).coerceAtLeast(0f)
    val maxW = if (dirX < 0f) anchorX else 1f - anchorX
    val maxH = if (dirY < 0f) anchorY else 1f - anchorY
    val r = ratio.ratio
    if (r != null) {
        val k = (r / imageAspect.coerceAtLeast(0.001f)).coerceAtLeast(0.0001f)
        if (wN / k >= hN) hN = wN / k else wN = hN * k
        val maxWN = min(maxW, maxH * k)
        val minWN = min(minN, maxWN)
        wN = wN.coerceIn(minWN, maxWN)
        hN = wN / k
    } else {
        wN = wN.coerceIn(min(minN, maxW), maxW)
        hN = hN.coerceIn(min(minN, maxH), maxH)
    }
    val left = if (dirX < 0f) anchorX - wN else anchorX
    val top = if (dirY < 0f) anchorY - hN else anchorY
    return RectF(left, top, left + wN, top + hN)
}

// ------------------------------------------------------------------ 位图处理（导出与预览共用）

private fun limitBitmap(source: Bitmap, maxDim: Int): Bitmap {
    val longest = max(source.width, source.height)
    if (longest <= maxDim) return source
    val scale = maxDim.toFloat() / longest
    val w = (source.width * scale).toInt().coerceAtLeast(1)
    val h = (source.height * scale).toInt().coerceAtLeast(1)
    return Bitmap.createScaledBitmap(source, w, h, true)
}

private fun contrastMatrix(c: Float): ColorMatrix = ColorMatrix(
    floatArrayOf(
        c, 0f, 0f, 0f, (1f - c) * 127.5f,
        0f, c, 0f, 0f, (1f - c) * 127.5f,
        0f, 0f, c, 0f, (1f - c) * 127.5f,
        0f, 0f, 0f, 1f, 0f,
    ),
)

private fun buildColorMatrix(state: EditState): ColorMatrix {
    val filter = state.filter
    val k = state.filterIntensity.coerceIn(0f, 1f)
    val matrix = ColorMatrix()
    matrix.setSaturation(1f + (filter.saturation - 1f) * k)
    matrix.postConcat(
        ColorMatrix(
            floatArrayOf(
                1f, 0f, 0f, 0f, filter.tintR * k,
                0f, 1f, 0f, 0f, filter.tintG * k,
                0f, 0f, 1f, 0f, filter.tintB * k,
                0f, 0f, 0f, 1f, 0f,
            ),
        ),
    )
    matrix.postConcat(contrastMatrix(1f + (filter.contrast - 1f) * k))
    matrix.postConcat(ColorMatrix().apply { setSaturation(state.saturation.coerceIn(0f, 2f)) })
    matrix.postConcat(contrastMatrix(state.contrast.coerceIn(0.2f, 2f)))
    val b = state.brightness.coerceIn(-1f, 1f) * 90f
    matrix.postConcat(
        ColorMatrix(
            floatArrayOf(
                1f, 0f, 0f, 0f, b,
                0f, 1f, 0f, 0f, b,
                0f, 0f, 1f, 0f, b,
                0f, 0f, 0f, 1f, 0f,
            ),
        ),
    )
    return matrix
}

private fun orientBitmap(source: Bitmap, turns: Int, flip: Boolean): Bitmap {
    val t = ((turns % 4) + 4) % 4
    val outW = if (t % 2 == 0) source.width else source.height
    val outH = if (t % 2 == 0) source.height else source.width
    val rotated = Bitmap.createBitmap(outW, outH, Bitmap.Config.ARGB_8888)
    val canvas = AndroidCanvas(rotated)
    val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.DITHER_FLAG)
    if (t == 0) {
        canvas.drawBitmap(source, 0f, 0f, paint)
    } else {
        val matrix = android.graphics.Matrix()
        matrix.postRotate((t * 90).toFloat(), outW / 2f, outH / 2f)
        canvas.drawBitmap(source, matrix, paint)
    }
    if (!flip) return rotated
    val flipped = Bitmap.createBitmap(outW, outH, Bitmap.Config.ARGB_8888)
    val fc = AndroidCanvas(flipped)
    fc.save()
    fc.scale(-1f, 1f, outW / 2f, outH / 2f)
    fc.drawBitmap(rotated, 0f, 0f, paint)
    fc.restore()
    return flipped
}

/** 旋转 / 翻转 →（可选）裁剪 → 滤镜与亮度对比度饱和度 → 返回 ARGB_8888 位图。 */
private fun processBase(source: Bitmap, state: EditState, applyCrop: Boolean): Bitmap {
    val oriented = orientBitmap(source, state.rotationQuarterTurns, state.flipHorizontal)
    var working = oriented
    if (applyCrop) {
        val crop = state.crop
        if (crop != null) {
            val w = working.width
            val h = working.height
            val left = (crop.left.coerceIn(0f, 1f) * w).toInt().coerceIn(0, w - 1)
            val top = (crop.top.coerceIn(0f, 1f) * h).toInt().coerceIn(0, h - 1)
            val right = (crop.right.coerceIn(0f, 1f) * w).toInt().coerceIn(left + 1, w)
            val bottom = (crop.bottom.coerceIn(0f, 1f) * h).toInt().coerceIn(top + 1, h)
            if (right - left >= 1 && bottom - top >= 1) {
                working = Bitmap.createBitmap(working, left, top, right - left, bottom - top)
            }
        }
    }
    val out = Bitmap.createBitmap(working.width, working.height, Bitmap.Config.ARGB_8888)
    val paint = Paint(Paint.FILTER_BITMAP_FLAG or Paint.DITHER_FLAG or Paint.ANTI_ALIAS_FLAG)
    paint.colorFilter = ColorMatrixColorFilter(buildColorMatrix(state))
    AndroidCanvas(out).drawBitmap(working, 0f, 0f, paint)
    return out
}

private fun sampleMosaic(bitmap: Bitmap): MosaicSample {
    val cols = 48
    val rows = max(1, (cols.toFloat() * bitmap.height / bitmap.width).roundToInt())
    val scaled = Bitmap.createScaledBitmap(bitmap, cols, rows, true)
    val pixels = IntArray(cols * rows)
    scaled.getPixels(pixels, 0, cols, 0, 0, cols, rows)
    return MosaicSample(pixels, cols, rows)
}

/** 导出最终位图：全分辨率底图 + 涂鸦 / 马赛克笔迹（与预览同一套归一化坐标与采样算法）。 */
private fun renderFinalBitmap(source: Bitmap, state: EditState): Bitmap {
    val base = processBase(source, state, applyCrop = true)
    val output = Bitmap.createBitmap(base.width, base.height, Bitmap.Config.ARGB_8888)
    val canvas = AndroidCanvas(output)
    canvas.drawBitmap(base, 0f, 0f, null)
    if (state.strokes.isEmpty()) return output
    val w = output.width.toFloat()
    val h = output.height.toFloat()
    val minDim = min(w, h)
    val sample = sampleMosaic(base)

    for (stroke in state.strokes) {
        if (stroke.points.isEmpty()) continue
        if (stroke.tool == StrokeTool.Doodle) {
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                style = Paint.Style.STROKE
                strokeCap = Paint.Cap.ROUND
                strokeJoin = Paint.Join.ROUND
                strokeWidth = (stroke.widthNorm * minDim).coerceAtLeast(1f)
                color = stroke.colorArgb
            }
            val first = stroke.points.first()
            if (stroke.points.size == 1) {
                val dot = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    style = Paint.Style.FILL
                    color = stroke.colorArgb
                }
                canvas.drawCircle(first.x * w, first.y * h, paint.strokeWidth / 2f, dot)
            } else {
                val path = android.graphics.Path()
                path.moveTo(first.x * w, first.y * h)
                for (i in 1 until stroke.points.size) {
                    val p = stroke.points[i]
                    path.lineTo(p.x * w, p.y * h)
                }
                canvas.drawPath(path, paint)
            }
        } else {
            val block = (stroke.widthNorm * minDim).coerceAtLeast(6f)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
            val drawn = HashSet<Long>()
            fun stamp(px: Float, py: Float) {
                val cx = kotlin.math.floor(px / block).toInt()
                val cy = kotlin.math.floor(py / block).toInt()
                if (cx < 0 || cy < 0) return
                val key = (cx.toLong() shl 32) or (cy.toLong() and 0xFFFFFFFFL)
                if (!drawn.add(key)) return
                val nx = ((cx + 0.5f) * block / w).coerceIn(0f, 0.999f)
                val ny = ((cy + 0.5f) * block / h).coerceIn(0f, 0.999f)
                paint.color = sample.colorAt(nx, ny)
                canvas.drawRect(cx * block, cy * block, (cx + 1) * block, (cy + 1) * block, paint)
            }
            val first = stroke.points.first()
            stamp(first.x * w, first.y * h)
            for (i in 1 until stroke.points.size) {
                val a = stroke.points[i - 1]
                val b = stroke.points[i]
                val ax = a.x * w
                val ay = a.y * h
                val bx = b.x * w
                val by = b.y * h
                val dist = hypot(bx - ax, by - ay)
                val steps = ceil(dist / (block * 0.45f)).toInt().coerceAtLeast(1).coerceAtMost(400)
                for (s in 1..steps) {
                    val t = s.toFloat() / steps
                    stamp(ax + (bx - ax) * t, ay + (by - ay) * t)
                }
            }
        }
    }
    return output
}

// ------------------------------------------------------------------ Compose Canvas 笔迹绘制

private fun DrawScope.drawEditorStroke(stroke: DrawStroke, sample: MosaicSample, rect: Rect) {
    if (stroke.points.isEmpty()) return
    val minDim = min(rect.width, rect.height)
    if (stroke.tool == StrokeTool.Doodle) {
        val path = Path()
        val first = stroke.points.first()
        val fx = rect.left + first.x * rect.width
        val fy = rect.top + first.y * rect.height
        path.moveTo(fx, fy)
        if (stroke.points.size == 1) {
            path.lineTo(fx + 0.01f, fy)
        } else {
            for (i in 1 until stroke.points.size) {
                val p = stroke.points[i]
                path.lineTo(rect.left + p.x * rect.width, rect.top + p.y * rect.height)
            }
        }
        drawPath(
            path = path,
            color = Color(stroke.colorArgb),
            style = Stroke(
                width = (stroke.widthNorm * minDim).coerceAtLeast(1f),
                cap = StrokeCap.Round,
                join = StrokeJoin.Round,
            ),
        )
    } else {
        val block = (stroke.widthNorm * minDim).coerceAtLeast(6f)
        val drawn = HashSet<Long>()
        fun stamp(nx: Float, ny: Float) {
            val px = rect.left + nx * rect.width
            val py = rect.top + ny * rect.height
            val cx = kotlin.math.floor((px - rect.left) / block).toInt()
            val cy = kotlin.math.floor((py - rect.top) / block).toInt()
            if (cx < 0 || cy < 0 || rect.left + cx * block >= rect.right || rect.top + cy * block >= rect.bottom) return
            val key = (cx.toLong() shl 32) or (cy.toLong() and 0xFFFFFFFFL)
            if (!drawn.add(key)) return
            val sx = ((cx + 0.5f) * block / rect.width).coerceIn(0f, 0.999f)
            val sy = ((cy + 0.5f) * block / rect.height).coerceIn(0f, 0.999f)
            drawRect(
                color = Color(sample.colorAt(sx, sy)),
                topLeft = Offset(rect.left + cx * block, rect.top + cy * block),
                size = Size(block + 0.5f, block + 0.5f),
            )
        }
        val first = stroke.points.first()
        stamp(first.x, first.y)
        for (i in 1 until stroke.points.size) {
            val a = stroke.points[i - 1]
            val b = stroke.points[i]
            val ax = rect.left + a.x * rect.width
            val ay = rect.top + a.y * rect.height
            val bx = rect.left + b.x * rect.width
            val by = rect.top + b.y * rect.height
            val dist = hypot(bx - ax, by - ay)
            val steps = ceil(dist / (block * 0.45f)).toInt().coerceAtLeast(1).coerceAtMost(400)
            for (s in 1..steps) {
                val t = s.toFloat() / steps
                stamp(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
            }
        }
    }
}
