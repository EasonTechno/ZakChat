package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.AiConfig
import com.zakchat.android.data.model.AiConfigTestResult
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalToast
import kotlinx.collections.immutable.persistentListOf
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiTheme

private data class AiProviderOption(
    val id: String,
    /** 发送给服务端的 provider 枚举值。OpenCode Go 走 custom + 固定 Base URL 以兼容现有契约。 */
    val serverProvider: String,
    val label: String,
    val defaultModel: String,
    val defaultBaseUrl: String,
    val requireBaseUrl: Boolean = false,
    val allowBaseUrlEdit: Boolean = true,
)

private val AiProviders = listOf(
    AiProviderOption("openai", "openai", "OpenAI", "gpt-4o-mini", "https://api.openai.com/v1"),
    AiProviderOption("anthropic", "anthropic", "Anthropic", "claude-sonnet-4-5", "https://api.anthropic.com/v1"),
    AiProviderOption("deepseek", "deepseek", "DeepSeek", "deepseek-chat", "https://api.deepseek.com/v1"),
    AiProviderOption("openrouter", "openrouter", "OpenRouter", "openai/gpt-4o-mini", "https://openrouter.ai/api/v1"),
    AiProviderOption(
        id = "opencode",
        serverProvider = "custom",
        label = "OpenCode Go",
        defaultModel = "deepseek-v4.1-flash-fast",
        defaultBaseUrl = "https://opencode.ai/inference/go/v1",
        requireBaseUrl = true,
        allowBaseUrlEdit = false,
    ),
    AiProviderOption("custom", "custom", "自定义", "", "https://example.com/v1", requireBaseUrl = true),
)

private fun optionForId(id: String?): AiProviderOption? = AiProviders.firstOrNull { it.id == id }

private fun optionForSaved(provider: String?, baseUrl: String?): AiProviderOption {
    val known = optionForId(provider)
    if (known != null && known.id != "custom") return known
    val url = baseUrl?.trim().orEmpty().trimEnd('/').lowercase()
    if (url.isNotEmpty()) {
        AiProviders.firstOrNull { it.id != "custom" && url == it.defaultBaseUrl.lowercase() }?.let { return it }
        if (url.startsWith("https://opencode.ai/inference/go") || url.startsWith("http://opencode.ai/inference/go")) {
            return optionForId("opencode") ?: AiProviders.last()
        }
    }
    return optionForId("custom") ?: AiProviders.last()
}

/** 归一化 Base URL：去尾斜杠、补常见预设的版本路径；服务端仍会再做一次规范化。 */
internal fun normalizeBaseUrl(providerId: String, raw: String): String {
    var url = raw.trim().trimEnd('/')
    if (url.isEmpty()) return ""
    val lower = url.lowercase()
    // 去掉误填的完整接口路径（/chat/completions、/messages）
    if (lower.endsWith("/chat/completions")) {
        url = url.substring(0, url.length - "/chat/completions".length).trimEnd('/')
    } else if (lower.endsWith("/messages") && providerId == "anthropic") {
        url = url.substring(0, url.length - "/messages".length).trimEnd('/')
    }
    val normalizedLower = url.lowercase()
    return when {
        normalizedLower == "https://api.openai.com" || normalizedLower == "http://api.openai.com" -> "$url/v1"
        normalizedLower == "https://api.deepseek.com" || normalizedLower == "http://api.deepseek.com" -> "$url/v1"
        normalizedLower == "https://api.anthropic.com" || normalizedLower == "http://api.anthropic.com" -> "$url/v1"
        normalizedLower == "https://openrouter.ai" || normalizedLower == "http://openrouter.ai" -> "$url/api/v1"
        normalizedLower == "https://openrouter.ai/api" || normalizedLower == "http://openrouter.ai/api" -> "$url/v1"
        normalizedLower == "https://opencode.ai/inference/go" || normalizedLower == "http://opencode.ai/inference/go" -> "$url/v1"
        else -> url
    }
}

private fun normalizeBaseUrl(option: AiProviderOption, raw: String): String =
    normalizeBaseUrl(option.id, raw)

private fun baseUrlHint(option: AiProviderOption, raw: String): String? {
    val trimmed = raw.trim()
    if (trimmed.isEmpty()) return null
    if (!trimmed.startsWith("http://") && !trimmed.startsWith("https://")) {
        return "Base URL 需以 http:// 或 https:// 开头"
    }
    val normalized = normalizeBaseUrl(option, trimmed)
    return if (normalized.isNotEmpty() && normalized != trimmed) "保存时将规范为 $normalized" else null
}

/** 测试结果文案：服务端只返回 HTTP 400 等概略信息时补全为清晰中文提示。 */
internal fun aiTestMessage(ok: Boolean, code: String?, message: String?): String {
    val raw = message?.trim().orEmpty()
    val mapped = when (code?.trim()?.lowercase()) {
        "invalid_api_key", "llm_auth_failed", "provider_http_401", "provider_http_403" -> "API Key 无效或无权限，请检查 Key 是否正确"
        "provider_http_400" -> "模型服务拒绝了请求（HTTP 400），请检查模型名称与 Base URL"
        "provider_http_404" -> "模型或接口不存在（HTTP 404），请检查模型名称与 Base URL"
        "provider_http_429", "llm_rate_limited" -> "模型请求过于频繁，请稍后重试"
        "provider_http_error" -> "模型服务返回错误，请检查 Base URL、模型名称与 API Key"
        "llm_timeout", "network_timeout" -> "模型响应超时，请稍后重试"
        "llm_network", "provider_unreachable" -> "无法连接到模型服务，请检查 Base URL 或网络"
        "ai_not_configured" -> "尚未保存 AI 配置，请先保存后再测试连接"
        "ai_config_secret_not_configured" -> "服务端未配置 AI 密钥存储，暂无法读取 API Key"
        "ai_config_unreadable", "ai_config_invalid" -> "AI 配置不可用，请重新填写并保存"
        "llm_error" -> "模型调用失败，请检查模型名称、Base URL 与 API Key"
        "invalid_output" -> "模型输出无法解析，请重试"
        else -> null
    }
    val bareHttp = Regex("^(?i)HTTP\\s*\\d{3}$").matches(raw)
    return when {
        ok -> raw.ifBlank { "连接成功" }
        raw.isNotEmpty() && !bareHttp -> raw
        mapped != null -> mapped
        raw.isNotEmpty() -> "模型服务请求失败（$raw），请检查模型名称与 Base URL"
        else -> "连接失败，请检查配置后重试"
    }
}

@Composable
fun AiSettingsScreen() {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val config by graph.ai.config.collectAsState()
    val defaultOption = AiProviders.first()
    var provider by rememberSaveable { mutableStateOf(defaultOption.id) }
    var baseUrl by rememberSaveable { mutableStateOf(defaultOption.defaultBaseUrl) }
    var model by rememberSaveable { mutableStateOf(defaultOption.defaultModel) }
    var apiKey by rememberSaveable { mutableStateOf("") }
    var initialized by rememberSaveable { mutableStateOf(false) }
    var saving by remember { mutableStateOf(false) }
    var testing by remember { mutableStateOf(false) }
    var testResult by remember { mutableStateOf<AiConfigTestResult?>(null) }
    var confirmDelete by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) { graph.ai.refreshConfig() }
    LaunchedEffect(config) {
        val current = config ?: return@LaunchedEffect
        if (!initialized && current.configured) {
            val option = optionForSaved(current.provider, current.baseUrl)
            provider = option.id
            baseUrl = current.baseUrl.orEmpty().ifBlank { option.defaultBaseUrl }
            model = current.model.orEmpty().ifBlank { option.defaultModel }
            initialized = true
        }
    }

    val providerOption = optionForId(provider) ?: defaultOption
    val hasSavedKey = config?.hasKey == true
    val normalizedBaseUrl = normalizeBaseUrl(providerOption, baseUrl)
    val baseUrlError = baseUrlHint(providerOption, baseUrl)?.takeIf { it.startsWith("Base URL 需") }
    val canSave = model.isNotBlank() &&
        (!providerOption.requireBaseUrl || normalizedBaseUrl.isNotBlank()) &&
        baseUrlError == null &&
        (hasSavedKey || apiKey.isNotBlank()) &&
        !saving

    fun save() {
        if (!canSave) {
            if (model.isBlank()) toast.show("请填写模型名称")
            else if (providerOption.requireBaseUrl && normalizedBaseUrl.isBlank()) toast.show("请填写 Base URL")
            else if (baseUrlError != null) toast.show(baseUrlError)
            else if (!hasSavedKey && apiKey.isBlank()) toast.show("请填写 API Key")
            return
        }
        val rawBase = baseUrl.trim()
        val finalBase = normalizedBaseUrl.takeIf { it.isNotBlank() } ?: baseUrl.trim().trimEnd('/')
        saving = true
        scope.launch {
            graph.ai.saveConfig(
                provider = providerOption.serverProvider,
                baseUrl = finalBase.trim().trimEnd('/').takeIf { it.isNotBlank() },
                model = model.trim(),
                apiKey = apiKey.trim().takeIf { it.isNotBlank() },
            ).onSuccess { saved: AiConfig ->
                saving = false
                apiKey = ""
                testResult = null
                initialized = true
                saved.baseUrl?.takeIf { it.isNotBlank() }?.let { baseUrl = it }
                saved.model?.takeIf { it.isNotBlank() }?.let { model = it }
                toast.show(if (rawBase.isNotEmpty() && normalizeBaseUrl(providerOption, rawBase) != rawBase) "已保存（Base URL 已规范化）" else "AI 设置已保存")
            }.onFailure { error ->
                saving = false
                toast.show("保存失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
            }
        }
    }

    fun test() {
        if (testing || config?.configured != true) return
        testing = true
        testResult = null
        scope.launch {
            graph.ai.testConnection()
                .onSuccess { result ->
                    testing = false
                    testResult = result
                }
                .onFailure { error ->
                    testing = false
                    testResult = AiConfigTestResult(
                        ok = false,
                        code = (error as? ApiException)?.code,
                        message = (error as? ApiException)?.userMessage() ?: error.message ?: "测试失败",
                    )
                }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "AI 设置",
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "ai-status") {
            MochiListSection(header = "当前配置") {
                MochiListRow(
                    title = "状态",
                    subtitle = if (config?.configured == true) "${providerOptionLabel(config?.provider, config?.baseUrl)} · ${config?.model.orEmpty()}" else "尚未配置",
                    leading = { MochiLucideIcon("sparkles") },
                    status = {
                        MochiListStatusChip(
                            text = if (config?.configured == true) "已配置" else "未配置",
                            containerColor = if (config?.configured == true) MochiTheme.colorScheme.primaryContainer else MochiTheme.colorScheme.secondaryContainer,
                            contentColor = if (config?.configured == true) MochiTheme.colorScheme.onPrimaryContainer else MochiTheme.colorScheme.onSecondaryContainer,
                        )
                    },
                )
                if (config?.configured == true) {
                    MochiListRow(
                        title = "API Key",
                        value = if (config?.hasKey == true) "•••• ${config?.apiKeyLast4.orEmpty()}" else "未保存",
                        leading = { MochiLucideIcon("key-round") },
                    )
                    config?.baseUrl?.takeIf { it.isNotBlank() }?.let { url ->
                        MochiListRow(
                            title = "Base URL",
                            value = url,
                            leading = { MochiLucideIcon("link") },
                        )
                    }
                }
            }
        }
        item(key = "ai-provider") {
            MochiListSection(
                header = "服务商",
                footer = "一个人一套 Key，主页智能建议与虚拟联系人共用。",
            ) {
                Box(Modifier.fillMaxWidth().padding(14.dp)) {
                    MochiChipGroup(wrap = true) {
                        AiProviders.forEach { option ->
                            MochiChip(
                                label = option.label,
                                selected = provider == option.id,
                                onClick = {
                                    if (provider != option.id) {
                                        val oldBase = providerOption.defaultBaseUrl
                                        val oldModel = providerOption.defaultModel
                                        provider = option.id
                                        if (baseUrl.isBlank() || baseUrl.trim() == oldBase) baseUrl = option.defaultBaseUrl
                                        if (model.isBlank() || model == oldModel) model = option.defaultModel
                                    }
                                },
                            )
                        }
                    }
                }
            }
        }
        item(key = "ai-fields") {
            MochiListSection(
                header = "模型与密钥",
                footer = baseUrlHint(providerOption, baseUrl),
            ) {
                MochiListTextFieldRow(
                    value = baseUrl,
                    onValueChange = { if (providerOption.allowBaseUrlEdit) baseUrl = it.take(512) },
                    label = "Base URL",
                    placeholder = if (providerOption.requireBaseUrl) providerOption.defaultBaseUrl else "${providerOption.defaultBaseUrl}（可选）",
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    enabled = !saving && providerOption.allowBaseUrlEdit,
                )
                MochiListTextFieldRow(
                    value = model,
                    onValueChange = { model = it.take(128) },
                    label = "模型",
                    placeholder = providerOption.defaultModel.ifBlank { "输入模型名称" },
                    enabled = !saving,
                )
                MochiListTextFieldRow(
                    value = apiKey,
                    onValueChange = { apiKey = it.take(512) },
                    label = "API Key",
                    placeholder = if (hasSavedKey) "已保存 ••••${config?.apiKeyLast4.orEmpty()}，留空保持不变" else "输入 API Key",
                    secure = true,
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    enabled = !saving,
                )
            }
        }
        item(key = "ai-actions") {
            Row(
                modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                MochiLoadingButton(
                    onClick = { save() },
                    text = if (config?.configured == true) "更新配置" else "保存",
                    loading = saving,
                    enabled = canSave,
                )
                MochiLoadingButton(
                    onClick = { test() },
                    text = "测试连接",
                    loading = testing,
                    enabled = config?.configured == true && !testing && !saving,
                )
            }
        }
        testResult?.let { result ->
            item(key = "ai-test-result") {
                MochiListSection(header = "连接测试") {
                    MochiListRow(
                        title = if (result.ok) "连接成功" else "连接失败",
                        subtitle = aiTestMessage(
                            ok = result.ok,
                            code = result.code,
                            message = result.message?.takeIf { it.isNotBlank() }
                                ?: if (result.ok) (result.provider ?: providerOption.label) + " · " + result.model.orEmpty() else null,
                        ),
                        value = if (result.ok && result.latencyMs != null) "${result.latencyMs} ms" else null,
                        leading = { MochiLucideIcon(if (result.ok) "circle-check" else "circle-alert") },
                    )
                }
            }
        }
        if (config?.configured == true) {
            item(key = "ai-delete") {
                MochiListSection {
                    MochiButton(
                        onClick = { confirmDelete = true },
                        style = MochiButtonStyle.Tonal,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text("删除 AI 配置")
                    }
                }
            }
        }
    }

    MochiDialog(
        visible = confirmDelete,
        onDismissRequest = { confirmDelete = false },
        title = "删除 AI 配置？",
        message = "将清除已保存的 Provider、模型与 API Key。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("删除", MochiDialogActionRole.Destructive) {
                confirmDelete = false
                scope.launch {
                    graph.ai.removeConfig()
                        .onSuccess {
                            apiKey = ""
                            provider = defaultOption.id
                            baseUrl = defaultOption.defaultBaseUrl
                            model = defaultOption.defaultModel
                            testResult = null
                            initialized = false
                            toast.show("已删除 AI 配置")
                        }
                        .onFailure { error ->
                            toast.show("删除失败：${(error as? ApiException)?.userMessage() ?: error.message ?: "未知错误"}")
                        }
                }
            },
        ),
    )
}

private fun providerOptionLabel(provider: String?, baseUrl: String? = null): String {
    if (provider != "custom") {
        optionForId(provider)?.let { return it.label }
    }
    val saved = optionForSaved(provider, baseUrl)
    return if (saved.id == "custom" && provider.isNullOrBlank()) "未配置" else saved.label
}
