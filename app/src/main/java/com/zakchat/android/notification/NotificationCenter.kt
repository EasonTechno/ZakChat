package com.zakchat.android.notification

import android.content.Context
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.AppSettings
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.repository.AuthState
import com.zakchat.android.platform.UiPreferences
import com.zakchat.android.platform.UiPreferencesState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import java.util.concurrent.atomic.AtomicBoolean

/**
 * 通知中心（单进程单例，由 `ZakChatApplication.onCreate` 安装）：
 * - 进程存活时订阅 `graph.chat.messages` / `conversations` / `settings` / `UiPreferences` / `auth.state`：
 *   WS/轮询同步到新消息立即发本地通知；会话已读、静音、免打扰、总开关变化时同步撤回/更新通知；
 * - 进程被杀时由 `BackgroundSyncWorker`（WorkManager）拉取新消息后调用 [dispatchFromRepository] 发通知；
 * - 所有入口共用 [NotificationStore] 去重水位，重启/前后台切换不重复通知；
 * - 首次为某账号建立基线时只登记历史消息，不补发旧消息通知；登出清空去重与通知。
 */
object NotificationCenter {
    private val initialized = AtomicBoolean(false)
    private val dispatchMutex = Mutex()
    private val summaryLock = Any()
    private lateinit var appContext: Context
    private lateinit var graph: AppGraph
    private lateinit var store: NotificationStore
    private var lastSummarySignature: String? = null
    private var lastLockScreenContent: Boolean? = null

    private data class Snapshot(
        val auth: AuthState,
        val messages: List<Message>,
        val conversations: List<Conversation>,
        val settings: AppSettings,
        val uiPrefs: UiPreferencesState,
    )

    fun install(context: Context, graph: AppGraph) {
        if (!initialized.compareAndSet(false, true)) return
        appContext = context.applicationContext
        this.graph = graph
        store = NotificationStore(appContext)
        NotificationChannels.ensureCreated(appContext)
        graph.scope.launch(Dispatchers.IO) {
            runCatching { BackgroundSyncScheduler.schedulePeriodic(appContext) }
        }
        observe()
    }

    private fun observe() {
        graph.scope.launch(Dispatchers.IO) {
            graph.auth.state.collect { state ->
                if (state is AuthState.LoggedOut) {
                    clearAllForLogout()
                }
            }
        }
        graph.scope.launch(Dispatchers.IO) {
            combine(
                graph.auth.state,
                graph.chat.messages,
                graph.chat.conversations,
                graph.settings.settings,
                UiPreferences.of(appContext).state,
            ) { auth, messages, conversations, settings, uiPrefs ->
                Snapshot(auth, messages, conversations, settings, uiPrefs)
            }.collect { snapshot ->
                if (snapshot.auth is AuthState.Ready) {
                    processSnapshot(snapshot)
                }
            }
        }
    }

    /** 后台同步 worker 在拉取增量前调用：先按当前本地缓存建立基线，避免把新消息误当历史。 */
    suspend fun ensureBaselineBeforeSync() {
        if (!initialized.get()) return
        dispatchMutex.withLock {
            val myId = currentUserId()
            if (myId.isBlank()) return@withLock
            if (store.baselineDone && store.baselineUser != myId) {
                store.reset()
                resetSummarySignature()
                ZakChatNotifier.cancelAll(appContext)
            }
            ensureBaselineLocked(myId, graph.chat.messages.value, graph.chat.conversations.value)
        }
    }

    /** 后台同步 worker 拉取完成后调用：对比水位并发布新消息通知。 */
    suspend fun dispatchFromRepository() {
        if (!initialized.get()) return
        val snapshot = Snapshot(
            auth = graph.auth.state.value,
            messages = graph.chat.messages.value,
            conversations = graph.chat.conversations.value,
            settings = graph.settings.settings.value,
            uiPrefs = UiPreferences.of(appContext).state.value,
        )
        processSnapshot(snapshot)
    }

    private suspend fun processSnapshot(snapshot: Snapshot) = dispatchMutex.withLock {
        when (snapshot.auth) {
            is AuthState.LoggedOut, is AuthState.NeedsProfile -> return@withLock
            else -> Unit
        }
        val myId = (snapshot.auth as? AuthState.Ready)?.profile?.id?.takeIf { it.isNotBlank() }
            ?: currentUserId()
        if (myId.isBlank()) return@withLock
        if (store.baselineDone && store.baselineUser != myId) {
            store.reset()
            resetSummarySignature()
            ZakChatNotifier.cancelAll(appContext)
        }
        ensureBaselineLocked(myId, snapshot.messages, snapshot.conversations)
        val plan = NotificationPlanner.plan(
            messages = snapshot.messages,
            conversations = snapshot.conversations,
            myId = myId,
            baselineDone = true,
            baselineAt = store.baselineAt,
            seen = store.seenSnapshot(),
            recentIds = store.recentSnapshot(),
        )
        if (plan.observedIds.isNotEmpty() || plan.updates.isNotEmpty()) {
            store.savePlan(myId, plan, baseline = false)
        }
        val settings = snapshot.settings.toNotificationSnapshot(snapshot.uiPrefs)
        val lockScreenChanged = lastLockScreenContent != null && lastLockScreenContent != settings.lockScreenContent
        lastLockScreenContent = settings.lockScreenContent
        val conversationById = snapshot.conversations.associateBy { it.id }
        val policyChanged = syncActivePolicyLocked(conversationById, settings)
        var posted = false
        if (settings.notifyMessages) {
            val grouped = plan.notifiable
                .filter { NotificationPlanner.shouldNotify(it, conversationById[it.conversationId], myId, settings) }
                .groupBy { it.conversationId }
            grouped.forEach { (conversationId, messages) ->
                postConversationLocked(conversationId, messages, conversationById[conversationId], settings)
                posted = true
            }
            if (lockScreenChanged) {
                // 锁屏内容开关切换后，已展示的通知立即按新策略重发（无需等待下一条消息）
                store.activeNotifications().forEach { active ->
                    if (active.conversationId in grouped) return@forEach
                    val conversation = conversationById[active.conversationId]
                    ZakChatNotifier.showConversation(
                        context = appContext,
                        active = active,
                        settings = settings,
                        allowReply = conversation?.impersonatorId == null && conversation?.canSend != false,
                    )
                    posted = true
                }
            }
        }
        if (posted || policyChanged) refreshSummary(settings)
    }

    private fun ensureBaselineLocked(myId: String, messages: List<Message>, conversations: List<Conversation>) {
        if (store.baselineMatches(myId)) return
        if (store.baselineDone && store.baselineUser != myId) {
            store.reset()
            resetSummarySignature()
            ZakChatNotifier.cancelAll(appContext)
        }
        val now = System.currentTimeMillis()
        val maxAt = messages.maxOfOrNull { it.createdAt } ?: 0L
        val baselineAt = maxOf(now, maxAt)
        val plan = NotificationPlanner.plan(
            messages = messages,
            conversations = conversations,
            myId = myId,
            baselineDone = false,
            baselineAt = baselineAt,
            seen = emptyMap(),
            recentIds = emptySet(),
        )
        store.savePlan(myId, plan, baseline = true, baselineAt = baselineAt)
    }

    private fun syncActivePolicyLocked(
        conversationById: Map<String, Conversation>,
        settings: NotificationSettingsSnapshot,
    ): Boolean {
        var changed = false
        store.activeNotifications().forEach { item ->
            val conversation = conversationById[item.conversationId]
            val policyOk = settings.notifyMessages && (
                conversation == null || (
                    !conversation.muted &&
                        !(settings.groupDnd && conversation.kind == ConversationKind.Group) &&
                        conversation.impersonatorId == null
                    )
                )
            val readByUser = conversation != null &&
                conversation.unreadCount == 0 &&
                item.lastSeq > 0L &&
                conversation.lastSeq >= item.lastSeq
            if (!policyOk || readByUser) {
                store.removeActive(item.conversationId)
                ZakChatNotifier.cancelConversation(appContext, item.conversationId)
                changed = true
            }
        }
        return changed
    }

    private fun postConversationLocked(
        conversationId: String,
        messages: List<Message>,
        conversation: Conversation?,
        settings: NotificationSettingsSnapshot,
    ) {
        val title = NotificationContent.conversationTitle(conversation, fallbackTitleCandidates(conversation))
        val previous = store.activeFor(conversationId)
        val now = System.currentTimeMillis()
        val sorted = messages.sortedWith(compareBy<Message> { it.createdAt }.thenBy { it.seq })
        val newLines = sorted.map { message ->
            NotificationLine(
                sender = NotificationContent.senderLabel(message, conversation),
                text = NotificationContent.summary(message),
                timestamp = message.createdAt.takeIf { it > 0L } ?: now,
            )
        }
        val lines = ((previous?.lines ?: emptyList()) + newLines)
            .takeLast(NotificationStore.MAX_LINES_PER_CONVERSATION)
        val latest = lines.lastOrNull() ?: NotificationLine("", "", now)
        val lastText = if (latest.sender.isBlank()) latest.text else "${latest.sender}：${latest.text}"
        val serverUnread = conversation?.unreadCount ?: 0
        val unread = maxOf(serverUnread, (previous?.unread ?: 0) + messages.size).coerceAtLeast(1)
        val lastSeq = maxOf(previous?.lastSeq ?: -1L, sorted.maxOfOrNull { it.seq } ?: -1L)
        val active = ActiveNotification(
            conversationId = conversationId,
            title = title,
            lines = lines,
            lastText = lastText,
            unread = unread,
            lastSeq = lastSeq,
            updatedAt = now,
        )
        store.putActive(active)
        ZakChatNotifier.showConversation(
            context = appContext,
            active = active,
            settings = settings,
            allowReply = conversation?.impersonatorId == null && conversation?.canSend != false,
        )
    }

    private fun fallbackTitleCandidates(conversation: Conversation?): List<String> {
        if (conversation == null) return emptyList()
        return listOfNotNull(
            conversation.groupId?.let { graph.findGroup(it)?.name },
            conversation.peerId?.let { graph.findContact(it)?.name },
            conversation.peerId?.let { graph.findVirtual(it)?.name },
        )
    }

    /** 通知被点击（进入会话）或被清除时调用：移除该会话通知并刷新聚合 summary。 */
    fun cancelConversationNotification(conversationId: String) {
        if (!initialized.get()) return
        store.removeActive(conversationId)
        ZakChatNotifier.cancelConversation(appContext, conversationId)
        refreshSummary(currentSettings())
    }

    fun onNotificationDismissed(conversationId: String) {
        if (!initialized.get()) return
        store.removeActive(conversationId)
        ZakChatNotifier.cancelConversation(appContext, conversationId)
        refreshSummary(currentSettings())
    }

    fun onSummaryDismissed() {
        if (!initialized.get()) return
        store.clearActive()
        resetSummarySignature()
        ZakChatNotifier.cancelAll(appContext)
    }

    fun onQuickReplyFailed(conversationId: String, message: String) {
        if (!initialized.get()) return
        store.removeActive(conversationId)
        ZakChatNotifier.cancelConversation(appContext, conversationId)
        ZakChatNotifier.showQuickReplyFailed(appContext, conversationId, message)
        refreshSummary(currentSettings())
    }

    private fun refreshSummary(settings: NotificationSettingsSnapshot) {
        synchronized(summaryLock) {
            val active = store.activeNotifications()
            val signature = if (active.size < 2) {
                "none:${settings.lockScreenContent}"
            } else {
                active.sortedBy { it.conversationId }.joinToString("|") {
                    "${it.conversationId}:${it.title}:${it.lastText}:${it.unread}:${it.updatedAt}:${it.lines.size}"
                } + ":${settings.lockScreenContent}"
            }
            if (signature == lastSummarySignature) return
            lastSummarySignature = signature
            ZakChatNotifier.showSummary(appContext, active, settings)
        }
    }

    private fun resetSummarySignature() {
        synchronized(summaryLock) { lastSummarySignature = null }
    }

    private suspend fun clearAllForLogout() {
        dispatchMutex.withLock {
            store.reset()
            resetSummarySignature()
            ZakChatNotifier.cancelAll(appContext)
        }
    }

    private fun currentSettings(): NotificationSettingsSnapshot {
        val settings = graph.settings.settings.value
        val ui = UiPreferences.of(appContext).state.value
        return settings.toNotificationSnapshot(ui)
    }

    private fun currentUserId(): String =
        graph.session.currentUserId().orEmpty().ifBlank { graph.session.profile.value.id }

    private fun AppSettings.toNotificationSnapshot(ui: UiPreferencesState): NotificationSettingsSnapshot =
        NotificationSettingsSnapshot(
            notifyMessages = notifyMessages,
            notifySound = notifySound,
            notifyVibrate = notifyVibrate,
            groupDnd = groupDnd,
            lockScreenContent = ui.lockScreenContent,
        )
}
