package com.zakchat.android.notification

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.content.Context
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.os.Build

/**
 * 通知渠道：按「声音 / 振动」两种开关组合预建四条渠道（含低重要性静音通道），
 * 通知发布时按当前设置选择渠道，保证开关切换立即生效且不修改已创建渠道的重要性。
 */
object NotificationChannels {
    private val vibratePattern = longArrayOf(0L, 250L, 200L, 250L)

    fun ensureCreated(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val manager = context.getSystemService(NotificationManager::class.java) ?: return
        val soundUri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
        val audioAttributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_NOTIFICATION)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
        fun create(
            id: String,
            name: String,
            description: String,
            importance: Int,
            sound: Boolean,
            vibrate: Boolean,
        ): NotificationChannel = NotificationChannel(id, name, importance).apply {
            this.description = description
            setShowBadge(true)
            enableLights(false)
            enableVibration(vibrate)
            if (vibrate) vibrationPattern = NotificationChannels.vibratePattern
            if (sound) setSound(soundUri, audioAttributes) else setSound(null, null)
        }
        val channels = listOf(
            create(
                NotificationConstants.CHANNEL_SOUND_VIBRATE,
                "新消息（声音与振动）",
                "新消息通知：提示音与振动",
                NotificationManager.IMPORTANCE_HIGH,
                sound = true,
                vibrate = true,
            ),
            create(
                NotificationConstants.CHANNEL_SOUND,
                "新消息（仅提示音）",
                "新消息通知：仅提示音",
                NotificationManager.IMPORTANCE_HIGH,
                sound = true,
                vibrate = false,
            ),
            create(
                NotificationConstants.CHANNEL_VIBRATE,
                "新消息（仅振动）",
                "新消息通知：仅振动",
                NotificationManager.IMPORTANCE_HIGH,
                sound = false,
                vibrate = true,
            ),
            create(
                NotificationConstants.CHANNEL_SILENT,
                "新消息（静音）",
                "新消息通知：静默提醒",
                NotificationManager.IMPORTANCE_LOW,
                sound = false,
                vibrate = false,
            ),
        )
        manager.createNotificationChannels(channels)
    }

    fun channelId(sound: Boolean, vibrate: Boolean): String = when {
        sound && vibrate -> NotificationConstants.CHANNEL_SOUND_VIBRATE
        sound -> NotificationConstants.CHANNEL_SOUND
        vibrate -> NotificationConstants.CHANNEL_VIBRATE
        else -> NotificationConstants.CHANNEL_SILENT
    }
}
