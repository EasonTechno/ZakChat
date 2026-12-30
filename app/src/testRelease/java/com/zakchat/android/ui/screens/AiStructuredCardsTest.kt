package com.zakchat.android.ui.screens

import com.zakchat.android.data.model.AiSuggestionAction
import com.zakchat.android.data.model.AiSuggestionCard
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AiStructuredCardsTest {
    @Test
    fun parsesWhitelistedActionsOnly() {
        assertEquals(AiCardAction.OpenChats, parseAiCardAction("zk://chats"))
        assertEquals(AiCardAction.OpenChats, parseAiCardAction("open_chats"))
        assertEquals(AiCardAction.OpenMoments, parseAiCardAction("OPEN_MOMENTS"))
        assertEquals(AiCardAction.OpenAiSettings, parseAiCardAction("zk://settings/ai"))
        assertEquals(AiCardAction.OpenNotifications, parseAiCardAction("zk://settings/notifications"))
        assertEquals(AiCardAction.ComposeMoment, parseAiCardAction("zk://moments/compose"))
        assertEquals(AiCardAction.RefreshSuggestions, parseAiCardAction("refresh_suggestions"))
        assertNull(parseAiCardAction("zk://evil"))
        assertNull(parseAiCardAction("https://evil.example"))
        assertNull(parseAiCardAction("javascript:alert(1)"))
        assertNull(parseAiCardAction("zk://settings/ai?x=" + "a".repeat(200)))
    }

    @Test
    fun normalizesCardsAndActions() {
        val cards = listOf(
            AiSuggestionCard(
                id = "unread",
                title = "  有 2 条未读消息  ",
                body = "来自 QA018B 的新消息",
                icon = "message-circle",
                accent = "accent",
                action = AiSuggestionAction(label = "去聊天", route = "open_chats"),
            ),
            AiSuggestionCard(id = "mood", title = "今日心情", body = "记录一下此刻", icon = "✨", accent = "accent2", action = AiSuggestionAction(label = "", route = "zk://moments")),
            AiSuggestionCard(id = "bad-action", title = "安全", body = "未知路由应忽略", action = AiSuggestionAction(label = "点击", route = "zk://evil")),
            AiSuggestionCard(id = "unread", title = "重复 ID", body = "自动去重", accent = "neutral"),
            AiSuggestionCard(id = "empty", title = "   ", body = "  "),
        )
        val normalized = normalizeAiCards(cards)
        assertEquals(4, normalized.size)
        assertEquals("unread", normalized[0].id)
        assertEquals("有 2 条未读消息", normalized[0].title)
        assertEquals("去聊天", normalized[0].actionLabel)
        assertEquals(AiCardAction.OpenChats, normalized[0].action)
        assertEquals("去聊天", aiCardActionLabel(AiCardAction.OpenChats))
        assertEquals(AiCardAccent.Accent2, normalized[1].accent)
        assertEquals("看动态", normalized[1].actionLabel)
        assertEquals(AiCardAction.OpenMoments, normalized[1].action)
        assertNull(normalized[2].action)
        assertNull(normalized[2].actionLabel)
        assertEquals("unread-2", normalized[3].id)
        assertEquals(AiCardAccent.Neutral, normalized[3].accent)
        assertEquals("bubble.left", normalizedAiCardIcon("message-circle"))
        assertEquals("message", normalizedAiCardIcon("message.fill"))
        assertEquals("lightbulb", normalizedAiCardIcon("lightbulb"))
        assertNull(normalizedAiCardIcon("✨"))
        assertNull(normalizedAiCardIcon("not-a-real-symbol"))
        assertNull(normalizedAiCardIcon(null))
        assertEquals(AiCardAccent.Accent, parseAiCardAccent("unknown"))
        assertEquals(AiCardAccent.Neutral, parseAiCardAccent("neutral"))
    }
}
