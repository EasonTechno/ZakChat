package com.zakchat.android.platform

import android.content.Context
import android.content.SharedPreferences
import com.zakchat.android.data.ServerPolicy
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** 字体大小档位：全局通过 LocalDensity.fontScale 生效。 */
enum class FontSizeOption(val label: String, val scale: Float) {
    Small("小", 0.9f),
    Standard("标准", 1.0f),
    Large("大", 1.15f),
    ExtraLarge("特大", 1.3f);

    companion object {
        fun fromName(raw: String?): FontSizeOption = entries.firstOrNull { it.name == raw } ?: Standard
    }
}

data class UiPreferencesState(
    val fontSize: FontSizeOption = FontSizeOption.Standard,
    /** 聊天背景 id；内置纯色/内置图由 UI 层解析。 */
    val chatBackground: String = ChatBackgroundIds.DEFAULT,
    /** 锁屏是否显示消息内容。 */
    val lockScreenContent: Boolean = true,
    /** Android 13+ 通知权限首次申请提示是否已经触发过。 */
    val notificationPrompted: Boolean = false,
)

object ChatBackgroundIds {
    const val DEFAULT = "default"
    const val SOLID_MIST = "solid_mist"
    const val SOLID_WARM = "solid_warm"
    const val SOLID_MINT = "solid_mint"
    const val SOLID_SKY = "solid_sky"
    const val SOLID_DUSK = "solid_dusk"
    const val PATTERN_WAVES = "pattern_waves"
    const val PATTERN_DOTS = "pattern_dots"
}

/**
 * 平台/显示补充偏好（不依赖 WP-2 的 SettingsRepository，持久化在独立 SharedPreferences）。
 * 包含字体大小、聊天背景、锁屏内容显示与通知权限提示状态；供 ZakChatApp、设置页与通知中心共用。
 */
class UiPreferences private constructor(context: Context) {
    private val prefs: SharedPreferences =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val _state = MutableStateFlow(read())
    val state: StateFlow<UiPreferencesState> = _state.asStateFlow()

    private fun read(): UiPreferencesState = UiPreferencesState(
        fontSize = FontSizeOption.fromName(prefs.getString(KEY_FONT_SIZE, FontSizeOption.Standard.name)),
        chatBackground = prefs.getString(KEY_CHAT_BACKGROUND, ChatBackgroundIds.DEFAULT)?.takeIf { it.isNotBlank() }
            ?: ChatBackgroundIds.DEFAULT,
        lockScreenContent = prefs.getBoolean(KEY_LOCK_SCREEN_CONTENT, true),
        notificationPrompted = prefs.getBoolean(KEY_NOTIFICATION_PROMPTED, false),
    )

    private fun write(transform: (UiPreferencesState) -> UiPreferencesState) {
        val next = transform(_state.value)
        _state.value = next
        prefs.edit()
            .putString(KEY_FONT_SIZE, next.fontSize.name)
            .putString(KEY_CHAT_BACKGROUND, next.chatBackground)
            .putBoolean(KEY_LOCK_SCREEN_CONTENT, next.lockScreenContent)
            .putBoolean(KEY_NOTIFICATION_PROMPTED, next.notificationPrompted)
            .apply()
    }

    fun setFontSize(value: FontSizeOption) = write { it.copy(fontSize = value) }

    fun setChatBackground(value: String) = write {
        it.copy(chatBackground = value.takeIf { id -> id.isNotBlank() } ?: ChatBackgroundIds.DEFAULT)
    }

    fun setLockScreenContent(enabled: Boolean) = write { it.copy(lockScreenContent = enabled) }

    fun markNotificationPrompted() {
        if (_state.value.notificationPrompted) return
        write { it.copy(notificationPrompted = true) }
    }

    companion object {
        private val PREFS_NAME = "zakchat_ui_prefs" + ServerPolicy.storageSuffix
        private const val KEY_FONT_SIZE = "font_size"
        private const val KEY_CHAT_BACKGROUND = "chat_background"
        private const val KEY_LOCK_SCREEN_CONTENT = "lock_screen_content"
        private const val KEY_NOTIFICATION_PROMPTED = "notification_prompted"

        @Volatile
        private var instance: UiPreferences? = null

        fun of(context: Context): UiPreferences {
            val app = context.applicationContext
            return instance ?: synchronized(this) {
                instance ?: UiPreferences(app).also { instance = it }
            }
        }
    }
}
