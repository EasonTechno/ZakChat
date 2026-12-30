package com.zakchat.android.ui.groups

import com.zakchat.android.data.remote.ApiException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

/** 群详情（`GET /groups/{id}` 与 `PATCH /groups/{id}` 的完整字段）。 */
data class GroupAdminDetail(
    val id: String,
    val conversationId: String,
    val name: String,
    val avatarUrl: String?,
    val ownerId: String,
    val announcement: String,
    val maxMembers: Int,
    val memberCount: Int,
    val myRole: String,
    val createdAtMs: Long,
    val updatedAtMs: Long,
    val dissolved: Boolean,
)

/** 群成员完整视图（含群昵称、禁言截止时间与加入时间）。 */
data class GroupAdminMember(
    val userId: String,
    val displayName: String,
    val zakId: String,
    val avatarUrl: String?,
    val role: String,
    val groupNickname: String?,
    val mutedUntilMs: Long?,
    val joinedAtMs: Long,
    val leftAtMs: Long?,
    val isVirtual: Boolean,
) {
    val roleLabel: String get() = groupRoleLabel(role)

    /** 群内展示名：优先群昵称，其次昵称/ZakID，最后兜底。 */
    val groupDisplayName: String
        get() = groupNickname?.trim()?.takeIf { it.isNotEmpty() }
            ?: displayName.trim().takeIf { it.isNotEmpty() }
            ?: zakId.trim().takeIf { it.isNotEmpty() }
            ?: "成员"

    val hasGroupNickname: Boolean
        get() = groupNickname?.trim()?.takeIf { it.isNotEmpty() } != null
}

enum class GroupRoleFilter(val label: String, val role: String?) {
    All("全部", null),
    Owner("群主", "owner"),
    Admin("管理员", "admin"),
    Member("成员", "member"),
}

fun groupRoleLabel(role: String): String = when (role.trim().lowercase(Locale.ROOT)) {
    "owner" -> "群主"
    "admin" -> "管理员"
    else -> "成员"
}

fun groupRoleRank(role: String): Int = when (role.trim().lowercase(Locale.ROOT)) {
    "owner" -> 0
    "admin" -> 1
    "member" -> 2
    else -> 3
}

fun GroupAdminMember.isMutedAt(nowMs: Long): Boolean =
    mutedUntilMs?.let { it > nowMs } == true

fun GroupAdminMember.mutedUntilText(nowMs: Long): String? =
    mutedUntilMs?.takeIf { it > nowMs }?.let { formatMuteUntil(it) }

/** 成员搜索与角色筛选（群昵称/昵称/ZakID/角色名均可命中）。 */
fun filterGroupMembers(
    members: List<GroupAdminMember>,
    query: String,
    roleFilter: GroupRoleFilter = GroupRoleFilter.All,
): List<GroupAdminMember> {
    val keyword = query.trim()
    return members
        .asSequence()
        .filter { it.leftAtMs == null }
        .filter { roleFilter.role == null || it.role.trim().lowercase(Locale.ROOT) == roleFilter.role }
        .filter { member ->
            if (keyword.isEmpty()) true else {
                member.groupDisplayName.contains(keyword, ignoreCase = true) ||
                    member.displayName.contains(keyword, ignoreCase = true) ||
                    member.groupNickname.orEmpty().contains(keyword, ignoreCase = true) ||
                    member.zakId.contains(keyword, ignoreCase = true) ||
                    member.roleLabel.contains(keyword, ignoreCase = true)
            }
        }
        .sortedWith(compareBy({ groupRoleRank(it.role) }, { it.groupDisplayName.lowercase(Locale.ROOT) }))
        .toList()
}

fun sortedActiveMembers(members: List<GroupAdminMember>): List<GroupAdminMember> =
    filterGroupMembers(members, query = "", roleFilter = GroupRoleFilter.All)

data class MuteDurationOption(val label: String, val millis: Long)

/** 禁言时长档位（10 分钟 → 30 天）。 */
val MuteDurationOptions: List<MuteDurationOption> = listOf(
    MuteDurationOption("10 分钟", 10 * 60_000L),
    MuteDurationOption("30 分钟", 30 * 60_000L),
    MuteDurationOption("1 小时", 60 * 60_000L),
    MuteDurationOption("6 小时", 6 * 60 * 60_000L),
    MuteDurationOption("12 小时", 12 * 60 * 60_000L),
    MuteDurationOption("1 天", 24 * 60 * 60_000L),
    MuteDurationOption("7 天", 7 * 24 * 60 * 60_000L),
    MuteDurationOption("30 天", 30 * 24 * 60 * 60_000L),
)

const val DEFAULT_MUTE_OPTION_INDEX = 2

fun formatMuteUntil(untilMs: Long, nowMs: Long = System.currentTimeMillis()): String {
    val until = Date(untilMs)
    val now = Date(nowMs)
    val sameYear = SimpleDateFormat("yyyy", Locale.getDefault()).apply {
        timeZone = TimeZone.getDefault()
    }.let { fmt -> fmt.format(until) == fmt.format(now) }
    val pattern = if (sameYear) "MM-dd HH:mm" else "yyyy-MM-dd HH:mm"
    return SimpleDateFormat(pattern, Locale.getDefault()).format(until)
}

fun formatJoinedDate(joinedAtMs: Long): String {
    if (joinedAtMs <= 0L) return ""
    val date = SimpleDateFormat("yyyy-MM-dd", Locale.getDefault()).format(Date(joinedAtMs))
    return "$date 加入"
}

fun memberSubtitle(member: GroupAdminMember, nowMs: Long): String {
    val parts = ArrayList<String>(3)
    parts += member.roleLabel
    if (member.hasGroupNickname && member.displayName.isNotBlank() && member.groupNickname?.trim() != member.displayName.trim()) {
        parts += "昵称 ${member.displayName.trim()}"
    }
    formatJoinedDate(member.joinedAtMs).takeIf { it.isNotEmpty() }?.let { parts += it }
    member.mutedUntilText(nowMs)?.let { parts += "禁言至 $it" }
    return parts.joinToString(" · ")
}

/** 服务端 `muted_until` 使用 RFC 3339 UTC 时间戳。 */
fun formatIsoUtc(ms: Long): String {
    val fmt = SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ss'Z'", Locale.US)
    fmt.timeZone = TimeZone.getTimeZone("UTC")
    return fmt.format(Date(ms))
}

/** OD-09：仅群主/管理员可使用 @全体成员。 */
fun canMentionAll(role: String?, active: Boolean): Boolean {
    if (!active) return false
    val normalized = role?.trim()?.lowercase(Locale.ROOT)
    return normalized == "owner" || normalized == "admin"
}

/** @全体成员提醒的显式提及对象：其余活跃真人成员（不触达角色账号，最多 20 个）。 */
fun mentionAllTargetIds(
    members: List<GroupAdminMember>,
    selfId: String,
    limit: Int = 20,
): List<String> = members
    .asSequence()
    .filter { it.leftAtMs == null }
    .filter { it.userId.isNotBlank() && it.userId != selfId }
    .filter { !it.isVirtual }
    .map { it.userId }
    .distinct()
    .take(limit.coerceAtLeast(0))
    .toList()

/** 组装 @全体成员 提醒正文（避免重复前缀）。 */
fun buildMentionAllText(input: String): String {
    val clean = input.trim()
    if (clean.isEmpty()) return ""
    return if (clean.startsWith("@全体成员")) clean else "@全体成员 $clean"
}

private const val CJK_START = 0x4E00
private const val CJK_END = 0x9FFF
private val GROUP_VALIDATION_FIELDS = setOf(
    "name",
    "announcement",
    "group_nickname",
    "muted_until",
    "mentions",
    "avatar_attachment_id",
    "role",
    "user_ids",
)

private fun looksLikeChinese(message: String): Boolean =
    message.isNotBlank() && !message.startsWith("HTTP ") && message.any { it.code in CJK_START..CJK_END }

/** 群管理操作的清晰错误提示：优先保留服务端可读中文原因，其次按错误码映射。 */
fun groupErrorMessage(error: Throwable): String {
    if (error is IllegalArgumentException) {
        return error.message?.trim()?.takeIf { it.isNotEmpty() } ?: "操作失败"
    }
    if (error is ApiException) {
        val raw = error.message.trim()
        val chinese = looksLikeChinese(raw)
        return when (error.code) {
            "muted" -> if (chinese) raw else "你已被禁言"
            "forbidden", "group_dissolved", "group_full", "owner_must_transfer",
            "not_group_member", "conflict" ->
                if (chinese) raw else error.userMessage()
            "validation_error" -> {
                val field = error.details?.optString("field").orEmpty()
                if (field in GROUP_VALIDATION_FIELDS && chinese) raw else error.userMessage()
            }
            "send_failed" -> raw.takeIf { it.isNotEmpty() && !it.startsWith("HTTP ") }
                ?: "发送失败，请稍后重试"
            else -> error.userMessage()
        }
    }
    return error.message?.trim()?.takeIf { it.isNotEmpty() } ?: "操作失败，请稍后重试"
}
