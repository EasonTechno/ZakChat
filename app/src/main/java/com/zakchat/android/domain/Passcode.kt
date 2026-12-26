package com.zakchat.android.domain

import com.zakchat.android.data.model.VirtualContact
import java.security.MessageDigest
import java.util.UUID

/** 本地访问口令：4 位数字，存 sha256(salt::code)，不存明文（与 RainChat 本地 PIN 语义一致）。 */
object Passcode {
    private val pattern = Regex("\\d{4}")

    fun newSalt(): String = UUID.randomUUID().toString()

    fun isValid(input: String): Boolean = pattern.matches(input.trim())

    fun hash(input: String, salt: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest("$salt::${input.trim()}".toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun verify(contact: VirtualContact, input: String): Boolean {
        val clean = input.trim()
        if (!pattern.matches(clean)) return false
        // 旧版本创建的联系人没有口令哈希：允许任意 4 位数字进入本地面板（真正的权限边界由服务端 403 保证）
        if (contact.passcodeHash.isEmpty()) return true
        return hash(clean, contact.passcodeSalt) == contact.passcodeHash
    }
}
