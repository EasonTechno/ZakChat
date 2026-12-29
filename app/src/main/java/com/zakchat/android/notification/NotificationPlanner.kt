package com.zakchat.android.notification

import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind

/** 会话已读/已通知水位：seq 为服务端会话内单调递增序号，at 为最近消息时间。 */
data class ConversationSeen(
    val lastSeq: Long = -1L,
    val lastAt: Long = 0L,
)

/** 通知相关的当前设置快照（来自 AppSettings + UiPreferences）。 */
data class NotificationSettingsSnapshot(
    val notifyMessages: Boolean = true,
    val notifySound: Boolean = true,
    val notifyVibrate: Boolean = true,
    val groupDnd: Boolean = false,
    val lockScreenContent: Boolean = true,
)

/** 一次规划结果：可通知的新消息（已过滤自身/系统/撤回/已读水位）、水位更新、新观察到的消息 id。 */
data class NotificationPlan(
    val notifiable: List<Message>,
    val updates: Map<String, ConversationSeen>,
    val observedIds: Set<String>,
)

/**
 * 通知规划纯逻辑：
 * - 只把「对方发来的新消息」纳入候选（发出 / 系统 / 已撤回 / 本地待发 / 自己发送 / 代发视角会话均排除）；
 * - 通过持久化的已通知 id 集合 + 每会话 lastSeq/lastAt 水位去重，重启/后台同步后不重复通知；
 * - 首次建立基线时只登记水位，不通知历史消息；
 * - 免打扰/静音/总开关在通知发布前按会话与设置过滤（消息仍会被登记为已见，重新打开开关不会补发旧消息）。
 */
object NotificationPlanner {
    /** 设备与服务器时钟偏差容忍：新会话首条消息用服务端时间与本地基线时间比较。 */
    const val CLOCK_SKEW_TOLERANCE_MS = 5 * 60_000L

    fun isIncomingMessage(message: Message, myId: String, conversation: Conversation?): Boolean {
        if (message.outgoing) return false
        if (message.deleted) return false
        if (message.kind == MessageKind.System) return false
        if (message.isLocalPending) return false
        if (myId.isNotBlank() && message.senderId == myId) return false
        if (conversation?.impersonatorId != null) return false
        return true
    }

    fun shouldNotify(
        message: Message,
        conversation: Conversation?,
        myId: String,
        settings: NotificationSettingsSnapshot,
    ): Boolean {
        if (!settings.notifyMessages) return false
        if (!isIncomingMessage(message, myId, conversation)) return false
        if (conversation != null) {
            if (conversation.muted) return false
            if (settings.groupDnd && conversation.kind == ConversationKind.Group) return false
            if (conversation.impersonatorId != null) return false
        }
        return true
    }

    fun plan(
        messages: List<Message>,
        conversations: List<Conversation>,
        myId: String,
        baselineDone: Boolean,
        baselineAt: Long,
        seen: Map<String, ConversationSeen>,
        recentIds: Set<String>,
    ): NotificationPlan {
        val conversationById = conversations.associateBy { it.id }
        val updates = HashMap(seen)
        val observed = LinkedHashSet<String>()
        val notifiable = ArrayList<Message>()
        val sorted = messages.sortedWith(compareBy<Message> { it.createdAt }.thenBy { it.seq }.thenBy { it.id })
        for (message in sorted) {
            val previous = updates[message.conversationId] ?: ConversationSeen()
            val conversation = conversationById[message.conversationId]
            val idKnown = message.id in recentIds || message.id in observed
            val isNew = baselineDone && !idKnown && when {
                previous.lastSeq >= 0L && message.seq > 0L -> message.seq > previous.lastSeq
                previous.lastAt > 0L -> message.createdAt > previous.lastAt
                else -> message.createdAt >= baselineAt - CLOCK_SKEW_TOLERANCE_MS
            }
            if (isNew) {
                if (isIncomingMessage(message, myId, conversation)) {
                    notifiable += message
                } else {
                    // 非对方消息（自己发送/系统/撤回）也推进水位，避免重复评估。
                }
            }
            if (!idKnown && message.id.isNotBlank()) observed += message.id
            val maxSeq = maxOf(previous.lastSeq, message.seq)
            val maxAt = maxOf(previous.lastAt, message.createdAt)
            if (message.conversationId !in updates || maxSeq != previous.lastSeq || maxAt != previous.lastAt) {
                updates[message.conversationId] = ConversationSeen(lastSeq = maxSeq, lastAt = maxAt)
            }
        }
        return NotificationPlan(
            notifiable = notifiable,
            updates = updates,
            observedIds = observed,
        )
    }
}
