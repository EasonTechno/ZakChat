package com.zakchat.android.ui.glue

import android.graphics.drawable.BitmapDrawable
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import java.nio.charset.Charset
import coil.request.ErrorResult
import coil.request.ImageRequest
import coil.request.SuccessResult
import coil.size.Scale
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.ChatRecordCodec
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
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiAvatarDefaults
import ui.feice.mochi.basic.MochiBrowserState
import ui.feice.mochi.basic.MochiToastState
import ui.feice.mochi.basic.Text
import ui.feice.mochi.effect.content.MochiProgressiveImage
import ui.feice.mochi.navigation.MochiNavigator
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.MochiDefaults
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
    const val CONTACT_REQUESTS = "contacts/requests"
    const val GROUP_NEW = "groups/new"
    const val MOMENT_COMPOSE = "moments/compose"
    const val PROFILE_EDIT = "profile/edit"
    const val SETTINGS_APPEARANCE = "settings/appearance"
    const val SETTINGS_AI = "settings/ai"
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
private data class MediaLoadOutcome(
    val bitmap: ImageBitmap? = null,
    val httpStatus: Int? = null,
    val error: Throwable? = null,
)

private val MediaContentIdRegex = Regex("/api/v1/media/([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})/content")
private val UuidInUrlRegex = Regex("([0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12})")

/** 从稳定的头像/媒体 URL（或旧预签名 URL 的对象键）中提取附件 ID，用于 403/404 后刷新 URL 与稳定磁盘缓存键。 */
internal fun attachmentIdFromUrl(url: String?): String? {
    val raw = url?.trim().orEmpty()
    if (raw.isEmpty()) return null
    MediaContentIdRegex.find(raw)?.groupValues?.getOrNull(1)?.let { return it.lowercase() }
    val withoutQuery = raw.substringBefore('?').substringBefore('#')
    val lower = withoutQuery.lowercase()
    if (lower.contains("/avatar/") || lower.contains("/media/") || raw.contains("X-Amz-", ignoreCase = true)) {
        UuidInUrlRegex.find(withoutQuery)?.groupValues?.getOrNull(1)?.let { return it.lowercase() }
    }
    return null
}

internal fun resolveMediaUrl(graph: AppGraph, target: String): String {
    val trimmed = target.trim()
    val base = graph.api.baseUrl.trimEnd('/')
    return if (trimmed.startsWith("/api/")) base + trimmed else trimmed
}

private suspend fun loadLocalBitmap(graph: AppGraph, path: String, maxSize: Int): ImageBitmap? = withContext(Dispatchers.IO) {
    val localPath = if (path.startsWith("file://")) android.net.Uri.parse(path).path ?: path else path
    runCatching { graph.media.decodeBitmap(localPath, maxSize)?.asImageBitmap() }.getOrNull()
}

private suspend fun executeImageRequest(
    context: android.content.Context,
    graph: AppGraph,
    url: String,
    cacheKey: String,
    maxSize: Int,
    diskKey: String?,
): MediaLoadOutcome = withContext(Dispatchers.IO) {
    runCatching {
        val request = ImageRequest.Builder(context.applicationContext)
            .data(url)
            .size(maxSize, maxSize)
            .scale(Scale.FIT)
            .allowHardware(false)
            .memoryCacheKey("zakchat:$cacheKey@$maxSize")
            .apply { if (diskKey != null) diskCacheKey(diskKey) }
            .build()
        when (val result = graph.imageLoader.execute(request)) {
            is SuccessResult -> MediaLoadOutcome(((result.drawable as? BitmapDrawable)?.bitmap?.asImageBitmap()))
            is ErrorResult -> {
                val status = (result.throwable as? coil.network.HttpException)?.response?.code
                MediaLoadOutcome(null, status, result.throwable)
            }
        }
    }.getOrElse { MediaLoadOutcome(null, null, it) }
}

private suspend fun loadMediaBitmapOutcome(
    context: android.content.Context,
    graph: AppGraph,
    target: String,
    maxSize: Int,
    attachmentId: String? = null,
    forceRefresh: Boolean = false,
): MediaLoadOutcome = withContext(Dispatchers.IO) {
    val resolved = resolveMediaUrl(graph, target)
    val remote = resolved.startsWith("http://") || resolved.startsWith("https://")
    val resolvedId = attachmentId?.takeIf { it.isNotBlank() } ?: attachmentIdFromUrl(resolved)
    val cacheKey = resolvedId ?: resolved.substringBefore('?')
    val diskKey = if (remote || resolvedId != null) "zakchat-media:$cacheKey" else null
    if (!remote) {
        val local = loadLocalBitmap(graph, resolved, maxSize)
        if (local != null) return@withContext MediaLoadOutcome(local)
        if (resolved.startsWith("content://")) {
            return@withContext executeImageRequest(context, graph, resolved, cacheKey, maxSize, null)
        }
        return@withContext MediaLoadOutcome()
    }

    suspend fun tryLoad(url: String, key: String? = diskKey): MediaLoadOutcome =
        executeImageRequest(context, graph, resolveMediaUrl(graph, url), cacheKey, maxSize, key)

    val preferred = if (resolvedId != null) {
        graph.mediaUrls.cached(resolvedId)?.let { resolveMediaUrl(graph, it) } ?: resolved
    } else {
        resolved
    }
    var outcome = if (forceRefresh && resolvedId != null) MediaLoadOutcome() else tryLoad(preferred)
    if (outcome.bitmap != null) return@withContext outcome

    if (resolvedId != null) {
        // URL 过期/403/404 或加载失败：向服务端换取新的稳定地址并重试一次
        val fresh = graph.mediaUrls.refresh(resolvedId)
        if (!fresh.isNullOrBlank()) {
            val freshResolved = resolveMediaUrl(graph, fresh)
            if (freshResolved != preferred) {
                val second = tryLoad(freshResolved, "zakchat-media:$resolvedId")
                if (second.bitmap != null) return@withContext second
                outcome = second
            }
        } else {
            graph.mediaUrls.evict(resolvedId)
        }
        if (preferred != resolved) {
            val fallback = tryLoad(resolved)
            if (fallback.bitmap != null) return@withContext fallback
        }
    }
    // 无附件 id 的旧外部/预签名地址：放弃缓存键直接重试原始地址
    if (outcome.error != null && outcome.httpStatus == null && preferred == resolved) {
        val retry = tryLoad(resolved)
        if (retry.bitmap != null) return@withContext retry
        outcome = retry
    }
    outcome
}

suspend fun loadMediaBitmap(
    context: android.content.Context,
    graph: AppGraph,
    target: String,
    maxSize: Int,
    attachmentId: String? = null,
): ImageBitmap? = loadMediaBitmapOutcome(context, graph, target, maxSize, attachmentId).bitmap

@Composable
fun rememberMediaBitmap(path: String?, maxSize: Int = 768, attachmentId: String? = null): ImageBitmap? {
    val graph = LocalGraph.current
    val context = LocalContext.current
    val reloadTick by graph.mediaReloadTick.collectAsState()
    val bitmap by produceState<ImageBitmap?>(initialValue = null, path, maxSize, attachmentId, reloadTick) {
        val target = path?.takeIf { it.isNotBlank() } ?: return@produceState
        value = loadMediaBitmap(context, graph, target, maxSize, attachmentId)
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
    attachmentId: String? = null,
) {
    val bitmap = rememberMediaBitmap(path, maxSize, attachmentId)
    MochiProgressiveImage(
        image = bitmap,
        modifier = modifier,
        contentDescription = contentDescription,
        contentScale = contentScale,
        shape = MochiRoundedRectangle(0.dp),
        placeholderColor = MochiTheme.colorScheme.surfaceContainerHigh,
    )
}

/** 头像加载状态：加载中/失败显示占位，只有确认无头像（null/空）才显示首字母。 */
sealed interface AvatarLoadState {
    data object Loading : AvatarLoadState
    data object Empty : AvatarLoadState
    data class Loaded(val bitmap: ImageBitmap) : AvatarLoadState
    data object Failed : AvatarLoadState
}

/**
 * 头像异步加载：优先命中 Coil 内存/磁盘缓存；失败（403/404/断网）时
 * 刷新媒体地址与用户资料中的最新 avatar_url 后重试，不立刻回退字母。
 */
@Composable
fun rememberAvatarState(avatarPath: String?, maxSize: Int = 256): AvatarLoadState {
    val graph = LocalGraph.current
    val context = LocalContext.current
    val reloadTick by graph.mediaReloadTick.collectAsState()
    val path = avatarPath?.trim()?.takeIf { it.isNotEmpty() }
    val state by produceState<AvatarLoadState>(
        initialValue = if (path == null) AvatarLoadState.Empty else AvatarLoadState.Loading,
        path, maxSize, reloadTick,
    ) {
        if (path == null) {
            value = AvatarLoadState.Empty
            return@produceState
        }
        value = AvatarLoadState.Loading
        var outcome = loadMediaBitmapOutcome(context, graph, path, maxSize)
        outcome.bitmap?.let { value = AvatarLoadState.Loaded(it); return@produceState }
        // 刷新头像 URL / 资料缓存（服务端稳定头像 URL 或最新 avatar_url）
        val refreshed = graph.refreshAvatarData()
        if (!refreshed) delay(350)
        outcome = loadMediaBitmapOutcome(context, graph, path, maxSize, forceRefresh = true)
        outcome.bitmap?.let { value = AvatarLoadState.Loaded(it); return@produceState }
        // 给短时网络抖动/资料回填一次恢复窗口
        delay(1200)
        outcome = loadMediaBitmapOutcome(context, graph, path, maxSize, forceRefresh = true)
        outcome.bitmap?.let { value = AvatarLoadState.Loaded(it); return@produceState }
        value = AvatarLoadState.Failed
    }
    return state
}

@Composable
private fun AvatarSlot(
    name: String,
    avatarPath: String?,
    size: Dp,
    modifier: Modifier = Modifier,
) {
    when (val state = rememberAvatarState(avatarPath, 256)) {
        is AvatarLoadState.Loaded -> MochiAvatar(size = size, modifier = modifier) {
            Image(
                bitmap = state.bitmap,
                contentDescription = name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.matchParentSize(),
            )
        }
        AvatarLoadState.Empty -> MochiAvatar(initials = initialsOf(name), size = size, modifier = modifier)
        AvatarLoadState.Loading, AvatarLoadState.Failed -> MochiAvatar(size = size, modifier = modifier) {
            Box(Modifier.matchParentSize().background(MochiTheme.colorScheme.surfaceContainerHigh))
        }
    }
}

/** 所有头像统一为 mochi 圆形 MochiAvatar；有图片用图片，加载中显示占位，确认无头像才用姓名首字。 */
@Composable
fun MochiAvatarFor(
    name: String,
    avatarPath: String?,
    size: Dp,
    modifier: Modifier = Modifier,
) {
    AvatarSlot(name, avatarPath, size, modifier)
}

data class GroupAvatarMember(val name: String, val avatarPath: String? = null)

fun groupAvatarMembersOf(
    group: Group,
    contacts: List<Contact>,
    virtuals: List<VirtualContact>,
    meName: String,
    meAvatar: String?,
): List<GroupAvatarMember> =
    groupMembersOf(group, contacts, virtuals, meName, meAvatar).map { GroupAvatarMember(it.name, it.avatarPath) }

/**
 * 群聊头像：按 MochiAvatarGroup 的叠放规则显示成员真实头像（圆环、重叠、+N），
 * 成员没有头像时才回退为首字母圆形占位。
 */
@Composable
fun GroupAvatarFor(
    members: List<GroupAvatarMember>,
    modifier: Modifier = Modifier,
    size: Dp = 42.dp,
    borderColor: Color? = null,
) {
    val list = members
        .map { GroupAvatarMember(it.name.trim(), it.avatarPath?.trim()?.takeIf { p -> p.isNotEmpty() }) }
        .filter { it.name.isNotEmpty() }
        .ifEmpty { listOf(GroupAvatarMember("群聊", null)) }
    val max = if (size >= 56.dp) 3 else 2
    val avatarSize = when {
        list.size <= 1 -> size
        max == 2 -> size / 1.72f
        else -> size / 2.42f
    }
    val shown = if (list.size > max) list.take(max - 1) else list
    val extra = list.size - shown.size
    val ring = 2.dp
    val ringColor = borderColor ?: MochiTheme.colorScheme.surface
    Layout(
        content = {
            shown.forEach { member -> GroupAvatarMemberItem(member, avatarSize, ring, ringColor) }
            if (extra > 0) {
                Box(
                    modifier = Modifier
                        .size(avatarSize)
                        .background(MochiTheme.colorScheme.surfaceContainerHigh, CircleShape)
                        .border(ring, ringColor, CircleShape),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        "+$extra",
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurface,
                        maxLines = 1,
                    )
                }
            }
        },
        modifier = modifier,
    ) { measurables, constraints ->
        val placeables = measurables.map { it.measure(constraints.copy(minWidth = 0, minHeight = 0)) }
        val px = avatarSize.roundToPx()
        val step = (px * (1f - MochiAvatarDefaults.Overlap)).roundToInt()
        val w = if (placeables.isEmpty()) 0 else step * (placeables.size - 1) + px
        val rtl = layoutDirection == LayoutDirection.Rtl
        layout(w, px) {
            for (i in placeables.indices.reversed()) {
                val x = if (rtl) w - px - i * step else i * step
                placeables[i].place(x, 0)
            }
        }
    }
}

@Composable
private fun GroupAvatarMemberItem(member: GroupAvatarMember, size: Dp, ring: Dp, ringColor: Color) {
    val ringModifier = Modifier.border(ring, ringColor, CircleShape)
    AvatarSlot(member.name, member.avatarPath, size, ringModifier)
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

/** GB2312 一级字库按拼音排序的 23 个首字母边界（A–Z，无 I/U/V） */
private val Gb2312InitialBounds = intArrayOf(
    0xB0A1, 0xB0C5, 0xB2C1, 0xB4EE, 0xB6EA, 0xB7A2, 0xB8C1, 0xB9FE,
    0xBBF7, 0xBFA6, 0xC0AC, 0xC2E8, 0xC4C3, 0xC5B6, 0xC5BE, 0xC6DA,
    0xC8BB, 0xC8F6, 0xCBFA, 0xCDDA, 0xCEF4, 0xD1B9, 0xD4D1,
)
private const val Gb2312InitialLetters = "ABCDEFGHJKLMNOPQRSTWXYZ"
private const val Gb2312Level1Start = 0xB0A1
private const val Gb2312Level1End = 0xD7F9

/** 常见多音字姓氏按姓氏读音取首字母 */
private val PinyinNameOverrides: Map<Char, Char> = mapOf(
    '曾' to 'Z', '单' to 'S', '解' to 'X', '区' to 'O', '仇' to 'Q', '查' to 'Z',
    '任' to 'R', '朴' to 'P', '尉' to 'Y', '乐' to 'Y', '盖' to 'G', '缪' to 'M',
    '覃' to 'Q', '翟' to 'Z', '都' to 'D', '万' to 'W', '薄' to 'B', '卜' to 'B',
    '召' to 'S', '折' to 'S', '繁' to 'P', '员' to 'Y', '长' to 'C', '重' to 'C',
    '石' to 'S', '沈' to 'S', '藏' to 'Z', '种' to 'C',
)

/** Android 10+ 用 ICU Han-Latin 转换补全 GB2312 二级字库（如「鑫」「淼」等少见名字用字） */
private val hanTransliterator: android.icu.text.Transliterator? by lazy {
    if (android.os.Build.VERSION.SDK_INT < 29) {
        null
    } else {
        runCatching { android.icu.text.Transliterator.getInstance("Han-Latin") }.getOrNull()
    }
}

private fun hanInitialViaIcu(c: Char): Char? {
    if (android.os.Build.VERSION.SDK_INT < 29) return null
    val transliterator = hanTransliterator ?: return null
    val converted = runCatching { transliterator.transliterate(c.toString()) }.getOrNull() ?: return null
    return converted.firstOrNull { it in 'a'..'z' || it in 'A'..'Z' }?.uppercaseChar()
}

private fun gb2312InitialOfChar(c: Char): Char {
    val bytes = runCatching { c.toString().toByteArray(Charset.forName("GB2312")) }.getOrNull()
    if (bytes == null || bytes.size != 2) return '#'
    val code = ((bytes[0].toInt() and 0xFF) shl 8) or (bytes[1].toInt() and 0xFF)
    if (code < Gb2312Level1Start || code > Gb2312Level1End) return '#'
    var index = 0
    for (i in Gb2312InitialBounds.indices) {
        if (code >= Gb2312InitialBounds[i]) index = i else break
    }
    return Gb2312InitialLetters[index]
}

/** 首字符的拉丁首字母：英文取大写，中文取拼音首字母，其余（数字/符号/emoji）归 `#`。 */
fun latinInitialOfChar(c: Char): Char {
    if (c in 'A'..'Z') return c
    if (c in 'a'..'z') return c.uppercaseChar()
    if (c.code < 0x80) return '#'
    PinyinNameOverrides[c]?.let { return it }
    hanInitialViaIcu(c)?.let { return it }
    return gb2312InitialOfChar(c)
}

fun initialsOf(name: String): String {
    val trimmed = name.trim()
    if (trimmed.isEmpty()) return "?"
    val parts = trimmed.split(Regex("\\s+")).filter { it.isNotBlank() }
    val picks = if (parts.size >= 2) listOf(parts[0], parts[1]) else listOf(parts[0])
    val initials = picks.mapNotNull { part ->
        part.firstOrNull()?.let { latinInitialOfChar(it) }
    }.joinToString("")
    return initials.ifBlank { "#" }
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
    MessageKind.Text -> if (message.deleted) (if (message.deleteKind == "delete") "[消息已删除]" else "[消息已撤回]") else (ChatRecordCodec.previewTitle(message.text) ?: message.text.replace('\n', ' ').take(60))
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
