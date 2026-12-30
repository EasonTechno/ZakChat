package com.zakchat.android.ui.groups

import com.zakchat.android.data.remote.ApiException
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GroupAdminModelsTest {

    private fun member(
        id: String,
        name: String,
        role: String = "member",
        nickname: String? = null,
        mutedUntilMs: Long? = null,
        leftAtMs: Long? = null,
        virtual: Boolean = false,
    ) = GroupAdminMember(
        userId = id,
        displayName = name,
        zakId = "zak_$id",
        avatarUrl = null,
        role = role,
        groupNickname = nickname,
        mutedUntilMs = mutedUntilMs,
        joinedAtMs = 1_767_000_000_000L,
        leftAtMs = leftAtMs,
        isVirtual = virtual,
    )

    @Test
    fun filterGroupMembers_sortsByRoleAndMatchesNicknameOrQuery() {
        val members = listOf(
            member("m1", "张三", role = "member", nickname = "小张"),
            member("a1", "李四", role = "admin"),
            member("o1", "王五", role = "owner"),
            member("left", "已退成员", role = "member", leftAtMs = 123L),
        )
        val all = filterGroupMembers(members, query = "")
        assertEquals(listOf("o1", "a1", "m1"), all.map { it.userId })

        val byNickname = filterGroupMembers(members, query = "小张")
        assertEquals(listOf("m1"), byNickname.map { it.userId })

        val byRole = filterGroupMembers(members, query = "", roleFilter = GroupRoleFilter.Admin)
        assertEquals(listOf("a1"), byRole.map { it.userId })

        val byDisplayName = filterGroupMembers(members, query = "李四")
        assertEquals(listOf("a1"), byDisplayName.map { it.userId })

        assertTrue(filterGroupMembers(members, query = "不存在").isEmpty())
    }

    @Test
    fun mentionAllTargetIds_excludesSelfLeftAndRoleAccountsAndHonorsLimit() {
        val members = listOf(
            member("me", "我", role = "owner"),
            member("u1", "成员一"),
            member("u2", "成员二"),
            member("v1", "角色账号", virtual = true),
            member("left", "已退成员", leftAtMs = 1L),
            member("u1", "重复ID"),
        )
        assertEquals(listOf("u1", "u2"), mentionAllTargetIds(members, selfId = "me"))
        assertEquals(listOf("u1"), mentionAllTargetIds(members, selfId = "me", limit = 1))
    }

    @Test
    fun buildMentionAllText_prefixesIdempotently() {
        assertEquals("@全体成员 今晚八点开会", buildMentionAllText("今晚八点开会"))
        assertEquals("@全体成员 今晚八点开会", buildMentionAllText("  @全体成员 今晚八点开会 "))
        assertEquals("", buildMentionAllText("   "))
    }

    @Test
    fun canMentionAll_onlyOwnerOrAdminWhenActive() {
        assertTrue(canMentionAll("owner", active = true))
        assertTrue(canMentionAll("admin", active = true))
        assertFalse(canMentionAll("member", active = true))
        assertFalse(canMentionAll("owner", active = false))
        assertFalse(canMentionAll(null, active = true))
    }

    @Test
    fun formatIsoUtc_isRfc3339Utc() {
        assertEquals("1970-01-01T00:00:00Z", formatIsoUtc(0L))
        assertEquals("2026-12-29T15:30:00Z", formatIsoUtc(1_798_558_200_000L))
    }

    @Test
    fun memberSubtitle_includesRoleNicknameAndMuteUntil() {
        val now = 1_800_000_000_000L
        val muted = member("u1", "张三", role = "member", nickname = "小张", mutedUntilMs = now + 3_600_000L)
        val subtitle = memberSubtitle(muted, now)
        assertTrue(subtitle.contains("成员"))
        assertTrue(subtitle.contains("昵称 张三"))
        assertTrue(subtitle.contains("加入"))
        assertTrue(subtitle.contains("禁言至"))
        assertFalse(memberSubtitle(member("u2", "李四"), now).contains("禁言"))

        val display = muted.groupDisplayName
        assertEquals("小张", display)
        assertTrue(muted.isMutedAt(now))
        assertFalse(muted.isMutedAt(now + 4_000_000L))
    }

    @Test
    fun groupErrorMessage_prefersReadableChineseServerReason() {
        val forbidden = ApiException("forbidden", "只有群主可以调整成员角色", httpStatus = 403)
        assertEquals("只有群主可以调整成员角色", groupErrorMessage(forbidden))

        val genericForbidden = ApiException("forbidden", "forbidden", httpStatus = 403)
        assertEquals("没有权限执行该操作", groupErrorMessage(genericForbidden))

        val muted = ApiException("muted", "muted", httpStatus = 403)
        assertEquals("你已被禁言", groupErrorMessage(muted))

        val muteOther = ApiException("muted", "该账号已被禁言，无法代发", httpStatus = 403)
        assertEquals("该账号已被禁言，无法代发", groupErrorMessage(muteOther))

        val validation = ApiException(
            "validation_error",
            "群昵称长度必须在 1-32 之间",
            httpStatus = 422,
            details = JSONObject().put("field", "group_nickname"),
        )
        assertEquals("群昵称长度必须在 1-32 之间", groupErrorMessage(validation))

        val nicknameMax = member("u", "张三", nickname = null)
        assertEquals("张三", nicknameMax.groupDisplayName)
    }
}
