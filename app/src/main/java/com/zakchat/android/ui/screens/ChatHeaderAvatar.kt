package com.zakchat.android.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import com.zakchat.android.ui.glue.MochiAvatarFor
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.effect.content.mochiBounce
import ui.feice.mochi.shape.MochiRoundedRectangle

/**
 * 会话页顶部头像：普通联系人单击直接进资料页；虚拟联系人外观完全一致，
 * 额外支持 3 秒窗口内连续轻点 5 次（onFiveTap）进入全屏访问验证。
 * 每次被计入的点击都会触发一次轻微 mochiBounce 作为可发现性反馈。
 */
@Composable
internal fun ChatHeaderAvatar(
    name: String,
    avatarPath: String?,
    enableFiveTap: Boolean,
    onTap: () -> Unit,
    onFiveTap: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var tapTimes by remember { mutableStateOf(listOf<Long>()) }
    var pulse by remember { mutableIntStateOf(0) }
    var pending by remember { mutableStateOf<Job?>(null) }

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

    Box(
        modifier = Modifier
            .size(36.dp)
            .clip(MochiRoundedRectangle(18.dp))
            .mochiBounce(trigger = pulse.takeIf { it > 0 }, depth = 0.12f)
            .clickable { handleTap() },
        contentAlignment = Alignment.Center,
    ) {
        MochiAvatarFor(name = name, avatarPath = avatarPath, size = 32.dp)
    }
}
