package com.zakchat.android.data.repository

import android.content.Context
import android.content.SharedPreferences
import com.zakchat.android.BuildConfig
import com.zakchat.android.data.codec.toAppSettings
import com.zakchat.android.data.codec.toContact
import com.zakchat.android.data.codec.toConversation
import com.zakchat.android.data.codec.toFriendRequest
import com.zakchat.android.data.codec.toGroup
import com.zakchat.android.data.codec.toJson
import com.zakchat.android.data.codec.toMessage
import com.zakchat.android.data.codec.toMoment
import com.zakchat.android.data.codec.toMomentComment
import com.zakchat.android.data.codec.toUserProfile
import com.zakchat.android.data.codec.toVirtualContact
import com.zakchat.android.data.codec.toVirtualLogEntry
import com.zakchat.android.data.codec.toVirtualMemory
import com.zakchat.android.data.local.LocalStore
import com.zakchat.android.data.local.ZakDatabase
import com.zakchat.android.data.model.AppSettings
import com.zakchat.android.data.model.Appearance
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.FriendRequest
import com.zakchat.android.data.model.FriendRequestStatus
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.MessageStatus
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.MomentComment
import com.zakchat.android.data.model.ReplyStyle
import com.zakchat.android.data.model.SYSTEM_ID
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.model.VirtualLogEntry
import com.zakchat.android.data.model.VirtualLogKind
import com.zakchat.android.data.model.VirtualMemory
import com.zakchat.android.data.remote.ZakChatApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.util.UUID

private fun newId(): String = UUID.randomUUID().toString()
private fun now(): Long = System.currentTimeMillis()

private fun messagePreview(message: Message): String = when (message.kind) {
    MessageKind.Text -> message.text.replace('\n', ' ').take(60)
    MessageKind.Image -> if (message.attachments.size > 1) "[图片 ×${message.attachments.size}]" else "[图片]"
    MessageKind.File -> "[文件] ${message.attachments.firstOrNull()?.name.orEmpty()}".trim()
    MessageKind.Voice -> "[语音]"
    MessageKind.System -> message.text.take(60)
}

private val conversationOrder: Comparator<Conversation> =
    compareByDescending<Conversation> { it.pinned }
        .thenByDescending { it.lastMessageAt }
        .thenByDescending { it.createdAt }

// ------------------------------------------------------------------ Auth

class LocalAuthRepository(private val store: LocalStore, private val api: ZakChatApi) : AuthRepository {
    private val mutex = Mutex()
    private val _profile = MutableStateFlow(loadOrCreate())
    override val profile: StateFlow<UserProfile> = _profile.asStateFlow()

    private fun loadOrCreate(): UserProfile {
        val raw = store.kvGet(KEY_PROFILE)
        if (raw != null) {
            runCatching { JSONObject(raw).toUserProfile() }.getOrNull()?.let { return it }
        }
        val created = UserProfile(id = newId())
        store.kvPut(KEY_PROFILE, created.toJson().toString())
        return created
    }

    private fun persist(profile: UserProfile) {
        store.kvPut(KEY_PROFILE, profile.toJson().toString())
        _profile.value = profile
    }

    override suspend fun updateProfile(transform: (UserProfile) -> UserProfile): UserProfile = withContext(Dispatchers.IO) {
        mutex.withLock {
            val next = transform(_profile.value)
            persist(next)
            next
        }
    }

    override suspend fun refreshProfile(): Result<Unit> {
        val result = api.fetchProfile()
        return result.mapCatching { remote ->
            withContext(Dispatchers.IO) {
                mutex.withLock {
                    val current = _profile.value
                    persist(
                        current.copy(
                            nickname = remote.nickname.ifBlank { current.nickname },
                            bio = remote.bio.ifBlank { current.bio },
                        ),
                    )
                }
            }
        }
    }

    companion object {
        private const val KEY_PROFILE = "profile"
    }
}

// ------------------------------------------------------------------ Chat

class LocalChatRepository(private val store: LocalStore, private val api: ZakChatApi) : ChatRepository {
    private val mutex = Mutex()
    private val _conversations = MutableStateFlow(loadConversations())
    private val _messages = MutableStateFlow(loadMessages())
    override val conversations: StateFlow<List<Conversation>> = _conversations.asStateFlow()
    override val messages: StateFlow<List<Message>> = _messages.asStateFlow()

    private fun loadConversations(): List<Conversation> =
        store.loadAll(ZakDatabase.CONVERSATIONS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toConversation() }.getOrNull() }
            .sortedWith(conversationOrder)

    private fun loadMessages(): List<Message> =
        store.loadAll(ZakDatabase.MESSAGES)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toMessage() }.getOrNull() }
            .sortedBy { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(message: Message) = store.put(ZakDatabase.MESSAGES, message.id, message.toJson().toString())
    private fun persist(conversation: Conversation) = store.put(ZakDatabase.CONVERSATIONS, conversation.id, conversation.toJson().toString())

    private fun replaceConversation(conversation: Conversation) {
        _conversations.value = _conversations.value.map { if (it.id == conversation.id) conversation else it }.sortedWith(conversationOrder)
    }

    private fun replaceMessages(messages: List<Message>) {
        _messages.value = messages.sortedBy { it.createdAt }
    }

    private fun refreshConversationPreviewLocked(conversationId: String) {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return
        val last = _messages.value.lastOrNull { it.conversationId == conversationId }
        val updated = conversation.copy(
            lastMessagePreview = last?.let { messagePreview(it) },
            lastMessageAt = last?.createdAt ?: conversation.createdAt,
            updatedAt = now(),
        )
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun ensureConversation(
        kind: ConversationKind,
        peerId: String?,
        groupId: String?,
        title: String,
        avatarPath: String?,
    ): Conversation = locked {
        val existing = _conversations.value.firstOrNull { c ->
            when (kind) {
                ConversationKind.Group -> c.kind == ConversationKind.Group && c.groupId == groupId
                else -> c.kind == kind && c.peerId == peerId && c.groupId == null
            }
        }
        if (existing != null) {
            val updated = existing.copy(
                title = title.ifBlank { existing.title },
                avatarPath = avatarPath ?: existing.avatarPath,
                updatedAt = now(),
            )
            if (updated != existing) {
                persist(updated)
                replaceConversation(updated)
            }
            updated
        } else {
            val timestamp = now()
            val created = Conversation(
                id = newId(),
                kind = kind,
                peerId = peerId,
                groupId = groupId,
                title = title,
                avatarPath = avatarPath,
                createdAt = timestamp,
                lastMessageAt = timestamp,
                updatedAt = timestamp,
            )
            persist(created)
            _conversations.value = (_conversations.value + created).sortedWith(conversationOrder)
            created
        }
    }

    override suspend fun sendMessage(
        conversationId: String,
        senderId: String,
        senderName: String,
        outgoing: Boolean,
        kind: MessageKind,
        text: String,
        attachments: List<Attachment>,
        replyToId: String?,
        autoReply: Boolean,
        impersonation: Boolean,
        mentions: List<String>,
    ): Message = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId }
            ?: error("会话不存在: $conversationId")
        val replyTo = replyToId?.let { id -> _messages.value.firstOrNull { it.id == id } }
        val timestamp = now()
        val message = Message(
            id = newId(),
            conversationId = conversationId,
            senderId = senderId,
            senderName = senderName,
            outgoing = outgoing,
            kind = kind,
            text = text.trim(),
            attachments = attachments,
            replyToId = replyTo?.id,
            replySender = replyTo?.let { if (it.outgoing) "我" else it.senderName.ifBlank { "对方" } },
            replyPreview = replyTo?.let { messagePreview(it) },
            createdAt = timestamp,
            status = MessageStatus.Sent,
            autoReply = autoReply,
            impersonation = impersonation,
            mentions = mentions,
        )
        persist(message)
        replaceMessages(_messages.value + message)
        val updatedConversation = conversation.copy(
            lastMessagePreview = messagePreview(message),
            lastMessageAt = timestamp,
            updatedAt = timestamp,
            unreadCount = if (outgoing) conversation.unreadCount else conversation.unreadCount + 1,
        )
        persist(updatedConversation)
        replaceConversation(updatedConversation)
        message
    }

    override suspend fun appendSystemMessage(conversationId: String, text: String): Message =
        sendMessage(conversationId = conversationId, senderId = SYSTEM_ID, outgoing = false, kind = MessageKind.System, text = text)

    override suspend fun recallMessage(messageId: String) = locked {
        val message = _messages.value.firstOrNull { it.id == messageId } ?: return@locked
        if (!message.outgoing) return@locked
        val recalled = message.copy(
            kind = MessageKind.System,
            text = "你撤回了一条消息",
            attachments = emptyList(),
            replyToId = null,
            replySender = null,
            replyPreview = null,
            autoReply = false,
            impersonation = false,
            mentions = emptyList(),
        )
        persist(recalled)
        replaceMessages(_messages.value.map { if (it.id == recalled.id) recalled else it })
        refreshConversationPreviewLocked(recalled.conversationId)
    }

    override suspend fun deleteMessage(messageId: String) = locked {
        val message = _messages.value.firstOrNull { it.id == messageId } ?: return@locked
        store.delete(ZakDatabase.MESSAGES, messageId)
        replaceMessages(_messages.value.filterNot { it.id == messageId })
        refreshConversationPreviewLocked(message.conversationId)
    }

    override suspend fun deleteConversation(conversationId: String) = locked {
        store.delete(ZakDatabase.CONVERSATIONS, conversationId)
        val removed = _messages.value.filter { it.conversationId == conversationId }
        removed.forEach { store.delete(ZakDatabase.MESSAGES, it.id) }
        _conversations.value = _conversations.value.filterNot { it.id == conversationId }
        replaceMessages(_messages.value.filterNot { it.conversationId == conversationId })
    }

    override suspend fun setPinned(conversationId: String, pinned: Boolean) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        val updated = conversation.copy(pinned = pinned, updatedAt = now())
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun setMuted(conversationId: String, muted: Boolean) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        val updated = conversation.copy(muted = muted, updatedAt = now())
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun markRead(conversationId: String) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        if (conversation.unreadCount == 0) return@locked
        val updated = conversation.copy(unreadCount = 0)
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun setDraft(conversationId: String, draft: String) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        if (conversation.draft == draft) return@locked
        val updated = conversation.copy(draft = draft.take(2000))
        persist(updated)
        replaceConversation(updated)
    }

    override suspend fun updateConversationMeta(conversationId: String, title: String?, avatarPath: String?) = locked {
        val conversation = _conversations.value.firstOrNull { it.id == conversationId } ?: return@locked
        val updated = conversation.copy(
            title = title?.takeIf { it.isNotBlank() } ?: conversation.title,
            avatarPath = avatarPath ?: conversation.avatarPath,
            updatedAt = now(),
        )
        if (updated != conversation) {
            persist(updated)
            replaceConversation(updated)
        }
    }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchConversations()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { persist(it) }
                    val ids = remote.map { it.id }.toSet()
                    _conversations.value = (_conversations.value.filterNot { it.id in ids } + remote).sortedWith(conversationOrder)
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Contacts

class LocalContactRepository(private val store: LocalStore, private val api: ZakChatApi) : ContactRepository {
    private val mutex = Mutex()
    private val _contacts = MutableStateFlow(loadContacts())
    private val _requests = MutableStateFlow(loadRequests())
    override val contacts: StateFlow<List<Contact>> = _contacts.asStateFlow()
    override val requests: StateFlow<List<FriendRequest>> = _requests.asStateFlow()

    private fun loadContacts(): List<Contact> =
        store.loadAll(ZakDatabase.CONTACTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toContact() }.getOrNull() }
            .sortedBy { it.name.lowercase() }

    private fun loadRequests(): List<FriendRequest> =
        store.loadAll(ZakDatabase.FRIEND_REQUESTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toFriendRequest() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    override suspend fun sendFriendRequest(name: String, note: String): Pair<FriendRequest, Contact?> = locked {
        val cleanName = name.trim()
        val timestamp = now()
        val existing = _contacts.value.firstOrNull { it.name.equals(cleanName, ignoreCase = true) }
        val contact = existing ?: Contact(
            id = newId(),
            name = cleanName,
            note = note.trim(),
            createdAt = timestamp,
            updatedAt = timestamp,
        )
        if (existing == null) {
            store.put(ZakDatabase.CONTACTS, contact.id, contact.toJson().toString())
            _contacts.value = (_contacts.value + contact).sortedBy { it.name.lowercase() }
        }
        // 本地好友策略：申请自动通过
        val request = FriendRequest(
            id = newId(),
            name = cleanName,
            note = note.trim(),
            status = FriendRequestStatus.Accepted,
            autoApproved = true,
            contactId = contact.id,
            createdAt = timestamp,
        )
        store.put(ZakDatabase.FRIEND_REQUESTS, request.id, request.toJson().toString())
        _requests.value = (_requests.value + request).sortedByDescending { it.createdAt }
        request to contact.takeIf { existing == null }
    }

    override suspend fun removeContact(contactId: String) = locked {
        store.delete(ZakDatabase.CONTACTS, contactId)
        _contacts.value = _contacts.value.filterNot { it.id == contactId }
    }

    override suspend fun updateContact(
        contactId: String,
        name: String?,
        note: String?,
        bio: String?,
        avatarPath: String?,
    ): Contact? = locked {
        val contact = _contacts.value.firstOrNull { it.id == contactId } ?: return@locked null
        val updated = contact.copy(
            name = name?.trim()?.takeIf { it.isNotEmpty() } ?: contact.name,
            note = note ?: contact.note,
            bio = bio ?: contact.bio,
            avatarPath = avatarPath ?: contact.avatarPath,
            updatedAt = now(),
        )
        store.put(ZakDatabase.CONTACTS, updated.id, updated.toJson().toString())
        _contacts.value = _contacts.value.map { if (it.id == updated.id) updated else it }.sortedBy { it.name.lowercase() }
        updated
    }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchContacts()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { store.put(ZakDatabase.CONTACTS, it.id, it.toJson().toString()) }
                    val ids = remote.map { it.id }.toSet()
                    _contacts.value = (_contacts.value.filterNot { it.id in ids } + remote).sortedBy { it.name.lowercase() }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Groups

class LocalGroupRepository(private val store: LocalStore, private val api: ZakChatApi) : GroupRepository {
    private val mutex = Mutex()
    private val _groups = MutableStateFlow(loadGroups())
    override val groups: StateFlow<List<Group>> = _groups.asStateFlow()

    private fun loadGroups(): List<Group> =
        store.loadAll(ZakDatabase.GROUPS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toGroup() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(group: Group) = store.put(ZakDatabase.GROUPS, group.id, group.toJson().toString())

    override suspend fun createGroup(name: String, announcement: String, memberIds: List<String>): Group = locked {
        val timestamp = now()
        val group = Group(
            id = newId(),
            name = name.trim(),
            announcement = announcement.trim(),
            memberIds = memberIds.distinct(),
            ownerId = ME_ID,
            createdAt = timestamp,
            updatedAt = timestamp,
        )
        persist(group)
        _groups.value = (_groups.value + group).sortedByDescending { it.createdAt }
        group
    }

    override suspend fun updateGroup(groupId: String, name: String?, announcement: String?): Group? = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked null
        val updated = group.copy(
            name = name?.trim()?.takeIf { it.isNotEmpty() } ?: group.name,
            announcement = announcement?.trim() ?: group.announcement,
            updatedAt = now(),
        )
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
        updated
    }

    override suspend fun addMembers(groupId: String, memberIds: List<String>) = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked
        val updated = group.copy(memberIds = (group.memberIds + memberIds).distinct(), updatedAt = now())
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun removeMember(groupId: String, memberId: String) = locked {
        val group = _groups.value.firstOrNull { it.id == groupId } ?: return@locked
        val updated = group.copy(memberIds = group.memberIds.filterNot { it == memberId }, updatedAt = now())
        persist(updated)
        _groups.value = _groups.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchGroups()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { persist(it) }
                    val ids = remote.map { it.id }.toSet()
                    _groups.value = (_groups.value.filterNot { it.id in ids } + remote).sortedByDescending { it.createdAt }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Moments

class LocalMomentRepository(
    private val store: LocalStore,
    private val api: ZakChatApi,
    private val profileProvider: () -> UserProfile,
) : MomentRepository {
    private val mutex = Mutex()
    private val _moments = MutableStateFlow(loadMoments())
    override val moments: StateFlow<List<Moment>> = _moments.asStateFlow()

    private fun loadMoments(): List<Moment> =
        store.loadAll(ZakDatabase.MOMENTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toMoment() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    private fun persist(moment: Moment) = store.put(ZakDatabase.MOMENTS, moment.id, moment.toJson().toString())

    override suspend fun publish(text: String, images: List<Attachment>, location: String?): Moment = locked {
        val author = profileProvider()
        val moment = Moment(
            id = newId(),
            authorId = author.id,
            authorName = author.nickname,
            authorAvatarPath = author.avatarPath,
            text = text.trim(),
            images = images,
            location = location?.trim()?.takeIf { it.isNotEmpty() },
            createdAt = now(),
        )
        persist(moment)
        _moments.value = (listOf(moment) + _moments.value).sortedByDescending { it.createdAt }
        moment
    }

    override suspend fun toggleLike(momentId: String) = locked {
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return@locked
        val liked = !moment.likedByMe
        val updated = moment.copy(
            likedByMe = liked,
            likeCount = (moment.likeCount + if (liked) 1 else -1).coerceAtLeast(0),
        )
        persist(updated)
        _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun addComment(momentId: String, text: String, replyToName: String?): MomentComment? = locked {
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return@locked null
        val commentary = text.trim()
        if (commentary.isEmpty()) return@locked null
        val comment = MomentComment(
            id = newId(),
            authorName = profileProvider().nickname.ifBlank { "我" },
            text = commentary,
            createdAt = now(),
            replyToName = replyToName?.takeIf { it.isNotBlank() },
        )
        val updated = moment.copy(comments = moment.comments + comment)
        persist(updated)
        _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
        comment
    }

    override suspend fun deleteComment(momentId: String, commentId: String) = locked {
        val moment = _moments.value.firstOrNull { it.id == momentId } ?: return@locked
        val updated = moment.copy(comments = moment.comments.filterNot { it.id == commentId })
        persist(updated)
        _moments.value = _moments.value.map { if (it.id == updated.id) updated else it }
    }

    override suspend fun deleteMoment(momentId: String) = locked {
        store.delete(ZakDatabase.MOMENTS, momentId)
        _moments.value = _moments.value.filterNot { it.id == momentId }
    }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchMoments()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { persist(it) }
                    val ids = remote.map { it.id }.toSet()
                    _moments.value = (_moments.value.filterNot { it.id in ids } + remote).sortedByDescending { it.createdAt }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Virtual contacts

class LocalVirtualContactRepository(private val store: LocalStore, private val api: ZakChatApi) : VirtualContactRepository {
    private val mutex = Mutex()
    private val _virtualContacts = MutableStateFlow(loadContacts())
    private val _memories = MutableStateFlow(loadMemories())
    private val _logs = MutableStateFlow(loadLogs())
    override val virtualContacts: StateFlow<List<VirtualContact>> = _virtualContacts.asStateFlow()
    override val memories: StateFlow<List<VirtualMemory>> = _memories.asStateFlow()
    override val logs: StateFlow<List<VirtualLogEntry>> = _logs.asStateFlow()

    private fun loadContacts(): List<VirtualContact> =
        store.loadAll(ZakDatabase.VIRTUAL_CONTACTS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toVirtualContact() }.getOrNull() }
            .sortedByDescending { it.updatedAt }

    private fun loadMemories(): List<VirtualMemory> =
        store.loadAll(ZakDatabase.VIRTUAL_MEMORIES)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toVirtualMemory() }.getOrNull() }
            .sortedByDescending { it.createdAt }

    private fun loadLogs(): List<VirtualLogEntry> =
        store.loadAll(ZakDatabase.VIRTUAL_LOGS)
            .mapNotNull { (_, payload) -> runCatching { JSONObject(payload).toVirtualLogEntry() }.getOrNull() }
            .sortedBy { it.createdAt }

    private suspend fun <T> locked(block: () -> T): T = withContext(Dispatchers.IO) { mutex.withLock { block() } }

    override suspend fun create(
        name: String,
        avatarPath: String?,
        bio: String,
        persona: String,
        autoReply: Boolean,
        allowTools: Boolean,
        replyStyle: ReplyStyle,
        impersonationEnabled: Boolean,
        note: String,
        passcodeSalt: String,
        passcodeHash: String,
    ): VirtualContact = locked {
        val timestamp = now()
        val contact = VirtualContact(
            id = newId(),
            name = name.trim(),
            avatarPath = avatarPath,
            note = note.trim(),
            bio = bio.trim(),
            persona = persona.trim(),
            autoReply = autoReply,
            allowTools = allowTools,
            replyStyle = replyStyle,
            impersonationEnabled = impersonationEnabled,
            isCreator = true,
            passcodeSalt = passcodeSalt,
            passcodeHash = passcodeHash,
            createdAt = timestamp,
            updatedAt = timestamp,
        )
        store.put(ZakDatabase.VIRTUAL_CONTACTS, contact.id, contact.toJson().toString())
        _virtualContacts.value = (_virtualContacts.value + contact).sortedByDescending { it.updatedAt }
        appendLogLocked(contact.id, VirtualLogKind.Info, "创建联系人「${contact.name}」")
        contact
    }

    override suspend fun update(contact: VirtualContact): VirtualContact? = locked {
        val current = _virtualContacts.value.firstOrNull { it.id == contact.id } ?: return@locked null
        val updated = contact.copy(updatedAt = now())
        store.put(ZakDatabase.VIRTUAL_CONTACTS, updated.id, updated.toJson().toString())
        _virtualContacts.value = _virtualContacts.value.map { if (it.id == updated.id) updated else it }.sortedByDescending { it.updatedAt }
        updated
    }

    override suspend fun delete(virtualId: String) = locked {
        store.delete(ZakDatabase.VIRTUAL_CONTACTS, virtualId)
        val memIds = _memories.value.filter { it.virtualId == virtualId }.map { it.id }
        memIds.forEach { store.delete(ZakDatabase.VIRTUAL_MEMORIES, it) }
        val logIds = _logs.value.filter { it.virtualId == virtualId }.map { it.id }
        logIds.forEach { store.delete(ZakDatabase.VIRTUAL_LOGS, it) }
        _virtualContacts.value = _virtualContacts.value.filterNot { it.id == virtualId }
        _memories.value = _memories.value.filterNot { it.virtualId == virtualId }
        _logs.value = _logs.value.filterNot { it.virtualId == virtualId }
    }

    private fun appendLogLocked(virtualId: String, kind: VirtualLogKind, message: String) {
        val entry = VirtualLogEntry(id = newId(), virtualId = virtualId, kind = kind, message = message.take(240), createdAt = now())
        store.put(ZakDatabase.VIRTUAL_LOGS, entry.id, entry.toJson().toString())
        _logs.value = (_logs.value + entry).sortedBy { it.createdAt }
    }

    override suspend fun addMemory(virtualId: String, content: String, source: MemorySource): VirtualMemory = locked {
        val memory = VirtualMemory(id = newId(), virtualId = virtualId, content = content.trim(), source = source, createdAt = now())
        store.put(ZakDatabase.VIRTUAL_MEMORIES, memory.id, memory.toJson().toString())
        _memories.value = (listOf(memory) + _memories.value).sortedByDescending { it.createdAt }
        appendLogLocked(virtualId, VirtualLogKind.Memory, "新增记忆（${source.displayName}）：${memory.content.take(48)}")
        memory
    }

    override suspend fun deleteMemory(memoryId: String) = locked {
        val memory = _memories.value.firstOrNull { it.id == memoryId } ?: return@locked
        store.delete(ZakDatabase.VIRTUAL_MEMORIES, memoryId)
        _memories.value = _memories.value.filterNot { it.id == memoryId }
        appendLogLocked(memory.virtualId, VirtualLogKind.Memory, "删除记忆：${memory.content.take(48)}")
    }

    override suspend fun appendLog(virtualId: String, kind: VirtualLogKind, message: String) = locked {
        appendLogLocked(virtualId, kind, message)
    }

    override suspend fun clearLogs(virtualId: String) = locked {
        val ids = _logs.value.filter { it.virtualId == virtualId }.map { it.id }
        ids.forEach { store.delete(ZakDatabase.VIRTUAL_LOGS, it) }
        _logs.value = _logs.value.filterNot { it.virtualId == virtualId }
    }

    override fun memoriesFor(virtualId: String, source: MemorySource?): List<VirtualMemory> =
        _memories.value.filter { it.virtualId == virtualId && (source == null || it.source == source) }.sortedByDescending { it.createdAt }

    override fun logsFor(virtualId: String): List<VirtualLogEntry> =
        _logs.value.filter { it.virtualId == virtualId }.sortedBy { it.createdAt }

    override suspend fun refresh(): Result<Unit> {
        val result = api.fetchVirtualContacts()
        return result.mapCatching { remote ->
            if (remote.isNotEmpty()) {
                locked {
                    remote.forEach { store.put(ZakDatabase.VIRTUAL_CONTACTS, it.id, it.toJson().toString()) }
                    val ids = remote.map { it.id }.toSet()
                    _virtualContacts.value = (_virtualContacts.value.filterNot { it.id in ids } + remote).sortedByDescending { it.updatedAt }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Settings

class LocalSettingsRepository(context: Context) : SettingsRepository {
    private val prefs: SharedPreferences = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val _settings = MutableStateFlow(read())
    override val settings: StateFlow<AppSettings> = _settings.asStateFlow()

    private fun read(): AppSettings {
        val appearance = runCatching {
            Appearance.valueOf(prefs.getString(KEY_APPEARANCE, Appearance.System.name) ?: Appearance.System.name)
        }.getOrDefault(Appearance.System)
        return AppSettings(
            appearance = appearance,
            notifyMessages = prefs.getBoolean(KEY_NOTIFY_MESSAGES, true),
            notifySound = prefs.getBoolean(KEY_NOTIFY_SOUND, true),
            notifyVibrate = prefs.getBoolean(KEY_NOTIFY_VIBRATE, true),
            groupDnd = prefs.getBoolean(KEY_GROUP_DND, false),
            apiBaseUrl = prefs.getString(KEY_API_BASE_URL, null) ?: BuildConfig.ZAKCHAT_DEFAULT_API_BASE_URL,
            seedColorArgb = prefs.getLong(KEY_SEED_COLOR, 0xFF2B6A5AL),
            liquidGlass = prefs.getBoolean(KEY_LIQUID_GLASS, true),
            momentsCoverPath = prefs.getString(KEY_MOMENTS_COVER, null),
            guideSeen = prefs.getBoolean(KEY_GUIDE_SEEN, false),
        )
    }

    private fun write(transform: (AppSettings) -> AppSettings) {
        val next = transform(_settings.value)
        _settings.value = next
        prefs.edit()
            .putString(KEY_APPEARANCE, next.appearance.name)
            .putBoolean(KEY_NOTIFY_MESSAGES, next.notifyMessages)
            .putBoolean(KEY_NOTIFY_SOUND, next.notifySound)
            .putBoolean(KEY_NOTIFY_VIBRATE, next.notifyVibrate)
            .putBoolean(KEY_GROUP_DND, next.groupDnd)
            .putString(KEY_API_BASE_URL, next.apiBaseUrl)
            .putLong(KEY_SEED_COLOR, next.seedColorArgb)
            .putBoolean(KEY_LIQUID_GLASS, next.liquidGlass)
            .putString(KEY_MOMENTS_COVER, next.momentsCoverPath)
            .putBoolean(KEY_GUIDE_SEEN, next.guideSeen)
            .apply()
    }

    override fun setAppearance(value: Appearance) = write { it.copy(appearance = value) }
    override fun setNotifyMessages(value: Boolean) = write { it.copy(notifyMessages = value) }
    override fun setNotifySound(value: Boolean) = write { it.copy(notifySound = value) }
    override fun setNotifyVibrate(value: Boolean) = write { it.copy(notifyVibrate = value) }
    override fun setGroupDnd(value: Boolean) = write { it.copy(groupDnd = value) }
    override fun setApiBaseUrl(value: String) = write { it.copy(apiBaseUrl = value.trim()) }
    override fun setSeedColor(argb: Long) = write { it.copy(seedColorArgb = argb) }
    override fun setLiquidGlass(enabled: Boolean) = write { it.copy(liquidGlass = enabled) }
    override fun setMomentsCover(path: String?) = write { it.copy(momentsCoverPath = path) }
    override fun setGuideSeen(seen: Boolean) = write { it.copy(guideSeen = seen) }

    companion object {
        private const val PREFS_NAME = "zakchat_settings"
        private const val KEY_APPEARANCE = "appearance"
        private const val KEY_NOTIFY_MESSAGES = "notify_messages"
        private const val KEY_NOTIFY_SOUND = "notify_sound"
        private const val KEY_NOTIFY_VIBRATE = "notify_vibrate"
        private const val KEY_GROUP_DND = "group_dnd"
        private const val KEY_API_BASE_URL = "api_base_url"
        private const val KEY_SEED_COLOR = "seed_color"
        private const val KEY_LIQUID_GLASS = "liquid_glass"
        private const val KEY_MOMENTS_COVER = "moments_cover"
        private const val KEY_GUIDE_SEEN = "guide_seen"
    }
}
