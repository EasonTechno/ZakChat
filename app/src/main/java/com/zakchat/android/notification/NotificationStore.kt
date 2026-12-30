package com.zakchat.android.notification

import android.content.Context
import android.content.SharedPreferences
import com.zakchat.android.data.ServerPolicy
import org.json.JSONArray
import org.json.JSONObject

/** 通知里展示的一条消息（发送者 + 摘要 + 时间），用于同会话聚合。 */
data class NotificationLine(
    val sender: String,
    val text: String,
    val timestamp: Long,
)

/** 当前仍然展示（或可被更新）的会话通知状态，用于聚合、未读数字与会话 summary。 */
data class ActiveNotification(
    val conversationId: String,
    val title: String,
    val lines: List<NotificationLine>,
    val lastText: String,
    val unread: Int,
    val lastSeq: Long,
    val updatedAt: Long,
)

/**
 * 通知去重与聚合状态持久化（独立 SharedPreferences，登出时清空）：
 * - baseline：当前账号首次建基线的时间；首次启动/登录不通知历史消息；
 * - recentIds：已通知/已见过的消息 id（有界，保留最近 500 条），避免重启与后台同步重复通知；
 * - seen：每会话 lastSeq/lastAt 水位（覆盖未保留在 recentIds 中的旧消息）；
 * - active：当前活跃的会话通知（标题、最近 4 条消息、未读数、最大 seq），供聚合与 summary 使用。
 */
class NotificationStore(context: Context) {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val lock = Any()

    private var recentIds: LinkedHashSet<String> = loadRecentIds()
    private var seen: HashMap<String, ConversationSeen> = loadSeen()
    private var active: LinkedHashMap<String, ActiveNotification> = loadActive()

    var baselineUser: String = prefs.getString(KEY_BASELINE_USER, "").orEmpty()
        private set
    var baselineDone: Boolean = prefs.getBoolean(KEY_BASELINE_DONE, false)
        private set
    var baselineAt: Long = prefs.getLong(KEY_BASELINE_AT, 0L)
        private set

    fun baselineMatches(userId: String): Boolean = synchronized(lock) {
        baselineDone && baselineUser == userId
    }

    fun seenSnapshot(): Map<String, ConversationSeen> = synchronized(lock) { HashMap(seen) }

    fun recentSnapshot(): Set<String> = synchronized(lock) { HashSet(recentIds) }

    /** 保存一次规划结果；baseline=true 时同时落基线用户/时间。 */
    fun savePlan(
        userId: String,
        plan: NotificationPlan,
        baseline: Boolean,
        baselineAt: Long = this.baselineAt,
    ) = synchronized(lock) {
        seen = HashMap(plan.updates)
        val merged = LinkedHashSet<String>(recentIds)
        merged.addAll(plan.observedIds)
        while (merged.size > MAX_RECENT_IDS) {
            val iterator = merged.iterator()
            iterator.next()
            iterator.remove()
        }
        recentIds = merged
        if (baseline) {
            baselineUser = userId
            baselineDone = true
            this.baselineAt = maxOf(baselineAt, 0L)
        }
        persistStateLocked()
    }

    fun activeNotifications(): List<ActiveNotification> = synchronized(lock) { active.values.toList() }

    fun activeFor(conversationId: String): ActiveNotification? = synchronized(lock) { active[conversationId] }

    fun putActive(item: ActiveNotification) = synchronized(lock) {
        active.remove(item.conversationId)
        active[item.conversationId] = item
        while (active.size > MAX_ACTIVE) {
            val oldest = active.values.minByOrNull { it.updatedAt }?.conversationId ?: break
            active.remove(oldest)
        }
        persistActiveLocked()
    }

    fun removeActive(conversationId: String): ActiveNotification? = synchronized(lock) {
        val removed = active.remove(conversationId)
        if (removed != null) persistActiveLocked()
        removed
    }

    fun clearActive() = synchronized(lock) {
        if (active.isNotEmpty()) {
            active = LinkedHashMap()
            persistActiveLocked()
        }
    }

    /** 登出 / 切换账号：清空去重水位与活跃通知状态。 */
    fun reset() = synchronized(lock) {
        recentIds = LinkedHashSet()
        seen = HashMap()
        active = LinkedHashMap()
        baselineUser = ""
        baselineDone = false
        baselineAt = 0L
        prefs.edit().clear().apply()
    }

    private fun loadRecentIds(): LinkedHashSet<String> {
        val out = LinkedHashSet<String>()
        val raw = prefs.getString(KEY_RECENT_IDS, null) ?: return out
        runCatching {
            val array = JSONArray(raw)
            for (i in 0 until array.length()) {
                val id = array.optString(i, "")
                if (id.isNotBlank()) out += id
            }
        }
        return out
    }

    private fun loadSeen(): HashMap<String, ConversationSeen> {
        val out = HashMap<String, ConversationSeen>()
        val raw = prefs.getString(KEY_SEEN, null) ?: return out
        runCatching {
            val obj = JSONObject(raw)
            obj.keys().forEach { key ->
                val item = obj.optJSONObject(key) ?: return@forEach
                out[key] = ConversationSeen(
                    lastSeq = item.optLong("s", -1L),
                    lastAt = item.optLong("a", 0L),
                )
            }
        }
        return out
    }

    private fun loadActive(): LinkedHashMap<String, ActiveNotification> {
        val out = LinkedHashMap<String, ActiveNotification>()
        val raw = prefs.getString(KEY_ACTIVE, null) ?: return out
        runCatching {
            val obj = JSONObject(raw)
            obj.keys().forEach { key ->
                val item = obj.optJSONObject(key) ?: return@forEach
                val lines = ArrayList<NotificationLine>()
                item.optJSONArray("lines")?.let { array ->
                    for (i in 0 until array.length()) {
                        val line = array.optJSONObject(i) ?: continue
                        lines += NotificationLine(
                            sender = line.optString("sender", ""),
                            text = line.optString("text", ""),
                            timestamp = line.optLong("ts", 0L),
                        )
                    }
                }
                out[key] = ActiveNotification(
                    conversationId = key,
                    title = item.optString("title", ""),
                    lines = lines,
                    lastText = item.optString("lastText", ""),
                    unread = item.optInt("unread", 0),
                    lastSeq = item.optLong("lastSeq", -1L),
                    updatedAt = item.optLong("updatedAt", 0L),
                )
            }
        }
        return out
    }

    private fun persistStateLocked() {
        val recentArray = JSONArray()
        recentIds.forEach { recentArray.put(it) }
        val seenObject = JSONObject()
        seen.forEach { (id, state) ->
            seenObject.put(id, JSONObject().apply {
                put("s", state.lastSeq)
                put("a", state.lastAt)
            })
        }
        prefs.edit()
            .putString(KEY_RECENT_IDS, recentArray.toString())
            .putString(KEY_SEEN, seenObject.toString())
            .putString(KEY_BASELINE_USER, baselineUser)
            .putBoolean(KEY_BASELINE_DONE, baselineDone)
            .putLong(KEY_BASELINE_AT, baselineAt)
            .apply()
    }

    private fun persistActiveLocked() {
        val obj = JSONObject()
        active.values.forEach { item ->
            val lines = JSONArray()
            item.lines.forEach { line ->
                lines.put(JSONObject().apply {
                    put("sender", line.sender)
                    put("text", line.text)
                    put("ts", line.timestamp)
                })
            }
            obj.put(item.conversationId, JSONObject().apply {
                put("title", item.title)
                put("lines", lines)
                put("lastText", item.lastText)
                put("unread", item.unread)
                put("lastSeq", item.lastSeq)
                put("updatedAt", item.updatedAt)
            })
        }
        prefs.edit().putString(KEY_ACTIVE, obj.toString()).apply()
    }

    companion object {
        private val PREFS_NAME = "zakchat_notifications" + ServerPolicy.storageSuffix
        private const val KEY_RECENT_IDS = "recent_ids"
        private const val KEY_SEEN = "seen"
        private const val KEY_ACTIVE = "active"
        private const val KEY_BASELINE_USER = "baseline_user"
        private const val KEY_BASELINE_DONE = "baseline_done"
        private const val KEY_BASELINE_AT = "baseline_at"
        const val MAX_RECENT_IDS = 500
        const val MAX_ACTIVE = 30
        const val MAX_LINES_PER_CONVERSATION = 4
    }
}
