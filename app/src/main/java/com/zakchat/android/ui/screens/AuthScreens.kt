package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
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
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.zakchat.android.BuildConfig
import com.zakchat.android.data.model.EmailCodeResult
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLargeTitleScaffold
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized
import java.io.IOException
import java.util.Locale

/** 服务端默认主流邮箱白名单（仅作为输入提示；最终以服务端 email_domain_not_allowed 错误为准）。 */
internal val SUPPORTED_EMAIL_DOMAINS = listOf(
    "qq.com", "foxmail.com", "163.com", "126.com", "yeah.net",
    "gmail.com", "outlook.com", "hotmail.com", "live.com", "icloud.com",
    "me.com", "yahoo.com", "sina.com", "sohu.com", "139.com", "189.cn",
)

internal val SUPPORTED_EMAIL_HINT = SUPPORTED_EMAIL_DOMAINS.joinToString("、")

internal fun authErrorMessage(error: Throwable?): String {
    val fallback = "操作失败，请稍后重试"
    return when (error) {
        null -> fallback
        is IllegalArgumentException -> error.message ?: fallback
        is ApiException -> when (error.code) {
            "email_domain_not_allowed" -> error.message.ifBlank { "仅支持主流邮箱域名：$SUPPORTED_EMAIL_HINT" }
            "email_taken" -> "该邮箱已被注册，请直接登录"
            "invalid_credentials" -> "邮箱或密码错误"
            "virtual_login_forbidden" -> "该账号不可登录"
            "account_disabled" -> "账号已注销或禁用"
            "code_required" -> "请先获取邮箱验证码"
            "code_invalid" -> "验证码错误，请检查后重试"
            "code_expired" -> "验证码已过期，请重新获取"
            "code_too_many_attempts" -> "验证码尝试次数过多，请重新获取"
            "rate_limited", "too_many_requests" -> "操作过于频繁，请稍后再试（重发需等待 60 秒冷却）"
            "mail_disabled", "mail_not_configured" -> "服务端未启用邮箱验证码服务（MAIL_ENABLED=false）"
            "mail_send_failed", "email_send_failed" -> "验证码邮件发送失败，请稍后重试"
            "validation_error" -> error.message.ifBlank { "输入内容不合法" }
            else -> when {
                error.status == 429 -> "操作过于频繁，请稍后再试"
                else -> error.message.ifBlank { "请求失败（HTTP ${error.status}）" }
            }
        }
        is IOException -> "无法连接服务端，请检查网络后重试"
        else -> error.message ?: fallback
    }
}

private fun normalizeEmailInput(raw: String): String = raw.trim().lowercase(Locale.ROOT)

private fun isCodeEndpointMissing(error: Throwable?): Boolean =
    error is ApiException && (
        error.status == 404 || error.status == 405 ||
            error.code in setOf("not_found", "mail_disabled")
        )

/** 验证码倒计时：每秒减一。 */
@Composable
private fun rememberCooldownTicker(cooldown: Int, onTick: (Int) -> Unit) {
    LaunchedEffect(cooldown) {
        if (cooldown > 0) {
            delay(1000)
            onTick((cooldown - 1).coerceAtLeast(0))
        }
    }
}

@Composable
private fun AuthErrorRow(title: String, message: String) {
    MochiListSection {
        MochiListRow(
            title = title,
            subtitle = message,
            leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
        )
    }
}

// ------------------------------------------------------------------ 登录 / 注册 / 找回密码入口

@Composable
fun AuthScreen() {
    // 0 登录，1 注册（单页表单），2 找回密码
    var mode by rememberSaveable { mutableIntStateOf(0) }
    var prefilledEmail by rememberSaveable { mutableStateOf("") }
    when (mode) {
        0 -> LoginView(
            initialEmail = prefilledEmail,
            onRegister = {
                prefilledEmail = ""
                mode = 1
            },
            onForgot = {
                prefilledEmail = ""
                mode = 2
            },
        )
        1 -> RegisterScreen(
            onLogin = { mode = 0 },
            onForgot = {
                prefilledEmail = ""
                mode = 2
            },
        )
        else -> ForgotPasswordScreen(
            onBack = { mode = 0 },
            onDone = { email ->
                prefilledEmail = email
                mode = 0
            },
        )
    }
}

@Composable
private fun LoginView(initialEmail: String, onRegister: () -> Unit, onForgot: () -> Unit) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val settings by graph.settings.settings.collectAsState()
    val serverSheet = rememberMochiSheetState()
    var email by rememberSaveable(initialEmail) { mutableStateOf(initialEmail) }
    var password by rememberSaveable { mutableStateOf("") }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun submit() {
        if (submitting) return
        val clean = normalizeEmailInput(email)
        if (clean.isEmpty() || clean.contains("@")) graph.auth.validateEmail(clean)?.let {
            error = it
            return
        }
        if (password.isEmpty()) {
            error = "请输入密码"
            return
        }
        error = null
        submitting = true
        scope.launch {
            val result = graph.auth.login(clean, password)
            submitting = false
            result.onFailure { error = authErrorMessage(it) }
            result.onSuccess { toast.show("登录成功") }
        }
    }

    MochiLargeTitleScaffold(
        title = "ZakChat",
        subtitle = "使用邮箱或 ZakID 登录",
        actions = {
            MochiBarButton(text = "注册", onClick = onRegister)
        },
    ) {
        Column(
            modifier = Modifier.fillMaxWidth(),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            MochiListSection(
                header = "邮箱登录",
                footer = "仅支持主流邮箱：$SUPPORTED_EMAIL_HINT",
            ) {
                MochiListTextFieldRow(
                    value = email,
                    onValueChange = { email = it.take(254).filterNot(Char::isWhitespace); error = null },
                    label = "邮箱 / ZakID",
                    placeholder = "name@qq.com",
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
                )
                MochiListTextFieldRow(
                    value = password,
                    onValueChange = { password = it.take(72); error = null },
                    label = "密码",
                    placeholder = "输入密码",
                    secure = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                )
            }

            error?.let { message -> AuthErrorRow(title = "登录失败", message = message) }

            MochiLoadingButton(
                onClick = { submit() },
                text = "登录",
                loading = submitting,
                enabled = email.isNotBlank() && password.isNotBlank() && !submitting,
                modifier = Modifier.fillMaxWidth(),
            )
            MochiButton(
                onClick = onForgot,
                style = MochiButtonStyle.Text,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("忘记密码？找回密码")
            }
            MochiButton(
                onClick = onRegister,
                style = MochiButtonStyle.Text,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("还没有账号？注册新账号")
            }
            if (BuildConfig.DEBUG) MochiListSection {
                MochiListRow(title = "服务端地址", subtitle = settings.apiBaseUrl, chevron = true, onClick = { serverSheet.show() })
            }
            Spacer(Modifier.height(24.dp))
        }
    }

    if (BuildConfig.DEBUG) MochiSheet(state = serverSheet) {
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
            MochiListSection(footer = "请输入包含协议的服务端地址，不需要添加 /api/v1。") {
                MochiTextField(
                    value = url,
                    onValueChange = { url = it.trim() },
                    placeholder = BuildConfig.ZAKCHAT_DEFAULT_API_BASE_URL,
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
                    Text("保存")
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
}

// ------------------------------------------------------------------ 注册（单页常规表单，无分步向导）

@Composable
private fun RegisterScreen(onLogin: () -> Unit, onForgot: () -> Unit) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    var email by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    var confirm by rememberSaveable { mutableStateOf("") }
    var nickname by rememberSaveable { mutableStateOf("") }
    var bio by rememberSaveable { mutableStateOf("") }
    var avatarPath by rememberSaveable { mutableStateOf<String?>(null) }
    var submitting by remember { mutableStateOf(false) }
    var sendingCode by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var codeInfo by remember { mutableStateOf<EmailCodeResult?>(null) }
    var cooldown by rememberSaveable { mutableIntStateOf(0) }
    // 旧服务端 / MAIL_ENABLED=false 时兼容无码注册；服务端启用邮件后强制校验验证码
    var verificationUnavailable by rememberSaveable { mutableStateOf(false) }

    rememberCooldownTicker(cooldown) { cooldown = it }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val imported = graph.media.importImage(uri, 512)
                if (imported != null) {
                    avatarPath = imported.path
                    error = null
                    toast.show("头像已选择")
                } else {
                    toast.show("头像读取失败")
                }
            }
        }
    }

    fun sendCode(resend: Boolean) {
        if (sendingCode) return
        val clean = normalizeEmailInput(email)
        val invalid = graph.auth.validateEmail(clean)
        if (invalid != null) {
            error = invalid
            return
        }
        email = clean
        error = null
        sendingCode = true
        scope.launch {
            val result = graph.auth.sendEmailCode(clean, "register")
            sendingCode = false
            result.onSuccess { info ->
                codeInfo = info
                cooldown = info.resendAfter.coerceAtLeast(0)
                verificationUnavailable = false
                if (resend) toast.show("验证码已重新发送") else toast.show("验证码已发送，请查收邮箱")
            }.onFailure { err ->
                if (isCodeEndpointMissing(err)) {
                    verificationUnavailable = true
                    codeInfo = null
                    toast.show("当前服务端无需邮箱验证码，可直接注册")
                } else {
                    error = authErrorMessage(err)
                }
            }
        }
    }

    fun submit() {
        if (submitting) return
        val cleanEmail = normalizeEmailInput(email)
        val emailError = graph.auth.validateEmail(cleanEmail)
        if (emailError != null) {
            error = emailError
            return
        }
        if (!verificationUnavailable) {
            if (code.length != 6) {
                error = "请输入 6 位邮箱验证码"
                return
            }
        }
        if (password.length !in 8..72) {
            error = "密码长度需为 8–72 位"
            return
        }
        if (password != confirm) {
            error = "两次输入的密码不一致"
            return
        }
        if (nickname.trim().isEmpty()) {
            error = "请设置昵称"
            return
        }
        error = null
        submitting = true
        email = cleanEmail
        scope.launch {
            val result = graph.auth.registerAccount(
                email = cleanEmail,
                password = password,
                code = if (verificationUnavailable) "" else code,
                nickname = nickname.trim(),
                avatarPath = avatarPath,
                bio = bio.trim(),
            )
            submitting = false
            result.onFailure { err -> error = authErrorMessage(err) }
            result.onSuccess {
                toast.show(if (avatarPath.isNullOrBlank()) "注册成功，请设置头像" else "注册成功，欢迎使用 ZakChat")
            }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "注册账号",
        subtitle = "填写邮箱与资料完成注册",
        navigationIcon = {
            MochiBackButton(onClick = {
                error = null
                onLogin()
            })
        },
    ) {
        item(key = "register-email") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                MochiListSection(
                    header = "邮箱与验证码",
                    footer = if (verificationUnavailable) "当前服务端无需验证码" else "仅支持主流邮箱：$SUPPORTED_EMAIL_HINT",
                ) {
                    MochiListTextFieldRow(
                        value = email,
                        onValueChange = { email = it.take(254).filterNot(Char::isWhitespace); error = null },
                        label = "邮箱",
                        placeholder = "name@qq.com",
                        enabled = !sendingCode && !submitting,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
                    )
                    if (!verificationUnavailable) {
                        MochiListTextFieldRow(
                            value = code,
                            onValueChange = { input ->
                                code = input.filter(Char::isDigit).take(6)
                                error = null
                            },
                            label = "邮箱验证码",
                            placeholder = "6 位数字",
                            enabled = !submitting,
                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Next),
                        )
                    }
                }
                if (!verificationUnavailable) {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                        horizontalArrangement = Arrangement.End,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        MochiButton(
                            onClick = {
                                if (cooldown > 0 || sendingCode) {
                                    if (cooldown > 0) toast.show("请在 $cooldown 秒后重新发送")
                                } else {
                                    sendCode(resend = codeInfo != null)
                                }
                            },
                            style = MochiButtonStyle.Tonal,
                            enabled = !sendingCode && email.isNotBlank(),
                        ) {
                            Text(
                                when {
                                    sendingCode -> "正在发送…"
                                    cooldown > 0 -> "重新发送（${cooldown}s）"
                                    codeInfo != null -> "重新发送验证码"
                                    else -> "发送验证码"
                                },
                            )
                        }
                    }
                }
            }
        }
        item(key = "register-password") {
            MochiListSection(header = "设置密码", footer = "密码长度 8–72 位。") {
                MochiListTextFieldRow(
                    value = password,
                    onValueChange = { password = it.take(72); error = null },
                    label = "密码",
                    placeholder = "8–72 位",
                    secure = true,
                    enabled = !submitting,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Next),
                )
                MochiListTextFieldRow(
                    value = confirm,
                    onValueChange = { confirm = it.take(72); error = null },
                    label = "确认密码",
                    placeholder = "再次输入密码",
                    secure = true,
                    enabled = !submitting,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Next),
                )
            }
        }
        item(key = "register-profile") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                MochiListSection(
                    header = "个人资料",
                    footer = "昵称与头像必填",
                ) {
                    MochiListTextFieldRow(
                        value = nickname,
                        onValueChange = { nickname = it.take(32); error = null },
                        label = "昵称",
                        placeholder = "1–32 个字符",
                        enabled = !submitting,
                        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                    )
                    MochiListRow(
                        title = if (avatarPath == null) "选择头像" else "更换头像",
                        subtitle = if (avatarPath == null) "必填 · 从系统相册选择" else "头像已设置",
                        leading = { MochiAvatarFor(nickname.ifBlank { "我" }, avatarPath, 40.dp) },
                        value = if (avatarPath == null) "未设置" else "已设置",
                        chevron = true,
                        onClick = {
                            avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                        },
                    )
                    MochiListTextFieldRow(
                        value = bio,
                        onValueChange = { bio = it.take(120); error = null },
                        label = "个性签名（可选）",
                        placeholder = "一句话介绍自己",
                        enabled = !submitting,
                        singleLine = false,
                        maxLines = 2,
                    )
                }
            }
        }
        error?.let { message ->
            item(key = "register-error") {
                AuthErrorRow(title = "无法注册", message = message)
            }
        }
        item(key = "register-actions") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                val primaryEnabled = email.isNotBlank() && nickname.isNotBlank() && password.isNotBlank() &&
                    confirm.isNotBlank() && (verificationUnavailable || code.length == 6) &&
                    !sendingCode && !submitting
                MochiLoadingButton(
                    onClick = { submit() },
                    text = "注册并进入 ZakChat",
                    loading = submitting,
                    enabled = primaryEnabled,
                    modifier = Modifier.fillMaxWidth(),
                )
                MochiButton(
                    onClick = onForgot,
                    style = MochiButtonStyle.Text,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text("忘记密码？找回密码")
                }
                MochiButton(
                    onClick = onLogin,
                    style = MochiButtonStyle.Text,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text("已有账号？去登录")
                }
            }
        }
    }
}

// ------------------------------------------------------------------ 忘记密码 / 找回密码（单页表单）

@Composable
private fun ForgotPasswordScreen(onBack: () -> Unit, onDone: (String) -> Unit) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    var email by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    var confirm by rememberSaveable { mutableStateOf("") }
    var sendingCode by remember { mutableStateOf(false) }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var codeInfo by remember { mutableStateOf<EmailCodeResult?>(null) }
    var cooldown by rememberSaveable { mutableIntStateOf(0) }

    rememberCooldownTicker(cooldown) { cooldown = it }

    fun sendCode(resend: Boolean) {
        if (sendingCode) return
        val clean = normalizeEmailInput(email)
        val invalid = graph.auth.validateEmail(clean)
        if (invalid != null) {
            error = invalid
            return
        }
        email = clean
        error = null
        sendingCode = true
        scope.launch {
            val result = graph.auth.requestPasswordResetCode(clean)
            sendingCode = false
            result.onSuccess { info ->
                codeInfo = info
                cooldown = info.resendAfter.coerceAtLeast(0)
                if (resend) toast.show("验证码已重新发送") else toast.show("验证码已发送，请查收邮箱")
            }.onFailure { err ->
                error = if (isCodeEndpointMissing(err)) {
                    "找回密码服务暂不可用：服务端未启用邮件（MAIL_ENABLED=false）或尚未上线 /auth/email-code"
                } else {
                    authErrorMessage(err)
                }
            }
        }
    }

    fun submit() {
        if (submitting) return
        val clean = normalizeEmailInput(email)
        val invalid = graph.auth.validateEmail(clean)
        if (invalid != null) {
            error = invalid
            return
        }
        if (code.length != 6) {
            error = "请输入 6 位邮箱验证码"
            return
        }
        if (password.length !in 8..72) {
            error = "新密码长度需为 8–72 位"
            return
        }
        if (password != confirm) {
            error = "两次输入的密码不一致"
            return
        }
        error = null
        submitting = true
        scope.launch {
            val result = graph.auth.resetPassword(clean, code, password)
            submitting = false
            result.onSuccess {
                toast.show("密码已重置，请使用新密码登录")
                onDone(clean)
            }.onFailure { err -> error = authErrorMessage(err) }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "找回密码",
        subtitle = "通过邮箱验证码重置密码",
        navigationIcon = {
            MochiBackButton(onClick = {
                error = null
                onBack()
            })
        },
    ) {
        item(key = "reset-email") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                MochiListSection(
                    header = "注册邮箱",
                    footer = "仅支持主流邮箱",
                ) {
                    MochiListTextFieldRow(
                        value = email,
                        onValueChange = { email = it.take(254).filterNot(Char::isWhitespace); error = null },
                        label = "邮箱",
                        placeholder = "name@qq.com",
                        enabled = !sendingCode && !submitting,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
                    )
                    MochiListTextFieldRow(
                        value = code,
                        onValueChange = { input ->
                            code = input.filter(Char::isDigit).take(6)
                            error = null
                        },
                        label = "验证码",
                        placeholder = "6 位数字",
                        enabled = !submitting,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Next),
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp),
                    horizontalArrangement = Arrangement.End,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    MochiButton(
                        onClick = {
                            if (cooldown > 0 || sendingCode) {
                                if (cooldown > 0) toast.show("请在 $cooldown 秒后重新发送")
                            } else {
                                sendCode(resend = codeInfo != null)
                            }
                        },
                        style = MochiButtonStyle.Tonal,
                        enabled = !sendingCode && email.isNotBlank(),
                    ) {
                        Text(
                            when {
                                sendingCode -> "正在发送…"
                                cooldown > 0 -> "重新发送（${cooldown}s）"
                                codeInfo != null -> "重新发送验证码"
                                else -> "发送验证码"
                            },
                        )
                    }
                }
            }
        }
        item(key = "reset-password") {
            MochiListSection(
                header = "设置新密码",
                footer = "8–72 位",
            ) {
                MochiListTextFieldRow(
                    value = password,
                    onValueChange = { password = it.take(72); error = null },
                    label = "新密码",
                    placeholder = "8–72 位",
                    secure = true,
                    enabled = !submitting,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Next),
                )
                MochiListTextFieldRow(
                    value = confirm,
                    onValueChange = { confirm = it.take(72); error = null },
                    label = "确认新密码",
                    placeholder = "再次输入新密码",
                    secure = true,
                    enabled = !submitting,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                )
            }
        }
        error?.let { message ->
            item(key = "reset-error") {
                AuthErrorRow(title = "无法重置", message = message)
            }
        }
        item(key = "reset-actions") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                MochiLoadingButton(
                    onClick = { submit() },
                    text = "重置密码",
                    loading = submitting,
                    enabled = email.isNotBlank() && code.length == 6 && password.isNotBlank() &&
                        confirm.isNotBlank() && !sendingCode && !submitting,
                    modifier = Modifier.fillMaxWidth(),
                )
                MochiButton(
                    onClick = onBack,
                    style = MochiButtonStyle.Text,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text("返回登录")
                }
            }
        }
    }
}

// ------------------------------------------------------------------ 强制资料补全（单页：昵称 + 头像 + 可选签名）

@Composable
fun OnboardingScreen() {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val profile by graph.auth.profile.collectAsState()
    var nickname by rememberSaveable(profile.id) { mutableStateOf(profile.nickname) }
    var bio by rememberSaveable(profile.id) { mutableStateOf(profile.bio) }
    var avatarPath by rememberSaveable(profile.id) { mutableStateOf(profile.avatarPath) }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val imported = graph.media.importImage(uri, 512)
                if (imported != null) {
                    avatarPath = imported.path
                    error = null
                    toast.show("头像已选择")
                } else {
                    toast.show("头像读取失败")
                }
            }
        }
    }

    fun finish() {
        val path = avatarPath
        if (submitting) return
        if (nickname.trim().isEmpty()) {
            error = "昵称不能为空"
            return
        }
        if (path.isNullOrBlank()) {
            error = "请设置头像"
            return
        }
        submitting = true
        error = null
        scope.launch {
            val result = graph.auth.completeProfile(nickname, path, bio)
            submitting = false
            result.onFailure { error = authErrorMessage(it) }
            result.onSuccess { toast.show("资料已保存，欢迎使用 ZakChat") }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "完善资料",
        subtitle = profile.email.ifBlank { "首次登录需设置昵称与头像" },
        actions = {
            MochiBarButton(
                text = "退出",
                onClick = { scope.launch { graph.auth.logout() } },
            )
        },
    ) {
        item(key = "onboarding-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatarFor(nickname.ifBlank { "我" }, avatarPath, 96.dp)
                Text(
                    text = if (avatarPath == null) "头像为必填项" else "头像已设置",
                    style = MochiTheme.textStyles.footnote.emphasized(),
                    color = if (avatarPath == null) MochiTheme.colorScheme.error else MochiTheme.colorScheme.primary,
                )
            }
        }
        item(key = "onboarding-nickname") {
            MochiListSection(
                header = "设置昵称（必填）",
                footer = "1–32 个字符",
            ) {
                MochiListTextFieldRow(
                    value = nickname,
                    onValueChange = { nickname = it.take(32); error = null },
                    label = "昵称",
                    placeholder = "输入昵称",
                    enabled = !submitting,
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Next),
                )
            }
        }
        item(key = "onboarding-avatar") {
            MochiListSection(
                header = "设置头像（必填）",
            ) {
                MochiListRow(
                    title = if (avatarPath == null) "选择头像" else "更换头像",
                    subtitle = "从系统相册选择",
                    leading = {
                        MochiLucideIcon(
                            if (avatarPath == null) "image-plus" else "image",
                            tint = MochiTheme.colorScheme.primary,
                        )
                    },
                    value = if (avatarPath == null) "未设置" else "已设置",
                    chevron = true,
                    onClick = {
                        avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                    },
                )
            }
        }
        item(key = "onboarding-bio") {
            MochiListSection(header = "个性签名（可选）") {
                MochiListTextFieldRow(
                    value = bio,
                    onValueChange = { bio = it.take(120); error = null },
                    label = "签名",
                    placeholder = "一句话介绍自己",
                    enabled = !submitting,
                    singleLine = false,
                    maxLines = 3,
                )
            }
        }
        error?.let { message ->
            item(key = "onboarding-error") {
                AuthErrorRow(title = "请完善资料", message = message)
            }
        }
        item(key = "onboarding-actions") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                MochiLoadingButton(
                    onClick = { finish() },
                    text = "完成并进入主页",
                    loading = submitting,
                    enabled = nickname.trim().isNotEmpty() && !avatarPath.isNullOrBlank() && !submitting,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
        }
    }
}
