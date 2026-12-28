package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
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
    val label: String,
    val defaultModel: String,
    val basePlaceholder: String,
)

private val AiProviders = listOf(
    AiProviderOption("openai", "OpenAI", "gpt-4o-mini", "https://api.openai.com/v1"),
    AiProviderOption("anthropic", "Anthropic", "claude-sonnet-4-5", "https://api.anthropic.com/v1"),
    AiProviderOption("deepseek", "DeepSeek", "deepseek-chat", "https://api.deepseek.com/v1"),
    AiProviderOption("openrouter", "OpenRouter", "openai/gpt-4o-mini", "https://openrouter.ai/api/v1"),
    AiProviderOption("custom", "自定义", "", "https://example.com/v1"),
)

@Composable
fun AiSettingsScreen() {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val config by graph.ai.config.collectAsState()
    var provider by rememberSaveable { mutableStateOf("openai") }
    var baseUrl by rememberSaveable { mutableStateOf("") }
    var model by rememberSaveable { mutableStateOf("") }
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
            provider = current.provider?.takeIf { p -> AiProviders.any { it.id == p } } ?: "openai"
            baseUrl = current.baseUrl.orEmpty()
            model = current.model.orEmpty()
            initialized = true
        }
    }

    val providerOption = AiProviders.firstOrNull { it.id == provider } ?: AiProviders.first()
    val hasSavedKey = config?.hasKey == true
    val canSave = model.isNotBlank() &&
        (provider != "custom" || baseUrl.isNotBlank()) &&
        (hasSavedKey || apiKey.isNotBlank()) &&
        !saving

    fun save() {
        if (!canSave) {
            if (model.isBlank()) toast.show("请填写模型名称")
            else if (provider == "custom" && baseUrl.isBlank()) toast.show("请填写 Base URL")
            else if (!hasSavedKey && apiKey.isBlank()) toast.show("请填写 API Key")
            return
        }
        saving = true
        scope.launch {
            graph.ai.saveConfig(
                provider = provider,
                baseUrl = baseUrl.trim().takeIf { it.isNotBlank() },
                model = model.trim(),
                apiKey = apiKey.trim().takeIf { it.isNotBlank() },
            ).onSuccess {
                saving = false
                apiKey = ""
                testResult = null
                initialized = true
                toast.show("AI 设置已保存")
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
                    subtitle = if (config?.configured == true) "${providerOptionLabel(config?.provider)} · ${config?.model.orEmpty()}" else "尚未配置",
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
                                        val oldDefault = providerOption.defaultModel
                                        provider = option.id
                                        if (model.isBlank() || model == oldDefault) model = option.defaultModel
                                    }
                                },
                            )
                        }
                    }
                }
            }
        }
        item(key = "ai-fields") {
            MochiListSection(header = "模型与密钥") {
                MochiListTextFieldRow(
                    value = baseUrl,
                    onValueChange = { baseUrl = it.take(512) },
                    label = "Base URL",
                    placeholder = if (provider == "custom") "${providerOption.basePlaceholder}（必填）" else "${providerOption.basePlaceholder}（可选）",
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                    enabled = !saving,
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
                        subtitle = result.message?.takeIf { it.isNotBlank() }
                            ?: if (result.ok) (result.provider ?: providerOption.label) + " · " + result.model.orEmpty() else "请检查配置后重试",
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
                            provider = "openai"
                            baseUrl = ""
                            model = ""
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

private fun providerOptionLabel(provider: String?): String =
    AiProviders.firstOrNull { it.id == provider }?.label ?: provider.orEmpty().ifBlank { "未配置" }
