package com.zakchat.android.ui.screens

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import com.zakchat.android.ui.glue.initialsOf
import com.zakchat.android.ui.glue.rememberMediaBitmap
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiAvatarButton
import ui.feice.mochi.basic.MochiButtonDefaults
import ui.feice.mochi.effect.content.mochiBounce

/**
 * 会话页顶栏头像：使用 mochi 官方圆形 MochiAvatarButton（44dp 点击热区 + 外框圆环），
 * 与返回按钮之间由父容器统一留出 10dp 间距。单击直接进入资料页。
 */
@Composable
internal fun ChatHeaderAvatar(
    name: String,
    avatarPath: String?,
    onTap: () -> Unit,
    modifier: Modifier = Modifier,
) {
    var pulse by remember { mutableIntStateOf(0) }
    val bitmap = rememberMediaBitmap(avatarPath, 256)

    // 44dp 点击热区 + 纯圆形头像（透明外框，不额外画白色圆环/胶囊形边框）
    MochiAvatarButton(
        onClick = {
            pulse += 1
            onTap()
        },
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
