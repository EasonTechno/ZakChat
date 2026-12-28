package com.zakchat.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.ChatRecord
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.formatChatTime
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.MochiSheetState
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.shape.MochiRoundedRectangle
import ui.feice.mochi.theme.LocalContentColor
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

/** 气泡内的聊天记录卡片（合并转发卡）。 */
@Composable
fun ChatRecordCard(
    record: ChatRecord,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val content = LocalContentColor.current
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clip(MochiRoundedRectangle(14.dp))
            .background(content.copy(alpha = 0.10f))
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        MochiLucideIcon("messages-square", size = 28.dp, tint = content)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = record.title.ifBlank { "聊天记录" },
                style = MochiTheme.textStyles.subhead.emphasized(),
                color = content,
                maxLines = 1,
            )
            Text(
                text = "${record.entries.size} 条聊天记录",
                style = MochiTheme.textStyles.footnote,
                color = content.copy(alpha = 0.72f),
                maxLines = 1,
            )
        }
        MochiLucideIcon("chevron-right", size = 16.dp, tint = content.copy(alpha = 0.72f))
    }
}

/** 点开聊天记录卡片后的查看面板：逐条展示发送者、内容与时间。 */
@Composable
fun ChatRecordViewerSheet(
    state: MochiSheetState,
    record: ChatRecord?,
) {
    if (record == null) return
    MochiSheet(state = state) {
        MochiSheetHeader(
            title = record.title.ifBlank { "聊天记录" },
            navigationIcon = {
                MochiBarIconButton(onClick = { state.hide() }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            MochiListSection(header = "共 ${record.entries.size} 条") {
                record.entries.forEachIndexed { index, entry ->
                    MochiListRow(
                        title = entry.sender.ifBlank { "成员" },
                        subtitle = entry.text.ifBlank { "（空消息）" },
                        value = formatChatTime(entry.createdAt),
                        leading = { MochiAvatarFor(entry.sender.ifBlank { "成员" }, null, 32.dp) },
                        modifier = Modifier.padding(vertical = if (index == 0 || index == record.entries.lastIndex) 2.dp else 0.dp),
                    )
                }
            }
        }
    }
}
