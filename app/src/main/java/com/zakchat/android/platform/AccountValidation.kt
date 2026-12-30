package com.zakchat.android.platform

import com.zakchat.android.data.remote.ApiException

/** 账号安全表单校验（纯函数，便于单元测试；错误文案直接面向用户）。 */
object AccountValidation {
    const val PASSWORD_MIN = 8
    const val PASSWORD_MAX = 72

    /** 修改密码校验：返回 null 表示通过。 */
    fun validateNewPassword(oldPassword: String, newPassword: String, confirmPassword: String): String? {
        if (oldPassword.isEmpty()) return "请输入旧密码"
        if (newPassword.length !in PASSWORD_MIN..PASSWORD_MAX) return "新密码长度需为 8–72 位"
        if (newPassword == oldPassword) return "新密码不能与旧密码相同"
        if (newPassword != confirmPassword) return "两次输入的新密码不一致"
        return null
    }

    /** 注销账号校验：返回 null 表示通过。 */
    fun validateDeleteAccount(password: String): String? =
        if (password.isEmpty()) "请输入密码" else null

    /** 把服务端修改密码的校验错误映射为面向用户的提示。 */
    fun mapPasswordChangeError(error: ApiException): ApiException {
        if (error.code != "validation_error") return error
        val field = error.details?.optString("field", "").orEmpty()
        val message = when (field) {
            "old_password" -> "旧密码不正确"
            "new_password" -> "新密码长度需为 8–72 位"
            else -> return error
        }
        return ApiException(
            code = if (field == "old_password") "old_password_wrong" else error.code,
            message = message,
            httpStatus = error.httpStatus,
            details = error.details,
            requestId = error.requestId,
            retryable = error.retryable,
        )
    }

    /** 设备管理 / 注销接口尚未在当前服务端提供时的统一错误。 */
    fun accountDeleteUnsupportedError(httpStatus: Int): ApiException =
        ApiException(
            code = "account_delete_unsupported",
            message = "当前服务端版本暂不支持注销账号",
            httpStatus = httpStatus,
        )
}

/** 设备列表展示规则：只展示活跃设备，当前设备置顶，其余按最近活跃时间倒序。 */
object DeviceListRules {
    fun activeDevices(devices: List<DeviceInfo>): List<DeviceInfo> = devices.filter { it.isActive }

    fun sortForDisplay(devices: List<DeviceInfo>, currentDeviceId: String): List<DeviceInfo> =
        activeDevices(devices).sortedWith(
            compareByDescending<DeviceInfo> { it.deviceId == currentDeviceId }
                .thenByDescending { it.lastSeenAt }
                .thenByDescending { it.createdAt }
                .thenBy { it.displayName.lowercase() },
        )
}
