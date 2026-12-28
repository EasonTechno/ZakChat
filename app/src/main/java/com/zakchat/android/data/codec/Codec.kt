package com.zakchat.android.data.codec

import com.zakchat.android.data.model.AppSettings
import com.zakchat.android.data.model.Appearance
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.FriendRequest
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.GroupMemberInfo
import com.zakchat.android.data.model.ImCredentials
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.MessageStatus
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.MomentComment
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualLogEntry
import com.zakchat.android.data.model.VirtualLogKind
import com.zakchat.android.data.model.VirtualFriendRequest
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.model.VirtualRequestDirection
import org.json.JSONArray
import org.json.JSONObject

fun JSONObject.str(key: String, def: String = ""): String =
    if (has(key) && !isNull(key)) optString(key, def) else def

fun JSONObject.strOrNull(key: String): String? =
    if (!has(key) || isNull(key)) null else optString(key, "")

fun JSONObject.bool(key: String, def: Boolean = false): Boolean =
    if (has(key) && !isNull(key)) optBoolean(key, def) else def

fun JSONObject.int(key: String, def: Int = 0): Int =
    if (has(key) && !isNull(key)) optInt(key, def) else def

fun JSONObject.lng(key: String, def: Long = 0L): Long =
    if (has(key) && !isNull(key)) optLong(key, def) else def

fun JSONObject.dbl(key: String, def: Double = 0.0): Double =
    if (has(key) && !isNull(key)) optDouble(key, def) else def

fun JSONObject.objOrNull(key: String): JSONObject? =
    if (!has(key) || isNull(key)) null else optJSONObject(key)

fun JSONObject.objList(key: String): List<JSONObject> {
    val arr = optJSONArray(key) ?: return emptyList()
    return (0 until arr.length()).mapNotNull { arr.optJSONObject(it) }
}

fun JSONObject.strList(key: String): List<String> {
    val arr = optJSONArray(key) ?: return emptyList()
    return (0 until arr.length()).map { arr.optString(it, "") }
}

inline fun <reified T : Enum<T>> JSONObject.enumOr(key: String, def: T): T {
    val raw = if (has(key) && !isNull(key)) optString(key, "") else ""
    return enumValues<T>().firstOrNull { it.name == raw } ?: def
}

fun JSONArray.putStrings(values: List<String>): JSONArray {
    values.forEach { put(it) }
    return this
}

// ---------------------------------------------------------------- Attachment

fun Attachment.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("path", path)
    put("name", name)
    put("mime", mime)
    put("width", width)
    put("height", height)
    put("durationMs", durationMs)
    put("sizeBytes", sizeBytes)
    put("remoteId", remoteId ?: JSONObject.NULL)
    put("remoteUrl", remoteUrl ?: JSONObject.NULL)
    put("stableUrl", stableUrl ?: JSONObject.NULL)
}

fun JSONObject.toAttachment(): Attachment = Attachment(
    id = str("id"),
    path = str("path"),
    name = str("name"),
    mime = str("mime", "image/jpeg"),
    width = int("width"),
    height = int("height"),
    durationMs = lng("durationMs"),
    sizeBytes = lng("sizeBytes"),
    remoteId = strOrNull("remoteId"),
    remoteUrl = strOrNull("remoteUrl"),
    stableUrl = strOrNull("stableUrl"),
)

// ---------------------------------------------------------------- Profile

fun UserProfile.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("zakId", zakId)
    put("nickname", nickname)
    put("bio", bio)
    put("avatarPath", avatarPath ?: JSONObject.NULL)
    put("isElite", isElite)
    put("unreadTotal", unreadTotal)
    put("email", email)
    put("profileCompleted", profileCompleted)
}

fun JSONObject.toUserProfile(): UserProfile {
    val nickname = str("nickname")
    val avatar = strOrNull("avatarPath")
    // 旧版本 profile JSON 没有 profileCompleted：昵称与头像都齐全才视为已完成
    val completed = if (has("profileCompleted") && !isNull("profileCompleted")) {
        optBoolean("profileCompleted", false)
    } else {
        nickname.isNotBlank() && !avatar.isNullOrBlank()
    }
    return UserProfile(
        id = str("id"),
        zakId = str("zakId").ifBlank { str("rainId") },
        nickname = nickname,
        bio = str("bio"),
        avatarPath = avatar,
        isElite = bool("isElite"),
        unreadTotal = int("unreadTotal"),
        email = str("email"),
        profileCompleted = completed,
    )
}

fun ImCredentials.toJson(): JSONObject = JSONObject().apply {
    put("imUserId", imUserId)
    put("token", token)
    put("host", host)
    put("tcpPort", tcpPort)
    put("useTls", useTls)
    put("expiresAt", expiresAt)
}

fun JSONObject.toImCredentials(): ImCredentials = ImCredentials(
    imUserId = str("imUserId"),
    token = str("token"),
    host = str("host"),
    tcpPort = int("tcpPort", 8901),
    useTls = bool("useTls"),
    expiresAt = lng("expiresAt"),
)

// ---------------------------------------------------------------- Settings

fun AppSettings.toJson(): JSONObject = JSONObject().apply {
    put("appearance", appearance.name)
    put("notifyMessages", notifyMessages)
    put("notifySound", notifySound)
    put("notifyVibrate", notifyVibrate)
    put("groupDnd", groupDnd)
    put("apiBaseUrl", apiBaseUrl)
    put("seedColorArgb", seedColorArgb)
    put("liquidGlass", liquidGlass)
    put("momentsCoverPath", momentsCoverPath ?: JSONObject.NULL)
    put("guideSeen", guideSeen)
    put("iosTheme", iosTheme)
}

fun JSONObject.toAppSettings(): AppSettings = AppSettings(
    appearance = enumOr("appearance", Appearance.System),
    notifyMessages = bool("notifyMessages", true),
    notifySound = bool("notifySound", true),
    notifyVibrate = bool("notifyVibrate", true),
    groupDnd = bool("groupDnd", false),
    apiBaseUrl = str("apiBaseUrl"),
    seedColorArgb = lng("seedColorArgb", 0xFF2B6A5AL),
    liquidGlass = bool("liquidGlass", true),
    momentsCoverPath = strOrNull("momentsCoverPath"),
    guideSeen = bool("guideSeen", false),
    iosTheme = bool("iosTheme", true),
)

// ---------------------------------------------------------------- Conversation

fun Conversation.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("kind", kind.name)
    put("peerId", peerId ?: JSONObject.NULL)
    put("groupId", groupId ?: JSONObject.NULL)
    put("title", title)
    put("avatarPath", avatarPath ?: JSONObject.NULL)
    put("impersonatorId", impersonatorId ?: JSONObject.NULL)
    put("povServerId", povServerId ?: JSONObject.NULL)
    put("pinned", pinned)
    put("muted", muted)
    put("unreadCount", unreadCount)
    put("draft", draft)
    put("lastMessagePreview", lastMessagePreview ?: JSONObject.NULL)
    put("lastMessageAt", lastMessageAt)
    put("createdAt", createdAt)
    put("updatedAt", updatedAt)
    put("lastSeq", lastSeq)
    put("clearedBeforeSeq", clearedBeforeSeq)
    put("canSend", canSend)
    put("peerIsVirtual", peerIsVirtual)
}

fun JSONObject.toConversation(): Conversation = Conversation(
    id = str("id"),
    kind = enumOr("kind", ConversationKind.Direct),
    peerId = strOrNull("peerId"),
    groupId = strOrNull("groupId"),
    title = str("title"),
    avatarPath = strOrNull("avatarPath"),
    impersonatorId = strOrNull("impersonatorId"),
    povServerId = strOrNull("povServerId"),
    pinned = bool("pinned"),
    muted = bool("muted"),
    unreadCount = int("unreadCount"),
    draft = str("draft"),
    lastMessagePreview = strOrNull("lastMessagePreview"),
    lastMessageAt = lng("lastMessageAt"),
    createdAt = lng("createdAt"),
    updatedAt = lng("updatedAt"),
    lastSeq = lng("lastSeq"),
    clearedBeforeSeq = lng("clearedBeforeSeq"),
    canSend = bool("canSend", true),
    peerIsVirtual = bool("peerIsVirtual"),
)

// ---------------------------------------------------------------- Message

fun Message.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("conversationId", conversationId)
    put("senderId", senderId)
    put("senderName", senderName)
    put("outgoing", outgoing)
    put("kind", kind.name)
    put("text", text)
    put("attachments", JSONArray().apply { attachments.forEach { put(it.toJson()) } })
    put("replyToId", replyToId ?: JSONObject.NULL)
    put("replySender", replySender ?: JSONObject.NULL)
    put("replyPreview", replyPreview ?: JSONObject.NULL)
    put("createdAt", createdAt)
    put("status", status.name)
    put("autoReply", autoReply)
    put("impersonation", impersonation)
    put("mentions", JSONArray().putStrings(mentions))
    put("seq", seq)
    put("clientMsgId", clientMsgId ?: JSONObject.NULL)
    put("errorMessage", errorMessage ?: JSONObject.NULL)
    put("retryable", retryable)
    put("source", source)
    put("deleted", deleted)
    put("deleteKind", deleteKind ?: JSONObject.NULL)
    put("deletedBy", deletedBy ?: JSONObject.NULL)
}

fun JSONObject.toMessage(): Message = Message(
    id = str("id"),
    conversationId = str("conversationId"),
    senderId = str("senderId"),
    senderName = str("senderName"),
    outgoing = bool("outgoing"),
    kind = enumOr("kind", MessageKind.Text),
    text = str("text"),
    attachments = objList("attachments").map { it.toAttachment() },
    replyToId = strOrNull("replyToId"),
    replySender = strOrNull("replySender"),
    replyPreview = strOrNull("replyPreview"),
    createdAt = lng("createdAt"),
    status = enumOr("status", MessageStatus.Sent),
    autoReply = bool("autoReply"),
    impersonation = bool("impersonation"),
    mentions = strList("mentions"),
    seq = lng("seq"),
    clientMsgId = strOrNull("clientMsgId"),
    errorMessage = strOrNull("errorMessage"),
    retryable = bool("retryable", true),
    source = str("source", "user"),
    deleted = bool("deleted"),
    deleteKind = strOrNull("deleteKind"),
    deletedBy = strOrNull("deletedBy"),
)

// ---------------------------------------------------------------- Contact / requests

fun Contact.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("name", name)
    put("note", note)
    put("bio", bio)
    put("avatarPath", avatarPath ?: JSONObject.NULL)
    put("createdAt", createdAt)
    put("updatedAt", updatedAt)
    put("zakId", zakId)
    put("isVirtual", isVirtual)
}

fun JSONObject.toContact(): Contact = Contact(
    id = str("id"),
    name = str("name"),
    note = str("note"),
    bio = str("bio"),
    avatarPath = strOrNull("avatarPath"),
    createdAt = lng("createdAt"),
    updatedAt = lng("updatedAt"),
    zakId = str("zakId").ifBlank { str("rainId") },
    isVirtual = bool("isVirtual"),
)

fun FriendRequest.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("name", name)
    put("note", note)
    put("status", status.name)
    put("autoApproved", autoApproved)
    put("contactId", contactId ?: JSONObject.NULL)
    put("createdAt", createdAt)
    put("outgoing", outgoing)
    put("userId", userId ?: JSONObject.NULL)
    put("avatarUrl", avatarUrl ?: JSONObject.NULL)
}

fun JSONObject.toFriendRequest(): FriendRequest = FriendRequest(
    id = str("id"),
    name = str("name"),
    note = str("note"),
    status = enumOr("status", FriendRequestStatus.Accepted),
    autoApproved = bool("autoApproved"),
    contactId = strOrNull("contactId"),
    createdAt = lng("createdAt"),
    outgoing = bool("outgoing"),
    userId = strOrNull("userId"),
    avatarUrl = strOrNull("avatarUrl"),
)

// ---------------------------------------------------------------- Group

fun GroupMemberInfo.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("name", name)
    put("avatarUrl", avatarUrl ?: JSONObject.NULL)
    put("isVirtual", isVirtual)
    put("role", role)
}

fun JSONObject.toGroupMemberInfo(): GroupMemberInfo = GroupMemberInfo(
    id = str("id"),
    name = str("name"),
    avatarUrl = strOrNull("avatarUrl"),
    isVirtual = bool("isVirtual"),
    role = str("role", "member"),
)

fun Group.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("name", name)
    put("announcement", announcement)
    put("memberIds", JSONArray().putStrings(memberIds))
    put("ownerId", ownerId)
    put("adminIds", JSONArray().putStrings(adminIds))
    put("dissolved", dissolved)
    put("createdAt", createdAt)
    put("updatedAt", updatedAt)
    put("conversationId", conversationId)
    put("memberProfiles", JSONArray().apply { memberProfiles.forEach { put(it.toJson()) } })
    put("myRole", myRole)
}

fun JSONObject.toGroup(): Group = Group(
    id = str("id"),
    name = str("name"),
    announcement = str("announcement"),
    memberIds = strList("memberIds"),
    ownerId = str("ownerId", "me"),
    adminIds = strList("adminIds"),
    dissolved = bool("dissolved"),
    createdAt = lng("createdAt"),
    updatedAt = lng("updatedAt"),
    conversationId = str("conversationId"),
    memberProfiles = objList("memberProfiles").map { it.toGroupMemberInfo() },
    myRole = str("myRole", "owner"),
)

// ---------------------------------------------------------------- Moments

fun MomentComment.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("authorName", authorName)
    put("text", text)
    put("createdAt", createdAt)
    put("replyToName", replyToName ?: JSONObject.NULL)
    put("authorId", authorId)
    put("replyToId", replyToId ?: JSONObject.NULL)
    put("authorAvatarPath", authorAvatarPath ?: JSONObject.NULL)
}

fun JSONObject.toMomentComment(): MomentComment = MomentComment(
    id = str("id"),
    authorName = str("authorName"),
    text = str("text"),
    createdAt = lng("createdAt"),
    replyToName = strOrNull("replyToName"),
    authorId = str("authorId"),
    replyToId = strOrNull("replyToId"),
    authorAvatarPath = strOrNull("authorAvatarPath"),
)

fun Moment.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("authorId", authorId)
    put("authorName", authorName)
    put("authorAvatarPath", authorAvatarPath ?: JSONObject.NULL)
    put("text", text)
    put("images", JSONArray().apply { images.forEach { put(it.toJson()) } })
    put("location", location ?: JSONObject.NULL)
    put("createdAt", createdAt)
    put("likedByMe", likedByMe)
    put("likeCount", likeCount)
    put("comments", JSONArray().apply { comments.forEach { put(it.toJson()) } })
    put("visibility", visibility)
    put("commentCount", commentCount)
    put("isMine", isMine)
}

fun JSONObject.toMoment(): Moment = Moment(
    id = str("id"),
    authorId = str("authorId", "me"),
    authorName = str("authorName"),
    authorAvatarPath = strOrNull("authorAvatarPath"),
    text = str("text"),
    images = objList("images").map { it.toAttachment() },
    location = strOrNull("location"),
    createdAt = lng("createdAt"),
    likedByMe = bool("likedByMe"),
    likeCount = int("likeCount"),
    comments = objList("comments").map { it.toMomentComment() },
    visibility = str("visibility", "friends"),
    commentCount = int("commentCount"),
    isMine = bool("isMine"),
)

// ---------------------------------------------------------------- Virtual contacts

fun VirtualContact.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("name", name)
    put("avatarPath", avatarPath ?: JSONObject.NULL)
    put("note", note)
    put("bio", bio)
    put("persona", persona)
    put("autoReply", autoReply)
    put("allowTools", allowTools)
    put("autoAcceptFriends", autoAcceptFriends)
    put("replyStyle", replyStyle.name)
    put("impersonationEnabled", impersonationEnabled)
    put("isCreator", isCreator)
    put("passcodeSalt", passcodeSalt)
    put("passcodeHash", passcodeHash)
    put("createdAt", createdAt)
    put("updatedAt", updatedAt)
    put("zakId", zakId)
    put("ownerId", ownerId ?: JSONObject.NULL)
    put("distilledPersona", distilledPersona)
    put("tagline", tagline)
    put("greeting", greeting)
    put("groupReplyMode", groupReplyMode)
    put("distilling", distilling)
    put("isDeleted", isDeleted)
}

fun JSONObject.toVirtualContact(): VirtualContact = VirtualContact(
    id = str("id"),
    name = str("name"),
    avatarPath = strOrNull("avatarPath"),
    note = str("note"),
    bio = str("bio"),
    persona = str("persona"),
    autoReply = bool("autoReply", true),
    allowTools = bool("allowTools"),
    autoAcceptFriends = bool("autoAcceptFriends"),
    replyStyle = enumOr("replyStyle", ReplyStyle.Balanced),
    impersonationEnabled = bool("impersonationEnabled"),
    isCreator = bool("isCreator", true),
    passcodeSalt = str("passcodeSalt"),
    passcodeHash = str("passcodeHash"),
    createdAt = lng("createdAt"),
    updatedAt = lng("updatedAt"),
    zakId = str("zakId").ifBlank { str("rainId") },
    ownerId = strOrNull("ownerId"),
    distilledPersona = str("distilledPersona"),
    tagline = str("tagline"),
    greeting = str("greeting"),
    groupReplyMode = str("groupReplyMode", "mention_only"),
    distilling = bool("distilling"),
    isDeleted = bool("isDeleted"),
)

fun VirtualMemory.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("virtualId", virtualId)
    put("content", content)
    put("source", source.name)
    put("createdAt", createdAt)
    put("importance", importance)
}

fun JSONObject.toVirtualMemory(): VirtualMemory = VirtualMemory(
    id = str("id"),
    virtualId = str("virtualId"),
    content = str("content"),
    source = enumOr("source", MemorySource.Manual),
    createdAt = lng("createdAt"),
    importance = int("importance", 3),
)

fun VirtualLogEntry.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("virtualId", virtualId)
    put("kind", kind.name)
    put("message", message)
    put("createdAt", createdAt)
}

fun JSONObject.toVirtualLogEntry(): VirtualLogEntry = VirtualLogEntry(
    id = str("id"),
    virtualId = str("virtualId"),
    kind = enumOr("kind", VirtualLogKind.Info),
    message = str("message"),
    createdAt = lng("createdAt"),
)

// ---------------------------------------------------------------- Virtual social (impersonation POV)

fun VirtualFriendRequest.toJson(): JSONObject = JSONObject().apply {
    put("id", id)
    put("virtualId", virtualId)
    put("name", name)
    put("note", note)
    put("direction", direction.name)
    put("status", status.name)
    put("createdAt", createdAt)
    put("avatarUrl", avatarUrl ?: JSONObject.NULL)
}

fun JSONObject.toVirtualFriendRequest(): VirtualFriendRequest = VirtualFriendRequest(
    id = str("id"),
    virtualId = str("virtualId"),
    name = str("name"),
    note = str("note"),
    direction = enumOr("direction", VirtualRequestDirection.Incoming),
    status = enumOr("status", FriendRequestStatus.Pending),
    createdAt = lng("createdAt"),
    avatarUrl = strOrNull("avatarUrl"),
)
