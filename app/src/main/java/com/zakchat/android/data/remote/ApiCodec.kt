package com.zakchat.android.data.remote

import com.zakchat.android.data.model.AiConfig
import com.zakchat.android.data.model.AiConfigTestResult
import com.zakchat.android.data.model.AiSuggestionAction
import com.zakchat.android.data.model.AiSuggestionCard
import com.zakchat.android.data.model.AiSuggestionItem
import com.zakchat.android.data.model.AiSuggestionsResult
import com.zakchat.android.data.model.AppReleaseInfo
import com.zakchat.android.data.model.AuthSession
import com.zakchat.android.data.model.BootstrapSnapshot
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Distillation
import com.zakchat.android.data.model.DistillationStatus
import com.zakchat.android.data.model.FriendItem
import com.zakchat.android.data.model.FriendRequest
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.Friendship
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.GroupMemberInfo
import com.zakchat.android.data.model.ImCredentials
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.MessagePage
import com.zakchat.android.data.model.MessageStatus
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.MomentComment
import com.zakchat.android.data.model.MomentLikeResult
import com.zakchat.android.data.model.PersonaDims
import com.zakchat.android.data.model.PersonaView
import com.zakchat.android.data.model.PolicyValues
import com.zakchat.android.data.model.RemoteAttachment
import com.zakchat.android.data.model.RemoteUser
import com.zakchat.android.data.model.RemoteUserSummary
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.SandboxExecResult
import com.zakchat.android.data.model.SandboxLog
import com.zakchat.android.data.model.SandboxStatus
import com.zakchat.android.data.model.SyncEventItem
import com.zakchat.android.data.model.SyncEventsPage
import com.zakchat.android.data.model.UploadHeader
import com.zakchat.android.data.model.UploadSlot
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VcRun
import com.zakchat.android.data.model.VcRunEvent
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.model.VirtualPolicies
import com.zakchat.android.data.model.FriendPolicy
import org.json.JSONObject
import java.util.Calendar
import java.util.TimeZone

/** 服务端 snake_case JSON ⇄ 客户端领域模型 编解码（对应 docs/openapi.yaml）。 */

private val ISO_REGEX =
    Regex("""^(\d{4})-(\d{2})-(\d{2})[T ](\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,9}))?(Z|[+-]\d{2}:?\d{2})?$""")

fun parseIsoTime(value: String?): Long {
    if (value.isNullOrBlank()) return 0L
    val m = ISO_REGEX.find(value.trim()) ?: return 0L
    val g = m.groupValues
    val cal = Calendar.getInstance(TimeZone.getTimeZone("UTC"))
    cal.clear()
    cal.set(g[1].toInt(), g[2].toInt() - 1, g[3].toInt(), g[4].toInt(), g[5].toInt(), g[6].toInt())
    val frac = g[7]
    cal.set(Calendar.MILLISECOND, if (frac.isEmpty()) 0 else frac.padEnd(3, '0').take(3).toInt())
    var epoch = cal.timeInMillis
    val tz = g[8]
    if (tz.isNotEmpty() && tz != "Z") {
        val sign = if (tz[0] == '-') -1 else 1
        val clean = tz.substring(1).replace(":", "")
        val hh = clean.substring(0, 2).toInt()
        val mm = clean.substring(2, 4).toInt()
        epoch -= sign * (hh * 60 + mm) * 60_000L
    }
    return epoch
}

internal fun JSONObject.optObj(key: String): JSONObject? =
    if (!has(key) || isNull(key)) null else optJSONObject(key)

private fun JSONObject.s(key: String, def: String = ""): String =
    if (has(key) && !isNull(key)) optString(key, def) else def

private fun JSONObject.so(key: String): String? =
    if (!has(key) || isNull(key)) null else optString(key, "")

private fun JSONObject.b(key: String, def: Boolean = false): Boolean =
    if (has(key) && !isNull(key)) optBoolean(key, def) else def

private fun JSONObject.i(key: String, def: Int = 0): Int =
    if (has(key) && !isNull(key)) optInt(key, def) else def

private fun JSONObject.l(key: String, def: Long = 0L): Long =
    if (has(key) && !isNull(key)) optLong(key, def) else def

private fun JSONObject.objs(key: String): List<JSONObject> {
    val arr = optJSONArray(key) ?: return emptyList()
    return (0 until arr.length()).mapNotNull { arr.optJSONObject(it) }
}

private fun JSONObject.strs(key: String): List<String> {
    val arr = optJSONArray(key) ?: return emptyList()
    return (0 until arr.length()).map { arr.optString(it, "") }
}

// ---------------------------------------------------------------- Users / Auth

fun parseIm(obj: JSONObject?): ImCredentials {
    if (obj == null) return ImCredentials()
    return ImCredentials(
        imUserId = obj.s("im_user_id"),
        token = obj.s("token"),
        host = obj.s("host"),
        tcpPort = obj.i("tcp_port", 8901),
        useTls = obj.b("use_tls"),
        expiresAt = parseIsoTime(obj.so("expires_at")),
    )
}

/** 字段优先级：zak_id（新契约）→ zakId → rain_id（旧服务端兼容）。 */
internal fun pickZakId(vararg candidates: String?): String =
    candidates.firstOrNull { !it.isNullOrBlank() }?.trim().orEmpty()

fun JSONObject.zakIdValue(): String =
    pickZakId(s("zak_id"), s("zakId"), s("rain_id"))

fun parseRemoteUserSummary(obj: JSONObject?): RemoteUserSummary {
    if (obj == null) return RemoteUserSummary(id = "")
    return RemoteUserSummary(
        id = obj.s("id"),
        zakId = obj.zakIdValue(),
        displayName = obj.s("display_name"),
        avatarUrl = obj.so("avatar_url"),
        bio = obj.s("bio"),
        isVirtual = obj.b("is_virtual"),
        deletedAt = obj.so("deleted_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
    )
}

fun parseRemoteUser(obj: JSONObject): RemoteUser = RemoteUser(
    summary = parseRemoteUserSummary(obj),
    isElite = obj.b("is_elite"),
    relationship = obj.s("relationship", "none"),
    createdAt = parseIsoTime(obj.so("created_at")),
    email = obj.so("email"),
    profileCompleted = obj.b("profile_completed"),
)

fun parseMe(obj: JSONObject): UserProfile {
    val summary = parseRemoteUserSummary(obj)
    return UserProfile(
        id = summary.id,
        zakId = summary.zakId,
        nickname = summary.displayName,
        bio = summary.bio,
        avatarPath = summary.avatarUrl,
        isElite = obj.b("is_elite"),
        unreadTotal = obj.i("unread_total"),
        email = obj.s("email"),
        profileCompleted = obj.b("profile_completed"),
    )
}

fun parseTokenPair(json: JSONObject, deviceId: String): AuthSession = AuthSession(
    accessToken = json.s("access_token"),
    refreshToken = json.s("refresh_token"),
    expiresIn = json.l("expires_in", 900),
    refreshExpiresIn = json.l("refresh_expires_in", 2592000),
    user = parseRemoteUser(json.optJSONObject("user") ?: JSONObject()),
    im = parseIm(json.optJSONObject("im")),
    deviceId = deviceId,
)

// ---------------------------------------------------------------- Friends

fun parseFriendship(obj: JSONObject): Friendship = Friendship(
    id = obj.s("id"),
    status = obj.s("status", "pending"),
    autoAccepted = obj.b("auto_accepted"),
    requester = parseRemoteUserSummary(obj.optJSONObject("requester")),
    addressee = parseRemoteUserSummary(obj.optJSONObject("addressee")),
    message = obj.so("message"),
    createdAt = parseIsoTime(obj.so("created_at")),
    respondedAt = obj.so("responded_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
)

fun parseFriendItem(obj: JSONObject): FriendItem = FriendItem(
    user = parseRemoteUserSummary(obj.optJSONObject("user")),
    isVirtual = obj.b("is_virtual"),
    friendSince = parseIsoTime(obj.so("friend_since")),
)

fun friendshipToRequest(f: Friendship, myId: String): FriendRequest {
    val other = f.other(myId)
    return FriendRequest(
        id = f.id,
        name = other.displayName.ifBlank { other.zakId },
        note = f.message.orEmpty(),
        status = when (f.status) {
            "accepted" -> FriendRequestStatus.Accepted
            "rejected" -> FriendRequestStatus.Rejected
            else -> FriendRequestStatus.Pending
        },
        autoApproved = f.autoAccepted,
        contactId = other.id,
        createdAt = f.createdAt,
        outgoing = f.isOutgoing(myId),
        userId = other.id,
        avatarUrl = other.avatarUrl,
    )
}

fun friendItemToContact(item: FriendItem): Contact = Contact(
    id = item.user.id,
    name = item.user.displayName.ifBlank { item.user.zakId },
    note = "",
    bio = item.user.bio,
    avatarPath = item.user.avatarUrl,
    createdAt = item.friendSince,
    updatedAt = item.friendSince,
    zakId = item.user.zakId,
    isVirtual = item.isVirtual,
)

// ---------------------------------------------------------------- Conversations / Messages

fun parseConversation(obj: JSONObject, myId: String): Conversation {
    val type = obj.s("type", "direct")
    val group = obj.optObj("group")
    val peer = obj.optObj("peer")
    val isGroup = type == "group"
    val kind = when {
        isGroup -> ConversationKind.Group
        peer != null && peer.b("is_virtual") -> ConversationKind.Virtual
        else -> ConversationKind.Direct
    }
    val last = obj.optObj("last_message")
    val preview = last?.let { lm ->
        when {
            lm.b("deleted") -> if (lm.s("delete_kind") == "delete") "[消息已删除]" else "[消息已撤回]"
            lm.so("content_preview")?.isNotBlank() == true -> lm.s("content_preview")
            else -> when (lm.s("content_type")) {
                "image" -> "[图片]"
                "file" -> "[文件]"
                "system" -> lm.s("content_preview", "系统消息")
                else -> ""
            }
        }
    }?.takeIf { it.isNotBlank() }
    val lastAt = parseIsoTime(obj.so("last_message_at")).let { t ->
        if (t > 0) t else parseIsoTime(last?.so("created_at"))
    }
    return Conversation(
        id = obj.s("id"),
        kind = kind,
        peerId = peer?.s("id"),
        groupId = group?.s("id"),
        title = (if (isGroup) group?.s("name") else peer?.s("display_name")).orEmpty(),
        avatarPath = if (isGroup) group?.so("avatar_url") else peer?.so("avatar_url"),
        pinned = obj.b("is_pinned"),
        muted = obj.b("is_muted"),
        unreadCount = obj.i("unread_count"),
        lastMessagePreview = preview,
        lastMessageAt = lastAt,
        createdAt = parseIsoTime(obj.so("created_at")),
        updatedAt = parseIsoTime(obj.so("updated_at")),
        lastSeq = obj.l("last_seq"),
        clearedBeforeSeq = obj.l("cleared_before_seq"),
        canSend = obj.b("can_send", true),
        peerIsVirtual = peer?.b("is_virtual") ?: false,
    )
}

fun parseAttachment(obj: JSONObject, localPaths: Map<String, String> = emptyMap()): RemoteAttachment = RemoteAttachment(
    id = obj.s("id"),
    purpose = obj.s("purpose"),
    filename = obj.s("filename"),
    mimeType = obj.s("mime_type", "application/octet-stream"),
    sizeBytes = obj.l("size_bytes"),
    width = if (obj.has("width") && !obj.isNull("width")) obj.optInt("width") else null,
    height = if (obj.has("height") && !obj.isNull("height")) obj.optInt("height") else null,
    status = obj.s("status"),
    url = obj.so("stable_url") ?: obj.so("url"),
)

fun parseMessage(
    obj: JSONObject,
    myId: String,
    localPaths: Map<String, String> = emptyMap(),
): Message {
    val deleted = obj.b("deleted")
    val source = obj.s("source", "user")
    val senderId = obj.so("sender_id").orEmpty()
    val sender = obj.optObj("sender")
    val rawType = obj.s("content_type", "text")
    val kind = when {
        deleted || rawType == "system" -> MessageKind.System
        rawType == "image" -> MessageKind.Image
        rawType == "file" -> MessageKind.File
        else -> MessageKind.Text
    }
    val outgoing = myId.isNotEmpty() && senderId == myId
    val deleteKind = obj.so("delete_kind")
    val deletedBy = obj.so("deleted_by")
    val text = when {
        deleted -> if (deleteKind == "delete") "消息已删除" else if (outgoing) "你撤回了一条消息" else "对方撤回了一条消息"
        else -> obj.s("content")
    }
    val attachments = if (deleted) emptyList() else obj.objs("attachments").map { a ->
        val id = a.s("id")
        val stable = a.so("stable_url")
        val url = stable ?: a.so("url")
        val localPath = localPaths[id]
        val mime = a.s("mime_type", "application/octet-stream")
        com.zakchat.android.data.model.Attachment(
            id = id,
            path = localPath?.takeIf { it.isNotBlank() } ?: url.orEmpty(),
            name = a.s("filename"),
            mime = mime.ifBlank { "image/jpeg" },
            width = if (a.has("width") && !a.isNull("width")) a.optInt("width") else 0,
            height = if (a.has("height") && !a.isNull("height")) a.optInt("height") else 0,
            sizeBytes = a.l("size_bytes"),
            remoteId = id,
            remoteUrl = url,
            stableUrl = stable,
        )
    }
    return Message(
        id = obj.s("id"),
        conversationId = obj.s("conversation_id"),
        senderId = senderId,
        senderName = sender?.s("display_name").orEmpty(),
        outgoing = outgoing,
        kind = kind,
        text = text,
        attachments = attachments,
        replyToId = obj.so("reply_to_message_id"),
        replySender = null,
        replyPreview = null,
        createdAt = parseIsoTime(obj.so("created_at")),
        status = MessageStatus.Sent,
        autoReply = source == "ai",
        impersonation = source == "impersonation",
        mentions = obj.strs("mentions"),
        seq = obj.l("seq"),
        clientMsgId = obj.so("client_msg_id"),
        errorMessage = null,
        retryable = true,
        source = source,
        deleted = deleted,
        deleteKind = deleteKind,
        deletedBy = deletedBy,
    )
}

fun parseMessagePage(
    obj: JSONObject,
    myId: String,
    localPathsByAttachment: Map<String, String> = emptyMap(),
): MessagePage {
    val items = obj.objs("items").map { parseMessage(it, myId, localPathsByAttachment) }
    return MessagePage(
        items = items,
        nextBeforeSeq = if (obj.has("next_before_seq") && !obj.isNull("next_before_seq")) obj.optLong("next_before_seq") else null,
        nextAfterSeq = if (obj.has("next_after_seq") && !obj.isNull("next_after_seq")) obj.optLong("next_after_seq") else null,
        hasMore = obj.b("has_more"),
    )
}

// ---------------------------------------------------------------- Groups

fun parseGroup(obj: JSONObject): Group = Group(
    id = obj.s("id"),
    name = obj.s("name"),
    announcement = obj.s("announcement"),
    memberIds = emptyList(),
    ownerId = obj.s("owner_id"),
    createdAt = parseIsoTime(obj.so("created_at")),
    updatedAt = parseIsoTime(obj.so("updated_at")),
    conversationId = obj.s("conversation_id"),
    memberProfiles = emptyList(),
    myRole = obj.s("my_role", "member"),
)

fun parseGroupMember(obj: JSONObject): GroupMemberInfo {
    val user = parseRemoteUserSummary(obj.optJSONObject("user"))
    return GroupMemberInfo(
        id = user.id,
        name = user.displayName.ifBlank { user.zakId },
        avatarUrl = user.avatarUrl,
        isVirtual = user.isVirtual,
        role = obj.s("role", "member"),
    )
}

// ---------------------------------------------------------------- Moments

fun parseMoment(obj: JSONObject, comments: List<MomentComment> = emptyList()): Moment {
    val author = parseRemoteUserSummary(obj.optJSONObject("author"))
    val images = obj.objs("media").sortedBy { it.i("position") }.map { m ->
        val attachmentId = m.s("attachment_id")
        val stable = m.so("stable_url")
        val url = stable ?: m.so("url")
        com.zakchat.android.data.model.Attachment(
            id = attachmentId,
            path = url.orEmpty(),
            name = "",
            mime = "image/jpeg",
            width = if (m.has("width") && !m.isNull("width")) m.optInt("width") else 0,
            height = if (m.has("height") && !m.isNull("height")) m.optInt("height") else 0,
            remoteId = attachmentId,
            remoteUrl = url,
            stableUrl = stable,
        )
    }
    return Moment(
        id = obj.s("id"),
        authorId = author.id,
        authorName = author.displayName,
        authorAvatarPath = author.avatarUrl,
        text = obj.s("content"),
        images = images,
        location = null,
        createdAt = parseIsoTime(obj.so("created_at")),
        likedByMe = obj.b("liked_by_me"),
        likeCount = obj.i("like_count"),
        comments = comments,
        visibility = obj.s("visibility", "friends"),
        commentCount = obj.i("comment_count"),
        isMine = obj.b("is_mine"),
    )
}

fun parseMomentComment(obj: JSONObject, authorByCommentId: Map<String, String> = emptyMap()): MomentComment {
    val author = parseRemoteUserSummary(obj.optJSONObject("author"))
    val replyToId = obj.so("reply_to_comment_id")
    return MomentComment(
        id = obj.s("id"),
        authorName = author.displayName.ifBlank { author.zakId },
        text = obj.s("content"),
        createdAt = parseIsoTime(obj.so("created_at")),
        replyToName = replyToId?.let { authorByCommentId[it] },
        authorId = author.id,
        replyToId = replyToId,
    )
}

fun parseMomentList(obj: JSONObject, commentsByMoment: Map<String, List<MomentComment>> = emptyMap()): List<Moment> =
    obj.objs("items").map { parseMoment(it, commentsByMoment[it.s("id")].orEmpty()) }

fun parseMomentLike(obj: JSONObject): MomentLikeResult = MomentLikeResult(
    momentId = obj.s("moment_id"),
    likedByMe = obj.b("liked_by_me"),
    likeCount = obj.i("like_count"),
)

// ---------------------------------------------------------------- Media

fun parseUploadSlot(obj: JSONObject): UploadSlot = UploadSlot(
    attachmentId = obj.s("attachment_id"),
    uploadUrl = obj.s("upload_url"),
    method = obj.s("method", "PUT"),
    headers = obj.objs("headers").map { UploadHeader(it.s("name"), it.s("value")) },
    expiresAt = parseIsoTime(obj.so("expires_at")),
)

fun parseRemoteAttachment(obj: JSONObject): RemoteAttachment = parseAttachment(obj)

// ---------------------------------------------------------------- Virtual contacts

fun parseVirtualContact(obj: JSONObject, local: VirtualContact? = null): VirtualContact {
    val user = obj.optObj("user")
    val policy = obj.optObj("policy")
    val id = user?.s("id")?.takeIf { it.isNotBlank() } ?: local?.id.orEmpty()
    val remotePersona = obj.so("persona")
    return VirtualContact(
        id = id,
        name = user?.s("display_name")?.takeIf { it.isNotBlank() } ?: local?.name.orEmpty(),
        avatarPath = user?.so("avatar_url") ?: local?.avatarPath?.takeIf { it.startsWith("/") },
        note = local?.note.orEmpty(),
        bio = user?.s("bio") ?: local?.bio.orEmpty(),
        persona = remotePersona ?: local?.persona.orEmpty(),
        autoReply = if (policy != null ) policy.b("auto_reply", true) else (local?.autoReply ?: true),
        allowTools = if (policy != null) policy.b("allow_tools", false) else (local?.allowTools ?: false),
        autoAcceptFriends = if (policy != null) policy.b("auto_accept_friends", false) else (local?.autoAcceptFriends ?: false),
        replyStyle = local?.replyStyle ?: ReplyStyle.Balanced,
        impersonationEnabled = local?.impersonationEnabled ?: false,
        isCreator = obj.b("is_owner", local?.isCreator ?: false),
        passcodeSalt = local?.passcodeSalt.orEmpty(),
        passcodeHash = local?.passcodeHash.orEmpty(),
        createdAt = parseIsoTime(obj.so("created_at")).takeIf { it > 0 } ?: (local?.createdAt ?: 0L),
        updatedAt = parseIsoTime(obj.so("updated_at")).takeIf { it > 0 } ?: (local?.updatedAt ?: 0L),
        zakId = user?.zakIdValue().orEmpty(),
        ownerId = obj.so("owner_id"),
        distilledPersona = obj.so("distilled_persona") ?: local?.distilledPersona.orEmpty(),
        tagline = obj.s("tagline"),
        greeting = obj.s("greeting"),
        groupReplyMode = obj.s("group_reply_mode", "mention_only"),
        distilling = obj.b("distilling"),
        isDeleted = user != null && user.so("deleted_at") != null,
        distilledPersonaData = obj.optObj("distilled_persona_data")?.let { parsePersonaView(it) } ?: local?.distilledPersonaData,
    )
}

fun parsePersonaDims(obj: JSONObject?): PersonaDims {
    if (obj == null) return PersonaDims()
    fun f(key: String): Float = obj.optDouble(key, 0.0).toFloat().coerceIn(0f, 1f)
    return PersonaDims(
        closeness = f("closeness"),
        initiative = f("initiative"),
        stability = f("stability"),
        expressiveness = f("expressiveness"),
        humor = f("humor"),
        boundaries = f("boundaries"),
        routine = f("routine"),
    )
}

fun parsePersonaView(obj: JSONObject?): PersonaView? {
    if (obj == null) return null
    val labels = HashMap<String, String>()
    obj.optJSONObject("dim_labels")?.let { map ->
        val keys = map.keys()
        while (keys.hasNext()) {
            val key = keys.next()
            labels[key] = map.optString(key, key)
        }
    }
    return PersonaView(
        name = obj.s("name"),
        tone = obj.s("tone"),
        rhythm = obj.s("rhythm"),
        catchphrases = obj.strs("catchphrases"),
        summary = obj.s("summary"),
        topics = obj.strs("topics"),
        quirks = obj.strs("quirks"),
        dims = parsePersonaDims(obj.optObj("dims")),
        dimLabels = labels,
        sourceVersion = obj.s("source_version"),
    )
}

fun parsePolicies(obj: JSONObject): VirtualPolicies {
    val default = obj.optObj("default")
    val overrides = obj.objs("overrides").map { o ->
        val friend = parseRemoteUserSummary(o.optJSONObject("friend"))
        FriendPolicy(
            friendId = friend.id,
            friendName = friend.displayName.ifBlank { friend.zakId },
            friendAvatarUrl = friend.avatarUrl,
            autoReply = if (o.has("auto_reply") && !o.isNull("auto_reply")) o.optBoolean("auto_reply") else null,
            allowTools = if (o.has("allow_tools") && !o.isNull("allow_tools")) o.optBoolean("allow_tools") else null,
            effectiveAutoReply = o.b("effective_auto_reply", true),
            effectiveAllowTools = o.b("effective_allow_tools", false),
            updatedAt = parseIsoTime(o.so("updated_at")),
        )
    }
    return VirtualPolicies(
        contactId = obj.s("contact_id"),
        default = PolicyValues(
            autoReply = default?.b("auto_reply", true) ?: true,
            allowTools = default?.b("allow_tools", false) ?: false,
            autoAcceptFriends = default?.b("auto_accept_friends", false) ?: false,
        ),
        overrides = overrides,
    )
}

fun parseMemory(obj: JSONObject): VirtualMemory = VirtualMemory(
    id = obj.s("id"),
    virtualId = obj.s("contact_id"),
    content = obj.s("content"),
    source = MemorySource.fromLabel(obj.s("source", "manual")),
    createdAt = parseIsoTime(obj.so("created_at")),
    importance = obj.i("importance", 3),
)

fun parseDistillation(obj: JSONObject): Distillation = Distillation(
    id = obj.s("id"),
    contactId = obj.s("contact_id"),
    mode = obj.s("mode", "preview"),
    status = when (obj.s("status")) {
        "running" -> DistillationStatus.Running
        "succeeded" -> DistillationStatus.Succeeded
        "failed" -> DistillationStatus.Failed
        else -> DistillationStatus.Pending
    },
    messageCount = obj.i("message_count"),
    resultPersona = obj.so("result_persona"),
    errorCode = obj.so("error_code"),
    appliedAt = obj.so("applied_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
    createdAt = parseIsoTime(obj.so("created_at")),
    finishedAt = obj.so("finished_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
    triggerSource = obj.s("trigger_source", "manual"),
    persona = parsePersonaView(obj.optObj("persona")),
    provider = obj.so("provider"),
    model = obj.so("model"),
    attemptCount = obj.i("attempt_count"),
)

fun parseVcRun(obj: JSONObject): VcRun = VcRun(
    id = obj.s("id"),
    contactId = obj.s("contact_id"),
    conversationId = obj.s("conversation_id"),
    status = obj.s("status", "pending"),
    allowToolsSnapshot = obj.b("allow_tools_snapshot"),
    autoReplySnapshot = obj.b("auto_reply_snapshot", true),
    model = obj.so("model"),
    promptTokens = obj.i("prompt_tokens"),
    completionTokens = obj.i("completion_tokens"),
    outputMessageId = obj.so("output_message_id"),
    errorCode = obj.so("error_code"),
    errorMessage = obj.so("error_message"),
    createdAt = parseIsoTime(obj.so("created_at")),
    finishedAt = obj.so("finished_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
    triggerMessageIds = obj.strs("trigger_message_ids"),
)

fun parseVcRunEvent(obj: JSONObject): VcRunEvent = VcRunEvent(
    runId = obj.s("run_id"),
    seq = obj.i("seq"),
    kind = obj.s("kind", "status"),
    payloadJson = obj.optJSONObject("payload")?.toString() ?: "{}",
    createdAt = parseIsoTime(obj.so("created_at")),
)

// ---------------------------------------------------------------- Sandbox

fun parseSandboxStatus(obj: JSONObject): SandboxStatus = SandboxStatus(
    contactId = obj.s("contact_id"),
    sessionId = obj.so("session_id"),
    containerName = obj.s("container_name"),
    image = obj.so("image"),
    status = obj.s("status", "not_created"),
    stopReason = obj.so("stop_reason"),
    startedAt = obj.so("started_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
    lastActiveAt = obj.so("last_active_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
    stoppedAt = obj.so("stopped_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
    idleTimeoutSeconds = obj.l("idle_timeout_seconds", 900),
)

fun parseSandboxLog(obj: JSONObject): SandboxLog = SandboxLog(
    id = obj.l("id"),
    contactId = obj.s("contact_id"),
    sessionId = obj.so("session_id"),
    runId = obj.so("run_id"),
    stream = obj.s("stream", "stdout"),
    content = obj.s("content"),
    exitCode = if (obj.has("exit_code") && !obj.isNull("exit_code")) obj.optInt("exit_code") else null,
    createdAt = parseIsoTime(obj.so("created_at")),
)

fun parseSandboxExec(obj: JSONObject): SandboxExecResult = SandboxExecResult(
    execId = obj.s("exec_id"),
    sessionId = obj.s("session_id"),
    exitCode = obj.i("exit_code"),
    timedOut = obj.b("timed_out"),
    durationMs = obj.l("duration_ms"),
    stdout = obj.s("stdout"),
    stderr = obj.s("stderr"),
    truncated = obj.b("truncated"),
)

// ---------------------------------------------------------------- Sync

fun parseSyncEvents(obj: JSONObject): SyncEventsPage = SyncEventsPage(
    items = obj.objs("items").map { e ->
        SyncEventItem(
            id = e.l("id"),
            kind = e.s("kind"),
            entityType = e.s("entity_type"),
            entityId = e.so("entity_id"),
            conversationId = e.so("conversation_id"),
            payloadJson = e.optJSONObject("payload")?.toString() ?: "{}",
            createdAt = parseIsoTime(e.so("created_at")),
        )
    },
    nextCursor = obj.l("next_cursor"),
    hasMore = obj.b("has_more"),
)

fun parseBootstrap(obj: JSONObject): BootstrapSnapshot {
    val me = parseMe(obj.optJSONObject("me") ?: JSONObject())
    val myId = me.id
    val friends = obj.objs("friends").map { parseFriendItem(it) }
    val conversations = obj.objs("conversations").map { parseConversation(it, myId) }
    val virtuals = obj.objs("owned_virtual_contacts").map { parseVirtualContact(it) }
    return BootstrapSnapshot(
        cursor = obj.l("cursor"),
        me = me,
        devicesJson = obj.optJSONArray("devices")?.toString() ?: "[]",
        friends = friends,
        conversations = conversations,
        ownedVirtualContacts = virtuals,
        serverTime = parseIsoTime(obj.so("server_time")),
    )
}

fun parseUserList(obj: JSONObject): List<RemoteUser> = obj.objs("items").map { parseRemoteUser(it) }

// ---------------------------------------------------------------- BYOK AI / App release

fun parseAiConfig(obj: JSONObject): AiConfig = AiConfig(
    configured = obj.b("configured"),
    provider = obj.so("provider"),
    baseUrl = obj.so("base_url"),
    model = obj.so("model"),
    hasKey = obj.b("has_key"),
    apiKeyLast4 = obj.so("api_key_last4"),
    updatedAt = obj.so("updated_at")?.let { parseIsoTime(it).takeIf { t -> t > 0 } },
)

fun parseAiConfigTest(obj: JSONObject): AiConfigTestResult = AiConfigTestResult(
    ok = obj.b("ok"),
    provider = obj.so("provider"),
    model = obj.so("model"),
    latencyMs = if (obj.has("latency_ms") && !obj.isNull("latency_ms")) obj.optLong("latency_ms") else null,
    code = obj.so("code"),
    message = obj.so("message"),
)

fun parseAiSuggestions(obj: JSONObject): AiSuggestionsResult = AiSuggestionsResult(
    status = obj.s("status", "ai_not_configured"),
    degraded = obj.b("degraded", true),
    items = obj.objs("items").map {
        AiSuggestionItem(
            title = it.s("title"),
            detail = it.s("detail"),
            action = it.so("action"),
        )
    },
    cards = obj.objs("cards").map { card ->
        val actionObj = card.optJSONObject("action")
        val action = when {
            actionObj != null -> AiSuggestionAction(
                label = actionObj.s("label"),
                route = actionObj.so("route")?.takeIf { it.isNotBlank() },
            )
            card.so("action") != null -> AiSuggestionAction(
                label = "",
                route = card.so("action")?.takeIf { it.isNotBlank() },
            )
            else -> null
        }?.takeIf { it.label.isNotBlank() || !it.route.isNullOrBlank() }
        AiSuggestionCard(
            id = card.s("id"),
            title = card.s("title"),
            body = card.s("body").ifBlank { card.s("detail") },
            icon = card.so("icon")?.trim()?.takeIf { it.isNotEmpty() },
            accent = card.so("accent")?.trim()?.takeIf { it.isNotEmpty() },
            action = action,
            createdAt = parseIsoTime(card.so("created_at")),
        )
    },
    generatedAt = parseIsoTime(obj.so("generated_at")),
    cached = obj.b("cached"),
    replacedCardId = obj.so("replaced_card_id")?.takeIf { it.isNotBlank() },
    errorCode = obj.so("error_code"),
    message = obj.so("message"),
)

fun parseAppRelease(obj: JSONObject): AppReleaseInfo = AppReleaseInfo(
    versionName = obj.s("version_name").ifBlank { obj.s("versionName") },
    versionCode = obj.i("version_code").let { if (it > 0) it else obj.i("versionCode") },
    apkUrl = obj.s("apk_url").ifBlank { obj.s("apkUrl") },
    sha256 = obj.s("sha256"),
    size = obj.l("size"),
    notes = obj.s("notes"),
    publishedAt = parseIsoTime(obj.so("published_at")),
)
