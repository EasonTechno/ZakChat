package com.zakchat.android.data

import com.zakchat.android.data.local.ZakDatabase
import com.zakchat.android.data.remote.HttpZakChatApi
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.IOException

class ServerPolicyTest {
    private val origin = "https://82.156.99.214"
    private val legacy = { error("正式版不得读取旧地址") }

    @Test fun releaseIgnoresLegacySettingsAndSeparatesPendingMessages() {
        val api = HttpZakChatApi(legacy, { null }, { null }, { false }, {})
        assertEquals(origin, api.baseUrl)
        assertEquals("_https_82.156.99.214_443", ServerPolicy.storageSuffix)
        assertEquals("zakchat_https_82.156.99.214_443.db", ZakDatabase.NAME)
    }

    @Test fun websocketUsesTlsAndHeaderOnly() {
        val request = ServerPolicy.realtimeRequest(legacy, "sample")
        // OkHttp 将 wss 规范化为 HTTPS Upgrade 请求。
        assertTrue(request.isHttps)
        assertEquals("$origin/api/v1/realtime/ws", request.url.toString())
        assertNull(request.url.query)
        assertEquals("Bearer sample", request.header("Authorization"))
    }

    @Test fun uploadsKeepSignedQueryAndRejectOtherOrigins() {
        val signed = "$origin/bucket/a%20b.jpg?part=a%2Fb&n=1"
        assertEquals(signed, ServerPolicy.uploadUrl(signed).toString())
        for (url in listOf("http://82.156.99.214/a", "$origin:8443/a", "$origin.example.com/a",
            "https://other.example.com/a", "https://name@82.156.99.214/a", "file:///a")) {
            assertThrows(IOException::class.java) { ServerPolicy.uploadUrl(url) }
        }
        val client = ServerPolicy.mediaClient()
        assertFalse(client.followRedirects)
        assertFalse(client.followSslRedirects)
    }
}
