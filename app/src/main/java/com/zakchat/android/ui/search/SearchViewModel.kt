package com.zakchat.android.ui.search

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import com.zakchat.android.AppGraph
import com.zakchat.android.data.local.MessageSearchHit
import com.zakchat.android.data.local.MessageSearchPage
import com.zakchat.android.data.local.MessageSearchQuery
import com.zakchat.android.data.local.SearchHighlightRange
import com.zakchat.android.data.local.SearchMessageType
import com.zakchat.android.data.local.SearchSnippet
import com.zakchat.android.data.local.SearchSort
import com.zakchat.android.data.search.GlobalSearchQuery
import com.zakchat.android.data.search.GlobalSearchResults
import com.zakchat.android.data.search.SearchAggregator
import com.zakchat.android.data.search.SearchPage
import com.zakchat.android.data.search.SearchScope
import com.zakchat.android.data.search.SearchSuggestion
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.ME_ID
import com.zakchat.android.data.model.UserProfile
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.ui.glue.LocalGraph
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.net.URLDecoder
import java.net.URLEncoder
import java.util.Calendar

/**
 * 搜索路由约定（供入口 owner 在 ZakChatApp/ChatScreen/MessagesTab 合入时直接使用）：
 * - `search` / `search?q={query}`：全局搜索页（[GlobalSearchScreen]，可带初始关键词）；
 * - `search/conversation/{conversationId}`：会话内搜索页（[MessageSearchScreen]）；
 * - `chat/{conversationId}?message_id={messageId}`：打开会话并定位高亮到指定消息。
 * 页面也同时暴露回调参数（onOpenMessage/onOpenConversation/...），owner 可二选一接线。
 */
object SearchRoutes {
    const val GLOBAL = "search"

    fun global(query: String? = null): String =
        if (query.isNullOrBlank()) GLOBAL else "$GLOBAL?q=" + URLEncoder.encode(query, "UTF-8")

    fun conversation(conversationId: String): String = "search/conversation/$conversationId"

    fun chatAt(conversationId: String, messageId: String): String =
        "chat/$conversationId?message_id=" + URLEncoder.encode(messageId, "UTF-8")

    /** 解析 `search?q=...` 中的初始关键词；无参数时返回空串。 */
    fun parseGlobalQuery(route: String): String {
        val raw = route.substringAfter("q=", "").substringBefore('&')
        if (raw.isBlank()) return ""
        return runCatching { URLDecoder.decode(raw, "UTF-8") }.getOrDefault("").takeIf { it.isNotBlank() }.orEmpty()
    }

    /** 解析 `chat/{id}?message_id=...` 中的定位消息 id；无参数时返回 null。 */
    fun parseAnchorMessageId(route: String): String? {
        val raw = route.substringAfter("message_id=", "").substringBefore('&')
        if (raw.isBlank()) return null
        return runCatching { URLDecoder.decode(raw, "UTF-8") }.getOrNull()?.takeIf { it.isNotBlank() }
    }
}

/** 时间范围筛选（与消息时间闭区间配合）。 */
enum class SearchTimeRange(val label: String) {
    Any("不限时间"),
    Today("今天"),
    Last7Days("近 7 天"),
    Last30Days("近 30 天"),
    ;

    fun fromMs(nowMs: Long = System.currentTimeMillis()): Long? = when (this) {
        Any -> null
        Today -> startOfDay(nowMs)
        Last7Days -> nowMs - 7L * DAY_MS
        Last30Days -> nowMs - 30L * DAY_MS
    }

    companion object {
        private const val DAY_MS = 24L * 60L * 60L * 1000L

        private fun startOfDay(ms: Long): Long {
            val calendar = Calendar.getInstance()
            calendar.timeInMillis = ms
            calendar.set(Calendar.HOUR_OF_DAY, 0)
            calendar.set(Calendar.MINUTE, 0)
            calendar.set(Calendar.SECOND, 0)
            calendar.set(Calendar.MILLISECOND, 0)
            return calendar.timeInMillis
        }
    }
}

/** 全局搜索页 UI 状态。 */
data class GlobalSearchUiState(
    val query: String = "",
    val scope: SearchScope = SearchScope.All,
    val messageTypes: Set<SearchMessageType> = emptySet(),
    val timeRange: SearchTimeRange = SearchTimeRange.Any,
    val suggestions: List<SearchSuggestion> = emptyList(),
    val isSearching: Boolean = false,
    val indexing: Boolean = true,
    val loadingMore: Boolean = false,
    val hasCompletedSearch: Boolean = false,
    val result: GlobalSearchResults = GlobalSearchResults.empty(""),
    val error: String? = null,
    val actionError: String? = null,
) {
    val hasActiveFilter: Boolean get() = messageTypes.isNotEmpty() || timeRange != SearchTimeRange.Any
    val isActive: Boolean get() = query.isNotBlank() || hasActiveFilter
}

/** 会话内搜索页 UI 状态。 */
data class ConversationSearchUiState(
    val conversationId: String = "",
    val query: String = "",
    val types: Set<SearchMessageType> = emptySet(),
    val timeRange: SearchTimeRange = SearchTimeRange.Any,
    val suggestions: List<String> = emptyList(),
    val history: List<String> = emptyList(),
    val isSearching: Boolean = false,
    val indexing: Boolean = true,
    val loadingMore: Boolean = false,
    val page: MessageSearchPage? = null,
    val error: String? = null,
    val actionError: String? = null,
) {
    val hasActiveFilter: Boolean get() = types.isNotEmpty() || timeRange != SearchTimeRange.Any
    val isActive: Boolean get() = query.isNotBlank() || hasActiveFilter
    val results: List<MessageSearchHit> get() = page?.items.orEmpty()
    val total: Int get() = page?.total ?: 0
    val hasMore: Boolean get() = page?.hasMore == true
}

/** 把 [SearchSnippet] 的高亮区间转成 AnnotatedString（关键词高亮 = 主题色 + 半粗 + 浅底色）。 */
fun highlightedAnnotated(
    snippet: SearchSnippet,
    highlightColor: Color,
    highlightBackground: Color = highlightColor.copy(alpha = 0.14f),
): AnnotatedString {
    if (snippet.highlights.isEmpty()) return AnnotatedString(snippet.text)
    return buildAnnotatedString {
        append(snippet.text)
        val length = snippet.text.length
        snippet.highlights.forEach { range: SearchHighlightRange ->
            val start = range.start.coerceIn(0, length)
            val end = range.endExclusive.coerceIn(start, length)
            if (end > start) {
                addStyle(
                    SpanStyle(
                        color = highlightColor,
                        fontWeight = FontWeight.SemiBold,
                        background = highlightBackground,
                    ),
                    start,
                    end,
                )
            }
        }
    }
}

/**
 * 搜索状态机：收集本地消息/会话/联系人/虚拟联系人/群/朋友圈缓存到 [SearchAggregator]，
 * 负责防抖查询、类型/时间/分组过滤、分页加载更多、建议与历史（持久化到本地 KV）、错误与加载态。
 */
class SearchViewModel(
    private val graph: AppGraph,
    private val scope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Default),
) {
    private data class DirectorySnapshot(
        val conversations: List<Conversation>,
        val contacts: List<Contact>,
        val virtualContacts: List<VirtualContact>,
        val groups: List<Group>,
        val profile: UserProfile,
    )

    private val aggregator = SearchAggregator()

    private val _globalState = MutableStateFlow(GlobalSearchUiState())
    val globalState: StateFlow<GlobalSearchUiState> = _globalState.asStateFlow()

    private val _globalHistory = MutableStateFlow<List<String>>(emptyList())
    val globalHistory: StateFlow<List<String>> = _globalHistory.asStateFlow()

    private val _conversationState = MutableStateFlow(ConversationSearchUiState())
    val conversationState: StateFlow<ConversationSearchUiState> = _conversationState.asStateFlow()

    private var globalJob: Job? = null
    private var conversationJob: Job? = null
    private var globalRequestId = 0L
    private var conversationRequestId = 0L
    @Volatile private var directoryLoaded = false
    @Volatile private var messagesLoaded = false
    @Volatile private var closed = false

    init {
        scope.launch {
            val loaded = withContext(Dispatchers.IO) { readHistory(GLOBAL_HISTORY_KEY) }
            _globalHistory.update { current ->
                if (current.isEmpty()) loaded else (current + loaded).distinct().take(MAX_HISTORY)
            }
        }
        // 目录：会话/联系人/虚拟联系人/群/我的资料（昵称与头像参与展示字段与索引）。
        scope.launch {
            combine(
                graph.chat.conversations,
                graph.contacts.contacts,
                graph.virtualContacts.virtualContacts,
                graph.groups.groups,
                graph.auth.profile,
            ) { conversations, contacts, virtuals, groups, profile ->
                DirectorySnapshot(conversations, contacts, virtuals, groups, profile)
            }.collect { snapshot ->
                val changed = aggregator.updateDirectory(
                    conversations = snapshot.conversations,
                    contacts = snapshot.contacts,
                    virtualContacts = snapshot.virtualContacts,
                    groups = snapshot.groups,
                    meName = snapshot.profile.nickname,
                    meId = snapshot.profile.id.ifBlank { ME_ID },
                    meAvatarPath = snapshot.profile.avatarPath,
                )
                directoryLoaded = true
                markIndexingReady()
                if (changed) onCorpusChanged()
            }
        }
        // 消息缓存：增量同步（新增/变更 upsert、移除 delete）。
        scope.launch {
            graph.chat.messages.collect { messages ->
                val changed = aggregator.syncMessages(messages)
                messagesLoaded = true
                markIndexingReady()
                if (changed) onCorpusChanged()
            }
        }
        // 朋友圈（可选分组）。
        scope.launch {
            graph.moments.moments.collect { moments ->
                val changed = aggregator.updateMoments(moments)
                if (changed) onCorpusChanged()
            }
        }
    }

    // ------------------------------------------------------------------ 全局搜索

    fun onGlobalQueryChange(value: String) {
        val next = value.replace('\n', ' ').take(MAX_QUERY_LENGTH)
        _globalState.update { it.copy(query = next, error = null, actionError = null) }
        refreshGlobalSuggestions(next)
        scheduleGlobalSearch(if (next.isBlank()) 0L else DEBOUNCE_MS)
    }

    fun setGlobalScope(scope: SearchScope) {
        if (_globalState.value.scope == scope) return
        _globalState.update { it.copy(scope = scope, actionError = null) }
        scheduleGlobalSearch(0L)
    }

    fun toggleGlobalType(type: SearchMessageType) {
        _globalState.update { state ->
            val next = if (type in state.messageTypes) state.messageTypes - type else state.messageTypes + type
            state.copy(messageTypes = next, actionError = null)
        }
        scheduleGlobalSearch(0L)
    }

    fun clearGlobalTypes() {
        if (_globalState.value.messageTypes.isEmpty()) return
        _globalState.update { it.copy(messageTypes = emptySet(), actionError = null) }
        scheduleGlobalSearch(0L)
    }

    fun setGlobalTimeRange(range: SearchTimeRange) {
        if (_globalState.value.timeRange == range) return
        _globalState.update { it.copy(timeRange = range, actionError = null) }
        scheduleGlobalSearch(0L)
    }

    fun submitGlobalSearch() {
        val text = _globalState.value.query.trim()
        if (text.isNotEmpty()) addGlobalHistory(text)
        scheduleGlobalSearch(0L)
    }

    fun selectGlobalSuggestion(suggestion: String) {
        val text = suggestion.replace('\n', ' ').trim().take(MAX_QUERY_LENGTH)
        if (text.isEmpty()) return
        _globalState.update { it.copy(query = text, error = null, actionError = null) }
        addGlobalHistory(text)
        refreshGlobalSuggestions(text)
        scheduleGlobalSearch(0L)
    }

    fun selectGlobalHistory(term: String) = selectGlobalSuggestion(term)

    fun retryGlobalSearch() {
        scheduleGlobalSearch(0L)
    }

    /** 点击结果/提交键盘搜索时记录历史。 */
    fun recordGlobalSearch() {
        addGlobalHistory(_globalState.value.query)
    }

    fun addGlobalHistory(term: String = _globalState.value.query) {
        val clean = sanitizeHistoryTerm(term)
        if (clean.isEmpty()) return
        val next = (listOf(clean) + _globalHistory.value.filterNot { it.equals(clean, ignoreCase = true) })
            .take(MAX_HISTORY)
        _globalHistory.value = next
        persistHistoryAsync(GLOBAL_HISTORY_KEY, next)
    }

    fun removeGlobalHistory(term: String) {
        val next = _globalHistory.value.filterNot { it == term }
        _globalHistory.value = next
        persistHistoryAsync(GLOBAL_HISTORY_KEY, next)
    }

    fun clearGlobalHistory() {
        _globalHistory.value = emptyList()
        persistHistoryAsync(GLOBAL_HISTORY_KEY, emptyList())
    }

    /** 加载更多全局结果（按分组）：offset = 当前该组已展示数量。 */
    fun loadMoreGlobal(group: SearchScope) {
        val state = _globalState.value
        if (!state.isActive || state.loadingMore || group == SearchScope.All) return
        val result = state.result
        val hasMore: Boolean
        val offset: Int
        when (group) {
            SearchScope.Messages -> {
                hasMore = result.messages.hasMore
                offset = result.messages.items.size
            }
            SearchScope.Conversations -> {
                hasMore = result.conversations.hasMore
                offset = result.conversations.items.size
            }
            SearchScope.Contacts -> {
                hasMore = result.contacts.hasMore
                offset = result.contacts.items.size
            }
            SearchScope.Groups -> {
                hasMore = result.groups.hasMore
                offset = result.groups.items.size
            }
            SearchScope.Moments -> {
                hasMore = result.moments.hasMore
                offset = result.moments.items.size
            }
            SearchScope.All -> return
        }
        if (!hasMore) return
        val query = buildGlobalQuery(
            state = state,
            messageOffset = if (group == SearchScope.Messages) offset else 0,
            conversationOffset = if (group == SearchScope.Conversations) offset else 0,
            contactOffset = if (group == SearchScope.Contacts) offset else 0,
            groupOffset = if (group == SearchScope.Groups) offset else 0,
            momentOffset = if (group == SearchScope.Moments) offset else 0,
        )
        _globalState.update { it.copy(loadingMore = true, actionError = null) }
        scope.launch {
            try {
                val next = aggregator.searchAll(query)
                _globalState.update { current ->
                    if (!current.sameQueryAs(state)) {
                        current.copy(loadingMore = false)
                    } else {
                        val cur = current.result
                        val merged = when (group) {
                            SearchScope.Messages -> cur.copy(messages = cur.messages.append(next.messages))
                            SearchScope.Conversations -> cur.copy(conversations = cur.conversations.append(next.conversations))
                            SearchScope.Contacts -> cur.copy(contacts = cur.contacts.append(next.contacts))
                            SearchScope.Groups -> cur.copy(groups = cur.groups.append(next.groups))
                            SearchScope.Moments -> cur.copy(moments = cur.moments.append(next.moments))
                            SearchScope.All -> cur
                        }
                        current.copy(loadingMore = false, result = merged, actionError = null)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                _globalState.update { it.copy(loadingMore = false, actionError = "加载更多失败，请重试") }
            }
        }
    }

    private fun scheduleGlobalSearch(debounceMs: Long) {
        globalJob?.cancel()
        val requestId = ++globalRequestId
        val state = _globalState.value
        if (!state.isActive) {
            _globalState.update {
                it.copy(
                    isSearching = false,
                    loadingMore = false,
                    hasCompletedSearch = false,
                    result = GlobalSearchResults.empty(it.query.trim()),
                    error = null,
                    actionError = null,
                )
            }
            return
        }
        _globalState.update { it.copy(isSearching = true, loadingMore = false, error = null, actionError = null) }
        val query = buildGlobalQuery(state)
        globalJob = scope.launch {
            if (debounceMs > 0L) delay(debounceMs)
            ensureActive()
            try {
                val result = withContext(Dispatchers.Default) { aggregator.searchAll(query) }
                ensureActive()
                _globalState.update { current ->
                    if (requestId != globalRequestId) {
                        current
                    } else {
                        current.copy(
                            isSearching = false,
                            hasCompletedSearch = true,
                            result = result,
                            error = null,
                        )
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                if (requestId == globalRequestId) {
                    _globalState.update {
                        it.copy(
                            isSearching = false,
                            hasCompletedSearch = true,
                            error = e.message?.takeIf(String::isNotBlank) ?: "搜索失败",
                        )
                    }
                }
            }
        }
    }

    private fun buildGlobalQuery(
        state: GlobalSearchUiState,
        messageOffset: Int = 0,
        conversationOffset: Int = 0,
        contactOffset: Int = 0,
        groupOffset: Int = 0,
        momentOffset: Int = 0,
    ): GlobalSearchQuery = GlobalSearchQuery(
        text = state.query.trim(),
        scope = state.scope,
        messageTypes = state.messageTypes,
        fromMs = state.timeRange.fromMs(),
        includeRecalled = SearchMessageType.Recalled in state.messageTypes,
        limitPerGroup = PAGE_SIZE,
        messageOffset = messageOffset,
        conversationOffset = conversationOffset,
        contactOffset = contactOffset,
        groupOffset = groupOffset,
        momentOffset = momentOffset,
    )

    private fun refreshGlobalSuggestions(query: String) {
        val suggestions = runCatching { aggregator.suggestions(query, SUGGESTION_LIMIT) }
            .getOrDefault(emptyList())
            .filterNot { it.text.equals(query.trim(), ignoreCase = true) }
        _globalState.update { if (it.suggestions == suggestions) it else it.copy(suggestions = suggestions) }
    }

    // ------------------------------------------------------------------ 会话内搜索

    /** 绑定当前会话（页面进入时调用一次）；切换会话会重置查询与筛选并加载该会话的搜索历史。 */
    fun bindConversation(conversationId: String) {
        if (conversationId.isBlank()) return
        if (_conversationState.value.conversationId == conversationId) return
        conversationJob?.cancel()
        conversationRequestId++
        _conversationState.value = ConversationSearchUiState(
            conversationId = conversationId,
            indexing = !(directoryLoaded && messagesLoaded),
        )
        scope.launch {
            val loaded = withContext(Dispatchers.IO) { readHistory(conversationHistoryKey(conversationId)) }
            _conversationState.update { state ->
                if (state.conversationId != conversationId) {
                    state
                } else {
                    state.copy(
                        history = if (state.history.isEmpty()) loaded else (state.history + loaded).distinct().take(MAX_HISTORY),
                    )
                }
            }
        }
    }

    fun onConversationQueryChange(value: String) {
        val next = value.replace('\n', ' ').take(MAX_QUERY_LENGTH)
        _conversationState.update { it.copy(query = next, error = null, actionError = null) }
        refreshConversationSuggestions(_conversationState.value.conversationId, next)
        scheduleConversationSearch(if (next.isBlank()) 0L else DEBOUNCE_MS)
    }

    fun toggleConversationType(type: SearchMessageType) {
        val state = _conversationState.value
        val next = if (type in state.types) state.types - type else state.types + type
        _conversationState.update { it.copy(types = next, error = null, actionError = null) }
        scheduleConversationSearch(0L)
    }

    fun clearConversationTypes() {
        if (_conversationState.value.types.isEmpty()) return
        _conversationState.update { it.copy(types = emptySet(), error = null, actionError = null) }
        scheduleConversationSearch(0L)
    }

    fun setConversationTimeRange(range: SearchTimeRange) {
        if (_conversationState.value.timeRange == range) return
        _conversationState.update { it.copy(timeRange = range, error = null, actionError = null) }
        scheduleConversationSearch(0L)
    }

    fun submitConversationSearch() {
        val text = _conversationState.value.query.trim()
        if (text.isNotEmpty()) addConversationHistory(text)
        scheduleConversationSearch(0L)
    }

    fun selectConversationSuggestion(suggestion: String) {
        val text = suggestion.replace('\n', ' ').trim().take(MAX_QUERY_LENGTH)
        if (text.isEmpty()) return
        _conversationState.update { it.copy(query = text, error = null, actionError = null) }
        addConversationHistory(text)
        refreshConversationSuggestions(_conversationState.value.conversationId, text)
        scheduleConversationSearch(0L)
    }

    fun selectConversationHistory(term: String) = selectConversationSuggestion(term)

    fun retryConversationSearch() {
        scheduleConversationSearch(0L)
    }

    fun recordConversationSearch() {
        addConversationHistory(_conversationState.value.query)
    }

    fun addConversationHistory(term: String) {
        val state = _conversationState.value
        val conversationId = state.conversationId
        val clean = sanitizeHistoryTerm(term)
        if (conversationId.isEmpty() || clean.isEmpty()) return
        val next = (listOf(clean) + state.history.filterNot { it.equals(clean, ignoreCase = true) })
            .take(MAX_HISTORY)
        _conversationState.update { current ->
            if (current.conversationId == conversationId) current.copy(history = next) else current
        }
        persistHistoryAsync(conversationHistoryKey(conversationId), next)
    }

    fun clearConversationHistory() {
        val conversationId = _conversationState.value.conversationId
        if (conversationId.isEmpty()) return
        _conversationState.update { it.copy(history = emptyList()) }
        persistHistoryAsync(conversationHistoryKey(conversationId), emptyList())
    }

    fun loadMoreConversationResults() {
        val state = _conversationState.value
        val page = state.page ?: return
        if (!state.isActive || !page.hasMore || state.loadingMore) return
        _conversationState.update { it.copy(loadingMore = true, actionError = null) }
        val query = buildConversationQuery(state, offset = page.items.size)
        scope.launch {
            try {
                val next = aggregator.searchMessages(query)
                _conversationState.update { current ->
                    if (!current.sameQueryAs(state)) {
                        current.copy(loadingMore = false)
                    } else {
                        val curPage = current.page
                        if (curPage == null) {
                            current.copy(loadingMore = false)
                        } else {
                            current.copy(
                                loadingMore = false,
                                page = curPage.append(next),
                                actionError = null,
                            )
                        }
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                _conversationState.update { it.copy(loadingMore = false, actionError = "加载更多失败，请重试") }
            }
        }
    }

    private fun scheduleConversationSearch(debounceMs: Long) {
        conversationJob?.cancel()
        val requestId = ++conversationRequestId
        val state = _conversationState.value
        if (state.conversationId.isBlank() || !state.isActive) {
            _conversationState.update {
                it.copy(
                    isSearching = false,
                    loadingMore = false,
                    page = null,
                    error = null,
                    actionError = null,
                )
            }
            return
        }
        _conversationState.update { it.copy(isSearching = true, loadingMore = false, error = null, actionError = null) }
        val query = buildConversationQuery(state)
        conversationJob = scope.launch {
            if (debounceMs > 0L) delay(debounceMs)
            ensureActive()
            try {
                val page = withContext(Dispatchers.Default) { aggregator.searchMessages(query) }
                ensureActive()
                _conversationState.update { current ->
                    if (requestId != conversationRequestId || current.conversationId != state.conversationId) {
                        current
                    } else {
                        current.copy(isSearching = false, page = page, error = null)
                    }
                }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                if (requestId == conversationRequestId) {
                    _conversationState.update {
                        it.copy(
                            isSearching = false,
                            error = e.message?.takeIf(String::isNotBlank) ?: "搜索失败",
                        )
                    }
                }
            }
        }
    }

    private fun buildConversationQuery(
        state: ConversationSearchUiState,
        offset: Int = 0,
    ): MessageSearchQuery {
        val text = state.query.trim()
        return MessageSearchQuery(
            text = text,
            conversationId = state.conversationId.takeIf { it.isNotBlank() },
            types = state.types,
            fromMs = state.timeRange.fromMs(),
            includeRecalled = SearchMessageType.Recalled in state.types,
            sort = if (text.isBlank()) SearchSort.Newest else SearchSort.Relevance,
            offset = offset,
            limit = PAGE_SIZE,
        )
    }

    private fun refreshConversationSuggestions(conversationId: String, query: String) {
        val q = query.trim()
        val suggestions = if (conversationId.isBlank() || q.isEmpty()) {
            emptyList()
        } else {
            val senderMatches = runCatching { aggregator.conversationSenderSuggestions(conversationId, q, SUGGESTION_LIMIT) }
                .getOrDefault(emptyList())
            val historyMatches = _conversationState.value.history.filter {
                it.contains(q, ignoreCase = true) && !it.equals(q, ignoreCase = true)
            }
            (senderMatches + historyMatches).distinct().take(SUGGESTION_LIMIT)
        }
        _conversationState.update { if (it.suggestions == suggestions) it else it.copy(suggestions = suggestions) }
    }

    // ------------------------------------------------------------------ 语料变更 / 生命周期

    private fun markIndexingReady() {
        if (!directoryLoaded || !messagesLoaded) return
        _globalState.update { if (it.indexing) it.copy(indexing = false) else it }
        _conversationState.update { if (it.indexing) it.copy(indexing = false) else it }
    }

    private fun onCorpusChanged() {
        val global = _globalState.value
        refreshGlobalSuggestions(global.query)
        if (global.isActive) scheduleGlobalSearch(0L)

        val conversation = _conversationState.value
        if (conversation.conversationId.isNotEmpty()) {
            refreshConversationSuggestions(conversation.conversationId, conversation.query)
            if (conversation.isActive) scheduleConversationSearch(0L)
        }
    }

    fun close() {
        if (closed) return
        closed = true
        globalJob?.cancel()
        conversationJob?.cancel()
        scope.cancel()
    }

    // ------------------------------------------------------------------ 历史存取

    private fun readHistory(key: String): List<String> =
        runCatching { graph.store.kvGet(key) }.getOrNull()
            ?.lineSequence()
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() }
            ?.distinct()
            ?.take(MAX_HISTORY)
            ?.toList()
            .orEmpty()

    private fun persistHistoryAsync(key: String, list: List<String>) {
        if (closed) return
        scope.launch {
            withContext(Dispatchers.IO) {
                runCatching {
                    if (list.isEmpty()) {
                        graph.store.kvDelete(key)
                    } else {
                        graph.store.kvPut(key, list.joinToString("\n"))
                    }
                }
            }
        }
    }

    private fun sanitizeHistoryTerm(term: String): String =
        term.replace('\n', ' ').replace('\r', ' ').trim().take(MAX_QUERY_LENGTH)

    private fun conversationHistoryKey(conversationId: String): String = "$CONVERSATION_HISTORY_PREFIX$conversationId"

    private fun GlobalSearchUiState.sameQueryAs(other: GlobalSearchUiState): Boolean =
        query == other.query &&
            scope == other.scope &&
            messageTypes == other.messageTypes &&
            timeRange == other.timeRange

    private fun ConversationSearchUiState.sameQueryAs(other: ConversationSearchUiState): Boolean =
        conversationId == other.conversationId &&
            query == other.query &&
            types == other.types &&
            timeRange == other.timeRange

    private fun MessageSearchPage.append(next: MessageSearchPage): MessageSearchPage = copy(
        items = items + next.items,
        total = next.total,
        limit = next.limit,
        hasMore = next.hasMore,
    )

    private fun <T> SearchPage<T>.append(next: SearchPage<T>): SearchPage<T> = copy(
        items = items + next.items,
        total = next.total,
        limit = next.limit,
        hasMore = next.hasMore,
    )

    companion object {
        private const val GLOBAL_HISTORY_KEY = "search_history_global"
        private const val CONVERSATION_HISTORY_PREFIX = "search_history_conversation_"
        private const val MAX_HISTORY = 10
        private const val MAX_QUERY_LENGTH = 100
        private const val PAGE_SIZE = 20
        private const val SUGGESTION_LIMIT = 6
        private const val DEBOUNCE_MS = 220L
    }
}

/** 页面级 ViewModel 工厂：随页面进入创建、离开释放（收集本地数据流并释放协程）。 */
@Composable
fun rememberSearchViewModel(): SearchViewModel {
    val graph = LocalGraph.current
    val viewModel = remember(graph) { SearchViewModel(graph) }
    DisposableEffect(viewModel) {
        onDispose { viewModel.close() }
    }
    return viewModel
}
