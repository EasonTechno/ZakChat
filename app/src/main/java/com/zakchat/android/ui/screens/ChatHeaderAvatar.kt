package com.zakchat.android.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import com.zakchat.android.ui.glue.initialsOf
import com.zakchat.android.ui.glue.rememberMediaBitmap
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiAvatarButton
import ui.feice.mochi.basic.MochiButtonDefaults
import ui.feice.mochi.effect.content.mochiBounce

/**
 * 会话页顶栏头像：使用 mochi 官方圆形 MochiAvatarButton（44dp 点击热区 + 外框圆环），
 * 与返回按钮之间由父容器统一留出 10dp 间距。
 * 普通联系人单击进入资料页；虚拟联系人额外支持 3 秒窗口内连续轻点 5 次进入全屏访问验证。
 */
@Composable
internal fun ChatHeaderAvatar(
    name: String,
    avatarPath: String?,
    enableFiveTap: Boolean,
    onTap: () -> Unit,
    onFiveTap: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val scope = rememberCoroutineScope()
    var tapTimes by remember { mutableStateOf(listOf<Long>()) }
    var pulse by remember { mutableIntStateOf(0) }
    var pending by remember { mutableStateOf<Job?>(null) }
    val bitmap = rememberMediaBitmap(avatarPath, 256)

    fun handleTap() {
        val now = System.currentTimeMillis()
        val recent = (tapTimes.filter { now - it <= 3_000L } + now).takeLast(8)
        tapTimes = recent
        pulse += 1
        if (enableFiveTap && recent.size >= 5) {
            pending?.cancel()
            pending = null
            tapTimes = emptyList()
            onFiveTap()
            return
        }
        if (enableFiveTap) {
            pending?.cancel()
            pending = scope.launch {
                // 等待可能的连击；期间没有新的点击才按单击打开资料页。
                delay(420)
                pending = null
                tapTimes = emptyList()
                onTap()
            }
        } else {
            onTap()
        }
    }

    // 44dp 点击热区 + 纯圆形头像（透明外框，不额外画白色圆环/胶囊形边框）
    MochiAvatarButton(
        onClick = { handleTap() },
        modifier = modifier.mochiBounce(trigger = pulse.takeIf { it > 0 }, depth = 0.12f),
        size = 44.dp,
        inset = 4.dp,
        colors = MochiButtonDefaults.barColors().copy(
            container = Color.Transparent,
            pressedContainer = Color.Transparent,
            disabledContainer = Color.Transparent,
        ),
    ) {
        if (bitmap != null) {
            Image(
                bitmap = bitmap,
                contentDescription = name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            MochiAvatar(initials = initialsOf(name), size = 36.dp)
        }
    }
}
