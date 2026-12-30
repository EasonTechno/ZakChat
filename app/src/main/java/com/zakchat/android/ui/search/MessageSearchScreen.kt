package com.zakchat.android.ui.search

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.ui.glue.LocalGraph
import com.zakchat.android.ui.glue.LocalNav
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiSearchBar
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold

/**
 * 会话内搜索页（MSG-01 会话内侧）。
 *
 * 入口接线（由 WP-2 owner 合入）：
 * - `ChatScreen.kt` 顶栏 `MochiTitleBar(actions = ...)` 增加搜索图标按钮：
 *   `MochiBarIconButton(onClick = { nav.push(SearchRoutes.conversation(conversationId)) }) { MochiLucideIcon("search", contentDescription = "搜索聊天记录") }`
 * - `ZakChatApp.kt` 的 `ZakChatRoute` 增加：
 *   `route.startsWith("search/conversation/") -> MessageSearchScreen(conversationId = route.removePrefix("search/conversation/"))`
 *
 * 点击结果默认跳到 `chat/{conversationId}?message_id={messageId}`（需 ChatScreen 解析参数并定位高亮），
 * 也可通过 `onOpenMessage` 回调由 owner 自行处理。
 */
@Composable
fun MessageSearchScreen(
    conversationId: String,
    onBack: (() -> Unit)? = null,
    onOpenMessage: ((conversationId: String, messageId: String) -> Unit)? = null,
    viewModel: SearchViewModel = rememberSearchViewModel(),
) {
    val graph = LocalGraph.current
    val nav = LocalNav.current
    val back: () -> Unit = onBack ?: { nav.pop() }
    val openMessage: (String, String) -> Unit = onOpenMessage ?: { targetConversationId, messageId ->
        nav.push(SearchRoutes.chatAt(targetConversationId, messageId))
    }

    LaunchedEffect(conversationId) { viewModel.bindConversation(conversationId) }
    val state by viewModel.conversationState.collectAsState()
    val conversations by graph.chat.conversations.collectAsState()
    val contacts by graph.contacts.contacts.collectAsState()
    val virtuals by graph.virtualContacts.virtualContacts.collectAsState()
    val groups by graph.groups.groups.collectAsState()

    val conversation = conversations.firstOrNull { it.id == conversationId }
    val title = remember(conversation, contacts, virtuals, groups) {
        val resolved = if (conversation == null) {
            ""
        } else {
            when (conversation.kind) {
                ConversationKind.Group -> groups.firstOrNull { it.id == conversation.groupId }?.name ?: conversation.title
                ConversationKind.Virtual -> virtuals.firstOrNull { it.id == conversation.peerId }?.name ?: conversation.title
                ConversationKind.Direct -> contacts.firstOrNull { it.id == conversation.peerId }?.name ?: conversation.title
            }
        }
        resolved.trim().ifBlank { "搜索" }
    }
    val subtitle = if (state.isActive && !state.isSearching && state.page != null && state.total > 0) {
        "${state.total} 条结果"
    } else {
        null
    }

    MochiLazyCompactTitleScaffold(
        title = title,
        subtitle = subtitle,
        navigationIcon = { MochiBackButton(onClick = back) },
        searchBar = {
            MochiSearchBar(
                query = state.query,
                onQueryChange = viewModel::onConversationQueryChange,
                placeholder = "搜索聊天记录",
                onSearch = { viewModel.submitConversationSearch() },
                onCancel = {
                    viewModel.onConversationQueryChange("")
                    back()
                },
            )
        },
    ) {
        item(key = "conv-filters") {
            SearchFilterChips(
                types = state.types,
                timeRange = state.timeRange,
                onToggleType = viewModel::toggleConversationType,
                onClearTypes = viewModel::clearConversationTypes,
                onSelectTimeRange = viewModel::setConversationTimeRange,
                modifier = Modifier.padding(top = 2.dp),
            )
        }
        if (state.query.isNotBlank() && state.suggestions.isNotEmpty()) {
            item(key = "conv-typed-suggestions") {
                MochiChipGroup(
                    wrap = false,
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    bleed = 16.dp,
                ) {
                    state.suggestions.forEach { suggestion ->
                        key("conv-suggestion:$suggestion") {
                            MochiChip(
                                label = suggestion,
                                selected = false,
                                onClick = { viewModel.selectConversationSuggestion(suggestion) },
                                leadingIcon = { MochiLucideIcon("search", size = 14.dp) },
                            )
                        }
                    }
                }
            }
        }

        when {
            !state.isActive -> {
                if (state.history.isNotEmpty()) {
                    item(key = "conv-history") {
                        MochiListSection(header = "搜索历史") {
                            state.history.forEach { term ->
                                key(term) {
                                    MochiListRow(
                                        title = term,
                                        leading = { MochiLucideIcon("history", size = 20.dp) },
                                        onClick = { viewModel.selectConversationHistory(term) },
                                    )
                                }
                            }
                            MochiListButton(
                                text = "清空搜索历史",
                                onClick = { viewModel.clearConversationHistory() },
                                destructive = true,
                                centered = true,
                            )
                        }
                    }
                } else {
                    item(key = "conv-idle-empty") {
                        MochiEmptyState(
                            title = "搜索聊天记录",
                            message = "输入关键词查找文字、图片或文件",
                            icon = { MochiLucideIcon("search", size = 48.dp) },
                        )
                    }
                }
            }
            state.error != null -> item(key = "conv-error") {
                SearchErrorState(message = state.error.orEmpty(), onRetry = viewModel::retryConversationSearch)
            }
            state.results.isEmpty() && (state.isSearching || state.indexing || state.page == null) -> {
                item(key = "conv-loading") { SearchLoading() }
            }
            state.page != null && state.results.isEmpty() -> item(key = "conv-empty") {
                MochiEmptyState(
                    title = "没有找到相关消息",
                    message = "换个关键词或筛选条件试试",
                    icon = { MochiLucideIcon("search-x", size = 48.dp) },
                )
            }
            state.results.isNotEmpty() -> {
                if (state.isSearching) item(key = "conv-refreshing") { SearchLoadingInline() }
                mochiListSection(key = "conv-results") {
                    rows(state.results, key = { it.messageId }) { hit ->
                        MessageHitRow(
                            hit = hit,
                            showConversation = false,
                            onClick = {
                                viewModel.recordConversationSearch()
                                openMessage(conversationId, hit.messageId)
                            },
                        )
                    }
                    if (state.hasMore) {
                        row(key = "conv-more") {
                            LoadMoreRow(loading = state.loadingMore) {
                                viewModel.loadMoreConversationResults()
                            }
                        }
                    }
                }
                if (state.actionError != null) {
                    item(key = "conv-action-error") { SearchActionError(state.actionError.orEmpty()) }
                }
            }
            else -> item(key = "conv-loading") { SearchLoading() }
        }
        item(key = "conv-bottom-space") { Spacer(Modifier.height(24.dp)) }
    }
}
