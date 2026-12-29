package com.zakchat.android.notification

import com.zakchat.android.data.model.ChatRecordCodec
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind

/**
 * 通知文案生成（纯函数，无 Android 依赖，便于单测）：
 * 标题 = 会话名 / 群名；正文 = 发送者：消息摘要（图片 / 文件 / 语音按类型占位）。
 * 文案与普通联系人完全一致，不包含任何对象类别提示。
 */
object NotificationContent {
    const val MAX_SUMMARY_LENGTH = 120
    const val PUBLIC_TITLE = "ZakChat"
    const val PUBLIC_TEXT = "你有一条新消息"

    fun conversationTitle(conversation: Conversation?, fallbackNames: List<String> = emptyList()): String {
        val candidates = buildList {
            add(conversation?.title.orEmpty())
            addAll(fallbackNames)
        }
        return candidates.firstOrNull { it.trim().isNotEmpty() }?.trim()?.take(60) ?: "新消息"
    }

    fun senderLabel(message: Message, conversation: Conversation?): String {
        val rawSender = message.senderName.trim()
        val title = conversation?.title?.trim().orEmpty()
        return when (conversation?.kind) {
            ConversationKind.Group -> rawSender.ifEmpty { "群成员" }
            ConversationKind.Direct, ConversationKind.Virtual -> rawSender.ifEmpty { title }.ifEmpty { "对方" }
            null -> rawSender.ifEmpty { title }.ifEmpty { "对方" }
        }.take(40)
    }

    fun summary(message: Message, maxLength: Int = MAX_SUMMARY_LENGTH): String {
        val singleLine = { raw: String ->
            raw.replace('\n', ' ').replace('\r', ' ').replace('\t', ' ').trim()
        }
        val raw = when (message.kind) {
            MessageKind.Text -> ChatRecordCodec.previewTitle(message.text) ?: singleLine(message.text)
            MessageKind.Image -> if (message.attachments.size > 1) "[图片 ×${message.attachments.size}]" else "[图片]"
            MessageKind.File -> "[文件] ${message.attachments.firstOrNull()?.name.orEmpty().trim()}".trim()
            MessageKind.Voice -> "[语音]"
            MessageKind.System -> singleLine(message.text)
        }
        val text = raw.ifEmpty { if (message.kind == MessageKind.Text) "[消息]" else raw }
        return if (text.length > maxLength) text.take(maxLength - 1) + "…" else text
    }

    fun contentLine(message: Message, conversation: Conversation?): String =
        "${senderLabel(message, conversation)}：${summary(message)}"

    fun groupSummaryLine(message: Message, conversation: Conversation?): String =
        "${conversationTitle(conversation)}：${summary(message)}"
}
