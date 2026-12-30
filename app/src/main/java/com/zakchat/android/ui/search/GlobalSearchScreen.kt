package com.zakchat.android.ui.search

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.zakchat.android.data.local.MessageSearchHit
import com.zakchat.android.data.local.SearchMessageType
import com.zakchat.android.data.search.SearchScope
import com.zakchat.android.data.search.SearchSuggestionKind
import com.zakchat.android.ui.glue.LocalNav
import com.zakchat.android.ui.glue.MochiAvatarFor
import com.zakchat.android.ui.glue.Routes
import com.zakchat.android.ui.glue.formatChatTime
import kotlinx.collections.immutable.toImmutableList
import ui.feice.mochi.basic.MochiActivityIndicator
import ui.feice.mochi.basic.MochiButton
import ui.feice.mochi.basic.MochiChip
import ui.feice.mochi.basic.MochiChipGroup
import ui.feice.mochi.basic.MochiEmptyState
import ui.feice.mochi.basic.MochiSearchBar
import ui.feice.mochi.basic.MochiTabRow
import ui.feice.mochi.basic.Text
import ui.feice.mochi.icons.MochiLucideIcon
import ui.feice.mochi.list.MochiListButton
import ui.feice.mochi.list.MochiListDefaults
import ui.feice.mochi.list.MochiListIconTile
import ui.feice.mochi.list.MochiListLeadingStyle
import ui.feice.mochi.list.MochiListRow
import ui.feice.mochi.list.MochiListSection
import ui.feice.mochi.list.MochiListStatusChip
import ui.feice.mochi.list.mochiListDivider
import ui.feice.mochi.list.mochiListSection
import ui.feice.mochi.list.rows
import ui.feice.mochi.navigation.MochiBackButton
import ui.feice.mochi.navigation.MochiLazyCompactTitleScaffold
import ui.feice.mochi.theme.MochiTheme

/**
 * 全局搜索页（TOOL-01 / MSG-01 全局侧）。
 *
 * 入口接线（由入口 owner 合入）：
 * - `ZakChatApp.kt` 的 `ZakChatRoute` 增加 `route == SearchRoutes.GLOBAL -> GlobalSearchScreen()`；
 * - `MessagesTab.kt` 的聊天搜索框改为点击 `nav.push(SearchRoutes.GLOBAL)`（或直接渲染本页）。
 *
 * 结果跳转回调均可选：不传时默认使用 [SearchRoutes.chatAt] / `Routes.chat` / `Routes.contact` /
 * `Routes.virtualProfile` / `Routes.groupSettings` 走现有导航；`onOpenMoment` 需 owner 提供动态详情路由。
 */
@Composable
fun GlobalSearchScreen(
    initialQuery: String = "",
    onBack: (() -> Unit)? = null,
    onOpenMessage: ((conversationId: String, messageId: String) -> Unit)? = null,
    onOpenConversation: ((conversationId: String) -> Unit)? = null,
    onOpenContact: ((contactId: String, isVirtual: Boolean) -> Unit)? = null,
    onOpenGroup: ((groupId: String) -> Unit)? = null,
    onOpenMoment: ((momentId: String) -> Unit)? = null,
    viewModel: SearchViewModel = rememberSearchViewModel(),
) {
    val nav = LocalNav.current
    val back: () -> Unit = onBack ?: { nav.pop() }
    val openMessage: (String, String) -> Unit = onOpenMessage ?: { conversationId, messageId ->
        nav.push(SearchRoutes.chatAt(conversationId, messageId))
    }
    val openConversation: (String) -> Unit = onOpenConversation ?: { conversationId ->
        nav.push(Routes.chat(conversationId))
    }
    val openContact: (String, Boolean) -> Unit = onOpenContact ?: { contactId, isVirtual ->
        nav.push(if (isVirtual) Routes.virtualProfile(contactId) else Routes.contact(contactId))
    }
    val openGroup: (String) -> Unit = onOpenGroup ?: { groupId -> nav.push(Routes.groupSettings(groupId)) }

    val state by viewModel.globalState.collectAsState()
    val history by viewModel.globalHistory.collectAsState()
    val tabs = remember { SearchScope.entries.map { it.label }.toImmutableList() }

    LaunchedEffect(initialQuery) {
        if (initialQuery.isNotBlank() && viewModel.globalState.value.query.isBlank()) {
            viewModel.onGlobalQueryChange(initialQuery)
            viewModel.submitGlobalSearch()
        }
    }

    val subtitle = if (state.isActive && state.hasCompletedSearch && !state.isSearching && state.result.totalCount > 0) {
        "${state.result.totalCount} 条结果"
    } else {
        null
    }

    MochiLazyCompactTitleScaffold(
        title = "搜索",
        subtitle = subtitle,
        navigationIcon = { MochiBackButton(onClick = back) },
        searchBar = {
            MochiSearchBar(
                query = state.query,
                onQueryChange = viewModel::onGlobalQueryChange,
                placeholder = "搜索消息、联系人和群聊",
                onSearch = { viewModel.submitGlobalSearch() },
                onCancel = {
                    viewModel.onGlobalQueryChange("")
                    back()
                },
            )
        },
    ) {
        if (!state.isActive) {
            idleItems(
                history = history,
                suggestions = state.suggestions,
                onSelectHistory = viewModel::selectGlobalHistory,
                onClearHistory = viewModel::clearGlobalHistory,
                onSelectSuggestion = viewModel::selectGlobalSuggestion,
            )
        } else {
            item(key = "global-tabs") {
                MochiTabRow(
                    tabs = tabs,
                    selectedIndex = state.scope.ordinal,
                    onSelect = { index ->
                        viewModel.setGlobalScope(SearchScope.entries.getOrElse(index) { SearchScope.All })
                    },
                    scrollable = tabs.size > 4,
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            if (state.scope == SearchScope.All || state.scope == SearchScope.Messages) {
                item(key = "global-filters") {
                    SearchFilterChips(
                        types = state.messageTypes,
                        timeRange = state.timeRange,
                        onToggleType = viewModel::toggleGlobalType,
                        onClearTypes = viewModel::clearGlobalTypes,
                        onSelectTimeRange = viewModel::setGlobalTimeRange,
                        modifier = Modifier.padding(top = 2.dp),
                    )
                }
            }
            if (state.query.isNotBlank() && state.suggestions.isNotEmpty()) {
                item(key = "global-typed-suggestions") {
                    MochiChipGroup(
                        wrap = false,
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        bleed = 16.dp,
                    ) {
                        state.suggestions.forEach { suggestion ->
                            key("typed-suggestion:${suggestion.kind}:${suggestion.text}") {
                                MochiChip(
                                    label = suggestion.text,
                                    selected = false,
                                    onClick = { viewModel.selectGlobalSuggestion(suggestion.text) },
                                    leadingIcon = { MochiLucideIcon("search", size = 14.dp) },
                                )
                            }
                        }
                    }
                }
            }

            val result = state.result
            when {
                state.error != null -> item(key = "global-error") {
                    SearchErrorState(message = state.error.orEmpty(), onRetry = viewModel::retryGlobalSearch)
                }
                state.isSearching && !state.hasCompletedSearch -> item(key = "global-loading") { SearchLoading() }
                state.indexing && !state.hasCompletedSearch -> item(key = "global-loading") { SearchLoading() }
                !state.hasCompletedSearch -> item(key = "global-loading") { SearchLoading() }
                result.isEmpty && state.isSearching -> item(key = "global-loading") { SearchLoading() }
                result.isEmpty -> item(key = "global-empty") {
                    MochiEmptyState(
                        title = "没有找到相关内容",
                        message = "换个关键词或筛选条件试试",
                        icon = { MochiLucideIcon("search-x", size = 48.dp) },
                    )
                }
                else -> {
                    if (state.isSearching) item(key = "global-refreshing") { SearchLoadingInline() }
                    val all = state.scope == SearchScope.All

                    if ((all || state.scope == SearchScope.Messages) && result.messages.items.isNotEmpty()) {
                        mochiListSection(key = "global-results-messages", header = "消息") {
                            rows(result.messages.items, key = { "m-${it.messageId}" }) { hit ->
                                MessageHitRow(
                                    hit = hit,
                                    showConversation = true,
                                    onClick = {
                                        viewModel.recordGlobalSearch()
                                        openMessage(hit.conversationId, hit.messageId)
                                    },
                                )
                            }
                            if (result.messages.hasMore) {
                                row(key = "more-messages") {
                                    LoadMoreRow(loading = state.loadingMore) {
                                        viewModel.loadMoreGlobal(SearchScope.Messages)
                                    }
                                }
                            }
                        }
                    }
                    if ((all || state.scope == SearchScope.Conversations) && result.conversations.items.isNotEmpty()) {
                        mochiListSection(key = "global-results-conversations", header = "会话") {
                            rows(result.conversations.items, key = { "c-${it.conversationId}" }) { hit ->
                                MochiListRow(
                                    title = hit.title,
                                    subtitle = hit.subtitle.takeIf { it.isNotBlank() },
                                    leading = {
                                        if (hit.isGroup) GroupTile(size = 42.dp) else MochiAvatarFor(hit.title, hit.avatarPath, 42.dp)
                                    },
                                    leadingStyle = MochiListLeadingStyle.Tile,
                                    leadingSize = 42.dp,
                                    chevron = true,
                                    onClick = {
                                        viewModel.recordGlobalSearch()
                                        openConversation(hit.conversationId)
                                    },
                                )
                            }
                            if (result.conversations.hasMore) {
                                row(key = "more-conversations") {
                                    LoadMoreRow(loading = state.loadingMore) {
                                        viewModel.loadMoreGlobal(SearchScope.Conversations)
                                    }
                                }
                            }
                        }
                    }
                    if ((all || state.scope == SearchScope.Contacts) && result.contacts.items.isNotEmpty()) {
                        mochiListSection(key = "global-results-contacts", header = "联系人") {
                            rows(result.contacts.items, key = { "u-${it.id}" }) { hit ->
                                MochiListRow(
                                    title = hit.name,
                                    subtitle = hit.subtitle.takeIf { it.isNotBlank() },
                                    leading = { MochiAvatarFor(hit.name, hit.avatarPath, 42.dp) },
                                    leadingStyle = MochiListLeadingStyle.Tile,
                                    leadingSize = 42.dp,
                                    chevron = true,
                                    onClick = {
                                        viewModel.recordGlobalSearch()
                                        openContact(hit.id, hit.isVirtual)
                                    },
                                )
                            }
                            if (result.contacts.hasMore) {
                                row(key = "more-contacts") {
                                    LoadMoreRow(loading = state.loadingMore) {
                                        viewModel.loadMoreGlobal(SearchScope.Contacts)
                                    }
                                }
                            }
                        }
                    }
                    if ((all || state.scope == SearchScope.Groups) && result.groups.items.isNotEmpty()) {
                        mochiListSection(key = "global-results-groups", header = "群聊") {
                            rows(result.groups.items, key = { "g-${it.groupId}" }) { hit ->
                                MochiListRow(
                                    title = hit.name,
                                    subtitle = hit.subtitle.takeIf { it.isNotBlank() },
                                    leading = { GroupTile(size = 42.dp) },
                                    leadingStyle = MochiListLeadingStyle.Tile,
                                    leadingSize = 42.dp,
                                    chevron = true,
                                    onClick = {
                                        viewModel.recordGlobalSearch()
                                        openGroup(hit.groupId)
                                    },
                                )
                            }
                            if (result.groups.hasMore) {
                                row(key = "more-groups") {
                                    LoadMoreRow(loading = state.loadingMore) {
                                        viewModel.loadMoreGlobal(SearchScope.Groups)
                                    }
                                }
                            }
                        }
                    }
                    if ((all || state.scope == SearchScope.Moments) && result.moments.items.isNotEmpty()) {
                        mochiListSection(key = "global-results-moments", header = "动态") {
                            rows(result.moments.items, key = { "mo-${it.momentId}" }) { hit ->
                                MochiListRow(
                                    title = hit.authorName.ifBlank { "动态" },
                                    subtitle = hit.snippet.text.takeIf { it.isNotBlank() },
                                    leading = { MochiAvatarFor(hit.authorName, hit.authorAvatarPath, 42.dp) },
                                    leadingStyle = MochiListLeadingStyle.Tile,
                                    leadingSize = 42.dp,
                                    chevron = onOpenMoment != null,
                                    onClick = onOpenMoment?.let { callback ->
                                        {
                                            viewModel.recordGlobalSearch()
                                            callback(hit.momentId)
                                        }
                                    },
                                )
                            }
                            if (result.moments.hasMore) {
                                row(key = "more-moments") {
                                    LoadMoreRow(loading = state.loadingMore) {
                                        viewModel.loadMoreGlobal(SearchScope.Moments)
                                    }
                                }
                            }
                        }
                    }
                    if (state.actionError != null) {
                        item(key = "global-action-error") { SearchActionError(state.actionError.orEmpty()) }
                    }
                }
            }
        }
        item(key = "global-bottom-space") { Spacer(Modifier.height(24.dp)) }
    }
}

private fun androidx.compose.foundation.lazy.LazyListScope.idleItems(
    history: List<String>,
    suggestions: List<com.zakchat.android.data.search.SearchSuggestion>,
    onSelectHistory: (String) -> Unit,
    onClearHistory: () -> Unit,
    onSelectSuggestion: (String) -> Unit,
) {
    if (history.isNotEmpty()) {
        item(key = "global-history") {
            MochiListSection(header = "搜索历史") {
                history.forEach { term ->
                    key(term) {
                        MochiListRow(
                            title = term,
                            leading = { MochiLucideIcon("history", size = 20.dp) },
                            onClick = { onSelectHistory(term) },
                        )
                    }
                }
                MochiListButton(
                    text = "清空搜索历史",
                    onClick = onClearHistory,
                    destructive = true,
                    centered = true,
                )
            }
        }
    }
    if (suggestions.isNotEmpty()) {
        item(key = "global-suggestions") {
            MochiListSection(header = "搜索建议") {
                suggestions.forEach { suggestion ->
                    key("${suggestion.kind}:${suggestion.text}") {
                        MochiListRow(
                            title = suggestion.text,
                            leading = { MochiLucideIcon(suggestionIcon(suggestion.kind), size = 20.dp) },
                            chevron = true,
                            onClick = { onSelectSuggestion(suggestion.text) },
                        )
                    }
                }
            }
        }
    }
    if (history.isEmpty() && suggestions.isEmpty()) {
        item(key = "global-idle-empty") {
            MochiEmptyState(
                title = "搜索消息、联系人和群聊",
                icon = { MochiLucideIcon("search", size = 48.dp) },
            )
        }
    }
}

// ------------------------------------------------------------------ 搜索页共用组件（同包内复用）

private val SearchFilterTypes = listOf(
    SearchMessageType.Text,
    SearchMessageType.Image,
    SearchMessageType.File,
    SearchMessageType.Voice,
    SearchMessageType.System,
    SearchMessageType.Recalled,
)

/** 类型 + 时间筛选 chips（全局搜索与会话内搜索共用）。 */
@Composable
internal fun SearchFilterChips(
    types: Set<SearchMessageType>,
    timeRange: SearchTimeRange,
    onToggleType: (SearchMessageType) -> Unit,
    onClearTypes: () -> Unit,
    onSelectTimeRange: (SearchTimeRange) -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        MochiChipGroup(
            wrap = false,
            contentPadding = PaddingValues(horizontal = 16.dp),
            bleed = 16.dp,
        ) {
            key("type-all") {
                MochiChip(
                    label = "全部",
                    selected = types.isEmpty(),
                    onClick = onClearTypes,
                )
            }
            SearchFilterTypes.forEach { type ->
                key("type-${type.name}") {
                    MochiChip(
                        label = type.label,
                        selected = type in types,
                        onClick = { onToggleType(type) },
                        showCheck = true,
                    )
                }
            }
        }
        MochiChipGroup(
            wrap = false,
            contentPadding = PaddingValues(horizontal = 16.dp),
            bleed = 16.dp,
        ) {
            SearchTimeRange.entries.forEach { range ->
                key("time-${range.name}") {
                    MochiChip(
                        label = range.label,
                        selected = timeRange == range,
                        onClick = { onSelectTimeRange(range) },
                    )
                }
            }
        }
    }
}

/** 消息命中行：发送者 + 类型/撤回标记 + 时间 + AnnotatedString 高亮片段 (+ 会话名)。 */
@Composable
internal fun MessageHitRow(
    hit: MessageSearchHit,
    showConversation: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MochiTheme.colorScheme
    val ts = MochiTheme.textStyles
    val highlighted = remember(hit.snippet, cs.primary) {
        highlightedAnnotated(hit.snippet, cs.primary, cs.primary.copy(alpha = 0.14f))
    }
    val avatarSize = 36.dp
    val dividerInset = MochiListDefaults.RowPadding + avatarSize + MochiListDefaults.LeadingGap
    Row(
        modifier = modifier
            .fillMaxWidth()
            .mochiListDivider(dividerInset)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = MochiListDefaults.RowPadding, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(MochiListDefaults.LeadingGap),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        MochiAvatarFor(hit.senderName.ifBlank { hit.conversationTitle }, hit.avatarPath, avatarSize)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = hit.senderName.ifBlank { hit.conversationTitle },
                    style = ts.body,
                    color = cs.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                if (hit.recalled) {
                    MochiListStatusChip(
                        text = "已撤回",
                        containerColor = cs.surfaceContainerHigh,
                        contentColor = cs.onSurfaceVariant,
                    )
                }
                Text(
                    text = formatChatTime(hit.createdAt),
                    style = ts.footnote,
                    color = cs.onSurfaceVariant,
                    maxLines = 1,
                )
            }
            BasicText(
                text = highlighted,
                style = ts.subhead.copy(color = cs.onSurfaceVariant),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            if (showConversation) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    MochiLucideIcon(
                        name = if (hit.isGroup) "users-round" else "message-circle",
                        size = 12.dp,
                        tint = cs.onSurfaceVariant,
                    )
                    Text(
                        text = hit.conversationTitle,
                        style = ts.footnote,
                        color = cs.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }
    }
}

@Composable
internal fun SearchLoading() {
    Box(
        modifier = Modifier.fillMaxWidth().padding(vertical = 36.dp),
        contentAlignment = Alignment.Center,
    ) {
        MochiActivityIndicator(size = 24.dp)
    }
}

@Composable
internal fun SearchLoadingInline() {
    Box(
        modifier = Modifier.fillMaxWidth().padding(vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        MochiActivityIndicator(size = 18.dp)
    }
}

@Composable
internal fun SearchErrorState(message: String, onRetry: () -> Unit) {
    MochiEmptyState(
        title = "搜索失败",
        message = message.take(80),
        icon = { MochiLucideIcon("circle-alert", size = 48.dp) },
        action = {
            MochiButton(onClick = onRetry) {
                Text("重试")
            }
        },
    )
}

@Composable
internal fun SearchActionError(message: String) {
    Text(
        text = message,
        style = MochiTheme.textStyles.footnote,
        color = MochiTheme.colorScheme.error,
        modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 4.dp),
    )
}

@Composable
internal fun LoadMoreRow(loading: Boolean, onClick: () -> Unit) {
    MochiListRow(
        title = "加载更多",
        loading = loading,
        onClick = if (loading) null else onClick,
    )
}

@Composable
internal fun GroupTile(size: Dp) {
    val cs = MochiTheme.colorScheme
    MochiListIconTile(
        containerColor = cs.primary.copy(alpha = 0.14f),
        contentColor = cs.primary,
        size = size,
    ) {
        MochiLucideIcon("users-round", size = 20.dp)
    }
}

private fun suggestionIcon(kind: SearchSuggestionKind): String = when (kind) {
    SearchSuggestionKind.Contact -> "user-round"
    SearchSuggestionKind.Group -> "users-round"
    SearchSuggestionKind.Conversation -> "message-circle"
    SearchSuggestionKind.Sender -> "message-circle"
    SearchSuggestionKind.Moment -> "image"
}
