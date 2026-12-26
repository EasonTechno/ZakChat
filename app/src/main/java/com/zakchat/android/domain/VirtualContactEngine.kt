package com.zakchat.android.domain

import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualLogKind
import kotlinx.coroutines.delay

/**
 * 虚拟联系人的本地规则引擎（P1 离线版）：
 * - 自动回复：按人格、回复风格与工具开关生成确定性回复，并记录日志与 AI 记忆；
 * - 代它说话（impersonation）：以虚拟联系人身份发送消息，标记 impersonation 并记录日志与记忆。
 * 接入云端模型后可将 [buildReply] 替换为远端推理，调用方无需改动。
 */
class VirtualContactEngine(private val graph: AppGraph) {

    suspend fun onOutgoingMessage(conversation: Conversation, message: Message) {
        when (conversation.kind) {
            ConversationKind.Virtual -> {
                val virtual = graph.virtualContacts.virtualContacts.value.firstOrNull { it.id == conversation.peerId } ?: return
                if (!virtual.autoReply) return
                delay(AUTO_REPLY_DELAY_MS)
                val reply = buildReply(virtual, message.text)
                graph.chat.sendMessage(
                    conversationId = conversation.id,
                    senderId = virtual.id,
                    senderName = virtual.name,
                    outgoing = false,
                    text = reply,
                    autoReply = true,
                )
                graph.virtualContacts.appendLog(
                    virtual.id,
                    VirtualLogKind.AutoReply,
                    "自动回复「${message.text.take(28)}」→「${reply.take(40)}」",
                )
                if (virtual.allowTools && mentionsToolRequest(message.text)) {
                    graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.AutoReply, "检测到工具请求，allowTools=true，本地沙箱未执行外部操作")
                }
                graph.virtualContacts.addMemory(
                    virtual.id,
                    "自动回复：用户说「${message.text.take(40)}」",
                    MemorySource.Ai,
                )
            }

            ConversationKind.Group -> {
                val group = graph.groups.groups.value.firstOrNull { it.id == conversation.groupId } ?: return
                val virtuals = group.memberIds.mapNotNull { id -> graph.virtualContacts.virtualContacts.value.firstOrNull { it.id == id } }
                val targets = virtuals.filter { virtual ->
                    virtual.autoReply && (message.mentions.any { it == virtual.name || it == virtual.id } || message.text.contains("@${virtual.name}"))
                }
                for (virtual in targets) {
                    delay(AUTO_REPLY_DELAY_MS)
                    val reply = buildReply(virtual, message.text)
                    graph.chat.sendMessage(
                        conversationId = conversation.id,
                        senderId = virtual.id,
                        senderName = virtual.name,
                        outgoing = false,
                        text = reply,
                        autoReply = true,
                    )
                    graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.AutoReply, "群聊自动回复「${message.text.take(28)}」→「${reply.take(40)}」")
                }
            }

            else -> Unit
        }
    }

    /** 以虚拟联系人身份发消息（代它说话）。要求该联系人开启 impersonationEnabled。 */
    suspend fun sendAsVirtual(virtualId: String, conversationId: String, text: String): Message? {
        val virtual = graph.virtualContacts.virtualContacts.value.firstOrNull { it.id == virtualId } ?: return null
        if (!virtual.impersonationEnabled) return null
        val body = text.trim()
        if (body.isEmpty()) return null
        val message = graph.chat.sendMessage(
            conversationId = conversationId,
            senderId = virtual.id,
            senderName = virtual.name,
            outgoing = false,
            text = body,
            impersonation = true,
        )
        graph.virtualContacts.addMemory(virtual.id, "代它说话：$body", MemorySource.Impersonation)
        graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.Impersonation, "以 ${virtual.name} 身份发送：${body.take(48)}")
        return message
    }

    /**
     * 以虚拟联系人视角（代发模式）在指定 POV 会话中发送消息：
     * 消息 senderId = 虚拟联系人、impersonation = true，并以当前虚拟联系人好友身份落库；
     * 不触发 AI 回复；同时记录记忆/日志，并尽力调用服务端 `/virtual-contacts/{id}/impersonate`。
     */
    suspend fun sendAsVirtualPov(
        virtualId: String,
        conversationId: String,
        text: String,
        attachments: List<Attachment> = emptyList(),
        replyToId: String? = null,
    ): Message? {
        val virtual = graph.virtualContacts.virtualContacts.value.firstOrNull { it.id == virtualId } ?: return null
        val body = text.trim()
        if (body.isEmpty() && attachments.isEmpty()) return null
        val kind = when {
            attachments.any { it.isImage } -> MessageKind.Image
            attachments.any { it.isAudio } -> MessageKind.Voice
            attachments.isNotEmpty() -> MessageKind.File
            else -> MessageKind.Text
        }
        val message = graph.chat.sendMessage(
            conversationId = conversationId,
            senderId = virtual.id,
            senderName = virtual.name,
            outgoing = true,
            kind = kind,
            text = body,
            attachments = attachments,
            replyToId = replyToId,
            impersonation = true,
        )
        if (body.isNotEmpty()) {
            graph.virtualContacts.addMemory(virtual.id, "代它说话：$body", MemorySource.Impersonation)
            graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.Impersonation, "以 ${virtual.name} 身份发送：${body.take(48)}")
            runCatching { graph.api.impersonate(virtual.id, conversationId, body) }
        }
        return message
    }

    fun buildReply(virtual: VirtualContact, incoming: String): String {
        val text = incoming.trim()
        val personaLine = virtual.persona.lineSequence().map { it.trim() }.firstOrNull { it.isNotEmpty() }.orEmpty()
        val core = when {
            text.isEmpty() -> "我在。"
            isGreeting(text) -> "你好，我是${virtual.name}。"
            text.endsWith("？") || text.endsWith("?") -> {
                if (virtual.allowTools) {
                    "关于「${text.take(40)}」，我已经记下，并记录了工具检查请求。"
                } else {
                    "关于「${text.take(40)}」，我记下了。"
                }
            }
            else -> "收到「${text.take(40)}」，我记下了。"
        }
        val withPersona = if (personaLine.isNotEmpty() && virtual.replyStyle != ReplyStyle.Concise) {
            "$core ${personaLine.take(36)}"
        } else {
            core
        }
        return when (virtual.replyStyle) {
            ReplyStyle.Concise -> core
            ReplyStyle.Balanced -> withPersona
            ReplyStyle.Detailed -> "$withPersona 需要的话可以继续补充细节，我会按人格设定整理后回复。"
        }
    }

    private fun isGreeting(text: String): Boolean =
        listOf("你好", "您好", "hi", "hello", "在吗", "嗨").any { text.contains(it, ignoreCase = true) }

    private fun mentionsToolRequest(text: String): Boolean =
        text.startsWith("/") || listOf("查询", "搜索", "计算", "翻译", "天气").any { text.contains(it) }

    companion object {
        const val AUTO_REPLY_DELAY_MS = 650L
    }
}
