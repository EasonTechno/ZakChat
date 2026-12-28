package com.zakchat.android.ui.screens

import com.zakchat.android.data.model.MemorySource
import com.zakchat.android.ui.glue.attachmentIdFromUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AiSettingsHelpersTest {
    @Test
    fun normalizeBaseUrlHandlesTrailingSlashAndMissingVersion() {
        assertEquals("https://api.openai.com/v1", normalizeBaseUrl("openai", "https://api.openai.com/"))
        assertEquals("https://api.openai.com/v1", normalizeBaseUrl("openai", "https://api.openai.com/v1/"))
        assertEquals("https://api.deepseek.com/v1", normalizeBaseUrl("deepseek", "https://api.deepseek.com"))
        assertEquals("https://api.anthropic.com/v1", normalizeBaseUrl("anthropic", "https://api.anthropic.com/v1/messages"))
        assertEquals("https://openrouter.ai/api/v1", normalizeBaseUrl("openrouter", "https://openrouter.ai/api"))
        assertEquals("https://opencode.ai/inference/go/v1", normalizeBaseUrl("opencode", "https://opencode.ai/inference/go"))
        assertEquals("https://example.com/custom", normalizeBaseUrl("custom", "https://example.com/custom/"))
    }

    @Test
    fun testErrorMessageNeverFallsBackToBareHttp400() {
        assertEquals("API Key 无效或无权限，请检查 Key 是否正确", aiTestMessage(false, "invalid_api_key", "HTTP 400"))
        assertTrue(aiTestMessage(false, "provider_http_400", null).contains("HTTP 400"))
        assertEquals("连接成功", aiTestMessage(true, null, "连接成功"))
        assertTrue(aiTestMessage(false, null, "HTTP 400").contains("请检查模型名称与 Base URL"))
    }

    @Test
    fun attachmentIdIsExtractedFromStableAndLegacyUrls() {
        val id = "c85846bf-a2a3-45a7-ae4d-3b8bde59914c"
        assertEquals(id, attachmentIdFromUrl("https://82.156.99.214/api/v1/media/$id/content?token=abc"))
        assertEquals(id, attachmentIdFromUrl("http://82.156.99.214:9000/zakchat-media/u/abc/avatar/$id/avatar.jpg?X-Amz-Signature=x"))
        assertEquals(null, attachmentIdFromUrl("https://example.com/avatar.png"))
    }

    @Test
    fun memorySourceLabelsAreDistinct() {
        assertEquals("手动", MemorySource.fromLabel("manual").displayName)
        assertEquals("代发", MemorySource.fromLabel("impersonation").displayName)
        assertEquals("AI 生成", MemorySource.fromLabel("ai").displayName)
        assertEquals(MemorySource.Ai, MemorySource.fromLabel("ai"))
    }
}
