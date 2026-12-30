package com.zakchat.android.data.local

import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import java.text.Normalizer
import java.util.Locale

/**
 * 消息搜索的类型筛选（含已撤回/已删除墓碑）。
 */
enum class SearchMessageType(val label: String) {
    Text("文本"),
    Image("图片"),
    File("文件"),
    Voice("语音"),
    System("系统"),
    Recalled("撤回"),
    ;

    companion object {
        fun ofKind(kind: MessageKind): SearchMessageType = when (kind) {
            MessageKind.Text -> Text
            MessageKind.Image -> Image
            MessageKind.File -> File
            MessageKind.Voice -> Voice
            MessageKind.System -> System
        }
    }
}

/** 搜索排序：相关度（含时间衰减）优先，或按消息时间正/倒序。 */
enum class SearchSort { Relevance, Newest, Oldest }

/** 高亮区间：半开区间 [start, endExclusive)，下标位于 [SearchSnippet.text] 中。 */
data class SearchHighlightRange(val start: Int, val endExclusive: Int) {
    init {
        require(start >= 0) { "start must be >= 0" }
        require(endExclusive >= start) { "endExclusive must be >= start" }
    }
}

/** 命中片段与关键词高亮区间；UI 层据此构造 AnnotatedString。 */
data class SearchSnippet(
    val text: String,
    val highlights: List<SearchHighlightRange> = emptyList(),
)

/**
 * 消息索引查询。
 *
 * @param text 查询文本，空白分隔多个关键词（AND）；空字符串表示只按过滤条件浏览。
 * @param conversationId 非空时只查该会话（会话内搜索）。
 * @param types 类型过滤，空集合表示不限类型；包含 [SearchMessageType.Recalled] 时包含撤回/删除墓碑。
 * @param fromMs / toMs 时间范围（闭区间，毫秒时间戳）。
 * @param senderId 发送者过滤（消息 senderId）。
 * @param includeRecalled 是否把已撤回/已删除消息纳入结果；即使为 false，查询本身包含
 *   「撤回/删除」等墓碑词时也会返回并标注 recalled=true。
 * @param sort 排序方式。
 * @param offset / limit 分页参数。
 */
data class MessageSearchQuery(
    val text: String = "",
    val conversationId: String? = null,
    val types: Set<SearchMessageType> = emptySet(),
    val fromMs: Long? = null,
    val toMs: Long? = null,
    val senderId: String? = null,
    val includeRecalled: Boolean = false,
    val sort: SearchSort = SearchSort.Relevance,
    val offset: Int = 0,
    val limit: Int = 20,
)

/** 单条消息命中。展示字段均不含任何来源标签（代发/AI/虚拟联系人结果与普通消息完全一致）。 */
data class MessageSearchHit(
    val messageId: String,
    val conversationId: String,
    val conversationTitle: String,
    val senderId: String,
    val senderName: String,
    val avatarPath: String? = null,
    val outgoing: Boolean = false,
    val isGroup: Boolean = false,
    val kind: MessageKind = MessageKind.Text,
    val type: SearchMessageType = SearchMessageType.Text,
    val recalled: Boolean = false,
    val tombstone: String? = null,
    val text: String = "",
    val fileName: String = "",
    val createdAt: Long = 0L,
    val score: Double = 0.0,
    val snippet: SearchSnippet = SearchSnippet(""),
)

/** 消息搜索结果分页。 */
data class MessageSearchPage(
    val query: String,
    val items: List<MessageSearchHit>,
    val total: Int,
    val offset: Int,
    val limit: Int,
    val hasMore: Boolean,
) {
    companion object {
        fun empty(query: String = "", offset: Int = 0, limit: Int = 0): MessageSearchPage =
            MessageSearchPage(query, emptyList(), 0, offset, limit, false)
    }
}

/**
 * 索引消息时使用的展示上下文：会话名、是否群聊、发送者昵称与头像。
 * 聚合器在会话/联系人/群资料变化时重建这些元数据。
 */
data class MessageSearchContext(
    val conversationTitles: Map<String, String> = emptyMap(),
    val groupConversationIds: Set<String> = emptySet(),
    val senderNames: Map<String, String> = emptyMap(),
    val senderAvatars: Map<String, String?> = emptyMap(),
    val meName: String = "我",
    val meAvatarPath: String? = null,
)

/**
 * 本地消息全文索引（内存倒排，随本地消息缓存增量更新 / 可全量重建）。
 *
 * - 字段：正文、发送者/昵称、会话/群名、附件文件名、消息类型、时间、会话/群；
 * - 中文/英文子串匹配：按字符 2-gram 建倒排（等价 FTS4 trigram 的中文分词能力），
 *   候选集再用精确子串校验，单字查询回退全量扫描；多关键词 AND 组合；
 * - 已撤回/已删除消息只保留墓碑：不索引原始正文与附件名，仅命中墓碑词或显式过滤时返回，
 *   并标记 recalled=true 与墓碑片段；
 * - 排序 = 字段权重 × 匹配质量 + 时间衰减（相关度 + 时间），并支持分页与类型/时间/会话/发送者过滤。
 */
class MessageSearchIndex {

    private data class IndexedEntry(
        val messageId: String,
        val conversationId: String,
        val conversationTitle: String,
        val senderId: String,
        val senderDisplay: String,
        val senderAvatarPath: String?,
        val outgoing: Boolean,
        val isGroup: Boolean,
        val kind: MessageKind,
        val type: SearchMessageType,
        val recalled: Boolean,
        val tombstone: String?,
        val displayText: String,
        val fileName: String,
        val createdAt: Long,
        val bodyNorm: String,
        val fileNameNorm: String,
        val senderNorm: String,
        val conversationNorm: String,
        val typeNorm: String,
        val grams: List<String>,
    )

    private data class Scored(val entry: IndexedEntry, val score: Double)

    private val entries = LinkedHashMap<String, IndexedEntry>()
    private val postings = HashMap<String, MutableSet<String>>()

    /** 当前已索引（含墓碑）的消息数量。 */
    val size: Int
        @Synchronized get() = entries.size

    @Synchronized
    fun contains(messageId: String): Boolean = entries.containsKey(messageId)

    @Synchronized
    fun clear() {
        entries.clear()
        postings.clear()
    }

    /** 全量重建索引（本地消息缓存变化、会话/联系人/群元数据变化时调用）。 */
    @Synchronized
    fun rebuild(messages: List<Message>, context: MessageSearchContext = MessageSearchContext()) {
        entries.clear()
        postings.clear()
        messages.forEach { message -> putLocked(buildEntry(message, context)) }
    }

    /** 增量更新：同一 id 覆盖旧条目。 */
    @Synchronized
    fun upsert(message: Message, context: MessageSearchContext = MessageSearchContext()) {
        removeLocked(message.id)
        putLocked(buildEntry(message, context))
    }

    /** 增量删除（消息被物理删除/清空会话时调用）。 */
    @Synchronized
    fun remove(messageId: String) {
        removeLocked(messageId)
    }

    /** 对任意文本生成高亮片段（用于展示命中摘要）。 */
    fun highlight(text: String, query: String, maxLength: Int = 96, context: Int = 14): SearchSnippet =
        SearchText.highlight(text, query, maxLength, context)

    @Synchronized
    fun search(query: MessageSearchQuery): MessageSearchPage {
        val terms = SearchText.terms(query.text)
        val typeFilter = query.types
        val tombstoneQuery = terms.any { SearchText.isTombstoneTerm(it) }
        val includeRecalled = query.includeRecalled || SearchMessageType.Recalled in typeFilter || tombstoneQuery

        val offset = query.offset.coerceAtLeast(0)
        val limit = query.limit.coerceAtLeast(0)

        // 1. 倒排候选集：多关键词取交集；单字关键词回退全量扫描后再精确校验。
        var candidates: Set<String>? = null
        for (term in terms) {
            if (term.length < 2) continue
            val ids = gramCandidates(term)
            if (ids.isEmpty()) return MessageSearchPage.empty(query.text, offset, limit)
            candidates = if (candidates == null) {
                ids
            } else {
                val intersection = candidates.intersect(ids)
                if (intersection.isEmpty()) return MessageSearchPage.empty(query.text, offset, limit)
                intersection
            }
        }
        val base: Collection<IndexedEntry> = candidates?.mapNotNull { entries[it] } ?: entries.values

        // 2. 过滤 + 精确打分。
        val matched = ArrayList<Scored>(base.size)
        for (entry in base) {
            if (!matchesFilters(entry, query, typeFilter, includeRecalled)) continue
            if (terms.isEmpty()) {
                matched += Scored(entry, 0.0)
                continue
            }
            val score = SearchText.score(fieldsOf(entry), terms) ?: continue
            matched += Scored(entry, score)
        }
        if (matched.isEmpty()) return MessageSearchPage.empty(query.text, offset, limit)

        // 3. 时间衰减（相对结果集中最早/最新消息归一化），与相关度相加（相关度权重更高）。
        val minAt = matched.minOf { it.entry.createdAt }
        val maxAt = matched.maxOf { it.entry.createdAt }
        val span = (maxAt - minAt).toDouble()
        val finalScored = matched.map { scored ->
            val recency = if (span > 0.0) (scored.entry.createdAt - minAt) / span else 1.0
            val finalScore = if (terms.isEmpty()) recency else scored.score + recency * 0.05
            scored.copy(score = finalScore)
        }

        // 4. 排序（相关度 + 时间；同分按时间倒序与 id 稳定排序）。
        val sorted = when (query.sort) {
            SearchSort.Newest -> finalScored.sortedWith(
                compareByDescending<Scored> { it.entry.createdAt }.thenByDescending { it.entry.messageId },
            )
            SearchSort.Oldest -> finalScored.sortedWith(
                compareBy<Scored> { it.entry.createdAt }.thenBy { it.entry.messageId },
            )
            SearchSort.Relevance -> finalScored.sortedWith(
                compareByDescending<Scored> { it.score }
                    .thenByDescending { it.entry.createdAt }
                    .thenBy { it.entry.messageId },
            )
        }

        // 5. 分页与高亮片段。
        val page = sorted.drop(offset).take(limit)
        val items = page.map { it.toHit(query.text) }
        return MessageSearchPage(
            query = query.text,
            items = items,
            total = sorted.size,
            offset = offset,
            limit = limit,
            hasMore = offset + items.size < sorted.size,
        )
    }

    // ------------------------------------------------------------------ 索引写入

    private fun putLocked(entry: IndexedEntry) {
        entries[entry.messageId] = entry
        entry.grams.forEach { gram ->
            postings.getOrPut(gram) { HashSet() }.add(entry.messageId)
        }
    }

    private fun removeLocked(messageId: String) {
        val old = entries.remove(messageId) ?: return
        old.grams.forEach { gram ->
            val set = postings[gram] ?: return@forEach
            set.remove(messageId)
            if (set.isEmpty()) postings.remove(gram)
        }
    }

    private fun gramCandidates(term: String): Set<String> {
        val sets = ArrayList<Set<String>>(term.length - 1)
        var index = 0
        while (index + 1 < term.length) {
            val gram = term.substring(index, index + 2)
            val set = postings[gram] ?: return emptySet()
            sets += set
            index++
        }
        if (sets.isEmpty()) return emptySet()
        sets.sortBy { it.size }
        val result = HashSet<String>(sets.first())
        for (i in 1 until sets.size) {
            result.retainAll(sets[i])
            if (result.isEmpty()) break
        }
        return result
    }

    private fun buildEntry(message: Message, context: MessageSearchContext): IndexedEntry {
        val recalled = message.deleted
        val tombstone = if (recalled) tombstoneFor(message) else null
        val conversationTitle = context.conversationTitles[message.conversationId]
            ?.trim()
            ?.takeIf { it.isNotEmpty() }
            ?: "未命名会话"
        val isGroup = message.conversationId in context.groupConversationIds
        val resolvedName = context.senderNames[message.senderId]?.trim()?.takeIf { it.isNotEmpty() }
            ?: message.senderName.trim().takeIf { it.isNotEmpty() }
        val impersonating = message.impersonation || message.source == "impersonation"
        val asSelf = message.outgoing && !impersonating
        val senderDisplay = when {
            asSelf -> "我"
            resolvedName != null -> resolvedName
            message.senderName.isNotBlank() -> message.senderName.trim()
            else -> conversationTitle
        }
        val senderSearchNames = listOfNotNull(
            senderDisplay,
            message.senderName.trim().takeIf { it.isNotEmpty() },
            resolvedName,
            context.meName.trim().takeIf { it.isNotEmpty() && asSelf },
        ).distinct()
        val senderAvatarPath = if (asSelf) {
            context.meAvatarPath ?: context.senderAvatars[message.senderId]
        } else {
            context.senderAvatars[message.senderId]
        }

        val fileNames = if (recalled) {
            ""
        } else {
            message.attachments
                .mapNotNull { it.name.trim().takeIf(String::isNotEmpty) }
                .distinct()
                .joinToString(" ")
        }
        val displayText = if (recalled) {
            tombstone ?: "消息已撤回"
        } else {
            displayTextFor(message, fileNames)
        }
        val bodyRaw = if (recalled) {
            ""
        } else {
            buildString {
                val caption = message.text.trim()
                if (caption.isNotEmpty()) append(caption)
                if (message.kind != MessageKind.Text && fileNames.isNotEmpty()) {
                    if (isNotEmpty()) append(' ')
                    append(fileNames)
                }
            }
        }
        val typeKeywords = if (recalled) RECALLED_KEYWORDS else kindKeywords(message.kind)
        val bodyNorm = SearchText.normalize(bodyRaw)
        val fileNameNorm = SearchText.normalize(fileNames)
        val senderNorm = SearchText.normalize(senderSearchNames.joinToString(" "))
        val conversationNorm = SearchText.normalize(conversationTitle)
        val typeNorm = SearchText.normalize(typeKeywords)
        val grams = gramsOf(
            if (recalled) {
                listOf(senderNorm, conversationNorm, typeNorm)
            } else {
                listOf(bodyNorm, fileNameNorm, senderNorm, conversationNorm, typeNorm)
            },
        )
        return IndexedEntry(
            messageId = message.id,
            conversationId = message.conversationId,
            conversationTitle = conversationTitle,
            senderId = message.senderId,
            senderDisplay = senderDisplay,
            senderAvatarPath = senderAvatarPath,
            outgoing = message.outgoing,
            isGroup = isGroup,
            kind = message.kind,
            type = if (recalled) SearchMessageType.Recalled else SearchMessageType.ofKind(message.kind),
            recalled = recalled,
            tombstone = tombstone,
            displayText = displayText,
            fileName = fileNames,
            createdAt = message.createdAt,
            bodyNorm = bodyNorm,
            fileNameNorm = fileNameNorm,
            senderNorm = senderNorm,
            conversationNorm = conversationNorm,
            typeNorm = typeNorm,
            grams = grams,
        )
    }

    private fun fieldsOf(entry: IndexedEntry): List<Pair<String, Double>> =
        if (entry.recalled) {
            // 墓碑只允许按发送者/会话/墓碑类型匹配，原始正文与文件名永不进入索引。
            listOf(
                entry.senderNorm to 2.0,
                entry.conversationNorm to 1.2,
                entry.typeNorm to 1.0,
            )
        } else {
            listOf(
                entry.bodyNorm to 3.0,
                entry.fileNameNorm to 2.6,
                entry.senderNorm to 2.0,
                entry.conversationNorm to 1.2,
                entry.typeNorm to 0.7,
            )
        }

    private fun matchesFilters(
        entry: IndexedEntry,
        query: MessageSearchQuery,
        types: Set<SearchMessageType>,
        includeRecalled: Boolean,
    ): Boolean {
        if (query.conversationId != null && entry.conversationId != query.conversationId) return false
        if (query.senderId != null && entry.senderId != query.senderId) return false
        if (query.fromMs != null && entry.createdAt < query.fromMs) return false
        if (query.toMs != null && entry.createdAt > query.toMs) return false
        if (entry.recalled) {
            if (!includeRecalled) return false
            // 类型筛选不含「撤回」时，墓碑不参与（例如只看图片）。
            if (types.isNotEmpty() && SearchMessageType.Recalled !in types) return false
            return true
        }
        if (types.isNotEmpty()) {
            if (types.size == 1 && SearchMessageType.Recalled in types) return false
            val nonRecalled = if (SearchMessageType.Recalled in types) types - SearchMessageType.Recalled else types
            if (entry.type !in nonRecalled) return false
        }
        return true
    }

    private fun Scored.toHit(queryText: String): MessageSearchHit {
        val snippet = SearchText.highlight(entry.displayText, queryText, maxLength = 90, context = 14)
        return MessageSearchHit(
            messageId = entry.messageId,
            conversationId = entry.conversationId,
            conversationTitle = entry.conversationTitle,
            senderId = entry.senderId,
            senderName = entry.senderDisplay,
            avatarPath = entry.senderAvatarPath,
            outgoing = entry.outgoing,
            isGroup = entry.isGroup,
            kind = entry.kind,
            type = entry.type,
            recalled = entry.recalled,
            tombstone = entry.tombstone,
            text = entry.displayText,
            fileName = entry.fileName,
            createdAt = entry.createdAt,
            score = score,
            snippet = snippet,
        )
    }

    companion object {
        private const val RECALLED_KEYWORDS =
            "撤回 已撤回 已删除 删除 消息已撤回 消息已删除 recalled recall deleted delete system 系统"

        internal fun tombstoneFor(message: Message): String = when {
            message.deleteKind == "delete" -> "消息已删除"
            message.deleteKind == "recall" -> "消息已撤回"
            message.text.contains("删除") -> "消息已删除"
            else -> "消息已撤回"
        }

        internal fun kindKeywords(kind: MessageKind): String = when (kind) {
            MessageKind.Text -> "文本 文字 消息 text message"
            MessageKind.Image -> "图片 照片 图像 image photo picture"
            MessageKind.File -> "文件 附件 file attachment"
            MessageKind.Voice -> "语音 audio voice"
            MessageKind.System -> "系统 system"
        }

        internal fun displayTextFor(message: Message, fileNames: String): String {
            val caption = message.text.trim()
            val out = when (message.kind) {
                MessageKind.Text, MessageKind.System -> caption
                MessageKind.Image -> buildString {
                    append("[图片]")
                    if (caption.isNotEmpty()) append(' ').append(caption)
                    if (fileNames.isNotEmpty()) append(' ').append(fileNames)
                }
                MessageKind.File -> buildString {
                    append("[文件]")
                    if (fileNames.isNotEmpty()) append(' ').append(fileNames)
                    if (caption.isNotEmpty()) append(' ').append(caption)
                }
                MessageKind.Voice -> buildString {
                    append("[语音]")
                    if (caption.isNotEmpty()) append(' ').append(caption)
                    if (fileNames.isNotEmpty()) append(' ').append(fileNames)
                }
            }
            return out.ifBlank { "[消息]" }
        }

        private fun gramsOf(fields: List<String>): List<String> {
            val grams = LinkedHashSet<String>()
            for (field in fields) {
                if (field.length < 2) continue
                var i = 0
                while (i + 1 < field.length) {
                    val a = field[i]
                    val b = field[i + 1]
                    if (!a.isWhitespace() && !b.isWhitespace()) {
                        grams += field.substring(i, i + 2)
                    }
                    i++
                }
            }
            return grams.toList()
        }
    }
}

/**
 * 搜索文本工具：归一化、关键词切分、匹配质量打分与高亮片段。
 * 归一化只用于匹配（NFKC + 小写 + 空白折叠）；高亮区间始终落在原始展示文本上。
 */
internal object SearchText {

    private val Whitespace = Regex("\\s+")
    private val TombstoneTerms = listOf("撤回", "删除", "recall", "recalled", "delete", "deleted")

    fun normalize(text: String): String {
        if (text.isEmpty()) return ""
        val normalized = Normalizer.normalize(text, Normalizer.Form.NFKC).lowercase(Locale.ROOT)
        return normalized.replace(Whitespace, " ").trim()
    }

    /** 关键词列表（归一化后的空白分隔词，去重）。 */
    fun terms(query: String): List<String> =
        normalize(query).split(' ').filter { it.isNotEmpty() }.distinct()

    /** 原始关键词（用于在原始文本中定位高亮区间）。 */
    fun rawTerms(query: String): List<String> =
        query.trim().split(Whitespace).filter { it.isNotEmpty() }.distinct()

    fun isTombstoneTerm(normalizedTerm: String): Boolean =
        TombstoneTerms.any { normalizedTerm.contains(it) }

    /**
     * 匹配质量：
     * - 整字段相等 2.0；前缀命中 1.5；词边界命中 1.25；普通子串 1.0；
     * - 同一字段多次出现最多额外 +0.2（封顶 4 次），鼓励高频命中的结果。
     */
    fun matchQuality(haystack: String, term: String): Double {
        if (haystack.isEmpty() || term.isEmpty()) return 0.0
        val first = haystack.indexOf(term)
        if (first < 0) return 0.0
        var quality = when {
            haystack == term -> 2.0
            first == 0 -> 1.5
            isWordBoundary(haystack, first) -> 1.25
            else -> 1.0
        }
        var count = 0
        var from = first
        while (from >= 0 && count < 5) {
            count++
            from = haystack.indexOf(term, from + term.length)
        }
        quality += (count - 1).coerceAtMost(4) * 0.05
        return quality
    }

    /** 所有关键词都需命中至少一个字段（AND）；返回加权得分，任一未命中返回 null。 */
    fun score(fields: List<Pair<String, Double>>, terms: List<String>): Double? {
        if (terms.isEmpty()) return 0.0
        var total = 0.0
        for (term in terms) {
            var best = 0.0
            for ((haystack, weight) in fields) {
                if (haystack.isEmpty()) continue
                val quality = matchQuality(haystack, term)
                if (quality > 0.0) {
                    val weighted = weight * quality
                    if (weighted > best) best = weighted
                }
            }
            if (best <= 0.0) return null
            total += best
        }
        return total
    }

    /**
     * 生成高亮片段：优先保持原文，超出 [maxLength] 时以首个命中为中心截窗口并加省略号；
     * 区间为半开区间，指向返回片段中的原文位置（大小写不敏感，重叠区间会合并）。
     */
    fun highlight(text: String, query: String, maxLength: Int = 96, context: Int = 14): SearchSnippet {
        val source = sanitize(text)
        if (source.isEmpty()) return SearchSnippet("")
        val queryTerms = rawTerms(query)
        var ranges = findRanges(source, queryTerms)
        if (ranges.isEmpty() && queryTerms.isNotEmpty()) {
            val normalizedTerms = terms(query)
            if (normalizedTerms != queryTerms) ranges = findRanges(source, normalizedTerms)
        }
        val limit = maxLength.coerceAtLeast(1)
        if (source.length <= limit) return SearchSnippet(source, ranges)

        val anchor = ranges.firstOrNull()?.start ?: 0
        var start = (anchor - context).coerceAtLeast(0)
        if (start + limit > source.length) start = (source.length - limit).coerceAtLeast(0)
        if (start > 0 && source[start].isLowSurrogate()) start -= 1
        var end = (start + limit).coerceAtMost(source.length)
        if (end < source.length && end > start && source[end - 1].isHighSurrogate()) end -= 1

        val prefix = if (start > 0) "…" else ""
        val suffix = if (end < source.length) "…" else ""
        val body = source.substring(start, end)
        val shifted = ranges.mapNotNull { range ->
            val s = maxOf(range.start, start)
            val e = minOf(range.endExclusive, end)
            if (s >= e) {
                null
            } else {
                SearchHighlightRange(s - start + prefix.length, e - start + prefix.length)
            }
        }
        return SearchSnippet(prefix + body + suffix, shifted)
    }

    private fun isWordBoundary(text: String, index: Int): Boolean {
        if (index <= 0) return true
        val prev = text[index - 1]
        return !prev.isLetterOrDigit()
    }

    /** 控制字符替换为等长空格，保证高亮区间下标不变。 */
    private fun sanitize(text: String): String {
        var needs = false
        for (c in text) {
            if (c == '\n' || c == '\r' || c == '\t') {
                needs = true
                break
            }
        }
        if (!needs) return text
        val chars = CharArray(text.length)
        for (i in text.indices) {
            val c = text[i]
            chars[i] = if (c == '\n' || c == '\r' || c == '\t') ' ' else c
        }
        return String(chars)
    }

    private fun findRanges(source: String, terms: List<String>): List<SearchHighlightRange> {
        if (terms.isEmpty()) return emptyList()
        val raw = ArrayList<SearchHighlightRange>()
        for (term in terms) {
            if (term.isEmpty()) continue
            var from = 0
            while (from < source.length) {
                val index = source.indexOf(term, from, ignoreCase = true)
                if (index < 0) break
                raw += SearchHighlightRange(index, index + term.length)
                from = index + term.length
            }
        }
        if (raw.isEmpty()) return emptyList()
        raw.sortBy { it.start }
        val merged = ArrayList<SearchHighlightRange>(raw.size)
        for (range in raw) {
            val last = merged.lastOrNull()
            if (last != null && range.start <= last.endExclusive) {
                if (range.endExclusive > last.endExclusive) {
                    merged[merged.lastIndex] = SearchHighlightRange(last.start, range.endExclusive)
                }
            } else {
                merged += range
            }
        }
        return merged
    }
}
