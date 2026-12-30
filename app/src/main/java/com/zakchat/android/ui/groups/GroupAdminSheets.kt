package com.zakchat.android.ui.groups

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import kotlinx.collections.immutable.toImmutableList
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSheetState
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.picker.MochiWheelPicker
import ui.feice.mochi.picker.MochiWheelPickerGroup

/** 单人禁言时长选择 Sheet（mochi Wheel）。 */
@Composable
fun MuteDurationSheet(
    state: MochiSheetState,
    targetName: String,
    selectedIndex: Int,
    onSelectedIndexChange: (Int) -> Unit,
    submitting: Boolean,
    onConfirm: () -> Unit,
) {
    val labels = remember { MuteDurationOptions.map { it.label }.toImmutableList() }
    val safeIndex = selectedIndex.coerceIn(0, MuteDurationOptions.lastIndex)
    val option = MuteDurationOptions[safeIndex]
    val untilText = formatMuteUntil(System.currentTimeMillis() + option.millis)
    MochiSheet(state = state) {
        MochiSheetHeader(
            title = if (targetName.isBlank()) "禁言" else "禁言「$targetName」",
            navigationIcon = {
                MochiBarIconButton(onClick = { if (!submitting) state.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(footer = "解禁时间：$untilText") {
                Column(Modifier.fillMaxWidth().padding(14.dp)) {
                    MochiWheelPickerGroup(modifier = Modifier.fillMaxWidth()) {
                        MochiWheelPicker(
                            items = labels,
                            selectedIndex = safeIndex,
                            onSelectedIndexChange = { onSelectedIndexChange(it) },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
            }
            Box(
                Modifier.fillMaxWidth().padding(top = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                MochiLoadingButton(
                    onClick = { if (!submitting) onConfirm() },
                    text = "确认禁言",
                    loading = submitting,
                    enabled = !submitting,
                )
            }
        }
    }
}

/** 群昵称编辑 Sheet（自己或管理员编辑他人；留空恢复昵称）。 */
@Composable
fun GroupNicknameSheet(
    state: MochiSheetState,
    targetName: String,
    value: String,
    onValueChange: (String) -> Unit,
    initialValue: String,
    saving: Boolean,
    onSave: () -> Unit,
) {
    MochiSheet(state = state) {
        MochiSheetHeader(
            title = "修改群昵称",
            navigationIcon = {
                MochiBarIconButton(onClick = { if (!saving) state.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(
                header = targetName.takeIf { it.isNotBlank() },
                footer = "最多 32 个字；留空恢复昵称。",
            ) {
                MochiListTextFieldRow(
                    value = value,
                    onValueChange = { onValueChange(it.take(32)) },
                    label = "群昵称",
                    placeholder = "输入群昵称",
                    enabled = !saving,
                )
            }
            Box(
                Modifier.fillMaxWidth().padding(top = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                MochiLoadingButton(
                    onClick = { if (!saving) onSave() },
                    text = "保存",
                    loading = saving,
                    enabled = !saving && value.trim() != initialValue.trim(),
                )
            }
        }
    }
}

/** @全体成员提醒 Sheet（OD-09：入口仅群主/管理员可见）。 */
@Composable
fun MentionAllSheet(
    state: MochiSheetState,
    value: String,
    onValueChange: (String) -> Unit,
    sending: Boolean,
    onSend: () -> Unit,
) {
    MochiSheet(state = state) {
        MochiSheetHeader(
            title = "@全体成员",
            navigationIcon = {
                MochiBarIconButton(onClick = { if (!sending) state.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(footer = "发送后将在群聊中提醒所有成员。") {
                MochiListTextFieldRow(
                    value = value,
                    onValueChange = { onValueChange(it.take(500)) },
                    label = "提醒内容",
                    placeholder = "输入要提醒的内容",
                    singleLine = false,
                    maxLines = 4,
                    enabled = !sending,
                )
            }
            Box(
                Modifier.fillMaxWidth().padding(top = 8.dp),
                contentAlignment = Alignment.Center,
            ) {
                MochiLoadingButton(
                    onClick = { if (!sending) onSend() },
                    text = "发送提醒",
                    loading = sending,
                    enabled = !sending && value.trim().isNotEmpty(),
                )
            }
        }
    }
}
