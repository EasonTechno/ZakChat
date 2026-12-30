package com.zakchat.android.notification

import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.ChatRecord
import com.zakchat.android.data.model.ChatRecordCodec
import com.zakchat.android.data.model.ChatRecordEntry
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test

class NotificationContentTest {
    private fun message(
        kind: MessageKind = MessageKind.Text,
        text: String = "",
        senderName: String = "",
        attachments: List<Attachment> = emptyList(),
    ) = Message(
        id = "m1",
        conversationId = "c1",
        senderId = "peer",
        senderName = senderName,
        kind = kind,
        text = text,
        attachments = attachments,
    )

    private fun conversation(kind: ConversationKind = ConversationKind.Direct, title: String = "张三") =
        Conversation(id = "c1", kind = kind, title = title)

    @Test fun titlePrefersConversationThenFallbacks() {
        assertEquals("张三", NotificationContent.conversationTitle(conversation(), listOf("备选")))
        assertEquals("群聊名称", NotificationContent.conversationTitle(conversation(title = " "), listOf("群聊名称")))
        assertEquals("新消息", NotificationContent.conversationTitle(null))
        assertEquals("新消息", NotificationContent.conversationTitle(conversation(title = ""), listOf(" ", "")))
    }

    @Test fun senderLabelForDirectAndGroup() {
        val direct = conversation()
        assertEquals("张三", NotificationContent.senderLabel(message(senderName = ""), direct))
        assertEquals("李四", NotificationContent.senderLabel(message(senderName = "李四"), direct))
        val group = conversation(ConversationKind.Group, "项目群")
        assertEquals("王五", NotificationContent.senderLabel(message(senderName = "王五"), group))
        assertEquals("群成员", NotificationContent.senderLabel(message(senderName = ""), group))
    }

    @Test fun textSummaryCollapsesNewlinesAndTruncates() {
        assertEquals("第一行 第二行", NotificationContent.summary(message(text = "第一行\n第二行")))
        val long = "字".repeat(200)
        val summary = NotificationContent.summary(message(text = long), maxLength = 20)
        assertEquals(20, summary.length)
        assertEquals('…', summary.last())
        assertEquals("[消息]", NotificationContent.summary(message(text = "   ")))
    }

    @Test fun chatRecordSummaryUsesPreviewTitle() {
        val encoded = ChatRecordCodec.encode(
            ChatRecord(title = "周末计划", entries = listOf(ChatRecordEntry("张三", "去爬山"))),
        )
        assertEquals("[聊天记录] 周末计划", NotificationContent.summary(message(text = encoded)))
    }

    @Test fun mediaPlaceholdersMatchMessageKind() {
        assertEquals("[图片]", NotificationContent.summary(message(kind = MessageKind.Image)))
        assertEquals(
            "[图片 ×3]",
            NotificationContent.summary(
                message(
                    kind = MessageKind.Image,
                    attachments = listOf(
                        Attachment(id = "a1", path = "p1"),
                        Attachment(id = "a2", path = "p2"),
                        Attachment(id = "a3", path = "p3"),
                    ),
                ),
            ),
        )
        assertEquals(
            "[文件] 报告.pdf",
            NotificationContent.summary(
                message(kind = MessageKind.File, attachments = listOf(Attachment(id = "a1", path = "p", name = "报告.pdf"))),
            ),
        )
        assertEquals("[文件]", NotificationContent.summary(message(kind = MessageKind.File)))
        assertEquals("[语音]", NotificationContent.summary(message(kind = MessageKind.Voice)))
    }

    @Test fun contentLineJoinsSenderAndSummary() {
        val line = NotificationContent.contentLine(message(text = "在吗"), conversation())
        assertEquals("张三：在吗", line)
    }

    @Test fun notificationCopyContainsNoObjectCategoryWording() {
        val samples = listOf(
            NotificationContent.PUBLIC_TITLE,
            NotificationContent.PUBLIC_TEXT,
            NotificationContent.summary(message(text = "你好")),
            NotificationContent.contentLine(message(text = "你好"), conversation(ConversationKind.Virtual, "小明")),
        )
        val forbidden = listOf("虚拟联系人", "虚拟账号", "自动回复", "代发", "机器人", "AI 联系人")
        samples.forEach { sample ->
            forbidden.forEach { word -> assertFalse("通知文案不应包含「$word」：$sample", sample.contains(word)) }
        }
    }
}
