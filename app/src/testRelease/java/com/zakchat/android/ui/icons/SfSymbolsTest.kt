package com.zakchat.android.ui.icons

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SfSymbolsTest {
    @Test
    fun everyMappedSymbolIsBackedByAVectorResource() {
        SfLucideToSymbol.forEach { (lucide, sf) ->
            assertTrue("missing SF resource for $lucide -> $sf", sf in SfAvailableSymbols)
            assertTrue("missing drawable for $lucide -> $sf", SfDrawableIds.containsKey(sf))
        }
        SfAliasToSymbol.forEach { (alias, sf) ->
            assertTrue("missing SF resource for alias $alias -> $sf", sf in SfAvailableSymbols)
            assertTrue("missing drawable for alias $alias -> $sf", SfDrawableIds.containsKey(sf))
        }
    }

    @Test
    fun resolvesLucideAliasesAndServerWhitelistButRejectsEmoji() {
        assertEquals("house", resolveSfSymbolName("house"))
        assertEquals("bubble.left", resolveSfSymbolName("message-circle"))
        assertEquals("message", resolveSfSymbolName("message.fill"))
        assertEquals("person.2", resolveSfSymbolName("person.2.fill"))
        assertEquals("arrow.clockwise", resolveSfSymbolName("refresh-cw"))
        assertNotNull(resolveSfSymbolName("exclamationmark.circle"))
        assertNotNull(resolveSfSymbolName("info.circle"))
        assertNotNull(resolveSfSymbolName("checkmark.circle"))
        assertNull(resolveSfSymbolName("✨"))
        assertNull(resolveSfSymbolName("not-a-symbol"))
        assertNull(resolveSfSymbolName(""))
    }
}
