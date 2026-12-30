package com.zakchat.android.data.repository

import android.content.Context
import android.content.SharedPreferences
import com.zakchat.android.BuildConfig
import com.zakchat.android.data.ServerPolicy
import com.zakchat.android.data.codec.toContact
import com.zakchat.android.data.codec.toConversation
import com.zakchat.android.data.codec.toFriendRequest
import com.zakchat.android.data.codec.toGroup
import com.zakchat.android.data.codec.toJson
import com.zakchat.android.data.codec.toMessage
import com.zakchat.android.data.codec.toMoment
import com.zakchat.android.data.codec.toVirtualContact
import com.zakchat.android.data.codec.toVirtualFriendRequest
import com.zakchat.android.data.codec.toVirtualLogEntry
import com.zakchat.android.data.codec.toVirtualMemory
import com.zakchat.android.data.local.LocalStore
import com.zakchat.android.data.local.ZakDatabase
import com.zakchat.android.data.model.AppSettings
import com.zakchat.android.data.model.ChatRecordCodec
import com.zakchat.android.data.model.Appearance
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Distillation
import com.zakchat.android.data.model.EmailCodeResult
import com.zakchat.android.data.model.FriendItem
import com.zakchat.android.data.model.FriendRequest
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ImCredentials
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.MessageStatus
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.MomentComment
import com.zakchat.android.data.model.MomentMediaInput
import com.zakchat.android.data.model.PolicyValues
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.SandboxExecResult
import com.zakchat.android.data.model.SandboxLog
import com.zakchat.android.data.model.SandboxStatus
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VcRun
import com.zakchat.android.data.model.VcRunEvent
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.data.model.VirtualFriendRequest
import com.zakchat.android.data.model.VirtualLogEntry
import com.zakchat.android.data.model.VirtualLogKind
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.model.VirtualPolicies
import com.zakchat.android.data.model.VirtualRequestDirection
import com.zakchat.android.data.remote.friendItemToContact
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.data.remote.MediaUploader
import com.zakchat.android.data.remote.SessionStore
import com.zakchat.android.data.remote.ZakChatApi
import com.zakchat.android.data.remote.friendshipToRequest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.Locale
import java.util.UUID

private fun newId(): String = UUID.randomUUID().toString()
private fun now(): Long = System.currentTimeMillis()

private fun messagePreview(message: Message): String = when {
    message.deleted -> if (message.deleteKind == "delete") "[消息已删除]" else "[消息已撤回]"
    message.kind == MessageKind.Text -> ChatRecordCodec.previewTitle(message.text) ?: message.text.replace('\n', ' ').take(60)
    message.kind == MessageKind.Image -> if (message.attachments.size > 1) "[图片 ×${message.attachments.size}]" else "[图片]"
    message.kind == MessageKind.File -> "[文件] ${message.attachments.firstOrNull()?.name.orEmpty()}".trim()
    message.kind == MessageKind.Voice -> "[语音]"
    else -> message.text.take(60)
}

private val conversationOrder: Comparator<Conversation> =
    compareByDescending<Conversation> { it.pinned }
        .thenByDescending { it.lastMessageAt }
        .thenByDescending { it.createdAt }

private val messageOrder: Comparator<Message> =
    compareBy<Message> { it.createdAt }.thenBy { it.seq }

private fun JSONObject.strAny(key: String, def: String = ""): String =
    if (has(key) && !isNull(key)) optString(key, def) else def

// ------------------------------------------------------------------ Auth

class LocalAuthRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val session: SessionStore,
    private val uploader: MediaUploader,
) : AuthRepository {

    private val mutex = Mutex()
    private val refreshMutex = Mutex()
    private val _state = MutableStateFlow<AuthState>(AuthState.Restoring)
    override val state: StateFlow<AuthState> = _state.asStateFlow()
    override val profile: StateFlow<UserProfile> = session.profile
    override val imCredentials: StateFlow<ImCredentials?> = session.im

    /** 登录/恢复成功后的全局回调（由 AppGraph 注入：启动同步与实时通道）。 */
    var onLoggedIn: suspend () -> Unit = {}
    /** 登出或会话失效后的全局回调（由 AppGraph 注入：停同步、清空本账号数据）。 */
    var onLoggedOut: suspend () -> Unit = {}

    private fun isCompleted(profile: UserProfile): Boolean =
        profile.profileCompleted || (profile.nickname.isNotBlank() && !profile.avatarPath.isNullOrBlank())

    private fun stateFor(profile: UserProfile): AuthState =
        if (isCompleted(profile)) AuthState.Ready(profile) else AuthState.NeedsProfile(profile)

    override suspend fun restore(): Result<Unit> = runCatching {
        if (!session.hasSession()) {
            _state.value = AuthState.LoggedOut
            return@runCatching
        }
        val cached = session.profile.value
        try {
            val remote = api.fetchMe()
            session.updateProfile(mergeProfile(cached, remote))
        } catch (e: ApiException) {
            if (e.isNetwork || e.httpStatus >= 500) {
                // 离线启动：保留本地缓存继续进入应用；同步层显示离线并自动重试
                if (cached.id.isBlank()) {
                    _state.value = AuthState.LoggedOut
                    return@runCatching
                }
            } else {
                session.clear()
                _state.value = AuthState.LoggedOut
                return@runCatching
            }
        }
        _state.value = stateFor(profile.value)
        onLoggedIn()
    }

    override suspend fun login(identifier: String, password: String): Result<Unit> = runCatching {
        val result = api.login(identifier.trim(), password, session.deviceId)
        completeAuth(result)
    }

    override suspend fun register(email: String, password: String, code: String): Result<Unit> = runCatching {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { throw IllegalArgumentException(it) }
        if (password.length !in 8..72) throw IllegalArgumentException("密码长度需为 8–72 位")
        val result = api.register(
            email = cleanEmail,
            password = password,
            displayName = null,
            deviceId = session.deviceId,
            code = code.trim().takeIf { it.isNotEmpty() },
        )
        completeAuth(result)
    }

    override suspend fun registerAccount(
        email: String,
        password: String,
        code: String,
        nickname: String,
        avatarPath: String?,
        bio: String,
    ): Result<Unit> = runCatching {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { throw IllegalArgumentException(it) }
        if (password.length !in 8..72) throw IllegalArgumentException("密码长度需为 8–72 位")
        val cleanNickname = nickname.trim()
        if (cleanNickname.isEmpty()) throw IllegalArgumentException("请设置昵称")
        val result = api.register(
            email = cleanEmail,
            password = password,
            displayName = cleanNickname,
            deviceId = session.deviceId,
            code = code.trim().takeIf { it.isNotEmpty() },
        )
        val previousId = session.currentUserId()
        val newId = result.user.summary.id
        if (previousId != null && previousId != newId) onLoggedOut()
        session.saveSession(result)
        var finalProfile = SessionStore.profileFromRemote(result.user).copy(
            nickname = cleanNickname,
            bio = bio.trim(),
        )
        if (!avatarPath.isNullOrBlank()) {
            runCatching {
                val attachmentId = uploader.uploadAvatar(avatarPath)
                val remote = api.updateMe(
                    displayName = cleanNickname,
                    bio = bio.trim(),
                    avatarAttachmentId = attachmentId,
                )
                finalProfile = mergeProfile(finalProfile.copy(avatarPath = avatarPath), remote)
                    .copy(avatarPath = avatarPath, nickname = remote.nickname.ifBlank { cleanNickname })
            }
        } else {
            runCatching {
                val remote = api.updateMe(displayName = cleanNickname, bio = bio.trim(), avatarAttachmentId = null)
                finalProfile = mergeProfile(finalProfile, remote).copy(nickname = remote.nickname.ifBlank { cleanNickname })
            }
        }
        val completed = finalProfile.copy(
            profileCompleted = finalProfile.profileCompleted ||
                (finalProfile.nickname.isNotBlank() && !finalProfile.avatarPath.isNullOrBlank()),
        )
        session.updateProfile(completed)
        _state.value = stateFor(completed)
        onLoggedIn()
    }

    override suspend fun requestEmailCode(email: String, purpose: String): Result<EmailCodeResult> = runCatching {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { throw IllegalArgumentException(it) }
        api.requestEmailCode(cleanEmail, purpose)
    }

    override suspend fun sendEmailCode(email: String, purpose: String): Result<EmailCodeResult> =
        requestEmailCode(email, purpose)

    override suspend fun requestPasswordResetCode(email: String): Result<EmailCodeResult> = runCatching {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { throw IllegalArgumentException(it) }
        try {
            api.requestEmailCode(cleanEmail, "reset_password")
        } catch (e: ApiException) {
            if (e.httpStatus == 404 || e.httpStatus == 405 || e.code == "not_found") {
                // 旧服务端没有 /auth/email-code：回落到 /auth/password/forgot
                api.forgotPassword(cleanEmail)
                EmailCodeResult(sent = true, expiresIn = 600, resendAfter = 60)
            } else {
                throw e
            }
        }
    }

    override suspend fun forgotPassword(email: String): Result<Unit> = runCatching {
        api.forgotPassword(email.trim().lowercase(Locale.ROOT))
    }

    override suspend fun resetPassword(email: String, code: String, newPassword: String): Result<Unit> = runCatching {
        val cleanEmail = email.trim().lowercase(Locale.ROOT)
        validateEmail(cleanEmail)?.let { throw IllegalArgumentException(it) }
        val cleanCode = code.trim()
        if (cleanCode.length != 6 || !cleanCode.all { it.isDigit() }) {
            throw IllegalArgumentException("请输入 6 位邮箱验证码")
        }
        if (newPassword.length !in 8..72) throw IllegalArgumentException("密码长度需为 8–72 位")
        api.resetPassword(cleanEmail, cleanCode, newPassword)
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

    private suspend fun completeAuth(auth: com.zakchat.android.data.model.AuthSession) {
        val previousId = session.currentUserId()
        val newId = auth.user.summary.id
        if (previousId != null && previousId != newId) {
            onLoggedOut()
        }
        session.saveSession(auth)
        _state.value = stateFor(profile.value)
        onLoggedIn()
    }

    override suspend fun logout() {
        val refresh = session.refreshToken()
        runCatching { if (refresh != null) api.logout(refresh) }
        onLoggedOut()
        session.clear()
        _state.value = AuthState.LoggedOut
    }

    override suspend fun updateProfile(transform: (UserProfile) -> UserProfile): UserProfile = withContext(Dispatchers.IO) {
        mutex.withLock {
            val current = profile.value
            val next = transform(current)
            val avatarChanged = next.avatarPath != current.avatarPath
            var attachmentId: String? = null
            if (avatarChanged && !next.avatarPath.isNullOrBlank() && !next.avatarPath.startsWith("http")) {
                attachmentId = uploader.uploadAvatar(next.avatarPath)
            }
            val updated = if (next.id.isBlank()) {
                next
            } else {
                val remote = api.updateMe(
                    displayName = next.nickname.trim().takeIf { it.isNotEmpty() && it != current.nickname },
                    bio = next.bio.trim().takeIf { it != current.bio },
                    avatarAttachmentId = attachmentId,
                )
                mergeProfile(next, remote)
            }
            val finalProfile = updated.copy(
                avatarPath = if (avatarChanged && next.avatarPath != null && !next.avatarPath.startsWith("http")) next.avatarPath
                else updated.avatarPath ?: next.avatarPath,
            ).let { profile ->
                profile.copy(
                    profileCompleted = profile.profileCompleted ||
                        (profile.nickname.isNotBlank() && !profile.avatarPath.isNullOrBlank()),
                )
            }
            session.updateProfile(finalProfile)
            if (_state.value is AuthState.Ready || _state.value is AuthState.NeedsProfile) {
                _state.value = stateFor(finalProfile)
            }
            finalProfile
        }
    }

    override suspend fun completeProfile(nickname: String, avatarPath: String, bio: String): Result<UserProfile> = runCatching {
        val cleanNickname = nickname.trim()
        if (cleanNickname.isEmpty()) throw IllegalArgumentException("请设置昵称")
        if (avatarPath.isBlank()) throw IllegalArgumentException("请设置头像")
        val updated = updateProfile { current ->
            current.copy(
                nickname = cleanNickname,
                bio = bio.trim(),
                avatarPath = avatarPath,
                profileCompleted = true,
            )
        }
        updated.copy(profileCompleted = true).also { _state.value = AuthState.Ready(it) }
    }

    override suspend fun refreshProfile(): Result<Unit> = runCatching {
        val remote = api.fetchMe()
        val merged = mergeProfile(profile.value, remote)
        session.updateProfile(merged)
        _state.value = stateFor(merged)
    }

    override suspend fun refreshImToken(): Result<ImCredentials> = runCatching {
        val im = api.imToken()
        session.updateIm(im)
        im
    }

    override suspend fun applyRemoteProfile(profile: UserProfile) {
        val merged = mergeProfile(this.profile.value, profile)
        session.updateProfile(merged)
        if (_state.value is AuthState.Ready || _state.value is AuthState.NeedsProfile) {
            _state.value = stateFor(merged)
        }
    }

    override fun reload() {
        _state.value = if (session.hasSession()) stateFor(session.profile.value) else AuthState.LoggedOut
    }

    /** 单飞刷新 access token（由 HTTP 层 401 回调调用；独立锁避免与资料更新互相等待）。 */
    suspend fun refreshAccessToken(): Boolean = withContext(Dispatchers.IO) {
        refreshMutex.withLock {
            val refresh = session.refreshToken() ?: return@withLock false
            runCatching { api.refresh(refresh, session.deviceId) }.fold(
                onSuccess = { auth ->
                    session.updateTokens(auth.accessToken, auth.refreshToken, auth.expiresIn, auth.refreshExpiresIn)
                    if (auth.user.summary.id.isNotBlank()) {
                        session.updateProfile(mergeProfile(session.profile.value, SessionStore.profileFromRemote(auth.user)))
                    }
                    if (auth.im.token.isNotBlank()) session.updateIm(auth.im)
                    true
                },
                onFailure = { false },
            )
        }
    }

    /** 会话失效（refresh 失败）→ 清空会话并回到登录页。 */
    suspend fun expireSession() {
        onLoggedOut()
        session.clear()
        _state.value = AuthState.LoggedOut
    }

    private fun mergeProfile(local: UserProfile, remote: UserProfile): UserProfile {
        val keepLocalAvatar = local.avatarPath?.takeIf { it.startsWith("/") && File(it).exists() }
        val nickname = remote.nickname.ifBlank { local.nickname }
        val avatar = keepLocalAvatar ?: remote.avatarPath
        return remote.copy(
            id = remote.id.ifBlank { local.id },
            zakId = remote.zakId.ifBlank { local.zakId },
            nickname = nickname,
            bio = remote.bio,
            avatarPath = avatar,
            isElite = remote.isElite,
            unreadTotal = remote.unreadTotal,
            email = remote.email.ifBlank { local.email },
            profileCompleted = remote.profileCompleted || local.profileCompleted ||
                (nickname.isNotBlank() && !avatar.isNullOrBlank()),
        )
    }
}

// ------------------------------------------------------------------ Chat

class LocalChatRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val session: SessionStore,
    private val uploader: MediaUploader,
    private val scope: CoroutineScope,
) : ChatRepository {

    private val mutex = Mutex()
    private val outboxMutex = Mutex()
    private val _conversations = MutableStateFlow(loadConversations())
    private val _messages = MutableStateFlow(loadMessages())
    override val conversations: StateFlow<List<Conversation>> = _conversations.asStateFlow()
    override val messages: StateFlow<List<Message>> = _messages.asStateFlow()

    private fun myId(): String = session.currentUserId().orEmpty()

    private fun loadConversations(): List<Conversation> =
        store.loadAll(ZakDatabase.CONVERSATIONS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toConversation() }.getOrNull() }
            .sortedWith(conversationOrder)

    private fun loadMessages(): List<Message> =
        store.loadAll(ZakDatabase.MESSAGES)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toMessage() }.getOrNull() }
            .sortedWith(messageOrder)

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(message: Message) = store.put(ZakDatabase.MESSAGES, message.id, message.toJson().toString())
    private fun persist(conversation: Conversation) = store.put(ZakDatabase.CONVERSATIONS, conversation.id, conversation.toJson().toString())

    private fun replaceConversation(conversation: Conversation) {
        _conversations.value = _conversations.value.map { if (it.id == conversation.id) conversation else it }.sortedWith(conversationOrder)
    }

    private fun replaceMessages(messages: List<Message>) {
        _messages.value = messages.sortedWith(messageOrder)
    }

    private fun lockedPersistMessage(message: Message) {
        persist(message)
        val exists = _messages.value.any { it.id == message.id }
        replaceMessages(if (exists) _messages.value.map { if (it.id == message.id) message else it } else _messages.value + message)
    }

    private fun updateConversationPreviewLocked(conversationId: String, last: Message?) {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return
        val preview = last?.let { messagePreview(it) } ?: conversation.lastMessagePreview
        val lastAt = last?.createdAt?.takeIf { it > 0 } ?: conversation.lastMessageAt
        val updated = conversation.copy(
            lastMessagePreview = preview,
            lastMessageAt = maxOf(conversation.lastMessageAt, lastAt),
            updatedAt = now(),
        )
        persist(updated)
        replaceConversation(updated)
    }

    private fun hiddenMap(): MutableMap<String, Long> {
        val raw = store.kvGet(KEY_HIDDEN_CONVERSATIONS) ?: return mutableMapOf()
        val out = mutableMapOf<String, Long>()
        runCatching {
            val obj = JSONObject(raw)
            obj.keys().forEach { k -> out[k] = obj.optLong(k, 0L) }
        }
        return out
    }

    private fun saveHidden(map: Map<String, Long>) {
        val obj = JSONObject()
        map.forEach { (k, v) -> obj.put(k, v) }
        store.kvPut(KEY_HIDDEN_CONVERSATIONS, obj.toString())
    }

    private fun applyRemoteConversationsLocked(remote: List<Conversation>) {
        val existing = _conversations.value.associateBy { it.id }
        val hidden = hiddenMap()
        // 代发视角会话不属于当前用户的服务端会话列表，不能被全量同步删除。
        val accepted = existing.values.filterTo(ArrayList()) { it.impersonatorId != null }
        remote.forEach { r ->
            val hiddenAt = hidden[r.id]
            if (hiddenAt != null) {
                if (r.lastMessageAt > hiddenAt) hidden.remove(r.id) else return@forEach
            }
            val local = existing[r.id]
            val merged = r.copy(
                draft = local?.draft.orEmpty(),
                title = r.title.ifBlank { local?.title.orEmpty() },
                avatarPath = local?.avatarPath?.takeIf { it.startsWith("/") } ?: r.avatarPath,
            )
            persist(merged)
            accepted += merged
        }
        saveHidden(hidden)
        val acceptedIds = accepted.map { it.id }.toSet()
        existing.keys.filter { it !in acceptedIds }.forEach { id ->
            store.delete(ZakDatabase.CONVERSATIONS, id)
        }
        _conversations.value = accepted.sortedWith(conversationOrder)
    }

    private fun findLocalConversation(kind: ConversationKind, peerId: String?, groupId: String?): Conversation? {
        return when (kind) {
            ConversationKind.Group -> _conversations.value.firstOrNull {
                it.impersonatorId == null && it.kind == ConversationKind.Group && (it.groupId == groupId || (groupId == null && it.id == peerId))
            }
            else -> _conversations.value.firstOrNull {
                it.impersonatorId == null && it.kind != ConversationKind.Group && peerId != null && it.peerId == peerId
            }
        }
    }

    override suspend fun ensureConversation(
        kind: ConversationKind,
        peerId: String?,
        groupId: String?,
        title: String,
        avatarPath: String?,
        impersonatorId: String?,
        povServerId: String?,
    ): Conversation {
        // 虚拟联系人 POV（代它聊天）：本地视角会话；带 povServerId 时对应服务端 POV 会话
        if (impersonatorId != null) {
            return locked {
                val existing = _conversations.value.firstOrNull { c ->
                    c.impersonatorId == impersonatorId && if (povServerId != null) {
                        c.povServerId == povServerId
                    } else {
                        when (kind) {
                            ConversationKind.Group -> c.kind == ConversationKind.Group && c.groupId == groupId
                            else -> c.kind == kind && c.peerId == peerId && c.groupId == null
                        }
                    }
                }
                if (existing != null) {
                    val updated = existing.copy(
                        title = title.ifBlank { existing.title },
                        avatarPath = avatarPath ?: existing.avatarPath,
                        povServerId = existing.povServerId ?: povServerId,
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
                        povServerId = povServerId,
                        createdAt = timestamp,
                        lastMessageAt = timestamp,
                        updatedAt = timestamp,
                    )
                    persist(created)
                    _conversations.value = (_conversations.value + created).sortedWith(conversationOrder)
                    created
                }
            }
        }
        val local = findLocalConversation(kind, peerId, groupId)
        if (local != null) {
            val updated = local.copy(
                title = title.ifBlank { local.title },
                avatarPath = local.avatarPath ?: avatarPath,
            )
            if (updated != local) locked { persist(updated); replaceConversation(updated) }
            return updated
        }
        if (kind == ConversationKind.Group) {
            pullConversations().getOrThrow()
            return findLocalConversation(kind, peerId, groupId)
                ?: throw ApiException("not_found", "群会话不存在，请刷新后重试")
        }
        val target = peerId ?: throw ApiException("bad_request", "缺少对方用户 ID")
        val remote = api.createDirectConversation(target)
        val merged = remote.copy(
            draft = "",
            title = remote.title.ifBlank { title },
            avatarPath = remote.avatarPath ?: avatarPath,
        )
        locked {
            persist(merged)
            _conversations.value = (_conversations.value.filterNot { it.id == merged.id } + merged).sortedWith(conversationOrder)
        }
        return merged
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
    ): Message {
        if (kind == MessageKind.System) return appendSystemMessage(conversationId, text)
        val conversation = _conversations.value.firstOrNull { it.id == conversationId }
            ?: throw ApiException("not_found", "会话不存在: $conversationId")
        val replyTo = replyToId?.let { id -> _messages.value.firstOrNull { it.id == id } }
        val clientMsgId = newId()
        val localId = "local-$clientMsgId"
        val latestAt = _messages.value.filter { it.conversationId == conversationId }.maxOfOrNull { it.createdAt } ?: 0L
        val timestamp = maxOf(now(), latestAt + 1)
        val profile = session.profile.value
        val message = Message(
            id = localId,
            conversationId = conversationId,
            senderId = conversation.impersonatorId ?: myId().ifBlank { senderId },
            senderName = if (conversation.impersonatorId != null) senderName else profile.nickname.ifBlank { senderName.ifBlank { "我" } },
            outgoing = true,
            kind = kind,
            text = text.trim(),
            attachments = attachments,
            replyToId = replyTo?.id,
            replySender = replyTo?.let { if (it.outgoing) "我" else it.senderName.ifBlank { "对方" } },
            replyPreview = replyTo?.let { messagePreview(it) },
            createdAt = timestamp,
            status = MessageStatus.Sending,
            autoReply = false,
            impersonation = conversation.impersonatorId != null,
            mentions = mentions,
            seq = 0L,
            clientMsgId = clientMsgId,
            errorMessage = null,
            retryable = true,
            source = if (conversation.impersonatorId != null) "impersonation" else "user",
        )
        locked {
            persist(message)
            replaceMessages(_messages.value + message)
            val updatedConversation = conversation.copy(
                lastMessagePreview = messagePreview(message),
                lastMessageAt = timestamp,
                updatedAt = timestamp,
            )
            persist(updatedConversation)
            replaceConversation(updatedConversation)
        }
        scope.launch { deliverMessage(localId) }
        return message
    }

    private suspend fun deliverMessage(localId: String) {
        outboxMutex.withLock {
            val initial = _messages.value.firstOrNull { it.id == localId } ?: return@withLock
            if (!initial.isLocalPending && initial.status == MessageStatus.Sent) return@withLock
            var updated = initial.copy(status = MessageStatus.Sending, errorMessage = null, retryable = true)
            locked { lockedPersistMessage(updated) }
            try {
                val conversation = _conversations.value.firstOrNull { it.id == updated.conversationId }
                if (updated.kind == MessageKind.Image || updated.kind == MessageKind.File || updated.kind == MessageKind.Voice) {
                    val isImage = updated.kind == MessageKind.Image || updated.attachments.any { it.isImage }
                    val purpose = if (isImage) "chat_image" else "chat_file"
                    val uploaded = updated.attachments.map { uploader.uploadAttachment(it, purpose) }
                    if (uploaded != updated.attachments) {
                        updated = updated.copy(attachments = uploaded)
                        locked { lockedPersistMessage(updated) }
                    }
                }
                val contentType = when (updated.kind) {
                    MessageKind.Image -> "image"
                    MessageKind.File, MessageKind.Voice -> "file"
                    else -> "text"
                }
                val attachmentIds = updated.attachments.mapNotNull { it.remoteId }
                val povPrefix = conversation?.takeIf { it.impersonatorId != null }?.let { "pov-${it.id}-" }
                val replyServerId = updated.replyToId?.takeIf { id ->
                    !id.startsWith("local-") && _messages.value.any { it.id == id && !it.isLocalPending }
                }?.let { id ->
                    if (povPrefix != null && id.startsWith(povPrefix)) id.removePrefix(povPrefix) else id
                }
                val content = when {
                    updated.kind == MessageKind.Text -> updated.text
                    updated.text.isNotBlank() -> updated.text
                    else -> null
                }
                val remoteRaw = if (conversation?.impersonatorId != null) {
                    val serverConvId = conversation.povServerId
                        ?: throw ApiException("not_found", "会话尚未同步，请稍后重试")
                    api.impersonate(
                        contactId = conversation.impersonatorId,
                        clientMsgId = updated.clientMsgId ?: newId(),
                        conversationId = serverConvId,
                        contentType = contentType,
                        content = content,
                        attachmentIds = attachmentIds,
                        replyToMessageId = replyServerId,
                    )
                } else {
                    api.sendMessage(
                        conversationId = updated.conversationId,
                        clientMsgId = updated.clientMsgId ?: newId(),
                        contentType = contentType,
                        content = content,
                        attachmentIds = attachmentIds,
                        replyToMessageId = replyServerId,
                        mentions = updated.mentions,
                    )
                }
                val localById = updated.attachments.mapNotNull { a -> a.remoteId?.let { it to a } }.toMap()
                val mergedAttachments = remoteRaw.attachments.map { ra ->
                    val la = localById[ra.remoteId]
                    if (la != null) ra.copy(id = la.id, path = la.path, name = la.name.ifBlank { ra.name }) else ra
                }
                val mergedRemote = if (conversation?.impersonatorId != null) {
                    val remoteId = if (povPrefix != null && !remoteRaw.id.startsWith(povPrefix)) povPrefix + remoteRaw.id else remoteRaw.id
                    remoteRaw.copy(
                        id = remoteId,
                        conversationId = conversation.id,
                        outgoing = true,
                        senderId = conversation.impersonatorId,
                        senderName = updated.senderName.ifBlank { remoteRaw.senderName },
                        attachments = mergedAttachments,
                        replyToId = updated.replyToId,
                        replySender = updated.replySender,
                        replyPreview = updated.replyPreview,
                        mentions = emptyList(),
                        status = MessageStatus.Sent,
                        source = "impersonation",
                        impersonation = true,
                        autoReply = false,
                        clientMsgId = updated.clientMsgId,
                    )
                } else {
                    remoteRaw.copy(
                        attachments = mergedAttachments,
                        replyToId = updated.replyToId,
                        replySender = updated.replySender,
                        replyPreview = updated.replyPreview,
                        mentions = if (remoteRaw.mentions.isEmpty()) updated.mentions else remoteRaw.mentions,
                        status = MessageStatus.Sent,
                    )
                }
                locked {
                    store.delete(ZakDatabase.MESSAGES, localId)
                    val duplicates = _messages.value.filter {
                        it.clientMsgId != null && it.clientMsgId == updated.clientMsgId && it.id != mergedRemote.id
                    }
                    duplicates.forEach { store.delete(ZakDatabase.MESSAGES, it.id) }
                    persist(mergedRemote)
                    val next = _messages.value.filterNot {
                        it.id == localId || it.id == mergedRemote.id || (it.clientMsgId != null && it.clientMsgId == updated.clientMsgId)
                    } + mergedRemote
                    replaceMessages(next)
                    updateConversationPreviewLocked(updated.conversationId, _messages.value.lastOrNull { it.conversationId == updated.conversationId })
                }
            } catch (e: ApiException) {
                locked {
                    lockedPersistMessage(
                        updated.copy(
                            id = localId,
                            status = MessageStatus.Failed,
                            errorMessage = e.userMessage(),
                            retryable = e.retryable,
                        ),
                    )
                }
            } catch (e: Throwable) {
                locked {
                    lockedPersistMessage(
                        updated.copy(
                            id = localId,
                            status = MessageStatus.Failed,
                            errorMessage = e.message?.ifBlank { "发送失败" } ?: "发送失败",
                            retryable = true,
                        ),
                    )
                }
            }
        }
    }

    override suspend fun retryMessage(messageId: String) {
        val msg = _messages.value.firstOrNull { it.id == messageId } ?: return
        if (!msg.isLocalPending || !msg.outgoing) return
        locked { lockedPersistMessage(msg.copy(status = MessageStatus.Sending, errorMessage = null, retryable = true)) }
        scope.launch { deliverMessage(messageId) }
    }

    override suspend fun processOutbox() {
        val pending = _messages.value.filter {
            it.outgoing && it.isLocalPending && (it.status == MessageStatus.Sending || (it.status == MessageStatus.Failed && it.retryable))
        }.sortedWith(messageOrder)
        for (msg in pending) {
            deliverMessage(msg.id)
        }
    }

    override suspend fun appendSystemMessage(conversationId: String, text: String): Message {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId }
            ?: throw ApiException("not_found", "会话不存在: $conversationId")
        val timestamp = maxOf(now(), (_messages.value.filter { it.conversationId == conversationId }.maxOfOrNull { it.createdAt } ?: 0L) + 1)
        val message = Message(
            id = "local-sys-${newId()}",
            conversationId = conversationId,
            senderId = "system",
            outgoing = false,
            kind = MessageKind.System,
            text = text,
            createdAt = timestamp,
            status = MessageStatus.Sent,
            source = "system",
        )
        locked {
            persist(message)
            replaceMessages(_messages.value + message)
            val updated = conversation.copy(
                lastMessagePreview = messagePreview(message),
                lastMessageAt = timestamp,
                updatedAt = timestamp,
            )
            persist(updated)
            replaceConversation(updated)
        }
        return message
    }

    override suspend fun recallMessage(messageId: String) {
        val message = _messages.value.firstOrNull { it.id == messageId } ?: return
        if (message.isLocalPending) {
            locked {
                store.delete(ZakDatabase.MESSAGES, messageId)
                replaceMessages(_messages.value.filterNot { it.id == messageId })
                updateConversationPreviewLocked(message.conversationId, _messages.value.lastOrNull { it.conversationId == message.conversationId })
            }
            return
        }
        if (message.deleted) return
        val optimistic = message.copy(
            kind = MessageKind.System,
            text = if (message.outgoing) "你撤回了一条消息" else "对方撤回了一条消息",
            attachments = emptyList(),
            deleted = true,
            deleteKind = "recall",
            deletedBy = myId().ifBlank { null },
        )
        locked {
            lockedPersistMessage(optimistic)
            updateConversationPreviewLocked(message.conversationId, _messages.value.lastOrNull { it.conversationId == message.conversationId })
        }
        try {
            val recallConvId = serverConversationId(message.conversationId)
            val recallMsgId = serverMessageId(message)
            val rawRemote = try {
                api.recallMessage(recallConvId, recallMsgId)
            } catch (e: ApiException) {
                if (recallConvId != message.conversationId || recallMsgId != message.id) {
                    api.recallMessage(message.conversationId, message.id)
                } else {
                    throw e
                }
            }
            val remote = mapPovRemoteMessage(rawRemote, message)
            locked {
                val merged = remote.copy(
                    text = if (remote.deleted && remote.deleteKind != "delete") optimistic.text else remote.text,
                    deleted = remote.deleted,
                    deleteKind = remote.deleteKind ?: if (remote.deleted) "recall" else null,
                    attachments = if (remote.deleted) emptyList() else remote.attachments,
                )
                lockedPersistMessage(merged)
                updateConversationPreviewLocked(message.conversationId, _messages.value.lastOrNull { it.conversationId == message.conversationId })
            }
        } catch (e: Throwable) {
            locked {
                lockedPersistMessage(message)
                updateConversationPreviewLocked(message.conversationId, _messages.value.lastOrNull { it.conversationId == message.conversationId })
            }
            throw e
        }
    }

    override suspend fun deleteMessage(messageId: String) {
        val message = _messages.value.firstOrNull { it.id == messageId } ?: return
        if (message.isLocalPending) {
            locked {
                store.delete(ZakDatabase.MESSAGES, messageId)
                replaceMessages(_messages.value.filterNot { it.id == messageId })
                updateConversationPreviewLocked(message.conversationId, _messages.value.lastOrNull { it.conversationId == message.conversationId })
            }
            return
        }
        val optimistic = message.copy(
            kind = MessageKind.System,
            text = "消息已删除",
            attachments = emptyList(),
            deleted = true,
            deleteKind = "delete",
            deletedBy = myId().ifBlank { null },
        )
        locked {
            lockedPersistMessage(optimistic)
            updateConversationPreviewLocked(message.conversationId, _messages.value.lastOrNull { it.conversationId == message.conversationId })
        }
        try {
            val targetConvId = serverConversationId(message.conversationId)
            val targetMsgId = serverMessageId(message)
            val remote = try {
                api.deleteMessage(targetConvId, targetMsgId)
            } catch (e: ApiException) {
                // 旧服务端尚未提供独立删除接口时，自己的消息回退到服务端撤回，保证双方与多端同步
                if (message.outgoing && (e.httpStatus == 404 || e.httpStatus == 405 || e.code == "not_found")) {
                    api.recallMessage(targetConvId, targetMsgId)
                } else {
                    throw e
                }
            }
            locked {
                val merged = if (remote != null) {
                    mapPovRemoteMessage(remote, message).copy(
                        text = "消息已删除",
                        kind = MessageKind.System,
                        deleted = true,
                        deleteKind = remote.deleteKind ?: "delete",
                        attachments = emptyList(),
                    )
                } else {
                    optimistic
                }
                lockedPersistMessage(merged)
                updateConversationPreviewLocked(message.conversationId, _messages.value.lastOrNull { it.conversationId == message.conversationId })
            }
        } catch (e: Throwable) {
            locked {
                lockedPersistMessage(message)
                updateConversationPreviewLocked(message.conversationId, _messages.value.lastOrNull { it.conversationId == message.conversationId })
            }
            throw e
        }
    }

    override suspend fun deleteConversation(conversationId: String) {
        runCatching { api.clearConversation(conversationId) }
        locked {
            val hidden = hiddenMap()
            hidden[conversationId] = now()
            saveHidden(hidden)
            store.delete(ZakDatabase.CONVERSATIONS, conversationId)
            val removed = _messages.value.filter { it.conversationId == conversationId }
            removed.forEach { store.delete(ZakDatabase.MESSAGES, it.id) }
            _conversations.value = _conversations.value.filterNot { it.id == conversationId }
            replaceMessages(_messages.value.filterNot { it.conversationId == conversationId })
        }
    }

    override suspend fun setPinned(conversationId: String, pinned: Boolean) {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return
        val optimistic = conversation.copy(pinned = pinned, updatedAt = now())
        locked { persist(optimistic); replaceConversation(optimistic) }
        if (conversation.impersonatorId != null) return
        runCatching {
            val remote = api.updateConversation(conversationId, isPinned = pinned, isMuted = null)
            locked {
                val merged = remote.copy(draft = optimistic.draft, title = remote.title.ifBlank { optimistic.title })
                persist(merged)
                replaceConversation(merged)
            }
        }.onFailure {
            locked { persist(conversation); replaceConversation(conversation) }
        }
    }

    override suspend fun setMuted(conversationId: String, muted: Boolean) {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return
        val optimistic = conversation.copy(muted = muted, updatedAt = now())
        locked { persist(optimistic); replaceConversation(optimistic) }
        if (conversation.impersonatorId != null) return
        runCatching {
            val remote = api.updateConversation(conversationId, isPinned = null, isMuted = muted)
            locked {
                val merged = remote.copy(draft = optimistic.draft, title = remote.title.ifBlank { optimistic.title })
                persist(merged)
                replaceConversation(merged)
            }
        }.onFailure {
            locked { persist(conversation); replaceConversation(conversation) }
        }
    }

    override suspend fun markRead(conversationId: String) {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return
        val maxSeq = _messages.value.filter { it.conversationId == conversationId }.maxOfOrNull { it.seq } ?: 0L
        if (conversation.unreadCount > 0) {
            locked {
                val updated = conversation.copy(unreadCount = 0)
                persist(updated)
                replaceConversation(updated)
            }
        }
        val serverId = conversation.povServerId ?: conversationId
        if (maxSeq > 0) runCatching { api.markRead(serverId, maxSeq) }
    }

    override suspend fun setDraft(conversationId: String, draft: String) {
        locked {
            val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
            if (conversation.draft == draft) return@locked
            val updated = conversation.copy(draft = draft.take(2000))
            persist(updated)
            replaceConversation(updated)
        }
    }

    override suspend fun updateConversationMeta(conversationId: String, title: String?, avatarPath: String?) {
        locked {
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
    }

    override suspend fun pullConversations(): Result<Unit> = runCatching {
        val remote = api.fetchConversations()
        locked { applyRemoteConversationsLocked(remote) }
    }

    override suspend fun applyBootstrapConversations(list: List<Conversation>, friendIds: Set<String>) {
        locked { applyRemoteConversationsLocked(list) }
    }

    override suspend fun pullMessages(conversationId: String, limit: Int): Result<Unit> = runCatching {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId }
        if (conversation?.impersonatorId != null) {
            val serverId = conversation.povServerId ?: return@runCatching
            // 群聊视角：创建者本身是群成员，可直接拉取群消息；当前账号自己的私聊视角也可拉取。
            // 虚拟联系人↔好友的直达会话创建者不是成员，通过代发接口写入，不能直接拉取。
            val canPull = conversation.kind == ConversationKind.Group || conversation.peerId == myId()
            if (!canPull) return@runCatching
            val page = api.fetchMessages(serverId, limit = limit)
            upsertRemoteMessages(conversationId, page.items)
            return@runCatching
        }
        val page = api.fetchMessages(conversationId, limit = limit)
        upsertRemoteMessages(conversationId, page.items)
    }

    private fun serverConversationId(conversationId: String): String =
        _conversations.value.firstOrNull { it.id == conversationId }?.povServerId ?: conversationId

    private fun serverMessageId(message: Message): String {
        val conv = _conversations.value.firstOrNull { it.id == message.conversationId }
        val prefix = conv?.takeIf { it.impersonatorId != null }?.let { "pov-${it.id}-" }
        return if (prefix != null && message.id.startsWith(prefix)) message.id.removePrefix(prefix) else message.id
    }

    private fun mapPovRemoteMessage(remote: Message, original: Message): Message {
        val conv = _conversations.value.firstOrNull { it.id == original.conversationId } ?: return remote
        if (conv.impersonatorId == null) return remote
        val prefix = "pov-${conv.id}-"
        return remote.copy(
            id = if (remote.id.startsWith(prefix)) remote.id else prefix + remote.id,
            conversationId = conv.id,
            outgoing = original.outgoing,
            senderId = original.senderId,
            senderName = remote.senderName.ifBlank { original.senderName },
            source = original.source,
            impersonation = original.impersonation,
        )
    }

    private suspend fun upsertRemoteMessages(conversationId: String, remoteMessages: List<Message>) {
        if (remoteMessages.isEmpty()) return
        locked {
            val current = _messages.value
            val localPaths = HashMap<String, String>()
            current.forEach { m ->
                m.attachments.forEach { a ->
                    val rid = a.remoteId
                    if (rid != null && a.path.isNotBlank() && !a.path.startsWith("http")) localPaths[rid] = a.path
                }
            }
            val localByClient = current.filter { it.conversationId == conversationId && it.isLocalPending && it.clientMsgId != null }
                .associateBy { it.clientMsgId }
            val byId = current.associateBy { it.id }.toMutableMap()
            val removedIds = HashSet<String>()
            val newMessages = ArrayList<Message>()
            val sortedRemote = remoteMessages
                .filter {
                    it.conversationId == conversationId || it.conversationId.isBlank() ||
                        it.conversationId == _conversations.value.firstOrNull { c -> c.id == conversationId }?.povServerId
                }
                .sortedWith(compareBy<Message> { it.seq }.thenBy { it.createdAt })
            sortedRemote.forEach { raw ->
                val localOptimistic = raw.clientMsgId?.let { localByClient[it] }
                localOptimistic?.let { opt ->
                    opt.attachments.forEach { a ->
                        val rid = a.remoteId
                        if (rid != null && a.path.isNotBlank() && !a.path.startsWith("http")) localPaths[rid] = a.path
                    }
                    removedIds += opt.id
                }
                val mergedAttachments = raw.attachments.map { a ->
                    val rid = a.remoteId
                    val localPath = rid?.let { localPaths[it] }
                    if (localPath != null) a.copy(path = localPath) else a
                }
                // 只有代发（POV）会话才给远端消息 id 加 pov- 前缀，避免普通私聊/群聊同步出重复消息
                val povConversation = _conversations.value.firstOrNull { it.id == conversationId }
                    ?.takeIf { it.impersonatorId != null }
                val povSelfId = povConversation?.impersonatorId
                val povPrefix = povConversation?.let { "pov-${it.id}-" }
                val localMsgId = if (povPrefix != null && !raw.id.startsWith(povPrefix)) povPrefix + raw.id else raw.id
                if (povPrefix == null) {
                    // 自愈旧版本按普通会话误加 pov- 前缀留下的重复记录
                    val legacyId = "pov-${conversationId}-${raw.id}"
                    if (byId.containsKey(legacyId)) removedIds += legacyId
                }
                var msg = raw.copy(
                    id = localMsgId,
                    conversationId = conversationId,
                    attachments = mergedAttachments,
                    outgoing = if (povSelfId != null) raw.senderId == povSelfId
                    else raw.outgoing || (raw.senderId == myId() && raw.source == "user"),
                )
                val rawReplyId = msg.replyToId
                val localReplyId = if (rawReplyId != null && povPrefix != null && !rawReplyId.startsWith(povPrefix)) {
                    povPrefix + rawReplyId
                } else {
                    rawReplyId
                }
                if (localReplyId != null) {
                    val target = byId[localReplyId] ?: newMessages.firstOrNull { it.id == localReplyId }
                    if (target != null) {
                        msg = msg.copy(
                            replyToId = localReplyId,
                            replySender = if (target.outgoing) "我" else target.senderName.ifBlank { "对方" },
                            replyPreview = messagePreview(target),
                        )
                    } else if (localReplyId != msg.replyToId) {
                        msg = msg.copy(replyToId = localReplyId)
                    }
                }
                byId[msg.id] = msg
                newMessages += msg
            }
            val newIds = newMessages.map { it.id }.toSet()
            val merged = current.filterNot { it.id in removedIds || it.id in newIds } + newMessages
            removedIds.forEach { store.delete(ZakDatabase.MESSAGES, it) }
            newMessages.forEach { persist(it) }
            replaceMessages(merged)
            val last = newMessages.maxWithOrNull(messageOrder) ?: _messages.value.lastOrNull { it.conversationId == conversationId }
            if (last != null) updateConversationPreviewLocked(conversationId, last)
        }
    }

    override suspend fun upsertRemoteMessage(message: Message) {
        upsertRemoteMessages(message.conversationId, listOf(message))
    }

    override suspend fun refresh(): Result<Unit> = runCatching {
        pullConversations().getOrThrow()
        val ids = _conversations.value.map { it.id }
        ids.forEach { id -> runCatching { pullMessages(id, 50) } }
    }

    override fun reload() {
        _conversations.value = loadConversations()
        _messages.value = loadMessages()
    }

    companion object {
        private const val KEY_HIDDEN_CONVERSATIONS = "hidden_conversations"
    }
}

// ------------------------------------------------------------------ Contacts

class LocalContactRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val session: SessionStore,
    private val ownedVirtualIdsProvider: () -> Set<String>,
) : ContactRepository {
    private val mutex = Mutex()
    private val _contacts = MutableStateFlow(loadContacts())
    private val _requests = MutableStateFlow(loadRequests())
    override val contacts: StateFlow<List<Contact>> = _contacts.asStateFlow()
    override val requests: StateFlow<List<FriendRequest>> = _requests.asStateFlow()

    private fun myId(): String = session.currentUserId().orEmpty()

    private fun loadContacts(): List<Contact> =
        store.loadAll(ZakDatabase.CONTACTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toContact() }.getOrNull() }
            .sortedBy { it.name.lowercase() }

    private fun loadRequests(): List<FriendRequest> =
        store.loadAll(ZakDatabase.FRIEND_REQUESTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toFriendRequest() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(contact: Contact) = store.put(ZakDatabase.CONTACTS, contact.id, contact.toJson().toString())
    private fun persist(request: FriendRequest) = store.put(ZakDatabase.FRIEND_REQUESTS, request.id, request.toJson().toString())

    private fun applyFriendsLocked(friends: List<FriendItem>) {
        val owned = ownedVirtualIdsProvider()
        val existing = _contacts.value.associateBy { it.id }
        val next = ArrayList<Contact>()
        friends.forEach { item ->
            if (item.isVirtual && item.user.id in owned) return@forEach
            val remote = friendItemToContact(item)
            val local = existing[remote.id]
            val merged = remote.copy(
                note = local?.note.orEmpty(),
                avatarPath = local?.avatarPath?.takeIf { it.startsWith("/") } ?: remote.avatarPath,
                createdAt = remote.createdAt.takeIf { it > 0 } ?: (local?.createdAt ?: 0L),
            )
            persist(merged)
            next += merged
        }
        val nextIds = next.map { it.id }.toSet()
        existing.keys.filter { it !in nextIds }.forEach { id ->
            store.delete(ZakDatabase.CONTACTS, id)
        }
        _contacts.value = next.sortedBy { it.name.lowercase() }
    }

    override suspend fun applyBootstrapFriends(friends: List<FriendItem>) {
        locked { applyFriendsLocked(friends) }
    }

    override suspend fun refresh(): Result<Unit> = runCatching {
        val friends = api.fetchFriends()
        locked { applyFriendsLocked(friends) }
        runCatching { refreshRequests() }
    }

    override suspend fun refreshRequests(): Result<Unit> = runCatching {
        val incoming = api.fetchFriendRequests("incoming", "pending")
        val outgoing = api.fetchFriendRequests("outgoing", "pending")
        val mapped = (incoming + outgoing).map { friendshipToRequest(it, myId()) }
        locked {
            val current = _requests.value
            val keepHistory = current.filter { it.status != FriendRequestStatus.Pending && it.autoApproved && it.id.startsWith("existing-") }
            val next = (mapped + keepHistory).distinctBy { it.id }.sortedByDescending { it.createdAt }
            val nextIds = next.map { it.id }.toSet()
            current.filter { it.id !in nextIds }.forEach { store.delete(ZakDatabase.FRIEND_REQUESTS, it.id) }
            next.forEach { persist(it) }
            _requests.value = next
        }
    }

    private suspend fun resolveTargetUserId(input: String): Pair<String?, String?> {
        if (UUID_PATTERN.matches(input)) return input to null
        if (RAIN_ID_PATTERN.matches(input.lowercase())) {
            val byZakId = runCatching { api.fetchUserByZakId(input.lowercase()) }.getOrNull()
            if (byZakId != null) return byZakId.summary.id to null
        }
        val found = runCatching { api.searchUsers(input) }.getOrNull().orEmpty()
        val exact = found.firstOrNull {
            it.summary.zakId.equals(input, ignoreCase = true) ||
                it.summary.displayName.equals(input, ignoreCase = true) ||
                it.summary.id == input
        } ?: found.firstOrNull()
        if (exact != null) return exact.summary.id to null
        throw ApiException("not_found", "未找到用户：$input")
    }

    override suspend fun sendFriendRequest(name: String, note: String): Pair<FriendRequest, Contact?> {
        val clean = name.trim()
        val (userId, zakId) = resolveTargetUserId(clean)
        try {
            val friendship = api.createFriendRequest(userId = userId, zakId = zakId, message = note.trim().takeIf { it.isNotEmpty() })
            val request = friendshipToRequest(friendship, myId())
            val other = friendship.other(myId())
            var newContact: Contact? = null
            locked {
                persist(request)
                _requests.value = (_requests.value.filterNot { it.id == request.id } + request).sortedByDescending { it.createdAt }
            }
            if (friendship.status == "accepted" || friendship.autoAccepted) {
                runCatching { refresh() }
                newContact = _contacts.value.firstOrNull { it.id == other.id }
                if (newContact == null && !other.isVirtual) {
                    val created = Contact(
                        id = other.id,
                        name = other.displayName.ifBlank { other.zakId },
                        bio = other.bio,
                        avatarPath = other.avatarUrl,
                        createdAt = now(),
                        updatedAt = now(),
                        zakId = other.zakId,
                        isVirtual = other.isVirtual,
                    )
                    locked {
                        persist(created)
                        _contacts.value = (_contacts.value + created).sortedBy { it.name.lowercase() }
                    }
                    newContact = created
                }
            }
            return request to newContact
        } catch (e: ApiException) {
            if (e.code == "already_friends") {
                runCatching { refresh() }
                val existing = _contacts.value.firstOrNull {
                    it.id == clean || it.zakId.equals(clean, ignoreCase = true) || it.name.equals(clean, ignoreCase = true)
                }
                if (existing != null) {
                    val req = FriendRequest(
                        id = "existing-${existing.id}",
                        name = existing.name,
                        note = note,
                        status = FriendRequestStatus.Accepted,
                        autoApproved = true,
                        contactId = existing.id,
                        createdAt = now(),
                        outgoing = true,
                        userId = existing.id,
                    )
                    return req to existing
                }
            }
            throw e
        }
    }

    override suspend fun acceptRequest(requestId: String) {
        val accepted = api.acceptFriendRequest(requestId)
        val other = accepted.other(myId())
        if (other.id.isNotBlank()) {
            val contact = Contact(
                id = other.id,
                name = other.displayName.ifBlank { other.zakId },
                bio = other.bio,
                avatarPath = other.avatarUrl,
                createdAt = now(),
                updatedAt = now(),
                zakId = other.zakId,
                isVirtual = other.isVirtual,
            )
            locked {
                persist(contact)
                _contacts.value = (_contacts.value.filterNot { it.id == contact.id } + contact).sortedBy { it.name.lowercase() }
            }
        }
        runCatching { refresh() }
        runCatching { refreshRequests() }
    }

    override suspend fun rejectRequest(requestId: String) {
        api.rejectFriendRequest(requestId)
        runCatching { refreshRequests() }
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
        persist(contact)
        _contacts.value = (_contacts.value + contact).sortedBy { it.name.lowercase() }
        contact
    }

    override suspend fun removeContact(contactId: String) {
        api.deleteFriend(contactId)
        locked {
            store.delete(ZakDatabase.CONTACTS, contactId)
            _contacts.value = _contacts.value.filterNot { it.id == contactId }
        }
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
        persist(updated)
        _contacts.value = _contacts.value.map { if (it.id == updated.id) updated else it }.sortedBy { it.name.lowercase() }
        updated
    }

    override fun reload() {
        _contacts.value = loadContacts()
        _requests.value = loadRequests()
    }

    companion object {
        private val UUID_PATTERN = Regex("^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$")
        private val RAIN_ID_PATTERN = Regex("^[a-z0-9_]{4,24}$")
    }
}

// ------------------------------------------------------------------ Groups

class LocalGroupRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val session: SessionStore,
) : GroupRepository {
    private val mutex = Mutex()
    private val _groups = MutableStateFlow(loadGroups())
    override val groups: StateFlow<List<Group>> = _groups.asStateFlow()

    private fun myId(): String = session.currentUserId().orEmpty()

    private fun loadGroups(): List<Group> =
        store.loadAll(ZakDatabase.GROUPS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toGroup() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(group: Group) = store.put(ZakDatabase.GROUPS, group.id, group.toJson().toString())

    private suspend fun withMembers(group: Group, fallback: Group? = null): Group {
        val members = runCatching { api.fetchGroupMembers(group.id) }.getOrNull()
        val self = myId()
        val others = members?.filter { it.id != self } ?: fallback?.memberProfiles.orEmpty()
        val role = members?.firstOrNull { it.id == self }?.role ?: group.myRole
        val admins = others.filter { it.role == "admin" }.map { it.id }
        return group.copy(
            ownerId = if (group.ownerId == self) ME_ID else group.ownerId,
            memberIds = others.map { it.id } + ME_ID,
            memberProfiles = others,
            adminIds = if (role == "admin") admins + ME_ID else admins,
            myRole = role,
        )
    }

    override suspend fun createGroup(name: String, announcement: String, memberIds: List<String>): Group {
        var group = api.createGroup(name.trim(), memberIds.distinct())
        if (announcement.isNotBlank()) {
            group = runCatching { api.updateGroup(group.id, announcement = announcement.trim()) }.getOrDefault(group)
        }
        val filled = withMembers(group)
        locked {
            persist(filled)
            _groups.value = (_groups.value.filterNot { it.id == filled.id } + filled).sortedByDescending { it.createdAt }
        }
        return filled
    }

    override suspend fun updateGroup(groupId: String, name: String?, announcement: String?): Group? {
        val current = _groups.value.firstOrNull { it.id == groupId } ?: return null
        val remote = api.updateGroup(
            groupId,
            name = name?.trim()?.takeIf { it.isNotEmpty() },
            announcement = announcement?.trim(),
        )
        val updated = remote.copy(
            ownerId = current.ownerId,
            adminIds = current.adminIds,
            memberIds = current.memberIds,
            memberProfiles = current.memberProfiles,
            conversationId = remote.conversationId.ifBlank { current.conversationId },
        )
        locked {
            persist(updated)
            _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        }
        return updated
    }

    override suspend fun addMembers(groupId: String, memberIds: List<String>) {
        api.addGroupMembers(groupId, memberIds.distinct())
        val current = _groups.value.firstOrNull { it.id == groupId } ?: return
        val updated = withMembers(current, current)
        locked {
            persist(updated)
            _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        }
    }

    override suspend fun removeMember(groupId: String, memberId: String) {
        api.removeGroupMember(groupId, memberId)
        val current = _groups.value.firstOrNull { it.id == groupId } ?: return
        val updated = current.copy(
            memberIds = current.memberIds.filterNot { it == memberId },
            memberProfiles = current.memberProfiles.filterNot { it.id == memberId },
            adminIds = current.adminIds - memberId,
        )
        locked {
            persist(updated)
            _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        }
    }

    private suspend fun changeRole(groupId: String, memberId: String, role: String): Group? {
        val current = _groups.value.firstOrNull { it.id == groupId } ?: return null
        api.setGroupMemberRole(groupId, memberId, role)
        val updated = withMembers(api.fetchGroup(groupId), current)
        locked {
            persist(updated)
            _groups.value = _groups.value.map { if (it.id == groupId) updated else it }
        }
        return updated
    }

    override suspend fun setAdmin(groupId: String, memberId: String, isAdmin: Boolean): Group? =
        changeRole(groupId, memberId, if (isAdmin) "admin" else "member")

    override suspend fun transferOwner(groupId: String, newOwnerId: String): Group? =
        changeRole(groupId, newOwnerId, "owner")

    override suspend fun leaveGroup(groupId: String) {
        api.leaveGroup(groupId)
        locked {
            store.delete(ZakDatabase.GROUPS, groupId)
            _groups.value = _groups.value.filterNot { it.id == groupId }
        }
    }

    override suspend fun dissolveGroup(groupId: String): Group? {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return null
        api.deleteGroup(groupId)
        val updated = group.copy(dissolved = true, updatedAt = now())
        locked {
            persist(updated)
            _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        }
        return updated
    }

    override suspend fun refresh(): Result<Unit> = runCatching {
        val remote = api.fetchGroups()
        val existing = _groups.value.associateBy { it.id }
        val next = remote.map { g -> withMembers(g, existing[g.id]) }
        locked {
            next.forEach { persist(it) }
            val ids = next.map { it.id }.toSet()
            existing.keys.filter { it !in ids }.forEach { store.delete(ZakDatabase.GROUPS, it) }
            _groups.value = next.sortedByDescending { it.createdAt }
        }
    }

    override fun reload() {
        _groups.value = loadGroups()
    }
}

// ------------------------------------------------------------------ Moments

class LocalMomentRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val uploader: MediaUploader,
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

    override suspend fun publish(text: String, images: List<Attachment>, location: String?, visibility: String): Moment {
        val uploaded = images.map { uploader.uploadAttachment(it, purpose = "moment_image", maxDimension = 1600) }
        val media = uploaded.mapNotNull { att ->
            val remoteId = att.remoteId ?: return@mapNotNull null
            MomentMediaInput(remoteId, att.width.takeIf { it > 0 }, att.height.takeIf { it > 0 })
        }
        val content = text.trim().takeIf { it.isNotEmpty() }
        if (content == null && media.isEmpty()) {
            throw ApiException("validation_error", "请输入文字或选择图片")
        }
        val remote = api.createMoment(content = content, media = media, visibility = visibility)
        val localByRemote = uploaded.mapNotNull { a -> a.remoteId?.let { it to a } }.toMap()
        val merged = remote.copy(
            images = remote.images.map { img ->
                val local = localByRemote[img.remoteId]
                if (local != null) img.copy(id = local.id, path = local.path, name = local.name, width = local.width, height = local.height) else img
            },
        )
        locked {
            persist(merged)
            _moments.value = (listOf(merged) + _moments.value.filterNot { it.id == merged.id }).sortedByDescending { it.createdAt }
        }
        return merged
    }

    override suspend fun refresh(): Result<Unit> = runCatching {
        val feed = api.fetchMomentsFeed()
        val existing = _moments.value.associateBy { it.id }
        val next = ArrayList<Moment>()
        feed.forEach { raw ->
            val comments = runCatching { api.fetchMomentComments(raw.id) }.getOrDefault(existing[raw.id]?.comments.orEmpty())
            val local = existing[raw.id]
            val localImgs = local?.images?.filter { it.remoteId != null && it.path.isNotBlank() && !it.path.startsWith("http") }
                ?.associateBy { it.remoteId } ?: emptyMap()
            val merged = raw.copy(
                comments = comments,
                images = raw.images.map { img -> localImgs[img.remoteId]?.let { loc -> img.copy(id = loc.id, path = loc.path, name = loc.name) } ?: img },
                commentCount = maxOf(raw.commentCount, comments.size),
            )
            next += merged
        }
        locked {
            next.forEach { persist(it) }
            val ids = next.map { it.id }.toSet()
            existing.keys.filter { it !in ids }.forEach { store.delete(ZakDatabase.MOMENTS, it) }
            _moments.value = next.sortedByDescending { it.createdAt }
        }
    }

    override suspend fun toggleLike(momentId: String) {
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return
        val result = api.likeMoment(momentId, !moment.likedByMe)
        val updated = moment.copy(likedByMe = result.likedByMe, likeCount = result.likeCount)
        locked {
            persist(updated)
            _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
        }
    }

    override suspend fun addComment(momentId: String, text: String, replyToName: String?): MomentComment? {
        val body = text.trim()
        if (body.isEmpty()) return null
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return null
        val replyToComment = replyToName?.let { name -> moment.comments.lastOrNull { it.authorName == name } }
        val remote = api.createMomentComment(momentId, body, replyToComment?.id)
        val comment = remote.copy(replyToName = replyToName)
        val updated = moment.copy(
            comments = moment.comments + comment,
            commentCount = maxOf(moment.commentCount + 1, moment.comments.size + 1),
        )
        locked {
            persist(updated)
            _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
        }
        return comment
    }

    override suspend fun deleteComment(momentId: String, commentId: String) {
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return
        api.deleteMomentComment(momentId, commentId)
        val updated = moment.copy(
            comments = moment.comments.filterNot { it.id == commentId },
            commentCount = (moment.commentCount - 1).coerceAtLeast(0),
        )
        locked {
            persist(updated)
            _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
        }
    }

    override suspend fun deleteMoment(momentId: String) {
        api.deleteMoment(momentId)
        locked {
            store.delete(ZakDatabase.MOMENTS, momentId)
            _moments.value = _moments.value.filterNot { it.id == momentId }
        }
    }

    override fun reload() {
        _moments.value = loadMoments()
    }
}

// ------------------------------------------------------------------ Virtual contacts

class LocalVirtualContactRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val session: SessionStore,
    private val uploader: MediaUploader,
    private val scope: CoroutineScope,
) : VirtualContactRepository {
    private val mutex = Mutex()
    private val _virtualContacts = MutableStateFlow(loadContacts())
    private val _memories = MutableStateFlow(loadMemories())
    private val _logs = MutableStateFlow(loadLogs())
    private val _policies = MutableStateFlow<Map<String, VirtualPolicies>>(emptyMap())
    private val _distillations = MutableStateFlow<Map<String, List<Distillation>>>(emptyMap())
    override val virtualContacts: StateFlow<List<VirtualContact>> = _virtualContacts.asStateFlow()
    override val memories: StateFlow<List<VirtualMemory>> = _memories.asStateFlow()
    override val logs: StateFlow<List<VirtualLogEntry>> = _logs.asStateFlow()
    override val policies: StateFlow<Map<String, VirtualPolicies>> = _policies.asStateFlow()
    override val distillations: StateFlow<Map<String, List<Distillation>>> = _distillations.asStateFlow()

    /** 代发成功后把远端消息写入会话缓存（由 AppGraph 注入）。 */
    var onRemoteMessage: suspend (Message) -> Unit = {}
    /** 创建虚拟联系人后刷新好友/联系人列表（由 AppGraph 注入）。 */
    var onOwnedCreated: suspend (String) -> Unit = {}
    /** 更新/删除虚拟联系人后刷新好友列表（由 AppGraph 注入）。 */
    var onOwnedChanged: suspend () -> Unit = {}

    private fun prefsKey(id: String): String = "vc_local_$id"

    private fun loadPrefs(contact: VirtualContact): VirtualContact {
        val raw = store.kvGet(prefsKey(contact.id)) ?: return contact
        return runCatching {
            val o = JSONObject(raw)
            contact.copy(
                note = o.strAny("note", contact.note),
                replyStyle = runCatching { ReplyStyle.valueOf(o.strAny("replyStyle", contact.replyStyle.name)) }.getOrDefault(contact.replyStyle),
                impersonationEnabled = o.optBoolean("impersonationEnabled", contact.impersonationEnabled),
                passcodeSalt = o.strAny("passcodeSalt", contact.passcodeSalt),
                passcodeHash = o.strAny("passcodeHash", contact.passcodeHash),
            )
        }.getOrDefault(contact)
    }

    private fun savePrefs(contact: VirtualContact) {
        val o = JSONObject().apply {
            put("note", contact.note)
            put("replyStyle", contact.replyStyle.name)
            put("impersonationEnabled", contact.impersonationEnabled)
            put("passcodeSalt", contact.passcodeSalt)
            put("passcodeHash", contact.passcodeHash)
        }
        store.kvPut(prefsKey(contact.id), o.toString())
    }

    private fun loadContacts(): List<VirtualContact> =
        store.loadAll(ZakDatabase.VIRTUAL_CONTACTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toVirtualContact() }.getOrNull() }
            .map { loadPrefs(it) }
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

    private fun persist(contact: VirtualContact) =
        store.put(ZakDatabase.VIRTUAL_CONTACTS, contact.id, contact.toJson().toString())

    private fun mergeRemote(remote: VirtualContact): VirtualContact {
        val local = _virtualContacts.value.firstOrNull { it.id == remote.id }
        val merged = remote.copy(
            avatarPath = remote.avatarPath ?: local?.avatarPath?.takeIf { it.startsWith("/") },
            note = local?.note.orEmpty(),
            persona = remote.persona.ifBlank { local?.persona.orEmpty() },
            replyStyle = local?.replyStyle ?: ReplyStyle.Balanced,
            impersonationEnabled = local?.impersonationEnabled ?: false,
            autoAcceptFriends = local?.autoAcceptFriends ?: remote.autoAcceptFriends,
            passcodeSalt = local?.passcodeSalt.orEmpty(),
            passcodeHash = local?.passcodeHash.orEmpty(),
            distilledPersona = remote.distilledPersona.ifBlank { local?.distilledPersona.orEmpty() },
            isCreator = remote.isCreator || local?.isCreator == true,
        )
        return loadPrefs(merged)
    }

    private fun applyRemoteLocked(remoteList: List<VirtualContact>, prune: Boolean) {
        val existing = _virtualContacts.value.associateBy { it.id }
        val merged = remoteList.map { r ->
            val local = existing[r.id]
            loadPrefs(
                r.copy(
                    avatarPath = r.avatarPath ?: local?.avatarPath?.takeIf { it.startsWith("/") },
                    note = local?.note.orEmpty(),
                    persona = r.persona.ifBlank { local?.persona.orEmpty() },
                    replyStyle = local?.replyStyle ?: ReplyStyle.Balanced,
                    impersonationEnabled = local?.impersonationEnabled ?: false,
                    autoAcceptFriends = local?.autoAcceptFriends ?: r.autoAcceptFriends,
                    passcodeSalt = local?.passcodeSalt.orEmpty(),
                    passcodeHash = local?.passcodeHash.orEmpty(),
                    distilledPersona = r.distilledPersona.ifBlank { local?.distilledPersona.orEmpty() },
                    isCreator = r.isCreator || local?.isCreator == true,
                ),
            )
        }
        merged.forEach { persist(it) }
        if (prune) {
            val ids = merged.map { it.id }.toSet()
            existing.keys.filter { it !in ids }.forEach {
                store.delete(ZakDatabase.VIRTUAL_CONTACTS, it)
                store.kvDelete(prefsKey(it))
            }
        }
        _virtualContacts.value = (if (prune) merged else (_virtualContacts.value.filterNot { v -> merged.any { it.id == v.id } } + merged))
            .sortedByDescending { it.updatedAt }
    }

    override suspend fun refresh(): Result<Unit> = runCatching {
        val remote = api.fetchMyVirtualContacts()
        locked { applyRemoteLocked(remote, prune = true) }
    }

    override suspend fun refreshOne(virtualId: String): Result<Unit> = runCatching {
        val remote = api.fetchVirtualContact(virtualId)
        locked {
            val merged = mergeRemote(remote)
            if (merged.isCreator) {
                persist(merged)
                savePrefs(merged)
                _virtualContacts.value = (_virtualContacts.value.filterNot { it.id == merged.id } + merged).sortedByDescending { it.updatedAt }
            }
        }
    }

    override suspend fun applyBootstrap(list: List<VirtualContact>) {
        locked { applyRemoteLocked(list, prune = true) }
    }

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
    ): VirtualContact {
        val avatarAttachmentId = avatarPath?.takeIf { !it.startsWith("http") && File(it).exists() }?.let { uploader.uploadAvatar(it) }
        val cleanName = name.trim()
        val cleanBio = bio.trim()
        val cleanPersona = persona.trim().ifBlank { cleanBio.ifBlank { "我是$cleanName。" } }
        val remote = api.createVirtualContact(
            displayName = cleanName,
            persona = cleanPersona,
            bio = cleanBio,
            avatarAttachmentId = avatarAttachmentId,
            policy = PolicyValues(autoReply = autoReply, allowTools = allowTools, autoAcceptFriends = false),
        )
        val contact = remote.copy(
            avatarPath = avatarPath ?: remote.avatarPath,
            note = note.trim(),
            bio = cleanBio.ifBlank { remote.bio },
            replyStyle = replyStyle,
            impersonationEnabled = impersonationEnabled,
            passcodeSalt = passcodeSalt,
            passcodeHash = passcodeHash,
            isCreator = true,
        )
        locked {
            persist(contact)
            savePrefs(contact)
            _virtualContacts.value = (_virtualContacts.value.filterNot { it.id == contact.id } + contact).sortedByDescending { it.updatedAt }
            _policies.value = _policies.value + (contact.id to VirtualPolicies(contact.id, PolicyValues(contact.autoReply, contact.allowTools, contact.autoAcceptFriends)))
            appendLogLocked(contact.id, VirtualLogKind.Info, "创建联系人「${contact.name}」")
        }
        runCatching { onOwnedCreated(contact.id) }
        return contact
    }

    override suspend fun update(contact: VirtualContact): VirtualContact? {
        val current = _virtualContacts.value.firstOrNull { it.id == contact.id } ?: return null
        var latest = current
        val avatarChanged = contact.avatarPath != current.avatarPath && !contact.avatarPath.isNullOrBlank() &&
            !contact.avatarPath.startsWith("http") && File(contact.avatarPath).exists()
        val avatarAttachmentId = if (avatarChanged) uploader.uploadAvatar(contact.avatarPath!!) else null
        val profileChanged = contact.name != current.name || contact.bio != current.bio ||
            contact.persona != current.persona || avatarAttachmentId != null
        if (profileChanged) {
            val remote = api.updateVirtualContact(
                contactId = contact.id,
                displayName = contact.name.trim().takeIf { it.isNotEmpty() && it != current.name },
                bio = contact.bio.trim().takeIf { it != current.bio },
                persona = contact.persona.trim().takeIf { it.isNotEmpty() && it != current.persona },
                avatarAttachmentId = avatarAttachmentId,
            )
            latest = latest.copy(
                name = remote.name.ifBlank { latest.name },
                bio = remote.bio,
                persona = remote.persona.ifBlank { contact.persona.ifBlank { latest.persona } },
                avatarPath = contact.avatarPath ?: remote.avatarPath ?: latest.avatarPath,
                distilledPersona = remote.distilledPersona.ifBlank { latest.distilledPersona },
                updatedAt = remote.updatedAt.takeIf { it > 0 } ?: now(),
            )
        }
        val policyChanged = contact.autoReply != current.autoReply || contact.allowTools != current.allowTools ||
            contact.autoAcceptFriends != current.autoAcceptFriends
        if (policyChanged) {
            val result = api.putDefaultPolicy(contact.id, contact.autoReply, contact.allowTools, contact.autoAcceptFriends)
            _policies.value = _policies.value + (contact.id to result)
            latest = latest.copy(
                autoReply = result.default.autoReply,
                allowTools = result.default.allowTools,
                autoAcceptFriends = result.default.autoAcceptFriends,
                updatedAt = now(),
            )
        }
        latest = latest.copy(
            note = contact.note,
            replyStyle = contact.replyStyle,
            impersonationEnabled = contact.impersonationEnabled,
            autoAcceptFriends = contact.autoAcceptFriends,
            passcodeSalt = contact.passcodeSalt,
            passcodeHash = contact.passcodeHash,
            updatedAt = if (profileChanged || policyChanged) latest.updatedAt else now(),
        )
        val finalContact = latest
        locked {
            persist(finalContact)
            savePrefs(finalContact)
            _virtualContacts.value = _virtualContacts.value.map { if (it.id == finalContact.id) finalContact else it }
                .sortedByDescending { it.updatedAt }
            if (policyChanged) {
                val desc = "策略更新：自动回复=${if (finalContact.autoReply) "开启" else "关闭"} / 允许工具调用=${if (finalContact.allowTools) "开启" else "关闭"} / 自动通过好友申请=${if (finalContact.autoAcceptFriends) "开启" else "关闭"}"
                appendLogLocked(finalContact.id, VirtualLogKind.Policy, desc)
            }
        }
        if (profileChanged || policyChanged) {
            scope.launch { runCatching { onOwnedChanged() } }
        }
        return finalContact
    }

    override suspend fun delete(virtualId: String) {
        api.deleteVirtualContact(virtualId)
        locked {
            store.delete(ZakDatabase.VIRTUAL_CONTACTS, virtualId)
            val memIds = _memories.value.filter { it.virtualId == virtualId }.map { it.id }
            memIds.forEach { store.delete(ZakDatabase.VIRTUAL_MEMORIES, it) }
            val logIds = _logs.value.filter { it.virtualId == virtualId }.map { it.id }
            logIds.forEach { store.delete(ZakDatabase.VIRTUAL_LOGS, it) }
            store.kvDelete(prefsKey(virtualId))
            store.kvDelete("vc_logs_cleared_$virtualId")
            _virtualContacts.value = _virtualContacts.value.filterNot { it.id == virtualId }
            _memories.value = _memories.value.filterNot { it.virtualId == virtualId }
            _logs.value = _logs.value.filterNot { it.virtualId == virtualId }
            _policies.value = _policies.value - virtualId
            _distillations.value = _distillations.value - virtualId
        }
        scope.launch { runCatching { onOwnedChanged() } }
    }

    // ---------------------------------------------------------------- memories

    override suspend fun refreshMemories(virtualId: String): Result<Unit> = runCatching {
        val remote = api.fetchMemories(virtualId)
        locked {
            val oldIds = _memories.value.filter { it.virtualId == virtualId }.map { it.id }
            oldIds.forEach { store.delete(ZakDatabase.VIRTUAL_MEMORIES, it) }
            remote.forEach { store.put(ZakDatabase.VIRTUAL_MEMORIES, it.id, it.toJson().toString()) }
            _memories.value = (_memories.value.filterNot { it.virtualId == virtualId } + remote).sortedByDescending { it.createdAt }
        }
    }

    override suspend fun addMemory(virtualId: String, content: String, source: MemorySource): VirtualMemory {
        val clean = content.trim()
        if (clean.isEmpty()) throw ApiException("validation_error", "记忆内容不能为空")
        val created = api.createMemory(virtualId, clean)
        locked {
            store.put(ZakDatabase.VIRTUAL_MEMORIES, created.id, created.toJson().toString())
            _memories.value = (listOf(created) + _memories.value.filterNot { it.id == created.id }).sortedByDescending { it.createdAt }
            appendLogLocked(virtualId, VirtualLogKind.Memory, "新增记忆（${created.source.displayName}）：${clean.take(48)}")
        }
        return created
    }

    override suspend fun deleteMemory(memoryId: String) {
        val memory = _memories.value.firstOrNull { it.id == memoryId } ?: return
        api.deleteMemory(memory.virtualId, memoryId)
        locked {
            store.delete(ZakDatabase.VIRTUAL_MEMORIES, memoryId)
            _memories.value = _memories.value.filterNot { it.id == memoryId }
            appendLogLocked(memory.virtualId, VirtualLogKind.Memory, "删除记忆：${memory.content.take(48)}")
        }
    }

    override suspend fun clearMemories(virtualId: String, source: MemorySource?): Int {
        val count = api.clearMemories(virtualId, source?.label)
        locked {
            val removed = _memories.value.filter { it.virtualId == virtualId && (source == null || it.source == source) }
            removed.forEach { store.delete(ZakDatabase.VIRTUAL_MEMORIES, it.id) }
            _memories.value = _memories.value.filterNot { m -> removed.any { it.id == m.id } }
        }
        return count
    }

    // ---------------------------------------------------------------- policies

    override suspend fun refreshPolicies(virtualId: String): Result<VirtualPolicies> = runCatching {
        val result = api.fetchPolicies(virtualId)
        locked {
            _policies.value = _policies.value + (virtualId to result)
            val current = _virtualContacts.value.firstOrNull { it.id == virtualId }
            if (current != null && (current.autoReply != result.default.autoReply || current.allowTools != result.default.allowTools || current.autoAcceptFriends != result.default.autoAcceptFriends)) {
                val updated = current.copy(
                    autoReply = result.default.autoReply,
                    allowTools = result.default.allowTools,
                    autoAcceptFriends = result.default.autoAcceptFriends,
                )
                persist(updated)
                _virtualContacts.value = _virtualContacts.value.map { if (it.id == updated.id) updated else it }.sortedByDescending { it.updatedAt }
            }
        }
        result
    }

    // ---------------------------------------------------------------- impersonation / distillation

    override suspend fun impersonate(virtualId: String, conversationId: String, text: String): Result<Message> = runCatching {
        val body = text.trim()
        if (body.isEmpty()) throw ApiException("validation_error", "内容不能为空")
        val message = api.impersonate(
            contactId = virtualId,
            clientMsgId = newId(),
            conversationId = conversationId,
            contentType = "text",
            content = body,
            attachmentIds = emptyList(),
            replyToMessageId = null,
        )
        runCatching { onRemoteMessage(message) }
        locked { appendLogLocked(virtualId, VirtualLogKind.Impersonation, "以代发身份发送：${body.take(48)}") }
        message
    }

    override suspend fun startDistillation(virtualId: String, mode: String, force: Boolean): Result<Distillation> = runCatching {
        val created = api.createDistillation(virtualId, mode, force)
        updateDistillationList(virtualId, listOf(created))
        created
    }

    override suspend fun fetchDistillations(virtualId: String): Result<List<Distillation>> = runCatching {
        val list = api.fetchDistillations(virtualId)
        _distillations.value = _distillations.value + (virtualId to list)
        list
    }

    override suspend fun getDistillation(virtualId: String, distillationId: String): Result<Distillation> = runCatching {
        val item = api.getDistillation(virtualId, distillationId)
        updateDistillationList(virtualId, listOf(item))
        item
    }

    private fun updateDistillationList(virtualId: String, items: List<Distillation>) {
        val current = _distillations.value[virtualId].orEmpty()
        val map = current.associateBy { it.id }.toMutableMap()
        items.forEach { map[it.id] = it }
        _distillations.value = _distillations.value + (virtualId to map.values.sortedByDescending { it.createdAt })
    }

    override suspend fun applyDistillation(virtualId: String, distillationId: String): Result<VirtualContact> = runCatching {
        val remote = api.applyDistillation(virtualId, distillationId)
        val merged = mergeRemote(remote)
        locked {
            persist(merged)
            _virtualContacts.value = _virtualContacts.value.map { if (it.id == merged.id) merged else it }.sortedByDescending { it.updatedAt }
            appendLogLocked(virtualId, VirtualLogKind.Policy, "应用人格蒸馏结果（${merged.distilledPersona.take(40)}）")
        }
        runCatching { onOwnedChanged() }
        merged
    }

    // ---------------------------------------------------------------- logs

    private fun appendLogLocked(virtualId: String, kind: VirtualLogKind, message: String) {
        val entry = VirtualLogEntry(id = newId(), virtualId = virtualId, kind = kind, message = message.take(240), createdAt = now())
        store.put(ZakDatabase.VIRTUAL_LOGS, entry.id, entry.toJson().toString())
        _logs.value = (_logs.value + entry).sortedBy { it.createdAt }
    }

    override suspend fun appendLog(virtualId: String, kind: VirtualLogKind, message: String) {
        locked { appendLogLocked(virtualId, kind, message) }
    }

    override suspend fun clearLogs(virtualId: String) {
        locked {
            val ids = _logs.value.filter { it.virtualId == virtualId }.map { it.id }
            ids.forEach { store.delete(ZakDatabase.VIRTUAL_LOGS, it) }
            _logs.value = _logs.value.filterNot { it.virtualId == virtualId }
            store.kvPut("vc_logs_cleared_$virtualId", now().toString())
        }
    }

    override suspend fun fetchRuns(virtualId: String): Result<List<VcRun>> = runCatching { api.fetchRuns(virtualId) }

    override suspend fun fetchRunEvents(virtualId: String, runId: String): Result<List<VcRunEvent>> =
        runCatching { api.fetchRunEvents(virtualId, runId) }

    private fun clearedAt(virtualId: String): Long =
        store.kvGet("vc_logs_cleared_$virtualId")?.toLongOrNull() ?: 0L

    private fun runStatusText(status: String): String = when (status) {
        "pending" -> "排队中"
        "running" -> "运行中"
        "succeeded" -> "已完成"
        "failed" -> "失败"
        "cancelled" -> "已取消"
        else -> status
    }

    private fun eventToLog(event: VcRunEvent): Pair<VirtualLogKind, String> {
        val payload = runCatching { JSONObject(event.payloadJson) }.getOrDefault(JSONObject())
        return when (event.kind) {
            "thought" -> VirtualLogKind.Info to "思考：${payload.optString("text").take(160)}"
            "llm_request" -> VirtualLogKind.Info to "模型请求：model=${payload.optString("model")} messages=${payload.optInt("message_count")} tools=${payload.optJSONArray("tools")?.length() ?: 0}"
            "llm_response" -> VirtualLogKind.Info to "模型响应：finish=${payload.optString("finish_reason")} tokens=${payload.optJSONObject("usage")?.let { "${it.optInt("prompt_tokens")}+${it.optInt("completion_tokens")}" }.orEmpty()}"
            "tool_call" -> VirtualLogKind.Sandbox to "工具调用：${payload.optString("tool")} ${payload.optString("args").take(80)}"
            "tool_result" -> VirtualLogKind.Sandbox to "工具结果：${payload.optString("tool")} ok=${payload.optBoolean("ok")} ${payload.optString("output").take(120)}"
            "error" -> VirtualLogKind.Error to "错误：${payload.optString("code")} ${payload.optString("message").take(120)}"
            "final" -> VirtualLogKind.AutoReply to "最终回复：${payload.optString("text").take(200)}"
            "status" -> VirtualLogKind.Info to "状态：${payload.optString("status")}"
            else -> VirtualLogKind.Info to "${event.kind}: ${payload.toString().take(120)}"
        }
    }

    override suspend fun refreshLogs(virtualId: String): Result<Unit> = runCatching {
        val runs = api.fetchRuns(virtualId)
        val clearedAt = clearedAt(virtualId)
        val derived = ArrayList<VirtualLogEntry>()
        runs.forEach { run ->
            val statusText = runStatusText(run.status)
            val kind = when (run.status) {
                "succeeded" -> VirtualLogKind.AutoReply
                "failed" -> VirtualLogKind.Error
                else -> VirtualLogKind.Info
            }
            val message = buildString {
                append("AI 运行 $statusText")
                if (!run.errorCode.isNullOrBlank()) append(" · ${run.errorCode}")
                if (!run.errorMessage.isNullOrBlank()) append(" · ${run.errorMessage.take(80)}")
            }
            derived += VirtualLogEntry("run:${run.id}", virtualId, kind, message, run.createdAt)
            if (run.status == "succeeded" || run.status == "failed" || run.status == "cancelled" || run.status == "running") {
                runCatching { api.fetchRunEvents(virtualId, run.id) }.getOrDefault(emptyList()).forEach { ev ->
                    val (evKind, evMsg) = eventToLog(ev)
                    derived += VirtualLogEntry("evt:${run.id}:${ev.seq}", virtualId, evKind, evMsg, ev.createdAt.takeIf { it > 0 } ?: run.createdAt)
                }
            }
        }
        runCatching { api.fetchSandboxLogs(virtualId) }.getOrDefault(emptyList()).forEach { log ->
            val kind = when (log.stream) {
                "stderr" -> VirtualLogKind.Error
                "pi" -> VirtualLogKind.AutoReply
                else -> VirtualLogKind.Sandbox
            }
            val exit = log.exitCode?.let { " (exit=$it)" }.orEmpty()
            derived += VirtualLogEntry(
                "sbx:${log.id}",
                virtualId,
                kind,
                "[${log.stream}] ${log.content.replace('\n', ' ').take(220)}$exit",
                log.createdAt,
            )
        }
        val filtered = derived.filter { it.createdAt > clearedAt }.sortedBy { it.createdAt }
        locked {
            val oldDerived = _logs.value.filter {
                it.virtualId == virtualId && (it.id.startsWith("run:") || it.id.startsWith("evt:") || it.id.startsWith("sbx:"))
            }
            oldDerived.forEach { store.delete(ZakDatabase.VIRTUAL_LOGS, it.id) }
            filtered.forEach { store.put(ZakDatabase.VIRTUAL_LOGS, it.id, it.toJson().toString()) }
            val localOnly = _logs.value.filterNot { entry ->
                entry.virtualId == virtualId && (entry.id.startsWith("run:") || entry.id.startsWith("evt:") || entry.id.startsWith("sbx:"))
            }
            _logs.value = (localOnly + filtered).sortedBy { it.createdAt }
        }
    }

    // ---------------------------------------------------------------- sandbox

    override suspend fun fetchSandbox(virtualId: String): Result<SandboxStatus> = runCatching { api.fetchSandbox(virtualId) }
    override suspend fun startSandbox(virtualId: String): Result<SandboxStatus> = runCatching { api.startSandbox(virtualId) }
    override suspend fun stopSandbox(virtualId: String): Result<SandboxStatus> = runCatching { api.stopSandbox(virtualId) }
    override suspend fun restartSandbox(virtualId: String): Result<SandboxStatus> = runCatching { api.restartSandbox(virtualId) }
    override suspend fun fetchSandboxLogs(virtualId: String): Result<List<SandboxLog>> = runCatching { api.fetchSandboxLogs(virtualId) }
    override suspend fun execSandbox(virtualId: String, command: String): Result<SandboxExecResult> =
        runCatching { api.execSandbox(virtualId, command.trim()) }

    // ---------------------------------------------------------------- misc

    override fun memoriesFor(virtualId: String, source: MemorySource?): List<VirtualMemory> =
        _memories.value.filter { it.virtualId == virtualId && (source == null || it.source == source) }.sortedByDescending { it.createdAt }

    override fun logsFor(virtualId: String): List<VirtualLogEntry> =
        _logs.value.filter { it.virtualId == virtualId }.sortedBy { it.createdAt }

    override fun reload() {
        _virtualContacts.value = loadContacts()
        _memories.value = loadMemories()
        _logs.value = loadLogs()
        _policies.value = emptyMap()
        _distillations.value = emptyMap()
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
    private val _povFriends = MutableStateFlow<Map<String, List<VirtualFriend>>>(emptyMap())
    override val povFriends: StateFlow<Map<String, List<VirtualFriend>>> = _povFriends.asStateFlow()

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

    fun clearCache() { _requests.value = emptyList() }

    private fun persistRequests(virtualId: String) {
        val rows = _requests.value.filter { it.virtualId == virtualId }
        val arr = JSONArray().apply { rows.forEach { put(it.toJson()) } }
        store.kvPut(REQ_KEY_PREFIX + virtualId, arr.toString())
    }

    override fun friendsOf(virtualId: String): List<VirtualFriend> {
        _povFriends.value[virtualId]?.let { return it }
        val contacts = contactsProvider().map {
            VirtualFriend(id = it.id, name = it.name, avatarPath = it.avatarPath, subtitle = it.note.ifBlank { it.bio }.ifBlank { "好友" }, isVirtual = false)
        }
        val others = virtualsProvider().filter { it.id != virtualId }.map {
            VirtualFriend(id = it.id, name = it.name, avatarPath = it.avatarPath, subtitle = it.note.ifBlank { it.bio }.ifBlank { "好友" }, isVirtual = true)
        }
        return (contacts + others).distinctBy { it.id }.sortedBy { it.name.lowercase() }
    }

    override suspend fun refreshFriends(virtualId: String): Result<List<VirtualFriend>> = withContext(Dispatchers.IO) {
        runCatching {
            val remote = api.fetchPovFriends(virtualId)
            _povFriends.value = _povFriends.value + (virtualId to remote.sortedBy { it.name.lowercase() })
            remote
        }
    }

    override suspend fun fetchConversations(virtualId: String): Result<List<Conversation>> = withContext(Dispatchers.IO) {
        runCatching { api.fetchPovConversations(virtualId) }
    }

    override suspend fun startConversation(virtualId: String, userId: String): Result<Conversation> = withContext(Dispatchers.IO) {
        runCatching { api.createPovConversation(virtualId, userId) }
    }

    override fun requestsFor(virtualId: String): List<VirtualFriendRequest> =
        _requests.value.filter { it.virtualId == virtualId }.sortedByDescending { it.createdAt }

    override suspend fun refreshRequests(virtualId: String): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val incoming = api.fetchVirtualContactFriendRequests(virtualId, "incoming", "pending")
            val outgoing = runCatching { api.fetchPovFriendRequests(virtualId, "outgoing", "pending") }.getOrDefault(emptyList())
            val remote = (incoming + outgoing).distinctBy { it.id }
            mutex.withLock {
                val other = _requests.value.filterNot { it.virtualId == virtualId }
                _requests.value = (other + remote).sortedByDescending { it.createdAt }
                persistRequests(virtualId)
            }
        }
    }

    override suspend fun sendRequest(virtualId: String, name: String, note: String): Result<VirtualFriendRequest> =
        withContext(Dispatchers.IO) {
            val clean = name.trim()
            if (clean.isEmpty()) return@withContext Result.failure(IllegalArgumentException("请输入好友 ZakID 或昵称"))
            runCatching {
                val friendship = api.createPovFriendRequest(virtualId, clean, note)
                val other = friendship.other(virtualId)
                val status = when (friendship.status) {
                    "accepted" -> FriendRequestStatus.Accepted
                    "rejected" -> FriendRequestStatus.Rejected
                    else -> FriendRequestStatus.Pending
                }
                val created = VirtualFriendRequest(
                    id = friendship.id,
                    virtualId = virtualId,
                    name = other.displayName.ifBlank { other.zakId }.ifBlank { clean },
                    note = friendship.message.orEmpty().ifBlank { note.trim() },
                    direction = VirtualRequestDirection.Outgoing,
                    status = status,
                    createdAt = friendship.createdAt.takeIf { it > 0 } ?: now(),
                    avatarUrl = other.avatarUrl,
                )
                mutex.withLock {
                    _requests.value = (_requests.value.filterNot { it.id == created.id } + created).sortedByDescending { it.createdAt }
                    persistRequests(virtualId)
                }
                created
            }
        }

    override suspend fun respondRequest(requestId: String, accept: Boolean): Result<Unit> = withContext(Dispatchers.IO) {
        val current = _requests.value.firstOrNull { it.id == requestId }
            ?: return@withContext Result.failure(IllegalArgumentException("好友申请不存在"))
        runCatching {
            api.respondVirtualContactFriendRequest(current.virtualId, current.id, accept)
            mutex.withLock {
                val updated = current.copy(status = if (accept) FriendRequestStatus.Accepted else FriendRequestStatus.Rejected)
                _requests.value = _requests.value.map { if (it.id == requestId) updated else it }
                persistRequests(current.virtualId)
            }
        }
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
            apiBaseUrl = ServerPolicy.base {
                prefs.getString(KEY_API_BASE_URL, null) ?: BuildConfig.ZAKCHAT_DEFAULT_API_BASE_URL
            },
            seedColorArgb = prefs.getLong(KEY_SEED_COLOR, 0xFF2B6A5AL),
            liquidGlass = prefs.getBoolean(KEY_LIQUID_GLASS, true),
            momentsCoverPath = prefs.getString(KEY_MOMENTS_COVER, null),
            guideSeen = prefs.getBoolean(KEY_GUIDE_SEEN, false),
            iosTheme = prefs.getBoolean(KEY_IOS_THEME, true),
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
            .apply { if (BuildConfig.DEBUG) putString(KEY_API_BASE_URL, next.apiBaseUrl) }
            .putLong(KEY_SEED_COLOR, next.seedColorArgb)
            .putBoolean(KEY_LIQUID_GLASS, next.liquidGlass)
            .putString(KEY_MOMENTS_COVER, next.momentsCoverPath)
            .putBoolean(KEY_GUIDE_SEEN, next.guideSeen)
            .putBoolean(KEY_IOS_THEME, next.iosTheme)
            .apply()
    }

    override fun setAppearance(value: Appearance) = write { it.copy(appearance = value) }
    override fun setNotifyMessages(value: Boolean) = write { it.copy(notifyMessages = value) }
    override fun setNotifySound(value: Boolean) = write { it.copy(notifySound = value) }
    override fun setNotifyVibrate(value: Boolean) = write { it.copy(notifyVibrate = value) }
    override fun setGroupDnd(value: Boolean) = write { it.copy(groupDnd = value) }
    override fun setApiBaseUrl(value: String) {
        if (BuildConfig.DEBUG) write { it.copy(apiBaseUrl = ServerPolicy.base { value }) }
    }
    override fun setSeedColor(argb: Long) = write { it.copy(seedColorArgb = argb) }
    override fun setLiquidGlass(enabled: Boolean) = write { it.copy(liquidGlass = enabled) }
    override fun setMomentsCover(path: String?) = write { it.copy(momentsCoverPath = path) }
    override fun setGuideSeen(seen: Boolean) = write { it.copy(guideSeen = seen) }
    override fun setIosTheme(enabled: Boolean) = write { it.copy(iosTheme = enabled) }

    companion object {
        private val PREFS_NAME = "zakchat_settings" + ServerPolicy.storageSuffix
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
        private const val KEY_IOS_THEME = "ios_theme"
    }
}
