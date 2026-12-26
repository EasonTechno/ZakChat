package com.zakchat.android.data.model

/** ZakChat 客户端领域模型。所有数据均由用户在本机产生或未来由 Rust 服务端同步，不包含任何内置示例数据。 */

const val ME_ID = "me"
const val SYSTEM_ID = "system"

data class UserProfile(
    val id: String = "",
    val nickname: String = "",
    val bio: String = "",
    val avatarPath: String? = null,
    val email: String = "",
    /** 昵称与头像均设置完成；为 true 才允许进入主界面。 */
    val profileCompleted: Boolean = false,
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
) {
    val isImage: Boolean get() = mime.startsWith("image/")
    val isAudio: Boolean get() = mime.startsWith("audio/")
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
    val pinned: Boolean = false,
    val muted: Boolean = false,
    val unreadCount: Int = 0,
    val draft: String = "",
    val lastMessagePreview: String? = null,
    val lastMessageAt: Long = 0L,
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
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
)

data class Contact(
    val id: String,
    val name: String,
    val note: String = "",
    val bio: String = "",
    val avatarPath: String? = null,
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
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
)

data class MomentComment(
    val id: String,
    val authorName: String,
    val text: String,
    val createdAt: Long = 0L,
    val replyToName: String? = null,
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
    val replyStyle: ReplyStyle = ReplyStyle.Balanced,
    val impersonationEnabled: Boolean = false,
    val isCreator: Boolean = true,
    val passcodeSalt: String = "",
    val passcodeHash: String = "",
    val createdAt: Long = 0L,
    val updatedAt: Long = 0L,
)

enum class MemorySource(val label: String, val displayName: String) {
    Manual("manual", "手动"),
    Impersonation("impersonation", "代它说话"),
    Ai("ai", "自动"),
}

data class VirtualMemory(
    val id: String,
    val virtualId: String,
    val content: String,
    val source: MemorySource = MemorySource.Manual,
    val createdAt: Long = 0L,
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
)
