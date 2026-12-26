package com.zakchat.android.ui.screens

import android.net.Uri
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
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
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
            "validation_error" -> error.message.ifBlank { "输入内容不合法" }
            else -> error.message.ifBlank { "请求失败（HTTP ${error.status}）" }
        }
        is IOException -> "无法连接服务端，请检查网络或服务端地址（设置 → 服务端）"
        else -> error.message ?: fallback
    }
}

private fun normalizeEmailInput(raw: String): String = raw.trim().lowercase(Locale.ROOT)

// ------------------------------------------------------------------ 登录 / 注册入口

@Composable
fun AuthScreen() {
    var mode by rememberSaveable { mutableIntStateOf(0) } // 0 登录，1 注册分步引导
    if (mode == 0) {
        LoginView(onRegister = { mode = 1 })
    } else {
        RegisterWizard(onLogin = { mode = 0 })
    }
}

@Composable
private fun LoginView(onRegister: () -> Unit) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    var email by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }

    fun submit() {
        if (submitting) return
        val clean = normalizeEmailInput(email)
        graph.auth.validateEmail(clean)?.let {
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
        subtitle = "使用主流邮箱登录",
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
                    label = "邮箱",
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

            error?.let { message ->
                MochiListSection {
                    MochiListRow(
                        title = "登录失败",
                        subtitle = message,
                        leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
                    )
                }
            }

            MochiLoadingButton(
                onClick = { submit() },
                text = "登录",
                loading = submitting,
                enabled = email.isNotBlank() && password.isNotBlank() && !submitting,
                modifier = Modifier.fillMaxWidth(),
            )
            MochiButton(
                onClick = onRegister,
                style = MochiButtonStyle.Text,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("还没有账号？注册新账号")
            }
            Spacer(Modifier.height(24.dp))
        }
    }
}

// ------------------------------------------------------------------ 注册分步引导（邮箱 → 密码 → 昵称 → 头像）

@Composable
private fun RegisterWizard(onLogin: () -> Unit) {
    val graph = LocalGraph.current
    val scope = rememberCoroutineScope()
    var step by rememberSaveable { mutableIntStateOf(0) } // 0 邮箱，1 密码；昵称/头像在强制资料页继续（第 3、4 步）
    var email by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    var confirm by rememberSaveable { mutableStateOf("") }
    var submitting by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var guideDismissedStep by rememberSaveable { mutableIntStateOf(-1) }

    val guideStep: MochiGuideStep? = when (step) {
        0 -> if (guideDismissedStep == 0) null else MochiGuideStep(
            anchorKey = "auth-step-card",
            title = "第 1 步 · 填写邮箱",
            message = "使用主流邮箱注册，例如 name@qq.com。",
        )
        else -> if (guideDismissedStep == 1) null else MochiGuideStep(
            anchorKey = "auth-step-card",
            title = "第 2 步 · 设置密码",
            message = "密码 8–72 位；注册成功后继续设置昵称和头像。",
        )
    }

    fun goNext() {
        error = null
        if (step == 0) {
            val clean = normalizeEmailInput(email)
            val invalid = graph.auth.validateEmail(clean)
            if (invalid != null) {
                error = invalid
                return
            }
            email = clean
            guideDismissedStep = 0
            step = 1
        } else {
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
                val result = graph.auth.register(email, password)
                submitting = false
                result.onFailure { error = authErrorMessage(it) }
                // 成功后根状态变为 NeedsProfile，自动进入必填资料页继续第 3、4 步
            }
        }
    }

    val title = if (step == 0) "注册账号" else "设置密码"
    val subtitle = if (step == 0) "第 1 / 4 步 · 填写邮箱" else "第 2 / 4 步 · 设置密码"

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
                    if (step > 0) {
                        step -= 1
                    } else {
                        onLogin()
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
                        pageCount = 4,
                        position = { step.toFloat() },
                        onPageSelect = {},
                    )
                    Text(
                        text = "邮箱 → 密码 → 昵称 → 头像",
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
                        if (shownStep == 0) {
                            MochiListSection(
                                header = "填写邮箱",
                                footer = "仅支持主流邮箱：$SUPPORTED_EMAIL_HINT",
                            ) {
                                MochiListTextFieldRow(
                                    value = email,
                                    onValueChange = { email = it.take(254).filterNot(Char::isWhitespace); error = null },
                                    label = "邮箱",
                                    placeholder = "name@qq.com",
                                    enabled = !submitting,
                                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
                                )
                            }
                        } else {
                            MochiListSection(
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
                    MochiListSection {
                        MochiListRow(
                            title = if (step == 1 && message.contains("邮箱")) "邮箱不可用" else "无法继续",
                            subtitle = message,
                            leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
                        )
                    }
                }
            }
            item(key = "auth-actions") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(top = 4.dp, bottom = 24.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    MochiLoadingButton(
                        onClick = { goNext() },
                        text = if (step == 0) "下一步" else "注册并继续",
                        loading = submitting,
                        enabled = if (step == 0) email.isNotBlank() && !submitting else password.isNotBlank() && confirm.isNotBlank() && !submitting,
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
    val totalSteps = if (registeredAccount) 4 else 2
    val stepBase = if (registeredAccount) 2 else 0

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
            title = if (registeredAccount) "第 3 步 · 设置昵称" else "设置昵称",
            message = "昵称与头像为必填项，完成后才会进入主页。",
        )
        else -> if (guideDismissedStep == 1) null else MochiGuideStep(
            anchorKey = "onboarding-step",
            title = if (registeredAccount) "第 4 步 · 设置头像" else "设置头像",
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
                    MochiListSection {
                        MochiListRow(
                            title = "请完善资料",
                            subtitle = message,
                            leading = { MochiLucideIcon("circle-alert", tint = MochiTheme.colorScheme.error) },
                        )
                    }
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
