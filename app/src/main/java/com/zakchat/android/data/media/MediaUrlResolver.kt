package com.zakchat.android.data.media

import com.zakchat.android.data.local.LocalStore
import com.zakchat.android.data.remote.ZakChatApi
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.util.concurrent.ConcurrentHashMap

/**
 * 媒体地址刷新器：短时签名 URL 过期或加载失败时，通过
 * `GET /api/v1/media/{attachment_id}` 换取新的访问地址并持久化到本地 KV，
 * 下次启动/重新打开页面优先使用最近一次有效地址。
 */
class MediaUrlResolver(
    private val api: ZakChatApi,
    private val store: LocalStore,
) {
    private val mutex = Mutex()
    private val memory = ConcurrentHashMap<String, String>()

    private fun key(id: String) = "media_url_$id"

    fun cached(attachmentId: String?): String? {
        val id = attachmentId?.takeIf { it.isNotBlank() } ?: return null
        return memory[id]?.takeIf { it.isNotBlank() }
            ?: store.kvGet(key(id))?.takeIf { it.isNotBlank() }?.also { memory[id] = it }
    }

    suspend fun refresh(attachmentId: String): String? = mutex.withLock {
        val result = runCatching { api.fetchAttachment(attachmentId) }.getOrNull() ?: return@withLock null
        val url = result.url?.takeIf { it.isNotBlank() } ?: return@withLock null
        memory[attachmentId] = url
        store.kvPut(key(attachmentId), url)
        url
    }

    fun clear() {
        memory.clear()
    }
}
