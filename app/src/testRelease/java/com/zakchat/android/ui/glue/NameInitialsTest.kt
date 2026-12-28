package com.zakchat.android.ui.glue

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class NameInitialsTest {
    @Test
    fun chineseNamesUseLatinPinyinInitials() {
        assertEquals("Z", initialsOf("张三"))
        assertEquals("L", initialsOf("李四"))
        assertEquals("ZW", initialsOf("张 伟"))
        assertEquals("Z", initialsOf("曾"))
        assertEquals("S", initialsOf("单"))
        assertEquals("AP", initialsOf("Alice P3"))
        assertEquals("A", initialsOf("alice"))
        assertEquals("#", initialsOf("123"))
        assertEquals("?", initialsOf("   "))
    }

    @Test
    fun indexCharactersAreLatinOrHash() {
        assertEquals('Z', latinInitialOfChar('张'))
        assertEquals('L', latinInitialOfChar('李'))
        assertEquals('A', latinInitialOfChar('a'))
        assertEquals('Z', latinInitialOfChar('z'))
        assertEquals('#', latinInitialOfChar('1'))
        assertEquals('#', latinInitialOfChar("😀".first()))
        assertEquals('#', latinInitialOfChar('@'))
    }

    @Test
    fun initialsNeverContainHanzi() {
        listOf("张三", "李四", "王五", "赵六", "陈七", "欧阳娜娜", "Alice Bob", "123").forEach { name ->
            val initials = initialsOf(name)
            assertTrue("initials for $name should be latin: $initials", initials.none { it.code > 0x7F })
        }
    }
}
