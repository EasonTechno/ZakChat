package com.zakchat.android.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.zakchat.android.AppGraph
import com.zakchat.android.data.update.ApkInstallResult
import com.zakchat.android.data.update.UpdateDownloadState
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.formatBytes
import ui.feice.mochi.basic.MochiActivityIndicator
import ui.feice.mochi.basic.MochiBarIconButton
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiButtonStyle
import ui.feice.mochi.basic.MochiLoadingButton
import ui.feice.mochi.basic.MochiProgressBar
import ui.feice.mochi.basic.MochiSheet
import ui.feice.mochi.basic.MochiSheetContent
import ui.feice.mochi.basic.MochiSheetHeader
import ui.feice.mochi.basic.Text
import ui.feice.mochi.basic.rememberMochiSheetState
import ui.feice.mochi.effect.content.MochiExpandableText
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.theme.MochiTheme
import ui.feice.mochi.theme.emphasized

/** 全局更新提示/下载/安装面板：有新版时弹出，下载在应用作用域后台进行，可取消与重试。 */
@Composable
fun AppUpdateHost(graph: AppGraph) {
    val available by graph.appUpdate.available.collectAsState()
    val dismissed by graph.appUpdate.dismissed.collectAsState()
    val download by graph.appUpdate.download.collectAsState()
    val context = LocalContext.current
    val toast = LocalToast.current
    val sheet = rememberMochiSheetState()
    val info = available
    var autoInstall by remember { mutableStateOf(false) }

    val show = info != null && !dismissed
    LaunchedEffect(show, info?.versionCode) {
        if (show) sheet.show() else sheet.hide()
    }

    fun installNow() {
        when (val result = graph.appUpdate.install()) {
            ApkInstallResult.Started -> Unit
            ApkInstallResult.NeedPermission -> {
                toast.show("请允许安装未知应用后返回点击安装")
                graph.appUpdate.openInstallPermissionSettings()
            }
            is ApkInstallResult.Error -> toast.show(result.message)
        }
    }

    LaunchedEffect(download) {
        if (download is UpdateDownloadState.Ready && autoInstall) {
            autoInstall = false
            installNow()
        }
    }

    if (!show) return
    val current = info ?: return
    MochiSheet(state = sheet) {
        MochiSheetHeader(
            title = "发现新版本",
            navigationIcon = {
                MochiBarIconButton(onClick = {
                    graph.appUpdate.dismiss()
                    sheet.hide()
                }) {
                    MochiLucideIcon("x", contentDescription = "关闭")
                }
            },
        )
        MochiSheetContent {
            Column(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    MochiLucideIcon("download", size = 24.dp, tint = MochiTheme.colorScheme.primary)
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = "ZakChat ${current.versionName}",
                            style = MochiTheme.textStyles.titleMedium.emphasized(),
                            color = MochiTheme.colorScheme.onSurface,
                        )
                        Text(
                            text = "版本 ${current.versionCode} · ${formatBytes(current.size)}",
                            style = MochiTheme.textStyles.footnote,
                            color = MochiTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                if (current.notes.isNotBlank()) {
                    MochiListSection(header = "更新说明") {
                        Box(Modifier.fillMaxWidth().padding(14.dp)) {
                            MochiExpandableText(
                                text = current.notes,
                                initiallyExpanded = true,
                                collapsedLines = 6,
                                expandLabel = "展开",
                                collapseLabel = "收起",
                                style = MochiTheme.textStyles.body,
                                color = MochiTheme.colorScheme.onSurface,
                            )
                        }
                    }
                }
                when (val state = download) {
                    UpdateDownloadState.Idle -> {
                        MochiLoadingButton(
                            onClick = {
                                autoInstall = true
                                graph.appUpdate.startDownload()
                            },
                            text = "更新",
                            loading = false,
                            enabled = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    is UpdateDownloadState.Downloading -> {
                        val progress = state.progress
                        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.SpaceBetween,
                            ) {
                                Text(
                                    text = "正在下载…",
                                    style = MochiTheme.textStyles.subhead,
                                    color = MochiTheme.colorScheme.onSurface,
                                )
                                Text(
                                    text = if (state.total > 0) "${formatBytes(state.bytes)} / ${formatBytes(state.total)}" else formatBytes(state.bytes),
                                    style = MochiTheme.textStyles.footnote,
                                    color = MochiTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            if (progress != null) {
                                MochiProgressBar(progress = progress, modifier = Modifier.fillMaxWidth())
                            } else {
                                MochiActivityIndicator()
                            }
                            MochiButton(
                                onClick = {
                                    autoInstall = false
                                    graph.appUpdate.cancelDownload()
                                },
                                style = MochiButtonStyle.Tonal,
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Text("取消下载")
                            }
                        }
                    }
                    UpdateDownloadState.Verifying -> {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            MochiActivityIndicator()
                            Text(
                                text = "正在校验安装包…",
                                style = MochiTheme.textStyles.subhead,
                                color = MochiTheme.colorScheme.onSurface,
                            )
                        }
                    }
                    is UpdateDownloadState.Failed -> {
                        MochiListRow(
                            title = "下载失败",
                            subtitle = state.message,
                            leading = { MochiLucideIcon("circle-alert") },
                        )
                        MochiLoadingButton(
                            onClick = {
                                autoInstall = true
                                graph.appUpdate.startDownload()
                            },
                            text = "重试",
                            loading = false,
                            enabled = true,
                            modifier = Modifier.fillMaxWidth(),
                        )
                    }
                    is UpdateDownloadState.Ready -> {
                        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                MochiLucideIcon("circle-check", size = 18.dp, tint = MochiTheme.colorScheme.primary)
                                Text(
                                    text = "安装包已校验，点击安装完成更新",
                                    style = MochiTheme.textStyles.subhead,
                                    color = MochiTheme.colorScheme.onSurface,
                                )
                            }
                            MochiButton(
                                onClick = { installNow() },
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Text("安装")
                            }
                        }
                    }
                }
                Row(
                    modifier = Modifier.fillMaxWidth().padding(bottom = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally),
                ) {
                    MochiButton(
                        onClick = {
                            // 稍后关闭面板：下载在后台继续，可从「关于 → 检查更新」重新打开
                            graph.appUpdate.dismiss()
                            sheet.hide()
                        },
                        style = MochiButtonStyle.Tonal,
                    ) {
                        Text("稍后")
                    }
                }
            }
        }
    }
}
