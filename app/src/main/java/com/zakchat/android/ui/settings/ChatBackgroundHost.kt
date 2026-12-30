package com.zakchat.android.ui.settings

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.dp
import com.zakchat.android.platform.ChatBackgroundIds
import com.zakchat.android.platform.ChatBackgroundKind
import com.zakchat.android.platform.ChatBackgroundOption
import com.zakchat.android.platform.ChatBackgrounds
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme
import kotlin.math.PI
import kotlin.math.sin

/**
 * 聊天背景容器：仅包裹 `chat/{id}` 路由，通过派生 Mochi 主题色把选中的纯色 / 内置纹理
 * 应用到 ChatScreen 的页面底色（不改 ChatScreen 源码），其余页面不受影响。
 * 纹理模式把页面底色设为透明并绘制内置 Canvas 纹理（无第三方库、无外部资源）。
 */
@Composable
fun ChatBackgroundHost(backgroundId: String, content: @Composable () -> Unit) {
    val option = ChatBackgrounds.byId(backgroundId)
    if (option.kind == ChatBackgroundKind.Default) {
        content()
        return
    }
    val scheme = MochiTheme.colorScheme
    val base = Color(ChatBackgrounds.backgroundColorArgb(option, scheme.isDark))
    when (option.kind) {
        ChatBackgroundKind.Solid -> {
            val colors = scheme.copy(background = base, surfaceContainer = base)
            MochiTheme(
                colors = colors,
                textStyles = MochiTheme.textStyles,
                shapes = MochiTheme.shapes,
                motionScheme = MochiTheme.motionScheme,
                systemBarAppearance = false,
                materials = MochiTheme.materials,
                shadows = MochiTheme.shadows,
            ) {
                content()
            }
        }
        ChatBackgroundKind.Pattern -> {
            val transparent = scheme.copy(background = Color.Transparent, surfaceContainer = Color.Transparent)
            Box(Modifier.fillMaxSize().background(base)) {
                ChatBackgroundPattern(
                    option = option,
                    dark = scheme.isDark,
                    modifier = Modifier.matchParentSize(),
                )
                MochiTheme(
                    colors = transparent,
                    textStyles = MochiTheme.textStyles,
                    shapes = MochiTheme.shapes,
                    motionScheme = MochiTheme.motionScheme,
                    systemBarAppearance = false,
                    materials = MochiTheme.materials,
                    shadows = MochiTheme.shadows,
                ) {
                    content()
                }
            }
        }
        ChatBackgroundKind.Default -> content()
    }
}

/** 内置背景纹理绘制（波纹 / 圆点），同时用于聊天页与设置页预览。 */
@Composable
fun ChatBackgroundPattern(
    option: ChatBackgroundOption,
    dark: Boolean,
    modifier: Modifier = Modifier,
    densityScale: Float = 1f,
) {
    val ink = Color(ChatBackgrounds.patternColorArgb(option, dark))
    Canvas(modifier) {
        when (option.id) {
            ChatBackgroundIds.PATTERN_WAVES -> {
                val step = 56.dp.toPx() * densityScale
                val amplitude = 9.dp.toPx() * densityScale
                val stroke = Stroke(width = 2.dp.toPx() * densityScale)
                var y = step / 2f
                while (y < size.height + step) {
                    val path = Path()
                    path.moveTo(0f, y)
                    var x = 0f
                    val increment = (4.dp.toPx() * densityScale).coerceAtLeast(2f)
                    while (x <= size.width + increment) {
                        val dy = (sin((x / step) * 2.0 * PI) * amplitude).toFloat()
                        path.lineTo(x, y + dy)
                        x += increment
                    }
                    drawPath(path, ink, style = stroke)
                    y += step
                }
            }
            ChatBackgroundIds.PATTERN_DOTS -> {
                val gap = 26.dp.toPx() * densityScale
                val radius = 2.2.dp.toPx() * densityScale
                var row = 0
                var y = gap / 2f
                while (y < size.height + gap) {
                    var x = if (row % 2 == 0) gap / 2f else gap
                    while (x < size.width + gap) {
                        drawCircle(ink, radius, Offset(x, y))
                        x += gap
                    }
                    y += gap
                    row += 1
                }
            }
            else -> Unit
        }
    }
}

/** 设置页聊天背景预览卡片：底色 + 纹理 + 两个示意气泡。 */
@Composable
fun ChatBackgroundPreview(
    option: ChatBackgroundOption,
    dark: Boolean,
    modifier: Modifier = Modifier,
) {
    val base = if (option.kind == ChatBackgroundKind.Default) {
        MochiTheme.colorScheme.run { if (isDark) background else surfaceContainer }
    } else {
        Color(ChatBackgrounds.backgroundColorArgb(option, dark))
    }
    val incoming = MochiTheme.colorScheme.run { if (isDark) surfaceContainerHigh else surfaceContainerLowest }
    val outgoing = MochiTheme.colorScheme.primary
    Box(modifier.clip(MochiRoundedRectangle(0.dp)).background(base)) {
        if (option.kind == ChatBackgroundKind.Pattern) {
            ChatBackgroundPattern(
                option = option,
                dark = dark,
                modifier = Modifier.matchParentSize(),
                densityScale = 0.55f,
            )
        }
        Column(
            modifier = Modifier.fillMaxSize().padding(horizontal = 8.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
        ) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Start) {
                Box(
                    Modifier
                        .width(34.dp)
                        .height(10.dp)
                        .clip(MochiRoundedRectangle(5.dp))
                        .background(incoming),
                )
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                Box(
                    Modifier
                        .width(28.dp)
                        .height(10.dp)
                        .clip(MochiRoundedRectangle(5.dp))
                        .background(outgoing.copy(alpha = 0.85f)),
                )
            }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Start) {
                Box(
                    Modifier
                        .width(24.dp)
                        .height(10.dp)
                        .clip(MochiRoundedRectangle(5.dp))
                        .background(incoming),
                )
            }
        }
    }
}
