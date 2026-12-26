package com.zakchat.android.ui.glue

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiToastState
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.navigation.MochiNavigator
import ui.feice.mochi.theme.MochiTheme
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

val LocalGraph = staticCompositionLocalOf<AppGraph> { error("AppGraph is not provided") }
val LocalNav = staticCompositionLocalOf<MochiNavigator> { error("MochiNavigator is not provided") }
val LocalToast = staticCompositionLocalOf<MochiToastState> { error("MochiToastState is not provided") }

object Routes {
    const val MAIN = "main"
    const val CONTACT_REQUESTS = "contacts/requests"
    const val GROUP_NEW = "groups/new"
    const val MOMENT_COMPOSE = "moments/compose"
    const val PROFILE_EDIT = "profile/edit"
    const val SETTINGS_APPEARANCE = "settings/appearance"
    const val SETTINGS_NOTIFICATIONS = "settings/notifications"
    const val SETTINGS_STORAGE = "settings/storage"
    const val SETTINGS_ABOUT = "settings/about"
    const val SETTINGS_SERVER = "settings/server"
    const val SHOWCASE = "showcase"
    const val VIRTUAL_NEW = "virtual/new"

    fun chat(id: String) = "chat/$id"
    fun contact(id: String) = "contact/$id"
    fun virtualProfile(id: String) = "virtual/$id"
    fun virtualEdit(id: String) = "virtual/$id/edit"
    fun virtualSandbox(id: String) = "virtual/$id/sandbox"
}

/** 仅做本地图片解码 → Compose Image / MochiAvatar 接线；mochi 不自带图片加载器。 */
@Composable
fun rememberMediaBitmap(path: String?, maxSize: Int = 768): ImageBitmap? {
    val graph = LocalGraph.current
    val bitmap by produceState<ImageBitmap?>(initialValue = null, path, maxSize) {
        value = if (path.isNullOrBlank()) {
            null
        } else {
            withContext(Dispatchers.IO) {
                runCatching { graph.media.decodeBitmap(path, maxSize)?.asImageBitmap() }.getOrNull()
            }
        }
    }
    return bitmap
}

@Composable
fun MediaImage(
    path: String,
    modifier: Modifier = Modifier,
    contentDescription: String? = null,
    contentScale: ContentScale = ContentScale.Crop,
    maxSize: Int = 768,
) {
    val bitmap = rememberMediaBitmap(path, maxSize)
    if (bitmap != null) {
        Image(
            bitmap = bitmap,
            contentDescription = contentDescription,
            contentScale = contentScale,
            modifier = modifier,
        )
    } else {
        Box(
            modifier = modifier.background(MochiTheme.colorScheme.surfaceContainerHigh),
            contentAlignment = Alignment.Center,
        ) {
            MochiLucideIcon("image", tint = MochiTheme.colorScheme.onSurfaceVariant, size = 24.dp)
        }
    }
}

@Composable
fun MochiAvatarFor(
    name: String,
    avatarPath: String?,
    size: Dp,
    modifier: Modifier = Modifier,
) {
    val bitmap = rememberMediaBitmap(avatarPath, 256)
    if (bitmap != null) {
        MochiAvatar(size = size, modifier = modifier) {
            Image(
                bitmap = bitmap,
                contentDescription = name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.matchParentSize(),
            )
        }
    } else {
        MochiAvatar(initials = initialsOf(name), size = size, modifier = modifier)
    }
}

fun initialsOf(name: String): String {
    val trimmed = name.trim()
    if (trimmed.isEmpty()) return "?"
    val parts = trimmed.split(Regex("\\s+")).filter { it.isNotBlank() }
    return if (parts.size >= 2) {
        (parts[0].take(1) + parts[1].take(1)).uppercase(Locale.getDefault())
    } else {
        trimmed.take(2).uppercase(Locale.getDefault())
    }
}

// ------------------------------------------------------------------ 时间 / 字节

private fun startOfDay(ms: Long): Long {
    val calendar = Calendar.getInstance()
    calendar.timeInMillis = ms
    calendar.set(Calendar.HOUR_OF_DAY, 0)
    calendar.set(Calendar.MINUTE, 0)
    calendar.set(Calendar.SECOND, 0)
    calendar.set(Calendar.MILLISECOND, 0)
    return calendar.timeInMillis
}

fun sameDay(a: Long, b: Long): Boolean = startOfDay(a) == startOfDay(b)

private fun hm(ms: Long): String = SimpleDateFormat("HH:mm", Locale.getDefault()).format(Date(ms))

private fun md(ms: Long): String = SimpleDateFormat("M月d日", Locale.getDefault()).format(Date(ms))

private fun ymd(ms: Long): String = SimpleDateFormat("yyyy年M月d日", Locale.getDefault()).format(Date(ms))

private fun weekday(ms: Long): String {
    val names = arrayOf("周日", "周一", "周二", "周三", "周四", "周五", "周六")
    val calendar = Calendar.getInstance().apply { timeInMillis = ms }
    return names[calendar.get(Calendar.DAY_OF_WEEK) - 1]
}

fun formatChatTime(ms: Long): String {
    if (ms <= 0L) return ""
    val now = System.currentTimeMillis()
    val dayDiff = ((startOfDay(now) - startOfDay(ms)) / 86_400_000L).toInt()
    return when {
        dayDiff <= 0 -> hm(ms)
        dayDiff == 1 -> "昨天"
        dayDiff in 2..6 -> weekday(ms)
        Calendar.getInstance().apply { timeInMillis = ms }.get(Calendar.YEAR) ==
            Calendar.getInstance().apply { timeInMillis = now }.get(Calendar.YEAR) -> md(ms)
        else -> SimpleDateFormat("yy/M/d", Locale.getDefault()).format(Date(ms))
    }
}

fun formatRelativeTime(ms: Long): String {
    if (ms <= 0L) return ""
    val now = System.currentTimeMillis()
    val diff = (now - ms).coerceAtLeast(0L)
    return when {
        diff < 60_000L -> "刚刚"
        diff < 3_600_000L -> "${diff / 60_000L} 分钟前"
        sameDay(ms, now) -> "今天 ${hm(ms)}"
        startOfDay(now) - startOfDay(ms) == 86_400_000L -> "昨天 ${hm(ms)}"
        else -> "${md(ms)} ${hm(ms)}"
    }
}

fun formatGroupStamp(ms: Long): String {
    val now = System.currentTimeMillis()
    return when {
        sameDay(ms, now) -> hm(ms)
        startOfDay(now) - startOfDay(ms) == 86_400_000L -> "昨天 ${hm(ms)}"
        else -> "${md(ms)} ${hm(ms)}"
    }
}

fun formatFullTime(ms: Long): String {
    val now = System.currentTimeMillis()
    return when {
        sameDay(ms, now) -> "今天 ${hm(ms)}"
        startOfDay(now) - startOfDay(ms) == 86_400_000L -> "昨天 ${hm(ms)}"
        else -> "${ymd(ms)} ${hm(ms)}"
    }
}

fun formatLogTime(ms: Long): String {
    val now = System.currentTimeMillis()
    val clock = SimpleDateFormat("HH:mm:ss", Locale.getDefault()).format(Date(ms))
    return if (sameDay(ms, now)) clock else "${md(ms)} $clock"
}

fun shouldShowTimeStamp(previousCreatedAt: Long?, currentCreatedAt: Long): Boolean {
    if (previousCreatedAt == null) return true
    if (!sameDay(previousCreatedAt, currentCreatedAt)) return true
    return currentCreatedAt - previousCreatedAt > 5 * 60_000L
}

fun formatDuration(ms: Long): String {
    val totalSeconds = (ms / 1000L).coerceAtLeast(0L)
    return "%d:%02d".format(totalSeconds / 60, totalSeconds % 60)
}

fun formatBytes(bytes: Long): String {
    if (bytes < 1024) return "$bytes B"
    val kb = bytes / 1024.0
    if (kb < 1024) return String.format(Locale.getDefault(), "%.1f KB", kb)
    val mb = kb / 1024.0
    if (mb < 1024) return String.format(Locale.getDefault(), "%.1f MB", mb)
    return String.format(Locale.getDefault(), "%.2f GB", mb / 1024.0)
}

// ------------------------------------------------------------------ 消息展示

fun messagePreviewText(message: Message): String = when (message.kind) {
    MessageKind.Text -> message.text.replace('\n', ' ').take(60)
    MessageKind.Image -> if (message.attachments.size > 1) "[图片 ×${message.attachments.size}]" else "[图片]"
    MessageKind.File -> "[文件] ${message.attachments.firstOrNull()?.name.orEmpty()}".trim()
    MessageKind.Voice -> "[语音]"
    MessageKind.System -> message.text
}

fun attachmentLabel(attachment: Attachment): String = when {
    attachment.isImage -> "图片"
    attachment.isAudio -> "语音"
    else -> attachment.name.ifBlank { "文件" }
}

fun senderNameOf(message: Message, peerName: String): String = when {
    message.outgoing -> "我"
    message.senderName.isNotBlank() -> message.senderName
    else -> peerName
}

fun hostOf(url: String): String = url.trim().removePrefix("https://").removePrefix("http://").trimEnd('/').substringBefore('/')
