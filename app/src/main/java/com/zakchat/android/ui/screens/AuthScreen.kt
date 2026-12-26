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

    var mode by rememberSaveable { mutableIntStateOf(0) }
    var identifier by rememberSaveable { mutableStateOf("") }
    var username by rememberSaveable { mutableStateOf("") }
    var displayName by rememberSaveable { mutableStateOf("") }
    var password by rememberSaveable { mutableStateOf("") }
    var loading by remember { mutableStateOf(false) }
    var errorDialog by remember { mutableStateOf<String?>(null) }
    var errorTitle by remember { mutableStateOf("登录失败") }

    fun fail(title: String, message: String) {
        errorTitle = title
        errorDialog = message
    }

    fun submit() {
        if (loading) return
        if (mode == 0) {
            val id = identifier.trim()
            if (id.length < 3) {
                fail("登录失败", "请输入至少 3 位账号（用户名或 Rain ID）")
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
            val user = username.trim().lowercase()
            val name = displayName.trim()
            if (!Regex("^[a-z0-9_]{3,32}$").matches(user)) {
                fail("注册失败", "用户名需为 3–32 位小写字母、数字或下划线")
                return
            }
            if (name.isEmpty() || name.length > 32) {
                fail("注册失败", "昵称需为 1–32 字")
                return
            }
            if (password.length < 8) {
                fail("注册失败", "密码至少 8 位")
                return
            }
            loading = true
            scope.launch {
                val result = graph.auth.register(user, name, password)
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
                    text = "登录后与好友、群聊和 AI 联系人保持同步",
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
                header = if (mode == 0) "账号登录" else "注册新账号",
                footer = if (mode == 0) "输入用户名或 Rain ID 与密码登录。" else "用户名注册后同时作为你的 Rain ID；密码至少 8 位。",
            ) {
                if (mode == 0) {
                    MochiListTextFieldRow(
                        value = identifier,
                        onValueChange = { identifier = it.take(64) },
                        label = "账号",
                        placeholder = "用户名或 Rain ID",
                    )
                } else {
                    MochiListTextFieldRow(
                        value = username,
                        onValueChange = { username = it.take(32) },
                        label = "用户名",
                        placeholder = "3–32 位小写字母 / 数字 / 下划线",
                    )
                    MochiListTextFieldRow(
                        value = displayName,
                        onValueChange = { displayName = it.take(32) },
                        label = "昵称",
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
