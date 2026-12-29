package com.zakchat.android.notification

import android.Manifest
import android.annotation.SuppressLint
import android.app.Notification
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.media.RingtoneManager
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.app.RemoteInput
import androidx.core.content.ContextCompat
import com.zakchat.android.MainActivity
import com.zakchat.android.R
import com.zakchat.android.data.model.ConversationKind

/**
 * 系统通知发布：同一会话聚合（MessagingStyle + 固定对话标题）、number 未读计数、
 * 同组 summary、点击深链到 `chat/{id}`、锁屏内容隐藏（PRIVATE + 通用公版）、
 * 系统 RemoteInput 快捷回复（API 24+）与静音/声音/振动渠道选择。
 */
object ZakChatNotifier {
    private val vibratePattern = longArrayOf(0L, 250L, 200L, 250L)

    fun showConversation(
        context: Context,
        active: ActiveNotification,
        settings: NotificationSettingsSnapshot,
        isGroup: Boolean,
        allowReply: Boolean = true,
    ) {
        val channelId = NotificationChannels.channelId(settings.notifySound, settings.notifyVibrate)
        val builder = NotificationCompat.Builder(context, channelId)
            .setSmallIcon(R.drawable.ic_stat_zakchat)
            .setColor(0xFF1D4ED8.toInt())
            .setContentTitle(active.title)
            .setContentText(active.lastText)
            .setNumber(active.unread.coerceAtLeast(1))
            .setBadgeIconType(NotificationCompat.BADGE_ICON_SMALL)
            .setCategory(NotificationCompat.CATEGORY_MESSAGE)
            .setGroup(NotificationConstants.GROUP_KEY)
            .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
            .setAutoCancel(true)
            .setOnlyAlertOnce(false)
            .setLocalOnly(true)
            .setWhen(active.updatedAt)
            .setShowWhen(true)
            .setTicker(active.lastText)
            .setPriority(if (settings.notifySound || settings.notifyVibrate) NotificationCompat.PRIORITY_HIGH else NotificationCompat.PRIORITY_LOW)
            .setContentIntent(NotificationRouter.contentIntent(context, active.conversationId))
            .setDeleteIntent(NotificationRouter.dismissIntent(context, active.conversationId))

        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            if (settings.notifySound) {
                builder.setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION))
            }
            if (settings.notifyVibrate) builder.setVibrate(vibratePattern)
        }

        val style = NotificationCompat.MessagingStyle(Person.Builder().setName("我").build())
            .setConversationTitle(active.title)
            .setGroupConversation(isGroup)
        active.lines.forEach { line ->
            style.addMessage(
                line.text,
                line.timestamp.takeIf { it > 0L } ?: active.updatedAt,
                Person.Builder().setName(line.sender.ifBlank { active.title }).build(),
            )
        }
        builder.setStyle(style)

        if (allowReply && Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            val replyTarget = active.conversationId
            val remoteInput = RemoteInput.Builder(NotificationConstants.KEY_REMOTE_INPUT_REPLY)
                .setLabel("回复")
                .build()
            val action = NotificationCompat.Action.Builder(
                R.drawable.ic_stat_zakchat,
                "回复",
                NotificationRouter.replyIntent(context, replyTarget),
            )
                .addRemoteInput(remoteInput)
                .setAllowGeneratedReplies(true)
                .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
                .setShowsUserInterface(false)
                .build()
            builder.addAction(action)
        }

        applyLockscreenPolicy(context, builder, settings)
        safeNotify(
            context,
            NotificationConstants.conversationTag(active.conversationId),
            NotificationConstants.ID_CONVERSATION,
            builder.build(),
        )
    }

    fun showSummary(
        context: Context,
        active: List<ActiveNotification>,
        settings: NotificationSettingsSnapshot,
    ) {
        if (active.size < 2) {
            NotificationManagerCompat.from(context)
                .cancel(NotificationConstants.TAG_SUMMARY, NotificationConstants.ID_SUMMARY)
            return
        }
        val sorted = active.sortedByDescending { it.updatedAt }
        val inbox = NotificationCompat.InboxStyle()
            .setBigContentTitle("新消息")
            .setSummaryText("${sorted.size} 个会话")
        sorted.take(5).forEach { item ->
            inbox.addLine("${item.title}：${item.lastText}")
        }
        val totalUnread = sorted.sumOf { it.unread.coerceAtLeast(1) }
        val openApp = Intent(context, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val contentIntent = PendingIntent.getActivity(
            context,
            0,
            openApp,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = NotificationCompat.Builder(context, NotificationConstants.CHANNEL_SILENT)
            .setSmallIcon(R.drawable.ic_stat_zakchat)
            .setColor(0xFF1D4ED8.toInt())
            .setContentTitle("新消息")
            .setContentText("${sorted.size} 个会话有新消息")
            .setStyle(inbox)
            .setNumber(totalUnread.coerceAtLeast(1))
            .setBadgeIconType(NotificationCompat.BADGE_ICON_SMALL)
            .setGroup(NotificationConstants.GROUP_KEY)
            .setGroupSummary(true)
            .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setAutoCancel(true)
            .setLocalOnly(true)
            .setWhen(sorted.first().updatedAt)
            .setShowWhen(true)
            .setContentIntent(contentIntent)
        applyLockscreenPolicy(context, builder, settings)
        safeNotify(
            context,
            NotificationConstants.TAG_SUMMARY,
            NotificationConstants.ID_SUMMARY,
            builder.build(),
        )
    }

    fun cancelConversation(context: Context, conversationId: String) {
        val manager = NotificationManagerCompat.from(context)
        manager.cancel(
            NotificationConstants.conversationTag(conversationId),
            NotificationConstants.ID_CONVERSATION,
        )
        manager.cancel(
            NotificationConstants.replyFailedTag(conversationId),
            NotificationConstants.ID_REPLY_FAILED,
        )
    }

    fun cancelSummary(context: Context) {
        NotificationManagerCompat.from(context)
            .cancel(NotificationConstants.TAG_SUMMARY, NotificationConstants.ID_SUMMARY)
    }

    fun cancelAll(context: Context) {
        NotificationManagerCompat.from(context).cancelAll()
    }

    fun showQuickReplyFailed(context: Context, conversationId: String, message: String) {
        val manager = NotificationManagerCompat.from(context)
        val builder = NotificationCompat.Builder(context, NotificationConstants.CHANNEL_SILENT)
            .setSmallIcon(R.drawable.ic_stat_zakchat)
            .setContentTitle("回复未发送")
            .setContentText(message.take(80))
            .setCategory(NotificationCompat.CATEGORY_ERROR)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setAutoCancel(true)
            .setLocalOnly(true)
            .setContentIntent(NotificationRouter.contentIntent(context, conversationId))
        safeNotify(
            context,
            NotificationConstants.replyFailedTag(conversationId),
            NotificationConstants.ID_REPLY_FAILED,
            builder.build(),
        )
    }

    /**
     * 统一发布入口：显式校验 Android 13+ POST_NOTIFICATIONS 权限与系统通知开关，
     * 并捕获 SecurityException（权限在检查后被撤销的竞态）。
     */
    @SuppressLint("MissingPermission")
    private fun safeNotify(context: Context, tag: String, id: Int, notification: Notification) {
        if (Build.VERSION.SDK_INT >= 33 &&
            ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        val manager = NotificationManagerCompat.from(context)
        if (!manager.areNotificationsEnabled()) return
        runCatching { manager.notify(tag, id, notification) }
    }

    /** 锁屏内容策略：关闭时使用 PRIVATE + 通用公版（不含会话名/发送者/正文）。 */
    private fun applyLockscreenPolicy(
        context: Context,
        builder: NotificationCompat.Builder,
        settings: NotificationSettingsSnapshot,
    ) {
        if (settings.lockScreenContent) {
            builder.setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
        } else {
            val publicBuilder = NotificationCompat.Builder(context, NotificationConstants.CHANNEL_SILENT)
                .setSmallIcon(R.drawable.ic_stat_zakchat)
                .setColor(0xFF1D4ED8.toInt())
                .setContentTitle(NotificationContent.PUBLIC_TITLE)
                .setContentText(NotificationContent.PUBLIC_TEXT)
                .setPriority(NotificationCompat.PRIORITY_LOW)
            builder.setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
            builder.setPublicVersion(publicBuilder.build())
        }
    }

    fun isGroup(conversation: com.zakchat.android.data.model.Conversation?): Boolean =
        conversation?.kind == ConversationKind.Group
}
