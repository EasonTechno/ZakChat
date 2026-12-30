package com.zakchat.android.ui.groups

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.zakchat.android.AppGraph
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.MessageStatus
import com.zakchat.android.data.remote.ApiException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.withTimeoutOrNull

data class GroupAdminUiState(
    val detail: GroupAdminDetail? = null,
    val members: List<GroupAdminMember> = emptyList(),
    val loading: Boolean = false,
    val error: String? = null,
)

/** 群设置页与群成员页共享同一控制器状态：成员变更后返回上一页无需手动刷新。 */
object GroupAdminControllers {
    private var graphRef: AppGraph? = null
    private val controllers = HashMap<String, GroupAdminController>()

    @Synchronized
    fun of(graph: AppGraph, groupId: String): GroupAdminController {
        if (graphRef !== graph) {
            graphRef = graph
            controllers.clear()
        }
        val key = "${graph.session.currentUserId().orEmpty()}:$groupId"
        return controllers.getOrPut(key) { GroupAdminController(graph, groupId) }
    }
}

private fun announcementReadKey(userId: String, groupId: String): String =
    "group_announcement_read:${userId.ifBlank { "anon" }}:$groupId"

private fun normalizeAnnouncement(text: String): String = text.trim().replace("\r\n", "\n")

/** 群公告未读（本机按账号 + 群记录已读内容；服务端确认已读为后续契约）。 */
fun isGroupAnnouncementUnread(
    graph: AppGraph,
    userId: String,
    groupId: String,
    announcement: String,
): Boolean {
    val normalized = normalizeAnnouncement(announcement)
    if (normalized.isEmpty()) return false
    return runCatching { graph.store.kvGet(announcementReadKey(userId, groupId)) }.getOrNull() != normalized
}

fun markGroupAnnouncementRead(
    graph: AppGraph,
    userId: String,
    groupId: String,
    announcement: String,
) {
    val normalized = normalizeAnnouncement(announcement)
    val key = announcementReadKey(userId, groupId)
    runCatching {
        if (normalized.isEmpty()) graph.store.kvDelete(key) else graph.store.kvPut(key, normalized)
    }
}

/**
 * 群设置 / 群成员页共用的状态与操作控制器。
 * 详情与成员完整视图来自 [GroupAdminApi]；本地群缓存通过现有 `graph.groups` 仓库同步。
 */
class GroupAdminController(
    private val graph: AppGraph,
    val groupId: String,
) {
    private val api = GroupAdminApi(graph)

    var state by mutableStateOf(GroupAdminUiState(loading = true))
        private set

    private var loadGeneration = 0

    suspend fun load(showLoading: Boolean = true) {
        val generation = ++loadGeneration
        if (showLoading) state = state.copy(loading = true, error = null)
        try {
            val detail = api.fetchDetail(groupId)
            val allMembers = api.fetchMembers(groupId)
            if (generation != loadGeneration) return
            state = GroupAdminUiState(
                detail = detail,
                members = allMembers.filter { it.leftAtMs == null },
                loading = false,
                error = null,
            )
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            if (generation != loadGeneration) return
            state = state.copy(loading = false, error = groupErrorMessage(e))
        }
    }

    suspend fun reloadQuietly() {
        load(showLoading = false)
    }

    suspend fun updateGroupAvatar(attachmentId: String): GroupAdminDetail {
        val detail = api.updateGroupDetail(groupId, avatarAttachmentId = attachmentId)
        state = state.copy(detail = detail)
        refreshLocalGroup()
        runCatching { graph.chat.pullConversations() }
        return detail
    }

    suspend fun setName(name: String): Group {
        val updated = graph.groups.updateGroup(groupId, name = name)
            ?: throw ApiException("not_found", "群聊不存在")
        state = state.copy(detail = state.detail?.copy(name = updated.name.ifBlank { name.trim() }))
        return updated
    }

    suspend fun setAnnouncement(announcement: String): Group {
        val updated = graph.groups.updateGroup(groupId, announcement = announcement)
            ?: throw ApiException("not_found", "群聊不存在")
        state = state.copy(
            detail = state.detail?.copy(announcement = updated.announcement.ifBlank { announcement.trim() }),
        )
        return updated
    }

    suspend fun setAdmin(userId: String, makeAdmin: Boolean): GroupAdminMember {
        val updated = api.updateMember(
            groupId = groupId,
            userId = userId,
            role = if (makeAdmin) "admin" else "member",
        )
        replaceMember(updated)
        refreshLocalGroup()
        return updated
    }

    suspend fun updateMemberNickname(userId: String, nickname: String?): GroupAdminMember {
        val updated = api.updateMember(
            groupId = groupId,
            userId = userId,
            groupNickname = nickname?.trim().orEmpty(),
            setGroupNickname = true,
        )
        replaceMember(updated)
        return updated
    }

    suspend fun setMemberMuted(userId: String, untilMs: Long?): GroupAdminMember {
        val updated = api.updateMember(
            groupId = groupId,
            userId = userId,
            mutedUntilMs = untilMs,
            setMutedUntil = true,
        )
        replaceMember(updated)
        runCatching { graph.chat.pullConversations() }
        return updated
    }

    suspend fun removeMember(userId: String) {
        val target = state.members.firstOrNull { it.userId == userId }
        api.removeMember(groupId, userId)
        state = state.copy(
            members = state.members.filterNot { it.userId == userId },
            detail = state.detail?.let { detail ->
                detail.copy(memberCount = (detail.memberCount - if (target != null) 1 else 0).coerceAtLeast(0))
            },
        )
        refreshLocalGroup()
    }

    suspend fun transferOwner(newOwnerId: String) {
        api.updateMember(groupId = groupId, userId = newOwnerId, role = "owner")
        refreshLocalGroup()
        val refreshed = runCatching {
            val detail = api.fetchDetail(groupId)
            val members = api.fetchMembers(groupId).filter { it.leftAtMs == null }
            detail to members
        }.getOrNull()
        if (refreshed != null) {
            state = state.copy(detail = refreshed.first, members = refreshed.second)
        } else {
            val selfId = graph.auth.profile.value.id
            val previous = state.detail
            state = state.copy(
                detail = previous?.copy(
                    ownerId = newOwnerId,
                    myRole = if (selfId.isNotBlank() && selfId != newOwnerId) "admin" else previous.myRole,
                ),
                members = state.members.map { member ->
                    when {
                        member.userId == newOwnerId -> member.copy(role = "owner")
                        member.userId == selfId -> member.copy(role = "admin")
                        else -> member
                    }
                },
            )
        }
    }

    suspend fun leaveGroup() {
        graph.groups.leaveGroup(groupId)
    }

    suspend fun dissolveGroup(): Group? = graph.groups.dissolveGroup(groupId)

    suspend fun appendSystemMessage(text: String) {
        val detailConvId = state.detail?.conversationId
        val conversation = graph.chat.conversations.value.firstOrNull {
            it.groupId == groupId || (!detailConvId.isNullOrBlank() && it.id == detailConvId)
        } ?: return
        runCatching { graph.chat.appendSystemMessage(conversation.id, text) }
    }

    /**
     * 在群资料页发送 @全体成员 提醒（OD-09：仅群主/管理员）。
     * 当前服务端尚无 `mention_all` 字段，先以显式 `mentions`（≤20 个真人成员）实现提醒；
     * 面向真实 @全体 的契约需求见交付报告。
     */
    suspend fun sendMentionAll(input: String): Message {
        val profile = graph.auth.profile.value
        val localGroup = graph.groups.groups.value.firstOrNull { it.id == groupId }
        val detail = state.detail
        val dissolved = detail?.dissolved == true || localGroup?.dissolved == true
        if (dissolved) throw ApiException("group_dissolved", "群聊已解散")
        val role = detail?.myRole ?: localGroup?.myRole
        if (!canMentionAll(role, active = true)) {
            throw ApiException("forbidden", "仅群主或管理员可提醒全体成员")
        }
        val activeMembers = state.members.filter { it.leftAtMs == null }
        val self = activeMembers.firstOrNull { it.userId == profile.id }
        if (self?.isMutedAt(System.currentTimeMillis()) == true) {
            throw ApiException("muted", "你已被禁言")
        }
        val text = buildMentionAllText(input)
        if (text.isBlank()) throw IllegalArgumentException("请输入提醒内容")
        val conversation = graph.chat.ensureConversation(
            kind = ConversationKind.Group,
            groupId = groupId,
            title = localGroup?.name?.ifBlank { null } ?: detail?.name ?: "群聊",
        )
        val sent = graph.chat.sendMessage(
            conversationId = conversation.id,
            senderId = profile.id.ifBlank { ME_ID },
            senderName = profile.nickname.ifBlank { "我" },
            outgoing = true,
            kind = MessageKind.Text,
            text = text,
            mentions = mentionAllTargetIds(activeMembers, profile.id),
        )
        val outcome = withTimeoutOrNull(8_000) {
            graph.chat.messages
                .map { list ->
                    list.firstOrNull {
                        it.id == sent.id || (sent.clientMsgId != null && it.clientMsgId == sent.clientMsgId)
                    }
                }
                .filterNotNull()
                .first { it.status == MessageStatus.Sent || it.status == MessageStatus.Failed }
        }
        if (outcome?.status == MessageStatus.Failed) {
            val error = outcome.errorMessage?.takeIf { it.isNotBlank() } ?: "发送失败，请稍后重试"
            runCatching { graph.chat.recallMessage(outcome.id) }
            val code = if (error.contains("禁言")) "muted" else "send_failed"
            throw ApiException(code, error)
        }
        return outcome ?: sent
    }

    private fun replaceMember(updated: GroupAdminMember) {
        val exists = state.members.any { it.userId == updated.userId }
        state = state.copy(
            members = if (exists) {
                state.members.map { if (it.userId == updated.userId) updated else it }
            } else {
                state.members + updated
            },
        )
    }

    private suspend fun refreshLocalGroup() {
        runCatching { graph.groups.refresh() }
    }
}
