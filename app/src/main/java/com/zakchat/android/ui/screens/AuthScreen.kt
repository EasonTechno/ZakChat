package com.zakchat.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.hostOf
import kotlinx.collections.immutable.persistentListOf
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiActivityIndicator
import ui.feice.mochi.basic.MochiAvatar
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiDefaults
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

/**
 * 登录 / 注册页（真实 Rust 服务端接口）。
 * 错误统一用 MochiDialog 展示（按服务端 ErrorEnvelope code 映射中文文案），服务端地址可在本页配置。
 */
@Composable
fun AuthScreen() {
    val graph = LocalGraph.current
    val settings by graph.settings.settings.collectAsState()
    val scope = rememberCoroutineScope()
    val serverSheet = rememberMochiSheetState()
    val forgotSheet = rememberMochiSheetState()

    var mode by rememberSaveable { mutableIntStateOf(0) }
    var identifier by rememberSaveable { mutableStateOf("") }
    var email by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var displayName by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    var loading by remember { mutableStateOf(false) }
    var sendingCode by remember { mutableStateOf(false) }
    var cooldown by remember { mutableIntStateOf(0) }
    var codeInfo by remember { mutableStateOf<String?>(null) }
    var mailDisabled by remember { mutableStateOf(false) }
    var errorDialog by remember { mutableStateOf<String?>(null) }
    var errorTitle by remember { mutableStateOf("登录失败") }

    LaunchedEffect(cooldown) {
        if (cooldown > 0) {
            delay(1000)
            cooldown -= 1
        }
    }

    fun fail(title: String, message: String) {
        errorTitle = title
        errorDialog = message
    }

    fun sendRegisterCode() {
        val cleanEmail = email.trim().lowercase()
        if (!EMAIL_REGEX.matches(cleanEmail)) {
            fail("发送验证码失败", "请输入有效的邮箱地址")
            return
        }
        if (sendingCode || cooldown > 0) return
        sendingCode = true
        codeInfo = null
        scope.launch {
            graph.auth.requestEmailCode(cleanEmail, "register")
                .onSuccess { result ->
                    sendingCode = false
                    cooldown = result.resendAfter.toInt().coerceIn(1, 600)
                    codeInfo = "验证码已发送至 $cleanEmail（${result.expiresIn} 秒内有效）"
                }
                .onFailure { error ->
                    sendingCode = false
                    val apiError = error as? ApiException
                    if (apiError?.code == "mail_disabled") {
                        mailDisabled = true
                        codeInfo = "服务端未启用邮箱验证码服务（MAIL_ENABLED=false），可直接注册"
                    } else {
                        fail("发送验证码失败", apiError?.userMessage() ?: error.message ?: "发送失败")
                    }
                }
        }
    }

    fun submit() {
        if (loading) return
        if (mode == 0) {
            val id = identifier.trim()
            if (id.isEmpty()) {
                fail("登录失败", "请输入邮箱、用户名或 Rain ID")
                return
            }
            if (password.length < 8) {
                fail("登录失败", "密码至少 8 位")
                return
            }
            loading = true
            scope.launch {
                val result = graph.auth.login(id, password)
                loading = false
                result.onFailure { error ->
                    fail("登录失败", (error as? ApiException)?.userMessage() ?: error.message ?: "登录失败")
                }
            }
        } else {
            val cleanEmail = email.trim().lowercase()
            val name = displayName.trim()
            if (!EMAIL_REGEX.matches(cleanEmail)) {
                fail("注册失败", "请输入有效的邮箱地址")
                return
            }
            if (name.length > 32) {
                fail("注册失败", "昵称最多 32 字")
                return
            }
            if (password.length < 8) {
                fail("注册失败", "密码至少 8 位")
                return
            }
            if (!mailDisabled && code.isBlank()) {
                fail("注册失败", "请先获取并输入邮箱验证码")
                return
            }
            loading = true
            scope.launch {
                val result = graph.auth.register(cleanEmail, name, password, if (mailDisabled) "" else code.trim())
                loading = false
                result.onFailure { error ->
                    fail("注册失败", (error as? ApiException)?.userMessage() ?: error.message ?: "注册失败")
                }
            }
        }
    }

    MochiLazyCompactTitleScaffold(title = "ZakChat") {
        item(key = "auth-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatar(initials = "ZC", size = 76.dp)
                Text(
                    text = "ZakChat",
                    style = MochiTheme.textStyles.largeTitle.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                Text(
                    text = "使用邮箱登录，与好友、群聊和 AI 联系人保持同步",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    MochiListStatusChip(
                        text = "真实服务端",
                        containerColor = MochiTheme.colorScheme.primaryContainer,
                        contentColor = MochiTheme.colorScheme.onPrimaryContainer,
                    )
                    MochiListStatusChip(
                        text = hostOf(settings.apiBaseUrl).ifBlank { "未配置服务端" },
                        containerColor = MochiTheme.colorScheme.secondaryContainer,
                        contentColor = MochiTheme.colorScheme.onSecondaryContainer,
                    )
                }
            }
        }
        item(key = "auth-mode") {
            MochiSegmentedControl(
                selectedIndex = mode,
                onSelect = { mode = it; errorDialog = null },
                items = persistentListOf("登录", "注册"),
                modifier = Modifier.fillMaxWidth(),
            )
        }
        item(key = "auth-form") {
            MochiListSection(
                header = if (mode == 0) "账号登录" else "邮箱注册",
                footer = if (mode == 0) {
                    "支持邮箱（大小写不敏感）、既有用户名或 Rain ID 登录；忘记密码可通过下方入口重置。"
                } else {
                    "支持主流邮箱域名（qq.com、163.com、126.com、gmail.com、outlook.com、icloud.com 等）；需先获取邮箱验证码，昵称可稍后在资料页补充。"
                },
            ) {
                if (mode == 0) {
                    MochiListTextFieldRow(
                        value = identifier,
                        onValueChange = { identifier = it.take(254) },
                        label = "邮箱 / 用户名 / Rain ID",
                        placeholder = "name@qq.com 或用户名",
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
                    )
                } else {
                    MochiListTextFieldRow(
                        value = email,
                        onValueChange = { email = it.take(254); codeInfo = null },
                        label = "邮箱",
                        placeholder = "name@qq.com",
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
                    )
                    MochiListTextFieldRow(
                        value = code,
                        onValueChange = { code = it.filter { ch -> ch.isDigit() }.take(8) },
                        label = "邮箱验证码",
                        placeholder = "输入邮箱收到的验证码",
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                    )
                    MochiListTextFieldRow(
                        value = displayName,
                        onValueChange = { displayName = it.take(32) },
                        label = "昵称（可选）",
                        placeholder = "好友看到的名字",
                    )
                }
                MochiListTextFieldRow(
                    value = password,
                    onValueChange = { password = it.take(72) },
                    label = "密码",
                    placeholder = "至少 8 位",
                    secure = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                )
                if (mode == 1) {
                    Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                        MochiLoadingButton(
                            onClick = { sendRegisterCode() },
                            text = when {
                                cooldown > 0 -> "重新发送验证码（${cooldown}s）"
                                mailDisabled -> "服务端未启用验证码（直接注册）"
                                else -> "发送邮箱验证码"
                            },
                            loading = sendingCode,
                            enabled = EMAIL_REGEX.matches(email.trim().lowercase()) && !sendingCode && cooldown == 0 && !mailDisabled,
                        )
                    }
                    codeInfo?.let { info ->
                        Text(
                            text = info,
                            style = MochiTheme.textStyles.footnote,
                            color = MochiTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(start = 4.dp, top = 6.dp),
                        )
                    }
                } else {
                    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
                        MochiButton(
                            onClick = { forgotSheet.show() },
                            style = MochiButtonStyle.Text,
                        ) {
                            Text("忘记密码？")
                        }
                    }
                }
            }
        }
        item(key = "auth-submit") {
            Box(Modifier.fillMaxWidth().padding(top = 8.dp), contentAlignment = Alignment.Center) {
                MochiLoadingButton(
                    onClick = { submit() },
                    text = if (mode == 0) "登录" else "注册并登录",
                    loading = loading,
                    enabled = !loading,
                )
            }
        }
        item(key = "auth-server") {
            MochiListSection(
                header = "服务端",
                footer = "模拟器访问宿主机默认使用 http://10.0.2.2:8080；可随时修改并测试连接。",
            ) {
                MochiListRow(
                    title = "服务端地址",
                    subtitle = settings.apiBaseUrl,
                    leading = { MochiLucideIcon("server") },
                    chevron = true,
                    onClick = { serverSheet.show() },
                )
            }
        }
        item(key = "auth-bottom") {
            Spacer(Modifier.height(24.dp))
        }
    }

    MochiSheet(state = serverSheet) {
        MochiSheetHeader(
            title = "服务端地址",
            navigationIcon = {
                MochiBarIconButton(onClick = { serverSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            var url by remember(settings.apiBaseUrl) { mutableStateOf(settings.apiBaseUrl) }
            var testing by remember { mutableStateOf(false) }
            var status by remember { mutableStateOf<String?>(null) }
            MochiListSection(footer = "例如 http://10.0.2.2:8080（模拟器）或 http://192.168.x.x:8080（真机局域网）。") {
                MochiTextField(
                    value = url,
                    onValueChange = { url = it.trim() },
                    placeholder = "http://10.0.2.2:8080",
                    leading = { MochiLucideIcon("server", size = 20.dp) },
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            status?.let { text ->
                Box(Modifier.fillMaxWidth().padding(vertical = 6.dp), contentAlignment = Alignment.Center) {
                    Text(
                        text = text,
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                MochiButton(
                    onClick = {
                        graph.settings.setApiBaseUrl(url)
                        status = "已保存"
                    },
                    enabled = url.isNotBlank(),
                    style = MochiButtonStyle.Tonal,
                ) {
                    Text("保存地址")
                }
                MochiLoadingButton(
                    onClick = {
                        if (testing) return@MochiLoadingButton
                        testing = true
                        status = "正在测试连接…"
                        scope.launch {
                            graph.settings.setApiBaseUrl(url)
                            val result = graph.api.health()
                            testing = false
                            if (result.isSuccess) {
                                status = "连接成功"
                            } else {
                                val err = result.exceptionOrNull()
                                status = "连接失败：" + ((err as? ApiException)?.userMessage() ?: err?.message ?: "未知错误")
                            }
                        }
                    },
                    text = "测试连接",
                    loading = testing,
                    enabled = url.isNotBlank() && !testing,
                )
            }
        }
    }

    var forgotEmail by remember { mutableStateOf("") }
    var forgotCode by remember { mutableStateOf("") }
    var forgotNewPassword by remember { mutableStateOf("") }
    var forgotSending by remember { mutableStateOf(false) }
    var forgotBusy by remember { mutableStateOf(false) }
    var forgotInfo by remember { mutableStateOf<String?>(null) }

    fun sendResetCode() {
        val cleanEmail = forgotEmail.trim().lowercase()
        if (!EMAIL_REGEX.matches(cleanEmail)) {
            fail("发送验证码失败", "请输入有效的邮箱地址")
            return
        }
        if (forgotSending) return
        forgotSending = true
        forgotInfo = null
        scope.launch {
            graph.auth.forgotPassword(cleanEmail)
                .onSuccess {
                    forgotSending = false
                    forgotInfo = "若该邮箱已注册，重置验证码已发送，请查收邮件"
                }
                .onFailure { error ->
                    forgotSending = false
                    fail("发送验证码失败", (error as? ApiException)?.userMessage() ?: error.message ?: "发送失败")
                }
        }
    }

    fun resetPassword() {
        val cleanEmail = forgotEmail.trim().lowercase()
        if (!EMAIL_REGEX.matches(cleanEmail)) {
            fail("重置失败", "请输入有效的邮箱地址")
            return
        }
        if (forgotCode.isBlank()) {
            fail("重置失败", "请输入邮箱验证码")
            return
        }
        if (forgotNewPassword.length < 8) {
            fail("重置失败", "新密码至少 8 位")
            return
        }
        if (forgotBusy) return
        forgotBusy = true
        scope.launch {
            graph.auth.resetPassword(cleanEmail, forgotCode.trim(), forgotNewPassword)
                .onSuccess {
                    forgotBusy = false
                    forgotSheet.hide()
                    forgotCode = ""
                    forgotNewPassword = ""
                    forgotInfo = null
                    mode = 0
                    identifier = cleanEmail
                    fail("密码已重置", "请使用新密码登录")
                }
                .onFailure { error ->
                    forgotBusy = false
                    fail("重置失败", (error as? ApiException)?.userMessage() ?: error.message ?: "重置失败")
                }
        }
    }

    MochiSheet(state = forgotSheet) {
        MochiSheetHeader(
            title = "找回密码",
            navigationIcon = {
                MochiBarIconButton(onClick = { forgotSheet.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(footer = "向注册邮箱发送重置验证码；验证通过后设置新密码（至少 8 位）。") {
                MochiListTextFieldRow(
                    value = forgotEmail,
                    onValueChange = { forgotEmail = it.take(254); forgotInfo = null },
                    label = "注册邮箱",
                    placeholder = "name@qq.com",
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
                )
                MochiListTextFieldRow(
                    value = forgotCode,
                    onValueChange = { forgotCode = it.filter { ch -> ch.isDigit() }.take(8) },
                    label = "验证码",
                    placeholder = "邮箱收到的验证码",
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                )
                MochiListTextFieldRow(
                    value = forgotNewPassword,
                    onValueChange = { forgotNewPassword = it.take(72) },
                    label = "新密码",
                    placeholder = "至少 8 位",
                    secure = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                )
            }
            forgotInfo?.let { info ->
                Box(Modifier.fillMaxWidth().padding(vertical = 6.dp), contentAlignment = Alignment.Center) {
                    Text(
                        text = info,
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 6.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                MochiLoadingButton(
                    onClick = { sendResetCode() },
                    text = "发送验证码",
                    loading = forgotSending,
                    enabled = EMAIL_REGEX.matches(forgotEmail.trim().lowercase()) && !forgotSending,
                )
                MochiLoadingButton(
                    onClick = { resetPassword() },
                    text = "重置密码",
                    loading = forgotBusy,
                    enabled = EMAIL_REGEX.matches(forgotEmail.trim().lowercase()) &&
                        forgotCode.isNotBlank() && forgotNewPassword.length >= 8 && !forgotBusy,
                )
            }
        }
    }

    MochiDialog(
        visible = errorDialog != null,
        onDismissRequest = { errorDialog = null },
        title = errorTitle,
        message = errorDialog.orEmpty(),
        actions = persistentListOf(
            MochiDialogAction("知道了", MochiDialogActionRole.Cancel) { errorDialog = null },
        ),
    )
}

private val EMAIL_REGEX = Regex("^[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\\.[A-Za-z]{2,}$")

@Composable
fun RestoringSessionScreen() {
    Box(
        modifier = Modifier.fillMaxSize().background(MochiDefaults.groupedBackground()),
        contentAlignment = Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
            MochiActivityIndicator(size = 32.dp)
            Text(
                text = "正在恢复会话…",
                style = MochiTheme.textStyles.footnote,
                color = MochiTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}
