package com.zakchat.android.data.repository

import android.content.Context
import android.content.SharedPreferences
import com.zakchat.android.BuildConfig
import com.zakchat.android.data.codec.toAppSettings
import com.zakchat.android.data.codec.toContact
import com.zakchat.android.data.codec.toConversation
import com.zakchat.android.data.codec.toFriendRequest
import com.zakchat.android.data.codec.toGroup
import com.zakchat.android.data.codec.toJson
import com.zakchat.android.data.codec.toMessage
import com.zakchat.android.data.codec.toMoment
import com.zakchat.android.data.codec.toMomentComment
import com.zakchat.android.data.codec.toUserProfile
import com.zakchat.android.data.codec.toVirtualContact
import com.zakchat.android.data.codec.toVirtualFriendRequest
import com.zakchat.android.data.codec.toVirtualLogEntry
import com.zakchat.android.data.codec.toVirtualMemory
import com.zakchat.android.data.local.LocalStore
import com.zakchat.android.data.local.ZakDatabase
import com.zakchat.android.data.model.AppSettings
import com.zakchat.android.data.model.Appearance
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.FriendRequest
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.MessageStatus
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.MomentComment
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.SYSTEM_ID
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.data.model.VirtualFriendRequest
import com.zakchat.android.data.model.VirtualLogEntry
import com.zakchat.android.data.model.VirtualLogKind
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.model.VirtualRequestDirection
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.data.remote.AuthSessionResult
import com.zakchat.android.data.remote.EmailCodeResult
import com.zakchat.android.data.remote.ZakChatApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale
import java.util.UUID

private fun newId(): String = UUID.randomUUID().toString()
private fun now(): Long = System.currentTimeMillis()

private fun messagePreview(message: Message): String = when (message.kind) {
    MessageKind.Text -> message.text.replace('\n', ' ').take(60)
    MessageKind.Image -> if (message.attachments.size > 1) "[图片 ×${message.attachments.size}]" else "[图片]"
    MessageKind.File -> "[文件] ${message.attachments.firstOrNull()?.name.orEmpty()}".trim()
    MessageKind.Voice -> "[语音]"
    MessageKind.System -> message.text.take(60)
}

private val conversationOrder: Comparator<Conversation> =
    compareByDescending<Conversation> { it.pinned }
        .thenByDescending { it.lastMessageAt }
        .thenByDescending { it.createdAt }

// ------------------------------------------------------------------ Auth

class LocalAuthRepository(private val store: LocalStore, private val api: ZakChatApi) : AuthRepository {
    private val mutex = Mutex()
    private var legacyAccount = false
    private val initial = loadInitial()
    private val _profile = MutableStateFlow(initial.first)
    private val _state = MutableStateFlow(initial.second)
    override val profile: StateFlow<UserProfile> = _profile.asStateFlow()
    override val state: StateFlow<AuthState> = _state.asStateFlow()

    private fun parseProfile(raw: String?): UserProfile? =
        raw?.let { runCatching { JSONObject(it).toUserProfile() }.getOrNull() }

    private fun loadInitial(): Pair<UserProfile, AuthState> {
        val sessionRaw = store.kvGet(KEY_SESSION)
        if (!sessionRaw.isNullOrBlank()) {
            val profile = parseProfile(store.kvGet(KEY_PROFILE))
            if (profile != null && profile.id.isNotBlank()) {
                val completed = profile.profileCompleted || (profile.nickname.isNotBlank() && !profile.avatarPath.isNullOrBlank())
                val normalized = profile.copy(profileCompleted = completed)
                return normalized to (if (completed) AuthState.Ready(normalized) else AuthState.NeedsProfile(normalized))
            }
            store.kvDelete(KEY_SESSION)
        }
        // 旧版本（r3 及以前）已存在的本地账号：没有 auth_session，但 kv 里已有 profile。
        // 昵称 / 头像不全时同样强制进入补全流程；全新安装（无 profile）则保持未登录显示邮箱认证页。
        val legacy = parseProfile(store.kvGet(KEY_PROFILE))
        if (legacy != null && legacy.id.isNotBlank()) {
            legacyAccount = true
            val completed = legacy.profileCompleted || (legacy.nickname.isNotBlank() && !legacy.avatarPath.isNullOrBlank())
            val normalized = legacy.copy(profileCompleted = completed)
            return normalized to (if (completed) AuthState.Ready(normalized) else AuthState.NeedsProfile(normalized))
        }
        return UserProfile() to AuthState.LoggedOut
    }

    private fun deviceId(): String {
        val existing = store.kvGet(KEY_DEVICE_ID)?.takeIf { it.length in 8..64 }
        if (existing != null) return existing
        val created = "android-" + UUID.randomUUID().toString().replace("-", "").take(24)
        store.kvPut(KEY_DEVICE_ID, created)
        return created
    }

    private fun buildDevice(): JSONObject {
        val version = runCatching { BuildConfig.VERSION_NAME }.getOrDefault("0.1.0")
        val model = runCatching { android.os.Build.MODEL }.getOrDefault("Android").take(64)
        return JSONObject().apply {
            put("device_id", deviceId())
            put("platform", "android")
            put("name", model)
            put("app_version", version.take(32))
            put("push_provider", "none")
            put("push_token", JSONObject.NULL)
        }
    }

    override fun validateEmail(email: String): String? {
        val normalized = email.trim().lowercase(Locale.ROOT)
        if (normalized.isEmpty()) return "请输入邮箱"
        if (normalized.length > 254 || normalized.any { it.isWhitespace() }) return "邮箱格式不正确"
        val at = normalized.indexOf('@')
        if (at <= 0 || at != normalized.lastIndexOf('@') || at == normalized.length - 1) return "邮箱格式不正确"
        val local = normalized.substring(0, at)
        val domain = normalized.substring(at + 1)
        if (local.length > 64 || local.startsWith(".") || local.endsWith(".") || local.contains("..")) return "邮箱格式不正确"
        val localAllowed = "abcdefghijklmnopqrstuvwxyz0123456789.!#$%&'*+/=?^_`{|}~-"
        if (!local.all { it in localAllowed }) return "邮箱格式不正确"
        if (domain.length !in 3..253 || !domain.contains('.')) return "邮箱格式不正确"
        if (!domain.split('.').all { label ->
                label.isNotEmpty() && !label.startsWith("-") && !label.endsWith("-") &&
                    label.all { it in 'a'..'z' || it in '0'..'9' || it == '-' }
            }
        ) return "邮箱格式不正确"
        return null
    }

    private fun persistProfile(profile: UserProfile) {
        store.kvPut(KEY_PROFILE, profile.toJson().toString())
        _profile.value = profile
        _state.value = if (profile.profileCompleted) AuthState.Ready(profile) else AuthState.NeedsProfile(profile)
    }

    private fun persistSession(result: AuthSessionResult, profile: UserProfile) {
        val session = JSONObject().apply {
            put("email", result.email)
            put("userId", result.user.id)
            put("accessToken", result.accessToken)
            put("refreshToken", result.refreshToken)
            put("deviceId", deviceId())
        }
        store.kvPut(KEY_SESSION, session.toString())
        store.kvPut(KEY_ACCESS_TOKEN, result.accessToken)
        store.kvPut(KEY_REFRESH_TOKEN, result.refreshToken)
        legacyAccount = false
        persistProfile(profile)
    }

    private fun cachedProfile(userId: String): UserProfile? = parseProfile(store.kvGet("$KEY_PROFILE_CACHE$userId"))

    private fun mergedRemoteProfile(remote: UserProfile, email: String): UserProfile {
        val cached = cachedProfile(remote.id)
        val nickname = remote.nickname.ifBlank { cached?.nickname.orEmpty() }
        val avatar = remote.avatarPath ?: cached?.avatarPath
        val bio = remote.bio.ifBlank { cached?.bio.orEmpty() }
        val localCompleted = nickname.isNotBlank() && !avatar.isNullOrBlank()
        return remote.copy(
            nickname = nickname,
            avatarPath = avatar,
            bio = bio,
            email = remote.email.ifBlank { email },
            profileCompleted = remote.profileCompleted || localCompleted,
        )
    }

    override suspend fun sendEmailCode(email: String, purpose: String): Result<EmailCodeResult> = withContext(Dispatchers.IO) {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { return@withContext Result.failure(IllegalArgumentException(it)) }
        api.sendEmailCode(cleanEmail, purpose)
    }

    override suspend fun requestPasswordResetCode(email: String): Result<EmailCodeResult> = withContext(Dispatchers.IO) {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { return@withContext Result.failure(IllegalArgumentException(it)) }
        val sent = api.sendEmailCode(cleanEmail, "reset_password")
        val error = sent.exceptionOrNull()
        if (sent.isSuccess) {
            sent
        } else if (error is ApiException && (error.status == 404 || error.status == 405 || error.code == "not_found")) {
            // 旧服务端没有 /auth/email-code：回落到 /auth/password/forgot
            api.forgotPassword(cleanEmail).map { EmailCodeResult(sent = true, expiresIn = 600, resendAfter = 60) }
        } else {
            sent
        }
    }

    override suspend fun resetPassword(email: String, code: String, newPassword: String): Result<Unit> = withContext(Dispatchers.IO) {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { return@withContext Result.failure(IllegalArgumentException(it)) }
        val cleanCode = code.trim()
        if (cleanCode.length != 6 || !cleanCode.all { it.isDigit() }) {
            return@withContext Result.failure(IllegalArgumentException("请输入 6 位邮箱验证码"))
        }
        if (newPassword.length !in 8..72) {
            return@withContext Result.failure(IllegalArgumentException("密码长度需为 8–72 位"))
        }
        api.resetPassword(cleanEmail, cleanCode, newPassword)
    }

    override suspend fun register(email: String, password: String, code: String): Result<Unit> = withContext(Dispatchers.IO) {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { return@withContext Result.failure(IllegalArgumentException(it)) }
        if (password.length !in 8..72) return@withContext Result.failure(IllegalArgumentException("密码长度需为 8–72 位"))
        val cleanCode = code.trim()
        mutex.withLock {
            api.registerEmail(cleanEmail, password, buildDevice(), code = cleanCode.takeIf { it.isNotEmpty() }).mapCatching { session ->
                if (session.accessToken.isBlank()) throw ApiException("服务端未返回登录令牌")
                val initialProfile = session.user.copy(email = session.email.ifBlank { cleanEmail }, profileCompleted = false)
                persistSession(session, initialProfile)
            }
        }
    }

    override suspend fun login(email: String, password: String): Result<Unit> = withContext(Dispatchers.IO) {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { return@withContext Result.failure(IllegalArgumentException(it)) }
        if (password.isEmpty()) return@withContext Result.failure(IllegalArgumentException("请输入密码"))
        mutex.withLock {
            api.loginEmail(cleanEmail, password, buildDevice()).mapCatching { session ->
                if (session.accessToken.isBlank()) throw ApiException("服务端未返回登录令牌")
                persistSession(session, mergedRemoteProfile(session.user, cleanEmail))
            }
        }
    }

    override suspend fun logout() = withContext(Dispatchers.IO) {
        val refresh = store.kvGet(KEY_REFRESH_TOKEN)
        runCatching { api.logoutRemote(refresh) }
        mutex.withLock {
            store.kvDelete(KEY_SESSION)
            store.kvDelete(KEY_ACCESS_TOKEN)
            store.kvDelete(KEY_REFRESH_TOKEN)
            store.kvDelete(KEY_PROFILE)
            legacyAccount = false
            _profile.value = UserProfile()
            _state.value = AuthState.LoggedOut
        }
    }

    override suspend fun updateProfile(transform: (UserProfile) -> UserProfile): UserProfile = withContext(Dispatchers.IO) {
        val updated = mutex.withLock {
            val transformed = transform(_profile.value)
            val completed = transformed.nickname.isNotBlank() && !transformed.avatarPath.isNullOrBlank()
            val next = transformed.copy(profileCompleted = completed)
            persistProfile(next)
            store.kvPut("$KEY_PROFILE_CACHE${next.id}", next.toJson().toString())
            next
        }
        syncRemote(updated)
        updated
    }

    override suspend fun completeProfile(nickname: String, avatarPath: String, bio: String): Result<UserProfile> =
        withContext(Dispatchers.IO) {
            val cleanNickname = nickname.trim()
            if (cleanNickname.isEmpty()) return@withContext Result.failure(IllegalArgumentException("请设置昵称"))
            if (avatarPath.isBlank()) return@withContext Result.failure(IllegalArgumentException("请设置头像"))
            val updated = mutex.withLock {
                val next = _profile.value.copy(
                    nickname = cleanNickname,
                    bio = bio.trim(),
                    avatarPath = avatarPath,
                    profileCompleted = true,
                )
                store.kvPut("$KEY_PROFILE_CACHE${next.id}", next.toJson().toString())
                persistProfile(next)
                next
            }
            val remote = syncRemote(updated)
            Result.success(remote?.let { mergeRemote(it, updated) } ?: updated)
        }

    private fun mergeRemote(remote: UserProfile, local: UserProfile): UserProfile = local.copy(
        nickname = local.nickname.ifBlank { remote.nickname },
        bio = local.bio.ifBlank { remote.bio },
        email = local.email.ifBlank { remote.email },
        avatarPath = local.avatarPath ?: remote.avatarPath,
        profileCompleted = local.profileCompleted || remote.profileCompleted,
    )

    private suspend fun syncRemote(profile: UserProfile): UserProfile? {
        if (store.kvGet(KEY_ACCESS_TOKEN).isNullOrBlank()) return null
        return api.updateMeProfile(
            displayName = profile.nickname,
            bio = profile.bio,
            avatarLocalPath = profile.avatarPath,
        ).getOrNull()
    }

    override suspend fun refreshProfile(): Result<Unit> = withContext(Dispatchers.IO) {
        api.fetchProfile().mapCatching { remote ->
            mutex.withLock {
                val current = _profile.value
                if (current.id.isNotBlank() && remote.id.isNotBlank() && current.id != remote.id) {
                    throw ApiException("会话账号与本地资料不一致")
                }
                persistProfile(mergeRemote(remote, current))
            }
        }
    }

    companion object {
        const val KEY_PROFILE = "profile"
        const val KEY_SESSION = "auth_session"
        const val KEY_DEVICE_ID = "auth_device_id"
        const val KEY_ACCESS_TOKEN = "auth_access_token"
        const val KEY_REFRESH_TOKEN = "auth_refresh_token"
        const val KEY_PROFILE_CACHE = "profile_cache_"
    }
}

// ------------------------------------------------------------------ Chat

class LocalChatRepository(private val store: LocalStore, private val api: ZakChatApi) : ChatRepository {
    private val mutex = Mutex()
    private val _conversations = MutableStateFlow(loadConversations())
    private val _messages = MutableStateFlow(loadMessages())
    override val conversations: StateFlow<List<Conversation>> = _conversations.asStateFlow()
    override val messages: StateFlow<List<Message>> = _messages.asStateFlow()

    private fun loadConversations(): List<Conversation> =
        store.loadAll(ZakDatabase.CONVERSATIONS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toConversation() }.getOrNull() }
            .sortedWith(conversationOrder)

    private fun loadMessages(): List<Message> =
        store.loadAll(ZakDatabase.MESSAGES)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toMessage() }.getOrNull() }
            .sortedBy { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(message: Message) = store.put(ZakDatabase.MESSAGES, message.id, message.toJson().toString())
    private fun persist(conversation: Conversation) = store.put(ZakDatabase.CONVERSATIONS, conversation.id, conversation.toJson().toString())

    private fun replaceConversation(conversation: Conversation) {
        _conversations.value = _conversations.value.map { if (it.id == conversation.id) conversation else it }.sortedWith(conversationOrder)
    }

    private fun replaceMessages(messages: List<Message>) {
        _messages.value = messages.sortedBy { it.createdAt }
    }

    private fun refreshConversationPreviewLocked(conversationId: String) {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return
        val last = _messages.value.lastOrNull { it.conversationId == conversationId }
        val updated = conversation.copy(
            lastMessagePreview = last?.let { messagePreview(it) },
            lastMessageAt = last?.createdAt ?: conversation.createdAt,
            updatedAt = now(),
        )
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun ensureConversation(
        kind: ConversationKind,
        peerId: String?,
        groupId: String?,
        title: String,
        avatarPath: String?,
        impersonatorId: String?,
    ): Conversation = locked {
        val existing = _conversations.value.firstOrNull { c ->
            c.impersonatorId == impersonatorId && when (kind) {
                ConversationKind.Group -> c.kind == ConversationKind.Group && c.groupId == groupId
                else -> c.kind == kind && c.peerId == peerId && c.groupId == null
            }
        }
        if (existing != null) {
            val updated = existing.copy(
                title = title.ifBlank { existing.title },
                avatarPath = avatarPath ?: existing.avatarPath,
                updatedAt = now(),
            )
            if (updated != existing) {
                persist(updated)
                replaceConversation(updated)
            }
            updated
        } else {
            val timestamp = now()
            val created = Conversation(
                id = newId(),
                kind = kind,
                peerId = peerId,
                groupId = groupId,
                title = title,
                avatarPath = avatarPath,
                impersonatorId = impersonatorId,
                createdAt = timestamp,
                lastMessageAt = timestamp,
                updatedAt = timestamp,
            )
            persist(created)
            _conversations.value = (_conversations.value + created).sortedWith(conversationOrder)
            created
        }
    }

    override suspend fun sendMessage(
        conversationId: String,
        senderId: String,
        senderName: String,
        outgoing: Boolean,
        kind: MessageKind,
        text: String,
        attachments: List<Attachment>,
        replyToId: String?,
        autoReply: Boolean,
        impersonation: Boolean,
        mentions: List<String>,
    ): Message = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId }
            ?: error("会话不存在: $conversationId")
        val replyTo = replyToId?.let { id -> _messages.value.firstOrNull { it.id == id } }
        val timestamp = now()
        val message = Message(
            id = newId(),
            conversationId = conversationId,
            senderId = senderId,
            senderName = senderName,
            outgoing = outgoing,
            kind = kind,
            text = text.trim(),
            attachments = attachments,
            replyToId = replyTo?.id,
            replySender = replyTo?.let { if (it.outgoing) "我" else it.senderName.ifBlank { "对方" } },
            replyPreview = replyTo?.let { messagePreview(it) },
            createdAt = timestamp,
            status = MessageStatus.Sent,
            autoReply = autoReply,
            impersonation = impersonation,
            mentions = mentions,
        )
        persist(message)
        replaceMessages(_messages.value + message)
        val updatedConversation = conversation.copy(
            lastMessagePreview = messagePreview(message),
            lastMessageAt = timestamp,
            updatedAt = timestamp,
            unreadCount = if (outgoing) conversation.unreadCount else conversation.unreadCount + 1,
        )
        persist(updatedConversation)
        replaceConversation(updatedConversation)
        message
    }

    override suspend fun appendSystemMessage(conversationId: String, text: String): Message =
        sendMessage(conversationId = conversationId, senderId = SYSTEM_ID, outgoing = false, kind = MessageKind.System, text = text)

    override suspend fun recallMessage(messageId: String) = locked {
        val message = _messages.value.firstOrNull { it.id == messageId } ?: return@locked
        if (!message.outgoing) return@locked
        val recalled = message.copy(
            kind = MessageKind.System,
            text = "你撤回了一条消息",
            attachments = emptyList(),
            replyToId = null,
            replySender = null,
            replyPreview = null,
            autoReply = false,
            impersonation = false,
            mentions = emptyList(),
        )
        persist(recalled)
        replaceMessages(_messages.value.map { if (it.id == recalled.id) recalled else it })
        refreshConversationPreviewLocked(recalled.conversationId)
    }

    override suspend fun deleteMessage(messageId: String) = locked {
        val message = _messages.value.firstOrNull { it.id == messageId } ?: return@locked
        store.delete(ZakDatabase.MESSAGES, messageId)
        replaceMessages(_messages.value.filterNot { it.id == messageId })
        refreshConversationPreviewLocked(message.conversationId)
    }

    override suspend fun deleteConversation(conversationId: String) = locked {
        store.delete(ZakDatabase.CONVERSATIONS, conversationId)
        val removed = _messages.value.filter { it.conversationId == conversationId }
        removed.forEach { store.delete(ZakDatabase.MESSAGES, it.id) }
        _conversations.value = _conversations.value.filterNot { it.id == conversationId }
        replaceMessages(_messages.value.filterNot { it.conversationId == conversationId })
    }

    override suspend fun setPinned(conversationId: String, pinned: Boolean) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        val updated = conversation.copy(pinned = pinned, updatedAt = now())
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun setMuted(conversationId: String, muted: Boolean) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        val updated = conversation.copy(muted = muted, updatedAt = now())
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun markRead(conversationId: String) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        if (conversation.unreadCount == 0) return@locked
        val updated = conversation.copy(unreadCount = 0)
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun setDraft(conversationId: String, draft: String) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        if (conversation.draft == draft) return@locked
        val updated = conversation.copy(draft = draft.take(2000))
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun updateConversationMeta(conversationId: String, title: String?, avatarPath: String?) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        val updated = conversation.copy(
            title = title?.takeIf { it.isNotBlank() } ?: conversation.title,
            avatarPath = avatarPath ?: conversation.avatarPath,
            updatedAt = now(),
        )
        if (updated != conversation) {
            persist(updated)
            replaceConversation(updated)
        }
    }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchConversations()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { persist(it) }
                    val ids = remote.map { it.id }.toSet()
                    _conversations.value = (_conversations.value.filterNot { it.id in ids } + remote).sortedWith(conversationOrder)
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Contacts

class LocalContactRepository(private val store: LocalStore, private val api: ZakChatApi) : ContactRepository {
    private val mutex = Mutex()
    private val _contacts = MutableStateFlow(loadContacts())
    private val _requests = MutableStateFlow(loadRequests())
    override val contacts: StateFlow<List<Contact>> = _contacts.asStateFlow()
    override val requests: StateFlow<List<FriendRequest>> = _requests.asStateFlow()

    private fun loadContacts(): List<Contact> =
        store.loadAll(ZakDatabase.CONTACTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toContact() }.getOrNull() }
            .sortedBy { it.name.lowercase() }

    private fun loadRequests(): List<FriendRequest> =
        store.loadAll(ZakDatabase.FRIEND_REQUESTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toFriendRequest() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    override suspend fun sendFriendRequest(name: String, note: String): Pair<FriendRequest, Contact?> = locked {
        val cleanName = name.trim()
        val timestamp = now()
        val existing = _contacts.value.firstOrNull { it.name.equals(cleanName, ignoreCase = true) }
        val contact = existing ?: Contact(
            id = newId(),
            name = cleanName,
            note = note.trim(),
            createdAt = timestamp,
            updatedAt = timestamp,
        )
        if (existing == null) {
            store.put(ZakDatabase.CONTACTS, contact.id, contact.toJson().toString())
            _contacts.value = (_contacts.value + contact).sortedBy { it.name.lowercase() }
        }
        // 本地好友策略：申请自动通过
        val request = FriendRequest(
            id = newId(),
            name = cleanName,
            note = note.trim(),
            status = FriendRequestStatus.Accepted,
            autoApproved = true,
            contactId = contact.id,
            createdAt = timestamp,
        )
        store.put(ZakDatabase.FRIEND_REQUESTS, request.id, request.toJson().toString())
        _requests.value = (_requests.value + request).sortedByDescending { it.createdAt }
        request to contact.takeIf { existing == null }
    }

    override suspend fun ensureContact(name: String, note: String): Contact = locked {
        val cleanName = name.trim()
        val existing = _contacts.value.firstOrNull { it.name.equals(cleanName, ignoreCase = true) }
        if (existing != null) return@locked existing
        val timestamp = now()
        val contact = Contact(
            id = newId(),
            name = cleanName,
            note = note.trim(),
            createdAt = timestamp,
            updatedAt = timestamp,
        )
        store.put(ZakDatabase.CONTACTS, contact.id, contact.toJson().toString())
        _contacts.value = (_contacts.value + contact).sortedBy { it.name.lowercase() }
        contact
    }

    override suspend fun removeContact(contactId: String) = locked {
        store.delete(ZakDatabase.CONTACTS, contactId)
        _contacts.value = _contacts.value.filterNot { it.id == contactId }
    }

    override suspend fun updateContact(
        contactId: String,
        name: String?,
        note: String?,
        bio: String?,
        avatarPath: String?,
    ): Contact? = locked {
        val contact = _contacts.value.firstOrNull { it.id == contactId } ?: return@locked null
        val updated = contact.copy(
            name = name?.trim()?.takeIf { it.isNotEmpty() } ?: contact.name,
            note = note ?: contact.note,
            bio = bio ?: contact.bio,
            avatarPath = avatarPath ?: contact.avatarPath,
            updatedAt = now(),
        )
        store.put(ZakDatabase.CONTACTS, updated.id, updated.toJson().toString())
        _contacts.value = _contacts.value.map { if (it.id == updated.id) updated else it }.sortedBy { it.name.lowercase() }
        updated
    }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchContacts()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { store.put(ZakDatabase.CONTACTS, it.id, it.toJson().toString()) }
                    val ids = remote.map { it.id }.toSet()
                    _contacts.value = (_contacts.value.filterNot { it.id in ids } + remote).sortedBy { it.name.lowercase() }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Groups

class LocalGroupRepository(private val store: LocalStore, private val api: ZakChatApi) : GroupRepository {
    private val mutex = Mutex()
    private val _groups = MutableStateFlow(loadGroups())
    override val groups: StateFlow<List<Group>> = _groups.asStateFlow()

    private fun loadGroups(): List<Group> =
        store.loadAll(ZakDatabase.GROUPS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toGroup() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(group: Group) = store.put(ZakDatabase.GROUPS, group.id, group.toJson().toString())

    override suspend fun createGroup(name: String, announcement: String, memberIds: List<String>): Group = locked {
        val timestamp = now()
        val group = Group(
            id = newId(),
            name = name.trim(),
            announcement = announcement.trim(),
            memberIds = memberIds.distinct(),
            ownerId = ME_ID,
            createdAt = timestamp,
            updatedAt = timestamp,
        )
        persist(group)
        _groups.value = (_groups.value + group).sortedByDescending { it.createdAt }
        group
    }

    override suspend fun updateGroup(groupId: String, name: String?, announcement: String?): Group? = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked null
        val updated = group.copy(
            name = name?.trim()?.takeIf { it.isNotEmpty() } ?: group.name,
            announcement = announcement?.trim() ?: group.announcement,
            updatedAt = now(),
        )
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        updated
    }

    override suspend fun addMembers(groupId: String, memberIds: List<String>) = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked
        val updated = group.copy(memberIds = (group.memberIds + memberIds).distinct(), updatedAt = now())
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun removeMember(groupId: String, memberId: String) = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked
        val updated = group.copy(
            memberIds = group.memberIds.filterNot { it == memberId },
            adminIds = group.adminIds.filterNot { it == memberId },
            updatedAt = now(),
        )
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun setAdmin(groupId: String, memberId: String, isAdmin: Boolean): Group? = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked null
        val admins = if (isAdmin) (group.adminIds + memberId).distinct() else group.adminIds.filterNot { it == memberId }
        val updated = group.copy(adminIds = admins, updatedAt = now())
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        updated
    }

    override suspend fun transferOwner(groupId: String, newOwnerId: String): Group? = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked null
        if (newOwnerId == group.ownerId) return@locked group
        val previousOwner = group.ownerId
        val updated = group.copy(
            ownerId = newOwnerId,
            memberIds = ((group.memberIds + previousOwner).filterNot { it == newOwnerId }).distinct(),
            adminIds = ((group.adminIds + previousOwner).filterNot { it == newOwnerId }).distinct(),
            updatedAt = now(),
        )
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        updated
    }

    override suspend fun leaveGroup(groupId: String) = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked
        val updated = group.copy(
            memberIds = group.memberIds.filterNot { it == ME_ID },
            adminIds = group.adminIds.filterNot { it == ME_ID },
            updatedAt = now(),
        )
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun dissolveGroup(groupId: String): Group? = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked null
        val updated = group.copy(dissolved = true, updatedAt = now())
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        updated
    }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchGroups()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { persist(it) }
                    val ids = remote.map { it.id }.toSet()
                    _groups.value = (_groups.value.filterNot { it.id in ids } + remote).sortedByDescending { it.createdAt }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Moments

class LocalMomentRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val profileProvider: () -> UserProfile,
) : MomentRepository {
    private val mutex = Mutex()
    private val _moments = MutableStateFlow(loadMoments())
    override val moments: StateFlow<List<Moment>> = _moments.asStateFlow()

    private fun loadMoments(): List<Moment> =
        store.loadAll(ZakDatabase.MOMENTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toMoment() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(moment: Moment) = store.put(ZakDatabase.MOMENTS, moment.id, moment.toJson().toString())

    override suspend fun publish(text: String, images: List<Attachment>, location: String?): Moment = locked {
        val author = profileProvider()
        val moment = Moment(
            id = newId(),
            authorId = author.id,
            authorName = author.nickname,
            authorAvatarPath = author.avatarPath,
            text = text.trim(),
            images = images,
            location = location?.trim()?.takeIf { it.isNotEmpty() },
            createdAt = now(),
        )
        persist(moment)
        _moments.value = (listOf(moment) + _moments.value).sortedByDescending { it.createdAt }
        moment
    }

    override suspend fun toggleLike(momentId: String) = locked {
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return@locked
        val liked = !moment.likedByMe
        val updated = moment.copy(
            likedByMe = liked,
            likeCount = (moment.likeCount + if (liked) 1 else -1).coerceAtLeast(0),
        )
        persist(updated)
        _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun addComment(momentId: String, text: String, replyToName: String?): MomentComment? = locked {
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return@locked null
        val commentary = text.trim()
        if (commentary.isEmpty()) return@locked null
        val comment = MomentComment(
            id = newId(),
            authorName = profileProvider().nickname.ifBlank { "我" },
            text = commentary,
            createdAt = now(),
            replyToName = replyToName?.takeIf { it.isNotBlank() },
        )
        val updated = moment.copy(comments = moment.comments + comment)
        persist(updated)
        _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
        comment
    }

    override suspend fun deleteComment(momentId: String, commentId: String) = locked {
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return@locked
        val updated = moment.copy(comments = moment.comments.filterNot { it.id == commentId })
        persist(updated)
        _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun deleteMoment(momentId: String) = locked {
        store.delete(ZakDatabase.MOMENTS, momentId)
        _moments.value = _moments.value.filterNot { it.id == momentId }
    }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchMoments()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { persist(it) }
                    val ids = remote.map { it.id }.toSet()
                    _moments.value = (_moments.value.filterNot { it.id in ids } + remote).sortedByDescending { it.createdAt }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Virtual contacts

class LocalVirtualContactRepository(private val store: LocalStore, private val api: ZakChatApi) : VirtualContactRepository {
    private val mutex = Mutex()
    private val _virtualContacts = MutableStateFlow(loadContacts())
    private val _memories = MutableStateFlow(loadMemories())
    private val _logs = MutableStateFlow(loadLogs())
    override val virtualContacts: StateFlow<List<VirtualContact>> = _virtualContacts.asStateFlow()
    override val memories: StateFlow<List<VirtualMemory>> = _memories.asStateFlow()
    override val logs: StateFlow<List<VirtualLogEntry>> = _logs.asStateFlow()

    private fun loadContacts(): List<VirtualContact> =
        store.loadAll(ZakDatabase.VIRTUAL_CONTACTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toVirtualContact() }.getOrNull() }
            .sortedByDescending { it.updatedAt }

    private fun loadMemories(): List<VirtualMemory> =
        store.loadAll(ZakDatabase.VIRTUAL_MEMORIES)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toVirtualMemory() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private fun loadLogs(): List<VirtualLogEntry> =
        store.loadAll(ZakDatabase.VIRTUAL_LOGS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toVirtualLogEntry() }.getOrNull() }
            .sortedBy { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    override suspend fun create(
        name: String,
        avatarPath: String?,
        bio: String,
        persona: String,
        autoReply: Boolean,
        allowTools: Boolean,
        replyStyle: ReplyStyle,
        impersonationEnabled: Boolean,
        note: String,
        passcodeSalt: String,
        passcodeHash: String,
    ): VirtualContact = locked {
        val timestamp = now()
        val contact = VirtualContact(
            id = newId(),
            name = name.trim(),
            avatarPath = avatarPath,
            note = note.trim(),
            bio = bio.trim(),
            persona = persona.trim(),
            autoReply = autoReply,
            allowTools = allowTools,
            replyStyle = replyStyle,
            impersonationEnabled = impersonationEnabled,
            isCreator = true,
            passcodeSalt = passcodeSalt,
            passcodeHash = passcodeHash,
            createdAt = timestamp,
            updatedAt = timestamp,
        )
        store.put(ZakDatabase.VIRTUAL_CONTACTS, contact.id, contact.toJson().toString())
        _virtualContacts.value = (_virtualContacts.value + contact).sortedByDescending { it.updatedAt }
        appendLogLocked(contact.id, VirtualLogKind.Info, "创建联系人「${contact.name}」")
        contact
    }

    override suspend fun update(contact: VirtualContact): VirtualContact? = locked {
        val current = _virtualContacts.value.firstOrNull { it.id == contact.id } ?: return@locked null
        val updated = contact.copy(updatedAt = now())
        store.put(ZakDatabase.VIRTUAL_CONTACTS, updated.id, updated.toJson().toString())
        _virtualContacts.value = _virtualContacts.value.map { if (it.id == updated.id) updated else it }.sortedByDescending { it.updatedAt }
        updated
    }

    override suspend fun delete(virtualId: String) = locked {
        store.delete(ZakDatabase.VIRTUAL_CONTACTS, virtualId)
        val memIds = _memories.value.filter { it.virtualId == virtualId }.map { it.id }
        memIds.forEach { store.delete(ZakDatabase.VIRTUAL_MEMORIES, it) }
        val logIds = _logs.value.filter { it.virtualId == virtualId }.map { it.id }
        logIds.forEach { store.delete(ZakDatabase.VIRTUAL_LOGS, it) }
        _virtualContacts.value = _virtualContacts.value.filterNot { it.id == virtualId }
        _memories.value = _memories.value.filterNot { it.virtualId == virtualId }
        _logs.value = _logs.value.filterNot { it.virtualId == virtualId }
    }

    private fun appendLogLocked(virtualId: String, kind: VirtualLogKind, message: String) {
        val entry = VirtualLogEntry(id = newId(), virtualId = virtualId, kind = kind, message = message.take(240), createdAt = now())
        store.put(ZakDatabase.VIRTUAL_LOGS, entry.id, entry.toJson().toString())
        _logs.value = (_logs.value + entry).sortedBy { it.createdAt }
    }

    override suspend fun addMemory(virtualId: String, content: String, source: MemorySource): VirtualMemory = locked {
        val memory = VirtualMemory(id = newId(), virtualId = virtualId, content = content.trim(), source = source, createdAt = now())
        store.put(ZakDatabase.VIRTUAL_MEMORIES, memory.id, memory.toJson().toString())
        _memories.value = (listOf(memory) + _memories.value).sortedByDescending { it.createdAt }
        appendLogLocked(virtualId, VirtualLogKind.Memory, "新增记忆（${source.displayName}）：${memory.content.take(48)}")
        memory
    }

    override suspend fun deleteMemory(memoryId: String) = locked {
        val memory = _memories.value.firstOrNull { it.id == memoryId } ?: return@locked
        store.delete(ZakDatabase.VIRTUAL_MEMORIES, memoryId)
        _memories.value = _memories.value.filterNot { it.id == memoryId }
        appendLogLocked(memory.virtualId, VirtualLogKind.Memory, "删除记忆：${memory.content.take(48)}")
    }

    override suspend fun appendLog(virtualId: String, kind: VirtualLogKind, message: String) = locked {
        appendLogLocked(virtualId, kind, message)
    }

    override suspend fun clearLogs(virtualId: String) = locked {
        val ids = _logs.value.filter { it.virtualId == virtualId }.map { it.id }
        ids.forEach { store.delete(ZakDatabase.VIRTUAL_LOGS, it) }
        _logs.value = _logs.value.filterNot { it.virtualId == virtualId }
    }

    override fun memoriesFor(virtualId: String, source: MemorySource?): List<VirtualMemory> =
        _memories.value.filter { it.virtualId == virtualId && (source == null || it.source == source) }.sortedByDescending { it.createdAt }

    override fun logsFor(virtualId: String): List<VirtualLogEntry> =
        _logs.value.filter { it.virtualId == virtualId }.sortedBy { it.createdAt }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchVirtualContacts()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { store.put(ZakDatabase.VIRTUAL_CONTACTS, it.id, it.toJson().toString()) }
                    val ids = remote.map { it.id }.toSet()
                    _virtualContacts.value = (_virtualContacts.value.filterNot { it.id in ids } + remote).sortedByDescending { it.updatedAt }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Virtual social (impersonation POV)

class LocalVirtualSocialRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val contactsProvider: () -> List<Contact>,
    private val virtualsProvider: () -> List<VirtualContact>,
) : VirtualSocialRepository {
    private val mutex = Mutex()
    private val _requests = MutableStateFlow(loadRequests())
    override val requests: StateFlow<List<VirtualFriendRequest>> = _requests.asStateFlow()

    private fun loadRequests(): List<VirtualFriendRequest> =
        store.loadAll(ZakDatabase.KV)
            .filter { it.first.startsWith(REQ_KEY_PREFIX) }
            .flatMap { (_, payload) ->
                runCatching {
                    val arr = JSONArray(payload)
                    (0 until arr.length()).mapNotNull { arr.optJSONObject(it)?.toVirtualFriendRequest() }
                }.getOrDefault(emptyList())
            }
            .sortedByDescending { it.createdAt }

    private fun persistRequests(virtualId: String) {
        val rows = _requests.value.filter { it.virtualId == virtualId }
        val arr = JSONArray().apply { rows.forEach { put(it.toJson()) } }
        store.kvPut(REQ_KEY_PREFIX + virtualId, arr.toString())
    }

    override fun friendsOf(virtualId: String): List<VirtualFriend> {
        val contacts = contactsProvider().map {
            VirtualFriend(id = it.id, name = it.name, avatarPath = it.avatarPath, subtitle = it.note.ifBlank { it.bio }.ifBlank { "好友" }, isVirtual = false)
        }
        val others = virtualsProvider().filter { it.id != virtualId }.map {
            VirtualFriend(id = it.id, name = it.name, avatarPath = it.avatarPath, subtitle = it.note.ifBlank { it.bio }.ifBlank { "好友" }, isVirtual = true)
        }
        return (contacts + others).distinctBy { it.id }.sortedBy { it.name.lowercase() }
    }

    override suspend fun refreshFriends(virtualId: String): Result<List<VirtualFriend>> = withContext(Dispatchers.IO) {
        api.fetchVirtualFriends(virtualId).mapCatching { remote ->
            if (remote.isNotEmpty()) remote else friendsOf(virtualId)
        }
    }

    override fun requestsFor(virtualId: String): List<VirtualFriendRequest> =
        _requests.value.filter { it.virtualId == virtualId }.sortedByDescending { it.createdAt }

    override suspend fun refreshRequests(virtualId: String): Result<Unit> = withContext(Dispatchers.IO) {
        api.fetchVirtualFriendRequests(virtualId).mapCatching { remote ->
            if (remote.isEmpty()) return@mapCatching
            mutex.withLock {
                val other = _requests.value.filterNot { it.virtualId == virtualId }
                val existing = _requests.value.filter { it.virtualId == virtualId }
                val merged = remote + existing.filter { local -> remote.none { it.id == local.id } }
                _requests.value = (other + merged).sortedByDescending { it.createdAt }
                persistRequests(virtualId)
            }
        }
    }

    override suspend fun sendRequest(virtualId: String, name: String, note: String): Result<VirtualFriendRequest> =
        withContext(Dispatchers.IO) {
            val clean = name.trim()
            if (clean.isEmpty()) return@withContext Result.failure(IllegalArgumentException("请输入好友 ID 或昵称"))
            // 服务端按虚拟联系人身份执行好友接口；离线 / 服务端未同步该契约时回落为本地待通过记录
            runCatching { api.createVirtualFriendRequest(virtualId, clean, note) }
            val request = mutex.withLock {
                val created = VirtualFriendRequest(
                    id = newId(),
                    virtualId = virtualId,
                    name = clean,
                    note = note.trim(),
                    direction = VirtualRequestDirection.Outgoing,
                    status = FriendRequestStatus.Pending,
                    createdAt = now(),
                )
                _requests.value = (_requests.value + created).sortedByDescending { it.createdAt }
                persistRequests(virtualId)
                created
            }
            Result.success(request)
        }

    override suspend fun respondRequest(requestId: String, accept: Boolean): Result<Unit> = withContext(Dispatchers.IO) {
        val current = _requests.value.firstOrNull { it.id == requestId }
            ?: return@withContext Result.failure(IllegalArgumentException("好友申请不存在"))
        runCatching { api.respondVirtualFriendRequest(current.virtualId, current.id, accept) }
        mutex.withLock {
            val updated = current.copy(status = if (accept) FriendRequestStatus.Accepted else FriendRequestStatus.Rejected)
            _requests.value = _requests.value.map { if (it.id == requestId) updated else it }
            persistRequests(current.virtualId)
        }
        Result.success(Unit)
    }

    companion object {
        private const val REQ_KEY_PREFIX = "vfreq:"
    }
}

// ------------------------------------------------------------------ Settings

class LocalSettingsRepository(context: Context) : SettingsRepository {
    private val prefs: SharedPreferences = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val _settings = MutableStateFlow(read())
    override val settings: StateFlow<AppSettings> = _settings.asStateFlow()

    private fun read(): AppSettings {
        val appearance = runCatching {
            Appearance.valueOf(prefs.getString(KEY_APPEARANCE, Appearance.System.name) ?: Appearance.System.name)
        }.getOrDefault(Appearance.System)
        return AppSettings(
            appearance = appearance,
            notifyMessages = prefs.getBoolean(KEY_NOTIFY_MESSAGES, true),
            notifySound = prefs.getBoolean(KEY_NOTIFY_SOUND, true),
            notifyVibrate = prefs.getBoolean(KEY_NOTIFY_VIBRATE, true),
            groupDnd = prefs.getBoolean(KEY_GROUP_DND, false),
            apiBaseUrl = prefs.getString(KEY_API_BASE_URL, null) ?: BuildConfig.ZAKCHAT_DEFAULT_API_BASE_URL,
            seedColorArgb = prefs.getLong(KEY_SEED_COLOR, 0xFF2B6A5AL),
            liquidGlass = prefs.getBoolean(KEY_LIQUID_GLASS, true),
            momentsCoverPath = prefs.getString(KEY_MOMENTS_COVER, null),
            guideSeen = prefs.getBoolean(KEY_GUIDE_SEEN, false),
        )
    }

    private fun write(transform: (AppSettings) -> AppSettings) {
        val next = transform(_settings.value)
        _settings.value = next
        prefs.edit()
            .putString(KEY_APPEARANCE, next.appearance.name)
            .putBoolean(KEY_NOTIFY_MESSAGES, next.notifyMessages)
            .putBoolean(KEY_NOTIFY_SOUND, next.notifySound)
            .putBoolean(KEY_NOTIFY_VIBRATE, next.notifyVibrate)
            .putBoolean(KEY_GROUP_DND, next.groupDnd)
            .putString(KEY_API_BASE_URL, next.apiBaseUrl)
            .putLong(KEY_SEED_COLOR, next.seedColorArgb)
            .putBoolean(KEY_LIQUID_GLASS, next.liquidGlass)
            .putString(KEY_MOMENTS_COVER, next.momentsCoverPath)
            .putBoolean(KEY_GUIDE_SEEN, next.guideSeen)
            .apply()
    }

    override fun setAppearance(value: Appearance) = write { it.copy(appearance = value) }
    override fun setNotifyMessages(value: Boolean) = write { it.copy(notifyMessages = value) }
    override fun setNotifySound(value: Boolean) = write { it.copy(notifySound = value) }
    override fun setNotifyVibrate(value: Boolean) = write { it.copy(notifyVibrate = value) }
    override fun setGroupDnd(value: Boolean) = write { it.copy(groupDnd = value) }
    override fun setApiBaseUrl(value: String) = write { it.copy(apiBaseUrl = value.trim()) }
    override fun setSeedColor(argb: Long) = write { it.copy(seedColorArgb = argb) }
    override fun setLiquidGlass(enabled: Boolean) = write { it.copy(liquidGlass = enabled) }
    override fun setMomentsCover(path: String?) = write { it.copy(momentsCoverPath = path) }
    override fun setGuideSeen(seen: Boolean) = write { it.copy(guideSeen = seen) }

    companion object {
        private const val PREFS_NAME = "zakchat_settings"
        private const val KEY_APPEARANCE = "appearance"
        private const val KEY_NOTIFY_MESSAGES = "notify_messages"
        private const val KEY_NOTIFY_SOUND = "notify_sound"
        private const val KEY_NOTIFY_VIBRATE = "notify_vibrate"
        private const val KEY_GROUP_DND = "group_dnd"
        private const val KEY_API_BASE_URL = "api_base_url"
        private const val KEY_SEED_COLOR = "seed_color"
        private const val KEY_LIQUID_GLASS = "liquid_glass"
        private const val KEY_MOMENTS_COVER = "moments_cover"
        private const val KEY_GUIDE_SEEN = "guide_seen"
    }
}
