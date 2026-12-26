package com.zakchat.android

import android.app.Application
import coil.ImageLoader
import com.zakchat.android.data.local.LocalStore
import com.zakchat.android.data.media.LocalMediaRepository
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.remote.HttpZakChatApi
import com.zakchat.android.data.remote.ZakChatApi
import com.zakchat.android.data.repository.AuthRepository
import com.zakchat.android.data.repository.ChatRepository
import com.zakchat.android.data.repository.ContactRepository
import com.zakchat.android.data.repository.GroupRepository
import com.zakchat.android.data.repository.LocalAuthRepository
import com.zakchat.android.data.repository.LocalChatRepository
import com.zakchat.android.data.repository.LocalContactRepository
import com.zakchat.android.data.repository.LocalGroupRepository
import com.zakchat.android.data.repository.LocalMomentRepository
import com.zakchat.android.data.repository.LocalSettingsRepository
import com.zakchat.android.data.repository.LocalVirtualContactRepository
import com.zakchat.android.data.repository.MediaRepository
import com.zakchat.android.data.repository.MomentRepository
import com.zakchat.android.data.repository.LocalVirtualSocialRepository
import com.zakchat.android.data.repository.SettingsRepository
import com.zakchat.android.data.repository.VirtualContactRepository
import com.zakchat.android.data.repository.VirtualSocialRepository
import com.zakchat.android.domain.VirtualContactEngine
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/** 图片编辑页的来源：聊天会话附件或朋友圈发布草稿（owner 批准的 G1 方案 C）。 */
sealed interface EditorTarget {
    data class Chat(val conversationId: String) : EditorTarget
    data object Moments : EditorTarget
}

data class EditorRequest(val target: EditorTarget, val sources: List<String>)

/**
 * 图片编辑会话：记录来源图（content:// 或本地路径）与目标草稿；
 * 每张编辑完成后立即追加到目标草稿（聊天附件 / 朋友圈图片），未保存的当前图片在返回时丢弃。
 */
class EditorSession(private val graph: AppGraph) {
    private val _request = MutableStateFlow<EditorRequest?>(null)
    val request: StateFlow<EditorRequest?> = _request.asStateFlow()

    fun start(target: EditorTarget, sources: List<String>) {
        if (sources.isEmpty()) return
        _request.value = EditorRequest(target, sources)
    }

    fun addResult(target: EditorTarget, attachment: Attachment) {
        when (target) {
            is EditorTarget.Chat -> graph.chatDrafts.add(target.conversationId, listOf(attachment))
            EditorTarget.Moments -> graph.momentDrafts.add(listOf(attachment))
        }
    }

    fun finish() {
        _request.value = null
    }
}

/** 聊天输入框待发送附件（内存草稿，发送或清空后释放）。 */
class ChatDraftStore {
    private val _attachments = MutableStateFlow<Map<String, List<Attachment>>>(emptyMap())
    val attachments: StateFlow<Map<String, List<Attachment>>> = _attachments.asStateFlow()

    fun add(conversationId: String, items: List<Attachment>) {
        if (items.isEmpty()) return
        _attachments.update { current ->
            current + (conversationId to ((current[conversationId] ?: emptyList()) + items))
        }
    }

    fun remove(conversationId: String, attachmentId: String) {
        _attachments.update { current ->
            current + (conversationId to (current[conversationId] ?: emptyList()).filterNot { it.id == attachmentId })
        }
    }

    fun clear(conversationId: String) {
        _attachments.update { it - conversationId }
    }
}

/** 分享面板「收藏」：把消息 / 朋友圈 / 文件收藏到本机列表（键形如 message:<id>、moment:<id>）。 */
class FavoritesStore(private val store: LocalStore) {
    private val _ids = MutableStateFlow(load())
    val ids: StateFlow<Set<String>> = _ids.asStateFlow()

    private fun load(): Set<String> =
        store.kvGet("favorites")?.split('\n')?.map { it.trim() }?.filter { it.isNotEmpty() }?.toSet().orEmpty()

    fun toggle(key: String): Boolean {
        val current = _ids.value
        val nowFavorite = key !in current
        val next = if (nowFavorite) current + key else current - key
        store.kvPut("favorites", next.joinToString("\n"))
        _ids.value = next
        return nowFavorite
    }
}

/** 朋友圈发布页图片草稿（支持排序与移除）。 */
class MomentDraftStore {
    private val _images = MutableStateFlow<List<Attachment>>(emptyList())
    val images: StateFlow<List<Attachment>> = _images.asStateFlow()

    fun add(items: List<Attachment>) {
        if (items.isEmpty()) return
        _images.update { it + items }
    }

    fun remove(attachmentId: String) {
        _images.update { list -> list.filterNot { it.id == attachmentId } }
    }

    fun move(from: Int, to: Int) {
        _images.update { list ->
            if (from !in list.indices || to !in list.indices || from == to) list
            else list.toMutableList().apply { add(to, removeAt(from)) }
        }
    }

    fun clear() {
        _images.value = emptyList()
    }
}

/** 应用依赖图：本地缓存仓库 + 远端 API 占位 + 规则引擎 + 内存草稿。 */
class AppGraph(val application: Application) {
    val store = LocalStore(application)
    val settings: SettingsRepository = LocalSettingsRepository(application)
    val api: ZakChatApi = HttpZakChatApi(
        baseUrlProvider = { settings.settings.value.apiBaseUrl },
        tokenProvider = { store.kvGet(LocalAuthRepository.KEY_ACCESS_TOKEN) },
    )
    val auth: AuthRepository = LocalAuthRepository(store, api)
    val chat: ChatRepository = LocalChatRepository(store, api)
    val contacts: ContactRepository = LocalContactRepository(store, api)
    val groups: GroupRepository = LocalGroupRepository(store, api)
    val moments: MomentRepository = LocalMomentRepository(store, api) { auth.profile.value }
    val virtualContacts: VirtualContactRepository = LocalVirtualContactRepository(store, api)
    val virtualSocial: VirtualSocialRepository = LocalVirtualSocialRepository(
        store = store,
        api = api,
        contactsProvider = { contacts.contacts.value },
        virtualsProvider = { virtualContacts.virtualContacts.value },
    )
    val media: MediaRepository = LocalMediaRepository(application)
    // G2：Coil 仅作为非 UI 图片加载基础设施（默认内存缓存 + 磁盘缓存），图片展示仍由 mochi 内容槽承载
    val imageLoader: ImageLoader = ImageLoader.Builder(application).build()
    val engine = VirtualContactEngine(this)
    val chatDrafts = ChatDraftStore()
    val momentDrafts = MomentDraftStore()
    val favorites = FavoritesStore(store)
    val editor = EditorSession(this)

    suspend fun deleteVirtualContact(virtualId: String) {
        chat.conversations.value.filter { it.peerId == virtualId }.forEach { chat.deleteConversation(it.id) }
        virtualContacts.delete(virtualId)
    }

    fun findContact(id: String?): Contact? = id?.let { key -> contacts.contacts.value.firstOrNull { it.id == key } }
    fun findVirtual(id: String?): VirtualContact? = id?.let { key -> virtualContacts.virtualContacts.value.firstOrNull { it.id == key } }
    fun findGroup(id: String?): Group? = id?.let { key -> groups.groups.value.firstOrNull { it.id == key } }
    fun findConversation(id: String?): Conversation? = id?.let { key -> chat.conversations.value.firstOrNull { it.id == key } }
}
