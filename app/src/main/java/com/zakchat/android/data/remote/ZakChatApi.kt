package com.zakchat.android.data.remote

import com.zakchat.android.data.model.AiConfig
import com.zakchat.android.data.model.AiConfigTestResult
import com.zakchat.android.data.model.AiSuggestionsResult
import com.zakchat.android.data.model.AppReleaseInfo
import com.zakchat.android.data.model.AuthSession
import com.zakchat.android.data.model.BootstrapSnapshot
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.Distillation
import com.zakchat.android.data.model.EmailCodeResult
import com.zakchat.android.data.model.FriendItem
import com.zakchat.android.data.model.Friendship
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.GroupMemberInfo
import com.zakchat.android.data.model.ImCredentials
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessagePage
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.MomentComment
import com.zakchat.android.data.model.MomentLikeResult
import com.zakchat.android.data.model.MomentMediaInput
import com.zakchat.android.data.model.PolicyValues
import com.zakchat.android.data.model.RemoteAttachment
import com.zakchat.android.data.model.RemoteUser
import com.zakchat.android.data.model.SandboxExecResult
import com.zakchat.android.data.model.SandboxLog
import com.zakchat.android.data.model.SandboxStatus
import com.zakchat.android.data.model.SyncEventsPage
import com.zakchat.android.data.model.UploadHeader
import com.zakchat.android.data.model.UploadSlot
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VcRun
import com.zakchat.android.data.model.VcRunEvent
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualFriend
import com.zakchat.android.data.model.VirtualFriendRequest
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.model.VirtualPolicies
import org.json.JSONObject

/**
 * 统一 API 错误（对应服务端 ErrorEnvelope `{"error":{code,message,details,request_id}}`）。
 * `httpStatus == 0` 表示网络层失败（连接失败/超时）。
 */
class ApiException(
    val code: String,
    override val message: String,
    val httpStatus: Int = 0,
    val details: JSONObject? = null,
    val requestId: String? = null,
    val retryable: Boolean = httpStatus == 0 || httpStatus >= 500,
) : Exception(message) {
    val isNetwork: Boolean get() = httpStatus == 0

    /** 兼容 r4 UI 使用的错误状态字段命名。 */
    val status: Int get() = httpStatus

    /** 按错误码映射面向用户的中文提示（不直接展示服务端 message）。 */
    fun userMessage(): String {
        if (isNetwork) return neutralizeCopy(message.orEmpty().ifBlank { "无法连接服务端，请检查网络与服务端地址" })
        val mapped = when (code) {
            "invalid_credentials" -> "账号或密码错误"
            "virtual_login_forbidden" -> "该账号不能登录"
            "account_disabled" -> "账号已注销或停用"
            "unauthorized", "token_expired" -> "登录已过期，请重新登录"
            "refresh_token_invalid", "refresh_token_reused" -> "登录已失效，请重新登录"
            "username_taken" -> "用户名已被占用"
            "email_taken" -> "该邮箱已注册，请直接登录"
            "email_domain_not_allowed" -> "仅支持主流邮箱域名（qq.com、163.com、gmail.com、outlook.com 等）"
            "code_required" -> "请输入邮箱验证码"
            "code_invalid" -> "验证码不正确，请重新输入"
            "code_expired" -> "验证码已过期，请重新获取"
            "code_too_many_attempts" -> "验证码尝试次数过多，请稍后重新获取"
            "mail_disabled" -> "服务端未启用邮箱验证码服务（mail_disabled）"
            "mail_not_configured" -> "服务端邮件服务未配置（mail_not_configured）"
            "mail_send_failed" -> "验证码邮件发送失败，请稍后重试"
            "zak_id_taken", "rain_id_taken" -> "ZakID 已被占用"
            "not_virtual_owner" -> "只有创建者可以管理该联系人"
            "not_found" -> "未找到对应的用户或内容"
            "already_friends" -> "对方已经在好友列表中"
            "friend_request_exists" -> "好友申请已发送，等待对方通过"
            "friend_required" -> "需要先成为好友才能操作"
            "virtual_contact_deleted" -> "该联系人已注销"
            "group_dissolved" -> "群聊已解散"
            "not_group_member" -> "你不在该群聊中"
            "not_in_conversation" -> "你不在该会话中"
            "group_full" -> "群成员数量已达上限"
            "owner_must_transfer" -> "群主需先转让群聊"
            "muted" -> "你已被禁言"
            "cursor_expired" -> "同步游标已过期"
            "payload_too_large" -> "文件过大，无法上传"
            "too_many_attachments" -> "附件数量超过上限"
            "rate_limited" -> {
                val retry = details?.optLong("retry_after", 0L) ?: 0L
                if (retry > 0) "操作过于频繁，请 $retry 秒后重试" else "操作过于频繁，请稍后再试"
            }
            "quota_exceeded" -> "配额已用尽，请稍后再试"
            "sandbox_unavailable" -> "服务端沙箱运行时不可用（sandbox_unavailable）"
            "service_unavailable", "timeout" -> "服务暂时不可用，请稍后重试"
            "forbidden" -> "没有权限执行该操作"
            "conflict" -> "操作冲突，请刷新后重试"
            "validation_error" -> validationMessage()
            "internal_error" -> "服务端内部错误，请稍后重试"
            "bad_request" -> if (message.contains("deserialize", ignoreCase = true) || message.equals("HTTP $httpStatus", ignoreCase = true)) {
                "请求参数格式有误，请检查后重试"
            } else {
                message.trim().takeIf { it.isNotBlank() && !it.equals("HTTP $httpStatus", ignoreCase = true) }
                    ?: "请求参数格式有误，请检查后重试"
            }
            "tool_not_allowed" -> "该工具调用未被允许"
            "distillation_not_ready" -> "蒸馏任务尚未完成"
            "run_not_finished" -> "运行尚未结束"
            "file_missing" -> "本地文件不存在，无法上传"
            "ai_not_configured" -> "尚未保存 AI 配置，请先保存后再测试连接"
            "ai_config_secret_not_configured" -> "服务端未配置 AI 密钥存储，暂无法保存或读取 API Key"
            "ai_config_unreadable", "ai_config_invalid" -> "AI 配置不可用，请重新填写并保存"
            "llm_auth_failed", "invalid_api_key", "provider_http_401", "provider_http_403" -> "API Key 无效或无权限，请检查 Key 是否正确"
            "provider_http_400" -> "模型服务拒绝了请求（HTTP 400），请检查模型名称与 Base URL"
            "provider_http_404" -> "模型或接口不存在（HTTP 404），请检查模型名称与 Base URL"
            "provider_http_429", "llm_rate_limited" -> "模型请求过于频繁，请稍后重试"
            "provider_http_error" -> "模型服务返回错误，请检查 Base URL、模型名称与 API Key"
            "llm_timeout", "network_timeout" -> "模型响应超时，请稍后重试"
            "llm_network", "provider_unreachable" -> "无法连接到模型服务，请检查 Base URL 或网络"
            "llm_error" -> "模型调用失败，请检查模型名称、Base URL 与 API Key"
            "invalid_output" -> "模型输出无法解析，请重试"
            "upload_failed" -> "文件上传失败，请重试"
            "delete_not_supported" -> "服务端暂不支持删除消息"
            else -> {
                val raw = message.trim()
                if (raw.isBlank() || raw.equals("HTTP $httpStatus", ignoreCase = true)) {
                    "请求失败（HTTP $httpStatus），请稍后重试"
                } else {
                    raw
                }
            }
        }
        return neutralizeCopy(mapped)
    }

    private fun neutralizeCopy(text: String): String = text
        .replace("虚拟联系人", "联系人")
        .replace("AI 联系人", "联系人")
        .replace("虚拟", "")
        .replace("机器人", "助手")
        .replace("代它说话", "发送")
        .replace("代发", "发送")

    private fun validationMessage(): String {
        val reason = details?.optString("reason", "").orEmpty()
        if (reason == "insufficient_impersonation_samples") {
            return "样本少于 3 条，无法进行人格蒸馏"
        }
        val field = details?.optString("field", "").orEmpty()
        return when (field) {
            "email" -> "请输入有效的邮箱地址"
            "code" -> "请输入 6 位邮箱验证码"
            "purpose" -> "验证码用途无效"
            "new_password" -> "新密码长度需为 8–72 位"
            "username" -> "用户名需为 3–32 位小写字母、数字或下划线"
            "password" -> "密码长度需为 8–72 位"
            "display_name" -> "昵称长度需为 1–32 字"
            "persona" -> "人格描述需为 1–8000 字"
            "bio" -> "简介不能超过 200 字"
            "avatar_url" -> "头像地址无效或与附件同时提供"
            "content" -> "内容长度或格式不符合要求"
            "command" -> "命令不符合要求"
            "provider" -> "AI 服务商无效"
            "model" -> "请填写模型名称（1–128 字符）"
            "base_url" -> "请填写有效的 Base URL"
            "api_key" -> "请填写 API Key（3–512 字符）"
            "force" -> "参数无效"
            else -> "输入内容不符合要求"
        }
    }
}

/** 面向 Rust 服务端 `docs/openapi.yaml` 的完整 REST 客户端（snake_case JSON，/api/v1 前缀）。 */
interface ZakChatApi {
    val baseUrl: String

    /** GET /healthz（服务端健康检查，非 /api/v1 前缀）。 */
    suspend fun health(): Result<Unit>

    // ---------------------------------------------------------------- 认证
    /** POST /api/v1/auth/email-code：发送邮箱验证码（purpose = register | reset_password）。 */
    suspend fun requestEmailCode(email: String, purpose: String): EmailCodeResult
    suspend fun register(email: String, password: String, displayName: String?, deviceId: String, code: String? = null): AuthSession
    suspend fun login(identifier: String, password: String, deviceId: String): AuthSession
    suspend fun refresh(refreshToken: String, deviceId: String): AuthSession
    suspend fun logout(refreshToken: String?)
    /** POST /api/v1/auth/password/forgot：发送找回密码验证码（不回显账号是否存在）。 */
    suspend fun forgotPassword(email: String)
    /** POST /api/v1/auth/password/reset：使用验证码重设密码。 */
    suspend fun resetPassword(email: String, code: String, newPassword: String)
    suspend fun imToken(): ImCredentials

    // ---------------------------------------------------------------- 当前用户 / 用户查询
    suspend fun fetchMe(): UserProfile
    suspend fun updateMe(displayName: String?, bio: String?, avatarAttachmentId: String?): UserProfile
    suspend fun updateMeAvatarUrl(avatarUrl: String?): UserProfile
    suspend fun searchUsers(q: String): List<RemoteUser>
    suspend fun fetchUserByZakId(zakId: String): RemoteUser
    suspend fun fetchUser(userId: String): RemoteUser

    // ---------------------------------------------------------------- 好友
    suspend fun createFriendRequest(userId: String?, zakId: String?, message: String?): Friendship
    suspend fun fetchFriendRequests(direction: String, status: String): List<Friendship>
    suspend fun acceptFriendRequest(requestId: String): Friendship
    suspend fun rejectFriendRequest(requestId: String): Friendship
    suspend fun fetchFriends(): List<FriendItem>
    suspend fun deleteFriend(userId: String)

    // ---------------------------------------------------------------- 会话与消息
    suspend fun fetchConversations(): List<Conversation>
    suspend fun createDirectConversation(peerUserId: String): Conversation
    suspend fun getConversation(conversationId: String): Conversation
    suspend fun updateConversation(conversationId: String, isPinned: Boolean?, isMuted: Boolean?): Conversation
    suspend fun markRead(conversationId: String, seq: Long)
    suspend fun clearConversation(conversationId: String): Conversation
    suspend fun fetchMessages(conversationId: String, beforeSeq: Long? = null, afterSeq: Long? = null, limit: Int = 50): MessagePage
    suspend fun sendMessage(
        conversationId: String,
        clientMsgId: String,
        contentType: String,
        content: String?,
        attachmentIds: List<String>,
        replyToMessageId: String?,
        mentions: List<String>,
    ): Message
    suspend fun recallMessage(conversationId: String, messageId: String): Message
    /** 删除消息（服务端删除接口，失败由调用方决定是否回退撤回）。 */
    suspend fun deleteMessage(conversationId: String, messageId: String): Message?

    // ---------------------------------------------------------------- 同步
    suspend fun bootstrap(): BootstrapSnapshot
    suspend fun syncEvents(cursor: Long, limit: Int = 200): SyncEventsPage

    // ---------------------------------------------------------------- 群
    suspend fun createGroup(name: String, memberIds: List<String>, avatarAttachmentId: String? = null): Group
    suspend fun fetchGroups(): List<Group>
    suspend fun fetchGroup(groupId: String): Group
    suspend fun updateGroup(groupId: String, name: String? = null, announcement: String? = null): Group
    suspend fun deleteGroup(groupId: String)
    suspend fun fetchGroupMembers(groupId: String): List<GroupMemberInfo>
    suspend fun addGroupMembers(groupId: String, userIds: List<String>)
    suspend fun removeGroupMember(groupId: String, userId: String)
    suspend fun setGroupMemberRole(groupId: String, userId: String, role: String)
    suspend fun leaveGroup(groupId: String)

    // ---------------------------------------------------------------- 朋友圈
    suspend fun createMoment(content: String?, media: List<MomentMediaInput>, visibility: String): Moment
    suspend fun fetchMomentsFeed(): List<Moment>
    suspend fun fetchMoment(momentId: String): Moment
    suspend fun deleteMoment(momentId: String)
    suspend fun likeMoment(momentId: String, like: Boolean): MomentLikeResult
    suspend fun fetchMomentComments(momentId: String): List<MomentComment>
    suspend fun createMomentComment(momentId: String, content: String, replyToCommentId: String?): MomentComment
    suspend fun deleteMomentComment(momentId: String, commentId: String)

    // ---------------------------------------------------------------- 媒体
    suspend fun createUpload(purpose: String, filename: String, mime: String, sizeBytes: Long): UploadSlot
    suspend fun completeUpload(attachmentId: String, width: Int?, height: Int?): RemoteAttachment
    suspend fun uploadBytes(url: String, method: String, headers: List<UploadHeader>, bytes: ByteArray, contentType: String)
    /** GET /api/v1/media/{attachment_id}：获取附件元数据与新的签名 url。 */
    suspend fun fetchAttachment(attachmentId: String): RemoteAttachment

    // ---------------------------------------------------------------- 用户级 BYOK AI
    suspend fun fetchAiConfig(): AiConfig
    suspend fun putAiConfig(provider: String, baseUrl: String?, model: String, apiKey: String?): AiConfig
    suspend fun deleteAiConfig()
    suspend fun testAiConfig(): AiConfigTestResult
    suspend fun createAiSuggestions(
        refresh: Boolean = false,
        context: String? = null,
        mode: String? = null,
        replaceCardId: String? = null,
    ): AiSuggestionsResult

    // ---------------------------------------------------------------- 应用内更新
    /** GET /api/v1/app/latest；服务端未提供时返回 null。 */
    suspend fun fetchLatestApp(): AppReleaseInfo?

    // ---------------------------------------------------------------- 虚拟联系人控制面
    suspend fun createVirtualContact(
        displayName: String,
        persona: String,
        bio: String,
        avatarAttachmentId: String?,
        policy: PolicyValues?,
    ): VirtualContact
    suspend fun fetchMyVirtualContacts(includeDeleted: Boolean = false): List<VirtualContact>
    suspend fun fetchVirtualContact(contactId: String): VirtualContact
    suspend fun updateVirtualContact(
        contactId: String,
        displayName: String? = null,
        bio: String? = null,
        persona: String? = null,
        avatarAttachmentId: String? = null,
        clearAvatar: Boolean = false,
    ): VirtualContact
    suspend fun deleteVirtualContact(contactId: String)
    suspend fun fetchPolicies(contactId: String): VirtualPolicies
    suspend fun putDefaultPolicy(contactId: String, autoReply: Boolean, allowTools: Boolean, autoAcceptFriends: Boolean = false): VirtualPolicies
    suspend fun putFriendPolicy(contactId: String, friendUserId: String, autoReply: Boolean?, allowTools: Boolean?): VirtualPolicies
    suspend fun deleteFriendPolicy(contactId: String, friendUserId: String): VirtualPolicies
    suspend fun impersonate(
        contactId: String,
        clientMsgId: String,
        conversationId: String,
        contentType: String,
        content: String?,
        attachmentIds: List<String>,
        replyToMessageId: String?,
    ): Message
    suspend fun fetchMemories(contactId: String, source: String? = null): List<VirtualMemory>
    suspend fun createMemory(contactId: String, content: String, importance: Int = 3): VirtualMemory
    suspend fun deleteMemory(contactId: String, memoryId: String)
    suspend fun clearMemories(contactId: String, source: String? = null): Int
    suspend fun createDistillation(contactId: String, mode: String, force: Boolean = false): Distillation
    suspend fun fetchDistillations(contactId: String): List<Distillation>
    suspend fun getDistillation(contactId: String, distillationId: String): Distillation
    suspend fun applyDistillation(contactId: String, distillationId: String): VirtualContact
    suspend fun fetchRuns(contactId: String): List<VcRun>
    suspend fun fetchRunEvents(contactId: String, runId: String): List<VcRunEvent>
    suspend fun fetchSandbox(contactId: String): SandboxStatus
    suspend fun startSandbox(contactId: String): SandboxStatus
    suspend fun stopSandbox(contactId: String): SandboxStatus
    suspend fun restartSandbox(contactId: String): SandboxStatus
    suspend fun fetchSandboxLogs(contactId: String, afterId: Long? = null): List<SandboxLog>
    suspend fun execSandbox(contactId: String, command: String, timeoutMs: Int? = null): SandboxExecResult

    // ---------------------------------------------------------------- 虚拟联系人 POV（仅创建者）
    suspend fun fetchPovFriends(virtualId: String): List<VirtualFriend>
    suspend fun fetchPovConversations(virtualId: String): List<Conversation>
    suspend fun createPovConversation(virtualId: String, userId: String): Conversation
    suspend fun fetchPovFriendRequests(virtualId: String, direction: String, status: String): List<VirtualFriendRequest>
    suspend fun createPovFriendRequest(virtualId: String, target: String, note: String): Friendship

    // ---------------------------------------------------------------- 虚拟联系人好友申请审批（仅创建者）
    suspend fun fetchVirtualContactFriendRequests(virtualId: String, direction: String, status: String): List<VirtualFriendRequest>
    suspend fun respondVirtualContactFriendRequest(virtualId: String, requestId: String, accept: Boolean)
}
