package com.zakchat.android.data.remote

import android.content.Context
import android.content.SharedPreferences
import com.zakchat.android.data.codec.toImCredentials
import com.zakchat.android.data.codec.toJson
import com.zakchat.android.data.codec.toUserProfile
import com.zakchat.android.data.model.AuthSession
import com.zakchat.android.data.model.ImCredentials
import com.zakchat.android.data.model.RemoteUser
import com.zakchat.android.data.model.UserProfile
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONObject
import java.util.UUID

/**
 * 登录会话本地存储：access / refresh token、设备 id、当前用户资料与服务端下发的 IM 凭证。
 * 仅保存在应用私有 SharedPreferences；登出时清空（设备 id 保留，用于同一安装重新登录）。
 */
class SessionStore(context: Context) {
    private val prefs: SharedPreferences = context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val lock = Any()

    private val _profile = MutableStateFlow(loadProfile())
    val profile: StateFlow<UserProfile> = _profile.asStateFlow()

    private val _im = MutableStateFlow(loadIm())
    val im: StateFlow<ImCredentials?> = _im.asStateFlow()

    val deviceId: String
        get() = synchronized(lock) {
            val existing = prefs.getString(KEY_DEVICE_ID, null)
            if (!existing.isNullOrBlank()) return existing
            val created = UUID.randomUUID().toString()
            prefs.edit().putString(KEY_DEVICE_ID, created).apply()
            created
        }

    fun accessToken(): String? = prefs.getString(KEY_ACCESS_TOKEN, null)?.takeIf { it.isNotBlank() }

    fun refreshToken(): String? = prefs.getString(KEY_REFRESH_TOKEN, null)?.takeIf { it.isNotBlank() }

    fun hasSession(): Boolean = !accessToken().isNullOrBlank() && !refreshToken().isNullOrBlank()

    fun currentUserId(): String? = _profile.value.id.takeIf { it.isNotBlank() }

    fun saveSession(session: AuthSession) {
        synchronized(lock) {
            val now = System.currentTimeMillis()
            prefs.edit()
                .putString(KEY_ACCESS_TOKEN, session.accessToken)
                .putString(KEY_REFRESH_TOKEN, session.refreshToken)
                .putLong(KEY_ACCESS_EXPIRES_AT, now + session.expiresIn * 1000L)
                .putLong(KEY_REFRESH_EXPIRES_AT, now + session.refreshExpiresIn * 1000L)
                .apply()
            persistProfile(profileFromRemote(session.user))
            persistIm(session.im)
        }
    }

    fun updateTokens(accessToken: String, refreshToken: String, expiresIn: Long, refreshExpiresIn: Long) {
        synchronized(lock) {
            val now = System.currentTimeMillis()
            prefs.edit()
                .putString(KEY_ACCESS_TOKEN, accessToken)
                .putString(KEY_REFRESH_TOKEN, refreshToken)
                .putLong(KEY_ACCESS_EXPIRES_AT, now + expiresIn * 1000L)
                .putLong(KEY_REFRESH_EXPIRES_AT, now + refreshExpiresIn * 1000L)
                .apply()
        }
    }

    fun updateProfile(profile: UserProfile) {
        synchronized(lock) { persistProfile(profile) }
    }

    fun updateIm(im: ImCredentials) {
        synchronized(lock) { persistIm(im) }
    }

    /** 清空登录会话与账号资料（保留设备 id）。 */
    fun clear() {
        synchronized(lock) {
            prefs.edit()
                .remove(KEY_ACCESS_TOKEN)
                .remove(KEY_REFRESH_TOKEN)
                .remove(KEY_ACCESS_EXPIRES_AT)
                .remove(KEY_REFRESH_EXPIRES_AT)
                .remove(KEY_USER)
                .remove(KEY_IM)
                .apply()
            _profile.value = UserProfile()
            _im.value = null
        }
    }

    private fun persistProfile(profile: UserProfile) {
        prefs.edit().putString(KEY_USER, profile.toJson().toString()).apply()
        _profile.value = profile
    }

    private fun persistIm(im: ImCredentials) {
        prefs.edit().putString(KEY_IM, im.toJson().toString()).apply()
        _im.value = im
    }

    private fun loadProfile(): UserProfile {
        val raw = prefs.getString(KEY_USER, null) ?: return UserProfile()
        return runCatching { JSONObject(raw).toUserProfile() }.getOrDefault(UserProfile())
    }

    private fun loadIm(): ImCredentials? {
        val raw = prefs.getString(KEY_IM, null) ?: return null
        return runCatching { JSONObject(raw).toImCredentials() }.getOrNull()
    }

    companion object {
        private val PREFS_NAME = "zakchat_session" + com.zakchat.android.data.ServerPolicy.storageSuffix
        private const val KEY_ACCESS_TOKEN = "access_token"
        private const val KEY_REFRESH_TOKEN = "refresh_token"
        private const val KEY_ACCESS_EXPIRES_AT = "access_expires_at"
        private const val KEY_REFRESH_EXPIRES_AT = "refresh_expires_at"
        private const val KEY_DEVICE_ID = "device_id"
        private const val KEY_USER = "user"
        private const val KEY_IM = "im"

        fun profileFromRemote(user: RemoteUser): UserProfile = UserProfile(
            id = user.summary.id,
            zakId = user.summary.zakId,
            nickname = user.summary.displayName,
            bio = user.summary.bio,
            avatarPath = user.summary.avatarUrl,
            isElite = user.isElite,
            email = user.email.orEmpty(),
            profileCompleted = user.profileCompleted,
        )
    }
}
