package com.zakchat.android.platform

import com.zakchat.android.data.remote.ApiException
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AccountValidationTest {
    @Test fun newPasswordValidation() {
        assertEquals("请输入旧密码", AccountValidation.validateNewPassword("", "NewPassw0rd", "NewPassw0rd"))
        assertEquals("新密码长度需为 8–72 位", AccountValidation.validateNewPassword("OldPassw0rd", "short", "short"))
        assertEquals("新密码长度需为 8–72 位", AccountValidation.validateNewPassword("OldPassw0rd", "a".repeat(73), "a".repeat(73)))
        assertEquals("新密码不能与旧密码相同", AccountValidation.validateNewPassword("OldPassw0rd", "OldPassw0rd", "OldPassw0rd"))
        assertEquals("两次输入的新密码不一致", AccountValidation.validateNewPassword("OldPassw0rd", "NewPassw0rd", "NewPassw0rd2"))
        assertNull(AccountValidation.validateNewPassword("OldPassw0rd", "NewPassw0rd", "NewPassw0rd"))
    }

    @Test fun deleteAccountValidation() {
        assertEquals("请输入密码", AccountValidation.validateDeleteAccount(""))
        assertNull(AccountValidation.validateDeleteAccount("Secret123"))
    }

    @Test fun passwordErrorMapping() {
        val details = JSONObject().apply { put("field", "old_password") }
        val mapped = AccountValidation.mapPasswordChangeError(
            ApiException("validation_error", "旧密码不正确", httpStatus = 422, details = details),
        )
        assertEquals("old_password_wrong", mapped.code)
        assertEquals("旧密码不正确", mapped.userMessage())

        val network = ApiException("network_error", "无法连接服务端", httpStatus = 0)
        assertEquals(network, AccountValidation.mapPasswordChangeError(network))

        val unsupported = AccountValidation.accountDeleteUnsupportedError(404)
        assertEquals("account_delete_unsupported", unsupported.code)
        assertEquals("当前服务端版本暂不支持注销账号", unsupported.message)
    }

    @Test fun deviceListRulesFilterAndOrder() {
        val devices = listOf(
            DeviceInfo(deviceId = "old-other", name = "旧手机", lastSeenAt = 100L),
            DeviceInfo(deviceId = "current", name = "本机", lastSeenAt = 50L),
            DeviceInfo(deviceId = "new-other", name = "新平板", lastSeenAt = 300L),
            DeviceInfo(deviceId = "revoked", name = "已移除", lastSeenAt = 999L, revokedAt = 1000L),
        )
        val ordered = DeviceListRules.sortForDisplay(devices, "current")
        assertEquals(listOf("current", "new-other", "old-other"), ordered.map { it.deviceId })
        assertTrue(DeviceListRules.activeDevices(devices).none { it.deviceId == "revoked" })
    }

    @Test fun parseDeviceListHandlesServerPayload() {
        val json = """
            [
              {"device_id":"d1","platform":"android","name":"Pixel","app_version":"0.1.7",
               "push_provider":"none","push_enabled":false,"last_seen_at":"2026-12-29T12:00:00Z",
               "created_at":"2026-12-28T12:00:00Z","revoked_at":null},
              {"device_id":"d2","platform":"ios","name":"","app_version":"0.1.6",
               "created_at":"2026-12-27T12:00:00Z","revoked_at":"2026-12-28T12:00:00Z"},
              {"platform":"web"}
            ]
        """.trimIndent()
        val parsed = parseDeviceList(json)
        assertEquals(2, parsed.size)
        val first = parsed[0]
        assertEquals("d1", first.deviceId)
        assertEquals("Pixel", first.displayName)
        assertEquals("Android", first.platformLabel)
        assertTrue(first.lastSeenAt > 0L)
        assertTrue(first.isActive)
        assertEquals("iOS 设备", parsed[1].displayName)
        assertEquals("iOS", parsed[1].platformLabel)
        assertFalse(parsed[1].isActive)
        val response = parseDeviceListResponse(JSONObject().put("items", org.json.JSONArray(json)))
        assertEquals(2, response.size)
        assertNotNull(parseDeviceItem(JSONObject().put("device_id", "d3"))?.displayName)
    }

    @Test fun chatBackgroundsCoverAllIdsAndProvideLightDarkColors() {
        val ids = listOf(
            ChatBackgroundIds.DEFAULT,
            ChatBackgroundIds.SOLID_MIST,
            ChatBackgroundIds.SOLID_WARM,
            ChatBackgroundIds.SOLID_MINT,
            ChatBackgroundIds.SOLID_SKY,
            ChatBackgroundIds.SOLID_DUSK,
            ChatBackgroundIds.PATTERN_WAVES,
            ChatBackgroundIds.PATTERN_DOTS,
        )
        assertEquals(ids, ChatBackgrounds.options.map { it.id })
        assertEquals(ChatBackgroundIds.DEFAULT, ChatBackgrounds.byId("unknown").id)
        assertEquals(ChatBackgroundIds.DEFAULT, ChatBackgrounds.byId(null).id)
        ChatBackgrounds.options.filter { it.kind != ChatBackgroundKind.Default }.forEach { option ->
            assertTrue(option.label.isNotBlank())
            val light = ChatBackgrounds.backgroundColorArgb(option, dark = false)
            val dark = ChatBackgrounds.backgroundColorArgb(option, dark = true)
            assertTrue(light != 0L && dark != 0L)
            assertTrue(light != dark)
            if (option.kind == ChatBackgroundKind.Pattern) {
                assertTrue(ChatBackgrounds.patternColorArgb(option, false) != 0L)
                assertTrue(ChatBackgrounds.patternColorArgb(option, true) != 0L)
            }
        }
        val forbidden = listOf("虚拟联系人", "自动回复", "代发", "机器人")
        ChatBackgrounds.options.forEach { option ->
            forbidden.forEach { word -> assertFalse(option.label.contains(word)) }
        }
    }
}
