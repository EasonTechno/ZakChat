package com.zakchat.android.ui.groups

import androidx.compose.foundation.Image
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import com.zakchat.android.ui.glue.AvatarLoadState
import com.zakchat.android.ui.glue.GroupAvatarFor
import com.zakchat.android.ui.glue.GroupAvatarMember
import com.zakchat.android.ui.glue.rememberAvatarState
import ui.feice.mochi.basic.MochiAvatar

/**
 * 群头像：优先展示群头像图片；为空或加载失败时回退成员头像堆叠（mochi `MochiAvatarGroup` 规则）。
 */
@Composable
fun GroupAvatarView(
    name: String,
    avatarUrl: String?,
    fallbackMembers: List<GroupAvatarMember>,
    size: Dp,
    modifier: Modifier = Modifier,
) {
    val state = rememberAvatarState(avatarUrl, maxSize = 256)
    if (state is AvatarLoadState.Loaded) {
        MochiAvatar(size = size, modifier = modifier) {
            Image(
                bitmap = state.bitmap,
                contentDescription = name,
                contentScale = ContentScale.Crop,
                modifier = Modifier.matchParentSize(),
            )
        }
    } else {
        GroupAvatarFor(members = fallbackMembers, size = size, modifier = modifier)
    }
}
