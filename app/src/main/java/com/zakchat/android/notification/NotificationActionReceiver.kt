package com.zakchat.android.notification

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.app.RemoteInput
import com.zakchat.android.ZakChatApplication
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.remote.ApiException
import kotlinx.coroutines.launch

/** 通知动作处理：快捷回复（RemoteInput）与左滑清除。 */
class NotificationActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == NotificationConstants.ACTION_DISMISS) {
            val conversationId = intent.getStringExtra(NotificationConstants.EXTRA_CONVERSATION_ID)
                ?.trim()
                ?.takeIf { it.isNotEmpty() }
            if (conversationId == null) {
                NotificationCenter.onSummaryDismissed()
            } else {
                NotificationCenter.onNotificationDismissed(conversationId)
            }
            return
        }
        val conversationId = intent.getStringExtra(NotificationConstants.EXTRA_CONVERSATION_ID)
            ?.trim()
            ?.takeIf { it.isNotEmpty() }
            ?: return
        when (intent.action) {
            NotificationConstants.ACTION_REPLY -> handleReply(context, conversationId, intent)
        }
    }

    private fun handleReply(context: Context, conversationId: String, intent: Intent) {
        val text = RemoteInput.getResultsFromIntent(intent)
            ?.getCharSequence(NotificationConstants.KEY_REMOTE_INPUT_REPLY)
            ?.toString()
            ?.trim()
            .orEmpty()
        if (text.isEmpty()) {
            NotificationCenter.onNotificationDismissed(conversationId)
            return
        }
        val app = context.applicationContext as? ZakChatApplication ?: return
        val graph = app.graph
        val pendingResult = goAsync()
        graph.scope.launch {
            try {
                val profile = graph.session.profile.value
                val result = runCatching {
                    graph.chat.sendMessage(
                        conversationId = conversationId,
                        senderId = profile.id,
                        senderName = profile.nickname,
                        outgoing = true,
                        kind = MessageKind.Text,
                        text = text,
                    )
                }
                if (result.isSuccess) {
                    runCatching { graph.chat.markRead(conversationId) }
                    NotificationCenter.cancelConversationNotification(conversationId)
                } else {
                    val error = result.exceptionOrNull()
                    val message = (error as? ApiException)?.userMessage()
                        ?: error?.message?.takeIf { it.isNotBlank() }
                        ?: "发送失败，请稍后重试"
                    NotificationCenter.onQuickReplyFailed(conversationId, message)
                }
            } finally {
                pendingResult.finish()
            }
        }
    }
}
