package com.zakchat.android.platform

import com.zakchat.android.BuildConfig
import com.zakchat.android.data.remote.ApiException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder

/**
 * 平台补充接口客户端（与 `HttpZakChatApi` 相同的鉴权 / 错误信封 / 401 单飞刷新语义）。
 * 仅覆盖 WP-3 所需、尚未进入 `ZakChatApi` 的账号安全接口：
 * - GET /api/v1/me/devices（若有；缺省回退到 GET /api/v1/sync/bootstrap 的 devices 字段）
 * - DELETE /api/v1/me/devices/{device_id}
 * - PUT /api/v1/me/password
 * - DELETE /api/v1/me/account（契约需求，当前服务端未实现时返回明确不支持错误）
 */
internal class PlatformApi(
    private val baseUrlProvider: () -> String,
    private val accessTokenProvider: () -> String?,
    private val refreshTokens: suspend () -> Boolean,
    private val onUnauthorized: suspend () -> Unit,
) {
    private fun enc(value: String): String = URLEncoder.encode(value, "UTF-8")

    private suspend fun request(
        method: String,
        path: String,
        body: JSONObject? = null,
        query: List<Pair<String, String>> = emptyList(),
        allowRefresh: Boolean = true,
        connectTimeoutMs: Int = 8000,
        readTimeoutMs: Int = 20000,
    ): String = withContext(Dispatchers.IO) {
        var attempt = 0
        while (true) {
            attempt += 1
            val base = baseUrlProvider().trim().trimEnd('/')
            if (base.isEmpty()) throw ApiException("network_error", "未配置服务端地址")
            val urlText = buildString {
                append(base)
                append(path)
                if (query.isNotEmpty()) {
                    append('?')
                    append(query.joinToString("&") { (k, v) -> "${enc(k)}=${enc(v)}" })
                }
            }
            val conn = try {
                URL(urlText).openConnection() as HttpURLConnection
            } catch (e: IOException) {
                throw ApiException("network_error", "无法连接服务端：${e.message ?: "网络错误"}", httpStatus = 0)
            }
            try {
                conn.requestMethod = method
                conn.connectTimeout = connectTimeoutMs
                conn.readTimeout = readTimeoutMs
                conn.instanceFollowRedirects = BuildConfig.DEBUG
                conn.setRequestProperty("Accept", "application/json")
                accessTokenProvider()?.takeIf { it.isNotBlank() }?.let {
                    conn.setRequestProperty("Authorization", "Bearer $it")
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
                val error = parseError(code, text, conn.headerFields.filterKeys { it != null })
                if (code == 401 && allowRefresh && attempt == 1) {
                    if (refreshTokens()) continue
                    runCatching { onUnauthorized() }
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
        @Suppress("UNREACHABLE_CODE")
        throw IllegalStateException("unreachable")
    }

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

    suspend fun fetchDevices(): List<DeviceInfo> {
        return try {
            val text = request("GET", "/api/v1/me/devices")
            val trimmed = text.trim()
            if (trimmed.startsWith("[")) {
                parseDeviceArray(JSONArray(trimmed))
            } else {
                parseDeviceListResponse(JSONObject(trimmed))
            }
        } catch (e: ApiException) {
            if (e.httpStatus == 404 || e.httpStatus == 405 || e.code == "not_found") {
                fetchDevicesFromBootstrap()
            } else {
                throw e
            }
        }
    }

    /** 当前服务端只提供 bootstrap.devices；该 GET 为只读，不修改本地同步状态。 */
    private suspend fun fetchDevicesFromBootstrap(): List<DeviceInfo> {
        val text = request("GET", "/api/v1/sync/bootstrap", readTimeoutMs = 30000)
        val json = runCatching { JSONObject(text) }.getOrElse {
            throw ApiException("bad_request", "设备列表响应格式错误", httpStatus = 502)
        }
        return parseDeviceArray(json.optJSONArray("devices"))
    }

    suspend fun removeDevice(deviceId: String) {
        request("DELETE", "/api/v1/me/devices/${enc(deviceId)}")
    }

    suspend fun changePassword(oldPassword: String, newPassword: String) {
        val body = JSONObject().apply {
            put("old_password", oldPassword)
            put("new_password", newPassword)
        }
        request("PUT", "/api/v1/me/password", body = body)
    }

    suspend fun deleteAccount(password: String) {
        try {
            request(
                "DELETE",
                "/api/v1/me/account",
                body = JSONObject().apply { put("password", password) },
            )
        } catch (e: ApiException) {
            if (e.httpStatus == 404 || e.httpStatus == 405) {
                throw AccountValidation.accountDeleteUnsupportedError(e.httpStatus)
            }
            throw e
        }
    }
}
