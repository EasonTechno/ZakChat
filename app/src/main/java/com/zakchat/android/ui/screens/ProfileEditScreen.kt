package com.zakchat.android.ui.screens

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.LocalToast
import com.zakchat.android.ui.glue.MochiAvatarFor
import kotlinx.coroutines.launch
import ui.feice.mochi.basic.MochiBarButton
import ui.feice.mochi.basic.MochiListTextFieldRow
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiTheme

@Composable
fun ProfileEditScreen() {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val toast = LocalToast.current
    val scope = rememberCoroutineScope()
    val profile by graph.auth.profile.collectAsState()

    var nickname by rememberSaveable(profile.id) { mutableStateOf(profile.nickname) }
    var bio by rememberSaveable(profile.id) { mutableStateOf(profile.bio) }
    var avatarPath by rememberSaveable(profile.id) { mutableStateOf(profile.avatarPath) }
    var saving by remember { mutableStateOf(false) }

    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri: Uri? ->
        if (uri != null) {
            scope.launch {
                val imported = graph.media.importImage(uri, 512)
                if (imported != null) {
                    avatarPath = imported.path
                    toast.show("头像已更新，保存后生效")
                } else {
                    toast.show("头像读取失败")
                }
            }
        }
    }

    val canSave = nickname.trim().isNotEmpty() && !avatarPath.isNullOrBlank() && !saving

    fun save() {
        if (!canSave) return
        saving = true
        scope.launch {
            graph.auth.updateProfile { current ->
                current.copy(
                    nickname = nickname.trim(),
                    bio = bio.trim(),
                    avatarPath = avatarPath,
                )
            }
            saving = false
            toast.show("资料已保存")
            nav.pop()
        }
    }

    MochiLazyCompactTitleScaffold(
        title = "编辑资料",
        navigationIcon = { MochiBackButton() },
        actions = {
            MochiBarButton(text = "保存", enabled = canSave, onClick = { save() })
        },
    ) {
        item(key = "profile-hero") {
            Column(
                modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                MochiAvatarFor(nickname.ifBlank { "我" }, avatarPath, 88.dp)
                Text(
                    text = if (avatarPath != null) "已设置头像" else "未设置头像",
                    style = MochiTheme.textStyles.footnote,
                    color = MochiTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        item(key = "profile-fields") {
            MochiListSection(header = "个人资料", footer = "昵称与头像为必填项；昵称、签名与头像会显示在聊天、群聊与朋友圈。") {
                MochiListRow(
                    title = "邮箱",
                    value = profile.email.ifBlank { "本地账号" },
                    leading = { MochiLucideIcon("mail") },
                )
                MochiListRow(
                    title = "头像",
                    subtitle = "从系统相册选择",
                    leading = { MochiAvatarFor(nickname.ifBlank { "我" }, avatarPath, 40.dp) },
                    value = if (avatarPath != null) "已设置" else "未设置",
                    chevron = true,
                    onClick = { avatarPicker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
                )
                MochiListTextFieldRow(
                    value = nickname,
                    onValueChange = { nickname = it.take(32) },
                    label = "昵称",
                    placeholder = "设置一个昵称",
                )
                MochiListTextFieldRow(
                    value = bio,
                    onValueChange = { bio = it.take(120) },
                    label = "个性签名",
                    placeholder = "一句话介绍自己",
                    singleLine = false,
                    maxLines = 3,
                )
            }
        }
    }
}
