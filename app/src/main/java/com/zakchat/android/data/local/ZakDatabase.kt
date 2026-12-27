package com.zakchat.android.data.local

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper

/**
 * ZakChat 本地缓存。所有业务表统一为 `(id TEXT PRIMARY KEY, payload TEXT)`，
 * payload 为 JSON；空库启动，没有任何内置示例数据。
 */
class ZakDatabase(context: Context) : SQLiteOpenHelper(context, NAME, null, VERSION) {

    override fun onCreate(db: SQLiteDatabase) {
        TABLES.forEach { table ->
            db.execSQL("CREATE TABLE IF NOT EXISTS $table (id TEXT PRIMARY KEY NOT NULL, payload TEXT NOT NULL)")
        }
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        // v1：首个版本，暂无迁移
    }

    companion object {
        val NAME = "zakchat${com.zakchat.android.data.ServerPolicy.storageSuffix}.db"
        const val VERSION = 1
        const val KV = "kv"
        const val CONVERSATIONS = "conversations"
        const val MESSAGES = "messages"
        const val CONTACTS = "contacts"
        const val FRIEND_REQUESTS = "friend_requests"
        const val GROUPS = "groups"
        const val MOMENTS = "moments"
        const val VIRTUAL_CONTACTS = "virtual_contacts"
        const val VIRTUAL_MEMORIES = "virtual_memories"
        const val VIRTUAL_LOGS = "virtual_logs"

        val TABLES = listOf(
            KV,
            CONVERSATIONS,
            MESSAGES,
            CONTACTS,
            FRIEND_REQUESTS,
            GROUPS,
            MOMENTS,
            VIRTUAL_CONTACTS,
            VIRTUAL_MEMORIES,
            VIRTUAL_LOGS,
        )
    }
}

/** 对 SQLite 的薄封装，供各 Repository 读写 JSON 行。 */
class LocalStore(context: Context) {
    private val helper = ZakDatabase(context.applicationContext)

    @Synchronized
    fun put(table: String, id: String, payload: String) {
        require(table in ZakDatabase.TABLES) { "unknown table: $table" }
        val values = ContentValues().apply {
            put("id", id)
            put("payload", payload)
        }
        helper.writableDatabase.insertWithOnConflict(table, null, values, SQLiteDatabase.CONFLICT_REPLACE)
    }

    @Synchronized
    fun delete(table: String, id: String) {
        require(table in ZakDatabase.TABLES) { "unknown table: $table" }
        helper.writableDatabase.delete(table, "id = ?", arrayOf(id))
    }

    @Synchronized
    fun deleteWhere(table: String, predicate: (id: String, payload: String) -> Boolean): Int {
        require(table in ZakDatabase.TABLES) { "unknown table: $table" }
        var removed = 0
        val ids = mutableListOf<String>()
        helper.readableDatabase.rawQuery("SELECT id, payload FROM $table", null).use { cursor ->
            while (cursor.moveToNext()) {
                val id = cursor.getString(0)
                val payload = cursor.getString(1)
                if (predicate(id, payload)) ids += id
            }
        }
        ids.forEach { id ->
            removed += helper.writableDatabase.delete(table, "id = ?", arrayOf(id))
        }
        return removed
    }

    @Synchronized
    fun get(table: String, id: String): String? {
        require(table in ZakDatabase.TABLES) { "unknown table: $table" }
        helper.readableDatabase.rawQuery("SELECT payload FROM $table WHERE id = ?", arrayOf(id)).use { cursor ->
            return if (cursor.moveToFirst()) cursor.getString(0) else null
        }
    }

    @Synchronized
    fun loadAll(table: String): List<Pair<String, String>> {
        require(table in ZakDatabase.TABLES) { "unknown table: $table" }
        val out = ArrayList<Pair<String, String>>()
        helper.readableDatabase.rawQuery("SELECT id, payload FROM $table", null).use { cursor ->
            while (cursor.moveToNext()) {
                out += cursor.getString(0) to cursor.getString(1)
            }
        }
        return out
    }

    @Synchronized
    fun clearAll() {
        val db = helper.writableDatabase
        ZakDatabase.TABLES.forEach { db.delete(it, null, null) }
    }

    fun kvGet(key: String): String? = get(ZakDatabase.KV, key)

    fun kvPut(key: String, value: String) = put(ZakDatabase.KV, key, value)

    fun kvDelete(key: String) = delete(ZakDatabase.KV, key)
}
