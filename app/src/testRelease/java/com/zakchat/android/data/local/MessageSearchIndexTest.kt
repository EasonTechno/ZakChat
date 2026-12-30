package com.zakchat.android.data.local

import androidx.compose.ui.graphics.Color
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.Contact
import com.zakchat.android.data.model.Conversation
import com.zakchat.android.data.model.ConversationKind
import com.zakchat.android.data.model.Group
import com.zakchat.android.data.model.GroupMemberInfo
import com.zakchat.android.data.model.Message
import com.zakchat.android.data.model.MessageKind
import com.zakchat.android.data.model.Moment
import com.zakchat.android.data.model.VirtualContact
import com.zakchat.android.data.search.GlobalSearchQuery
import com.zakchat.android.data.search.SearchAggregator
import com.zakchat.android.data.search.SearchCorpus
import com.zakchat.android.data.search.SearchScope
import com.zakchat.android.ui.search.highlightedAnnotated
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.system.measureNanoTime

/**
 * `MessageSearchIndex` / `SearchAggregator` 单元测试：
 * 覆盖中文子串、英文多词、图片文件名/文件、撤回语义、群聊、虚拟联系人与代发消息、
 * 高亮片段、分页、相关度+时间排序、过滤、增量更新/重建、200+ 条性能。
 */
class MessageSearchIndexTest {

    private val baseTime = 1_767_000_000_000L

    private fun message(
        id: String,
        conversationId: String = "c1",
        senderId: String = "u1",
        senderName: String = "张三",
        outgoing: Boolean = false,
        kind: MessageKind = MessageKind.Text,
        text: String = "",
        attachments: List<Attachment> = emptyList(),
        createdAt: Long = baseTime,
        deleted: Boolean = false,
        deleteKind: String? = null,
        source: String = "user",
        impersonation: Boolean = false,
        autoReply: Boolean = false,
    ): Message = Message(
        id = id,
        conversationId = conversationId,
        senderId = senderId,
        senderName = senderName,
        outgoing = outgoing,
        kind = kind,
        text = text,
        attachments = attachments,
        createdAt = createdAt,
        source = source,
        impersonation = impersonation,
        deleted = deleted,
        deleteKind = deleteKind,
        autoReply = autoReply,
    )

    private fun imageAttachment(id: String, name: String) =
        Attachment(id = id, path = "/tmp/$name", name = name, mime = "image/jpeg")

    private fun fileAttachment(id: String, name: String) =
        Attachment(id = id, path = "/tmp/$name", name = name, mime = "application/pdf")

    private val context = MessageSearchContext(
        conversationTitles = mapOf(
            "c1" to "张三",
            "g1" to "产品讨论群",
            "pov1" to "李四",
        ),
        groupConversationIds = setOf("g1"),
        senderNames = mapOf("u1" to "张三", "u2" to "李四", "v1" to "小林", "me" to "我自己"),
        senderAvatars = mapOf("u1" to "/avatar/u1.png", "v1" to "/avatar/v1.png"),
        meName = "我自己",
        meAvatarPath = "/avatar/me.png",
    )

    // ------------------------------------------------------------------ 中文子串 / 高亮

    @Test
    fun chineseSubstringMatchesAndHighlights() {
        val index = MessageSearchIndex()
        index.rebuild(
            listOf(
                message("m1", text = "周末去北京玩", createdAt = baseTime + 1000),
                message("m2", text = "北京烤鸭真好吃", senderId = "u2", senderName = "李四", createdAt = baseTime + 2000),
                message("m3", text = "上海外滩夜景", createdAt = baseTime + 3000),
            ),
            context,
        )
        val page = index.search(MessageSearchQuery(text = "北京", limit = 20))
        assertEquals(2, page.total)
        assertEquals(setOf("m1", "m2"), page.items.map { it.messageId }.toSet())
        // 前缀命中（「北京烤鸭…」）排在中间命中（「…去北京玩」）之前
        assertEquals("m2", page.items.first().messageId)
        page.items.forEach { hit ->
            assertTrue("「北京」应产生高亮片段：${hit.snippet.text}", hit.snippet.highlights.isNotEmpty())
            hit.snippet.highlights.forEach { range ->
                assertEquals("北京", hit.snippet.text.substring(range.start, range.endExclusive))
            }
        }
        // 单字查询走全量扫描回退
        assertEquals(listOf("m2"), index.search(MessageSearchQuery(text = "鸭")).items.map { it.messageId })
        // 反序子串不命中（子串而非任意字符）
        assertTrue(index.search(MessageSearchQuery(text = "京北")).items.isEmpty())
        // 时间过滤为闭区间且与查询组合
        val ranged = index.search(MessageSearchQuery(text = "北京", fromMs = baseTime + 1000, toMs = baseTime + 1000))
        assertEquals(listOf("m1"), ranged.items.map { it.messageId })
    }

    @Test
    fun englishCaseInsensitiveMultiTermAndRelevanceRanking() {
        val index = MessageSearchIndex()
        index.rebuild(
            listOf(
                message("m1", text = "Project Alpha kickoff meeting", createdAt = baseTime + 100),
                message("m2", text = "project status update", createdAt = baseTime + 200),
                message("m3", text = "alpha only", createdAt = baseTime + 300),
                message("m4", text = "PROJECT ALPHA", createdAt = baseTime + 400),
            ),
            context,
        )
        val page = index.search(MessageSearchQuery(text = "project ALPHA"))
        assertEquals(setOf("m1", "m4"), page.items.map { it.messageId }.toSet())
        // 同样相关度下更新的消息在前（相关度 + 时间）
        assertEquals("m4", page.items.first().messageId)
        val m1 = page.items.first { it.messageId == "m1" }
        val highlights = m1.snippet.highlights.map {
            m1.snippet.text.substring(it.start, it.endExclusive).lowercase()
        }
        assertTrue(highlights.containsAll(listOf("project", "alpha")))
        // 多词 AND：只含一个词的 m2/m3 不出现在双词结果中
        assertFalse(page.items.any { it.messageId == "m2" || it.messageId == "m3" })
        // 单词查询：整字段相等（m3）优于子串/词边界（m1/m4）
        val alphaOnly = index.search(MessageSearchQuery(text = "alpha"))
        assertEquals("m3", alphaOnly.items.first().messageId)
        assertEquals(setOf("m1", "m3", "m4"), alphaOnly.items.map { it.messageId }.toSet())
    }

    // ------------------------------------------------------------------ 图片 / 文件 / 类型

    @Test
    fun imageFileNamesCaptionsAndTypeFilters() {
        val index = MessageSearchIndex()
        index.rebuild(
            listOf(
                message(
                    "img1",
                    kind = MessageKind.Image,
                    text = "海边日落",
                    attachments = listOf(imageAttachment("a1", "IMG_20261229_beach.jpg")),
                    createdAt = baseTime + 1,
                ),
                message(
                    "img2",
                    kind = MessageKind.Image,
                    text = "",
                    attachments = listOf(imageAttachment("a2", "screenshot_001.png")),
                    createdAt = baseTime + 2,
                ),
                message(
                    "file1",
                    kind = MessageKind.File,
                    text = "请查收",
                    attachments = listOf(fileAttachment("a3", "季度报告_Q4.pdf")),
                    createdAt = baseTime + 3,
                ),
                message("txt1", kind = MessageKind.Text, text = "明天发布图片和文件", createdAt = baseTime + 4),
            ),
            context,
        )
        // 图片文件名（英文子串）
        val beach = index.search(MessageSearchQuery(text = "beach"))
        assertEquals(listOf("img1"), beach.items.map { it.messageId })
        assertEquals(SearchMessageType.Image, beach.items.first().type)
        assertTrue(beach.items.first().snippet.text.contains("IMG_20261229_beach.jpg"))
        assertTrue(
            beach.items.first().snippet.highlights.any {
                beach.items.first().snippet.text.substring(it.start, it.endExclusive).equals("beach", ignoreCase = true)
            },
        )
        // 图片 caption
        assertEquals(listOf("img1"), index.search(MessageSearchQuery(text = "日落")).items.map { it.messageId })
        // 文件中文文件名与扩展名（多词 AND）
        assertEquals(listOf("file1"), index.search(MessageSearchQuery(text = "季度报告")).items.map { it.messageId })
        assertEquals(listOf("file1"), index.search(MessageSearchQuery(text = "Q4 pdf")).items.map { it.messageId })
        // 类型关键词「图片」+ 类型过滤：只返回图片消息
        val imageOnly = index.search(MessageSearchQuery(text = "图片", types = setOf(SearchMessageType.Image), limit = 10))
        assertEquals(setOf("img1", "img2"), imageOnly.items.map { it.messageId }.toSet())
        // 类型过滤 File + 时间闭区间
        val files = index.search(
            MessageSearchQuery(text = "文件", types = setOf(SearchMessageType.File), fromMs = baseTime + 3, toMs = baseTime + 3),
        )
        assertEquals(listOf("file1"), files.items.map { it.messageId })
        // 文本消息正文含「文件」不因 File 类型过滤被命中
        assertFalse(
            index.search(MessageSearchQuery(text = "明天", types = setOf(SearchMessageType.File))).items
                .any { it.messageId == "txt1" },
        )
        // 空查询 + 类型过滤按时间倒序浏览
        val allImages = index.search(MessageSearchQuery(text = "", types = setOf(SearchMessageType.Image)))
        assertEquals(listOf("img2", "img1"), allImages.items.map { it.messageId })
    }

    // ------------------------------------------------------------------ 撤回 / 删除墓碑

    @Test
    fun recalledMessagesNeverMatchOriginalBodyAndAreMarked() {
        val index = MessageSearchIndex()
        val live = message("m1", text = "普通消息 含关键词", createdAt = baseTime + 1000)
        val recalled = message(
            id = "r1",
            text = "机密口令 abc-123", // 即使旧数据里仍保留正文，索引也不得暴露
            deleted = true,
            deleteKind = "recall",
            createdAt = baseTime + 2000,
        )
        val tombstone = message(
            id = "r2",
            text = "你撤回了一条消息",
            deleted = true,
            deleteKind = "recall",
            createdAt = baseTime + 3000,
        )
        index.rebuild(listOf(live, recalled, tombstone), context)

        // 原始正文不可搜（includeRecalled=true 也不行）
        assertTrue(index.search(MessageSearchQuery(text = "机密口令", includeRecalled = true)).items.isEmpty())
        assertTrue(index.search(MessageSearchQuery(text = "abc-123", includeRecalled = true)).items.isEmpty())
        // 默认搜索不含撤回消息
        assertTrue(index.search(MessageSearchQuery(text = "张三")).items.none { it.recalled })
        // 搜索「撤回」会返回墓碑并标注，片段只显示墓碑
        val recalledPage = index.search(MessageSearchQuery(text = "撤回"))
        assertEquals(setOf("r1", "r2"), recalledPage.items.map { it.messageId }.toSet())
        recalledPage.items.forEach { hit ->
            assertTrue(hit.recalled)
            assertEquals(SearchMessageType.Recalled, hit.type)
            assertEquals("消息已撤回", hit.tombstone)
            assertTrue(hit.snippet.text.contains("撤回"))
            assertFalse(hit.snippet.text.contains("机密口令"))
        }
        // 显式 includeRecalled 时可按发送者命中，片段仍是墓碑
        val bySender = index.search(MessageSearchQuery(text = "张三", includeRecalled = true))
        val r1 = bySender.items.firstOrNull { it.messageId == "r1" }
        assertNotNull(r1)
        assertTrue(r1!!.recalled)
        assertEquals("消息已撤回", r1.snippet.text)
        // 类型筛选 Recalled 只返回墓碑；类型筛选 Text 不因「撤回」关键词带回墓碑
        val onlyRecalled = index.search(MessageSearchQuery(text = "", types = setOf(SearchMessageType.Recalled)))
        assertEquals(setOf("r1", "r2"), onlyRecalled.items.map { it.messageId }.toSet())
        assertTrue(
            index.search(MessageSearchQuery(text = "撤回", types = setOf(SearchMessageType.Text))).items
                .none { it.recalled },
        )
        // 删除墓碑同样按语义标注
        val deletedMsg = message("r3", text = "消息已删除", deleted = true, deleteKind = "delete", createdAt = baseTime + 4000)
        index.upsert(deletedMsg, context)
        val deletedHit = index.search(MessageSearchQuery(text = "已删除", includeRecalled = true))
            .items.firstOrNull { it.messageId == "r3" }
        assertNotNull(deletedHit)
        assertEquals("消息已删除", deletedHit!!.tombstone)
        assertEquals(SearchMessageType.Recalled, deletedHit.type)
    }

    // ------------------------------------------------------------------ 群聊 / 会话内

    @Test
    fun groupChatMatchesGroupNameSenderAndConversationScope() {
        val index = MessageSearchIndex()
        index.rebuild(
            listOf(
                message("g-msg1", conversationId = "g1", senderId = "u2", senderName = "李四", text = "明天十点开会", createdAt = baseTime + 1000),
                message("g-msg2", conversationId = "g1", senderId = "u1", senderName = "张三", text = "收到", createdAt = baseTime + 2000),
                message("d-msg1", conversationId = "c1", senderId = "u1", senderName = "张三", text = "明天见", createdAt = baseTime + 3000),
            ),
            context,
        )
        // 群名命中，结果带群标记与会话名
        val byGroup = index.search(MessageSearchQuery(text = "产品讨论群"))
        assertEquals(setOf("g-msg1", "g-msg2"), byGroup.items.map { it.messageId }.toSet())
        assertTrue(byGroup.items.all { it.isGroup && it.conversationTitle == "产品讨论群" })
        // 群内按发送者昵称命中
        val inGroup = index.search(MessageSearchQuery(text = "李四", conversationId = "g1"))
        assertEquals(listOf("g-msg1"), inGroup.items.map { it.messageId })
        assertEquals("李四", inGroup.items.first().senderName)
        // 会话内过滤
        val inDirect = index.search(MessageSearchQuery(text = "明天", conversationId = "c1"))
        assertEquals(listOf("d-msg1"), inDirect.items.map { it.messageId })
        assertFalse(inDirect.items.first().isGroup)
        // 发送者 ID 过滤（空查询 + 会话 + 发送者）
        val bySenderId = index.search(MessageSearchQuery(text = "", conversationId = "g1", senderId = "u2"))
        assertEquals(listOf("g-msg1"), bySenderId.items.map { it.messageId })
    }

    // ------------------------------------------------------------------ 虚拟联系人 / 代发 / POV

    @Test
    fun virtualAndImpersonatedMessagesSearchLikeNormalConversations() {
        val povConversation = Conversation(
            id = "pov1",
            kind = ConversationKind.Direct,
            peerId = "u2",
            title = "李四",
            impersonatorId = "v1",
            povServerId = "srv-1",
            lastMessagePreview = "周末一起吃饭",
            lastMessageAt = baseTime + 4000,
        )
        val aggregator = SearchAggregator()
        aggregator.rebuild(
            SearchCorpus(
                meId = "me",
                meName = "我自己",
                conversations = listOf(
                    Conversation(id = "c1", kind = ConversationKind.Direct, peerId = "u1", title = "张三"),
                    povConversation,
                ),
                messages = listOf(
                    // 虚拟联系人的回复（普通接收消息）
                    message(
                        "ai-1",
                        conversationId = "c1",
                        senderId = "v1",
                        senderName = "小林",
                        text = "周末一起吃饭吧",
                        source = "ai",
                        autoReply = true,
                        createdAt = baseTime + 1000,
                    ),
                    // owner 代发（POV 会话 outgoing，以虚拟联系人身份落库）
                    message(
                        "pov-1",
                        conversationId = "pov1",
                        senderId = "v1",
                        senderName = "小林",
                        outgoing = true,
                        text = "周末一起吃饭",
                        source = "impersonation",
                        impersonation = true,
                        createdAt = baseTime + 2000,
                    ),
                    message(
                        "pov-2",
                        conversationId = "pov1",
                        senderId = "u2",
                        senderName = "李四",
                        text = "好的，周末见",
                        createdAt = baseTime + 3000,
                    ),
                ),
                contacts = listOf(Contact(id = "u1", name = "张三", note = "同事")),
                virtualContacts = listOf(VirtualContact(id = "v1", name = "小林", note = "老同学", zakId = "lin01")),
                moments = listOf(
                    Moment(
                        id = "mo-1",
                        authorId = "v1",
                        authorName = "小林",
                        text = "周末一起吃饭的约定",
                        createdAt = baseTime + 4000,
                    ),
                ),
            ),
        )
        // 全局搜索：普通会话 + 代发 POV 会话 + 动态均可搜到
        val result = aggregator.searchAll(GlobalSearchQuery(text = "周末", limitPerGroup = 20))
        val messageIds = result.messages.items.map { it.messageId }.toSet()
        assertEquals(setOf("ai-1", "pov-1", "pov-2"), messageIds)
        assertEquals(listOf("mo-1"), result.moments.items.map { it.momentId })
        // POV 会话内搜索一致
        assertEquals(
            setOf("pov-1", "pov-2"),
            aggregator.searchMessages(MessageSearchQuery(text = "周末", conversationId = "pov1")).items
                .map { it.messageId }.toSet(),
        )
        // 虚拟联系人作为普通联系人可搜（无专属标签；isVirtual 仅用于路由）
        val contacts = aggregator.searchContacts("小林")
        assertEquals(listOf("v1"), contacts.items.map { it.id })
        assertTrue(contacts.items.first().isVirtual)
        // POV 会话可被预览与标题搜到
        val conversations = aggregator.searchConversations("周末")
        assertTrue(conversations.items.any { it.conversationId == "pov1" && it.isPov })
        assertEquals(listOf("pov1"), aggregator.searchConversations("李四").items.map { it.conversationId })
        // 结果展示字段不得出现任何专属标签
        val forbidden = listOf("虚拟联系人", "虚拟账号", "AI", "机器人", "代发", "自动回复")
        val displayed = buildList {
            result.messages.items.forEach {
                add(it.senderName)
                add(it.conversationTitle)
                add(it.snippet.text)
                add(it.tombstone.orEmpty())
                add(it.fileName)
            }
            result.conversations.items.forEach {
                add(it.title)
                add(it.subtitle)
                add(it.snippet.text)
            }
            result.contacts.items.forEach {
                add(it.name)
                add(it.subtitle)
                add(it.snippet.text)
            }
            result.moments.items.forEach {
                add(it.authorName)
                add(it.snippet.text)
            }
            result.groups.items.forEach {
                add(it.name)
                add(it.subtitle)
            }
        }
        displayed.filter { it.isNotBlank() }.forEach { text ->
            forbidden.forEach { word ->
                assertFalse("展示文本不应包含专属标签「$word」：$text", text.contains(word))
            }
        }
        // 代发消息的发送者与普通联系人一致
        val povHit = result.messages.items.first { it.messageId == "pov-1" }
        assertEquals("小林", povHit.senderName)
        assertEquals("李四", povHit.conversationTitle)
        assertFalse(povHit.recalled)
    }

    // ------------------------------------------------------------------ 分页 / 排序

    @Test
    fun paginationAndSortingByRelevanceAndTime() {
        val index = MessageSearchIndex()
        val messages = (0 until 45).map { i ->
            message("p-$i", text = "项目进度汇报 第${i}期 keyword${i}", createdAt = baseTime + i * 1000L)
        }
        index.rebuild(messages, context)

        val first = index.search(MessageSearchQuery(text = "项目进度", limit = 10, offset = 0))
        assertEquals(45, first.total)
        assertEquals(10, first.items.size)
        assertTrue(first.hasMore)
        val second = index.search(MessageSearchQuery(text = "项目进度", limit = 10, offset = 10))
        assertEquals(10, second.items.size)
        assertTrue(first.items.map { it.messageId }.intersect(second.items.map { it.messageId }.toSet()).isEmpty())
        val last = index.search(MessageSearchQuery(text = "项目进度", limit = 10, offset = 40))
        assertEquals(5, last.items.size)
        assertFalse(last.hasMore)
        assertTrue(index.search(MessageSearchQuery(text = "项目进度", offset = 100, limit = 10)).items.isEmpty())

        // 分页拼接无漏无重
        val allIds = (0 until 45 step 10).flatMap { offset ->
            index.search(MessageSearchQuery(text = "项目进度", offset = offset, limit = 10)).items.map { it.messageId }
        }
        assertEquals(45, allIds.size)
        assertEquals(45, allIds.toSet().size)

        // 最新 / 最早排序
        val newest = index.search(MessageSearchQuery(text = "项目进度", sort = SearchSort.Newest, limit = 5))
        assertEquals(listOf("p-44", "p-43", "p-42", "p-41", "p-40"), newest.items.map { it.messageId })
        val oldest = index.search(MessageSearchQuery(text = "项目进度", sort = SearchSort.Oldest, limit = 5))
        assertEquals(listOf("p-0", "p-1", "p-2", "p-3", "p-4"), oldest.items.map { it.messageId })

        // 相关度优先于时间：整字段相等的旧消息排在较新的长文本之前
        val rankIndex = MessageSearchIndex()
        rankIndex.rebuild(
            listOf(
                message("exact", text = "合同", createdAt = baseTime + 10),
                message("contains", text = "请查看附件里的合同内容并确认", createdAt = baseTime + 20),
                message("prefix", text = "合同编号 2026", createdAt = baseTime + 30),
            ),
            context,
        )
        val ranked = rankIndex.search(MessageSearchQuery(text = "合同"))
        assertEquals("exact", ranked.items.first().messageId)
        assertEquals(setOf("exact", "contains", "prefix"), ranked.items.map { it.messageId }.toSet())
    }

    @Test
    fun timeAndConversationFiltersAreInclusive() {
        val index = MessageSearchIndex()
        index.rebuild(
            listOf(
                message("t1", text = "日程", createdAt = 1000L),
                message("t2", text = "日程", createdAt = 2000L),
                message("t3", text = "日程", createdAt = 3000L),
                message("t4", conversationId = "g1", text = "日程", createdAt = 2000L),
            ),
            context,
        )
        val middle = index.search(MessageSearchQuery(text = "日程", fromMs = 2000L, toMs = 2000L, conversationId = "c1"))
        assertEquals(setOf("t2"), middle.items.map { it.messageId }.toSet())
        val all = index.search(MessageSearchQuery(text = "日程", fromMs = 1000L, toMs = 3000L))
        assertEquals(4, all.total)
        val inGroup = index.search(MessageSearchQuery(text = "日程", conversationId = "g1"))
        assertEquals(setOf("t4"), inGroup.items.map { it.messageId }.toSet())
    }

    // ------------------------------------------------------------------ 增量更新 / 重建

    @Test
    fun incrementalUpdatesAndFullRebuildStayConsistent() {
        val index = MessageSearchIndex()
        index.rebuild(
            listOf(
                message("m1", text = "初始消息 苹果", createdAt = baseTime + 1),
                message("m2", text = "第二条 香蕉", createdAt = baseTime + 2),
            ),
            context,
        )
        assertEquals(2, index.size)
        assertEquals(listOf("m1"), index.search(MessageSearchQuery(text = "苹果")).items.map { it.messageId })

        // 新增
        index.upsert(message("m3", text = "新增 樱桃", createdAt = baseTime + 3), context)
        assertEquals(3, index.size)
        assertEquals(listOf("m3"), index.search(MessageSearchQuery(text = "樱桃")).items.map { it.messageId })

        // 更新正文：旧词清除，新词可搜
        val updated = message("m2", text = "第二条 西瓜", createdAt = baseTime + 2)
        index.upsert(updated, context)
        assertTrue(index.search(MessageSearchQuery(text = "香蕉")).items.isEmpty())
        assertEquals(listOf("m2"), index.search(MessageSearchQuery(text = "西瓜")).items.map { it.messageId })

        // 撤回更新：正文不可搜，墓碑可搜
        val recalled = message("m1", text = "初始消息 苹果", createdAt = baseTime + 1, deleted = true, deleteKind = "recall")
        index.upsert(recalled, context)
        assertTrue(index.search(MessageSearchQuery(text = "苹果", includeRecalled = true)).items.isEmpty())
        assertEquals(listOf("m1"), index.search(MessageSearchQuery(text = "撤回")).items.map { it.messageId })

        // 删除
        index.remove("m3")
        assertEquals(2, index.size)
        assertTrue(index.search(MessageSearchQuery(text = "樱桃")).items.isEmpty())
        assertFalse(index.contains("m3"))

        // 增量结果与全量重建一致
        val finalMessages = listOf(recalled, updated)
        val incrementalIds = index.search(MessageSearchQuery(text = "", sort = SearchSort.Newest))
            .items.map { it.messageId }
        val fresh = MessageSearchIndex()
        fresh.rebuild(finalMessages, context)
        val rebuiltIds = fresh.search(MessageSearchQuery(text = "", sort = SearchSort.Newest))
            .items.map { it.messageId }
        assertEquals(rebuiltIds, incrementalIds)

        // 清空
        index.clear()
        assertEquals(0, index.size)
        assertTrue(index.search(MessageSearchQuery(text = "西瓜")).items.isEmpty())
    }

    // ------------------------------------------------------------------ 200+ 条与性能

    @Test
    fun twoHundredPlusMessagesSearchUnderTwoHundredMilliseconds() {
        val index = MessageSearchIndex()
        val messages = ArrayList<Message>(260)
        for (i in 0 until 260) {
            val conversationId = when (i % 4) {
                0 -> "c1"
                1 -> "g1"
                2 -> "c1"
                else -> "g1"
            }
            val kind = when (i % 10) {
                3 -> MessageKind.Image
                7 -> MessageKind.File
                else -> MessageKind.Text
            }
            val deleted = i % 37 == 0
            val text = when {
                deleted -> "你撤回了一条消息"
                kind == MessageKind.Image -> "今天拍的照片 ${i}"
                kind == MessageKind.File -> "请查收资料 ${i}"
                else -> when (i % 5) {
                    0 -> "项目周报 第${i}周 需要尽快确认"
                    1 -> "周末一起去看电影 $i"
                    2 -> "Quarterly report $i ready for review"
                    3 -> "系统通知：会议改到下午三点 $i"
                    else -> "日常聊天 北京天气不错 $i"
                }
            }
            val attachments = when (kind) {
                MessageKind.Image -> listOf(imageAttachment("img-$i", "IMG_${i}_旅行.jpg"))
                MessageKind.File -> listOf(fileAttachment("file-$i", "项目文档_${i}.pdf"))
                else -> emptyList()
            }
            messages += message(
                id = "m-$i",
                conversationId = conversationId,
                senderId = if (i % 3 == 0) "u2" else "u1",
                senderName = if (i % 3 == 0) "李四" else "张三",
                kind = kind,
                text = text,
                attachments = attachments,
                createdAt = baseTime + i * 60_000L,
                deleted = deleted,
                deleteKind = if (deleted) "recall" else null,
            )
        }
        index.rebuild(messages, context)
        assertEquals(260, index.size)

        // 预热一次，再逐查询断言 < 200ms
        index.search(MessageSearchQuery(text = "项目周报", limit = 20))
        val queries = listOf(
            "项目周报", "周报", "电影", "quarterly report", "北京 天气", "旅行", "项目文档", "pdf", "李四", "撤回", "会议", "确认",
        )
        queries.forEach { q ->
            var total = 0
            val elapsedMs = measureNanoTime {
                total = index.search(MessageSearchQuery(text = q, limit = 20)).total
            } / 1_000_000.0
            assertTrue("查询「$q」耗时 ${elapsedMs}ms，应 < 200ms", elapsedMs < 200.0)
            assertTrue("查询「$q」应有命中", total > 0)
        }
        // 中文子串命中正确性抽查
        val weekly = index.search(MessageSearchQuery(text = "周报", limit = 100))
        assertTrue(weekly.total > 0)
        weekly.items.forEach { hit ->
            assertTrue(hit.text.contains("周报") || hit.senderName.contains("周报") || hit.conversationTitle.contains("周报"))
        }
        // 撤回墓碑：只命中「撤回」语义；按 Recalled 类型过滤不会带出正文含周报的普通消息
        val recalledHits = index.search(MessageSearchQuery(text = "撤回", limit = 100))
        assertTrue(recalledHits.total > 0)
        assertTrue(recalledHits.items.all { it.recalled })
        assertEquals(0, index.search(MessageSearchQuery(text = "周报", types = setOf(SearchMessageType.Recalled))).total)
        // 图片 / 文件类型过滤
        val images = index.search(MessageSearchQuery(text = "旅行", types = setOf(SearchMessageType.Image), limit = 100))
        assertTrue(images.total > 0)
        assertTrue(images.items.all { it.type == SearchMessageType.Image })
        val files = index.search(MessageSearchQuery(text = "项目文档", types = setOf(SearchMessageType.File), limit = 100))
        assertTrue(files.total > 0)
        assertTrue(files.items.all { it.type == SearchMessageType.File })
    }

    // ------------------------------------------------------------------ 聚合器：分组 / 分页 / 建议

    @Test
    fun aggregatorGroupsResultsPaginatesAndSuggests() {
        val aggregator = SearchAggregator()
        val contacts = (0 until 12).map {
            Contact(
                id = "u$it",
                name = "好友$it",
                note = if (it == 3) "项目伙伴" else "",
                zakId = "zak$it",
                createdAt = baseTime + it,
            )
        }
        val groupMembers = (0 until 5).map { GroupMemberInfo(id = "u$it", name = "好友$it") }
        val groups = listOf(
            Group(
                id = "g1",
                name = "项目攻坚群",
                announcement = "项目周会每周一",
                ownerId = "me",
                memberIds = groupMembers.map { it.id },
                memberProfiles = groupMembers,
                updatedAt = baseTime + 100,
            ),
            Group(
                id = "g2",
                name = "外部群",
                announcement = "项目群公告",
                ownerId = "other",
                memberIds = listOf("other"),
                updatedAt = baseTime + 200,
            ),
        )
        val conversations = listOf(
            Conversation(
                id = "c1",
                kind = ConversationKind.Direct,
                peerId = "u0",
                title = "好友0",
                lastMessagePreview = "项目进度同步",
                lastMessageAt = baseTime + 500,
            ),
            Conversation(
                id = "c2",
                kind = ConversationKind.Direct,
                peerId = "u1",
                title = "好友1",
                lastMessagePreview = "普通问候",
                lastMessageAt = baseTime + 600,
            ),
            Conversation(
                id = "gc1",
                kind = ConversationKind.Group,
                groupId = "g1",
                title = "项目攻坚群",
                lastMessagePreview = "项目周会",
                lastMessageAt = baseTime + 700,
            ),
        )
        val messages = (0 until 25).map { i ->
            message(
                id = "pm-$i",
                conversationId = if (i % 2 == 0) "c1" else "gc1",
                senderId = "u${i % 12}",
                senderName = "好友${i % 12}",
                text = if (i % 3 == 0) "项目进度更新 第${i}条" else "普通消息 ${i}",
                createdAt = baseTime + 1000L + i,
            )
        }
        val moments = listOf(
            Moment(id = "mo-1", authorId = "u0", authorName = "好友0", text = "项目上线了", createdAt = baseTime + 900),
            Moment(id = "mo-2", authorId = "u1", authorName = "好友1", text = "旅游照片", createdAt = baseTime + 901),
        )
        aggregator.rebuild(
            SearchCorpus(
                meId = "me",
                meName = "我",
                conversations = conversations,
                messages = messages,
                contacts = contacts,
                virtualContacts = emptyList(),
                groups = groups,
                moments = moments,
            ),
        )
        val all = aggregator.searchAll(GlobalSearchQuery(text = "项目", limitPerGroup = 10))
        assertEquals("项目", all.query)
        assertEquals(25, aggregator.messageCount)
        assertTrue(all.messages.total > 0)
        assertTrue(all.conversations.items.any { it.conversationId == "c1" })
        assertTrue(all.conversations.items.any { it.conversationId == "gc1" })
        assertTrue(all.contacts.items.any { it.id == "u3" }) // 备注命中
        assertTrue(all.groups.items.any { it.groupId == "g1" })
        assertFalse(all.groups.items.any { it.groupId == "g2" }) // 非成员群不可见
        assertTrue(all.moments.items.any { it.momentId == "mo-1" })
        assertFalse(all.moments.items.any { it.momentId == "mo-2" })
        assertFalse(all.isEmpty)

        // 分组范围：只返回选中的分组
        val messagesOnly = aggregator.searchAll(GlobalSearchQuery(text = "项目", scope = SearchScope.Messages, limitPerGroup = 10))
        assertTrue(messagesOnly.messages.total > 0)
        assertTrue(
            messagesOnly.conversations.items.isEmpty() &&
                messagesOnly.contacts.items.isEmpty() &&
                messagesOnly.groups.items.isEmpty() &&
                messagesOnly.moments.items.isEmpty(),
        )
        val momentsOnly = aggregator.searchAll(GlobalSearchQuery(text = "项目", scope = SearchScope.Moments, limitPerGroup = 10))
        assertEquals(listOf("mo-1"), momentsOnly.moments.items.map { it.momentId })
        assertTrue(momentsOnly.messages.items.isEmpty())

        // 消息分页
        val firstPage = aggregator.searchAll(GlobalSearchQuery(text = "项目", scope = SearchScope.Messages, limitPerGroup = 5, messageOffset = 0))
        assertTrue(firstPage.messages.total > 5)
        assertEquals(5, firstPage.messages.items.size)
        assertTrue(firstPage.messages.hasMore)
        val secondPage = aggregator.searchAll(GlobalSearchQuery(text = "项目", scope = SearchScope.Messages, limitPerGroup = 5, messageOffset = 5))
        assertEquals(5, secondPage.messages.items.size)
        assertTrue(firstPage.messages.items.map { it.messageId }.intersect(secondPage.messages.items.map { it.messageId }.toSet()).isEmpty())

        // 联系人分页
        val contactsPage1 = aggregator.searchContacts("", offset = 0, limit = 5)
        assertEquals(12, contactsPage1.total)
        assertEquals(5, contactsPage1.items.size)
        assertTrue(contactsPage1.hasMore)
        val contactsPage3 = aggregator.searchContacts("", offset = 10, limit = 5)
        assertEquals(2, contactsPage3.items.size)
        assertFalse(contactsPage3.hasMore)

        // 搜索建议：包含关键词、排除与查询完全相同的项
        val suggestions = aggregator.suggestions("项目", limit = 6)
        assertTrue(suggestions.isNotEmpty())
        assertTrue(suggestions.any { it.text.contains("项目") })
        assertTrue(suggestions.none { it.text.equals("项目", ignoreCase = true) })
        assertEquals(3, aggregator.suggestions("", limit = 3).size)

        // 群公告命中、发送者建议、动态排序
        assertTrue(aggregator.searchGroups("周会").items.any { it.groupId == "g1" })
        val senderSuggestions = aggregator.conversationSenderSuggestions("c1", "好友", limit = 5)
        assertTrue(senderSuggestions.isNotEmpty())
        assertTrue(senderSuggestions.all { it.contains("好友") })
        assertEquals(
            listOf("mo-2", "mo-1"),
            aggregator.searchMoments("", SearchSort.Newest, 0, 10).items.map { it.momentId },
        )
        assertEquals("项目攻坚群", aggregator.conversationTitle("gc1"))
    }

    @Test
    fun conversationAndContactSearchMatchTitlePreviewNoteAndZakId() {
        val aggregator = SearchAggregator()
        aggregator.rebuild(
            SearchCorpus(
                meId = "me",
                meName = "我",
                conversations = listOf(
                    Conversation(
                        id = "c1",
                        kind = ConversationKind.Direct,
                        peerId = "u1",
                        title = "张三",
                        lastMessagePreview = "合同已发送",
                        lastMessageAt = baseTime + 100,
                    ),
                    Conversation(
                        id = "c2",
                        kind = ConversationKind.Virtual,
                        peerId = "v1",
                        title = "小林",
                        lastMessagePreview = "合同签好了",
                        lastMessageAt = baseTime + 200,
                    ),
                ),
                contacts = listOf(Contact(id = "u1", name = "张三", zakId = "zhangsan", note = "律师")),
                virtualContacts = listOf(VirtualContact(id = "v1", name = "小林", zakId = "xiaolin", note = "设计师")),
            ),
        )
        // 预览命中，按最新会话排序
        assertEquals(
            listOf("c2", "c1"),
            aggregator.searchConversations("合同", SearchSort.Newest).items.map { it.conversationId },
        )
        val byTitle = aggregator.searchConversations("小林")
        assertEquals(listOf("c2"), byTitle.items.map { it.conversationId })
        assertFalse(byTitle.items.first().isGroup)
        // 联系人按备注 / ZakID 命中；虚拟联系人与普通联系人同构
        val byNote = aggregator.searchContacts("设计师")
        assertEquals(listOf("v1"), byNote.items.map { it.id })
        assertTrue(byNote.items.first().isVirtual)
        assertEquals(listOf("u1"), aggregator.searchContacts("ZHANGSAN").items.map { it.id })
        assertEquals(listOf("v1"), aggregator.searchContacts("小林").items.map { it.id })
    }

    // ------------------------------------------------------------------ 高亮片段 / AnnotatedString

    @Test
    fun highlightHandlesCaseNewlinesOverlapTruncationAndAnnotatedString() {
        val index = MessageSearchIndex()
        val longText = "1234567890 ".repeat(20) + "Project Alpha 在这里 ABCDEFG 1234567890 ".repeat(5)
        val snippet = index.highlight(longText, "project alpha", maxLength = 60, context = 8)
        assertTrue(snippet.text.length <= 62)
        assertTrue(snippet.text.contains("Project Alpha"))
        assertEquals(
            setOf("project", "alpha"),
            snippet.highlights.map { snippet.text.substring(it.start, it.endExclusive).lowercase() }.toSet(),
        )

        // 换行替换为等长空格，高亮区间仍指向原文
        val multiline = index.highlight("第一行\n第二行 项目\n第三行", "项目")
        assertFalse(multiline.text.contains('\n'))
        assertEquals(
            "项目",
            multiline.text.substring(multiline.highlights.first().start, multiline.highlights.first().endExclusive),
        )

        // 重叠/相邻区间合并
        val overlap = index.highlight("北京北京欢迎你", "北京 北京欢迎")
        assertEquals(1, overlap.highlights.size)
        overlap.highlights.forEach { range ->
            assertTrue(range.start >= 0 && range.endExclusive <= overlap.text.length)
        }

        // AnnotatedString 高亮与片段一致
        val annotated = highlightedAnnotated(snippet, Color(0xFF2B6A5A))
        assertEquals(snippet.text, annotated.text)
        assertEquals(snippet.highlights.size, annotated.spanStyles.size)
        snippet.highlights.forEachIndexed { i, range ->
            val span = annotated.spanStyles[i]
            assertEquals(range.start, span.start)
            assertEquals(range.endExclusive, span.end)
        }
    }
}
