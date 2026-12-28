package com.zakchat.android.data.model

import org.json.JSONArray
import org.json.JSONObject

/** 合并转发的聊天记录条目（群聊保留发送者名）。 */
data class ChatRecordEntry(
    val sender: String,
    val text: String,
    val createdAt: Long = 0L,
    val outgoing: Boolean = false,
    val kind: String = "text",
)

data class ChatRecord(
    val title: String,
    val createdAt: Long = 0L,
    val entries: List<ChatRecordEntry> = emptyList(),
)

/**
 * 聊天记录卡片：以普通文本消息承载结构化 JSON（服务端 text 消息上限 4000 字），
 * 旧客户端会看到可读文本前缀，0.1.6+ 渲染为聊天记录卡片并可点开查看。
 */
object ChatRecordCodec {
    const val PREFIX = "[[ZakChatChatRecord]]"
    private const val MAX_PAYLOAD = 3700
    private const val MAX_ENTRIES = 60
    private const val MAX_TEXT = 120

    fun isRecord(text: String): Boolean = text.startsWith(PREFIX)

    fun encode(record: ChatRecord): String {
        var entries = record.entries.takeLast(MAX_ENTRIES).map { e ->
            e.copy(text = e.text.replace('\n', ' ').trim().take(MAX_TEXT))
        }
        if (entries.isEmpty()) entries = listOf(ChatRecordEntry("系统", "（无内容）"))
        fun build(list: List<ChatRecordEntry>): JSONObject = JSONObject().apply {
            put("v", 1)
            put("title", record.title.take(60))
            put("createdAt", record.createdAt)
            put("entries", JSONArray().apply {
                list.forEach { e ->
                    put(JSONObject().apply {
                        put("s", e.sender.take(32))
                        put("x", e.text)
                        put("t", e.createdAt)
                        put("o", e.outgoing)
                        put("k", e.kind)
                    })
                }
            })
        }
        var payload = build(entries)
        while (payload.toString().length > MAX_PAYLOAD && entries.size > 1) {
            entries = entries.drop(1)
            payload = build(entries)
        }
        var raw = PREFIX + payload.toString()
        if (raw.length > 3990) {
            val short = entries.map { it.copy(text = it.text.take(40)) }
            raw = PREFIX + build(short).toString()
        }
        return raw.take(3990)
    }

    fun decode(text: String): ChatRecord? {
        if (!isRecord(text)) return null
        return runCatching {
            val obj = JSONObject(text.removePrefix(PREFIX))
            val arr = obj.optJSONArray("entries") ?: JSONArray()
            val entries = (0 until arr.length()).mapNotNull { i ->
                val e = arr.optJSONObject(i) ?: return@mapNotNull null
                ChatRecordEntry(
                    sender = e.optString("s", "对方"),
                    text = e.optString("x", ""),
                    createdAt = e.optLong("t", 0L),
                    outgoing = e.optBoolean("o", false),
                    kind = e.optString("k", "text"),
                )
            }
            ChatRecord(
                title = obj.optString("title", "聊天记录"),
                createdAt = obj.optLong("createdAt", 0L),
                entries = entries,
            )
        }.getOrNull()
    }

    fun previewTitle(text: String): String? = decode(text)?.let { "[聊天记录] ${it.title}" }

    fun toPlainText(record: ChatRecord): String = buildString {
        appendLine("聊天记录 · ${record.title}")
        record.entries.forEach { e ->
            append(e.sender)
            append(": ")
            append(e.text)
            append('\n')
        }
    }.trim()
}

/** 便于预览与分享面板展示的标题/摘要（非聊天记录消息返回 null）。 */
fun Message.chatRecord(): ChatRecord? = if (kind == MessageKind.Text) ChatRecordCodec.decode(text) else null
