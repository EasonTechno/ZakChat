package com.zakchat.android.ui.groups

import com.zakchat.android.AppGraph
import com.zakchat.android.BuildConfig
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.data.remote.parseIsoTime
import com.zakchat.android.data.repository.LocalAuthRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.SocketTimeoutException
import java.net.URL
import java.net.URLEncoder
import java.net.UnknownHostException

/**
 * 群管理专用 REST 客户端（仅 `ui/groups` 位面使用，不扩展共享的 `ZakChatApi`）。
 *
 * 覆盖现有服务端已提供、但共享数据层未暴露的能力：
 * - 完整群详情（`avatar_url`/`member_count`/`max_members`/`my_role`）
 * - 完整成员列表（`group_nickname`/`muted_until`/`joined_at`/`left_at`，分页）
 * - 群头像 `PATCH /groups/{id} {avatar_attachment_id}`
 * - 成员角色/群昵称/禁言与解禁（`muted_until: null`）`PATCH /groups/{id}/members/{uid}`
 * - 移除成员 `DELETE /groups/{id}/members/{uid}`
 *
 * 复用应用的 access token；401 时触发单飞刷新后重试一次，错误统一映射为 [ApiException]。
 */
class GroupAdminApi(private val graph: AppGraph) {

    private fun enc(value: String): String = URLEncoder.encode(value, "UTF-8")

    private fun buildUrl(path: String, query: List<Pair<String, String>> = emptyList()): String {
        val base = graph.api.baseUrl.trim().trimEnd('/')
        if (base.isEmpty()) throw ApiException("network_error", "未配置服务端地址")
        val url = base + path
        if (query.isEmpty()) return url
        return url + "?" + query.joinToString("&") { (k, v) -> "${enc(k)}=${enc(v)}" }
    }

    private suspend fun refreshToken(): Boolean =
        (graph.auth as? LocalAuthRepository)?.refreshAccessToken() ?: false

    private suspend fun expireSession() {
        (graph.auth as? LocalAuthRepository)?.expireSession()
    }

    private suspend fun execute(
        method: String,
        path: String,
        query: List<Pair<String, String>> = emptyList(),
        body: JSONObject? = null,
    ): String = withContext(Dispatchers.IO) {
        var attempt = 0
        while (true) {
            attempt += 1
            val url = try {
                URL(buildUrl(path, query))
            } catch (e: IOException) {
                throw ApiException("network_error", "服务端地址无效", httpStatus = 0)
            }
            val conn = try {
                url.openConnection() as HttpURLConnection
            } catch (e: IOException) {
                throw ApiException("network_error", "无法连接服务端：${e.message ?: "网络错误"}", httpStatus = 0)
            }
            try {
                conn.instanceFollowRedirects = BuildConfig.DEBUG
                conn.requestMethod = method
                conn.connectTimeout = 8000
                conn.readTimeout = 30000
                conn.setRequestProperty("Accept", "application/json")
                val token = graph.session.accessToken()
                if (!token.isNullOrBlank()) {
                    conn.setRequestProperty("Authorization", "Bearer $token")
                }
                if (body != null) {
                    conn.doOutput = true
                    conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
                    conn.outputStream.use { out -> out.write(body.toString().toByteArray(Charsets.UTF_8)) }
                }
                val code = conn.responseCode
                val text = (if (code in 200..299) conn.inputStream else conn.errorStream)
                    ?.bufferedReader(Charsets.UTF_8)?.use { it.readText() }.orEmpty()
                if (code in 200..299) return@withContext text
                val error = parseError(code, text)
                if (code == 401 && attempt == 1) {
                    if (refreshToken()) continue
                    runCatching { expireSession() }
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
        @Suppress("UNREACHABLE_CODE")
        ""
    }

    private fun parseError(status: Int, text: String): ApiException {
        val json = runCatching { JSONObject(text) }.getOrNull()
        val err = json?.optJSONObject("error")
        val code = err?.optString("code", "").orEmpty().ifBlank {
            when (status) {
                401 -> "unauthorized"
                403 -> "forbidden"
                404 -> "not_found"
                409 -> "conflict"
                422 -> "validation_error"
                else -> "http_$status"
            }
        }
        val message = err?.optString("message", "").orEmpty().ifBlank { "HTTP $status" }
        val details = err?.optJSONObject("details")
        val requestId = err?.optString("request_id", "").orEmpty().ifBlank { null }
        return ApiException(code, message, status, details, requestId)
    }

    private fun JSONObject.strOrNull(key: String): String? =
        if (has(key) && !isNull(key)) optString(key).takeIf { it.isNotBlank() } else null

    private fun parseDetail(obj: JSONObject): GroupAdminDetail = GroupAdminDetail(
        id = obj.optString("id"),
        conversationId = obj.optString("conversation_id"),
        name = obj.optString("name"),
        avatarUrl = obj.strOrNull("avatar_url"),
        ownerId = obj.optString("owner_id"),
        announcement = obj.optString("announcement"),
        maxMembers = obj.optInt("max_members", 500),
        memberCount = obj.optInt("member_count", 0),
        myRole = obj.optString("my_role", "member"),
        createdAtMs = parseIsoTime(obj.strOrNull("created_at")),
        updatedAtMs = parseIsoTime(obj.strOrNull("updated_at")),
        dissolved = obj.strOrNull("deleted_at") != null,
    )

    private fun parseMember(obj: JSONObject): GroupAdminMember {
        val user = obj.optJSONObject("user") ?: JSONObject()
        return GroupAdminMember(
            userId = user.optString("id").ifBlank { obj.optString("user_id") },
            displayName = user.optString("display_name"),
            zakId = user.optString("zak_id"),
            avatarUrl = user.strOrNull("avatar_url"),
            role = obj.optString("role", "member"),
            groupNickname = obj.strOrNull("group_nickname"),
            mutedUntilMs = parseIsoTime(obj.strOrNull("muted_until")).takeIf { it > 0L },
            joinedAtMs = parseIsoTime(obj.strOrNull("joined_at")),
            leftAtMs = parseIsoTime(obj.strOrNull("left_at")).takeIf { it > 0L },
            isVirtual = user.optBoolean("is_virtual", false),
        )
    }

    /** 群详情（GET /api/v1/groups/{id}）。 */
    suspend fun fetchDetail(groupId: String): GroupAdminDetail {
        val body = execute("GET", "/api/v1/groups/${enc(groupId)}")
        return parseDetail(JSONObject(body))
    }

    /** 完整成员列表（GET /api/v1/groups/{id}/members，自动翻页）。 */
    suspend fun fetchMembers(groupId: String): List<GroupAdminMember> {
        val out = ArrayList<GroupAdminMember>()
        var cursor: String? = null
        var page = 0
        while (page < 30) {
            page += 1
            val query = ArrayList<Pair<String, String>>(2)
            query += "limit" to "100"
            if (cursor != null) query += "cursor" to cursor
            val body = execute("GET", "/api/v1/groups/${enc(groupId)}/members", query)
            val json = JSONObject(body)
            val items = json.optJSONArray("items") ?: JSONArray()
            for (i in 0 until items.length()) {
                val item = items.optJSONObject(i) ?: continue
                out += parseMember(item)
            }
            if (!json.optBoolean("has_more", false)) break
            val next = if (json.has("next_cursor") && !json.isNull("next_cursor")) {
                json.optString("next_cursor")
            } else {
                null
            }
            if (next.isNullOrBlank() || next == cursor) break
            cursor = next
        }
        return out
    }

    /** 修改群资料（群头像 `avatar_attachment_id`；群名/公告通常由仓库更新以同步本地缓存）。 */
    suspend fun updateGroupDetail(
        groupId: String,
        name: String? = null,
        announcement: String? = null,
        avatarAttachmentId: String? = null,
    ): GroupAdminDetail {
        val body = JSONObject()
        if (name != null) body.put("name", name)
        if (announcement != null) body.put("announcement", announcement)
        if (avatarAttachmentId != null) body.put("avatar_attachment_id", avatarAttachmentId)
        val response = execute("PATCH", "/api/v1/groups/${enc(groupId)}", body = body)
        return parseDetail(JSONObject(response))
    }

    /**
     * 修改群成员：角色/群昵称/禁言。
     *
     * - `setGroupNickname=true` 时写入群昵称；空字符串表示清空恢复昵称（服务端将 trimmed 空串视为 None）。
     * - `setMutedUntil=true` 时写入禁言截止时间；`mutedUntilMs=null` 发送显式 `null` 解禁。
     */
    suspend fun updateMember(
        groupId: String,
        userId: String,
        role: String? = null,
        groupNickname: String? = null,
        setGroupNickname: Boolean = false,
        mutedUntilMs: Long? = null,
        setMutedUntil: Boolean = false,
    ): GroupAdminMember {
        val body = JSONObject()
        if (role != null) body.put("role", role)
        if (setGroupNickname) body.put("group_nickname", groupNickname.orEmpty())
        if (setMutedUntil) {
            if (mutedUntilMs == null) body.put("muted_until", JSONObject.NULL)
            else body.put("muted_until", formatIsoUtc(mutedUntilMs))
        }
        val response = execute(
            "PATCH",
            "/api/v1/groups/${enc(groupId)}/members/${enc(userId)}",
            body = body,
        )
        return parseMember(JSONObject(response))
    }

    /** 移除成员（DELETE /api/v1/groups/{id}/members/{uid}，成功返回 204）。 */
    suspend fun removeMember(groupId: String, userId: String) {
        execute("DELETE", "/api/v1/groups/${enc(groupId)}/members/${enc(userId)}")
    }
}
