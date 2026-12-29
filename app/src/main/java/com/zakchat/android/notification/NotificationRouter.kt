package com.zakchat.android.notification

import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.net.Uri
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * 通知点击深链路由：PendingIntent 使用 `zakchat://chat/{conversationId}`（同时带 extra），
 * 冷启动（onCreate）与热启动（onNewIntent）都经 [openFromIntent] 写入 [pending]，
 * 由 `ZakChatApp` 在登录就绪后统一消费并路由到 `chat/{id}`。
 */
object NotificationRouter {
    private const val MAX_CONVERSATION_ID_LENGTH = 128

    private val _pending = MutableStateFlow<String?>(null)
    val pending: StateFlow<String?> = _pending.asStateFlow()

    fun open(conversationId: String?) {
        val clean = conversationId?.trim().orEmpty()
        if (clean.isEmpty() || clean.length > MAX_CONVERSATION_ID_LENGTH) return
        _pending.value = clean
    }

    fun openFromIntent(intent: Intent?) {
        if (intent == null) return
        val action = intent.action
        if (action != null && action != NotificationConstants.ACTION_OPEN_CONVERSATION && action != Intent.ACTION_VIEW) {
            return
        }
        val extra = intent.getStringExtra(NotificationConstants.EXTRA_CONVERSATION_ID)
        val fromData = parseConversationId(intent.data)
        val resolved = extra?.takeIf { it.isNotBlank() } ?: fromData
        if (com.zakchat.android.BuildConfig.DEBUG) {
            android.util.Log.d(
                "ZakChatNotify",
                "openFromIntent action=$action resolved=$resolved data=${intent.data}",
            )
        }
        open(resolved)
    }

    /** 解析 `zakchat://chat/{id}`（host=chat）或 `zakchat:///{id}` 形式，仅接受安全字符。 */
    fun parseConversationId(uri: Uri?): String? {
        if (uri == null || uri.scheme != NotificationConstants.DEEP_LINK_SCHEME) return null
        val host = uri.host.orEmpty()
        val candidate = when {
            host.equals("chat", ignoreCase = true) -> uri.lastPathSegment
            host.isBlank() -> uri.pathSegments?.takeIf { it.size >= 2 && it[0].equals("chat", true) }?.get(1)
            else -> null
        }
        val clean = candidate?.trim().orEmpty()
        if (clean.isEmpty() || clean.length > MAX_CONVERSATION_ID_LENGTH) return null
        if (!clean.all { it.isLetterOrDigit() || it == '-' || it == '_' }) return null
        return clean
    }

    fun consume() {
        _pending.value = null
    }

    internal fun buildChatUri(conversationId: String): Uri =
        Uri.Builder()
            .scheme(NotificationConstants.DEEP_LINK_SCHEME)
            .authority("chat")
            .appendPath(conversationId)
            .build()

    internal fun contentIntent(context: Context, conversationId: String): PendingIntent {
        val intent = Intent(context, com.zakchat.android.MainActivity::class.java).apply {
            action = NotificationConstants.ACTION_OPEN_CONVERSATION
            data = buildChatUri(conversationId)
            putExtra(NotificationConstants.EXTRA_CONVERSATION_ID, conversationId)
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        return PendingIntent.getActivity(
            context,
            0,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    internal fun replyIntent(context: Context, conversationId: String): PendingIntent {
        val intent = Intent(context, NotificationActionReceiver::class.java).apply {
            action = NotificationConstants.ACTION_REPLY
            data = Uri.Builder()
                .scheme(NotificationConstants.DEEP_LINK_SCHEME)
                .authority("reply")
                .appendPath(conversationId)
                .build()
            putExtra(NotificationConstants.EXTRA_CONVERSATION_ID, conversationId)
        }
        val flags = if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S) {
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
        } else {
            PendingIntent.FLAG_UPDATE_CURRENT
        }
        return PendingIntent.getBroadcast(context, 0, intent, flags)
    }

    internal fun dismissIntent(context: Context, conversationId: String): PendingIntent {
        val intent = Intent(context, NotificationActionReceiver::class.java).apply {
            action = NotificationConstants.ACTION_DISMISS
            data = Uri.Builder()
                .scheme(NotificationConstants.DEEP_LINK_SCHEME)
                .authority("dismiss")
                .appendPath(conversationId)
                .build()
            putExtra(NotificationConstants.EXTRA_CONVERSATION_ID, conversationId)
        }
        return PendingIntent.getBroadcast(
            context,
            0,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    internal fun dismissAllIntent(context: Context): PendingIntent {
        val intent = Intent(context, NotificationActionReceiver::class.java).apply {
            action = NotificationConstants.ACTION_DISMISS
            data = Uri.Builder()
                .scheme(NotificationConstants.DEEP_LINK_SCHEME)
                .authority("dismiss-all")
                .build()
        }
        return PendingIntent.getBroadcast(
            context,
            0,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }
}
