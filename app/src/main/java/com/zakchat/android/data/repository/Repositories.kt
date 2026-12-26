package com.zakchat.android.data.repository

import android.graphics.Bitmap
import android.net.Uri
import com.zakchat.android.data.model.AppSettings
import com.zakchat.android.data.model.Appearance
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.FriendRequest
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.MomentComment
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.data.model.VirtualFriendRequest
import com.zakchat.android.data.model.VirtualLogEntry
import com.zakchat.android.data.model.VirtualLogKind
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.remote.EmailCodeResult
import kotlinx.coroutines.flow.StateFlow
import java.io.File

/** 登录状态：未登录 → 需要补全资料（强制）→ 资料完整可进入主界面。 */
sealed interface AuthState {
    data object LoggedOut : AuthState
    data class NeedsProfile(val profile: UserProfile) : AuthState
    data class Ready(val profile: UserProfile) : AuthState
}

/** 邮箱认证与本机资料。注册/登录/资料更新对接真实 /api/v1/auth 与 /me 契约。 */
interface AuthRepository {
    val profile: StateFlow<UserProfile>
    val state: StateFlow<AuthState>
    suspend fun sendEmailCode(email: String, purpose: String): Result<EmailCodeResult>
    /** 找回密码：优先 /auth/email-code(reset_password)，旧服务端回落 /auth/password/forgot。 */
    suspend fun requestPasswordResetCode(email: String): Result<EmailCodeResult>
    suspend fun resetPassword(email: String, code: String, newPassword: String): Result<Unit>
    suspend fun register(email: String, password: String, code: String = ""): Result<Unit>
    suspend fun login(email: String, password: String): Result<Unit>
    suspend fun logout()
    suspend fun updateProfile(transform: (UserProfile) -> UserProfile): UserProfile
    /** 首次注册 / 老账号补全的强制资料保存；昵称与头像必填，成功后 profileCompleted=true。 */
    suspend fun completeProfile(nickname: String, avatarPath: String, bio: String = ""): Result<UserProfile>
    suspend fun refreshProfile(): Result<Unit>
    /** 本地邮箱语法校验（域名白名单以服务端 email_domain_not_allowed 为准）。 */
    fun validateEmail(email: String): String?
}

/** 会话与消息。本地优先，远端同步接口占位。 */
interface ChatRepository {
    val conversations: StateFlow<List<Conversation>>
    val messages: StateFlow<List<Message>>

    suspend fun ensureConversation(
        kind: ConversationKind,
        peerId: String? = null,
        groupId: String? = null,
        title: String,
        avatarPath: String? = null,
        impersonatorId: String? = null,
    ): Conversation

    suspend fun sendMessage(
        conversationId: String,
        senderId: String,
        senderName: String = "",
        outgoing: Boolean = true,
        kind: MessageKind = MessageKind.Text,
        text: String = "",
        attachments: List<Attachment> = emptyList(),
        replyToId: String? = null,
        autoReply: Boolean = false,
        impersonation: Boolean = false,
        mentions: List<String> = emptyList(),
    ): Message

    suspend fun appendSystemMessage(conversationId: String, text: String): Message
    suspend fun recallMessage(messageId: String)
    suspend fun deleteMessage(messageId: String)
    suspend fun deleteConversation(conversationId: String)
    suspend fun setPinned(conversationId: String, pinned: Boolean)
    suspend fun setMuted(conversationId: String, muted: Boolean)
    suspend fun markRead(conversationId: String)
    suspend fun setDraft(conversationId: String, draft: String)
    suspend fun updateConversationMeta(conversationId: String, title: String? = null, avatarPath: String? = null)
    suspend fun refresh(): Result<Unit>
}

/** 好友与好友申请（本地自动通过策略）。 */
interface ContactRepository {
    val contacts: StateFlow<List<Contact>>
    val requests: StateFlow<List<FriendRequest>>

    suspend fun sendFriendRequest(name: String, note: String = ""): Pair<FriendRequest, Contact?>
    /** 直接加入联系人（用于代替虚拟联系人通过好友申请）。 */
    suspend fun ensureContact(name: String, note: String = ""): Contact
    suspend fun removeContact(contactId: String)
    suspend fun updateContact(
        contactId: String,
        name: String? = null,
        note: String? = null,
        bio: String? = null,
        avatarPath: String? = null,
    ): Contact?
    suspend fun refresh(): Result<Unit>
}

/** 群聊。 */
interface GroupRepository {
    val groups: StateFlow<List<Group>>
    suspend fun createGroup(name: String, announcement: String, memberIds: List<String>): Group
    suspend fun updateGroup(groupId: String, name: String? = null, announcement: String? = null): Group?
    suspend fun addMembers(groupId: String, memberIds: List<String>)
    suspend fun removeMember(groupId: String, memberId: String)
    suspend fun setAdmin(groupId: String, memberId: String, isAdmin: Boolean): Group?
    suspend fun transferOwner(groupId: String, newOwnerId: String): Group?
    suspend fun leaveGroup(groupId: String)
    suspend fun dissolveGroup(groupId: String): Group?
    suspend fun refresh(): Result<Unit>
}

/** 虚拟联系人视角（代发 / 好友管理）：好友列表、好友申请与按虚拟联系人身份执行的好友接口。 */
interface VirtualSocialRepository {
    val requests: StateFlow<List<VirtualFriendRequest>>
    fun friendsOf(virtualId: String): List<VirtualFriend>
    suspend fun refreshFriends(virtualId: String): Result<List<VirtualFriend>>
    fun requestsFor(virtualId: String): List<VirtualFriendRequest>
    suspend fun refreshRequests(virtualId: String): Result<Unit>
    suspend fun sendRequest(virtualId: String, name: String, note: String = ""): Result<VirtualFriendRequest>
    suspend fun respondRequest(requestId: String, accept: Boolean): Result<Unit>
}

/** 朋友圈。 */
interface MomentRepository {
    val moments: StateFlow<List<Moment>>
    suspend fun publish(text: String, images: List<Attachment>, location: String?): Moment
    suspend fun toggleLike(momentId: String)
    suspend fun addComment(momentId: String, text: String, replyToName: String? = null): MomentComment?
    suspend fun deleteComment(momentId: String, commentId: String)
    suspend fun deleteMoment(momentId: String)
    suspend fun refresh(): Result<Unit>
}

/** 虚拟联系人、记忆与日志。 */
interface VirtualContactRepository {
    val virtualContacts: StateFlow<List<VirtualContact>>
    val memories: StateFlow<List<VirtualMemory>>
    val logs: StateFlow<List<VirtualLogEntry>>

    suspend fun create(
        name: String,
        avatarPath: String?,
        bio: String,
        persona: String,
        autoReply: Boolean,
        allowTools: Boolean,
        replyStyle: ReplyStyle,
        impersonationEnabled: Boolean = false,
        note: String = "",
        passcodeSalt: String = "",
        passcodeHash: String = "",
    ): VirtualContact

    suspend fun update(contact: VirtualContact): VirtualContact?
    suspend fun delete(virtualId: String)
    suspend fun addMemory(virtualId: String, content: String, source: MemorySource = MemorySource.Manual): VirtualMemory
    suspend fun deleteMemory(memoryId: String)
    suspend fun appendLog(virtualId: String, kind: VirtualLogKind, message: String)
    suspend fun clearLogs(virtualId: String)
    fun memoriesFor(virtualId: String, source: MemorySource? = null): List<VirtualMemory>
    fun logsFor(virtualId: String): List<VirtualLogEntry>
    suspend fun refresh(): Result<Unit>
}

/** 本机媒体文件：导入、编辑导出、缓存统计与清理。 */
interface MediaRepository {
    val revision: StateFlow<Int>
    fun decodeBitmap(pathOrUri: String, maxSize: Int = 1600): Bitmap?
    suspend fun importImage(uri: Uri, maxDimension: Int = 2048): Attachment?
    suspend fun importFile(uri: Uri, displayName: String? = null): Attachment?
    suspend fun saveEditedBitmap(bitmap: Bitmap, namePrefix: String = "edited"): Attachment
    fun createCameraOutputUri(): Uri
    fun createAudioTempFile(): File
    suspend fun saveAudio(tempFile: File, durationMs: Long): Attachment?
    suspend fun mediaDirSizeBytes(): Long
    suspend fun cacheSizeBytes(): Long
    suspend fun clearCaches()
    suspend fun deleteFile(path: String)
    fun attachmentFromExistingFile(file: File, mime: String = "image/jpeg"): Attachment?
}

/** 应用设置（外观、通知、远端地址）。 */
interface SettingsRepository {
    val settings: StateFlow<AppSettings>
    fun setAppearance(value: Appearance)
    fun setNotifyMessages(value: Boolean)
    fun setNotifySound(value: Boolean)
    fun setNotifyVibrate(value: Boolean)
    fun setGroupDnd(value: Boolean)
    fun setApiBaseUrl(value: String)
    fun setSeedColor(argb: Long)
    fun setLiquidGlass(enabled: Boolean)
    fun setMomentsCover(path: String?)
    fun setGuideSeen(seen: Boolean)
}
