package com.zakchat.android.ui.screens

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.constrainHeight
import androidx.compose.ui.unit.constrainWidth
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.anim.MochiMotionTokens
import ui.feice.mochi.anim.mochiReduceMotion
import ui.feice.mochi.basic.MochiCardStackDefaults
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.utils.MochiHapticProfile
import ui.feice.mochi.utils.rememberMochiHaptics
import kotlin.math.abs
import kotlin.math.sign

/**
 * 主页卡片堆叠（对齐 mochi [ui.feice.mochi.basic.MochiCardStack] 的视觉与动效语言，
 * 但把交互改成「实体卡片跟手 → 沿手滑动方向飞出 → 轮转到堆底 → 反侧补位」以及
 * 「点击向下铺开为五张垂直列表 / 收起收拢回堆叠」）：
 * - 折叠态：顶卡可横向拖动，随手势位移、旋转、轻微缩放；松手按方向/速度甩出，其余卡片顺次上升一层，
 *   被甩出的卡片从另一侧绕回堆底；未达阈值时带初速度弹簧回弹。
 * - 点击（非按钮区域）或右上角按钮展开：五张卡片按层深错峰向下「铺下来」，展开进度使用 mochi 弹簧档位；
 *   收起时按同一进度顺势收拢回堆叠。
 * - 所有卡片内容由调用方提供，外层圆角、后层压暗与整体高度由本组件按 mochi 卡片堆叠参数计算。
 */
@Composable
fun <T> HomeCardDeck(
    items: List<T>,
    expanded: Boolean,
    onExpandedChange: (Boolean) -> Unit,
    key: (T) -> Any,
    modifier: Modifier = Modifier,
    cardSpacing: Dp = 12.dp,
    cornerRadius: Dp = 26.dp,
    peekOffset: Dp = MochiCardStackDefaults.PeekOffset,
    content: @Composable (T) -> Unit,
) {
    val density = LocalDensity.current
    val scope = rememberCoroutineScope()
    val haptics = rememberMochiHaptics(MochiHapticProfile.IosLike)
    val reduceMotion = mochiReduceMotion()
    val order = remember { mutableStateListOf<T>().apply { addAll(items) } }
    val entries = remember {
        HashMap<Any, DeckEntry>().also { map ->
            items.forEachIndexed { index, item -> map[key(item)] = DeckEntry(index.toFloat()) }
        }
    }
    fun entryOf(item: T): DeckEntry = entries.getOrPut(key(item)) { DeckEntry(0f) }

    val maxBack = (items.size - 1).coerceAtLeast(0).toFloat()
    val cornerShape = remember(cornerRadius) { MochiRoundedRectangle(cornerRadius) }
    val scrimColor = Color.Black.copy(alpha = if (MochiTheme.colorScheme.isDark) 0.34f else 0.08f)

    val expandAnim = remember { Animatable(if (expanded) 1f else 0f) }
    LaunchedEffect(expanded, reduceMotion) {
        val goal = if (expanded) 1f else 0f
        if (reduceMotion) {
            expandAnim.snapTo(goal)
        } else if (expandAnim.targetValue != goal || expandAnim.value != goal) {
            expandAnim.animateTo(goal, if (expanded) MochiMotionTokens.Present else MochiMotionTokens.Settle)
        }
    }

    var transitioning by remember { mutableStateOf(false) }

    fun launchCycle(side: Float, velocityX: Float) {
        if (transitioning) return
        val item = order.firstOrNull() ?: return
        val entry = entryOf(item)
        val width = entry.width.coerceAtLeast(1f)
        transitioning = true
        scope.launch {
            if (reduceMotion) {
                entry.offsetX.snapTo(side * width * 1.45f)
            } else {
                // 沿手指滑动方向飞出：保留松手速度（初速度），像被甩出的实体卡片
                entry.offsetX.animateTo(
                    targetValue = side * width * 1.45f,
                    animationSpec = spring(dampingRatio = 1f, stiffness = 360f),
                    initialVelocity = velocityX,
                )
            }
            // 轮转到堆底：其余卡片依次补位到更浅一层；被甩出的卡片从反侧绕回末尾
            val rest = order.drop(1)
            entry.offsetX.snapTo(0f)
            entry.wrapX.snapTo(-side * width * 0.42f)
            entry.alpha.snapTo(0f)
            entry.depth.snapTo(rest.size.toFloat())
            order.clear()
            order.addAll(rest)
            order.add(item)
            rest.forEachIndexed { index, other ->
                val otherEntry = entryOf(other)
                scope.launch {
                    if (reduceMotion) {
                        otherEntry.depth.snapTo(index.toFloat())
                    } else {
                        otherEntry.depth.animateTo(index.toFloat(), MochiMotionTokens.Present)
                    }
                }
            }
            launch {
                if (reduceMotion) entry.wrapX.snapTo(0f)
                else entry.wrapX.animateTo(0f, MochiMotionTokens.Present)
            }
            entry.alpha.animateTo(1f, MochiMotionTokens.Fade)
            delay(420)
            transitioning = false
        }
    }

    val currentExpanded by rememberUpdatedState(expanded)
    val currentOnExpandedChange by rememberUpdatedState(onExpandedChange)
    val currentTransitioning by rememberUpdatedState(transitioning)

    val gestureModifier = if (!expanded && !transitioning) {
        Modifier.pointerInput(order.firstOrNull(), reduceMotion) {
            val topItem = order.firstOrNull() ?: return@pointerInput
            val entry = entryOf(topItem)
            val widthPx = (if (entry.width > 0f) entry.width else size.width.toFloat()).coerceAtLeast(1f)
            val thresholdPx = widthPx * MochiCardStackDefaults.DismissThresholdFraction
            val flingVelocityPx = with(density) { MochiCardStackDefaults.DismissVelocityThreshold.toPx() }
            detectDeckGesture(
                reduceMotion = reduceMotion,
                thresholdPx = thresholdPx,
                flingVelocityPx = flingVelocityPx,
                currentOffset = { entry.offsetX.value },
                snapOffset = { target -> entry.offsetX.snapTo(target) },
                settleBack = { velocity, start ->
                    scope.launch {
                        if (reduceMotion) {
                            entry.offsetX.snapTo(0f)
                        } else {
                            if (entry.offsetX.value != start) entry.offsetX.snapTo(start)
                            entry.offsetX.animateTo(0f, MochiMotionTokens.Control, initialVelocity = velocity)
                        }
                    }
                },
                onThresholdChanged = { armed ->
                    if (armed) haptics.threshold()
                },
                onFling = { side, velocity ->
                    if (!currentTransitioning && !currentExpanded) {
                        haptics.confirm()
                        launchCycle(side, velocity)
                    }
                },
                onTap = {
                    if (!currentTransitioning && !currentExpanded) {
                        haptics.tapOpen()
                        currentOnExpandedChange(true)
                    }
                },
                scope = scope,
            )
        }
    } else {
        Modifier
    }

    val semanticsModifier = if (!expanded) {
        Modifier.semantics {
            role = Role.Button
            onClick(label = "展开卡片组") {
                if (!currentTransitioning && !currentExpanded) {
                    haptics.tapOpen()
                    currentOnExpandedChange(true)
                }
                true
            }
        }
    } else {
        Modifier
    }

    // 读取 order 形成当帧的子项顺序；顺序轮转时触发重组
    val ordered = order.map { it to entryOf(it) }

    Layout(
        modifier = modifier.fillMaxWidth().then(gestureModifier).then(semanticsModifier),
        content = {
            ordered.forEach { (item, entry) ->
                key(key(item)) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(cornerShape)
                            .drawWithContent {
                                drawContent()
                                // 折叠态后层按层深压暗（对齐 MochiCardStack 的 backContainerColor）；展开后恢复原色
                                val p = expandAnim.value.coerceIn(0f, 1f)
                                val depth = entry.depth.value
                                val scrim = (depth / maxBack.coerceAtLeast(1f)).coerceIn(0f, 1f) * (1f - p)
                                if (scrim > 0.002f) {
                                    drawRect(scrimColor.copy(alpha = scrimColor.alpha * scrim))
                                }
                            },
                    ) {
                        content(item)
                    }
                }
            }
        },
    ) { measurables, constraints ->
        val layoutWidth = constraints.constrainWidth(constraints.maxWidth)
        val cardConstraints = Constraints(
            minWidth = layoutWidth,
            maxWidth = layoutWidth,
            minHeight = 0,
            maxHeight = Constraints.Infinity,
        )
        val placeables = measurables.map { it.measure(cardConstraints) }
        val count = placeables.size
        for (i in 0 until count) {
            val entry = ordered[i].second
            entry.width = placeables[i].width.toFloat()
            entry.height = placeables[i].height.toFloat()
        }

        val p = expandAnim.value.coerceIn(0f, 1f)
        val peekPx = peekOffset.toPx()
        val spacingPx = cardSpacing.toPx()
        val frontHeight = if (count > 0) placeables[0].height.toFloat() else 0f
        val collapsedTotal = if (count > 0) frontHeight + maxBack * peekPx else 0f

        val expandedTops = FloatArray(count)
        var cursor = 0f
        for (i in 0 until count) {
            expandedTops[i] = cursor
            cursor += placeables[i].height + spacingPx
        }
        val expandedTotal = if (count > 0) (cursor - spacingPx).coerceAtLeast(0f) else 0f
        val rawHeight = collapsedTotal + (expandedTotal - collapsedTotal) * p
        val layoutHeight = constraints.constrainHeight(rawHeight.toInt().coerceAtLeast(0))

        // 卡片按层深错峰铺开（cascade / unfold）：顶卡先动，越深越晚一点
        val stagger = 0.07f
        val spread = (1f - stagger * (count - 1).coerceAtLeast(0)).coerceAtLeast(0.1f)

        layout(layoutWidth, layoutHeight) {
            // 先放最深层、后放顶卡：顶卡渲染在最上层并优先响应指针
            for (i in count - 1 downTo 0) {
                val (_, entry) = ordered[i]
                val placeable = placeables[i]
                val h = placeable.height.toFloat()
                val progress = if (p <= 0f) {
                    0f
                } else if (p >= 1f) {
                    1f
                } else {
                    val t = ((p - i * stagger) / spread).coerceIn(0f, 1f)
                    t * t * (3f - 2f * t)
                }
                val depth = entry.depth.value.coerceAtLeast(0f)
                val clampedDepth = depth.coerceIn(0f, maxBack)
                val collapsedScale = (1f - clampedDepth * MochiCardStackDefaults.ScaleStep).coerceAtLeast(0.7f)
                val scale = collapsedScale + (1f - collapsedScale) * progress

                val tx = entry.offsetX.value + entry.wrapX.value
                val dragFrac = ((entry.offsetX.value + entry.wrapX.value * 0.5f) / layoutWidth.coerceAtLeast(1))
                    .coerceIn(-1.25f, 1.25f)
                val liftScale = if (i == 0) {
                    1f - abs(entry.offsetX.value / layoutWidth.coerceAtLeast(1)).coerceIn(0f, 1f) * 0.045f
                } else {
                    1f
                }
                val finalScale = scale * liftScale
                val collapsedBottom = frontHeight + clampedDepth * peekPx
                val expandedBottom = expandedTops[i] + h
                val bottom = collapsedBottom + (expandedBottom - collapsedBottom) * progress
                val x = (layoutWidth - placeable.width) / 2
                placeable.placeWithLayer(x, 0) {
                    // 以中心为原点缩放/旋转，再按目标底边位置反推纵向平移
                    transformOrigin = TransformOrigin(0.5f, 0.5f)
                    scaleX = finalScale
                    scaleY = finalScale
                    translationX = tx
                    translationY = bottom - h * 0.5f * (1f + finalScale)
                    rotationZ = dragFrac * 9f * (1f - progress)
                    alpha = entry.alpha.value
                }
            }
        }
    }
}

@Stable
private class DeckEntry(initialDepth: Float) {
    val depth = Animatable(initialDepth)
    val offsetX = Animatable(0f)
    val wrapX = Animatable(0f)
    val alpha = Animatable(1f)
    var width by mutableFloatStateOf(0f)
    var height by mutableFloatStateOf(0f)
}

/**
 * 卡片堆叠手势：横向越过 slop 后与手指 1:1 跟手（纵向优先放行给外层滚动）；
 * 松手按位移/速度判定甩出或带初速度弹簧回弹；未拖动轻点（且未被卡片内按钮消费）展开。
 * 状态机对齐 MochiCardStack 的内部实现。
 */
private suspend fun PointerInputScope.detectDeckGesture(
    reduceMotion: Boolean,
    thresholdPx: Float,
    flingVelocityPx: Float,
    currentOffset: () -> Float,
    snapOffset: suspend (Float) -> Unit,
    settleBack: (velocity: Float, startOffset: Float) -> Unit,
    onThresholdChanged: (armed: Boolean) -> Unit,
    onFling: (side: Float, velocity: Float) -> Unit,
    onTap: () -> Unit,
    scope: CoroutineScope,
) {
    val slop = viewConfiguration.touchSlop
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        val tracker = VelocityTracker()
        tracker.addPointerInputChange(down)
        val start = currentOffset()
        var dx = 0f
        var dy = 0f
        var claimed = false
        val pointerId = down.id

        while (true) {
            val event = awaitPointerEvent()
            val change = event.changes.firstOrNull { it.id == pointerId }
            if (change == null || !change.pressed) {
                if (change != null && !change.isConsumed) {
                    change.consume()
                    onTap()
                }
                return@awaitEachGesture
            }
            if (change.isConsumed) return@awaitEachGesture
            tracker.addPointerInputChange(change)
            dx += change.position.x - change.previousPosition.x
            dy += change.position.y - change.previousPosition.y
            // 纵向滚动优先，事件交还外层滚动容器
            if (abs(dy) > slop && abs(dy) >= abs(dx)) return@awaitEachGesture
            if (abs(dx) > slop && abs(dx) > abs(dy) * 1.35f) {
                change.consume()
                claimed = true
                break
            }
        }
        if (!claimed) return@awaitEachGesture

        var raw = start + (dx - sign(dx) * slop)
        var lastApplied = start
        var armed = false
        var armedSign = 0f
        val dragChannel = Channel<Float>(Channel.CONFLATED)
        val dragJob = scope.launch(start = CoroutineStart.UNDISPATCHED) {
            for (target in dragChannel) snapOffset(target)
        }

        fun applyDrag(next: Float) {
            val prev = lastApplied
            lastApplied = next
            dragChannel.trySend(next)
            if (!armed) {
                val outward = abs(next) > abs(prev)
                if (abs(next) >= thresholdPx && outward) {
                    armed = true
                    armedSign = sign(next)
                    onThresholdChanged(true)
                }
            } else {
                val flippedSide = next != 0f && armedSign != 0f && sign(next) != armedSign
                val disarmPx = (thresholdPx - 10.dp.toPx()).coerceAtLeast(0f)
                if (flippedSide) {
                    if (abs(next) >= thresholdPx) {
                        armedSign = sign(next)
                    } else {
                        armed = false
                        armedSign = 0f
                        onThresholdChanged(false)
                    }
                } else if (abs(next) <= disarmPx) {
                    armed = false
                    armedSign = 0f
                    onThresholdChanged(false)
                }
            }
        }

        var completedDrag = false
        try {
            applyDrag(raw)
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == pointerId } ?: break
                if (change.isConsumed) break
                tracker.addPointerInputChange(change)
                val stepDx = change.position.x - change.previousPosition.x
                if (stepDx != 0f) {
                    raw += stepDx
                    applyDrag(raw)
                }
                change.consume()
                if (!change.pressed) {
                    completedDrag = true
                    break
                }
            }
            dragChannel.close()
            dragJob.cancel()
            if (!completedDrag) return@awaitEachGesture
            val vx = tracker.calculateVelocity().x
            val current = lastApplied
            val cancellingFling = (current < 0f && vx >= flingVelocityPx) || (current > 0f && vx <= -flingVelocityPx)
            val fastFlingOut = abs(vx) >= flingVelocityPx && (current == 0f || current * vx > 0f)
            if (!cancellingFling && (armed || abs(current) >= thresholdPx || fastFlingOut)) {
                val side = when {
                    current > 0f -> 1f
                    current < 0f -> -1f
                    vx >= 0f -> 1f
                    else -> -1f
                }
                onFling(side, vx)
            } else {
                settleBack(vx, current)
            }
        } finally {
            dragChannel.close()
            dragJob.cancel()
            if (!completedDrag) settleBack(0f, lastApplied)
        }
    }
}
