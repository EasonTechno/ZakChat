package com.zakchat.android.data.remote

import android.net.Uri
import com.zakchat.android.data.codec.toConversation
import com.zakchat.android.data.codec.toContact
import com.zakchat.android.data.codec.toFriendRequest
import com.zakchat.android.data.codec.toGroup
import com.zakchat.android.data.codec.toJson
import com.zakchat.android.data.codec.toMessage
import com.zakchat.android.data.codec.toMoment
import com.zakchat.android.data.codec.toUserProfile
import com.zakchat.android.data.codec.toVirtualContact
import com.zakchat.android.data.codec.toVirtualMemory
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.FriendRequest
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.data.model.VirtualFriendRequest
import com.zakchat.android.data.model.VirtualLogEntry
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.model.VirtualRequestDirection
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import java.util.UUID

class ApiException(
    override val message: String,
    val code: String? = null,
    val status: Int = 0,
    cause: Throwable? = null,
) : Exception(message, cause)

/** 邮箱验证码发送结果（/auth/email-code）。 */
data class EmailCodeResult(
    val sent: Boolean,
    val expiresIn: Int,
    val resendAfter: Int,
)

/** 注册 / 登录成功后的远端会话（TokenPair + SelfUserView）。 */
data class AuthSessionResult(
    val user: UserProfile,
    val email: String,
    val profileCompleted: Boolean,
    val accessToken: String,
    val refreshToken: String,
)

/**
 * 面向 Rust 服务端的接口契约。
 * 认证 / 资料 / 代发 / 虚拟联系人视角好友使用服务端 snake_case 契约（docs/openapi.yaml，含邮箱认证）；
 * 早期占位业务接口（会话 / 联系人 / 群 / 朋友圈列表）保持本地优先宽容解析，不发送 token，避免与服务端结构不一致时污染本地缓存。
 */
interface ZakChatApi {
    val baseUrl: String
    suspend fun health(): Result<Unit>
    suspend fun sendEmailCode(email: String, purpose: String): Result<EmailCodeResult>
    suspend fun forgotPassword(email: String): Result<Unit>
    suspend fun resetPassword(email: String, code: String, newPassword: String): Result<Unit>
    suspend fun registerEmail(email: String, password: String, device: JSONObject, code: String? = null): Result<AuthSessionResult>
    suspend fun loginEmail(email: String, password: String, device: JSONObject): Result<AuthSessionResult>
    suspend fun fetchProfile(): Result<UserProfile>
    suspend fun updateMeProfile(
        displayName: String? = null,
        bio: String? = null,
        avatarLocalPath: String? = null,
        avatarUrl: String? = null,
    ): Result<UserProfile>
    suspend fun logoutRemote(refreshToken: String?): Result<Unit>
    suspend fun impersonate(virtualId: String, conversationId: String, text: String): Result<Unit>
    suspend fun fetchVirtualFriends(virtualId: String): Result<List<VirtualFriend>>
    suspend fun fetchVirtualFriendRequests(virtualId: String): Result<List<VirtualFriendRequest>>
    suspend fun createVirtualFriendRequest(virtualId: String, target: String, note: String): Result<Unit>
    suspend fun respondVirtualFriendRequest(virtualId: String, requestId: String, accept: Boolean): Result<Unit>

    // 早期本地优先占位接口（r3 之前接入，服务端契约升级中）
    suspend fun fetchConversations(): Result<List<Conversation>>
    suspend fun pushMessage(conversationId: String, message: Message): Result<Message>
    suspend fun fetchContacts(): Result<List<Contact>>
    suspend fun submitFriendRequest(name: String, note: String): Result<FriendRequest>
    suspend fun fetchGroups(): Result<List<Group>>
    suspend fun fetchMoments(): Result<List<Moment>>
    suspend fun publishMoment(moment: Moment): Result<Moment>
    suspend fun fetchVirtualContacts(): Result<List<VirtualContact>>
    suspend fun fetchMemories(virtualId: String): Result<List<VirtualMemory>>
    suspend fun pushLog(virtualId: String, entry: VirtualLogEntry): Result<Unit>
}

/**
 * 仅依赖 JDK HttpURLConnection 的远端客户端。
 * baseUrl 由设置项提供（默认 http://10.0.2.2:8080，即模拟器访问宿主机）。
 * 服务端未启动或网络不可达时所有调用返回 Result.failure，本地缓存继续工作。
 */
class HttpZakChatApi(
    private val baseUrlProvider: () -> String,
    private val tokenProvider: () -> String? = { null },
) : ZakChatApi {
    override val baseUrl: String get() = baseUrlProvider()

    private suspend fun <T> call(block: () -> T): Result<T> = runCatching { withContext(Dispatchers.IO) { block() } }

    private fun enc(value: String): String = URLEncoder.encode(value, "UTF-8")

    private fun JSONObject.textOrNull(key: String): String? =
        if (!has(key) || isNull(key)) null else optString(key, "").takeIf { it.isNotBlank() }

    private fun parseError(status: Int, text: String): ApiException {
        val json = runCatching { JSONObject(text) }.getOrNull()
        val err = json?.optJSONObject("error")
        val code = err?.optString("code")?.takeIf { it.isNotBlank() }
        val rawMessage = err?.optString("message")?.takeIf { it.isNotBlank() }
        return ApiException(
            message = rawMessage ?: when (status) {
                429 -> "操作过于频繁，请稍后再试"
                else -> "请求失败（HTTP $status）"
            },
            code = code,
            status = status,
        )
    }

    private fun request(
        method: String,
        path: String,
        body: JSONObject? = null,
        auth: Boolean = true,
        baseOverride: String? = null,
    ): JSONObject {
        val base = (baseOverride ?: baseUrl).trim().trimEnd('/')
        if (base.isEmpty()) throw ApiException("未配置服务端地址")
        val conn = (URL(base + path).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 6000
            readTimeout = 12000
            setRequestProperty("Accept", "application/json")
            if (auth) {
                val token = tokenProvider()?.takeIf { it.isNotBlank() }
                if (token != null) setRequestProperty("Authorization", "Bearer $token")
            }
            if (body != null) {
                doOutput = true
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
            }
        }
        try {
            if (body != null) {
                conn.outputStream.use { out -> out.write(body.toString().toByteArray(Charsets.UTF_8)) }
            }
            val code = conn.responseCode
            val text = (if (code in 200..299) conn.inputStream else conn.errorStream)
                ?.bufferedReader()
                ?.use { it.readText() }
                .orEmpty()
            if (code !in 200..299) throw parseError(code, text)
            return if (text.isBlank()) JSONObject() else JSONObject(text)
        } finally {
            conn.disconnect()
        }
    }

    private fun JSONObject.items(): List<JSONObject> {
        val arr: JSONArray = optJSONArray("items") ?: JSONArray()
        return (0 until arr.length()).mapNotNull { arr.optJSONObject(it) }
    }

    private fun toSelfProfile(json: JSONObject): UserProfile {
        val user = json.optJSONObject("user") ?: json
        return UserProfile(
            id = user.optString("id"),
            nickname = user.optString("display_name"),
            bio = user.optString("bio"),
            avatarPath = user.textOrNull("avatar_url"),
            email = user.optString("email").lowercase(),
            profileCompleted = user.optBoolean("profile_completed", false),
        )
    }

    private fun parseAuth(json: JSONObject): AuthSessionResult {
        val user = json.optJSONObject("user") ?: json
        val profile = toSelfProfile(user)
        return AuthSessionResult(
            user = profile,
            email = profile.email,
            profileCompleted = profile.profileCompleted,
            accessToken = json.optString("access_token"),
            refreshToken = json.optString("refresh_token"),
        )
    }

    override suspend fun health(): Result<Unit> = call {
        // 服务端健康检查位于根路径 /healthz（/api/v1 下为业务接口）
        request("GET", "/healthz", auth = false)
        Unit
    }

    // ------------------------------------------------------------------ Auth / Me

    override suspend fun sendEmailCode(email: String, purpose: String): Result<EmailCodeResult> = call {
        val body = JSONObject().apply {
            put("email", email)
            put("purpose", purpose)
        }
        val json = request("POST", "/api/v1/auth/email-code", body, auth = false)
        EmailCodeResult(
            sent = json.optBoolean("sent", true),
            expiresIn = json.optInt("expires_in", 600),
            resendAfter = json.optInt("resend_after", 60),
        )
    }

    override suspend fun forgotPassword(email: String): Result<Unit> = call {
        val body = JSONObject().apply { put("email", email) }
        request("POST", "/api/v1/auth/password/forgot", body, auth = false)
        Unit
    }

    override suspend fun resetPassword(email: String, code: String, newPassword: String): Result<Unit> = call {
        val body = JSONObject().apply {
            put("email", email)
            put("code", code)
            put("new_password", newPassword)
        }
        request("POST", "/api/v1/auth/password/reset", body, auth = false)
        Unit
    }

    override suspend fun registerEmail(email: String, password: String, device: JSONObject, code: String?): Result<AuthSessionResult> = call {
        val body = JSONObject().apply {
            put("email", email)
            put("password", password)
            if (!code.isNullOrBlank()) put("code", code)
            put("device", device)
        }
        parseAuth(request("POST", "/api/v1/auth/register", body, auth = false))
    }

    override suspend fun loginEmail(email: String, password: String, device: JSONObject): Result<AuthSessionResult> = call {
        val body = JSONObject().apply {
            put("email", email)
            put("password", password)
            put("device", device)
        }
        parseAuth(request("POST", "/api/v1/auth/login", body, auth = false))
    }

    override suspend fun fetchProfile(): Result<UserProfile> = call {
        toSelfProfile(request("GET", "/api/v1/me"))
    }

    private fun uploadAvatarAttachment(localPath: String): String? {
        val file = when {
            localPath.startsWith("file://") -> runCatching { File(Uri.parse(localPath).path!!) }.getOrNull()
            localPath.startsWith("content://") -> null
            else -> File(localPath)
        } ?: return null
        if (!file.exists() || !file.isFile) return null
        val bytes = file.readBytes()
        if (bytes.isEmpty() || bytes.size > 8 * 1024 * 1024) return null
        val mime = when (file.extension.lowercase()) {
            "png" -> "image/png"
            "webp" -> "image/webp"
            "gif" -> "image/gif"
            else -> "image/jpeg"
        }
        val createBody = JSONObject().apply {
            put("purpose", "avatar")
            put("filename", file.name.take(255))
            put("mime_type", mime)
            put("size_bytes", bytes.size)
        }
        val created = request("POST", "/api/v1/media/uploads", createBody)
        val attachmentId = created.optString("attachment_id").takeIf { it.isNotBlank() } ?: return null
        val uploadUrl = created.optString("upload_url").takeIf { it.isNotBlank() } ?: return null
        val headers = created.optJSONArray("headers")
        val conn = (URL(uploadUrl).openConnection() as HttpURLConnection).apply {
            requestMethod = created.optString("method", "PUT").ifBlank { "PUT" }
            connectTimeout = 15000
            readTimeout = 30000
            doOutput = true
            if (headers != null) {
                for (i in 0 until headers.length()) {
                    val h = headers.optJSONObject(i) ?: continue
                    val name = h.optString("name")
                    val value = h.optString("value")
                    if (name.isNotBlank()) setRequestProperty(name, value)
                }
            }
        }
        try {
            conn.outputStream.use { it.write(bytes) }
            val code = conn.responseCode
            if (code !in 200..299) return null
        } finally {
            conn.disconnect()
        }
        request("POST", "/api/v1/media/uploads/$attachmentId/complete", JSONObject())
        return attachmentId
    }

    override suspend fun updateMeProfile(
        displayName: String?,
        bio: String?,
        avatarLocalPath: String?,
        avatarUrl: String?,
    ): Result<UserProfile> = call {
        require(tokenProvider()?.isNotBlank() == true) { "未登录或会话已失效" }
        fun basePatch(): JSONObject = JSONObject().apply {
            if (displayName != null) put("display_name", displayName)
            if (bio != null) put("bio", bio)
            if (avatarUrl != null) put("avatar_url", avatarUrl)
        }
        var attachmentId: String? = null
        val remoteAvatarUrl = avatarUrl ?: avatarLocalPath?.takeIf { it.startsWith("http://") || it.startsWith("https://") }
        if (remoteAvatarUrl == null && !avatarLocalPath.isNullOrBlank()) {
            attachmentId = runCatching { uploadAvatarAttachment(avatarLocalPath) }.getOrNull()
        }
        val patch = basePatch().apply {
            if (remoteAvatarUrl != null) put("avatar_url", remoteAvatarUrl)
            if (attachmentId != null) put("avatar_attachment_id", attachmentId)
        }
        val response = try {
            request("PATCH", "/api/v1/me", patch)
        } catch (error: ApiException) {
            // 头像上传 / 绑定失败时仍保留昵称与签名更新，不阻塞本地资料补全
            if (patch.has("avatar_attachment_id")) {
                request("PATCH", "/api/v1/me", basePatch())
            } else {
                throw error
            }
        }
        toSelfProfile(response)
    }

    override suspend fun logoutRemote(refreshToken: String?): Result<Unit> = call {
        val body = JSONObject().apply {
            put("refresh_token", refreshToken ?: JSONObject.NULL)
        }
        request("POST", "/api/v1/auth/logout", body)
        Unit
    }

    // ------------------------------------------------------------------ Virtual contact impersonation / POV social

    override suspend fun impersonate(virtualId: String, conversationId: String, text: String): Result<Unit> = call {
        val body = JSONObject().apply {
            put("client_msg_id", UUID.randomUUID().toString())
            put("conversation_id", conversationId)
            put("content_type", "text")
            put("content", text)
        }
        request("POST", "/api/v1/virtual-contacts/${enc(virtualId)}/impersonate", body)
        Unit
    }

    override suspend fun fetchVirtualFriends(virtualId: String): Result<List<VirtualFriend>> = call {
        val json = request("GET", "/api/v1/virtual-contacts/${enc(virtualId)}/friends")
        json.items().map { item ->
            val user = item.optJSONObject("user") ?: item
            VirtualFriend(
                id = user.optString("id").ifBlank { item.optString("user_id") },
                name = user.optString("display_name").ifBlank { user.optString("name") },
                avatarPath = user.textOrNull("avatar_url"),
                subtitle = user.optString("rain_id"),
                isVirtual = user.optBoolean("is_virtual", false),
            )
        }.filter { it.id.isNotBlank() }
    }

    private fun parseVirtualRequest(json: JSONObject, virtualId: String): VirtualFriendRequest? {
        val id = json.optString("id").takeIf { it.isNotBlank() } ?: return null
        val other = when {
            json.optJSONObject("requester") != null && json.optJSONObject("addressee") != null -> {
                val requester = json.optJSONObject("requester")!!
                val addressee = json.optJSONObject("addressee")!!
                // 若 addressee 是虚拟联系人自己，则是收到的申请；否则是发出的申请
                val isVirtualAddressee = addressee.optBoolean("is_virtual", false) ||
                    addressee.optString("id") == virtualId
                if (isVirtualAddressee) {
                    Triple(requester.optString("display_name"), VirtualRequestDirection.Incoming, addressee)
                } else {
                    Triple(addressee.optString("display_name"), VirtualRequestDirection.Outgoing, requester)
                }
            }
            else -> Triple(json.optString("name"), VirtualRequestDirection.Incoming, json)
        }
        val status = when (json.optString("status").lowercase()) {
            "accepted" -> FriendRequestStatus.Accepted
            "rejected" -> FriendRequestStatus.Rejected
            else -> FriendRequestStatus.Pending
        }
        return VirtualFriendRequest(
            id = id,
            virtualId = virtualId,
            name = other.first.ifBlank { "好友" },
            note = json.textOrNull("message") ?: "",
            direction = other.second,
            status = status,
            createdAt = System.currentTimeMillis(),
        )
    }

    override suspend fun fetchVirtualFriendRequests(virtualId: String): Result<List<VirtualFriendRequest>> = call {
        val json = request("GET", "/api/v1/virtual-contacts/${enc(virtualId)}/friend-requests")
        json.items().mapNotNull { parseVirtualRequest(it, virtualId) }
    }

    override suspend fun createVirtualFriendRequest(virtualId: String, target: String, note: String): Result<Unit> = call {
        val body = JSONObject().apply {
            val trimmed = target.trim()
            if (trimmed.matches(Regex("^[0-9a-fA-F-]{36}$"))) put("user_id", trimmed) else put("rain_id", trimmed.lowercase())
            if (note.isNotBlank()) put("message", note.trim().take(100))
        }
        request("POST", "/api/v1/virtual-contacts/${enc(virtualId)}/friend-requests", body)
        Unit
    }

    override suspend fun respondVirtualFriendRequest(virtualId: String, requestId: String, accept: Boolean): Result<Unit> = call {
        val action = if (accept) "accept" else "reject"
        request("POST", "/api/v1/virtual-contacts/${enc(virtualId)}/friend-requests/${enc(requestId)}/$action", JSONObject())
        Unit
    }

    // ------------------------------------------------------------------ Legacy local-first placeholders

    override suspend fun fetchConversations(): Result<List<Conversation>> = call {
        request("GET", "/api/v1/conversations", auth = false).items().map { it.toConversation() }
    }

    override suspend fun pushMessage(conversationId: String, message: Message): Result<Message> = call {
        val json = request("POST", "/api/v1/conversations/${enc(conversationId)}/messages", message.toJson(), auth = false)
        (json.optJSONObject("message") ?: json).toMessage()
    }

    override suspend fun fetchContacts(): Result<List<Contact>> = call {
        request("GET", "/api/v1/contacts", auth = false).items().map { it.toContact() }
    }

    override suspend fun submitFriendRequest(name: String, note: String): Result<FriendRequest> = call {
        val body = JSONObject().apply {
            put("name", name)
            put("note", note)
        }
        request("POST", "/api/v1/friend-requests", body, auth = false).toFriendRequest()
    }

    override suspend fun fetchGroups(): Result<List<Group>> = call {
        request("GET", "/api/v1/groups", auth = false).items().map { it.toGroup() }
    }

    override suspend fun fetchMoments(): Result<List<Moment>> = call {
        request("GET", "/api/v1/moments", auth = false).items().map { it.toMoment() }
    }

    override suspend fun publishMoment(moment: Moment): Result<Moment> = call {
        val json = request("POST", "/api/v1/moments", moment.toJson(), auth = false)
        (json.optJSONObject("moment") ?: json).toMoment()
    }

    override suspend fun fetchVirtualContacts(): Result<List<VirtualContact>> = call {
        request("GET", "/api/v1/virtual-contacts", auth = false).items().map { it.toVirtualContact() }
    }

    override suspend fun fetchMemories(virtualId: String): Result<List<VirtualMemory>> = call {
        request("GET", "/api/v1/virtual-contacts/${enc(virtualId)}/memories", auth = false).items().map { it.toVirtualMemory() }
    }

    override suspend fun pushLog(virtualId: String, entry: VirtualLogEntry): Result<Unit> = call {
        request("POST", "/api/v1/virtual-contacts/${enc(virtualId)}/logs", entry.toJson(), auth = false)
        Unit
    }
}
