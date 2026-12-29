package com.zakchat.android.platform

import com.zakchat.android.AppGraph
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.data.remote.SessionStore

/**
 * 账号安全仓库：设备管理、修改密码、账号注销。
 * 只调用真实服务端接口（`PlatformApi`），不做任何演示数据或本地伪造成功。
 */
class AccountSecurityRepository(private val graph: AppGraph) {
    private val api = PlatformApi(
        baseUrlProvider = { graph.api.baseUrl },
        accessTokenProvider = { graph.session.accessToken() },
        refreshTokens = { refreshAccessToken() },
        onUnauthorized = { runCatching { graph.auth.logout() } },
    )

    /** 与 `LocalAuthRepository.refreshAccessToken` 相同的单飞刷新语义；失败返回 false 由调用方结束会话。 */
    private suspend fun refreshAccessToken(): Boolean {
        val refresh = graph.session.refreshToken()?.takeIf { it.isNotBlank() } ?: return false
        val auth = runCatching { graph.api.refresh(refresh, graph.session.deviceId) }.getOrNull() ?: return false
        graph.session.updateTokens(auth.accessToken, auth.refreshToken, auth.expiresIn, auth.refreshExpiresIn)
        if (auth.user.summary.id.isNotBlank()) {
            val remote = SessionStore.profileFromRemote(auth.user)
            val local = graph.session.profile.value
            graph.session.updateProfile(
                remote.copy(
                    id = remote.id.ifBlank { local.id },
                    zakId = remote.zakId.ifBlank { local.zakId },
                    nickname = remote.nickname.ifBlank { local.nickname },
                    bio = remote.bio.ifBlank { local.bio },
                    avatarPath = remote.avatarPath ?: local.avatarPath,
                    email = remote.email.ifBlank { local.email },
                    profileCompleted = remote.profileCompleted || local.profileCompleted,
                ),
            )
        }
        if (auth.im.token.isNotBlank()) graph.session.updateIm(auth.im)
        return true
    }

    suspend fun loadDevices(): Result<List<DeviceInfo>> = runCatching { api.fetchDevices() }

    suspend fun removeDevice(deviceId: String): Result<Unit> = runCatching {
        val id = deviceId.trim()
        require(id.isNotEmpty()) { "设备不存在" }
        if (id == graph.session.deviceId) throw IllegalArgumentException("不能下线当前设备")
        api.removeDevice(id)
    }

    suspend fun changePassword(
        oldPassword: String,
        newPassword: String,
        confirmPassword: String,
    ): Result<Unit> = runCatching {
        AccountValidation.validateNewPassword(oldPassword, newPassword, confirmPassword)?.let {
            throw IllegalArgumentException(it)
        }
        try {
            api.changePassword(oldPassword, newPassword)
        } catch (e: ApiException) {
            throw AccountValidation.mapPasswordChangeError(e)
        }
    }

    suspend fun deleteAccount(password: String): Result<Unit> = runCatching {
        AccountValidation.validateDeleteAccount(password)?.let {
            throw IllegalArgumentException(it)
        }
        api.deleteAccount(password)
    }
}
