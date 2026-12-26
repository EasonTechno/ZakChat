package com.zakchat.android

import android.app.Application
import com.zakchat.android.data.local.LocalStore
import com.zakchat.android.data.media.LocalMediaRepository
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.remote.HttpZakChatApi
import com.zakchat.android.data.remote.ZakChatApi
import com.zakchat.android.data.repository.AuthRepository
import com.zakchat.android.data.repository.ChatRepository
import com.zakchat.android.data.repository.ContactRepository
import com.zakchat.android.data.repository.GroupRepository
import com.zakchat.android.data.repository.LocalAuthRepository
import com.zakchat.android.data.repository.LocalChatRepository
import com.zakchat.android.data.repository.LocalContactRepository
import com.zakchat.android.data.repository.LocalGroupRepository
import com.zakchat.android.data.repository.LocalMomentRepository
import com.zakchat.android.data.repository.LocalSettingsRepository
import com.zakchat.android.data.repository.LocalVirtualContactRepository
import com.zakchat.android.data.repository.MediaRepository
import com.zakchat.android.data.repository.MomentRepository
import com.zakchat.android.data.repository.SettingsRepository
import com.zakchat.android.data.repository.VirtualContactRepository
import com.zakchat.android.domain.VirtualContactEngine
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/** 聊天输入框待发送附件（内存草稿，发送或清空后释放）。 */
class ChatDraftStore {
    private val _attachments = MutableStateFlow<Map<String, List<Attachment>>>(emptyMap())
    val attachments: StateFlow<Map<String, List<Attachment>>> = _attachments.asStateFlow()

    fun add(conversationId: String, items: List<Attachment>) {
        if (items.isEmpty()) return
        _attachments.update { current ->
            current + (conversationId to ((current[conversationId] ?: emptyList()) + items))
        }
    }

    fun remove(conversationId: String, attachmentId: String) {
        _attachments.update { current ->
            current + (conversationId to (current[conversationId] ?: emptyList()).filterNot { it.id == attachmentId })
        }
    }

    fun clear(conversationId: String) {
        _attachments.update { it - conversationId }
    }
}

/** 朋友圈发布页图片草稿（支持排序与移除）。 */
class MomentDraftStore {
    private val _images = MutableStateFlow<List<Attachment>>(emptyList())
    val images: StateFlow<List<Attachment>> = _images.asStateFlow()

    fun add(items: List<Attachment>) {
        if (items.isEmpty()) return
        _images.update { it + items }
    }

    fun remove(attachmentId: String) {
        _images.update { list -> list.filterNot { it.id == attachmentId } }
    }

    fun move(from: Int, to: Int) {
        _images.update { list ->
            if (from !in list.indices || to !in list.indices || from == to) list
            else list.toMutableList().apply { add(to, removeAt(from)) }
        }
    }

    fun clear() {
        _images.value = emptyList()
    }
}

/** 应用依赖图：本地缓存仓库 + 远端 API 占位 + 规则引擎 + 内存草稿。 */
class AppGraph(val application: Application) {
    val store = LocalStore(application)
    val settings: SettingsRepository = LocalSettingsRepository(application)
    val api: ZakChatApi = HttpZakChatApi { settings.settings.value.apiBaseUrl }
    val auth: AuthRepository = LocalAuthRepository(store, api)
    val chat: ChatRepository = LocalChatRepository(store, api)
    val contacts: ContactRepository = LocalContactRepository(store, api)
    val groups: GroupRepository = LocalGroupRepository(store, api)
    val moments: MomentRepository = LocalMomentRepository(store, api) { auth.profile.value }
    val virtualContacts: VirtualContactRepository = LocalVirtualContactRepository(store, api)
    val media: MediaRepository = LocalMediaRepository(application)
    val engine = VirtualContactEngine(this)
    val chatDrafts = ChatDraftStore()
    val momentDrafts = MomentDraftStore()

    suspend fun deleteVirtualContact(virtualId: String) {
        chat.conversations.value.filter { it.peerId == virtualId }.forEach { chat.deleteConversation(it.id) }
        virtualContacts.delete(virtualId)
    }

    fun findContact(id: String?): Contact? = id?.let { key -> contacts.contacts.value.firstOrNull { it.id == key } }
    fun findVirtual(id: String?): VirtualContact? = id?.let { key -> virtualContacts.virtualContacts.value.firstOrNull { it.id == key } }
    fun findGroup(id: String?): Group? = id?.let { key -> groups.groups.value.firstOrNull { it.id == key } }
    fun findConversation(id: String?): Conversation? = id?.let { key -> chat.conversations.value.firstOrNull { it.id == key } }
}
