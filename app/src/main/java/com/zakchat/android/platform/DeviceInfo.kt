package com.zakchat.android.platform

import com.zakchat.android.data.remote.parseIsoTime
import org.json.JSONArray
import org.json.JSONObject

/** 服务端 Device 视图（GET /me/devices 或 bootstrap.devices 中的一项）。 */
data class DeviceInfo(
    val deviceId: String,
    val platform: String = "android",
    val name: String = "",
    val appVersion: String = "",
    val pushProvider: String = "none",
    val pushEnabled: Boolean = false,
    val lastSeenAt: Long = 0L,
    val createdAt: Long = 0L,
    val revokedAt: Long? = null,
) {
    val isActive: Boolean get() = revokedAt == null

    /** 列表展示用名称；服务端未填写时回落到平台名。 */
    val displayName: String
        get() = name.trim().ifBlank {
            when (platform.lowercase()) {
                "ios" -> "iOS 设备"
                "web" -> "网页端"
                else -> "Android 设备"
            }
        }

    val platformLabel: String
        get() = when (platform.lowercase()) {
            "ios" -> "iOS"
            "web" -> "Web"
            else -> "Android"
        }
}

private fun JSONObject.optStringOrEmpty(key: String): String =
    if (!has(key) || isNull(key)) "" else optString(key, "")

private fun JSONObject.optTime(key: String): Long {
    if (!has(key) || isNull(key)) return 0L
    val raw = optString(key, "")
    if (raw.isBlank()) return 0L
    return if (raw.all { it.isDigit() }) raw.toLongOrNull() ?: 0L else parseIsoTime(raw)
}

fun parseDeviceItem(obj: JSONObject?): DeviceInfo? {
    if (obj == null) return null
    val deviceId = obj.optStringOrEmpty("device_id")
    if (deviceId.isBlank()) return null
    val revokedRaw = obj.optStringOrEmpty("revoked_at")
    return DeviceInfo(
        deviceId = deviceId,
        platform = obj.optStringOrEmpty("platform").ifBlank { "android" },
        name = obj.optStringOrEmpty("name"),
        appVersion = obj.optStringOrEmpty("app_version"),
        pushProvider = obj.optStringOrEmpty("push_provider").ifBlank { "none" },
        pushEnabled = obj.optBoolean("push_enabled", false),
        lastSeenAt = obj.optTime("last_seen_at"),
        createdAt = obj.optTime("created_at"),
        revokedAt = if (revokedRaw.isBlank()) null else obj.optTime("revoked_at").takeIf { it > 0L },
    )
}

fun parseDeviceArray(array: JSONArray?): List<DeviceInfo> {
    if (array == null) return emptyList()
    val out = ArrayList<DeviceInfo>(array.length())
    for (i in 0 until array.length()) {
        out += parseDeviceItem(array.optJSONObject(i)) ?: continue
    }
    return out
}

/** 解析 bootstrap.devices 原始 JSON 数组字符串。 */
fun parseDeviceList(json: String?): List<DeviceInfo> {
    val raw = json?.trim().orEmpty()
    if (raw.isEmpty() || raw == "[]") return emptyList()
    return runCatching { parseDeviceArray(JSONArray(raw)) }.getOrDefault(emptyList())
}

/** 兼容 GET /me/devices 的两种形态：顶层数组或 `{items:[...]}` / `{devices:[...]}`。 */
fun parseDeviceListResponse(obj: JSONObject?): List<DeviceInfo> {
    if (obj == null) return emptyList()
    obj.optJSONArray("items")?.let { return parseDeviceArray(it) }
    obj.optJSONArray("devices")?.let { return parseDeviceArray(it) }
    obj.optJSONArray("data")?.let { return parseDeviceArray(it) }
    return emptyList()
}
