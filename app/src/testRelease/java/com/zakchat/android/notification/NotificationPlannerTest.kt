package com.zakchat.android.notification

import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class NotificationPlannerTest {
    private fun conv(
        id: String,
        kind: ConversationKind = ConversationKind.Direct,
        title: String = "会话",
        muted: Boolean = false,
        unread: Int = 0,
        lastSeq: Long = 0L,
        impersonatorId: String? = null,
        canSend: Boolean = true,
    ) = Conversation(
        id = id,
        kind = kind,
        title = title,
        muted = muted,
        unreadCount = unread,
        lastSeq = lastSeq,
        impersonatorId = impersonatorId,
        canSend = canSend,
    )

    private fun msg(
        id: String,
        conversationId: String = "c1",
        senderId: String = "peer",
        senderName: String = "张三",
        outgoing: Boolean = false,
        kind: MessageKind = MessageKind.Text,
        text: String = "你好",
        createdAt: Long = 1_000L,
        seq: Long = 1L,
        deleted: Boolean = false,
        source: String = "user",
        localPending: Boolean = false,
    ) = Message(
        id = if (localPending) "local-$id" else id,
        conversationId = conversationId,
        senderId = senderId,
        senderName = senderName,
        outgoing = outgoing,
        kind = kind,
        text = text,
        createdAt = createdAt,
        seq = seq,
        deleted = deleted,
        source = source,
    )

    @Test fun baselineDoesNotNotifyHistoryButRecordsWatermark() {
        val messages = listOf(
            msg("m1", createdAt = 100L, seq = 1L),
            msg("m2", createdAt = 200L, seq = 2L),
        )
        val plan = NotificationPlanner.plan(
            messages = messages,
            conversations = listOf(conv("c1")),
            myId = "me",
            baselineDone = false,
            baselineAt = 500L,
            seen = emptyMap(),
            recentIds = emptySet(),
        )
        assertTrue(plan.notifiable.isEmpty())
        assertEquals(ConversationSeen(lastSeq = 2L, lastAt = 200L), plan.updates["c1"])
        assertEquals(setOf("m1", "m2"), plan.observedIds)
    }

    @Test fun newerSeqAfterBaselineIsNotified() {
        val plan = NotificationPlanner.plan(
            messages = listOf(
                msg("m1", createdAt = 100L, seq = 1L),
                msg("m2", createdAt = 200L, seq = 2L),
                msg("m3", createdAt = 300L, seq = 3L, text = "新消息"),
            ),
            conversations = listOf(conv("c1", lastSeq = 3L)),
            myId = "me",
            baselineDone = true,
            baselineAt = 1_000L,
            seen = mapOf("c1" to ConversationSeen(lastSeq = 2L, lastAt = 200L)),
            recentIds = setOf("m1", "m2"),
        )
        assertEquals(listOf("m3"), plan.notifiable.map { it.id })
        assertEquals(setOf("m3"), plan.observedIds)
        assertEquals(ConversationSeen(lastSeq = 3L, lastAt = 300L), plan.updates["c1"])
    }

    @Test fun alreadyNotifiedIdIsNeverRepeated() {
        val plan = NotificationPlanner.plan(
            messages = listOf(msg("m3", createdAt = 300L, seq = 3L)),
            conversations = listOf(conv("c1")),
            myId = "me",
            baselineDone = true,
            baselineAt = 1_000L,
            seen = mapOf("c1" to ConversationSeen(lastSeq = 2L, lastAt = 200L)),
            recentIds = setOf("m3"),
        )
        assertTrue(plan.notifiable.isEmpty())
        assertTrue(plan.observedIds.isEmpty())
    }

    @Test fun oldMessageBelowWatermarkIsNotNotifiedEvenIfIdEvicted() {
        val plan = NotificationPlanner.plan(
            messages = listOf(msg("m5", createdAt = 500L, seq = 5L)),
            conversations = listOf(conv("c1")),
            myId = "me",
            baselineDone = true,
            baselineAt = 1_000L,
            seen = mapOf("c1" to ConversationSeen(lastSeq = 10L, lastAt = 900L)),
            recentIds = emptySet(),
        )
        assertTrue(plan.notifiable.isEmpty())
        assertTrue(plan.observedIds.contains("m5"))
        assertEquals(ConversationSeen(lastSeq = 10L, lastAt = 900L), plan.updates["c1"])
    }

    @Test fun outgoingSystemDeletedAndLocalPendingAreNotNotifiable() {
        val messages = listOf(
            msg("mine", outgoing = true, createdAt = 300L, seq = 3L),
            msg("sys", kind = MessageKind.System, senderId = "system", createdAt = 400L, seq = 4L),
            msg("gone", deleted = true, createdAt = 500L, seq = 5L),
            msg("pending", localPending = true, createdAt = 600L, seq = 0L),
        )
        val plan = NotificationPlanner.plan(
            messages = messages,
            conversations = listOf(conv("c1")),
            myId = "me",
            baselineDone = true,
            baselineAt = 100L,
            seen = mapOf("c1" to ConversationSeen(lastSeq = 2L, lastAt = 200L)),
            recentIds = emptySet(),
        )
        assertTrue(plan.notifiable.isEmpty())
        assertEquals(ConversationSeen(lastSeq = 5L, lastAt = 600L), plan.updates["c1"])
    }

    @Test fun multiMessageBatchInSameConversationKeepsOrder() {
        val messages = listOf(
            msg("m3", createdAt = 300L, seq = 3L, text = "先"),
            msg("m4", createdAt = 400L, seq = 4L, text = "后"),
        )
        val plan = NotificationPlanner.plan(
            messages = messages,
            conversations = listOf(conv("c1")),
            myId = "me",
            baselineDone = true,
            baselineAt = 100L,
            seen = mapOf("c1" to ConversationSeen(lastSeq = 2L, lastAt = 200L)),
            recentIds = setOf("m1", "m2"),
        )
        assertEquals(listOf("m3", "m4"), plan.notifiable.map { it.id })
    }

    @Test fun newConversationAfterBaselineNotifiesByTimestamp() {
        val plan = NotificationPlanner.plan(
            messages = listOf(
                msg("n1", conversationId = "c2", createdAt = 1_500L, seq = 1L),
            ),
            conversations = listOf(conv("c2")),
            myId = "me",
            baselineDone = true,
            baselineAt = 1_000L,
            seen = mapOf("c1" to ConversationSeen(lastSeq = 2L, lastAt = 200L)),
            recentIds = setOf("m1", "m2"),
        )
        assertEquals(listOf("n1"), plan.notifiable.map { it.id })
    }

    @Test fun newConversationToleratesServerClockSkew() {
        val plan = NotificationPlanner.plan(
            messages = listOf(
                msg("n1", conversationId = "c-new", createdAt = 1_000_000L - 120_000L, seq = 1L),
            ),
            conversations = listOf(conv("c-new")),
            myId = "me",
            baselineDone = true,
            baselineAt = 1_000_000L,
            seen = emptyMap(),
            recentIds = emptySet(),
        )
        assertEquals(listOf("n1"), plan.notifiable.map { it.id })
    }

    @Test fun mutedConversationIsFiltered() {
        val muted = conv("c1", muted = true)
        val incoming = msg("m3", createdAt = 300L, seq = 3L)
        val settings = NotificationSettingsSnapshot()
        assertFalse(NotificationPlanner.shouldNotify(incoming, muted, "me", settings))
        val plan = NotificationPlanner.plan(
            messages = listOf(incoming),
            conversations = listOf(muted),
            myId = "me",
            baselineDone = true,
            baselineAt = 100L,
            seen = mapOf("c1" to ConversationSeen(lastSeq = 2L, lastAt = 200L)),
            recentIds = setOf("m1", "m2"),
        )
        assertTrue(plan.notifiable.isNotEmpty())
    }

    @Test fun groupDndFiltersGroupsButNotDirectOrVirtual() {
        val groupMessage = msg("g1", conversationId = "g", createdAt = 300L, seq = 1L)
        val directMessage = msg("d1", conversationId = "d", createdAt = 300L, seq = 1L)
        val virtualMessage = msg("v1", conversationId = "v", senderId = "vc", senderName = "", createdAt = 300L, seq = 1L, source = "ai")
        val conversations = listOf(
            conv("g", kind = ConversationKind.Group),
            conv("d", kind = ConversationKind.Direct),
            conv("v", kind = ConversationKind.Virtual, title = "小明"),
        )
        val dnd = NotificationSettingsSnapshot(groupDnd = true)
        assertFalse(NotificationPlanner.shouldNotify(groupMessage, conversations[0], "me", dnd))
        assertTrue(NotificationPlanner.shouldNotify(directMessage, conversations[1], "me", dnd))
        assertTrue(NotificationPlanner.shouldNotify(virtualMessage, conversations[2], "me", dnd))
        val noDnd = NotificationSettingsSnapshot(groupDnd = false)
        assertTrue(NotificationPlanner.shouldNotify(groupMessage, conversations[0], "me", noDnd))
    }

    @Test fun globalSwitchOffSuppressesEverything() {
        val settings = NotificationSettingsSnapshot(notifyMessages = false)
        val incoming = msg("m3", createdAt = 300L, seq = 3L)
        assertFalse(NotificationPlanner.shouldNotify(incoming, conv("c1"), "me", settings))
    }

    @Test fun impersonationPovConversationIsNotNotified() {
        val pov = conv("pov", impersonatorId = "vc")
        val incoming = msg("m3", conversationId = "pov", createdAt = 300L, seq = 3L)
        assertFalse(NotificationPlanner.isIncomingMessage(incoming, "me", pov))
        assertFalse(NotificationPlanner.shouldNotify(incoming, pov, "me", NotificationSettingsSnapshot()))
        val recipientDirect = conv("d", kind = ConversationKind.Direct, title = "小明")
        val impersonated = msg(
            "im1",
            conversationId = "d",
            senderId = "vc",
            senderName = "小明",
            createdAt = 300L,
            seq = 1L,
            source = "impersonation",
        )
        assertTrue(NotificationPlanner.shouldNotify(impersonated, recipientDirect, "me", NotificationSettingsSnapshot()))
    }

    @Test fun senderEqualToMeIsNotNotified() {
        val message = msg("m3", senderId = "me", outgoing = false, createdAt = 300L, seq = 3L)
        assertFalse(NotificationPlanner.isIncomingMessage(message, "me", conv("c1")))
    }

    @Test fun messageWithoutSeqUsesTimestampWatermark() {
        val plan = NotificationPlanner.plan(
            messages = listOf(msg("m-new", createdAt = 500L, seq = 0L)),
            conversations = listOf(conv("c1")),
            myId = "me",
            baselineDone = true,
            baselineAt = 100L,
            seen = mapOf("c1" to ConversationSeen(lastSeq = -1L, lastAt = 400L)),
            recentIds = emptySet(),
        )
        assertEquals(listOf("m-new"), plan.notifiable.map { it.id })
    }
}
