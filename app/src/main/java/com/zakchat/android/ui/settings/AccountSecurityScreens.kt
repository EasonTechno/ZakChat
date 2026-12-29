package com.zakchat.android.ui.settings

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.platform.AccountSecurityRepository
import com.zakchat.android.platform.AccountValidation
import com.zakchat.android.platform.DeviceInfo
import com.zakchat.android.platform.DeviceListRules
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.formatRelativeTime
import kotlinx.collections.immutable.persistentListOf
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiTheme

/** 账号安全入口：设备管理、修改密码、注销账号。 */
@Composable
fun AccountSecurityScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val profile by graph.auth.profile.collectAsState()

    MochiLazyCompactTitleScaffold(
        title = "账号安全",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "account-security-current") {
            MochiListSection(header = "当前账号") {
                MochiListRow(
                    title = profile.nickname.ifBlank { "未设置昵称" },
                    subtitle = profile.email.ifBlank { profile.zakId.ifBlank { profile.id.take(12) } },
                    leading = { MochiLucideIcon("circle-user-round") },
                )
            }
        }
        item(key = "account-security-entries") {
            MochiListSection(header = "安全") {
                MochiListRow(
                    title = "设备管理",
                    subtitle = "查看已登录设备并下线其他设备",
                    leading = { MochiLucideIcon("smartphone") },
                    chevron = true,
                    onClick = { nav.push(SettingsRoutes.DEVICE_MANAGEMENT) },
                )
                MochiListRow(
                    title = "修改密码",
                    subtitle = "修改后其他设备将下线",
                    leading = { MochiLucideIcon("key-round") },
                    chevron = true,
                    onClick = { nav.push(SettingsRoutes.CHANGE_PASSWORD) },
                )
                MochiListRow(
                    title = "注销账号",
                    subtitle = "停用账号并进入 30 天冷却期",
                    leading = { MochiLucideIcon("user-round-x") },
                    chevron = true,
                    onClick = { nav.push(SettingsRoutes.DELETE_ACCOUNT) },
                )
            }
        }
        item(key = "account-security-spacer") {
            Spacer(Modifier.height(24.dp))
        }
    }
}

/** 设备管理：列出活跃设备（当前设备置顶），可下线其他设备（服务端吊销会话与设备并踢下线）。 */
@Composable
fun DeviceManagementScreen() {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val repository = remember(graph) { AccountSecurityRepository(graph) }
    var devices by remember { mutableStateOf<List<DeviceInfo>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var refreshing by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var pendingRemove by remember { mutableStateOf<DeviceInfo?>(null) }
    var removingId by remember { mutableStateOf<String?>(null) }
    var reloadTick by remember { mutableIntStateOf(0) }

    LaunchedEffect(reloadTick) {
        if (devices.isEmpty()) loading = true
        val result = repository.loadDevices()
        result.fold(
            onSuccess = {
                devices = it
                error = null
            },
            onFailure = { e ->
                error = (e as? ApiException)?.userMessage() ?: e.message?.takeIf { it.isNotBlank() } ?: "加载失败，请稍后重试"
            },
        )
        loading = false
        refreshing = false
    }

    val sortedDevices = remember(devices, graph.session.deviceId) {
        DeviceListRules.sortForDisplay(devices, graph.session.deviceId)
    }

    MochiLazyCompactTitleScaffold(
        title = "设备管理",
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarIconButton(
                onClick = {
                    if (!refreshing) {
                        refreshing = true
                        reloadTick += 1
                    }
                },
            ) {
                MochiLucideIcon("refresh-cw", contentDescription = "刷新设备列表")
            }
        },
    ) {
        when {
            loading && devices.isEmpty() -> item(key = "devices-loading") {
                Box(
                    Modifier.fillMaxWidth().padding(vertical = 48.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    MochiListStatusChip(text = "正在加载设备…")
                }
            }
            error != null && devices.isEmpty() -> item(key = "devices-error") {
                MochiEmptyState(
                    title = "无法加载设备",
                    message = error,
                    icon = { MochiLucideIcon("circle-alert", size = 48.dp) },
                    action = {
                        MochiButton(
                            onClick = {
                                refreshing = true
                                reloadTick += 1
                            },
                            style = MochiButtonStyle.Tonal,
                            minHeight = 44.dp,
                        ) {
                            Text("重试")
                        }
                    },
                )
            }
            else -> {
                if (sortedDevices.isEmpty()) {
                    item(key = "devices-empty") {
                        MochiEmptyState(
                            title = "暂无登录设备",
                            message = "登录后的设备会显示在这里。",
                            icon = { MochiLucideIcon("smartphone", size = 48.dp) },
                        )
                    }
                } else {
                    item(key = "devices-list") {
                        MochiListSection(header = "已登录设备") {
                            sortedDevices.forEach { device ->
                                val isCurrent = device.deviceId == graph.session.deviceId
                                val subtitle = buildString {
                                    append(device.platformLabel)
                                    if (device.appVersion.isNotBlank()) append(" · 版本 ").append(device.appVersion.trim())
                                    if (device.lastSeenAt > 0L) {
                                        val relative = formatRelativeTime(device.lastSeenAt)
                                        if (relative.isNotBlank()) append(" · 最近活跃 ").append(relative)
                                    }
                                }
                                MochiListRow(
                                    title = if (isCurrent) "${device.displayName}（当前设备）" else device.displayName,
                                    subtitle = subtitle,
                                    leading = { MochiLucideIcon("smartphone") },
                                    trailing = {
                                        if (isCurrent) {
                                            MochiListStatusChip(text = "当前设备")
                                        } else {
                                            MochiButton(
                                                onClick = {
                                                    if (removingId == null) pendingRemove = device
                                                },
                                                style = MochiButtonStyle.Tonal,
                                                enabled = removingId == null,
                                                minHeight = 44.dp,
                                            ) {
                                                Text("下线")
                                            }
                                        }
                                    },
                                )
                            }
                        }
                    }
                }
                if (error != null) {
                    item(key = "devices-inline-error") {
                        MochiListSection {
                            MochiListRow(
                                title = "刷新失败",
                                subtitle = error,
                                leading = { MochiLucideIcon("circle-alert") },
                                trailing = {
                                    MochiButton(
                                        onClick = {
                                            refreshing = true
                                            reloadTick += 1
                                        },
                                        style = MochiButtonStyle.Tonal,
                                        minHeight = 44.dp,
                                    ) {
                                        Text("重试")
                                    }
                                },
                            )
                        }
                    }
                }
            }
        }
        item(key = "devices-spacer") {
            Spacer(Modifier.height(24.dp))
        }
    }

    val target = pendingRemove
    MochiDialog(
        visible = target != null,
        onDismissRequest = { pendingRemove = null },
        title = "下线该设备？",
        message = target?.let { "「${it.displayName}」将立即退出登录并停止同步。" },
        icon = { MochiLucideIcon("smartphone", size = 28.dp) },
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("下线", MochiDialogActionRole.Destructive) {
                val device = target ?: return@MochiDialogAction
                pendingRemove = null
                removingId = device.deviceId
                scope.launch {
                    repository.removeDevice(device.deviceId).fold(
                        onSuccess = {
                            devices = devices.filterNot { it.deviceId == device.deviceId }
                            toast.show("已下线")
                        },
                        onFailure = { e ->
                            val message = (e as? ApiException)?.userMessage()
                                ?: e.message?.takeIf { it.isNotBlank() }
                                ?: "下线失败，请稍后重试"
                            toast.show("下线失败：$message")
                        },
                    )
                    removingId = null
                }
            },
        ),
    )
}

/** 修改密码：旧密码 / 新密码 / 确认新密码；成功后其他设备由服务端吊销。 */
@Composable
fun ChangePasswordScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val repository = remember(graph) { AccountSecurityRepository(graph) }
    var oldPassword by rememberSaveable { mutableStateOf("") }
    var newPassword by rememberSaveable { mutableStateOf("") }
    var confirmPassword by rememberSaveable { mutableStateOf("") }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    val canSubmit = oldPassword.isNotEmpty() && newPassword.isNotEmpty() && confirmPassword.isNotEmpty() && !submitting

    MochiLazyCompactTitleScaffold(
        title = "修改密码",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "change-password-fields") {
            MochiListSection(header = "密码") {
                MochiListTextFieldRow(
                    value = oldPassword,
                    onValueChange = {
                        oldPassword = it.take(AccountValidation.PASSWORD_MAX)
                        error = null
                    },
                    label = "旧密码",
                    placeholder = "请输入当前密码",
                    secure = true,
                    enabled = !submitting,
                )
                MochiListTextFieldRow(
                    value = newPassword,
                    onValueChange = {
                        newPassword = it.take(AccountValidation.PASSWORD_MAX)
                        error = null
                    },
                    label = "新密码",
                    placeholder = "8–72 位",
                    secure = true,
                    enabled = !submitting,
                )
                MochiListTextFieldRow(
                    value = confirmPassword,
                    onValueChange = {
                        confirmPassword = it.take(AccountValidation.PASSWORD_MAX)
                        error = null
                    },
                    label = "确认密码",
                    placeholder = "再次输入新密码",
                    secure = true,
                    enabled = !submitting,
                )
            }
        }
        error?.let { message ->
            item(key = "change-password-error") {
                Text(
                    text = message,
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.error,
                    modifier = Modifier
                        .padding(horizontal = 4.dp, vertical = 4.dp)
                        .semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
        }
        item(key = "change-password-submit") {
            Box(
                Modifier.fillMaxWidth().padding(top = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                MochiLoadingButton(
                    onClick = {
                        if (submitting) return@MochiLoadingButton
                        val localError = AccountValidation.validateNewPassword(oldPassword, newPassword, confirmPassword)
                        if (localError != null) {
                            error = localError
                            return@MochiLoadingButton
                        }
                        submitting = true
                        error = null
                        scope.launch {
                            repository.changePassword(oldPassword, newPassword, confirmPassword).fold(
                                onSuccess = {
                                    submitting = false
                                    toast.show("密码已修改，其他设备已下线")
                                    nav.pop()
                                },
                                onFailure = { e ->
                                    submitting = false
                                    error = (e as? ApiException)?.userMessage()
                                        ?: e.message?.takeIf { it.isNotBlank() }
                                        ?: "修改失败，请稍后重试"
                                },
                            )
                        }
                    },
                    text = "确认修改",
                    loading = submitting,
                    enabled = canSubmit,
                    minHeight = 48.dp,
                )
            }
        }
        item(key = "change-password-spacer") {
            Spacer(Modifier.height(24.dp))
        }
    }
}

/** 注销账号：说明冷却期与数据策略，密码校验 + 二次确认后调用服务端接口。 */
@Composable
fun DeleteAccountScreen() {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val repository = remember(graph) { AccountSecurityRepository(graph) }
    var password by rememberSaveable { mutableStateOf("") }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var confirmVisible by remember { mutableStateOf(false) }

    MochiLazyCompactTitleScaffold(
        title = "注销账号",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "delete-account-policy") {
            MochiListSection(header = "注销影响") {
                MochiListRow(
                    title = "冷却期",
                    subtitle = "注销后账号立即停用，30 天内为冷却期",
                    leading = { MochiLucideIcon("clock") },
                )
                MochiListRow(
                    title = "数据清理",
                    subtitle = "冷却期满后清理个人资料、聊天、联系人与朋友圈数据",
                    leading = { MochiLucideIcon("trash-2") },
                )
                MochiListRow(
                    title = "登录设备",
                    subtitle = "所有设备将立即下线且无法再次登录",
                    leading = { MochiLucideIcon("log-out") },
                )
            }
        }
        item(key = "delete-account-password") {
            MochiListSection(header = "身份验证") {
                MochiListTextFieldRow(
                    value = password,
                    onValueChange = {
                        password = it.take(AccountValidation.PASSWORD_MAX)
                        error = null
                    },
                    label = "密码",
                    placeholder = "请输入当前密码",
                    secure = true,
                    enabled = !submitting,
                )
            }
        }
        error?.let { message ->
            item(key = "delete-account-error") {
                Text(
                    text = message,
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.error,
                    modifier = Modifier
                        .padding(horizontal = 4.dp, vertical = 4.dp)
                        .semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
        }
        item(key = "delete-account-submit") {
            MochiListSection {
                MochiListButton(
                    text = if (submitting) "正在注销…" else "注销账号",
                    destructive = true,
                    centered = true,
                    onClick = {
                        if (submitting) return@MochiListButton
                        val localError = AccountValidation.validateDeleteAccount(password)
                        if (localError != null) {
                            error = localError
                        } else {
                            confirmVisible = true
                        }
                    },
                )
            }
        }
        item(key = "delete-account-spacer") {
            Spacer(Modifier.height(24.dp))
        }
    }

    MochiDialog(
        visible = confirmVisible,
        onDismissRequest = { confirmVisible = false },
        title = "确认注销账号？",
        message = "账号将立即停用并进入 30 天冷却期，所有设备会下线且无法再次登录。",
        icon = { MochiLucideIcon("circle-alert", size = 28.dp, tint = MochiTheme.colorScheme.error) },
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("确认注销", MochiDialogActionRole.Destructive) {
                if (submitting) return@MochiDialogAction
                confirmVisible = false
                val localError = AccountValidation.validateDeleteAccount(password)
                if (localError != null) {
                    error = localError
                    return@MochiDialogAction
                }
                submitting = true
                error = null
                scope.launch {
                    repository.deleteAccount(password).fold(
                        onSuccess = {
                            submitting = false
                            toast.show("账号已注销")
                            runCatching { graph.logout() }
                        },
                        onFailure = { e ->
                            submitting = false
                            val message = (e as? ApiException)?.userMessage()
                                ?: e.message?.takeIf { it.isNotBlank() }
                                ?: "注销失败，请稍后重试"
                            error = message
                            toast.show(message)
                        },
                    )
                }
            },
        ),
    )
}
