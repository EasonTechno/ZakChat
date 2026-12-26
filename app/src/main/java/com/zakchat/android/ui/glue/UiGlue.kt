package com.zakchat.android.ui.glue

import android.graphics.drawable.BitmapDrawable
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import coil.request.ImageRequest
import coil.request.SuccessResult
import coil.size.Scale
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.VirtualContact
import kotlinx.collections.immutable.toImmutableList
import com.zakchat.android.data.remote.ApiException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.launch
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiAvatarGroup
import ui.feice.mochi.basic.MochiBrowserState
import ui.feice.mochi.basic.MochiToastState
import ui.feice.mochi.effect.content.MochiProgressiveImage
import ui.feice.mochi.navigation.MochiNavigator
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiTheme
import androidx.compose.ui.platform.LocalContext
import java.text.SimpleDateFormat
import java.util.Calendar
import java.util.Date
import java.util.Locale

val LocalGraph = staticCompositionLocalOf<AppGraph> { error("AppGraph is not provided") }
val LocalNav = staticCompositionLocalOf<MochiNavigator> { error("MochiNavigator is not provided") }
val LocalToast = staticCompositionLocalOf<MochiToastState> { error("MochiToastState is not provided") }

/** 将远端操作的失败反馈给当前页面，同时保留页面退出时的协程取消行为。 */
internal fun CoroutineScope.launchRequest(
    toast: MochiToastState,
    onFinish: () -> Unit = {},
    action: suspend () -> Unit,
) = launch {
    try {
        action()
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        toast.show((e as? ApiException)?.userMessage() ?: e.message ?: "操作失败，请稍后重试")
    } finally {
        onFinish()
    }
}

val LocalBrowser = staticCompositionLocalOf<MochiBrowserState> { error("MochiBrowserState is not provided") }

object Routes {
    const val MAIN = "main"
    const val EDITOR = "editor"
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
    fun groupSettings(id: String) = "group/$id/settings"
    fun groupMembers(id: String) = "group/$id/members"
    fun virtualProfile(id: String) = "virtual/$id"
    fun virtualUnlock(id: String) = "virtual/$id/unlock"
    fun virtualPanel(id: String) = "virtual/$id/panel"
    fun virtualActAs(id: String) = "virtual/$id/actas"
    fun virtualSandbox(id: String) = "virtual/$id/sandbox"
}

/**
 * 图片加载接线（G2）：Coil 负责下载 / 解码 / 内存与磁盘缓存并返回 ImageBitmap，
 * 画面仍由 mochi 组件内容槽（MochiProgressiveImage / MochiLightbox 等）承载。
 */
/** G2：Coil 仅作图片基础设施（解码 / 内存与磁盘缓存为 Bitmap），供 mochi 内容槽使用。 */
suspend fun loadMediaBitmap(context: android.content.Context, graph: AppGraph, target: String, maxSize: Int): ImageBitmap? =
    withContext(Dispatchers.IO) {
        runCatching {
            val request = ImageRequest.Builder(context.applicationContext)
                .data(target)
                .size(maxSize, maxSize)
                .scale(Scale.FIT)
                .allowHardware(false)
                .memoryCacheKey("zakchat:$target@$maxSize")
                .build()
            val result = graph.imageLoader.execute(request)
            ((result as? SuccessResult)?.drawable as? BitmapDrawable)?.bitmap?.asImageBitmap()
        }.getOrNull()
    }

@Composable
fun rememberMediaBitmap(path: String?, maxSize: Int = 768): ImageBitmap? {
    val graph = LocalGraph.current
    val context = LocalContext.current
    val bitmap by produceState<ImageBitmap?>(initialValue = null, path, maxSize) {
        val target = path?.takeIf { it.isNotBlank() } ?: return@produceState
        value = loadMediaBitmap(context, graph, target, maxSize)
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
    MochiProgressiveImage(
        image = bitmap,
        modifier = modifier,
        contentDescription = contentDescription,
        contentScale = contentScale,
        shape = MochiRoundedRectangle(0.dp),
        placeholderColor = MochiTheme.colorScheme.surfaceContainerHigh,
    )
}

/** 所有头像统一为 mochi 圆形 MochiAvatar；有图片用图片，否则用姓名首字。 */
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

/**
 * 群聊头像：多层圆形头像堆叠（MochiAvatarGroup）。
 * 传入成员昵称（含群主/我）；成员较多时自动用「+N」收尾并适配 42dp 等列表头像槽位宽度。
 */
@Composable
fun GroupAvatarFor(
    memberNames: List<String>,
    modifier: Modifier = Modifier,
    size: Dp = 42.dp,
    borderColor: Color? = null,
) {
    val names = memberNames.map { it.trim() }.filter { it.isNotEmpty() }.ifEmpty { listOf("群聊") }
    val max = if (size >= 56.dp) 3 else 2
    val avatarSize = when {
        names.size <= 1 -> size
        max == 2 -> size / 1.72f
        else -> size / 2.42f
    }
    val initials = names.map { initialsOf(it) }.toImmutableList()
    if (borderColor != null) {
        MochiAvatarGroup(
            initials = initials,
            modifier = modifier,
            size = avatarSize,
            max = max,
            borderColor = borderColor,
        )
    } else {
        MochiAvatarGroup(
            initials = initials,
            modifier = modifier,
            size = avatarSize,
            max = max,
        )
    }
}

enum class GroupMemberRole(val label: String) {
    Owner("群主"),
    Admin("管理员"),
    Member("成员"),
}

data class GroupMemberInfo(
    val id: String,
    val name: String,
    val avatarPath: String?,
    val role: GroupMemberRole,
    val isVirtual: Boolean,
    val isMe: Boolean,
)

/** 解析群成员（含群主与我）并按角色排序：群主 → 管理员 → 成员 → 昵称。 */
fun groupMembersOf(
    group: Group,
    contacts: List<Contact>,
    virtuals: List<VirtualContact>,
    meName: String,
    meAvatar: String?,
): List<GroupMemberInfo> {
    val ids = (group.memberIds + group.ownerId).distinct()
    return ids.map { id ->
        val role = when {
            id == group.ownerId -> GroupMemberRole.Owner
            id in group.adminIds -> GroupMemberRole.Admin
            else -> GroupMemberRole.Member
        }
        when {
            id == ME_ID -> GroupMemberInfo(
                id = id,
                name = meName.ifBlank { "我" },
                avatarPath = meAvatar,
                role = role,
                isVirtual = false,
                isMe = true,
            )
            else -> {
                val virtual = virtuals.firstOrNull { it.id == id }
                val contact = contacts.firstOrNull { it.id == id }
                val remote = group.memberProfiles.firstOrNull { it.id == id }
                when {
                    virtual != null -> GroupMemberInfo(id, virtual.name, virtual.avatarPath, role, isVirtual = true, isMe = false)
                    contact != null -> GroupMemberInfo(id, contact.name, contact.avatarPath, role, isVirtual = false, isMe = false)
                    remote != null -> GroupMemberInfo(id, remote.name, remote.avatarUrl, role, remote.isVirtual, isMe = false)
                    else -> GroupMemberInfo(id, "已注销成员", null, role, isVirtual = true, isMe = false)
                }
            }
        }
    }.sortedWith(compareBy({ it.role.ordinal }, { it.name.lowercase() }))
}

fun initialsOf(name: String): String {
    val trimmed = name.trim()
    if (trimmed.isEmpty()) return "?"
    val parts = trimmed.split(Regex("\\s+")).filter { it.isNotBlank() }
    return if (parts.size >= 2) {
        (parts[0].take(1) + parts[1].take(1)).uppercase(Locale.getDefault())
    } else {
        // 单字昵称：统一取首字符（中文取首字、英文取首字母大写），圆形头像里更干净
        trimmed.take(1).uppercase(Locale.getDefault())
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
