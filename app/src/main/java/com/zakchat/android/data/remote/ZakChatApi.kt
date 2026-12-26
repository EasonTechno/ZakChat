package com.zakchat.android.data.remote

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
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualLogEntry
import com.zakchat.android.data.model.VirtualMemory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

class ApiException(message: String, cause: Throwable? = null) : Exception(message, cause)

/**
 * 面向未来 Rust 服务端的接口契约。
 * 约定：JSON camelCase，字段与 data/model 中模型一致；路径前缀 /api/v1。
 */
interface ZakChatApi {
    val baseUrl: String
    suspend fun health(): Result<Unit>
    suspend fun fetchProfile(): Result<UserProfile>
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
 * 仅依赖 JDK HttpURLConnection 的远端客户端占位实现。
 * baseUrl 由设置项提供（默认 http://10.0.2.2:8080，即模拟器访问宿主机）。
 * 服务端未启动或网络不可达时所有调用返回 Result.failure，本地缓存继续工作。
 */
class HttpZakChatApi(private val baseUrlProvider: () -> String) : ZakChatApi {
    override val baseUrl: String get() = baseUrlProvider()

    private suspend fun <T> call(block: () -> T): Result<T> = runCatching { withContext(Dispatchers.IO) { block() } }

    private fun enc(value: String): String = URLEncoder.encode(value, "UTF-8")

    private fun request(method: String, path: String, body: JSONObject? = null): JSONObject {
        val base = baseUrl.trim().trimEnd('/')
        if (base.isEmpty()) throw ApiException("未配置服务端地址")
        val conn = (URL(base + path).openConnection() as HttpURLConnection).apply {
            requestMethod = method
            connectTimeout = 5000
            readTimeout = 8000
            setRequestProperty("Accept", "application/json")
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
            if (code !in 200..299) throw ApiException("HTTP $code ${text.take(120)}")
            return if (text.isBlank()) JSONObject() else JSONObject(text)
        } finally {
            conn.disconnect()
        }
    }

    private fun JSONObject.items(): List<JSONObject> {
        val arr: JSONArray = optJSONArray("items") ?: JSONArray()
        return (0 until arr.length()).mapNotNull { arr.optJSONObject(it) }
    }

    override suspend fun health(): Result<Unit> = call {
        request("GET", "/api/v1/health")
        Unit
    }

    override suspend fun fetchProfile(): Result<UserProfile> = call {
        val json = request("GET", "/api/v1/me")
        (json.optJSONObject("user") ?: json).toUserProfile()
    }

    override suspend fun fetchConversations(): Result<List<Conversation>> = call {
        request("GET", "/api/v1/conversations").items().map { it.toConversation() }
    }

    override suspend fun pushMessage(conversationId: String, message: Message): Result<Message> = call {
        val json = request("POST", "/api/v1/conversations/${enc(conversationId)}/messages", message.toJson())
        (json.optJSONObject("message") ?: json).toMessage()
    }

    override suspend fun fetchContacts(): Result<List<Contact>> = call {
        request("GET", "/api/v1/contacts").items().map { it.toContact() }
    }

    override suspend fun submitFriendRequest(name: String, note: String): Result<FriendRequest> = call {
        val body = JSONObject().apply {
            put("name", name)
            put("note", note)
        }
        request("POST", "/api/v1/friend-requests", body).toFriendRequest()
    }

    override suspend fun fetchGroups(): Result<List<Group>> = call {
        request("GET", "/api/v1/groups").items().map { it.toGroup() }
    }

    override suspend fun fetchMoments(): Result<List<Moment>> = call {
        request("GET", "/api/v1/moments").items().map { it.toMoment() }
    }

    override suspend fun publishMoment(moment: Moment): Result<Moment> = call {
        val json = request("POST", "/api/v1/moments", moment.toJson())
        (json.optJSONObject("moment") ?: json).toMoment()
    }

    override suspend fun fetchVirtualContacts(): Result<List<VirtualContact>> = call {
        request("GET", "/api/v1/virtual-contacts").items().map { it.toVirtualContact() }
    }

    override suspend fun fetchMemories(virtualId: String): Result<List<VirtualMemory>> = call {
        request("GET", "/api/v1/virtual-contacts/${enc(virtualId)}/memories").items().map { it.toVirtualMemory() }
    }

    override suspend fun pushLog(virtualId: String, entry: VirtualLogEntry): Result<Unit> = call {
        request("POST", "/api/v1/virtual-contacts/${enc(virtualId)}/logs", entry.toJson())
        Unit
    }
}
