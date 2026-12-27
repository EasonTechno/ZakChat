package com.zakchat.android.data.remote

import org.junit.Assert.assertEquals
import org.junit.Test

class HttpQueryAndZakIdTest {
    @Test fun buildApiUrlAppendsQuestionMarkForQuery() {
        val url = buildApiUrl(
            base = "https://82.156.99.214",
            path = "/api/v1/sync/events",
            query = listOf("cursor" to "65", "limit" to "200"),
        ) { it }
        assertEquals("https://82.156.99.214/api/v1/sync/events?cursor=65&limit=200", url)
    }

    @Test fun buildApiUrlUsesAmpersandWhenUrlAlreadyHasQuery() {
        val url = buildApiUrl(
            base = "https://82.156.99.214/",
            path = "/api/v1/moments/feed?x=1",
            query = listOf("limit" to "50"),
        ) { it }
        assertEquals("https://82.156.99.214/api/v1/moments/feed?x=1&limit=50", url)
    }

    @Test fun buildApiUrlReturnsPathWhenQueryEmpty() {
        assertEquals(
            "https://82.156.99.214/api/v1/friends",
            buildApiUrl("https://82.156.99.214", "/api/v1/friends", emptyList()) { it },
        )
    }

    @Test fun zakIdPrefersCanonicalThenCamelThenLegacy() {
        assertEquals("vc_abc123", pickZakId("vc_abc123", "u_camel", "u_legacy"))
        assertEquals("u_camel", pickZakId("", "u_camel", "u_legacy"))
        assertEquals("u_legacy", pickZakId("", "", "u_legacy"))
        assertEquals("", pickZakId(null, "", null))
    }
}
