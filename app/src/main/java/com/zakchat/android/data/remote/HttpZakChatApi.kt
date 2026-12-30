package com.zakchat.android.data.remote

import com.zakchat.android.BuildConfig
import com.zakchat.android.data.ServerPolicy
import com.zakchat.android.data.model.AiConfig
import com.zakchat.android.data.model.AiConfigTestResult
import com.zakchat.android.data.model.AiSuggestionsResult
import com.zakchat.android.data.model.AppReleaseInfo
import com.zakchat.android.data.model.AuthSession
import com.zakchat.android.data.model.BootstrapSnapshot
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.Distillation
import com.zakchat.android.data.model.EmailCodeResult
import com.zakchat.android.data.model.FriendItem
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.Friendship
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.GroupMemberInfo
import com.zakchat.android.data.model.ImCredentials
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessagePage
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.MomentComment
import com.zakchat.android.data.model.MomentLikeResult
import com.zakchat.android.data.model.MomentMediaInput
import com.zakchat.android.data.model.PolicyValues
import com.zakchat.android.data.model.RemoteAttachment
import com.zakchat.android.data.model.RemoteUser
import com.zakchat.android.data.model.SandboxExecResult
import com.zakchat.android.data.model.SandboxLog
import com.zakchat.android.data.model.SandboxStatus
import com.zakchat.android.data.model.SyncEventsPage
import com.zakchat.android.data.model.UploadHeader
import com.zakchat.android.data.model.UploadSlot
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VcRun
import com.zakchat.android.data.model.VcRunEvent
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.data.model.VirtualFriendRequest
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.model.VirtualPolicies
import com.zakchat.android.data.model.VirtualRequestDirection
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.net.UnknownHostException
import java.net.SocketTimeoutException

/** 统一 URL 拼装：保证查询参数以 `?` / `&` 连接（曾因遗漏分隔符导致所有带参请求 404）。 */
internal fun buildApiUrl(
    base: String,
    path: String,
    query: List<Pair<String, String>>,
    enc: (String) -> String,
): String {
    val url = base.trim().trimEnd('/') + path
    if (query.isEmpty()) return url
    val sep = if (url.contains("?")) "&" else "?"
    return url + sep + query.joinToString("&") { (k, v) -> "${enc(k)}=${enc(v)}" }
}

/**
 * 真实 REST 客户端：HttpURLConnection + org.json（无额外网络依赖）。
 * - Authorization: Bearer <access_token>
 * - 401（token_expired / unauthorized）时通过 [onRefresh] 单飞刷新并重试一次
 * - 错误统一解析 ErrorEnvelope → [ApiException]（保留 code/details/request_id）
 * - 网络不可达 / 超时统一包装为 code="network_error"（retryable=true）
 */
class HttpZakChatApi(
    private val baseUrlProvider: () -> String,
    private val accessTokenProvider: () -> String?,
    private val myUserIdProvider: () -> String?,
    private val onRefresh: suspend () -> Boolean,
    private val onSessionExpired: () -> Unit,
) : ZakChatApi {

    override val baseUrl: String get() = ServerPolicy.base(baseUrlProvider)

    private fun normalizedBase(): String {
        val base = baseUrl.trim().trimEnd('/')
        if (base.isEmpty()) throw ApiException("network_error", "未配置服务端地址")
        return base
    }

    private fun enc(value: String): String = URLEncoder.encode(value, "UTF-8")

    private fun buildUrl(path: String, query: List<Pair<String, String>>): String {
        val base = normalizedBase()
        require(path.startsWith("/api/v1/") || path == "/healthz")
        return buildApiUrl(base, path, query) { enc(it) }
    }

    private suspend fun <T> call(block: () -> T): Result<T> =
        runCatching { withContext(Dispatchers.IO) { block() } }

    private fun parseError(status: Int, text: String, headers: Map<String, List<String>>): ApiException {
        var code = when (status) {
            400 -> "bad_request"
            401 -> "unauthorized"
            403 -> "forbidden"
            404 -> "not_found"
            409 -> "conflict"
            413 -> "payload_too_large"
            422 -> "validation_error"
            429 -> "rate_limited"
            in 500..599 -> "service_unavailable"
            else -> "http_$status"
        }
        var message = "HTTP $status"
        var details: JSONObject? = null
        var requestId: String? = headers.entries.firstOrNull { it.key.equals("x-request-id", true) }?.value?.firstOrNull()
        runCatching {
            val env = JSONObject(text)
            val err = env.optJSONObject("error") ?: return@runCatching
            code = err.optString("code", code)
            message = err.optString("message", message)
            details = err.optJSONObject("details")
            if (!err.isNull("request_id")) requestId = err.optString("request_id")
        }
        return ApiException(code = code, message = message, httpStatus = status, details = details, requestId = requestId)
    }

    private suspend fun execute(
        method: String,
        path: String,
        query: List<Pair<String, String>> = emptyList(),
        body: JSONObject? = null,
        auth: Boolean = true,
        allowRefresh: Boolean = true,
        connectTimeoutMs: Int = 8000,
        readTimeoutMs: Int = 30000,
    ): JSONObject {
        var attempt = 0
        while (true) {
            attempt += 1
            val url = URL(buildUrl(path, query))
            val conn = try {
                url.openConnection() as HttpURLConnection
            } catch (e: IOException) {
                throw ApiException("network_error", "无法连接服务端：${e.message ?: "网络错误"}", httpStatus = 0)
            }
            try {
                conn.instanceFollowRedirects = BuildConfig.DEBUG
                conn.requestMethod = method
                conn.connectTimeout = connectTimeoutMs
                conn.readTimeout = readTimeoutMs
                conn.setRequestProperty("Accept", "application/json")
                if (auth) {
                    accessTokenProvider()?.takeIf { it.isNotBlank() }?.let {
                        conn.setRequestProperty("Authorization", "Bearer $it")
                    }
                }
                if (body != null) {
                    conn.doOutput = true
                    conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                    conn.outputStream.use { out -> out.write(body.toString().toByteArray(Charsets.UTF_8)) }
                }
                val code = conn.responseCode
                val text = (if (code in 200..299) conn.inputStream else conn.errorStream)
                    ?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
                if (code in 200..299) {
                    return if (text.isBlank()) JSONObject() else JSONObject(text)
                }
                val error = parseError(code, text, conn.headerFields.filterKeys { it != null })
                if (code == 401 && auth && allowRefresh && attempt == 1) {
                    val refreshed = onRefresh()
                    if (refreshed) continue
                    onSessionExpired()
                }
                throw error
            } catch (e: ApiException) {
                throw e
            } catch (e: SocketTimeoutException) {
                throw ApiException("network_error", "连接服务端超时，请检查网络", httpStatus = 0)
            } catch (e: UnknownHostException) {
                throw ApiException("network_error", "无法解析服务端地址", httpStatus = 0)
            } catch (e: IOException) {
                throw ApiException("network_error", "无法连接服务端：${e.message ?: "网络错误"}", httpStatus = 0)
            } finally {
                conn.disconnect()
            }
        }
    }

    private suspend fun executeEmpty(
        method: String,
        path: String,
        query: List<Pair<String, String>> = emptyList(),
        body: JSONObject? = null,
        auth: Boolean = true,
    ) {
        var attempt = 0
        while (true) {
            attempt += 1
            val url = URL(buildUrl(path, query))
            val conn = try {
                url.openConnection() as HttpURLConnection
            } catch (e: IOException) {
                throw ApiException("network_error", "无法连接服务端：${e.message ?: "网络错误"}", httpStatus = 0)
            }
            try {
                conn.instanceFollowRedirects = BuildConfig.DEBUG
                conn.requestMethod = method
                conn.connectTimeout = 8000
                conn.readTimeout = 20000
                conn.setRequestProperty("Accept", "application/json")
                if (auth) {
                    accessTokenProvider()?.takeIf { it.isNotBlank() }?.let {
                        conn.setRequestProperty("Authorization", "Bearer $it")
                    }
                }
                if (body != null) {
                    conn.doOutput = true
                    conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                    conn.outputStream.use { out -> out.write(body.toString().toByteArray(Charsets.UTF_8)) }
                }
                val code = conn.responseCode
                val text = (if (code in 200..299) conn.inputStream else conn.errorStream)
                    ?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
                if (code in 200..299) return
                val error = parseError(code, text, conn.headerFields.filterKeys { it != null })
                if (code == 401 && auth && attempt == 1) {
                    if (onRefresh()) continue
                    onSessionExpired()
                }
                throw error
            } catch (e: ApiException) {
                throw e
            } catch (e: IOException) {
                throw ApiException("network_error", "无法连接服务端：${e.message ?: "网络错误"}", httpStatus = 0)
            } finally {
                conn.disconnect()
            }
        }
    }

    private fun deviceBody(deviceId: String): JSONObject = JSONObject().apply {
        put("device_id", deviceId)
        put("platform", "android")
        put("name", android.os.Build.MODEL.ifBlank { "Android" })
        put("app_version", com.zakchat.android.BuildConfig.VERSION_NAME)
    }

    private fun items(json: JSONObject): List<JSONObject> {
        val arr = json.optJSONArray("items") ?: return emptyList()
        return (0 until arr.length()).mapNotNull { arr.optJSONObject(it) }
    }

    private suspend fun fetchAllPages(path: String, query: List<Pair<String, String>> = emptyList(), limit: Int = 100): List<JSONObject> {
        val out = ArrayList<JSONObject>()
        var cursor: String? = null
        var page = 0
        while (page < 30) {
            page += 1
            val q = query.toMutableList()
            q += "limit" to limit.toString()
            if (cursor != null) q += "cursor" to cursor
            val json = execute("GET", path, q)
            out += items(json)
            if (!json.optBoolean("has_more", false)) break
            val next = if (json.has("next_cursor") && !json.isNull("next_cursor")) json.optString("next_cursor") else null
            if (next.isNullOrBlank() || next == cursor) break
            cursor = next
        }
        return out
    }

    private fun myId(): String = myUserIdProvider().orEmpty()

    // ---------------------------------------------------------------- health

    override suspend fun health(): Result<Unit> = runCatching {
        withContext(Dispatchers.IO) { executeEmpty("GET", "/healthz", auth = false) }
    }

    // ---------------------------------------------------------------- auth

    override suspend fun requestEmailCode(email: String, purpose: String): EmailCodeResult = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("email", email.trim().lowercase())
            put("purpose", purpose)
        }
        val json = execute("POST", "/api/v1/auth/email-code", body = body, auth = false)
        EmailCodeResult(
            sent = if (json.has("sent")) json.optBoolean("sent", true) else true,
            expiresIn = json.optInt("expires_in", 600),
            resendAfter = json.optInt("resend_after", 60),
        )
    }

    override suspend fun register(email: String, password: String, displayName: String?, deviceId: String, code: String?): AuthSession = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("email", email)
            put("password", password)
            if (!displayName.isNullOrBlank()) put("display_name", displayName.trim())
            if (!code.isNullOrBlank()) put("code", code.trim())
            put("device", deviceBody(deviceId))
        }
        parseTokenPair(execute("POST", "/api/v1/auth/register", body = body, auth = false), deviceId)
    }

    override suspend fun forgotPassword(email: String) {
        withContext(Dispatchers.IO) {
            executeEmpty(
                "POST",
                "/api/v1/auth/password/forgot",
                body = JSONObject().apply { put("email", email.trim().lowercase()) },
                auth = false,
            )
        }
    }

    override suspend fun resetPassword(email: String, code: String, newPassword: String) {
        withContext(Dispatchers.IO) {
            executeEmpty(
                "POST",
                "/api/v1/auth/password/reset",
                body = JSONObject().apply {
                    put("email", email.trim().lowercase())
                    put("code", code.trim())
                    put("new_password", newPassword)
                },
                auth = false,
            )
        }
    }

    override suspend fun login(identifier: String, password: String, deviceId: String): AuthSession = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            if (identifier.contains("@")) put("email", identifier.trim().lowercase()) else put("identifier", identifier.trim())
            put("password", password)
            put("device", deviceBody(deviceId))
        }
        parseTokenPair(execute("POST", "/api/v1/auth/login", body = body, auth = false), deviceId)
    }

    override suspend fun refresh(refreshToken: String, deviceId: String): AuthSession = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("refresh_token", refreshToken)
            put("device_id", deviceId)
        }
        parseTokenPair(execute("POST", "/api/v1/auth/refresh", body = body, auth = false), deviceId)
    }

    override suspend fun logout(refreshToken: String?) {
        withContext(Dispatchers.IO) {
            val body = JSONObject().apply {
                if (refreshToken != null) put("refresh_token", refreshToken)
            }
            executeEmpty("POST", "/api/v1/auth/logout", body = body, auth = true)
        }
    }

    override suspend fun imToken(): ImCredentials = withContext(Dispatchers.IO) {
        val json = execute("POST", "/api/v1/auth/im-token")
        parseIm(json.optJSONObject("im"))
    }

    // ---------------------------------------------------------------- me / users

    override suspend fun fetchMe(): UserProfile = withContext(Dispatchers.IO) {
        parseMe(execute("GET", "/api/v1/me"))
    }

    override suspend fun updateMe(displayName: String?, bio: String?, avatarAttachmentId: String?): UserProfile = withContext(Dispatchers.IO) {
        val body = JSONObject()
        if (displayName != null) body.put("display_name", displayName)
        if (bio != null) body.put("bio", bio)
        if (avatarAttachmentId != null) body.put("avatar_attachment_id", avatarAttachmentId)
        parseMe(execute("PATCH", "/api/v1/me", body = body))
    }

    override suspend fun updateMeAvatarUrl(avatarUrl: String?): UserProfile = withContext(Dispatchers.IO) {
        val body = JSONObject().apply { put("avatar_url", avatarUrl ?: JSONObject.NULL) }
        parseMe(execute("PATCH", "/api/v1/me", body = body))
    }

    override suspend fun searchUsers(q: String): List<RemoteUser> = withContext(Dispatchers.IO) {
        parseUserList(execute("GET", "/api/v1/users/search", listOf("q" to q, "limit" to "50")))
    }

    override suspend fun fetchUserByZakId(zakId: String): RemoteUser = withContext(Dispatchers.IO) {
        try {
            parseRemoteUser(execute("GET", "/api/v1/users/by-zak-id/${enc(zakId)}"))
        } catch (e: ApiException) {
            // 兼容旧服务端路径；新契约使用 /users/by-zak-id/{zak_id}
            if (e.httpStatus == 404 || e.httpStatus == 405 || e.code == "not_found") {
                parseRemoteUser(execute("GET", "/api/v1/users/by-rain-id/${enc(zakId)}"))
            } else {
                throw e
            }
        }
    }

    override suspend fun fetchUser(userId: String): RemoteUser = withContext(Dispatchers.IO) {
        parseRemoteUser(execute("GET", "/api/v1/users/${enc(userId)}"))
    }

    // ---------------------------------------------------------------- friends

    override suspend fun createFriendRequest(userId: String?, zakId: String?, message: String?): Friendship = withContext(Dispatchers.IO) {
        val body = JSONObject()
        if (userId != null) body.put("user_id", userId)
        if (zakId != null) body.put("zak_id", zakId)
        if (!message.isNullOrBlank()) body.put("message", message)
        try {
            parseFriendship(execute("POST", "/api/v1/friends/requests", body = body))
        } catch (e: ApiException) {
            // 过渡期兼容旧服务端只认 rain_id 字段
            if (zakId != null && userId == null && (e.code == "validation_error" || e.httpStatus == 400 || e.httpStatus == 422)) {
                val legacy = JSONObject().apply {
                    put("rain_id", zakId)
                    if (!message.isNullOrBlank()) put("message", message)
                }
                parseFriendship(execute("POST", "/api/v1/friends/requests", body = legacy))
            } else {
                throw e
            }
        }
    }

    override suspend fun fetchFriendRequests(direction: String, status: String): List<Friendship> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/friends/requests", listOf("direction" to direction, "status" to status)).map { parseFriendship(it) }
    }

    override suspend fun acceptFriendRequest(requestId: String): Friendship = withContext(Dispatchers.IO) {
        parseFriendship(execute("POST", "/api/v1/friends/requests/${enc(requestId)}/accept"))
    }

    override suspend fun rejectFriendRequest(requestId: String): Friendship = withContext(Dispatchers.IO) {
        parseFriendship(execute("POST", "/api/v1/friends/requests/${enc(requestId)}/reject"))
    }

    override suspend fun fetchFriends(): List<FriendItem> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/friends").map { parseFriendItem(it) }
    }

    override suspend fun deleteFriend(userId: String) {
        withContext(Dispatchers.IO) { executeEmpty("DELETE", "/api/v1/friends/${enc(userId)}") }
    }

    // ---------------------------------------------------------------- conversations / messages

    override suspend fun fetchConversations(): List<Conversation> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/conversations").map { parseConversation(it, myId()) }
    }

    override suspend fun createDirectConversation(peerUserId: String): Conversation = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("type", "direct")
            put("peer_user_id", peerUserId)
        }
        parseConversation(execute("POST", "/api/v1/conversations", body = body), myId())
    }

    override suspend fun getConversation(conversationId: String): Conversation = withContext(Dispatchers.IO) {
        parseConversation(execute("GET", "/api/v1/conversations/${enc(conversationId)}"), myId())
    }

    override suspend fun updateConversation(conversationId: String, isPinned: Boolean?, isMuted: Boolean?): Conversation = withContext(Dispatchers.IO) {
        val body = JSONObject()
        if (isPinned != null) body.put("is_pinned", isPinned)
        if (isMuted != null) body.put("is_muted", isMuted)
        parseConversation(execute("PATCH", "/api/v1/conversations/${enc(conversationId)}", body = body), myId())
    }

    override suspend fun markRead(conversationId: String, seq: Long) {
        withContext(Dispatchers.IO) {
            execute("POST", "/api/v1/conversations/${enc(conversationId)}/read", body = JSONObject().apply { put("seq", seq) })
        }
    }

    override suspend fun clearConversation(conversationId: String): Conversation = withContext(Dispatchers.IO) {
        parseConversation(execute("POST", "/api/v1/conversations/${enc(conversationId)}/clear"), myId())
    }

    override suspend fun fetchMessages(conversationId: String, beforeSeq: Long?, afterSeq: Long?, limit: Int): MessagePage = withContext(Dispatchers.IO) {
        val q = ArrayList<Pair<String, String>>()
        if (beforeSeq != null) q += "before_seq" to beforeSeq.toString()
        if (afterSeq != null) q += "after_seq" to afterSeq.toString()
        q += "limit" to limit.toString()
        // 聊天页首屏已用本地缓存渲染；历史消息拉取快速失败（5s 连接 / 12s 读取），超时由页面提供点击重试
        parseMessagePage(
            execute(
                "GET",
                "/api/v1/conversations/${enc(conversationId)}/messages",
                q,
                connectTimeoutMs = 5000,
                readTimeoutMs = 12000,
            ),
            myId(),
        )
    }

    override suspend fun sendMessage(
        conversationId: String,
        clientMsgId: String,
        contentType: String,
        content: String?,
        attachmentIds: List<String>,
        replyToMessageId: String?,
        mentions: List<String>,
    ): Message = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("client_msg_id", clientMsgId)
            put("content_type", contentType)
            if (content != null) put("content", content)
            if (attachmentIds.isNotEmpty()) put("attachment_ids", JSONArray(attachmentIds))
            if (replyToMessageId != null) put("reply_to_message_id", replyToMessageId)
            if (mentions.isNotEmpty()) put("mentions", JSONArray(mentions))
        }
        parseMessage(execute("POST", "/api/v1/conversations/${enc(conversationId)}/messages", body = body), myId())
    }

    override suspend fun recallMessage(conversationId: String, messageId: String): Message = withContext(Dispatchers.IO) {
        parseMessage(execute("DELETE", "/api/v1/conversations/${enc(conversationId)}/messages/${enc(messageId)}"), myId())
    }

    override suspend fun deleteMessage(conversationId: String, messageId: String): Message? = withContext(Dispatchers.IO) {
        val base = "/api/v1/conversations/${enc(conversationId)}/messages/${enc(messageId)}"
        val attempts = listOf(
            Triple("POST", "$base/delete", JSONObject()),
            Triple("DELETE", "$base/delete", null),
        )
        var lastError: ApiException? = null
        for ((method, path, body) in attempts) {
            try {
                val json = execute(method, path, body = body)
                return@withContext if (json.length() == 0) null else parseMessage(json, myId())
            } catch (e: ApiException) {
                lastError = e
                if (e.httpStatus != 404 && e.httpStatus != 405) throw e
            }
        }
        throw lastError?.takeIf { it.httpStatus != 404 && it.httpStatus != 405 }
            ?: ApiException("delete_not_supported", "服务端暂不支持删除消息")
    }

    // ---------------------------------------------------------------- sync

    override suspend fun bootstrap(): BootstrapSnapshot = withContext(Dispatchers.IO) {
        parseBootstrap(execute("GET", "/api/v1/sync/bootstrap"))
    }

    override suspend fun syncEvents(cursor: Long, limit: Int): SyncEventsPage = withContext(Dispatchers.IO) {
        parseSyncEvents(execute("GET", "/api/v1/sync/events", listOf("cursor" to cursor.toString(), "limit" to limit.toString())))
    }

    // ---------------------------------------------------------------- groups

    override suspend fun createGroup(name: String, memberIds: List<String>, avatarAttachmentId: String?): Group = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("name", name)
            put("member_ids", JSONArray(memberIds))
            if (avatarAttachmentId != null) put("avatar_attachment_id", avatarAttachmentId)
        }
        parseGroup(execute("POST", "/api/v1/groups", body = body))
    }

    override suspend fun fetchGroups(): List<Group> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/groups").map { parseGroup(it) }
    }

    override suspend fun fetchGroup(groupId: String): Group = withContext(Dispatchers.IO) {
        parseGroup(execute("GET", "/api/v1/groups/${enc(groupId)}"))
    }

    override suspend fun updateGroup(groupId: String, name: String?, announcement: String?): Group = withContext(Dispatchers.IO) {
        val body = JSONObject()
        if (name != null) body.put("name", name)
        if (announcement != null) body.put("announcement", announcement)
        parseGroup(execute("PATCH", "/api/v1/groups/${enc(groupId)}", body = body))
    }

    override suspend fun deleteGroup(groupId: String) {
        withContext(Dispatchers.IO) { executeEmpty("DELETE", "/api/v1/groups/${enc(groupId)}") }
    }

    override suspend fun fetchGroupMembers(groupId: String): List<GroupMemberInfo> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/groups/${enc(groupId)}/members").map { parseGroupMember(it) }
    }

    override suspend fun addGroupMembers(groupId: String, userIds: List<String>) {
        withContext(Dispatchers.IO) {
            execute("POST", "/api/v1/groups/${enc(groupId)}/members", body = JSONObject().apply { put("user_ids", JSONArray(userIds)) })
        }
    }

    override suspend fun removeGroupMember(groupId: String, userId: String) {
        withContext(Dispatchers.IO) { executeEmpty("DELETE", "/api/v1/groups/${enc(groupId)}/members/${enc(userId)}") }
    }

    override suspend fun setGroupMemberRole(groupId: String, userId: String, role: String) {
        withContext(Dispatchers.IO) {
            execute("PATCH", "/api/v1/groups/${enc(groupId)}/members/${enc(userId)}", body = JSONObject().put("role", role))
        }
    }

    override suspend fun leaveGroup(groupId: String) {
        withContext(Dispatchers.IO) { executeEmpty("POST", "/api/v1/groups/${enc(groupId)}/leave") }
    }

    // ---------------------------------------------------------------- moments

    override suspend fun createMoment(content: String?, media: List<MomentMediaInput>, visibility: String): Moment = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            if (!content.isNullOrBlank()) put("content", content)
            put("visibility", visibility)
            if (media.isNotEmpty()) {
                put("media", JSONArray().apply {
                    media.forEach { item ->
                        put(JSONObject().apply {
                            put("attachment_id", item.attachmentId)
                            if (item.width != null) put("width", item.width)
                            if (item.height != null) put("height", item.height)
                        })
                    }
                })
            }
        }
        parseMoment(execute("POST", "/api/v1/moments", body = body))
    }

    override suspend fun fetchMomentsFeed(): List<Moment> = withContext(Dispatchers.IO) {
        // 服务端 feed 单页上限为 50（limit 必须在 1-50 之间）
        fetchAllPages("/api/v1/moments/feed", limit = 50).map { parseMoment(it) }
    }

    override suspend fun fetchMoment(momentId: String): Moment = withContext(Dispatchers.IO) {
        parseMoment(execute("GET", "/api/v1/moments/${enc(momentId)}"))
    }

    override suspend fun deleteMoment(momentId: String) {
        withContext(Dispatchers.IO) { executeEmpty("DELETE", "/api/v1/moments/${enc(momentId)}") }
    }

    override suspend fun likeMoment(momentId: String, like: Boolean): MomentLikeResult = withContext(Dispatchers.IO) {
        val method = if (like) "PUT" else "DELETE"
        parseMomentLike(execute(method, "/api/v1/moments/${enc(momentId)}/like", body = JSONObject()))
    }

    override suspend fun fetchMomentComments(momentId: String): List<MomentComment> = withContext(Dispatchers.IO) {
        val raw = fetchAllPages("/api/v1/moments/${enc(momentId)}/comments")
        val authors = raw.associate { it.optString("id") to (it.optJSONObject("author")?.optString("display_name")?.ifBlank { it.optJSONObject("author")?.zakIdValue() }.orEmpty()) }
        raw.map { parseMomentComment(it, authors) }
    }

    override suspend fun createMomentComment(momentId: String, content: String, replyToCommentId: String?): MomentComment = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("content", content)
            if (replyToCommentId != null) put("reply_to_comment_id", replyToCommentId)
        }
        parseMomentComment(execute("POST", "/api/v1/moments/${enc(momentId)}/comments", body = body))
    }

    override suspend fun deleteMomentComment(momentId: String, commentId: String) {
        withContext(Dispatchers.IO) { executeEmpty("DELETE", "/api/v1/moments/${enc(momentId)}/comments/${enc(commentId)}") }
    }

    // ---------------------------------------------------------------- media

    override suspend fun createUpload(purpose: String, filename: String, mime: String, sizeBytes: Long): UploadSlot = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("purpose", purpose)
            put("filename", filename)
            put("mime_type", mime)
            put("size_bytes", sizeBytes)
        }
        parseUploadSlot(execute("POST", "/api/v1/media/uploads", body = body))
    }

    override suspend fun completeUpload(attachmentId: String, width: Int?, height: Int?): RemoteAttachment = withContext(Dispatchers.IO) {
        val body = JSONObject()
        if (width != null && width > 0) body.put("width", width)
        if (height != null && height > 0) body.put("height", height)
        parseRemoteAttachment(execute("POST", "/api/v1/media/uploads/${enc(attachmentId)}/complete", body = body))
    }

    override suspend fun fetchAttachment(attachmentId: String): RemoteAttachment = withContext(Dispatchers.IO) {
        parseRemoteAttachment(execute("GET", "/api/v1/media/${enc(attachmentId)}"))
    }

    override suspend fun uploadBytes(url: String, method: String, headers: List<UploadHeader>, bytes: ByteArray, contentType: String) {
        withContext(Dispatchers.IO) {
            val conn = try {
                ServerPolicy.uploadUrl(url).openConnection() as HttpURLConnection
            } catch (e: IOException) {
                throw ApiException("network_error", "无法连接对象存储：${e.message ?: "网络错误"}", httpStatus = 0)
            }
            try {
                conn.instanceFollowRedirects = BuildConfig.DEBUG
                conn.requestMethod = method.ifBlank { "PUT" }
                conn.connectTimeout = 10000
                conn.readTimeout = 60000
                conn.doOutput = true
                headers.forEach { h -> conn.setRequestProperty(h.name, h.value) }
                if (headers.none { it.name.equals("Content-Type", ignoreCase = true) }) {
                    conn.setRequestProperty("Content-Type", contentType)
                }
                conn.setFixedLengthStreamingMode(bytes.size)
                conn.outputStream.use { it.write(bytes) }
                val code = conn.responseCode
                if (code !in 200..299) {
                    val text = conn.errorStream?.bufferedReader()?.use { it.readText() }.orEmpty()
                    throw ApiException(
                        code = if (code in 400..499) "upload_failed" else "service_unavailable",
                        message = "对象存储上传失败（HTTP $code）${text.take(120)}",
                        httpStatus = code,
                        retryable = code >= 500 || code == 429,
                    )
                }
            } catch (e: ApiException) {
                throw e
            } catch (e: IOException) {
                throw ApiException("network_error", "对象存储上传失败：${e.message ?: "网络错误"}", httpStatus = 0)
            } finally {
                conn.disconnect()
            }
        }
    }

    // ---------------------------------------------------------------- BYOK AI

    override suspend fun fetchAiConfig(): AiConfig = withContext(Dispatchers.IO) {
        parseAiConfig(execute("GET", "/api/v1/me/ai-config"))
    }

    override suspend fun putAiConfig(provider: String, baseUrl: String?, model: String, apiKey: String?): AiConfig = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("provider", provider)
            put("model", model)
            // 契约为 base_url?/api_key? 可选：留空时省略，由服务端使用预设默认地址 / 保留旧 key
            if (!baseUrl.isNullOrBlank()) put("base_url", baseUrl.trim())
            if (!apiKey.isNullOrBlank()) put("api_key", apiKey.trim())
        }
        parseAiConfig(execute("PUT", "/api/v1/me/ai-config", body = body))
    }

    override suspend fun deleteAiConfig() {
        withContext(Dispatchers.IO) { executeEmpty("DELETE", "/api/v1/me/ai-config") }
    }

    override suspend fun testAiConfig(): AiConfigTestResult = withContext(Dispatchers.IO) {
        // 契约：POST /me/ai-config/test 无请求体（使用已保存配置），仅需 Bearer 鉴权
        parseAiConfigTest(execute("POST", "/api/v1/me/ai-config/test", readTimeoutMs = 65000))
    }

    override suspend fun createAiSuggestions(
        refresh: Boolean,
        context: String?,
        mode: String?,
        replaceCardId: String?,
    ): AiSuggestionsResult = withContext(Dispatchers.IO) {
        val normalizedMode = mode?.trim()?.lowercase()?.takeIf { it in setOf("default", "refresh", "replace") }
        val body = JSONObject().apply {
            put("refresh", refresh || normalizedMode == "refresh" || normalizedMode == "replace")
            if (normalizedMode != null) put("mode", normalizedMode)
            if (!context.isNullOrBlank()) put("context", context.trim().take(200))
            if (normalizedMode == "replace" && !replaceCardId.isNullOrBlank()) {
                put("replace_card_id", replaceCardId.trim().take(64))
            }
        }
        parseAiSuggestions(execute("POST", "/api/v1/ai/suggestions", body = body, readTimeoutMs = 65000))
    }

    // ---------------------------------------------------------------- 应用内更新

    override suspend fun fetchLatestApp(): AppReleaseInfo? = withContext(Dispatchers.IO) {
        try {
            parseAppRelease(execute("GET", "/api/v1/app/latest", auth = false))
        } catch (e: ApiException) {
            if (e.httpStatus == 404) null else throw e
        }
    }

    // ---------------------------------------------------------------- virtual contacts

    override suspend fun createVirtualContact(
        displayName: String,
        persona: String,
        bio: String,
        avatarAttachmentId: String?,
        policy: PolicyValues?,
    ): VirtualContact = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("display_name", displayName)
            put("persona", persona)
            if (bio.isNotBlank()) put("bio", bio)
            if (avatarAttachmentId != null) put("avatar_attachment_id", avatarAttachmentId)
            if (policy != null) put("policy", JSONObject().apply {
                put("auto_reply", policy.autoReply)
                put("allow_tools", policy.allowTools)
            })
        }
        parseVirtualContact(execute("POST", "/api/v1/virtual-contacts", body = body))
    }

    override suspend fun fetchMyVirtualContacts(includeDeleted: Boolean): List<VirtualContact> = withContext(Dispatchers.IO) {
        val q = if (includeDeleted) listOf("include_deleted" to "true") else emptyList()
        fetchAllPages("/api/v1/virtual-contacts/mine", q).map { parseVirtualContact(it) }
    }

    override suspend fun fetchVirtualContact(contactId: String): VirtualContact = withContext(Dispatchers.IO) {
        parseVirtualContact(execute("GET", "/api/v1/virtual-contacts/${enc(contactId)}"))
    }

    override suspend fun updateVirtualContact(
        contactId: String,
        displayName: String?,
        bio: String?,
        persona: String?,
        avatarAttachmentId: String?,
        clearAvatar: Boolean,
    ): VirtualContact = withContext(Dispatchers.IO) {
        val body = JSONObject()
        if (displayName != null) body.put("display_name", displayName)
        if (bio != null) body.put("bio", bio)
        if (persona != null) body.put("persona", persona)
        if (avatarAttachmentId != null) body.put("avatar_attachment_id", avatarAttachmentId)
        if (clearAvatar) body.put("avatar_attachment_id", JSONObject.NULL)
        parseVirtualContact(execute("PATCH", "/api/v1/virtual-contacts/${enc(contactId)}", body = body))
    }

    override suspend fun deleteVirtualContact(contactId: String) {
        withContext(Dispatchers.IO) { executeEmpty("DELETE", "/api/v1/virtual-contacts/${enc(contactId)}") }
    }

    override suspend fun fetchPolicies(contactId: String): VirtualPolicies = withContext(Dispatchers.IO) {
        parsePolicies(execute("GET", "/api/v1/virtual-contacts/${enc(contactId)}/policies"))
    }

    override suspend fun putDefaultPolicy(contactId: String, autoReply: Boolean, allowTools: Boolean, autoAcceptFriends: Boolean): VirtualPolicies = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("auto_reply", autoReply)
            put("allow_tools", allowTools)
            put("auto_accept_friends", autoAcceptFriends)
        }
        parsePolicies(execute("PUT", "/api/v1/virtual-contacts/${enc(contactId)}/policies/default", body = body))
    }

    override suspend fun putFriendPolicy(contactId: String, friendUserId: String, autoReply: Boolean?, allowTools: Boolean?): VirtualPolicies = withContext(Dispatchers.IO) {
        val body = JSONObject()
        body.put("auto_reply", autoReply ?: JSONObject.NULL)
        body.put("allow_tools", allowTools ?: JSONObject.NULL)
        parsePolicies(execute("PUT", "/api/v1/virtual-contacts/${enc(contactId)}/policies/friends/${enc(friendUserId)}", body = body))
    }

    override suspend fun deleteFriendPolicy(contactId: String, friendUserId: String): VirtualPolicies = withContext(Dispatchers.IO) {
        parsePolicies(execute("DELETE", "/api/v1/virtual-contacts/${enc(contactId)}/policies/friends/${enc(friendUserId)}"))
    }

    override suspend fun impersonate(
        contactId: String,
        clientMsgId: String,
        conversationId: String,
        contentType: String,
        content: String?,
        attachmentIds: List<String>,
        replyToMessageId: String?,
    ): Message = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("client_msg_id", clientMsgId)
            put("conversation_id", conversationId)
            put("content_type", contentType)
            if (content != null) put("content", content)
            if (attachmentIds.isNotEmpty()) put("attachment_ids", JSONArray(attachmentIds))
            if (replyToMessageId != null) put("reply_to_message_id", replyToMessageId)
        }
        parseMessage(execute("POST", "/api/v1/virtual-contacts/${enc(contactId)}/impersonate", body = body), myId())
    }

    override suspend fun fetchMemories(contactId: String, source: String?): List<VirtualMemory> = withContext(Dispatchers.IO) {
        val q = if (source != null) listOf("source" to source) else emptyList()
        fetchAllPages("/api/v1/virtual-contacts/${enc(contactId)}/memories", q).map { parseMemory(it) }
    }

    override suspend fun createMemory(contactId: String, content: String, importance: Int): VirtualMemory = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("content", content)
            put("importance", importance)
        }
        parseMemory(execute("POST", "/api/v1/virtual-contacts/${enc(contactId)}/memories", body = body))
    }

    override suspend fun deleteMemory(contactId: String, memoryId: String) {
        withContext(Dispatchers.IO) {
            executeEmpty("DELETE", "/api/v1/virtual-contacts/${enc(contactId)}/memories/${enc(memoryId)}")
        }
    }

    override suspend fun clearMemories(contactId: String, source: String?): Int = withContext(Dispatchers.IO) {
        val q = if (source != null) listOf("source" to source) else emptyList()
        val json = execute("DELETE", "/api/v1/virtual-contacts/${enc(contactId)}/memories", q)
        json.optInt("deleted_count")
    }

    override suspend fun createDistillation(contactId: String, mode: String, force: Boolean): Distillation = withContext(Dispatchers.IO) {
        parseDistillation(
            execute(
                "POST",
                "/api/v1/virtual-contacts/${enc(contactId)}/persona/distillations",
                body = JSONObject().apply {
                    put("mode", mode)
                    if (force) put("force", true)
                },
                readTimeoutMs = 45000,
            ),
        )
    }

    override suspend fun fetchDistillations(contactId: String): List<Distillation> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/virtual-contacts/${enc(contactId)}/persona/distillations").map { parseDistillation(it) }
    }

    override suspend fun getDistillation(contactId: String, distillationId: String): Distillation = withContext(Dispatchers.IO) {
        parseDistillation(execute("GET", "/api/v1/virtual-contacts/${enc(contactId)}/persona/distillations/${enc(distillationId)}"))
    }

    override suspend fun applyDistillation(contactId: String, distillationId: String): VirtualContact = withContext(Dispatchers.IO) {
        parseVirtualContact(
            execute(
                "POST",
                "/api/v1/virtual-contacts/${enc(contactId)}/persona/distillations/${enc(distillationId)}/apply",
                body = JSONObject().apply { put("mode", "replace") },
            ),
        )
    }

    override suspend fun fetchRuns(contactId: String): List<VcRun> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/virtual-contacts/${enc(contactId)}/runs").map { parseVcRun(it) }
    }

    override suspend fun fetchRunEvents(contactId: String, runId: String): List<VcRunEvent> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/virtual-contacts/${enc(contactId)}/runs/${enc(runId)}/events").map { parseVcRunEvent(it) }
    }

    override suspend fun fetchSandbox(contactId: String): SandboxStatus = withContext(Dispatchers.IO) {
        parseSandboxStatus(execute("GET", "/api/v1/virtual-contacts/${enc(contactId)}/sandbox"))
    }

    override suspend fun startSandbox(contactId: String): SandboxStatus = withContext(Dispatchers.IO) {
        parseSandboxStatus(execute("POST", "/api/v1/virtual-contacts/${enc(contactId)}/sandbox/start"))
    }

    override suspend fun stopSandbox(contactId: String): SandboxStatus = withContext(Dispatchers.IO) {
        parseSandboxStatus(execute("POST", "/api/v1/virtual-contacts/${enc(contactId)}/sandbox/stop"))
    }

    override suspend fun restartSandbox(contactId: String): SandboxStatus = withContext(Dispatchers.IO) {
        parseSandboxStatus(execute("POST", "/api/v1/virtual-contacts/${enc(contactId)}/sandbox/restart"))
    }

    override suspend fun fetchSandboxLogs(contactId: String, afterId: Long?): List<SandboxLog> = withContext(Dispatchers.IO) {
        val q = ArrayList<Pair<String, String>>()
        if (afterId != null) q += "after_id" to afterId.toString()
        q += "limit" to "200"
        items(execute("GET", "/api/v1/virtual-contacts/${enc(contactId)}/sandbox/logs", q)).map { parseSandboxLog(it) }
    }

    override suspend fun execSandbox(contactId: String, command: String, timeoutMs: Int?): SandboxExecResult = withContext(Dispatchers.IO) {
        val body = JSONObject().apply {
            put("command", command)
            if (timeoutMs != null) put("timeout_ms", timeoutMs)
        }
        parseSandboxExec(execute("POST", "/api/v1/virtual-contacts/${enc(contactId)}/sandbox/exec", body = body))
    }

    // ---------------------------------------------------------------- 虚拟联系人 POV（仅创建者）

    private fun JSONObject.textOrNull(key: String): String? =
        if (!has(key) || isNull(key)) null else optString(key, "").takeIf { it.isNotBlank() }

    override suspend fun fetchPovFriends(virtualId: String): List<VirtualFriend> = withContext(Dispatchers.IO) {
        val json = execute("GET", "/api/v1/virtual-contacts/${enc(virtualId)}/pov/friends")
        items(json).map { item ->
            val user = item.optJSONObject("user") ?: item
            VirtualFriend(
                id = user.optString("id").ifBlank { item.optString("user_id") },
                name = user.optString("display_name").ifBlank { user.optString("name") },
                avatarPath = user.textOrNull("avatar_url"),
                subtitle = user.zakIdValue(),
                isVirtual = user.optBoolean("is_virtual", false),
            )
        }.filter { it.id.isNotBlank() }
    }

    override suspend fun fetchPovConversations(virtualId: String): List<Conversation> = withContext(Dispatchers.IO) {
        fetchAllPages("/api/v1/virtual-contacts/${enc(virtualId)}/pov/conversations").map { parseConversation(it, virtualId) }
    }

    override suspend fun createPovConversation(virtualId: String, userId: String): Conversation = withContext(Dispatchers.IO) {
        val body = JSONObject().apply { put("user_id", userId) }
        parseConversation(execute("POST", "/api/v1/virtual-contacts/${enc(virtualId)}/pov/conversations", body = body), virtualId)
    }

    private fun parseVirtualRequest(
        json: JSONObject,
        virtualId: String,
        fallbackDirection: VirtualRequestDirection = VirtualRequestDirection.Incoming,
    ): VirtualFriendRequest? {
        val id = json.optString("id").takeIf { it.isNotBlank() } ?: return null
        val requester = json.optJSONObject("requester")
        val addressee = json.optJSONObject("addressee")
        val direction = when {
            requester?.optString("id") == virtualId -> VirtualRequestDirection.Outgoing
            addressee?.optString("id") == virtualId -> VirtualRequestDirection.Incoming
            requester != null && requester.optBoolean("is_virtual", false) -> VirtualRequestDirection.Outgoing
            addressee != null && addressee.optBoolean("is_virtual", false) -> VirtualRequestDirection.Incoming
            else -> fallbackDirection
        }
        val other = if (direction == VirtualRequestDirection.Outgoing) addressee else requester
        val fallbackName = other?.optString("display_name").orEmpty().ifBlank { other?.zakIdValue().orEmpty() }
        val status = when (json.optString("status").lowercase()) {
            "accepted" -> FriendRequestStatus.Accepted
            "rejected" -> FriendRequestStatus.Rejected
            else -> FriendRequestStatus.Pending
        }
        return VirtualFriendRequest(
            id = id,
            virtualId = virtualId,
            name = fallbackName.ifBlank { json.optString("name") }.ifBlank { "好友" },
            note = json.textOrNull("message") ?: "",
            direction = direction,
            status = status,
            createdAt = parseIsoTime(json.textOrNull("created_at")).takeIf { it > 0 } ?: System.currentTimeMillis(),
            avatarUrl = other?.textOrNull("avatar_url")?.takeIf { it.isNotBlank() },
        )
    }

    override suspend fun fetchPovFriendRequests(virtualId: String, direction: String, status: String): List<VirtualFriendRequest> =
        withContext(Dispatchers.IO) {
            val fallback = if (direction == "outgoing") VirtualRequestDirection.Outgoing else VirtualRequestDirection.Incoming
            fetchAllPages(
                "/api/v1/virtual-contacts/${enc(virtualId)}/pov/friends/requests",
                listOf("direction" to direction, "status" to status),
            ).mapNotNull { parseVirtualRequest(it, virtualId, fallback) }
        }

    override suspend fun createPovFriendRequest(virtualId: String, target: String, note: String): Friendship =
        withContext(Dispatchers.IO) {
            val trimmed = target.trim()
            val isUuid = trimmed.matches(Regex("^[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}$"))
            val body = JSONObject().apply {
                if (isUuid) put("user_id", trimmed) else put("zak_id", trimmed.lowercase())
                if (note.isNotBlank()) put("message", note.trim().take(100))
            }
            try {
                parseFriendship(execute("POST", "/api/v1/virtual-contacts/${enc(virtualId)}/pov/friends/requests", body = body))
            } catch (e: ApiException) {
                if (!isUuid && (e.code == "validation_error" || e.httpStatus == 400 || e.httpStatus == 422)) {
                    val legacy = JSONObject().apply {
                        put("rain_id", trimmed.lowercase())
                        if (note.isNotBlank()) put("message", note.trim().take(100))
                    }
                    parseFriendship(execute("POST", "/api/v1/virtual-contacts/${enc(virtualId)}/pov/friends/requests", body = legacy))
                } else {
                    throw e
                }
            }
        }

    override suspend fun fetchVirtualContactFriendRequests(virtualId: String, direction: String, status: String): List<VirtualFriendRequest> =
        withContext(Dispatchers.IO) {
            val fallback = if (direction == "outgoing") VirtualRequestDirection.Outgoing else VirtualRequestDirection.Incoming
            fetchAllPages(
                "/api/v1/virtual-contacts/${enc(virtualId)}/friend-requests",
                listOf("direction" to direction, "status" to status),
            ).mapNotNull { parseVirtualRequest(it, virtualId, fallback) }
        }

    override suspend fun respondVirtualContactFriendRequest(virtualId: String, requestId: String, accept: Boolean) {
        withContext(Dispatchers.IO) {
            val action = if (accept) "accept" else "reject"
            execute(
                "POST",
                "/api/v1/virtual-contacts/${enc(virtualId)}/friend-requests/${enc(requestId)}/$action",
                body = JSONObject(),
            )
        }
    }
}
