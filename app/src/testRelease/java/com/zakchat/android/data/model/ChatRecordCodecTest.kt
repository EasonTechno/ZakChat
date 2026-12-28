package com.zakchat.android.data.model

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ChatRecordCodecTest {
    @Test
    fun roundTripKeepsSenderTextAndOutgoingFlag() {
        val record = ChatRecord(
            title = "群聊的聊天记录",
            createdAt = 1700000000000L,
            entries = listOf(
                ChatRecordEntry("张三", "你好", 1700000000001L, outgoing = false, kind = "text"),
                ChatRecordEntry("我", "[图片 ×2]", 1700000000002L, outgoing = true, kind = "image"),
            ),
        )
        val encoded = ChatRecordCodec.encode(record)
        assertTrue(ChatRecordCodec.isRecord(encoded))
        assertTrue(encoded.length <= 3990)
        val decoded = ChatRecordCodec.decode(encoded)
        assertNotNull(decoded)
        assertEquals(record.title, decoded!!.title)
        assertEquals(2, decoded.entries.size)
        assertEquals("张三", decoded.entries[0].sender)
        assertEquals("你好", decoded.entries[0].text)
        assertTrue(decoded.entries[1].outgoing)
        assertEquals("[图片 ×2]", decoded.entries[1].text)
    }

    @Test
    fun previewTitleAndPlainTextAreHumanReadable() {
        val encoded = ChatRecordCodec.encode(
            ChatRecord("和好友的聊天记录", entries = listOf(ChatRecordEntry("我", "明天见"))),
        )
        assertEquals("[聊天记录] 和好友的聊天记录", ChatRecordCodec.previewTitle(encoded))
        val plain = ChatRecordCodec.toPlainText(ChatRecordCodec.decode(encoded)!!)
        assertTrue(plain.contains("我: 明天见"))
        assertFalse(plain.contains(ChatRecordCodec.PREFIX))
    }

    @Test
    fun nonRecordTextDecodesToNull() {
        assertNull(ChatRecordCodec.decode("普通消息"))
        assertFalse(ChatRecordCodec.isRecord("普通消息"))
        assertNull(ChatRecordCodec.decode(ChatRecordCodec.PREFIX + "not-json"))
    }

    @Test
    fun longRecordsStayWithinServerContentLimit() {
        val record = ChatRecord(
            title = "长聊天记录",
            entries = (1..120).map { ChatRecordEntry("成员$it", "很长的一句话".repeat(20), it.toLong()) },
        )
        val encoded = ChatRecordCodec.encode(record)
        assertTrue("encoded length=${encoded.length}", encoded.length <= 3990)
        val decoded = ChatRecordCodec.decode(encoded)
        assertNotNull(decoded)
        assertTrue(decoded!!.entries.isNotEmpty())
    }
}
