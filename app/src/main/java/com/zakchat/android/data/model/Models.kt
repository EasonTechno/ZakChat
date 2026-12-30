package com.zakchat.android.data.model

/** ZakChat 客户端领域模型。所有数据均由用户在本机产生或由 Rust 服务端同步，不包含任何内置示例数据。 */

const val ME_ID = "me"
const val SYSTEM_ID = "system"

data class UserProfile(
    val id: String = "",
    val zakId: String = "",
    val nickname: String = "",
    val bio: String = "",
    val avatarPath: String? = null,
    val isElite: Boolean = false,
    val unreadTotal: Int = 0,
    val email: String = "",
    /** 昵称与头像均设置完成；为 true 才允许进入主界面。 */
    val profileCompleted: Boolean = false,
)

data class ImCredentials(
    val imUserId: String = "",
    val token: String = "",
    val host: String = "",
    val tcpPort: Int = 8901,
    val useTls: Boolean = false,
    val expiresAt: Long = 0L,
)

enum class Appearance(val label: String) {
    System("跟随系统"),
    Light("浅色"),
    Dark("深色"),
}

data class AppSettings(
    val appearance: Appearance = Appearance.System,
    val notifyMessages: Boolean = true,
    val notifySound: Boolean = true,
    val notifyVibrate: Boolean = true,
    val groupDnd: Boolean = false,
    val apiBaseUrl: String = "",
    val seedColorArgb: Long = 0xFF2B6A5AL,
    val liquidGlass: Boolean = true,
    val momentsCoverPath: String? = null,
    val guideSeen: Boolean = false,
    /** mochi iOS 配色（iOS 26.5 系统语义色 / 控件配色 / iOS 材质）；默认开启。 */
    val iosTheme: Boolean = true,
)

data class Attachment(
    val id: String,
    val path: String,
    val name: String = "",
    val mime: String = "image/jpeg",
    val width: Int = 0,
    val height: Int = 0,
    val durationMs: Long = 0L,
    val sizeBytes: Long = 0L,
    /** 远端媒体附件 id（上传完成后回填；重试发送时复用，避免重复上传）。 */
    val remoteId: String? = null,
    /** 远端访问地址（优先稳定地址，否则短时签名地址）。 */
    val remoteUrl: String? = null,
    /** 服务端提供的稳定访问地址（若存在则优先于短时签名 url）。 */
    val stableUrl: String? = null,
) {
    val isImage: Boolean get() = mime.startsWith("image/")
    val isAudio: Boolean get() = mime.startsWith("audio/")
    val isRemoteOnly: Boolean get() = remoteUrl != null && remoteId != null && path.isBlank()
}

enum class ConversationKind { Direct, Virtual, Group }

data class Conversation(
    val id: String,
    val kind: ConversationKind,
    val peerId: String? = null,
    val groupId: String? = null,
    val title: String = "",
    val avatarPath: String? = null,
    /** 非空表示这是「以该虚拟联系人视角」的代发会话（消息以虚拟联系人身份落库）。 */
    val impersonatorId: String? = null,
    /** 代发会话对应的服务端会话 ID（POV 接口返回）；用于拉取消息与服务端代发。 */
    val povServerId: String? = null,
    val pinned: Boolean = false,
    val muted: Boolean = false,
    val unreadCount: Int = 0,
    val draft: String = "",
    val lastMessagePreview: String? = null,
    val lastMessageAt: Long = 0L,
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
    val lastSeq: Long = 0L,
    val clearedBeforeSeq: Long = 0L,
    val canSend: Boolean = true,
    val peerIsVirtual: Boolean = false,
)

enum class MessageKind { Text, Image, File, Voice, System }

enum class MessageStatus { Sending, Sent, Delivered, Read, Failed }

data class Message(
    val id: String,
    val conversationId: String,
    val senderId: String,
    val senderName: String = "",
    val outgoing: Boolean = false,
    val kind: MessageKind = MessageKind.Text,
    val text: String = "",
    val attachments: List<Attachment> = emptyList(),
    val replyToId: String? = null,
    val replySender: String? = null,
    val replyPreview: String? = null,
    val createdAt: Long = 0L,
    val status: MessageStatus = MessageStatus.Sent,
    val autoReply: Boolean = false,
    val impersonation: Boolean = false,
    val mentions: List<String> = emptyList(),
    /** 服务端会话内单调递增序号（本地乐观消息为 0）。 */
    val seq: Long = 0L,
    /** 幂等键：本地乐观消息与服务端消息共享同一个 client_msg_id。 */
    val clientMsgId: String? = null,
    /** 发送失败原因（面向用户的中文提示）。 */
    val errorMessage: String? = null,
    /** 失败后是否可自动/手动重试（网络/5xx 可重试；业务 4xx 不可重试）。 */
    val retryable: Boolean = true,
    /** user / impersonation / ai / system。 */
    val source: String = "user",
    /** 服务端已撤回/删除（tombstone）。 */
    val deleted: Boolean = false,
    /** 墓碑类型：recall=限时撤回；delete=发送者/群主或管理员删除。 */
    val deleteKind: String? = null,
    /** 执行撤回/删除的用户 id。 */
    val deletedBy: String? = null,
) {
    val isLocalPending: Boolean get() = id.startsWith("local-")
}

data class Contact(
    val id: String,
    val name: String,
    val note: String = "",
    val bio: String = "",
    val avatarPath: String? = null,
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
    val zakId: String = "",
    val isVirtual: Boolean = false,
)

enum class FriendRequestStatus(val label: String) {
    Pending("等待通过"),
    Accepted("已通过"),
    Rejected("已拒绝"),
}

data class FriendRequest(
    val id: String,
    val name: String,
    val note: String = "",
    val status: FriendRequestStatus = FriendRequestStatus.Accepted,
    val autoApproved: Boolean = false,
    val contactId: String? = null,
    val createdAt: Long = 0L,
    val outgoing: Boolean = false,
    val userId: String? = null,
    val avatarUrl: String? = null,
)

data class GroupMemberInfo(
    val id: String,
    val name: String,
    val avatarUrl: String? = null,
    val isVirtual: Boolean = false,
    val role: String = "member",
)

data class Group(
    val id: String,
    val name: String,
    val announcement: String = "",
    val memberIds: List<String> = emptyList(),
    val ownerId: String = ME_ID,
    /** 被群主设为管理员的成员 id（owner 权限最高，不在此列）。 */
    val adminIds: List<String> = emptyList(),
    val dissolved: Boolean = false,
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
    val conversationId: String = "",
    val memberProfiles: List<GroupMemberInfo> = emptyList(),
    val myRole: String = "owner",
)

data class MomentComment(
    val id: String,
    val authorName: String,
    val text: String,
    val createdAt: Long = 0L,
    val replyToName: String? = null,
    val authorId: String = "",
    val replyToId: String? = null,
    val authorAvatarPath: String? = null,
)

data class Moment(
    val id: String,
    val authorId: String = ME_ID,
    val authorName: String = "",
    val authorAvatarPath: String? = null,
    val text: String = "",
    val images: List<Attachment> = emptyList(),
    val location: String? = null,
    val createdAt: Long = 0L,
    val likedByMe: Boolean = false,
    val likeCount: Int = 0,
    val comments: List<MomentComment> = emptyList(),
    val visibility: String = "friends",
    val commentCount: Int = 0,
    val isMine: Boolean = false,
)

enum class ReplyStyle(val label: String, val hint: String) {
    Concise("简洁", "回复简短，只给结论"),
    Balanced("平衡", "自然对话，兼顾重点与细节"),
    Detailed("详尽", "分点说明，补充背景与建议"),
}

data class VirtualContact(
    val id: String,
    val name: String,
    val avatarPath: String? = null,
    val note: String = "",
    val bio: String = "",
    val persona: String = "",
    val autoReply: Boolean = true,
    val allowTools: Boolean = false,
    /** 默认策略：自动通过好友申请（默认关闭，需创建者审批）。 */
    val autoAcceptFriends: Boolean = false,
    val replyStyle: ReplyStyle = ReplyStyle.Balanced,
    val impersonationEnabled: Boolean = false,
    val isCreator: Boolean = true,
    val passcodeSalt: String = "",
    val passcodeHash: String = "",
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
    val zakId: String = "",
    val ownerId: String? = null,
    val distilledPersona: String = "",
    val tagline: String = "",
    val greeting: String = "",
    val groupReplyMode: String = "mention_only",
    val distilling: Boolean = false,
    val isDeleted: Boolean = false,
    /** 服务端返回的结构化七维人格（仅创建者；旧纯文本/未蒸馏为 null）。 */
    val distilledPersonaData: PersonaView? = null,
)

enum class MemorySource(val label: String, val displayName: String) {
    Manual("manual", "手动"),
    Impersonation("impersonation", "代发"),
    Ai("ai", "AI 生成");

    companion object {
        fun fromLabel(label: String?): MemorySource = when (label?.trim()?.lowercase()) {
            "impersonation", "impersonate" -> Impersonation
            "ai", "auto", "assistant" -> Ai
            else -> Manual
        }
    }
}

data class VirtualMemory(
    val id: String,
    val virtualId: String,
    val content: String,
    val source: MemorySource = MemorySource.Manual,
    val createdAt: Long = 0L,
    val importance: Int = 3,
)

enum class VirtualLogKind(val label: String) {
    Info("信息"),
    Message("消息"),
    Policy("策略"),
    Memory("记忆"),
    AutoReply("自动回复"),
    Impersonation("代它说话"),
    Sandbox("沙箱"),
    Error("错误"),
}

data class VirtualLogEntry(
    val id: String,
    val virtualId: String,
    val kind: VirtualLogKind,
    val message: String,
    val createdAt: Long = 0L,
)

// ---------------------------------------------------------------- 服务端策略 / 运行 / 沙箱

data class PolicyValues(
    val autoReply: Boolean = true,
    val allowTools: Boolean = false,
    val autoAcceptFriends: Boolean = false,
)

data class FriendPolicy(
    val friendId: String,
    val friendName: String,
    val friendAvatarUrl: String? = null,
    val autoReply: Boolean? = null,
    val allowTools: Boolean? = null,
    val effectiveAutoReply: Boolean = true,
    val effectiveAllowTools: Boolean = false,
    val updatedAt: Long = 0L,
)

data class VirtualPolicies(
    val contactId: String,
    val default: PolicyValues = PolicyValues(),
    val overrides: List<FriendPolicy> = emptyList(),
)

enum class DistillationStatus { Pending, Running, Succeeded, Failed }

/** immortal-skill 七维人格（每维 0..1，越高该特质越强）。 */
data class PersonaDims(
    val closeness: Float = 0f,
    val initiative: Float = 0f,
    val stability: Float = 0f,
    val expressiveness: Float = 0f,
    val humor: Float = 0f,
    val boundaries: Float = 0f,
    val routine: Float = 0f,
) {
    val entries: List<Pair<String, Float>>
        get() = listOf(
            "closeness" to closeness,
            "initiative" to initiative,
            "stability" to stability,
            "expressiveness" to expressiveness,
            "humor" to humor,
            "boundaries" to boundaries,
            "routine" to routine,
        )
}

data class PersonaView(
    val name: String = "",
    val tone: String = "",
    val rhythm: String = "",
    val catchphrases: List<String> = emptyList(),
    val summary: String = "",
    val topics: List<String> = emptyList(),
    val quirks: List<String> = emptyList(),
    val dims: PersonaDims = PersonaDims(),
    val dimLabels: Map<String, String> = emptyMap(),
    val sourceVersion: String = "",
)

data class Distillation(
    val id: String,
    val contactId: String,
    val mode: String = "preview",
    val status: DistillationStatus = DistillationStatus.Pending,
    val messageCount: Int = 0,
    val resultPersona: String? = null,
    val errorCode: String? = null,
    val appliedAt: Long? = null,
    val createdAt: Long = 0L,
    val finishedAt: Long? = null,
    val triggerSource: String = "manual",
    val persona: PersonaView? = null,
    val provider: String? = null,
    val model: String? = null,
    val attemptCount: Int = 0,
) {
    val statusLabel: String
        get() = when (status) {
            DistillationStatus.Pending -> "排队中"
            DistillationStatus.Running -> "运行中"
            DistillationStatus.Succeeded -> "已完成"
            DistillationStatus.Failed -> "失败"
        }
}

data class VcRun(
    val id: String,
    val contactId: String,
    val conversationId: String = "",
    val status: String = "pending",
    val allowToolsSnapshot: Boolean = false,
    val autoReplySnapshot: Boolean = true,
    val model: String? = null,
    val promptTokens: Int = 0,
    val completionTokens: Int = 0,
    val outputMessageId: String? = null,
    val errorCode: String? = null,
    val errorMessage: String? = null,
    val createdAt: Long = 0L,
    val finishedAt: Long? = null,
    val triggerMessageIds: List<String> = emptyList(),
)

data class VcRunEvent(
    val runId: String,
    val seq: Int,
    val kind: String,
    val payloadJson: String = "{}",
    val createdAt: Long = 0L,
)

data class SandboxStatus(
    val contactId: String,
    val sessionId: String? = null,
    val containerName: String = "",
    val image: String? = null,
    val status: String = "not_created",
    val stopReason: String? = null,
    val startedAt: Long? = null,
    val lastActiveAt: Long? = null,
    val stoppedAt: Long? = null,
    val idleTimeoutSeconds: Long = 900,
) {
    val statusLabel: String
        get() = when (status) {
            "not_created" -> "未创建"
            "starting" -> "启动中"
            "running" -> "运行中"
            "stopped" -> "已停止"
            "failed" -> "失败"
            "removed" -> "已移除"
            else -> status
        }
}

data class SandboxLog(
    val id: Long,
    val contactId: String,
    val sessionId: String? = null,
    val runId: String? = null,
    val stream: String = "stdout",
    val content: String = "",
    val exitCode: Int? = null,
    val createdAt: Long = 0L,
)

data class SandboxExecResult(
    val execId: String,
    val sessionId: String,
    val exitCode: Int,
    val timedOut: Boolean = false,
    val durationMs: Long = 0L,
    val stdout: String = "",
    val stderr: String = "",
    val truncated: Boolean = false,
)

// ---------------------------------------------------------------- 远端传输辅助模型

data class UploadHeader(val name: String, val value: String)

data class UploadSlot(
    val attachmentId: String,
    val uploadUrl: String,
    val method: String = "PUT",
    val headers: List<UploadHeader> = emptyList(),
    val expiresAt: Long = 0L,
)

data class RemoteAttachment(
    val id: String,
    val purpose: String = "",
    val filename: String = "",
    val mimeType: String = "application/octet-stream",
    val sizeBytes: Long = 0L,
    val width: Int? = null,
    val height: Int? = null,
    val status: String = "",
    val url: String? = null,
)

data class RemoteUserSummary(
    val id: String,
    val zakId: String = "",
    val displayName: String = "",
    val avatarUrl: String? = null,
    val bio: String = "",
    val isVirtual: Boolean = false,
    val deletedAt: Long? = null,
)

data class RemoteUser(
    val summary: RemoteUserSummary,
    val isElite: Boolean = false,
    val relationship: String = "none",
    val createdAt: Long = 0L,
    val email: String? = null,
    val profileCompleted: Boolean = false,
)

data class Friendship(
    val id: String,
    val status: String = "pending",
    val autoAccepted: Boolean = false,
    val requester: RemoteUserSummary,
    val addressee: RemoteUserSummary,
    val message: String? = null,
    val createdAt: Long = 0L,
    val respondedAt: Long? = null,
) {
    fun other(myId: String): RemoteUserSummary = if (requester.id == myId) addressee else requester
    fun isOutgoing(myId: String): Boolean = requester.id == myId
}

data class FriendItem(
    val user: RemoteUserSummary,
    val isVirtual: Boolean = false,
    val friendSince: Long = 0L,
)

data class AuthSession(
    val accessToken: String,
    val refreshToken: String,
    val expiresIn: Long,
    val refreshExpiresIn: Long,
    val user: RemoteUser,
    val im: ImCredentials,
    val deviceId: String,
)

/** POST /api/v1/auth/email-code 响应：{sent, expires_in, resend_after}。 */
data class EmailCodeResult(
    val sent: Boolean = true,
    val expiresIn: Int = 600,
    val resendAfter: Int = 60,
)

data class MessagePage(
    val items: List<Message>,
    val nextBeforeSeq: Long? = null,
    val nextAfterSeq: Long? = null,
    val hasMore: Boolean = false,
)

data class SyncEventItem(
    val id: Long,
    val kind: String,
    val entityType: String = "",
    val entityId: String? = null,
    val conversationId: String? = null,
    val payloadJson: String = "{}",
    val createdAt: Long = 0L,
)

data class SyncEventsPage(
    val items: List<SyncEventItem>,
    val nextCursor: Long,
    val hasMore: Boolean = false,
)

data class BootstrapSnapshot(
    val cursor: Long,
    val me: UserProfile,
    val devicesJson: String = "[]",
    val friends: List<FriendItem>,
    val conversations: List<Conversation>,
    val ownedVirtualContacts: List<VirtualContact>,
    val serverTime: Long = 0L,
)

data class MomentMediaInput(
    val attachmentId: String,
    val width: Int? = null,
    val height: Int? = null,
)

data class MomentLikeResult(
    val momentId: String,
    val likedByMe: Boolean,
    val likeCount: Int,
)

/** 虚拟联系人视角下的好友（用于代发模式的聊天列表 / 好友管理）。 */
data class VirtualFriend(
    val id: String,
    val name: String,
    val avatarPath: String? = null,
    val subtitle: String = "",
    val isVirtual: Boolean = false,
)

enum class VirtualRequestDirection { Incoming, Outgoing }

/** 以虚拟联系人身份收到 / 发出的好友申请（服务端按虚拟联系人身份执行；本地离线时作为缓存）。 */
data class VirtualFriendRequest(
    val id: String,
    val virtualId: String,
    val name: String,
    val note: String = "",
    val direction: VirtualRequestDirection = VirtualRequestDirection.Incoming,
    val status: FriendRequestStatus = FriendRequestStatus.Pending,
    val createdAt: Long = 0L,
    val avatarUrl: String? = null,
)

// ---------------------------------------------------------------- BYOK AI

data class AiConfig(
    val configured: Boolean = false,
    val provider: String? = null,
    val baseUrl: String? = null,
    val model: String? = null,
    val hasKey: Boolean = false,
    val apiKeyLast4: String? = null,
    val updatedAt: Long? = null,
)

data class AiConfigTestResult(
    val ok: Boolean = false,
    val provider: String? = null,
    val model: String? = null,
    val latencyMs: Long? = null,
    val code: String? = null,
    val message: String? = null,
)

data class AiSuggestionItem(
    val title: String = "",
    val detail: String = "",
    val action: String? = null,
)

data class AiSuggestionAction(
    val label: String = "",
    val route: String? = null,
)

data class AiSuggestionCard(
    val id: String = "",
    val title: String = "",
    val body: String = "",
    val icon: String? = null,
    val accent: String? = null,
    val action: AiSuggestionAction? = null,
    val createdAt: Long = 0L,
)

data class AiSuggestionsResult(
    val status: String = "ai_not_configured",
    val degraded: Boolean = true,
    val items: List<AiSuggestionItem> = emptyList(),
    val cards: List<AiSuggestionCard> = emptyList(),
    val generatedAt: Long = 0L,
    val cached: Boolean = false,
    val replacedCardId: String? = null,
    val errorCode: String? = null,
    val message: String? = null,
)

// ---------------------------------------------------------------- 应用内更新

data class AppReleaseInfo(
    val versionName: String = "",
    val versionCode: Int = 0,
    val apkUrl: String = "",
    val sha256: String = "",
    val size: Long = 0L,
    val notes: String = "",
    val publishedAt: Long = 0L,
)
