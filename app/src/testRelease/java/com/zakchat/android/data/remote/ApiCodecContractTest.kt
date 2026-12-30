package com.zakchat.android.data.remote

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ApiCodecContractTest {
    @Test
    fun parsesAiConfigMaskedView() {
        val obj = JSONObject("""{"configured":true,"provider":"deepseek","base_url":"https://api.deepseek.com/v1","model":"deepseek-chat","has_key":true,"api_key_last4":"abcd","updated_at":"2026-12-28T10:00:00Z"}""")
        val config = parseAiConfig(obj)
        assertTrue(config.configured)
        assertEquals("deepseek", config.provider)
        assertEquals("deepseek-chat", config.model)
        assertTrue(config.hasKey)
        assertEquals("abcd", config.apiKeyLast4)
        assertTrue((config.updatedAt ?: 0L) > 0)
    }

    @Test
    fun parsesSuggestionsDegradedAndOk() {
        val notConfigured = parseAiSuggestions(JSONObject("""{"status":"ai_not_configured","degraded":true,"items":[],"generated_at":"2026-12-28T10:00:00Z","cached":false}"""))
        assertEquals("ai_not_configured", notConfigured.status)
        assertTrue(notConfigured.degraded)
        assertTrue(notConfigured.items.isEmpty())

        val ok = parseAiSuggestions(JSONObject("""{"status":"ok","degraded":false,"items":[{"title":"回复未读","detail":"有 3 条未读消息","action":"open_chats"}],"generated_at":"2026-12-28T10:00:00Z","cached":true}"""))
        assertEquals("ok", ok.status)
        assertFalse(ok.degraded)
        assertEquals(1, ok.items.size)
        assertEquals("回复未读", ok.items[0].title)
        assertEquals("open_chats", ok.items[0].action)
    }

    @Test
    fun parsesAiStructuredCardsAndReplaceFields() {
        val parsed = parseAiSuggestions(
            JSONObject(
                """
                {
                  "status":"ok","degraded":false,
                  "items":[{"title":"摘要","detail":"兼容旧客户端"}],
                  "cards":[
                    {"id":"focus-card","title":"未读消息","body":"有 2 条新消息等你回复","icon":"message-circle","accent":"accent","action":{"label":"去聊天","route":"open_chats"},"created_at":"2026-12-29T10:00:00Z"},
                    {"id":"mood","title":"今日心情","body":"记录一下此刻","icon":"✨","accent":"accent2","created_at":"2026-12-29T10:00:01Z"},
                    {"id":"plain","title":"简单建议","body":"无动作无图标","action":{"label":"","route":"zk://settings/ai"}}
                  ],
                  "generated_at":"2026-12-29T10:00:00Z","cached":false,"replaced_card_id":"focus-card"
                }
                """.trimIndent(),
            ),
        )
        assertEquals("ok", parsed.status)
        assertEquals(3, parsed.cards.size)
        val first = parsed.cards[0]
        assertEquals("focus-card", first.id)
        assertEquals("未读消息", first.title)
        assertEquals("有 2 条新消息等你回复", first.body)
        assertEquals("message-circle", first.icon)
        assertEquals("accent", first.accent)
        assertEquals("去聊天", first.action?.label)
        assertEquals("open_chats", first.action?.route)
        assertTrue(first.createdAt > 0)
        assertEquals("✨", parsed.cards[1].icon)
        assertEquals("accent2", parsed.cards[1].accent)
        assertEquals(null, parsed.cards[1].action)
        assertEquals("zk://settings/ai", parsed.cards[2].action?.route)
        assertEquals("focus-card", parsed.replacedCardId)
        assertEquals("摘要", parsed.items[0].title)
    }

    @Test
    fun neutralizesRestrictedWordingInApiErrors() {
        val err = ApiException("not_in_conversation", "虚拟联系人不在该会话中，无法代发", httpStatus = 403)
        val msg = err.userMessage()
        assertFalse(msg.contains("虚拟"))
        assertFalse(msg.contains("代发"))
        val login = ApiException("virtual_login_forbidden", "x", httpStatus = 403).userMessage()
        assertFalse(login.contains("虚拟"))
    }

    @Test
    fun parsesAppReleaseWithSnakeAndCamel() {
        val info = parseAppRelease(JSONObject("""{"version_name":"0.1.6","version_code":7,"apk_url":"https://82.156.99.214/api/v1/app/download","sha256":"abc","size":12345,"notes":"修复若干问题","published_at":"2026-12-28T10:00:00Z"}"""))
        assertEquals("0.1.6", info.versionName)
        assertEquals(7, info.versionCode)
        assertEquals("abc", info.sha256)
        assertEquals(12345L, info.size)
        assertTrue(info.notes.isNotBlank())
    }

    @Test
    fun parsesSevenDimPersonaDistillation() {
        val obj = JSONObject(
            """
            {
              "id":"d1","contact_id":"c1","mode":"apply","status":"succeeded","message_count":8,
              "created_at":"2026-12-28T10:00:00Z","finished_at":"2026-12-28T10:00:05Z",
              "trigger_source":"manual","provider":"deepseek","model":"deepseek-chat","attempt_count":1,
              "persona":{
                "name":"小满","tone":"温和","rhythm":"慢","catchphrases":["好呀"],
                "summary":"亲近而稳定","topics":["摄影"],"quirks":["爱用波浪号"],
                "dims":{"closeness":0.8,"initiative":0.4,"stability":0.9,"expressiveness":0.6,"humor":0.3,"boundaries":0.5,"routine":0.7},
                "dim_labels":{"closeness":"亲近度","initiative":"主动度","stability":"情绪稳定","expressiveness":"表达能力","humor":"幽默感","boundaries":"边界感","routine":"生活规律"},
                "source_version":"immortal-skill-7d-v1"
              }
            }
            """.trimIndent(),
        )
        val d = parseDistillation(obj)
        assertNotNull(d.persona)
        val p = d.persona!!
        assertEquals("小满", p.name)
        assertEquals(0.8f, p.dims.closeness, 0.0001f)
        assertEquals(0.7f, p.dims.routine, 0.0001f)
        assertEquals("亲近度", p.dimLabels["closeness"])
        assertEquals(listOf("好呀"), p.catchphrases)
        assertEquals(listOf("爱用波浪号"), p.quirks)
        assertEquals("摄影", p.topics.first())
        assertEquals("manual", d.triggerSource)
        assertEquals(1, d.attemptCount)
    }

    @Test
    fun deletedMessageIsMarkedAndHasTombstoneText() {
        val obj = JSONObject("""{"id":"m1","conversation_id":"c1","seq":3,"sender_id":"u1","content_type":"text","source":"user","deleted":true,"content":null,"attachments":[],"mentions":[],"meta":{},"created_at":"2026-12-28T10:00:00Z"}""")
        val msg = parseMessage(obj, myId = "u2")
        assertTrue(msg.deleted)
        assertEquals("对方撤回了一条消息", msg.text)
        assertTrue(msg.attachments.isEmpty())
    }

    @Test
    fun signedMediaUrlFallsBackToAttachmentRefreshId() {
        val moment = parseMoment(
            JSONObject(
                """{"id":"mo1","content":"hi","visibility":"friends","created_at":"2026-12-28T10:00:00Z","media":[{"attachment_id":"a1","url":"https://82.156.99.214/m/a1?sig=1","position":0,"width":100,"height":100}]}""",
            ),
        )
        assertEquals(1, moment.images.size)
        assertEquals("a1", moment.images[0].remoteId)
        assertEquals("https://82.156.99.214/m/a1?sig=1", moment.images[0].path)
    }

    @Test
    fun stableUrlIsPreferredOverSignedUrl() {
        val moment = parseMoment(
            JSONObject(
                """{"id":"mo2","content":"hi","visibility":"friends","created_at":"2026-12-28T10:00:00Z","media":[{"attachment_id":"a2","url":"https://82.156.99.214/m/a2?sig=old","stable_url":"https://82.156.99.214/api/v1/media/a2/content","position":0}]}""",
            ),
        )
        assertEquals("https://82.156.99.214/api/v1/media/a2/content", moment.images[0].path)
        assertEquals("https://82.156.99.214/api/v1/media/a2/content", moment.images[0].stableUrl)
    }
}
