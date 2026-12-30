package com.zakchat.android.data.sync

import com.zakchat.android.data.local.LocalStore
import com.zakchat.android.data.model.SyncEventItem
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.data.remote.MobileImSdkRealtimeAdapter
import com.zakchat.android.data.remote.SessionStore
import com.zakchat.android.data.remote.WsRealtimeTransport
import com.zakchat.android.data.remote.ZakChatApi
import com.zakchat.android.data.repository.AuthRepository
import com.zakchat.android.data.repository.ChatRepository
import com.zakchat.android.data.repository.ContactRepository
import com.zakchat.android.data.repository.GroupRepository
import com.zakchat.android.data.repository.MomentRepository
import com.zakchat.android.data.repository.SyncStatus
import com.zakchat.android.data.repository.VirtualContactRepository
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withTimeoutOrNull

/**
 * 同步管理器：以 `sync_events` 游标为唯一增量来源。
 * - 首次登录/无游标：`GET /sync/bootstrap` 全量快照 → 再补齐群/朋友圈/好友申请/各会话最新消息
 * - 之后：WS 开发通道（或 MobileIMSDK sidecar）只做唤醒，统一调用 `GET /sync/events?cursor=` 增量拉取，
 *   按事件类型定向刷新对应资源并推进游标；`cursor_expired` 自动重新 bootstrap
 * - 每 [TICK_MS] 轮询一次兜底（断网重连后自动恢复），在线时处理离线待发队列（outbox）
 */
class SyncManager(
    private val scope: CoroutineScope,
    private val api: ZakChatApi,
    private val session: SessionStore,
    private val store: LocalStore,
    private val auth: AuthRepository,
    private val chat: ChatRepository,
    private val contacts: ContactRepository,
    private val groups: GroupRepository,
    private val moments: MomentRepository,
    private val virtualContacts: VirtualContactRepository,
    private val ws: WsRealtimeTransport,
    private val imSidecar: MobileImSdkRealtimeAdapter,
) {
    private val _status = MutableStateFlow<SyncStatus>(SyncStatus.Idle)
    val status: StateFlow<SyncStatus> = _status.asStateFlow()

    private val _realtimeState = MutableStateFlow("idle")
    val realtimeState: StateFlow<String> = _realtimeState.asStateFlow()

    private val syncMutex = Mutex()
    private val wakeSignal = Channel<Unit>(Channel.CONFLATED)
    private var loopJob: Job? = null
    private var immediateJob: Job? = null
    @Volatile
    private var started = false
    @Volatile
    private var lastSyncedAt: Long? = null
    private var tickCount = 0

    @Synchronized
    fun start() {
        if (started) return
        if (session.accessToken().isNullOrBlank()) return
        started = true
        ws.start(
            scope = scope,
            onWake = { wakeSignal.trySend(Unit) },
            onState = { state ->
                _realtimeState.value = state
                _status.update { current ->
                    if (current is SyncStatus.Online) current.copy(realtime = state) else current
                }
            },
        )
        imSidecar.start(
            scope = scope,
            onWake = { wakeSignal.trySend(Unit) },
            onState = { state -> if (_realtimeState.value !in setOf("ws-connected", "ws-connecting")) _realtimeState.value = state },
        )
        loopJob = scope.launch(Dispatchers.IO) {
            while (isActive && started) {
                val woke = withTimeoutOrNull(TICK_MS) { wakeSignal.receive() } != null
                if (!started || !isActive) break
                if (woke) delay(120)
                syncOnce()
            }
        }
        immediateJob = scope.launch(Dispatchers.IO) {
            delay(80)
            if (started) syncOnce()
        }
    }

    @Synchronized
    fun stop() {
        started = false
        immediateJob?.cancel()
        immediateJob = null
        loopJob?.cancel()
        loopJob = null
        ws.stop()
        imSidecar.stop()
        _status.value = SyncStatus.Idle
        _realtimeState.value = "idle"
    }

    /** 手动触发一次同步（下拉刷新也走这里）。 */
    fun requestSync() {
        wakeSignal.trySend(Unit)
    }

    suspend fun syncOnce() {
        if (!session.hasSession()) return
        if (!syncMutex.tryLock()) return
        try {
            _status.value = SyncStatus.Syncing
            val cursor = store.kvGet(KEY_CURSOR)?.toLongOrNull() ?: 0L
            try {
                if (cursor <= 0L) bootstrapFlow() else pullEvents(cursor)
            } catch (e: ApiException) {
                if (e.code == "cursor_expired") {
                    store.kvDelete(KEY_CURSOR)
                    bootstrapFlow()
                } else {
                    throw e
                }
            }
            runCatching { chat.processOutbox() }
            tickCount += 1
            if (tickCount % 5 == 0) runCatching { contacts.refreshRequests() }
            lastSyncedAt = System.currentTimeMillis()
            _status.value = SyncStatus.Online(lastSyncedAt!!, _realtimeState.value)
        } catch (e: ApiException) {
            _status.value = SyncStatus.Offline(e.userMessage(), lastSyncedAt)
        } catch (e: Throwable) {
            _status.value = SyncStatus.Offline(e.message ?: "同步失败", lastSyncedAt)
        } finally {
            syncMutex.unlock()
        }
    }

    private suspend fun bootstrapFlow() {
        val snapshot = api.bootstrap()
        auth.applyRemoteProfile(snapshot.me)
        virtualContacts.applyBootstrap(snapshot.ownedVirtualContacts)
        contacts.applyBootstrapFriends(snapshot.friends)
        chat.applyBootstrapConversations(snapshot.conversations, snapshot.friends.map { it.user.id }.toSet())
        store.kvPut(KEY_CURSOR, snapshot.cursor.toString())
        // 快照未包含的实体：群、朋友圈、好友申请与各会话最新消息（best-effort，失败不阻塞游标）
        runCatching { virtualContacts.refresh() }
        runCatching { contacts.refresh() }
        runCatching { groups.refresh() }
        runCatching { moments.refresh() }
        runCatching { chat.pullConversations() }
        chat.conversations.value.map { it.id }.forEach { id ->
            runCatching { chat.pullMessages(id, 50) }
        }
    }

    private suspend fun pullEvents(cursor: Long) {
        var current = cursor
        val events = ArrayList<SyncEventItem>()
        var hasMore = true
        var pages = 0
        while (hasMore && pages < 20) {
            pages += 1
            val page = api.syncEvents(current, 200)
            events += page.items
            val next = page.nextCursor
            hasMore = page.hasMore && next > current
            current = maxOf(current, next)
        }
        if (events.isEmpty()) {
            store.kvPut(KEY_CURSOR, current.toString())
            return
        }
        reconcile(events)
        store.kvPut(KEY_CURSOR, current.toString())
    }

    private suspend fun reconcile(events: List<SyncEventItem>) {
        val kinds = events.map { it.kind }.toSet()
        if ("sync.reset" in kinds) {
            store.kvDelete(KEY_CURSOR)
            bootstrapFlow()
            return
        }
        val hasFriend = kinds.any { it.startsWith("friend.") }
        val hasGroup = kinds.any { it.startsWith("group.") }
        val hasMoment = kinds.any { it.startsWith("moment.") }
        val hasVirtual = kinds.any { it.startsWith("virtual_contact.") }
        val hasConversation = kinds.any { it.startsWith("conversation.") || it.startsWith("message.") }

        if (hasFriend) runCatching { contacts.refresh() }
        if (hasGroup) {
            runCatching { groups.refresh() }
            runCatching { chat.pullConversations() }
        }
        if (hasMoment) runCatching { moments.refresh() }
        if (hasVirtual) runCatching { virtualContacts.refresh() }
        if (hasConversation) runCatching { chat.pullConversations() }

        val affectedConversations = events
            .filter { it.kind.startsWith("message.") && !it.conversationId.isNullOrBlank() }
            .mapNotNull { it.conversationId }
            .distinct()
        if (affectedConversations.isNotEmpty()) {
            runCatching { chat.pullConversations() }
            affectedConversations.forEach { convId ->
                runCatching { chat.pullMessages(convId, 50) }
                chat.conversations.value
                    .filter { it.povServerId == convId && it.id != convId }
                    .forEach { pov -> runCatching { chat.pullMessages(pov.id, 50) } }
            }
        }
    }

    companion object {
        private const val KEY_CURSOR = "sync_cursor"
        private const val TICK_MS = 6000L
    }
}
