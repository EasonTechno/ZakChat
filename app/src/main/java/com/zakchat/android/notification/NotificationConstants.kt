package com.zakchat.android.notification

/** 通知相关常量（渠道、分组、动作、深链）。 */
object NotificationConstants {
    const val CHANNEL_SOUND_VIBRATE = "zakchat_messages_sound_vibrate"
    const val CHANNEL_SOUND = "zakchat_messages_sound"
    const val CHANNEL_VIBRATE = "zakchat_messages_vibrate"
    const val CHANNEL_SILENT = "zakchat_messages_silent"

    const val GROUP_KEY = "com.zakchat.android.MESSAGES"
    const val TAG_SUMMARY = "zakchat_summary"
    const val TAG_REPLY_FAILED_PREFIX = "zakchat_reply_failed:"

    const val ID_CONVERSATION = 1001
    const val ID_SUMMARY = 1002
    const val ID_REPLY_FAILED = 1003

    const val EXTRA_CONVERSATION_ID = "com.zakchat.android.extra.CONVERSATION_ID"
    const val EXTRA_REPLY_ERROR = "com.zakchat.android.extra.REPLY_ERROR"
    const val ACTION_OPEN_CONVERSATION = "com.zakchat.android.action.OPEN_CONVERSATION"
    const val ACTION_REPLY = "com.zakchat.android.notification.action.REPLY"
    const val ACTION_DISMISS = "com.zakchat.android.notification.action.DISMISS"

    const val KEY_REMOTE_INPUT_REPLY = "zakchat_reply_text"
    const val DEEP_LINK_SCHEME = "zakchat"

    fun conversationTag(conversationId: String): String = "zakchat_conv:$conversationId"
    fun replyFailedTag(conversationId: String): String = TAG_REPLY_FAILED_PREFIX + conversationId
}
