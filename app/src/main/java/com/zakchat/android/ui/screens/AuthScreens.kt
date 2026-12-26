package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.compose.foundation.layout.Row
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.rememberMochiSheetState
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.EmailCodeResult
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiPageControl
import ui.feice.mochi.basic.Text
import ui.feice.mochi.effect.content.MochiBlurCrossfade
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiGuideHost
import ui.feice.mochi.navigation.MochiGuideStep
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.navigation.MochiLargeTitleScaffold
import ui.feice.mochi.navigation.mochiGuideAnchor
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
            "virtual_login_forbidden" -> "虚拟联系人账号不能登录"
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
        is IOException -> "无法连接服务端，请检查网络或服务端地址（设置 → 服务端）"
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
    // 0 登录，1 注册分步引导，2 忘记密码 / 找回密码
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
        1 -> RegisterWizard(onLogin = { mode = 0 })
        else -> ForgotPasswordWizard(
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
        subtitle = "使用邮箱或 Rain ID 登录",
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
                    label = "邮箱或 Rain ID",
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
            MochiListSection {
                MochiListRow(title = "服务端地址", subtitle = settings.apiBaseUrl, chevron = true, onClick = { serverSheet.show() })
            }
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
}

// ------------------------------------------------------------------ 注册分步引导（邮箱 → 验证码 → 密码 → 昵称 → 头像）

@Composable
private fun RegisterWizard(onLogin: () -> Unit) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    // 0 邮箱，1 验证码，2 密码；昵称/头像在强制资料页继续（第 4、5 步）
    var step by rememberSaveable { mutableIntStateOf(0) }
    var email by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    var confirm by rememberSaveable { mutableStateOf("") }
    var submitting by remember { mutableStateOf(false) }
    var sendingCode by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var guideDismissedStep by rememberSaveable { mutableIntStateOf(-1) }
    var codeInfo by remember { mutableStateOf<EmailCodeResult?>(null) }
    var cooldown by rememberSaveable { mutableIntStateOf(0) }
    // 旧服务端尚未上线 /auth/email-code 时兼容直接继续；服务端同步后将强制校验 6 位验证码
    var verificationUnavailable by rememberSaveable { mutableStateOf(false) }

    rememberCooldownTicker(cooldown) { cooldown = it }

    val guideStep: MochiGuideStep? = when (step) {
        0 -> if (guideDismissedStep == 0) null else MochiGuideStep(
            anchorKey = "auth-step-card",
            title = "第 1 步 · 填写邮箱",
            message = "使用主流邮箱注册，例如 name@qq.com。",
        )
        1 -> if (guideDismissedStep == 1) null else MochiGuideStep(
            anchorKey = "auth-step-card",
            title = "第 2 步 · 邮箱验证码",
            message = "输入发到邮箱的 6 位验证码；没收到可等倒计时结束后重发。",
        )
        else -> if (guideDismissedStep == 2) null else MochiGuideStep(
            anchorKey = "auth-step-card",
            title = "第 3 步 · 设置密码",
            message = "密码 8–72 位；注册成功后继续设置昵称和头像。",
        )
    }

    fun requestRegisterCode(resend: Boolean) {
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
                guideDismissedStep = 0
                step = 1
                if (resend) toast.show("验证码已重新发送")
            }.onFailure { err ->
                if (!resend && isCodeEndpointMissing(err)) {
                    verificationUnavailable = true
                    codeInfo = null
                    guideDismissedStep = 0
                    step = 1
                } else if (isCodeEndpointMissing(err)) {
                    verificationUnavailable = true
                    error = "服务端暂未启用邮箱验证码，可直接下一步"
                } else {
                    error = authErrorMessage(err)
                }
            }
        }
    }

    fun goNext() {
        error = null
        when (step) {
            0 -> requestRegisterCode(resend = false)
            1 -> {
                if (verificationUnavailable) {
                    step = 2
                } else if (code.length != 6) {
                    error = "请输入 6 位邮箱验证码"
                } else {
                    step = 2
                }
            }
            else -> {
                if (password.length !in 8..72) {
                    error = "密码长度需为 8–72 位"
                    return
                }
                if (password != confirm) {
                    error = "两次输入的密码不一致"
                    return
                }
                if (submitting) return
                submitting = true
                scope.launch {
                    val result = graph.auth.register(
                        email = email,
                        password = password,
                        code = if (verificationUnavailable) "" else code,
                    )
                    submitting = false
                    result.onFailure { err ->
                        error = authErrorMessage(err)
                        // 验证码相关错误回到验证码步骤，方便重新输入 / 重发
                        if (err is ApiException && err.code in setOf("code_invalid", "code_expired", "code_too_many_attempts")) {
                            step = 1
                        }
                    }
                    // 成功后根状态变为 NeedsProfile，自动进入必填资料页继续第 4、5 步
                }
            }
        }
    }

    val title = when (step) {
        0 -> "注册账号"
        1 -> "邮箱验证码"
        else -> "设置密码"
    }
    val subtitle = when (step) {
        0 -> "第 1 / 5 步 · 填写邮箱"
        1 -> "第 2 / 5 步 · 邮箱验证码"
        else -> "第 3 / 5 步 · 设置密码"
    }

    MochiGuideHost(
        step = guideStep,
        onDismiss = { guideDismissedStep = step },
        modifier = Modifier.fillMaxSize(),
    ) {
        MochiLazyCompactTitleScaffold(
            title = title,
            subtitle = subtitle,
            navigationIcon = {
                MochiBackButton(onClick = {
                    error = null
                    when {
                        step > 0 -> step -= 1
                        else -> onLogin()
                    }
                })
            },
        ) {
            item(key = "auth-progress") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    MochiPageControl(
                        pageCount = 5,
                        position = { step.toFloat() },
                        onPageSelect = {},
                    )
                    Text(
                        text = "邮箱 → 验证码 → 密码 → 昵称 → 头像",
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
            }
            item(key = "auth-step") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .mochiGuideAnchor("auth-step-card"),
                ) {
                    MochiBlurCrossfade(step, modifier = Modifier.fillMaxWidth()) { shownStep ->
                        when (shownStep) {
                            0 -> MochiListSection(
                                header = "填写邮箱",
                                footer = "仅支持主流邮箱：$SUPPORTED_EMAIL_HINT",
                            ) {
                                MochiListTextFieldRow(
                                    value = email,
                                    onValueChange = { email = it.take(254).filterNot(Char::isWhitespace); error = null },
                                    label = "邮箱",
                                    placeholder = "name@qq.com",
                                    enabled = !sendingCode && !submitting,
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
                                )
                            }
                            1 -> Column(
                                modifier = Modifier.fillMaxWidth(),
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                if (verificationUnavailable) {
                                    MochiListSection(
                                        header = "邮箱验证码",
                                        footer = "当前服务端暂未启用邮箱验证码（/auth/email-code 不可用或 MAIL_ENABLED=false）；可直接下一步。服务端启用邮件后将强制校验 6 位验证码（10 分钟有效，60 秒重发冷却）。",
                                    ) {
                                        MochiListRow(
                                            title = "无需验证码",
                                            subtitle = "可直接进入设置密码",
                                            leading = { MochiLucideIcon("mail-check", tint = MochiTheme.colorScheme.primary) },
                                        )
                                    }
                                } else {
                                    MochiListSection(
                                        header = "输入验证码",
                                        footer = "验证码已发送至 $email，${((codeInfo?.expiresIn ?: 600) / 60).coerceAtLeast(1)} 分钟内有效；没收到可等待倒计时结束后重发。",
                                    ) {
                                        MochiListTextFieldRow(
                                            value = code,
                                            onValueChange = { input ->
                                                code = input.filter(Char::isDigit).take(6)
                                                error = null
                                            },
                                            label = "验证码",
                                            placeholder = "6 位数字",
                                            enabled = !submitting,
                                            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
                                        )
                                    }
                                    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                                        MochiButton(
                                            onClick = {
                                                if (cooldown > 0 || sendingCode) {
                                                    if (cooldown > 0) toast.show("请在 ${cooldown} 秒后重新发送")
                                                } else {
                                                    requestRegisterCode(resend = true)
                                                }
                                            },
                                            style = MochiButtonStyle.Tonal,
                                            enabled = !sendingCode,
                                        ) {
                                            Text(
                                                when {
                                                    sendingCode -> "正在发送…"
                                                    cooldown > 0 -> "重新发送（${cooldown}s）"
                                                    else -> "重新发送验证码"
                                                },
                                            )
                                        }
                                    }
                                }
                            }
                            else -> MochiListSection(
                                header = "设置密码",
                                footer = "密码长度 8–72 位；注册完成后还需设置昵称与头像。",
                            ) {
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
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Done),
                                )
                            }
                        }
                    }
                }
            }
            error?.let { message ->
                item(key = "auth-error") {
                    AuthErrorRow(
                        title = when {
                            step == 1 -> "验证码不可用"
                            step == 2 && message.contains("邮箱") -> "邮箱不可用"
                            else -> "无法继续"
                        },
                        message = message,
                    )
                }
            }
            item(key = "auth-actions") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 24.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    val primaryEnabled = when (step) {
                        0 -> email.isNotBlank() && !sendingCode && !submitting
                        1 -> !sendingCode && !submitting && (verificationUnavailable || code.length == 6)
                        else -> password.isNotBlank() && confirm.isNotBlank() && !submitting
                    }
                    MochiLoadingButton(
                        onClick = { goNext() },
                        text = when (step) {
                            0 -> "发送验证码"
                            1 -> "下一步"
                            else -> "注册并继续"
                        },
                        loading = sendingCode || submitting,
                        enabled = primaryEnabled,
                        modifier = Modifier.fillMaxWidth(),
                    )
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
}

// ------------------------------------------------------------------ 忘记密码 / 找回密码（邮箱 → 验证码 → 新密码）

@Composable
private fun ForgotPasswordWizard(onBack: () -> Unit, onDone: (String) -> Unit) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    var step by rememberSaveable { mutableIntStateOf(0) } // 0 邮箱，1 验证码，2 新密码
    var email by rememberSaveable { mutableStateOf("") }
    var code by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    var confirm by rememberSaveable { mutableStateOf("") }
    var sendingCode by remember { mutableStateOf(false) }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var guideDismissedStep by rememberSaveable { mutableIntStateOf(-1) }
    var codeInfo by remember { mutableStateOf<EmailCodeResult?>(null) }
    var cooldown by rememberSaveable { mutableIntStateOf(0) }

    rememberCooldownTicker(cooldown) { cooldown = it }

    val guideStep: MochiGuideStep? = when (step) {
        0 -> if (guideDismissedStep == 0) null else MochiGuideStep(
            anchorKey = "reset-step-card",
            title = "找回密码 · 第 1 步",
            message = "输入注册邮箱，我们会发送 6 位验证码用于重置密码。",
        )
        1 -> if (guideDismissedStep == 1) null else MochiGuideStep(
            anchorKey = "reset-step-card",
            title = "找回密码 · 第 2 步",
            message = "输入邮箱收到的 6 位验证码；没收到可等倒计时结束后重发。",
        )
        else -> if (guideDismissedStep == 2) null else MochiGuideStep(
            anchorKey = "reset-step-card",
            title = "找回密码 · 第 3 步",
            message = "设置 8–72 位新密码，重置后使用新密码登录。",
        )
    }

    fun requestResetCode(resend: Boolean) {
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
                guideDismissedStep = 0
                step = 1
                if (resend) toast.show("验证码已重新发送")
            }.onFailure { err ->
                error = if (isCodeEndpointMissing(err)) {
                    "找回密码服务暂不可用：服务端未启用邮件（MAIL_ENABLED=false）或尚未上线 /auth/email-code"
                } else {
                    authErrorMessage(err)
                }
            }
        }
    }

    fun goNext() {
        error = null
        when (step) {
            0 -> requestResetCode(resend = false)
            1 -> {
                if (code.length != 6) {
                    error = "请输入 6 位邮箱验证码"
                } else {
                    step = 2
                }
            }
            else -> {
                if (password.length !in 8..72) {
                    error = "密码长度需为 8–72 位"
                    return
                }
                if (password != confirm) {
                    error = "两次输入的密码不一致"
                    return
                }
                if (submitting) return
                submitting = true
                scope.launch {
                    val result = graph.auth.resetPassword(email, code, password)
                    submitting = false
                    result.onSuccess {
                        toast.show("密码已重置，请使用新密码登录")
                        onDone(email)
                    }.onFailure { err ->
                        error = authErrorMessage(err)
                        if (err is ApiException && err.code in setOf("code_invalid", "code_expired", "code_too_many_attempts")) {
                            step = 1
                        }
                    }
                }
            }
        }
    }

    val title = when (step) {
        0 -> "找回密码"
        1 -> "输入验证码"
        else -> "设置新密码"
    }

    MochiGuideHost(
        step = guideStep,
        onDismiss = { guideDismissedStep = step },
        modifier = Modifier.fillMaxSize(),
    ) {
        MochiLazyCompactTitleScaffold(
            title = title,
            subtitle = "找回密码 · 第 ${step + 1} / 3 步",
            navigationIcon = {
                MochiBackButton(onClick = {
                    error = null
                    if (step > 0) step -= 1 else onBack()
                })
            },
        ) {
            item(key = "reset-progress") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    MochiPageControl(
                        pageCount = 3,
                        position = { step.toFloat() },
                        onPageSelect = {},
                    )
                    Text(
                        text = "邮箱 → 验证码 → 新密码",
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
            }
            item(key = "reset-step") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .mochiGuideAnchor("reset-step-card"),
                ) {
                    MochiBlurCrossfade(step, modifier = Modifier.fillMaxWidth()) { shownStep ->
                        when (shownStep) {
                            0 -> MochiListSection(
                                header = "注册邮箱",
                                footer = "仅支持主流邮箱；我们会向该邮箱发送 6 位验证码。",
                            ) {
                                MochiListTextFieldRow(
                                    value = email,
                                    onValueChange = { email = it.take(254).filterNot(Char::isWhitespace); error = null },
                                    label = "邮箱",
                                    placeholder = "name@qq.com",
                                    enabled = !sendingCode && !submitting,
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
                                )
                            }
                            1 -> Column(
                                modifier = Modifier.fillMaxWidth(),
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                MochiListSection(
                                    header = "输入验证码",
                                    footer = "验证码已发送至 $email，${((codeInfo?.expiresIn ?: 600) / 60).coerceAtLeast(1)} 分钟内有效；没收到可等待倒计时结束后重发。",
                                ) {
                                    MochiListTextFieldRow(
                                        value = code,
                                        onValueChange = { input ->
                                            code = input.filter(Char::isDigit).take(6)
                                            error = null
                                        },
                                        label = "验证码",
                                        placeholder = "6 位数字",
                                        enabled = !submitting,
                                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
                                    )
                                }
                                Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                                    MochiButton(
                                        onClick = {
                                            if (cooldown > 0 || sendingCode) {
                                                if (cooldown > 0) toast.show("请在 ${cooldown} 秒后重新发送")
                                            } else {
                                                requestResetCode(resend = true)
                                            }
                                        },
                                        style = MochiButtonStyle.Tonal,
                                        enabled = !sendingCode,
                                    ) {
                                        Text(
                                            when {
                                                sendingCode -> "正在发送…"
                                                cooldown > 0 -> "重新发送（${cooldown}s）"
                                                else -> "重新发送验证码"
                                            },
                                        )
                                    }
                                }
                            }
                            else -> MochiListSection(
                                header = "设置新密码",
                                footer = "新密码长度 8–72 位；重置成功后返回登录页，旧密码立即失效。",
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
                    }
                }
            }
            error?.let { message ->
                item(key = "reset-error") {
                    AuthErrorRow(title = "无法继续", message = message)
                }
            }
            item(key = "reset-actions") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 24.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    val primaryEnabled = when (step) {
                        0 -> email.isNotBlank() && !sendingCode && !submitting
                        1 -> !sendingCode && !submitting && code.length == 6
                        else -> password.isNotBlank() && confirm.isNotBlank() && !submitting
                    }
                    MochiLoadingButton(
                        onClick = { goNext() },
                        text = when (step) {
                            0 -> "发送验证码"
                            1 -> "下一步"
                            else -> "重置密码"
                        },
                        loading = sendingCode || submitting,
                        enabled = primaryEnabled,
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
}

// ------------------------------------------------------------------ 强制资料补全（昵称 → 头像）

@Composable
fun OnboardingScreen() {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val profile by graph.auth.profile.collectAsState()
    var step by rememberSaveable { mutableIntStateOf(0) } // 0 昵称，1 头像（+ 可选签名）
    var nickname by rememberSaveable(profile.id) { mutableStateOf(profile.nickname) }
    var bio by rememberSaveable(profile.id) { mutableStateOf(profile.bio) }
    var avatarPath by rememberSaveable(profile.id) { mutableStateOf(profile.avatarPath) }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var guideDismissedStep by rememberSaveable { mutableIntStateOf(-1) }

    val registeredAccount = profile.email.isNotBlank()
    val totalSteps = if (registeredAccount) 5 else 2
    val stepBase = if (registeredAccount) 3 else 0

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
            step = 0
            return
        }
        if (path.isNullOrBlank()) {
            error = "请设置头像"
            step = 1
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

    val guideStep: MochiGuideStep? = when (step) {
        0 -> if (guideDismissedStep == 0) null else MochiGuideStep(
            anchorKey = "onboarding-step",
            title = if (registeredAccount) "第 4 步 · 设置昵称" else "设置昵称",
            message = "昵称与头像为必填项，完成后才会进入主页。",
        )
        else -> if (guideDismissedStep == 1) null else MochiGuideStep(
            anchorKey = "onboarding-step",
            title = if (registeredAccount) "第 5 步 · 设置头像" else "设置头像",
            message = "从系统相册选择头像；完成保存后立即进入主页。",
        )
    }

    val stepSubtitle = buildString {
        append(if (registeredAccount) "第 ${stepBase + step + 1} / $totalSteps 步 · " else "")
        append(if (step == 0) "设置昵称" else "设置头像")
    }

    MochiGuideHost(
        step = guideStep,
        onDismiss = { guideDismissedStep = step },
        modifier = Modifier.fillMaxSize(),
    ) {
        MochiLazyCompactTitleScaffold(
            title = "完善资料",
            subtitle = profile.email.ifBlank { stepSubtitle },
            navigationIcon = if (step > 0) {
                {
                    MochiBackButton(onClick = {
                        error = null
                        step = 0
                    })
                }
            } else {
                null
            },
            actions = {
                MochiBarButton(
                    text = "退出",
                    onClick = { scope.launch { graph.auth.logout() } },
                )
            },
        ) {
            item(key = "onboarding-progress") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    MochiPageControl(
                        pageCount = totalSteps,
                        position = { (stepBase + step).toFloat() },
                        onPageSelect = {},
                    )
                    Text(
                        text = stepSubtitle,
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
            }
            item(key = "onboarding-step") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .mochiGuideAnchor("onboarding-step"),
                ) {
                    MochiBlurCrossfade(step, modifier = Modifier.fillMaxWidth()) { shownStep ->
                        if (shownStep == 0) {
                            MochiListSection(
                                header = "设置昵称（必填）",
                                footer = "昵称 1–32 个字符，将显示在聊天、群聊与朋友圈中。",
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
                        } else {
                            Column(
                                modifier = Modifier.fillMaxWidth(),
                                verticalArrangement = Arrangement.spacedBy(12.dp),
                            ) {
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
                                MochiListSection(
                                    header = "设置头像（必填）",
                                    footer = "从系统相册选择一张图片作为圆形头像；保存后 profile_completed=true 并进入主页。",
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
                                        chevron = true,
                                        onClick = {
                                            avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
                                        },
                                    )
                                }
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
                        }
                    }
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
                    if (step == 0) {
                        MochiLoadingButton(
                            onClick = {
                                error = null
                                if (nickname.trim().isEmpty()) {
                                    error = "昵称不能为空"
                                } else {
                                    guideDismissedStep = 0
                                    step = 1
                                }
                            },
                            text = "下一步",
                            loading = false,
                            enabled = nickname.trim().isNotEmpty() && !submitting,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    } else {
                        MochiLoadingButton(
                            onClick = { finish() },
                            text = "完成并进入主页",
                            loading = submitting,
                            enabled = nickname.trim().isNotEmpty() && !avatarPath.isNullOrBlank() && !submitting,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        if (!avatarPath.isNullOrBlank()) {
                            Text(
                                text = "昵称与头像已就绪，点击后保存并进入主页。",
                                style = MochiTheme.textStyles.footnote,
                                color = MochiTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
    }
}
