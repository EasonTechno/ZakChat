package com.zakchat.android.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import ui.feice.mochi.basic.MochiActivityIndicator
import ui.feice.mochi.basic.Text
import ui.feice.mochi.theme.MochiDefaults
import ui.feice.mochi.theme.MochiTheme

/** 启动恢复本地会话期间的过渡页（真实服务端会话恢复中）。 */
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
