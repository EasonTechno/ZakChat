package com.zakchat.android.data.search

import com.zakchat.android.data.local.MessageSearchContext
import com.zakchat.android.data.local.MessageSearchIndex
import com.zakchat.android.data.local.MessageSearchPage
import com.zakchat.android.data.local.MessageSearchQuery
import com.zakchat.android.data.local.SearchMessageType
import com.zakchat.android.data.local.SearchSnippet
import com.zakchat.android.data.local.SearchSort
import com.zakchat.android.data.local.SearchText
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.VirtualContact
import java.util.Locale

/** 全局搜索的分组范围。 */
enum class SearchScope(val label: String) {
    All("全部"),
    Messages("消息"),
    Conversations("会话"),
    Contacts("联系人"),
    Groups("群聊"),
    Moments("动态"),
}

/** 会话命中（含普通/群聊/代发视角会话，展示字段与普通会话完全一致）。 */
data class ConversationSearchHit(
    val conversationId: String,
    val title: String,
    val subtitle: String = "",
    val avatarPath: String? = null,
    val isGroup: Boolean = false,
    /** 仅用于导航/去重，不展示给用户。 */
    val isPov: Boolean = false,
    val lastMessageAt: Long = 0L,
    val unreadCount: Int = 0,
    val score: Double = 0.0,
    val snippet: SearchSnippet = SearchSnippet(""),
)

/** 联系人命中（普通联系人与虚拟联系人同构，[isVirtual] 只用于路由选择，不作为 UI 标签）。 */
data class ContactSearchHit(
    val id: String,
    val name: String,
    val subtitle: String = "",
    val avatarPath: String? = null,
    val isVirtual: Boolean = false,
    val zakId: String = "",
    val score: Double = 0.0,
    val snippet: SearchSnippet = SearchSnippet(""),
)

/** 群聊命中。 */
data class GroupSearchHit(
    val groupId: String,
    val name: String,
    val subtitle: String = "",
    val memberCount: Int = 0,
    val score: Double = 0.0,
    val snippet: SearchSnippet = SearchSnippet(""),
)

/** 朋友圈动态命中。 */
data class MomentSearchHit(
    val momentId: String,
    val authorId: String,
    val authorName: String,
    val authorAvatarPath: String? = null,
    val createdAt: Long = 0L,
    val score: Double = 0.0,
    val snippet: SearchSnippet = SearchSnippet(""),
)

/** 通用分页结果。 */
data class SearchPage<T>(
    val items: List<T>,
    val total: Int,
    val offset: Int,
    val limit: Int,
    val hasMore: Boolean,
) {
    companion object {
        fun <T> empty(offset: Int = 0, limit: Int = 0): SearchPage<T> =
            SearchPage(emptyList(), 0, offset, limit, false)
    }
}

/** 全局搜索查询：分组范围 + 消息类型/时间过滤 + 各组独立分页偏移。 */
data class GlobalSearchQuery(
    val text: String = "",
    val scope: SearchScope = SearchScope.All,
    val messageTypes: Set<SearchMessageType> = emptySet(),
    val fromMs: Long? = null,
    val toMs: Long? = null,
    val includeRecalled: Boolean = false,
    val limitPerGroup: Int = 10,
    val messageOffset: Int = 0,
    val conversationOffset: Int = 0,
    val contactOffset: Int = 0,
    val groupOffset: Int = 0,
    val momentOffset: Int = 0,
)

/** 全局搜索结果（按组返回，未选中的分组为空页）。 */
data class GlobalSearchResults(
    val query: String,
    val messages: MessageSearchPage,
    val conversations: SearchPage<ConversationSearchHit>,
    val contacts: SearchPage<ContactSearchHit>,
    val groups: SearchPage<GroupSearchHit>,
    val moments: SearchPage<MomentSearchHit>,
) {
    val isEmpty: Boolean
        get() = messages.items.isEmpty() &&
            conversations.items.isEmpty() &&
            contacts.items.isEmpty() &&
            groups.items.isEmpty() &&
            moments.items.isEmpty()

    val totalCount: Int
        get() = messages.total + conversations.total + contacts.total + groups.total + moments.total

    companion object {
        fun empty(query: String = "", offset: Int = 0, limit: Int = 0): GlobalSearchResults = GlobalSearchResults(
            query = query,
            messages = MessageSearchPage.empty(query, offset, limit),
            conversations = SearchPage.empty(offset, limit),
            contacts = SearchPage.empty(offset, limit),
            groups = SearchPage.empty(offset, limit),
            moments = SearchPage.empty(offset, limit),
        )
    }
}

enum class SearchSuggestionKind { Contact, Group, Conversation, Sender, Moment }

data class SearchSuggestion(val text: String, val kind: SearchSuggestionKind)

/** 一份完整搜索语料（单测与全量重建使用）。 */
data class SearchCorpus(
    val meId: String = ME_ID,
    val meName: String = "",
    val meAvatarPath: String? = null,
    val conversations: List<Conversation> = emptyList(),
    val messages: List<Message> = emptyList(),
    val contacts: List<Contact> = emptyList(),
    val virtualContacts: List<VirtualContact> = emptyList(),
    val groups: List<Group> = emptyList(),
    val moments: List<Moment> = emptyList(),
)

/**
 * 搜索聚合器：把本地消息索引与本地缓存目录（会话/联系人/群/朋友圈）统一成查询接口。
 *
 * - 消息：委托 [MessageSearchIndex]（全会话/会话内、类型/时间过滤、分页、相关度+时间排序、撤回语义）；
 * - 会话/联系人/群/动态：对本地缓存做同样的子串匹配与高亮，结果无任何来源标签（代发/AI 标签）；
 * - 线程安全：数据流写入与搜索来自不同协程，方法均加锁；增量更新只重算变化的消息。
 */
class SearchAggregator(
    private val index: MessageSearchIndex = MessageSearchIndex(),
) {
    private var meId: String = ME_ID
    private var meName: String = ""
    private var meAvatarPath: String? = null
    private var conversations: List<Conversation> = emptyList()
    private var contacts: List<Contact> = emptyList()
    private var virtuals: List<VirtualContact> = emptyList()
    private var groups: List<Group> = emptyList()
    private var moments: List<Moment> = emptyList()
    private var messagesById: LinkedHashMap<String, Message> = LinkedHashMap()

    private var contactById: Map<String, Contact> = emptyMap()
    private var virtualById: Map<String, VirtualContact> = emptyMap()
    private var groupById: Map<String, Group> = emptyMap()
    private var conversationById: Map<String, Conversation> = emptyMap()
    private var context: MessageSearchContext = MessageSearchContext()

    /** 已纳入索引的消息数量（含撤回墓碑）。 */
    val messageCount: Int
        @Synchronized get() = messagesById.size

    val conversationCount: Int
        @Synchronized get() = conversations.size

    // ------------------------------------------------------------------ 语料 / 增量更新

    /** 全量替换语料并重建索引（测试与登录后首次加载）。 */
    @Synchronized
    fun rebuild(corpus: SearchCorpus) {
        meId = corpus.meId.ifBlank { ME_ID }
        meName = corpus.meName
        meAvatarPath = corpus.meAvatarPath
        conversations = corpus.conversations
        contacts = corpus.contacts
        virtuals = corpus.virtualContacts
        groups = corpus.groups
        moments = corpus.moments
        messagesById = LinkedHashMap<String, Message>(corpus.messages.size).apply {
            corpus.messages.forEach { put(it.id, it) }
        }
        refreshDirectoryLocked()
        index.rebuild(messagesById.values.toList(), context)
    }

    /** 会话/联系人/虚拟联系人/群/我的资料变化：更新目录并重建消息索引的展示元数据。 */
    @Synchronized
    fun updateDirectory(
        conversations: List<Conversation>,
        contacts: List<Contact>,
        virtualContacts: List<VirtualContact>,
        groups: List<Group>,
        meName: String = this.meName,
        meId: String = this.meId,
        meAvatarPath: String? = this.meAvatarPath,
    ): Boolean {
        val changed = this.conversations != conversations ||
            this.contacts != contacts ||
            this.virtuals != virtualContacts ||
            this.groups != groups ||
            this.meName != meName ||
            this.meId != meId ||
            this.meAvatarPath != meAvatarPath
        if (!changed) return false
        this.conversations = conversations
        this.contacts = contacts
        this.virtuals = virtualContacts
        this.groups = groups
        this.meId = meId.ifBlank { ME_ID }
        this.meName = meName
        this.meAvatarPath = meAvatarPath
        refreshDirectoryLocked()
        index.rebuild(messagesById.values.toList(), context)
        return true
    }

    /** 消息缓存增量同步：新增/变更 upsert，移除 delete；返回是否有变化。 */
    @Synchronized
    fun syncMessages(messages: List<Message>): Boolean {
        var changed = false
        val next = LinkedHashMap<String, Message>(messages.size)
        for (message in messages) {
            next[message.id] = message
            val previous = messagesById[message.id]
            if (previous == null || previous != message) {
                index.upsert(message, context)
                changed = true
            }
        }
        val removed = messagesById.keys.filter { it !in next }
        if (removed.isNotEmpty()) {
            removed.forEach { id ->
                index.remove(id)
                changed = true
            }
        }
        messagesById = next
        return changed
    }

    /** 朋友圈缓存更新；返回是否有变化。 */
    @Synchronized
    fun updateMoments(moments: List<Moment>): Boolean {
        if (this.moments == moments) return false
        this.moments = moments
        return true
    }

    // ------------------------------------------------------------------ 消息搜索

    /** 消息搜索（全会话或按 [MessageSearchQuery.conversationId] 限定会话）。 */
    fun searchMessages(query: MessageSearchQuery): MessageSearchPage = index.search(query)

    // ------------------------------------------------------------------ 全局聚合

    @Synchronized
    fun searchAll(query: GlobalSearchQuery): GlobalSearchResults {
        val text = query.text
        val limit = query.limitPerGroup.coerceAtLeast(0)
        val scope = query.scope
        val all = scope == SearchScope.All

        val messages = if (all || scope == SearchScope.Messages) {
            index.search(
                MessageSearchQuery(
                    text = text,
                    types = query.messageTypes,
                    fromMs = query.fromMs,
                    toMs = query.toMs,
                    includeRecalled = query.includeRecalled,
                    sort = SearchSort.Relevance,
                    offset = query.messageOffset,
                    limit = limit,
                ),
            )
        } else {
            MessageSearchPage.empty(text, query.messageOffset, limit)
        }
        val conversationPage = if (all || scope == SearchScope.Conversations) {
            searchConversations(text, SearchSort.Relevance, query.conversationOffset, limit)
        } else {
            SearchPage.empty<ConversationSearchHit>(query.conversationOffset, limit)
        }
        val contactPage = if (all || scope == SearchScope.Contacts) {
            searchContacts(text, query.contactOffset, limit)
        } else {
            SearchPage.empty<ContactSearchHit>(query.contactOffset, limit)
        }
        val groupPage = if (all || scope == SearchScope.Groups) {
            searchGroups(text, query.groupOffset, limit)
        } else {
            SearchPage.empty<GroupSearchHit>(query.groupOffset, limit)
        }
        val momentPage = if (all || scope == SearchScope.Moments) {
            searchMoments(text, SearchSort.Relevance, query.momentOffset, limit)
        } else {
            SearchPage.empty<MomentSearchHit>(query.momentOffset, limit)
        }
        return GlobalSearchResults(
            query = text,
            messages = messages,
            conversations = conversationPage,
            contacts = contactPage,
            groups = groupPage,
            moments = momentPage,
        )
    }

    // ------------------------------------------------------------------ 会话 / 联系人 / 群 / 动态

    @Synchronized
    fun searchConversations(
        query: String,
        sort: SearchSort = SearchSort.Relevance,
        offset: Int = 0,
        limit: Int = 20,
    ): SearchPage<ConversationSearchHit> {
        val terms = SearchText.terms(query)
        val hits = conversations.mapNotNull { conv ->
            val title = resolveConversationTitle(conv)
            val preview = conv.lastMessagePreview.orEmpty().trim()
            val score = SearchText.score(
                listOf(
                    SearchText.normalize(title) to 3.0,
                    SearchText.normalize(preview) to 1.0,
                ),
                terms,
            ) ?: return@mapNotNull null
            val nameMatches = SearchText.score(listOf(SearchText.normalize(title) to 1.0), terms) != null
            val snippetSource = if (!nameMatches && preview.isNotEmpty()) preview else title
            ConversationSearchHit(
                conversationId = conv.id,
                title = title,
                subtitle = preview,
                avatarPath = conversationAvatar(conv),
                isGroup = conv.kind == ConversationKind.Group,
                isPov = conv.impersonatorId != null,
                lastMessageAt = conv.lastMessageAt,
                unreadCount = conv.unreadCount,
                score = score,
                snippet = SearchText.highlight(snippetSource, query, maxLength = 80, context = 12),
            )
        }
        val sorted = when (sort) {
            SearchSort.Newest -> hits.sortedWith(
                compareByDescending<ConversationSearchHit> { it.lastMessageAt }.thenBy { it.conversationId },
            )
            SearchSort.Oldest -> hits.sortedWith(
                compareBy<ConversationSearchHit> { it.lastMessageAt }.thenBy { it.conversationId },
            )
            SearchSort.Relevance -> hits.sortedWith(
                compareByDescending<ConversationSearchHit> { it.score }
                    .thenByDescending { it.lastMessageAt }
                    .thenBy { it.conversationId },
            )
        }
        return paginate(sorted, offset, limit)
    }

    @Synchronized
    fun searchContacts(query: String, offset: Int = 0, limit: Int = 20): SearchPage<ContactSearchHit> {
        val terms = SearchText.terms(query)
        val hits = contactEntries().mapNotNull { entry ->
            val score = SearchText.score(
                listOf(
                    SearchText.normalize(entry.name) to 3.0,
                    SearchText.normalize(entry.zakId) to 2.0,
                    SearchText.normalize(entry.note) to 1.6,
                    SearchText.normalize(entry.bio) to 1.2,
                ),
                terms,
            ) ?: return@mapNotNull null
            val subtitle = entry.note.trim().ifBlank { entry.bio.trim() }
            val nameMatches = SearchText.score(listOf(SearchText.normalize(entry.name) to 1.0), terms) != null
            val snippetSource = if (!nameMatches && subtitle.isNotEmpty()) subtitle else entry.name
            ContactSearchHit(
                id = entry.id,
                name = entry.name,
                subtitle = subtitle,
                avatarPath = entry.avatarPath,
                isVirtual = entry.isVirtual,
                zakId = entry.zakId,
                score = score,
                snippet = SearchText.highlight(snippetSource, query, maxLength = 80, context = 12),
            )
        }.sortedWith(compareByDescending<ContactSearchHit> { it.score }.thenBy { it.name }.thenBy { it.id })
        return paginate(hits, offset, limit)
    }

    @Synchronized
    fun searchGroups(query: String, offset: Int = 0, limit: Int = 20): SearchPage<GroupSearchHit> {
        val terms = SearchText.terms(query)
        val hits = visibleGroups().mapNotNull { group ->
            val score = SearchText.score(
                listOf(
                    SearchText.normalize(group.name) to 3.0,
                    SearchText.normalize(group.announcement) to 1.0,
                ),
                terms,
            ) ?: return@mapNotNull null
            val memberCount = (group.memberIds + group.ownerId).distinct().size
            val subtitle = group.announcement.trim().ifBlank { "$memberCount 人" }
            val nameMatches = SearchText.score(listOf(SearchText.normalize(group.name) to 1.0), terms) != null
            val snippetSource = if (!nameMatches && group.announcement.isNotBlank()) group.announcement else group.name
            GroupSearchHit(
                groupId = group.id,
                name = group.name,
                subtitle = subtitle,
                memberCount = memberCount,
                score = score,
                snippet = SearchText.highlight(snippetSource, query, maxLength = 80, context = 12),
            )
        }.sortedWith(compareByDescending<GroupSearchHit> { it.score }.thenBy { it.name }.thenBy { it.groupId })
        return paginate(hits, offset, limit)
    }

    @Synchronized
    fun searchMoments(
        query: String,
        sort: SearchSort = SearchSort.Relevance,
        offset: Int = 0,
        limit: Int = 20,
    ): SearchPage<MomentSearchHit> {
        val terms = SearchText.terms(query)
        val hits = moments.mapNotNull { moment ->
            val commentsText = moment.comments.joinToString(" ") { "${it.authorName} ${it.text}" }
            val score = SearchText.score(
                listOf(
                    SearchText.normalize(moment.text) to 3.0,
                    SearchText.normalize(moment.authorName) to 1.5,
                    SearchText.normalize(commentsText) to 1.2,
                    SearchText.normalize(moment.location.orEmpty()) to 1.0,
                ),
                terms,
            ) ?: return@mapNotNull null
            val textMatches = SearchText.score(listOf(SearchText.normalize(moment.text) to 1.0), terms) != null
            val fallback = listOf(moment.authorName.trim(), moment.location.orEmpty().trim())
                .filter { it.isNotEmpty() }
                .joinToString(" ")
            val snippetSource = if (!textMatches && moment.text.isBlank()) fallback else moment.text.ifBlank { fallback }
            MomentSearchHit(
                momentId = moment.id,
                authorId = moment.authorId,
                authorName = moment.authorName.trim(),
                authorAvatarPath = moment.authorAvatarPath,
                createdAt = moment.createdAt,
                score = score,
                snippet = SearchText.highlight(snippetSource, query, maxLength = 90, context = 14),
            )
        }
        val sorted = when (sort) {
            SearchSort.Newest -> hits.sortedWith(
                compareByDescending<MomentSearchHit> { it.createdAt }.thenBy { it.momentId },
            )
            SearchSort.Oldest -> hits.sortedWith(
                compareBy<MomentSearchHit> { it.createdAt }.thenBy { it.momentId },
            )
            SearchSort.Relevance -> hits.sortedWith(
                compareByDescending<MomentSearchHit> { it.score }
                    .thenByDescending { it.createdAt }
                    .thenBy { it.momentId },
            )
        }
        return paginate(sorted, offset, limit)
    }

    // ------------------------------------------------------------------ 建议 / 展示辅助

    /**
     * 搜索建议：空查询返回最近会话/联系人/群的名称；非空查询返回包含关键词的联系人/群/会话/发送者/作者名。
     * 与查询完全相同的候选会被排除。
     */
    @Synchronized
    fun suggestions(query: String, limit: Int = 6): List<SearchSuggestion> {
        if (limit <= 0) return emptyList()
        val normalizedQuery = SearchText.normalize(query)
        val seen = LinkedHashSet<String>()
        val out = ArrayList<SearchSuggestion>()
        fun add(text: String, kind: SearchSuggestionKind): Boolean {
            val clean = text.trim()
            if (clean.isEmpty()) return false
            if (normalizedQuery.isNotEmpty() && SearchText.normalize(clean) == normalizedQuery) return false
            if (!seen.add(clean.lowercase(Locale.ROOT))) return false
            out += SearchSuggestion(clean, kind)
            return out.size >= limit
        }
        if (normalizedQuery.isEmpty()) {
            conversations.sortedByDescending { it.lastMessageAt }.forEach { conversation ->
                val kind = if (conversation.kind == ConversationKind.Group) {
                    SearchSuggestionKind.Group
                } else {
                    SearchSuggestionKind.Conversation
                }
                if (add(resolveConversationTitle(conversation), kind)) return out
            }
            contactEntries().sortedByDescending { it.createdAt }.forEach { entry ->
                if (add(entry.name, SearchSuggestionKind.Contact)) return out
            }
            visibleGroups().sortedByDescending { it.updatedAt }.forEach { group ->
                if (add(group.name, SearchSuggestionKind.Group)) return out
            }
            return out
        }

        data class Candidate(
            val text: String,
            val kind: SearchSuggestionKind,
            val startsWith: Boolean,
            val weight: Double,
        )

        val candidates = ArrayList<Candidate>()
        conversations.forEach { conversation ->
            val name = resolveConversationTitle(conversation)
            val normalized = SearchText.normalize(name)
            val index = normalized.indexOf(normalizedQuery)
            if (index >= 0) {
                val kind = if (conversation.kind == ConversationKind.Group) {
                    SearchSuggestionKind.Group
                } else {
                    SearchSuggestionKind.Conversation
                }
                candidates += Candidate(name, kind, index == 0, 1.0)
            }
        }
        contactEntries().forEach { entry ->
            val normalized = SearchText.normalize(entry.name)
            val index = normalized.indexOf(normalizedQuery)
            if (index >= 0) {
                candidates += Candidate(entry.name, SearchSuggestionKind.Contact, index == 0, 1.2)
            } else if (SearchText.normalize("${entry.note} ${entry.bio} ${entry.zakId}").contains(normalizedQuery)) {
                candidates += Candidate(entry.name, SearchSuggestionKind.Contact, false, 0.6)
            }
        }
        visibleGroups().forEach { group ->
            val normalized = SearchText.normalize(group.name)
            val index = normalized.indexOf(normalizedQuery)
            if (index >= 0) candidates += Candidate(group.name, SearchSuggestionKind.Group, index == 0, 1.0)
        }
        senderDisplayNames().forEach { name ->
            val normalized = SearchText.normalize(name)
            val index = normalized.indexOf(normalizedQuery)
            if (index >= 0) candidates += Candidate(name, SearchSuggestionKind.Sender, index == 0, 0.8)
        }
        moments.forEach { moment ->
            val name = moment.authorName.trim()
            if (name.isEmpty()) return@forEach
            val normalized = SearchText.normalize(name)
            val index = normalized.indexOf(normalizedQuery)
            if (index >= 0) candidates += Candidate(name, SearchSuggestionKind.Moment, index == 0, 0.5)
        }
        candidates
            .sortedWith(
                compareBy<Candidate> { !it.startsWith }
                    .thenByDescending { it.weight }
                    .thenBy { it.text.length }
                    .thenBy { it.text },
            )
            .forEach { candidate ->
                if (add(candidate.text, candidate.kind)) return out
            }
        return out
    }

    /** 会话内搜索建议：该会话中发送者昵称与关键词匹配的名字（用于「按发送者筛选」提示）。 */
    @Synchronized
    fun conversationSenderSuggestions(conversationId: String, query: String, limit: Int = 5): List<String> {
        if (conversationId.isBlank() || limit <= 0) return emptyList()
        val normalizedQuery = SearchText.normalize(query)
        if (normalizedQuery.isEmpty()) return emptyList()
        val conversation = conversationById[conversationId]
        val conversationTitle = conversation?.let { resolveConversationTitle(it) }.orEmpty()
        val names = LinkedHashSet<String>()
        messagesById.values
            .asSequence()
            .filter { it.conversationId == conversationId }
            .sortedByDescending { it.createdAt }
            .forEach { message ->
                val impersonating = message.impersonation || message.source == "impersonation"
                val name = when {
                    message.outgoing && !impersonating -> "我"
                    else -> context.senderNames[message.senderId]?.trim()?.takeIf { it.isNotEmpty() }
                        ?: message.senderName.trim().takeIf { it.isNotEmpty() }
                        ?: conversationTitle
                }
                if (name.isNotEmpty() && SearchText.normalize(name).contains(normalizedQuery)) names += name
            }
        return names.take(limit)
    }

    /** 会话展示名（与消息索引/会话结果一致）；找不到时返回 null。 */
    @Synchronized
    fun conversationTitle(conversationId: String): String? =
        conversationById[conversationId]?.let { resolveConversationTitle(it) }

    // ------------------------------------------------------------------ 内部

    private data class ContactEntry(
        val id: String,
        val name: String,
        val note: String,
        val bio: String,
        val avatarPath: String?,
        val isVirtual: Boolean,
        val zakId: String,
        val createdAt: Long,
    )

    private fun <T> paginate(items: List<T>, offset: Int, limit: Int): SearchPage<T> {
        val safeOffset = offset.coerceAtLeast(0)
        val safeLimit = limit.coerceAtLeast(0)
        val slice = items.drop(safeOffset).take(safeLimit)
        return SearchPage(
            items = slice,
            total = items.size,
            offset = safeOffset,
            limit = safeLimit,
            hasMore = safeOffset + slice.size < items.size,
        )
    }

    private fun refreshDirectoryLocked() {
        contactById = contacts.associateBy { it.id }
        virtualById = virtuals.associateBy { it.id }
        groupById = groups.associateBy { it.id }
        conversationById = conversations.associateBy { it.id }
        context = buildContext()
    }

    private fun buildContext(): MessageSearchContext {
        val titles = HashMap<String, String>(conversations.size)
        val groupConversationIds = HashSet<String>()
        conversations.forEach { conversation ->
            titles[conversation.id] = resolveConversationTitle(conversation)
            if (conversation.kind == ConversationKind.Group) groupConversationIds += conversation.id
        }
        val names = HashMap<String, String>()
        val avatars = HashMap<String, String?>()
        contacts.forEach { contact ->
            if (contact.name.isNotBlank()) names[contact.id] = contact.name.trim()
            contact.avatarPath?.takeIf { it.isNotBlank() }?.let { avatars[contact.id] = it }
        }
        virtuals.forEach { virtual ->
            if (virtual.name.isNotBlank()) names[virtual.id] = virtual.name.trim()
            virtual.avatarPath?.takeIf { it.isNotBlank() }?.let { avatars[virtual.id] = it }
        }
        groups.forEach { group ->
            group.memberProfiles.forEach { member ->
                if (member.name.isNotBlank() && member.id !in names) names[member.id] = member.name.trim()
                member.avatarUrl?.takeIf { it.isNotBlank() }?.let { url ->
                    if (member.id !in avatars) avatars[member.id] = url
                }
            }
        }
        if (meId.isNotBlank()) {
            if (meName.isNotBlank()) names[meId] = meName.trim()
            meAvatarPath?.takeIf { it.isNotBlank() }?.let { avatars[meId] = it }
        }
        return MessageSearchContext(
            conversationTitles = titles,
            groupConversationIds = groupConversationIds,
            senderNames = names,
            senderAvatars = avatars,
            meName = meName.trim().ifBlank { "我" },
            meAvatarPath = meAvatarPath,
        )
    }

    private fun resolveConversationTitle(conversation: Conversation): String {
        val peerId = conversation.peerId
        val resolved = when (conversation.kind) {
            ConversationKind.Group ->
                conversation.groupId?.let { groupById[it]?.name } ?: conversation.title
            ConversationKind.Virtual ->
                peerId?.let { virtualById[it]?.name ?: contactById[it]?.name } ?: conversation.title
            ConversationKind.Direct ->
                peerId?.let { contactById[it]?.name ?: virtualById[it]?.name } ?: conversation.title
        }
        return resolved.trim()
            .ifBlank { conversation.title.trim() }
            .ifBlank { "未命名会话" }
    }

    private fun conversationAvatar(conversation: Conversation): String? = when (conversation.kind) {
        ConversationKind.Group -> null
        ConversationKind.Virtual ->
            conversation.peerId?.let { virtualById[it]?.avatarPath ?: contactById[it]?.avatarPath }
                ?: conversation.avatarPath
        ConversationKind.Direct ->
            conversation.peerId?.let { contactById[it]?.avatarPath ?: virtualById[it]?.avatarPath }
                ?: conversation.avatarPath
    }

    private fun contactEntries(): List<ContactEntry> {
        val out = ArrayList<ContactEntry>(contacts.size + virtuals.size)
        val seen = HashSet<String>()
        virtuals.forEach { virtual ->
            if (virtual.isDeleted || !seen.add(virtual.id)) return@forEach
            out += ContactEntry(
                id = virtual.id,
                name = virtual.name,
                note = virtual.note,
                bio = virtual.bio,
                avatarPath = virtual.avatarPath,
                isVirtual = true,
                zakId = virtual.zakId,
                createdAt = virtual.createdAt,
            )
        }
        contacts.forEach { contact ->
            if (!seen.add(contact.id)) return@forEach
            out += ContactEntry(
                id = contact.id,
                name = contact.name,
                note = contact.note,
                bio = contact.bio,
                avatarPath = contact.avatarPath,
                isVirtual = contact.isVirtual || contact.id in virtualById,
                zakId = contact.zakId,
                createdAt = contact.createdAt,
            )
        }
        return out
    }

    private fun visibleGroups(): List<Group> =
        groups.filter { it.ownerId == meId || meId in it.memberIds || meId in it.adminIds }

    private fun senderDisplayNames(): List<String> {
        val names = LinkedHashSet<String>()
        context.senderNames.values.forEach { if (it.isNotBlank()) names += it.trim() }
        if (context.meName.isNotBlank()) names += context.meName.trim()
        messagesById.values.forEach { message ->
            if (message.senderName.isNotBlank()) names += message.senderName.trim()
        }
        return names.toList()
    }
}
