package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.domain.VirtualContactEngine
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatFullTime
import com.zakchat.android.ui.glue.formatLogTime
import com.zakchat.android.ui.glue.formatRelativeTime
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualLogKind
import kotlinx.collections.immutable.persistentListOf
import kotlinx.collections.immutable.toImmutableList
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiComposerBar
import ui.feice.mochi.basic.MochiDialog
import ui.feice.mochi.basic.MochiDialogAction
import ui.feice.mochi.basic.MochiDialogActionRole
import ui.feice.mochi.basic.MochiEditMenuItem
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiIconButton
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiLogView
import ui.feice.mochi.basic.MochiMessageBubble
import ui.feice.mochi.basic.MochiMessagePosition
import ui.feice.mochi.basic.MochiMessageRow
import ui.feice.mochi.basic.MochiSegmentedControl
import ui.feice.mochi.basic.MochiSwitch
import ui.feice.mochi.basic.MochiTabRow
import ui.feice.mochi.basic.MochiTextField
import ui.feice.mochi.basic.MochiToolbarScaffold
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.mochiEditMenu
import ui.feice.mochi.effect.content.MochiExpandableText
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListInputRow
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.navigation.MochiTitleBar
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

/** 创建 / 编辑虚拟联系人：头像（系统相册）、姓名、简介、人格、策略开关与回复风格。 */
@Composable
fun VirtualContactEditScreen(virtualId: String?) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val existing = if (virtualId != null) virtuals.firstOrNull { it.id == virtualId } else null

    if (virtualId != null && existing == null) {
        MochiLazyCompactTitleScaffold(title = "编辑虚拟联系人", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "虚拟联系人不存在",
                    message = "它可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    var name by rememberSaveable(virtualId) { mutableStateOf(existing?.name.orEmpty()) }
    var bio by rememberSaveable(virtualId) { mutableStateOf(existing?.bio.orEmpty()) }
    var persona by rememberSaveable(virtualId) { mutableStateOf(existing?.persona.orEmpty()) }
    var avatarPath by rememberSaveable(virtualId) { mutableStateOf(existing?.avatarPath) }
    var autoReply by rememberSaveable(virtualId) { mutableStateOf(existing?.autoReply ?: true) }
    var allowTools by rememberSaveable(virtualId) { mutableStateOf(existing?.allowTools ?: false) }
    var impersonation by rememberSaveable(virtualId) { mutableStateOf(existing?.impersonationEnabled ?: false) }
    var replyStyle by rememberSaveable(virtualId) { mutableStateOf(existing?.replyStyle ?: ReplyStyle.Balanced) }
    var saving by remember { mutableStateOf(false) }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val imported = graph.media.importImage(uri, 512)
                if (imported != null) {
                    avatarPath = imported.path
                    toast.show("头像已更新")
                } else {
                    toast.show("头像读取失败")
                }
            }
        }
    }

    val canSave = name.isNotBlank() && persona.isNotBlank() && !saving

    fun save() {
        if (!canSave) return
        saving = true
        scope.launch {
            if (existing == null) {
                val created = graph.virtualContacts.create(
                    name = name.trim(),
                    avatarPath = avatarPath,
                    bio = bio.trim(),
                    persona = persona.trim(),
                    autoReply = autoReply,
                    allowTools = allowTools,
                    replyStyle = replyStyle,
                    impersonationEnabled = impersonation,
                )
                saving = false
                nav.pop()
                nav.push(Routes.virtualProfile(created.id))
            } else {
                val updated = existing.copy(
                    name = name.trim(),
                    avatarPath = avatarPath,
                    bio = bio.trim(),
                    persona = persona.trim(),
                    autoReply = autoReply,
                    allowTools = allowTools,
                    replyStyle = replyStyle,
                    impersonationEnabled = impersonation,
                )
                graph.virtualContacts.update(updated)
                if (autoReply != existing.autoReply) {
                    graph.virtualContacts.appendLog(existing.id, VirtualLogKind.Policy, "自动回复 → ${if (autoReply) "开启" else "关闭"}")
                }
                if (allowTools != existing.allowTools) {
                    graph.virtualContacts.appendLog(existing.id, VirtualLogKind.Policy, "允许工具调用 → ${if (allowTools) "开启" else "关闭"}")
                }
                if (impersonation != existing.impersonationEnabled) {
                    graph.virtualContacts.appendLog(existing.id, VirtualLogKind.Policy, "代它说话 → ${if (impersonation) "开启" else "关闭"}")
                }
                if (replyStyle != existing.replyStyle) {
                    graph.virtualContacts.appendLog(existing.id, VirtualLogKind.Policy, "回复风格 → ${replyStyle.label}")
                }
                saving = false
                toast.show("已保存")
                nav.pop()
            }
        }
    }

    MochiLazyCompactTitleScaffold(
        title = if (existing == null) "新建虚拟联系人" else "编辑虚拟联系人",
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarButton(text = "保存", enabled = canSave, onClick = { save() })
        },
    ) {
        item(key = "edit-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatarFor(name.ifBlank { "?" }, avatarPath, 88.dp)
                Text(
                    text = if (avatarPath != null) "已设置头像" else "未设置头像",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        item(key = "edit-basic") {
            MochiListSection(header = "基本资料", footer = "姓名与人格为必填项；人格会作为本地自动回复的风格前缀。") {
                MochiListRow(
                    title = "头像",
                    subtitle = "从系统相册选择",
                    leading = { MochiAvatarFor(name.ifBlank { "?" }, avatarPath, 40.dp) },
                    value = if (avatarPath != null) "已设置" else "未设置",
                    chevron = true,
                    onClick = { avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                )
                MochiListTextFieldRow(
                    value = name,
                    onValueChange = { name = it.take(32) },
                    label = "姓名",
                    placeholder = "必填，1–32 字",
                )
                MochiListTextFieldRow(
                    value = bio,
                    onValueChange = { bio = it.take(120) },
                    label = "简介",
                    placeholder = "一句话介绍",
                )
                MochiListTextFieldRow(
                    value = persona,
                    onValueChange = { persona = it.take(8000) },
                    label = "人格",
                    placeholder = "描述说话风格、背景与边界（必填）",
                    singleLine = false,
                    maxLines = 6,
                )
            }
        }
        item(key = "edit-policy") {
            MochiListSection(header = "策略", footer = "策略开关在保存后立即生效并写入活动日志。") {
                MochiListRow(
                    title = "自动回复",
                    subtitle = "收到消息后按人格与风格自动回复",
                    trailing = { MochiSwitch(checked = autoReply, onCheckedChange = { autoReply = it }) },
                )
                MochiListRow(
                    title = "允许工具调用",
                    subtitle = "接入服务端后允许查询、搜索等工具",
                    trailing = { MochiSwitch(checked = allowTools, onCheckedChange = { allowTools = it }) },
                )
                MochiListRow(
                    title = "代它说话",
                    subtitle = "允许以该虚拟联系人身份发送消息",
                    trailing = { MochiSwitch(checked = impersonation, onCheckedChange = { impersonation = it }) },
                )
            }
        }
        item(key = "edit-style") {
            MochiListSection(header = "回复风格") {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    MochiSegmentedControl(
                        selectedIndex = replyStyle.ordinal,
                        onSelect = { replyStyle = ReplyStyle.entries[it] },
                        items = persistentListOf("简洁", "平衡", "详尽"),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Text(
                        text = replyStyle.hint,
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
        item(key = "edit-submit") {
            Box(Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 24.dp), contentAlignment = Alignment.Center) {
                MochiLoadingButton(
                    onClick = { save() },
                    text = if (existing == null) "创建虚拟联系人" else "保存修改",
                    loading = saving,
                    enabled = canSave,
                )
            }
        }
    }
}

/** 虚拟联系人资料页 + 创建者控制面板（资料 / 策略 / 记忆 / 日志 / 沙箱入口）。非创建者只看到普通资料与聊天入口。 */
@Composable
fun VirtualContactProfileScreen(virtualId: String) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val memoriesAll by graph.virtualContacts.memories.collectAsState()
    val logsAll by graph.virtualContacts.logs.collectAsState()
    val virtual = virtuals.firstOrNull { it.id == virtualId }

    if (virtual == null) {
        MochiLazyCompactTitleScaffold(title = "虚拟联系人", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "虚拟联系人不存在",
                    message = "它可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    var tab by rememberSaveable(virtual.id) { mutableIntStateOf(0) }
    var memoryFilter by rememberSaveable(virtual.id) { mutableIntStateOf(0) }
    var logFilterName by rememberSaveable(virtual.id) { mutableStateOf<String?>(null) }
    var impersonationText by rememberSaveable(virtual.id) { mutableStateOf("") }
    var confirmDelete by remember { mutableStateOf(false) }
    var confirmClearLogs by remember { mutableStateOf(false) }

    fun togglePolicy(updated: VirtualContact, description: String) {
        scope.launch {
            graph.virtualContacts.update(updated)
            graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.Policy, description)
            toast.show("策略已更新")
        }
    }

    fun sendAsVirtual() {
        val body = impersonationText.trim()
        if (body.isEmpty() || !virtual.impersonationEnabled) return
        scope.launch {
            val conversation = graph.chat.ensureConversation(
                kind = ConversationKind.Virtual,
                peerId = virtual.id,
                title = virtual.name,
                avatarPath = virtual.avatarPath,
            )
            val sent = graph.engine.sendAsVirtual(virtual.id, conversation.id, body)
            if (sent != null) {
                impersonationText = ""
                toast.show("已以 ${virtual.name} 身份发送")
            } else {
                toast.show("发送失败：请先开启代它说话")
            }
        }
    }

    if (!virtual.isCreator) {
        // 非创建者视角：只显示普通资料与聊天入口，不出现控制面板与 impersonation 标识
        NormalVirtualProfile(virtual = virtual, onMessage = {
            scope.launch {
                val conversation = graph.chat.ensureConversation(
                    kind = ConversationKind.Virtual,
                    peerId = virtual.id,
                    title = virtual.name,
                    avatarPath = virtual.avatarPath,
                )
                nav.push(Routes.chat(conversation.id))
            }
        })
        return
    }

    MochiLazyCompactTitleScaffold(
        title = virtual.name,
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarIconButton(onClick = { nav.push(Routes.virtualEdit(virtual.id)) }) {
                MochiLucideIcon("pencil", contentDescription = "编辑虚拟联系人")
            }
        },
    ) {
        item(key = "profile-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatarFor(virtual.name, virtual.avatarPath, 88.dp)
                Text(
                    text = virtual.name,
                    style = MochiTheme.textStyles.headlineSmall.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    MochiListStatusChip(
                        text = "虚拟联系人 / 由你创建",
                        containerColor = MochiTheme.colorScheme.primaryContainer,
                        contentColor = MochiTheme.colorScheme.onPrimaryContainer,
                    )
                    if (virtual.impersonationEnabled) {
                        MochiListStatusChip(
                            text = "代它说话",
                            containerColor = MochiTheme.colorScheme.tertiaryContainer,
                            contentColor = MochiTheme.colorScheme.onTertiaryContainer,
                        )
                    }
                }
                if (virtual.bio.isNotBlank()) {
                    Text(
                        text = virtual.bio,
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
                Row(
                    modifier = Modifier.padding(top = 4.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    MochiButton(onClick = {
                        scope.launch {
                            val conversation = graph.chat.ensureConversation(
                                kind = ConversationKind.Virtual,
                                peerId = virtual.id,
                                title = virtual.name,
                                avatarPath = virtual.avatarPath,
                            )
                            nav.push(Routes.chat(conversation.id))
                        }
                    }) {
                        Text("发消息")
                    }
                    MochiButton(onClick = { nav.push(Routes.virtualSandbox(virtual.id)) }, style = MochiButtonStyle.Tonal) {
                        Text("沙箱")
                    }
                    MochiButton(onClick = { nav.push(Routes.virtualEdit(virtual.id)) }, style = MochiButtonStyle.Tonal) {
                        Text("编辑")
                    }
                }
            }
        }
        item(key = "profile-tabs") {
            MochiTabRow(
                tabs = persistentListOf("资料", "策略", "记忆", "日志"),
                selectedIndex = tab,
                onSelect = { tab = it },
                modifier = Modifier.fillMaxWidth(),
            )
        }

        when (tab) {
            0 -> {
                item(key = "info-section") {
                    MochiListSection(header = "资料") {
                        MochiListRow(title = "姓名", value = virtual.name)
                        MochiListRow(title = "简介", value = virtual.bio.ifBlank { "未设置" })
                        MochiListRow(title = "自动回复", value = if (virtual.autoReply) "开启" else "关闭")
                        MochiListRow(title = "允许工具调用", value = if (virtual.allowTools) "开启" else "关闭")
                        MochiListRow(title = "回复风格", value = virtual.replyStyle.label)
                        MochiListRow(title = "创建时间", value = formatFullTime(virtual.createdAt))
                        MochiListRow(title = "最近更新", value = formatFullTime(virtual.updatedAt))
                    }
                }
                if (virtual.persona.isBlank()) {
                    item(key = "persona-empty") {
                        MochiListSection(header = "人格") {
                            MochiEmptyState(
                                title = "还没有人格描述",
                                message = "编辑资料填写人格，自动回复会按人格前缀生成。",
                                icon = { MochiLucideIcon("brain", size = 40.dp) },
                                action = {
                                    MochiButton(onClick = { nav.push(Routes.virtualEdit(virtual.id)) }) {
                                        Text("填写人格")
                                    }
                                },
                            )
                        }
                    }
                } else {
                    item(key = "persona-section") {
                        MochiListSection(header = "人格") {
                            Column(Modifier.fillMaxWidth().padding(14.dp)) {
                                MochiExpandableText(
                                    text = virtual.persona,
                                    initiallyExpanded = false,
                                    collapsedLines = 4,
                                    expandLabel = "展开",
                                    collapseLabel = "收起",
                                    style = MochiTheme.textStyles.body,
                                    color = MochiTheme.colorScheme.onSurface,
                                )
                            }
                        }
                    }
                }
                item(key = "delete-section") {
                    MochiListSection(footer = "删除后会话与历史日志保留，虚拟联系人不再出现在联系人列表。") {
                        MochiListButton(text = "删除虚拟联系人", destructive = true, onClick = { confirmDelete = true })
                    }
                }
            }

            1 -> {
                item(key = "policy-switches") {
                    MochiListSection(header = "策略开关", footer = "开关修改后立即生效并写入日志。") {
                        MochiListRow(
                            title = "自动回复",
                            subtitle = "收到消息后按人格与风格自动回复",
                            trailing = {
                                MochiSwitch(
                                    checked = virtual.autoReply,
                                    onCheckedChange = { checked ->
                                        togglePolicy(virtual.copy(autoReply = checked), "自动回复 → ${if (checked) "开启" else "关闭"}")
                                    },
                                )
                            },
                        )
                        MochiListRow(
                            title = "允许工具调用",
                            subtitle = "接入服务端后允许查询、搜索等工具",
                            trailing = {
                                MochiSwitch(
                                    checked = virtual.allowTools,
                                    onCheckedChange = { checked ->
                                        togglePolicy(virtual.copy(allowTools = checked), "允许工具调用 → ${if (checked) "开启" else "关闭"}")
                                    },
                                )
                            },
                        )
                        MochiListRow(
                            title = "代它说话（impersonation）",
                            subtitle = "允许以该虚拟联系人身份发送消息",
                            trailing = {
                                MochiSwitch(
                                    checked = virtual.impersonationEnabled,
                                    onCheckedChange = { checked ->
                                        togglePolicy(virtual.copy(impersonationEnabled = checked), "代它说话 → ${if (checked) "开启" else "关闭"}")
                                    },
                                )
                            },
                        )
                    }
                }
                item(key = "policy-style") {
                    MochiListSection(header = "回复风格") {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            MochiSegmentedControl(
                                selectedIndex = virtual.replyStyle.ordinal,
                                onSelect = { index ->
                                    val style = ReplyStyle.entries[index]
                                    if (style != virtual.replyStyle) {
                                        togglePolicy(virtual.copy(replyStyle = style), "回复风格 → ${style.label}")
                                    }
                                },
                                items = persistentListOf("简洁", "平衡", "详尽"),
                                modifier = Modifier.fillMaxWidth(),
                            )
                            Text(
                                text = virtual.replyStyle.hint,
                                style = MochiTheme.textStyles.footnote,
                                color = MochiTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
                item(key = "policy-impersonation") {
                    MochiListSection(
                        header = "代它说话",
                        footer = if (!virtual.impersonationEnabled) {
                            "先开启「代它说话」开关，才能以它的身份发送消息。"
                        } else {
                            "消息会出现在与它的会话中，并在气泡上方标记「代它说话」，同时写入记忆与日志。"
                        },
                    ) {
                        Column(
                            modifier = Modifier.fillMaxWidth().padding(14.dp),
                            verticalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            MochiTextField(
                                value = impersonationText,
                                onValueChange = { impersonationText = it.take(500) },
                                enabled = virtual.impersonationEnabled,
                                placeholder = "以 ${virtual.name} 的身份发送消息…",
                                singleLine = false,
                                maxLines = 4,
                                modifier = Modifier.fillMaxWidth(),
                                trailing = {
                                    MochiIconButton(
                                        onClick = { sendAsVirtual() },
                                        enabled = virtual.impersonationEnabled && impersonationText.isNotBlank(),
                                        style = MochiButtonStyle.Filled,
                                        size = 36.dp,
                                    ) {
                                        MochiLucideIcon("send", size = 16.dp, contentDescription = "以虚拟联系人身份发送")
                                    }
                                },
                            )
                        }
                    }
                }
            }

            2 -> {
                val sourceFilter = when (memoryFilter) {
                    1 -> MemorySource.Manual
                    2 -> MemorySource.Impersonation
                    3 -> MemorySource.Ai
                    else -> null
                }
                val shownMemories = memoriesAll.filter { it.virtualId == virtual.id && (sourceFilter == null || it.source == sourceFilter) }
                    .sortedByDescending { it.createdAt }
                val totalMemories = memoriesAll.count { it.virtualId == virtual.id }
                item(key = "memory-add") {
                    MochiListSection(header = "记忆", footer = "记忆来源分为手动、代它说话与 AI 自动；长按条目可删除。") {
                        MochiListInputRow(
                            title = "添加记忆",
                            value = "$totalMemories 条",
                            onConfirm = { content ->
                                scope.launch {
                                    graph.virtualContacts.addMemory(virtual.id, content, MemorySource.Manual)
                                    toast.show("已添加记忆")
                                }
                            },
                            placeholder = "例如：喜欢周末去爬山",
                            validate = { if (it.isBlank()) "内容不能为空" else null },
                            leading = { MochiLucideIcon("plus") },
                        )
                    }
                }
                item(key = "memory-filter") {
                    MochiSegmentedControl(
                        selectedIndex = memoryFilter,
                        onSelect = { memoryFilter = it },
                        items = persistentListOf("全部", "手动", "代它说话", "AI 自动"),
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
                if (shownMemories.isEmpty()) {
                    item(key = "memory-empty") {
                        MochiEmptyState(
                            title = "没有记忆",
                            message = "手动添加，或通过代它说话 / 自动回复积累记忆。",
                            icon = { MochiLucideIcon("brain", size = 48.dp) },
                        )
                    }
                } else {
                    mochiListSection(key = "memories-$memoryFilter") {
                        rows(shownMemories, key = { it.id }) { memory ->
                            val cs = MochiTheme.colorScheme
                            val (container, content) = when (memory.source) {
                                MemorySource.Manual -> cs.primaryContainer to cs.onPrimaryContainer
                                MemorySource.Impersonation -> cs.tertiaryContainer to cs.onTertiaryContainer
                                MemorySource.Ai -> cs.secondaryContainer to cs.onSecondaryContainer
                            }
                            val sourceIcon = when (memory.source) {
                                MemorySource.Manual -> "pencil"
                                MemorySource.Impersonation -> "venetian-mask"
                                MemorySource.Ai -> "sparkles"
                            }
                            MochiListRow(
                                title = memory.content,
                                subtitle = formatRelativeTime(memory.createdAt),
                                leading = { MochiLucideIcon(sourceIcon) },
                                status = {
                                    MochiListStatusChip(
                                        text = memory.source.displayName,
                                        containerColor = container,
                                        contentColor = content,
                                    )
                                },
                                modifier = Modifier.mochiEditMenu(
                                    items = persistentListOf(
                                        MochiEditMenuItem(
                                            label = "删除",
                                            destructive = true,
                                            icon = { tint -> MochiLucideIcon("trash-2", tint = tint, size = 18.dp) },
                                        ) {
                                            scope.launch {
                                                graph.virtualContacts.deleteMemory(memory.id)
                                                toast.show("已删除记忆")
                                            }
                                        },
                                    ),
                                ),
                            )
                        }
                    }
                }
            }

            else -> {
                val allLogs = logsAll.filter { it.virtualId == virtual.id }.sortedBy { it.createdAt }
                val selectedKind = logFilterName?.let { name -> VirtualLogKind.entries.firstOrNull { it.name == name } }
                val kinds = allLogs.map { it.kind }.distinct()
                val shownLogs = allLogs.filter { selectedKind == null || it.kind == selectedKind }
                item(key = "log-filter") {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                            MochiChip(
                                label = "全部 ${allLogs.size}",
                                selected = selectedKind == null,
                                onClick = { logFilterName = null },
                            )
                            kinds.forEach { kind ->
                                MochiChip(
                                    label = "${kind.label} ${allLogs.count { it.kind == kind }}",
                                    selected = selectedKind == kind,
                                    onClick = { logFilterName = kind.name },
                                )
                            }
                        }
                        if (allLogs.isNotEmpty()) {
                            Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.CenterEnd) {
                                MochiButton(
                                    onClick = { confirmClearLogs = true },
                                    style = MochiButtonStyle.Tonal,
                                ) {
                                    Text("清空日志")
                                }
                            }
                        }
                    }
                }
                if (shownLogs.isEmpty()) {
                    item(key = "log-empty") {
                        MochiEmptyState(
                            title = "暂无日志",
                            message = "策略变更、记忆、自动回复与代它说话都会记录在这里。",
                            icon = { MochiLucideIcon("scroll-text", size = 48.dp) },
                        )
                    }
                } else {
                    item(key = "log-view") {
                        MochiLogView(
                            lines = shownLogs.map { "${formatLogTime(it.createdAt)} [${it.kind.label}] ${it.message}" }.toImmutableList(),
                            followTail = true,
                            modifier = Modifier.fillMaxWidth().height(360.dp),
                        )
                    }
                }
            }
        }
    }

    MochiDialog(
        visible = confirmDelete,
        onDismissRequest = { confirmDelete = false },
        title = "删除虚拟联系人？",
        message = "删除后它不再出现在联系人列表，历史会话与日志仍保留在本机。",
        icon = { MochiLucideIcon("triangle-exclamation-point", tint = MochiTheme.colorScheme.error, size = 44.dp) },
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("删除", MochiDialogActionRole.Destructive) {
                scope.launch {
                    graph.deleteVirtualContact(virtual.id)
                    toast.show("已删除虚拟联系人")
                    nav.pop()
                }
            },
        ),
    )

    MochiDialog(
        visible = confirmClearLogs,
        onDismissRequest = { confirmClearLogs = false },
        title = "清空日志？",
        message = "该虚拟联系人的全部活动日志将被删除，操作不可恢复。",
        actions = persistentListOf(
            MochiDialogAction("取消", MochiDialogActionRole.Cancel),
            MochiDialogAction("清空", MochiDialogActionRole.Destructive) {
                scope.launch {
                    graph.virtualContacts.clearLogs(virtual.id)
                    logFilterName = null
                    toast.show("日志已清空")
                }
            },
        ),
    )
}

@Composable
private fun NormalVirtualProfile(virtual: VirtualContact, onMessage: () -> Unit) {
    MochiLazyCompactTitleScaffold(
        title = virtual.name,
        navigationIcon = { MochiBackButton() },
    ) {
        item(key = "normal-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatarFor(virtual.name, virtual.avatarPath, 88.dp)
                Text(
                    text = virtual.name,
                    style = MochiTheme.textStyles.headlineSmall.emphasized(),
                    color = MochiTheme.colorScheme.onSurface,
                )
                if (virtual.bio.isNotBlank()) {
                    Text(
                        text = virtual.bio,
                        style = MochiTheme.textStyles.footnote,
                        color = MochiTheme.colorScheme.onSurfaceVariant,
                    )
                }
                MochiButton(onClick = onMessage) {
                    Text("发消息")
                }
            }
        }
        item(key = "normal-info") {
            MochiListSection(header = "资料") {
                MochiListRow(title = "姓名", value = virtual.name)
                MochiListRow(title = "简介", value = virtual.bio.ifBlank { "未设置" })
            }
        }
        if (virtual.persona.isNotBlank()) {
            item(key = "normal-persona") {
                MochiListSection(header = "简介") {
                    Column(Modifier.fillMaxWidth().padding(14.dp)) {
                        MochiExpandableText(
                            text = virtual.persona,
                            initiallyExpanded = false,
                            collapsedLines = 4,
                            expandLabel = "展开",
                            collapseLabel = "收起",
                        )
                    }
                }
            }
        }
    }
}

/** 沙箱：本地测试自动回复 / 工具开关，不写入正式会话与记忆，只记录沙箱日志。 */
@Composable
fun VirtualSandboxScreen(virtualId: String) {
    val graph = LocalGraph.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val profile by graph.auth.profile.collectAsState()
    val virtual = virtuals.firstOrNull { it.id == virtualId }
    if (virtual == null) {
        MochiLazyCompactTitleScaffold(title = "沙箱", navigationIcon = { MochiBackButton() }) {
            item {
                MochiEmptyState(
                    title = "虚拟联系人不存在",
                    message = "它可能已被删除。",
                    icon = { MochiLucideIcon("user-round-x", size = 48.dp) },
                )
            }
        }
        return
    }

    val sandboxMessages = remember(virtualId) { mutableStateListOf<Message>() }
    val sandboxLines = remember(virtualId) { mutableStateListOf<String>() }
    var draft by rememberSaveable(virtualId) { mutableStateOf("") }
    var nextId by remember(virtualId) { mutableIntStateOf(0) }
    val listState = rememberLazyListState()

    suspend fun sendSandbox() {
        val text = draft.trim()
        if (text.isEmpty()) return
        draft = ""
        val now = System.currentTimeMillis()
        sandboxMessages.add(
            Message(
                id = "sandbox-${nextId++}",
                conversationId = "sandbox",
                senderId = profile.id.ifBlank { ME_ID },
                senderName = profile.nickname.ifBlank { "我" },
                outgoing = true,
                text = text,
                createdAt = now,
            ),
        )
        sandboxLines.add("${formatLogTime(now)} [你] $text")
        graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.Sandbox, "沙箱测试：${text.take(40)}")
        if (!virtual.autoReply) {
            sandboxLines.add("${formatLogTime(System.currentTimeMillis())} [策略] autoReply=false，未生成回复")
            return
        }
        delay(VirtualContactEngine.AUTO_REPLY_DELAY_MS)
        val reply = graph.engine.buildReply(virtual, text)
        val replyAt = System.currentTimeMillis()
        sandboxMessages.add(
            Message(
                id = "sandbox-${nextId++}",
                conversationId = "sandbox",
                senderId = virtual.id,
                senderName = virtual.name,
                outgoing = false,
                text = reply,
                createdAt = replyAt,
                autoReply = true,
            ),
        )
        sandboxLines.add("${formatLogTime(replyAt)} [自动回复] $reply")
        val toolLike = text.startsWith("/") || listOf("查询", "搜索", "计算", "翻译", "天气").any { text.contains(it) }
        if (toolLike) {
            sandboxLines.add("${formatLogTime(System.currentTimeMillis())} [工具检查] allowTools=${virtual.allowTools}，本地沙箱未执行外部调用")
        }
    }

    LaunchedEffect(sandboxMessages.size) {
        if (sandboxMessages.isNotEmpty()) listState.animateScrollToItem(0)
    }

    MochiToolbarScaffold(
        modifier = Modifier.fillMaxSize(),
        toolbar = {
            MochiComposerBar(
                value = draft,
                onValueChange = { draft = it },
                onSend = { scope.launch { sendSandbox() } },
                modifier = Modifier.align(Alignment.BottomCenter),
                placeholder = "向 ${virtual.name} 发送沙箱测试消息…",
                attachmentsRow = {
                    MochiChipGroup(contentPadding = PaddingValues(0.dp)) {
                        persistentListOf("你好", "今天天气如何？", "/help").forEach { quick ->
                            MochiChip(label = quick, selected = false, onClick = { draft = quick })
                        }
                    }
                },
            )
        },
    ) {
        Column(Modifier.fillMaxSize()) {
            MochiTitleBar(
                title = "沙箱 / ${virtual.name}",
                subtitle = "本地测试，不写入正式会话与记忆",
                navigationIcon = { MochiBackButton() },
                actions = {
                    MochiBarIconButton(onClick = {
                        sandboxMessages.clear()
                        sandboxLines.clear()
                        scope.launch {
                            graph.virtualContacts.appendLog(virtual.id, VirtualLogKind.Sandbox, "沙箱已重置")
                        }
                        toast.show("沙箱已重置")
                    }) {
                        MochiLucideIcon("rotate-ccw", contentDescription = "重置沙箱")
                    }
                },
            )
            LazyColumn(
                state = listState,
                reverseLayout = true,
                modifier = Modifier.fillMaxSize().weight(1f),
                contentPadding = PaddingValues(start = 10.dp, end = 10.dp, top = 12.dp, bottom = 120.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                items(count = sandboxMessages.size, key = { sandboxMessages[sandboxMessages.lastIndex - it].id }) { reverseIndex ->
                    val message = sandboxMessages[sandboxMessages.lastIndex - reverseIndex]
                    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                        if (message.autoReply) {
                            MochiListStatusChip(
                                text = "自动回复 / 本地",
                                containerColor = MochiTheme.colorScheme.secondaryContainer,
                                contentColor = MochiTheme.colorScheme.onSecondaryContainer,
                                modifier = Modifier.padding(vertical = 4.dp),
                            )
                        }
                        MochiMessageRow(outgoing = message.outgoing, position = MochiMessagePosition.Single) {
                            MochiMessageBubble(
                                text = message.text,
                                outgoing = message.outgoing,
                                position = MochiMessagePosition.Single,
                            )
                        }
                    }
                }
                if (sandboxMessages.isEmpty()) {
                    item(key = "sandbox-empty") {
                        MochiEmptyState(
                            title = "沙箱空对话",
                            message = "发送一条测试消息，观察自动回复、工具开关与过滤效果；沙箱不会写入真实会话或记忆。",
                            icon = { MochiLucideIcon("terminal", size = 48.dp) },
                        )
                    }
                }
                item(key = "sandbox-config") {
                    MochiListSection(header = "当前配置") {
                        MochiListRow(title = "自动回复", value = if (virtual.autoReply) "开启" else "关闭")
                        MochiListRow(title = "允许工具调用", value = if (virtual.allowTools) "开启" else "关闭")
                        MochiListRow(title = "回复风格", value = virtual.replyStyle.label)
                        MochiListRow(title = "人格", value = virtual.persona.lineSequence().firstOrNull { it.isNotBlank() }.orEmpty().ifBlank { "未设置" })
                    }
                }
                if (sandboxLines.isNotEmpty()) {
                    item(key = "sandbox-log") {
                        MochiLogView(
                            lines = sandboxLines.toImmutableList(),
                            followTail = true,
                            modifier = Modifier.fillMaxWidth().height(180.dp),
                        )
                    }
                }
            }
        }
    }
}
