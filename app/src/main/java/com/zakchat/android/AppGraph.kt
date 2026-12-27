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
import com.zakchat.android.data.remote.MediaUploader
import com.zakchat.android.data.remote.MobileImSdkRealtimeAdapter
import com.zakchat.android.data.remote.SessionStore
import com.zakchat.android.data.remote.WsRealtimeTransport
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
import com.zakchat.android.data.repository.LocalVirtualSocialRepository
import com.zakchat.android.data.repository.MediaRepository
import com.zakchat.android.data.repository.MomentRepository
import com.zakchat.android.data.repository.SettingsRepository
import com.zakchat.android.data.repository.VirtualContactRepository
import com.zakchat.android.data.repository.VirtualSocialRepository
import com.zakchat.android.data.sync.SyncManager
import com.zakchat.android.domain.VirtualContactEngine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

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

    fun clearCache() { _ids.value = emptySet() }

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

/** 应用依赖图：真实 API 客户端 + SQLite 缓存仓库 + 同步管理器 + 实时通道 + 内存草稿。 */
class AppGraph(val application: Application) {
    val store = LocalStore(application)
    val settings: SettingsRepository = LocalSettingsRepository(application)
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    val session = SessionStore(application)

    private var authImpl: LocalAuthRepository? = null

    val api: ZakChatApi = HttpZakChatApi(
        baseUrlProvider = { settings.settings.value.apiBaseUrl },
        accessTokenProvider = { session.accessToken() },
        myUserIdProvider = { session.currentUserId() },
        onRefresh = { authImpl?.refreshAccessToken() ?: false },
        onSessionExpired = { scope.launch { authImpl?.expireSession() } },
    )
    val uploader = MediaUploader(api)

    private val chatImpl = LocalChatRepository(store, api, session, uploader, scope)
    private val virtualImpl = LocalVirtualContactRepository(store, api, session, uploader, scope)
    private val contactImpl = LocalContactRepository(store, api, session) {
        virtualImpl.virtualContacts.value.map { it.id }.toSet()
    }
    private val groupImpl = LocalGroupRepository(store, api, session)
    private val momentImpl = LocalMomentRepository(store, api, uploader)
    private val authRepo = LocalAuthRepository(store, api, session, uploader).also { authImpl = it }

    val auth: AuthRepository = authRepo
    val chat: ChatRepository = chatImpl
    val contacts: ContactRepository = contactImpl
    val groups: GroupRepository = groupImpl
    val moments: MomentRepository = momentImpl
    val virtualContacts: VirtualContactRepository = virtualImpl
    private val socialImpl = LocalVirtualSocialRepository(
        store = store,
        api = api,
        contactsProvider = { contactImpl.contacts.value },
        virtualsProvider = { virtualImpl.virtualContacts.value },
    )
    val virtualSocial: VirtualSocialRepository = socialImpl
    val media: MediaRepository = LocalMediaRepository(application)

    val wsRealtime = WsRealtimeTransport(
        baseUrlProvider = { settings.settings.value.apiBaseUrl },
        tokenProvider = { session.accessToken() },
    )
    val imSidecar = MobileImSdkRealtimeAdapter(api, session)
    val sync = SyncManager(
        scope = scope,
        api = api,
        session = session,
        store = store,
        auth = auth,
        chat = chat,
        contacts = contacts,
        groups = groups,
        moments = moments,
        virtualContacts = virtualContacts,
        ws = wsRealtime,
        imSidecar = imSidecar,
    )

    // G2：Coil 仅作为非 UI 图片加载基础设施（默认内存缓存 + 磁盘缓存），图片展示仍由 mochi 内容槽承载
    val imageLoader: ImageLoader = ImageLoader.Builder(application)
        .okHttpClient(com.zakchat.android.data.ServerPolicy.mediaClient())
        .build()
    val engine = VirtualContactEngine(this)
    val chatDrafts = ChatDraftStore()
    val momentDrafts = MomentDraftStore()
    val favorites = FavoritesStore(store)
    val editor = EditorSession(this)

    private var booted = false

    init {
        authRepo.onLoggedIn = { handleLoggedIn() }
        authRepo.onLoggedOut = { handleLoggedOut() }
        // 虚拟联系人 → 会话/联系人 跨仓库回调（P3 真实服务端链路）
        virtualImpl.onRemoteMessage = { message -> chatImpl.upsertRemoteMessage(message) }
        virtualImpl.onOwnedCreated = {
            runCatching { contactImpl.refresh() }
            runCatching { chatImpl.refresh() }
            sync.requestSync()
        }
        virtualImpl.onOwnedChanged = {
            runCatching { contactImpl.refresh() }
            runCatching { chatImpl.pullConversations() }
        }
    }

    /** 应用启动：恢复本地会话（离线时保留缓存进入应用，同步层自动重试）。 */
    suspend fun boot() {
        if (booted) return
        booted = true
        auth.restore()
    }

    private suspend fun handleLoggedIn() {
        chatImpl.reload()
        contactImpl.reload()
        groupImpl.reload()
        momentImpl.reload()
        virtualImpl.reload()
        sync.start()
        sync.requestSync()
    }

    /** 登出/会话失效：停止同步、清空本账号 SQLite 数据与本地媒体，保留应用设置。 */
    private suspend fun handleLoggedOut() {
        sync.stop()
        store.clearAll()
        socialImpl.clearCache()
        favorites.clearCache()
        runCatching { media.clearMedia() }
        chatImpl.reload()
        contactImpl.reload()
        groupImpl.reload()
        momentImpl.reload()
        virtualImpl.reload()
        chatDrafts.attachments.value.keys.toList().forEach { chatDrafts.clear(it) }
        momentDrafts.clear()
        editor.finish()
    }

    fun requestSync() {
        sync.requestSync()
    }

    suspend fun logout() {
        auth.logout()
    }

    suspend fun deleteVirtualContact(virtualId: String) {
        chat.conversations.value.filter { it.peerId == virtualId }.forEach { chat.deleteConversation(it.id) }
        virtualContacts.delete(virtualId)
    }

    fun findContact(id: String?): Contact? = id?.let { key -> contacts.contacts.value.firstOrNull { it.id == key } }
    fun findVirtual(id: String?): VirtualContact? = id?.let { key -> virtualContacts.virtualContacts.value.firstOrNull { it.id == key } }
    fun findGroup(id: String?): Group? = id?.let { key -> groups.groups.value.firstOrNull { it.id == key } }
    fun findConversation(id: String?): Conversation? = id?.let { key -> chat.conversations.value.firstOrNull { it.id == key } }
}
