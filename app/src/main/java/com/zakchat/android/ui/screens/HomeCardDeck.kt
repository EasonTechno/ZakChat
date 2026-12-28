package com.zakchat.android.ui.screens

import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.AnimationVector2D
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VectorConverter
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
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.input.pointer.util.addPointerInputChange
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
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
import kotlinx.coroutines.launch
import ui.feice.mochi.anim.MochiMotionTokens
import ui.feice.mochi.anim.mochiReduceMotion
import ui.feice.mochi.basic.MochiCardStackDefaults
import ui.feice.mochi.effect.shadow.drawMochiShadow
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.lerp
import ui.feice.mochi.utils.MochiHapticProfile
import ui.feice.mochi.utils.rememberMochiHaptics
import kotlin.math.hypot

/**
 * 主页卡片堆叠（对齐 mochi [ui.feice.mochi.basic.MochiCardStack] 的视觉与动效语言，
 * 但交互改为「实体卡片随手拿起 → 全方向 1:1 跟手 → 沿手滑动方向飞出屏幕 → 轮转到堆底」以及
 * 「点击向下铺开为五张垂直列表 / 收起收拢回堆叠」）：
 * - 折叠态：按下顶卡即轻微抬起；开始拖动后顶卡明显抬起（放大 + 海拔阴影增大 + 随方向轻微旋转），
 *   位移与旋转 1:1 跟随手指（上下左右及斜向均可），其余卡片在下方轻微视差/缩放；拖拽中的卡片始终
 *   位于最上层且不被卡堆容器裁切。
 * - 松手：按滑动方向/速度判定沿该方向带初速度飞出屏幕，同时**立即**完成顺序轮转（刚飞出的卡成为
 *   最后一张，下一张顺次上升为新顶卡），新顶卡马上可以继续下一张划动；飞出的旧卡在后台完成飞出、
 *   隐形归位到堆底并淡入，互不阻塞，连续快速划动也不会停顿。
 * - 距离与速度都不足时带初速度弹簧回位。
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
    onTopChanged: (T) -> Unit = {},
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
    val currentOnTopChanged by rememberUpdatedState(onTopChanged)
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
    val windowSize = LocalWindowInfo.current.containerSize
    val screenTravelPx = remember(windowSize) {
        if (windowSize.width > 0 && windowSize.height > 0) {
            hypot(windowSize.width.toFloat(), windowSize.height.toFloat())
        } else {
            0f
        }
    }
    val flingVelocityPx = with(density) { MochiCardStackDefaults.DismissVelocityThreshold.toPx() }

    // 卡堆级共享视差向量（方向 × 拖动进度）：与顶卡轮转解耦，旋转瞬间不会让下方卡片跳变
    val parallax = remember { Animatable(Offset.Zero, Offset.VectorConverter) }

    val expandAnim = remember { Animatable(if (expanded) 1f else 0f) }
    LaunchedEffect(expanded, reduceMotion) {
        val goal = if (expanded) 1f else 0f
        if (reduceMotion) {
            expandAnim.snapTo(goal)
        } else if (expandAnim.targetValue != goal || expandAnim.value != goal) {
            expandAnim.animateTo(goal, if (expanded) MochiMotionTokens.Present else MochiMotionTokens.Settle)
        }
    }

    // 每个动画都独立 launch（不放在同一结构化作用域内）：新手势接管某个 Animatable 时只会取消
    // 该动画本身，不会连带取消其它卡片的飞出/回位动画。
    fun pressLift(entry: DeckEntry, holdAt: Offset) {
        // 抓住并冻结正在回弹/归位的卡片（如有），保证从触摸落点起 1:1 跟手
        scope.launch { entry.offset.snapTo(holdAt) }
        if (reduceMotion) {
            scope.launch { entry.lift.snapTo(PressLiftAmount) }
        } else {
            scope.launch { entry.lift.animateTo(PressLiftAmount, MochiMotionTokens.PressDown) }
        }
    }

    fun dragStart(entry: DeckEntry) {
        if (reduceMotion) {
            scope.launch { entry.lift.snapTo(1f) }
        } else {
            // 起手即抬起：放大、阴影/海拔增大快速跟上（160ms 弹簧），手指位移本身已 1:1 跟手
            scope.launch { entry.lift.animateTo(1f, MochiMotionTokens.QuickSettle) }
        }
    }

    fun cancelPress(entry: DeckEntry) {
        scope.launch {
            if (reduceMotion) {
                entry.lift.snapTo(0f)
            } else {
                entry.lift.animateTo(0f, MochiMotionTokens.PressRelease)
            }
        }
        // 若按下时卡片正偏离原位（抓住回弹中的卡片后轻点），松手让它继续回到原位
        val displaced = entry.offset.value != Offset.Zero
        if (displaced) {
            scope.launch {
                if (reduceMotion) {
                    entry.offset.snapTo(Offset.Zero)
                } else {
                    entry.offset.animateTo(
                        targetValue = Offset.Zero,
                        animationSpec = spring(
                            dampingRatio = 0.86f,
                            stiffness = 341f,
                            visibilityThreshold = Offset(0.5f, 0.5f),
                        ),
                    )
                }
            }
            scope.launch {
                if (reduceMotion) parallax.snapTo(Offset.Zero)
                else parallax.animateTo(Offset.Zero, ParallaxSettleSpec)
            }
        }
    }

    fun settleBack(entry: DeckEntry, start: Offset, velocity: Offset) {
        scope.launch {
            if (reduceMotion) {
                entry.offset.snapTo(Offset.Zero)
            } else {
                if (entry.offset.value != start) entry.offset.snapTo(start)
                val v = Offset(
                    velocity.x.coerceIn(-MaxSettleVelocityPx, MaxSettleVelocityPx),
                    velocity.y.coerceIn(-MaxSettleVelocityPx, MaxSettleVelocityPx),
                )
                entry.offset.animateTo(
                    targetValue = Offset.Zero,
                    // 对齐 mochi Control 档位：response 0.34s，阻尼比 0.86
                    animationSpec = spring(
                        dampingRatio = 0.86f,
                        stiffness = 341f,
                        visibilityThreshold = Offset(0.5f, 0.5f),
                    ),
                    initialVelocity = v,
                )
            }
        }
        scope.launch {
            if (reduceMotion) {
                entry.lift.snapTo(0f)
            } else {
                entry.lift.animateTo(0f, MochiMotionTokens.PressRelease)
            }
        }
        scope.launch {
            if (reduceMotion) parallax.snapTo(Offset.Zero)
            else parallax.animateTo(Offset.Zero, ParallaxSettleSpec)
        }
    }

    /**
     * 松手飞出：同步立刻轮转顺序（新顶卡下一帧即可接收手势），旧卡在后台飞出屏幕并隐形归位到
     * 当前堆底、淡入；连续快速划动时多个旧卡可并行完成各自的归位动画。
     */
    fun releaseFlyOut(entry: DeckEntry, start: Offset, direction: Offset, velocity: Offset) {
        val item = order.firstOrNull() ?: return
        val rest = order.drop(1)
        val travel = screenTravelPx.let { if (it > 0f) it else entry.width.coerceAtLeast(1f) * 3.4f }
        val target = start + direction * travel

        // 1) 立即记录飞出时的视觉层深（若新顶卡刚升位尚未完成深度动画，保证从当前视觉位置连续飞出）
        entry.flyingDepth = entry.depth.value
        entry.flying = true
        // 2) 立即轮转：下一张成为顶卡、飞出的卡成为最后一张
        order.clear()
        order.addAll(rest)
        order.add(item)
        order.firstOrNull()?.let { currentOnTopChanged(it) }
        // 3) 其余卡片从当前层深平滑上升一层（独立 job：互不取消、不阻塞新手势）
        order.forEachIndexed { index, other ->
            val otherEntry = entryOf(other)
            scope.launch {
                if (reduceMotion) {
                    otherEntry.depth.snapTo(index.toFloat())
                } else {
                    otherEntry.depth.animateTo(index.toFloat(), MochiMotionTokens.Present)
                }
            }
        }
        haptics.confirm()

        // 下方卡片视差/缩放平滑回落（与飞出动画完全独立，新拖动会 snap 接管）
        scope.launch {
            if (reduceMotion) parallax.snapTo(Offset.Zero)
            else parallax.animateTo(Offset.Zero, ParallaxSettleSpec)
        }

        // 旧卡后台飞出 → 隐形归位到当前堆底 → 淡入
        scope.launch {
            if (reduceMotion) {
                entry.offset.snapTo(target)
            } else {
                if (entry.offset.value != start) entry.offset.snapTo(start)
                val v = Offset(
                    velocity.x.coerceIn(-MaxFlyVelocityPx, MaxFlyVelocityPx),
                    velocity.y.coerceIn(-MaxFlyVelocityPx, MaxFlyVelocityPx),
                )
                // 沿松手方向带初速度飞出：临界阻尼弹簧远目标，保留甩动的速度感
                entry.offset.animateTo(
                    targetValue = target,
                    animationSpec = spring(
                        dampingRatio = Spring.DampingRatioNoBouncy,
                        stiffness = 300f,
                        visibilityThreshold = Offset(0.5f, 0.5f),
                    ),
                    initialVelocity = v,
                )
            }
            // 已飞出屏幕：先隐身，再归位到当前堆底（期间可能又发生了新的轮转）并淡入
            entry.alpha.snapTo(0f)
            entry.offset.snapTo(Offset.Zero)
            entry.lift.snapTo(0f)
            val landing = order.indexOfFirst { key(it) == key(item) }
            if (landing >= 0) entry.depth.snapTo(landing.toFloat())
            entry.flying = false
            if (reduceMotion) {
                entry.alpha.snapTo(1f)
            } else {
                entry.alpha.animateTo(1f, MochiMotionTokens.Fade)
            }
        }
    }

    val currentExpanded by rememberUpdatedState(expanded)
    val currentOnExpandedChange by rememberUpdatedState(onExpandedChange)

    // 手势入口常驻（折叠态）：没有全局 transitioning 锁，划完上一张后新顶卡立即可拖
    val gestureModifier = if (!expanded) {
        Modifier.pointerInput(reduceMotion) {
            detectDeckGesture(
                flingVelocityPx = flingVelocityPx,
                screenTravelPx = { screenTravelPx },
                topEntry = { order.firstOrNull()?.let { entryOf(it) } },
                isBusy = { currentExpanded },
                onThresholdChanged = { armed -> if (armed) haptics.threshold() },
                pressLift = { entry, holdAt -> pressLift(entry, holdAt) },
                dragStart = { entry -> dragStart(entry) },
                cancelPress = { entry -> cancelPress(entry) },
                settleBack = { entry, start, velocity -> settleBack(entry, start, velocity) },
                onFlyOut = { entry, start, direction, velocity ->
                    if (!currentExpanded) {
                        releaseFlyOut(entry, start, direction, velocity)
                    } else {
                        settleBack(entry, start, Offset.Zero)
                    }
                },
                onTap = {
                    if (!currentExpanded) {
                        haptics.tapOpen()
                        currentOnExpandedChange(true)
                    }
                },
                parallax = parallax,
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
                if (!currentExpanded) {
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
    val shadows = MochiTheme.shadows
    val shadowColor = MochiTheme.colorScheme.shadow
    val darkTheme = MochiTheme.colorScheme.isDark
    val cornerRadiusPx = with(density) { cornerRadius.toPx() }

    Layout(
        modifier = modifier.fillMaxWidth().then(gestureModifier).then(semanticsModifier),
        content = {
            ordered.forEach { (item, entry) ->
                key(key(item)) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            // 抬起时按 mochi 阴影层级（low → lifted）绘制海拔阴影，跟随卡片缩放/旋转
                            .drawWithCache {
                                val rect = Rect(0f, 0f, size.width, size.height)
                                onDrawBehind {
                                    val lift = entry.lift.value.coerceIn(0f, 1f)
                                    if (lift > 0.01f && entry.alpha.value > 0.01f) {
                                        val level = lerp(shadows.low, shadows.lifted, lift)
                                        drawMochiShadow(
                                            rect = rect,
                                            cornerRadius = cornerRadiusPx.coerceAtMost(minOf(size.width, size.height) / 2f),
                                            shadow = level.resolve(this, darkTheme, visibility = lift * entry.alpha.value),
                                            color = shadowColor,
                                        )
                                    }
                                }
                            }
                            .clip(cornerShape)
                            .drawWithContent {
                                drawContent()
                                // 折叠态后层按层深压暗（对齐 MochiCardStack 的 backContainerColor）；展开后恢复原色
                                val p = expandAnim.value.coerceIn(0f, 1f)
                                // 飞行中的卡片保持起飞时的层深压暗，不随轮转目标层深变化
                                val depth = if (entry.flying) entry.flyingDepth else entry.depth.value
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
        val collapsedFactor = 1f - p
        val peekPx = peekOffset.toPx()
        val spacingPx = cardSpacing.toPx()
        val parallaxPx = 10.dp.toPx()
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

        val parallaxVec = parallax.value
        val parallaxMag = parallaxVec.getDistance().coerceIn(0f, 1.2f)
        val topEntry = if (count > 0) ordered[0].second else null
        val topOffset = topEntry?.offset?.value ?: Offset.Zero
        val topDragging = topEntry != null &&
            (topOffset.getDistance() > 0.5f || topEntry.lift.value > 0.02f)

        // 绘制/命中顺序（后放置的在上）：普通堆叠 → 顶卡（非拖拽时）→ 飞行中的卡片 → 正在拖拽的顶卡
        val placement = ArrayList<Int>(count)
        for (i in count - 1 downTo 1) {
            if (!ordered[i].second.flying) placement.add(i)
        }
        if (count > 0 && !topDragging && !ordered[0].second.flying) placement.add(0)
        for (i in count - 1 downTo 0) {
            if (ordered[i].second.flying) placement.add(i)
        }
        if (count > 0 && topDragging && !ordered[0].second.flying && 0 !in placement) placement.add(0)

        fun rotationFor(offset: Offset, height: Float): Float {
            val horizontal = (offset.x / layoutWidth.coerceAtLeast(1).toFloat()).coerceIn(-1.25f, 1.25f)
            val vertical = (offset.y / height.coerceAtLeast(1f)).coerceIn(-1f, 1f)
            return horizontal * DragRotationMax + vertical * DragVerticalTilt
        }

        layout(layoutWidth, layoutHeight) {
            for (idx in placement) {
                val (_, entry) = ordered[idx]
                val placeable = placeables[idx]
                val h = placeable.height.toFloat()
                val isTop = idx == 0
                val isFlying = entry.flying
                val x = (layoutWidth - placeable.width) / 2

                if (isFlying) {
                    // 已松手飞出/后台归位：保持起飞时的视觉层深与坐标连续，不参与堆叠/视差
                    val d = entry.flyingDepth.coerceIn(0f, maxBack)
                    val baseScale = (1f - d * MochiCardStackDefaults.ScaleStep).coerceAtLeast(0.7f)
                    val lift = entry.lift.value.coerceIn(0f, 1f)
                    val finalScale = baseScale * (1f + LiftScaleGain * lift)
                    val off = entry.offset.value
                    val bottom = frontHeight + d * peekPx
                    placeable.placeWithLayer(x, 0) {
                        transformOrigin = TransformOrigin(0.5f, 0.5f)
                        scaleX = finalScale
                        scaleY = finalScale
                        translationX = off.x
                        translationY = (bottom - h * 0.5f * (1f + finalScale)) + off.y
                        rotationZ = rotationFor(off, h)
                        alpha = entry.alpha.value
                    }
                    continue
                }

                val progress = if (p <= 0f) {
                    0f
                } else if (p >= 1f) {
                    1f
                } else {
                    val t = ((p - idx * stagger) / spread).coerceIn(0f, 1f)
                    t * t * (3f - 2f * t)
                }
                val depth = entry.depth.value.coerceAtLeast(0f)
                val clampedDepth = depth.coerceIn(0f, maxBack)
                val collapsedScale = (1f - clampedDepth * MochiCardStackDefaults.ScaleStep).coerceAtLeast(0.7f)
                val scale = collapsedScale + (1f - collapsedScale) * progress

                val lift = if (isTop) entry.lift.value.coerceIn(0f, 1f) * collapsedFactor else 0f
                val liftScale = 1f + LiftScaleGain * lift
                val belowBoost = if (isTop) 0f else 0.022f * parallaxMag * collapsedFactor
                val finalScale = scale * (if (isTop) liftScale else (1f + belowBoost))

                val tx: Float
                val ty: Float
                if (isTop) {
                    tx = topOffset.x * collapsedFactor
                    ty = topOffset.y * collapsedFactor
                } else {
                    // 其余卡片沿拖动方向轻微视差，层深越深位移略大
                    val factor = parallaxPx * (0.75f + 0.2f * clampedDepth) * collapsedFactor
                    tx = parallaxVec.x * factor
                    ty = parallaxVec.y * factor
                }

                val collapsedBottom = frontHeight + clampedDepth * peekPx
                val expandedBottom = expandedTops[idx] + h
                val bottom = collapsedBottom + (expandedBottom - collapsedBottom) * progress
                val rotation = if (isTop) rotationFor(topOffset, h) * collapsedFactor else 0f
                placeable.placeWithLayer(x, 0) {
                    // 以中心为原点缩放/旋转，再按目标底边位置反推纵向平移
                    transformOrigin = TransformOrigin(0.5f, 0.5f)
                    scaleX = finalScale
                    scaleY = finalScale
                    translationX = tx
                    translationY = (bottom - h * 0.5f * (1f + finalScale)) + ty
                    rotationZ = rotation
                    alpha = entry.alpha.value
                }
            }
        }
    }
}

@Stable
private class DeckEntry(initialDepth: Float) {
    val depth = Animatable(initialDepth)
    val offset = Animatable(Offset.Zero, Offset.VectorConverter)
    /** 0 = 平放，0.35 = 按下预抬，1 = 跟随手指完全抬起 */
    val lift = Animatable(0f)
    val alpha = Animatable(1f)
    var width by mutableFloatStateOf(0f)
    var height by mutableFloatStateOf(0f)
    /** 已松手飞出、后台完成飞出与归底（不阻塞新顶卡手势） */
    var flying by mutableStateOf(false)
    /** 起飞瞬间的视觉层深（用于保持飞出/归位过程的缩放与压暗连续） */
    var flyingDepth by mutableFloatStateOf(0f)
}

private const val PressLiftAmount = 0.35f
private const val LiftScaleGain = 0.055f
private const val DragRotationMax = 12f
private const val DragVerticalTilt = 3f
private const val MaxFlyVelocityPx = 7000f
private const val MaxSettleVelocityPx = 2600f

/** MochiMotionTokens.Settle（response 0.28s、临界阻尼）的 Offset 版本，用于卡堆级视差回落 */
private val ParallaxSettleSpec = spring<Offset>(
    dampingRatio = 1f,
    stiffness = 503f,
    visibilityThreshold = Offset(0.5f, 0.5f),
)

private data class DragFrame(val offset: Offset, val parallax: Offset)

/**
 * 卡片堆叠手势：按下顶卡即预抬；越过 touch slop 后进入拖拽，位移 1:1 跟随手指（不限制方向），
 * 松手按位移/速度判定沿方向飞出或带初速度弹簧回位；未拖动轻点（且未被卡片内按钮消费）展开。
 * 页面滚动拦截器会在 Initial 阶段消费位移，因此这里忽略祖先对移动事件的 consume，仅用子按钮的
 * down consume 区分按钮点击。
 */
private suspend fun PointerInputScope.detectDeckGesture(
    flingVelocityPx: Float,
    screenTravelPx: () -> Float,
    topEntry: () -> DeckEntry?,
    isBusy: () -> Boolean,
    onThresholdChanged: (armed: Boolean) -> Unit,
    pressLift: (DeckEntry, holdAt: Offset) -> Unit,
    dragStart: (DeckEntry) -> Unit,
    cancelPress: (DeckEntry) -> Unit,
    settleBack: (DeckEntry, start: Offset, velocity: Offset) -> Unit,
    onFlyOut: (DeckEntry, start: Offset, direction: Offset, velocity: Offset) -> Unit,
    onTap: () -> Unit,
    parallax: Animatable<Offset, AnimationVector2D>,
    scope: CoroutineScope,
) {
    val slop = viewConfiguration.touchSlop
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        if (isBusy()) return@awaitEachGesture
        val entry = topEntry() ?: return@awaitEachGesture
        val downConsumedByChild = down.isConsumed
        val pointerId = down.id
        val tracker = VelocityTracker()
        tracker.addPointerInputChange(down)
        val startOffset = entry.offset.value
        pressLift(entry, startOffset)

        var total = Offset.Zero

        // 阶段一：越过 touch slop 前，保持可点击（轻点展开 / 卡片内按钮点击）；任何方向都可起拖
        while (true) {
            val event = awaitPointerEvent()
            val change = event.changes.firstOrNull { it.id == pointerId }
            if (change == null) {
                cancelPress(entry)
                return@awaitEachGesture
            }
            if (!change.pressed) {
                if (!downConsumedByChild && !change.isConsumed) {
                    change.consume()
                    cancelPress(entry)
                    onTap()
                } else {
                    cancelPress(entry)
                }
                return@awaitEachGesture
            }
            tracker.addPointerInputChange(change)
            total += change.position - change.previousPosition
            if (total.getDistance() > slop) {
                change.consume()
                break
            }
        }

        val widthPx = (if (entry.width > 0f) entry.width else size.width.toFloat()).coerceAtLeast(1f)
        val thresholdPx = widthPx * MochiCardStackDefaults.DismissThresholdFraction
        val disarmPx = (thresholdPx - 12.dp.toPx()).coerceAtLeast(0f)
        var raw = startOffset + total
        var armed = false

        dragStart(entry)
        // 指针回调处于 RestrictedSuspend 作用域：用合并通道把逐帧位移交给普通协程写入 Animatable
        val dragQueue = Channel<DragFrame>(Channel.CONFLATED)
        val dragJob = scope.launch(start = CoroutineStart.UNDISPATCHED) {
            for (frame in dragQueue) {
                entry.offset.snapTo(frame.offset)
                parallax.snapTo(frame.parallax)
            }
        }
        fun enqueueDrag() {
            val dist = raw.getDistance()
            val progress = (dist / thresholdPx).coerceIn(0f, 1f)
            val par = if (dist > 0.5f) raw / dist * progress else Offset.Zero
            dragQueue.trySend(DragFrame(raw, par))
        }
        enqueueDrag()

        fun updateArmed() {
            val dist = raw.getDistance()
            if (!armed && dist >= thresholdPx) {
                armed = true
                onThresholdChanged(true)
            } else if (armed && dist <= disarmPx) {
                armed = false
                onThresholdChanged(false)
            }
        }

        var completed = false
        try {
            // 阶段二：全方向 1:1 跟手（上下左右及斜向都消费，由卡堆接管）
            while (true) {
                val event = awaitPointerEvent(PointerEventPass.Initial)
                val change = event.changes.firstOrNull { it.id == pointerId } ?: break
                tracker.addPointerInputChange(change)
                if (!change.pressed) {
                    completed = true
                    change.consume()
                    break
                }
                val delta = change.position - change.previousPosition
                if (delta != Offset.Zero) {
                    raw += delta
                    enqueueDrag()
                    updateArmed()
                }
                change.consume()
            }
        } finally {
            dragQueue.close()
            dragJob.cancel()
            if (!completed) {
                onThresholdChanged(false)
                settleBack(entry, raw, Offset.Zero)
            }
        }
        if (!completed) return@awaitEachGesture
        onThresholdChanged(false)

        val vRaw = tracker.calculateVelocity()
        val velocity = Offset(vRaw.x, vRaw.y)
        val speed = velocity.getDistance()
        val dist = raw.getDistance()
        val dot = raw.x * velocity.x + raw.y * velocity.y
        val distanceReached = dist >= thresholdPx
        val fastFling = speed >= flingVelocityPx
        val cancelling = fastFling && distanceReached && dot < 0f
        val shouldFly = !cancelling && (distanceReached || fastFling)
        if (shouldFly) {
            val direction = when {
                fastFling && speed > 0f && (!distanceReached || dot >= 0f) -> velocity / speed
                dist > 0f -> raw / dist
                speed > 0f -> velocity / speed
                else -> Offset.Zero
            }
            if (direction != Offset.Zero) {
                onFlyOut(entry, raw, direction, velocity)
            } else {
                settleBack(entry, raw, velocity)
            }
        } else {
            settleBack(entry, raw, velocity)
        }
    }
}
