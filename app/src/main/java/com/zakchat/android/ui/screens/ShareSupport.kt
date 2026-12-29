package com.zakchat.android.ui.screens

import android.content.ClipData
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.core.content.FileProvider
import com.zakchat.android.AppGraph
import com.zakchat.android.data.local.LocalStore
import com.zakchat.android.data.model.Attachment
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

/**
 * 分享面板操作目录项（只描述 mochi MochiShareAction 的数据，不包含 UI）。
 * 与官方 ShareSheetPage 的 AllActionCatalog 对应：支持置顶（收藏到常用）、分组、破坏性样式以及
 * onActionsOrderChange 排序持久化。
 */
data class ShareActionMeta(
    val id: String,
    val label: String,
    val subtitle: String? = null,
    val group: Int = 0,
    val destructive: Boolean = false,
    val icon: String,
    val defaultPinned: Boolean = false,
)

data class ShareOrderItem(val id: String, val pinned: Boolean)

private fun shareOrderKey(scope: String): String = "share_order_$scope"

/** 读取按 scope 持久化的操作顺序；新增的 action 追加在末尾并使用默认置顶状态。 */
fun loadShareOrder(store: LocalStore, scope: String, catalog: List<ShareActionMeta>): List<ShareOrderItem> {
    val raw = store.kvGet(shareOrderKey(scope))
    val saved = runCatching {
        if (raw.isNullOrBlank()) emptyList() else {
            val arr = JSONArray(raw)
            (0 until arr.length()).mapNotNull { i ->
                val obj = arr.optJSONObject(i) ?: return@mapNotNull null
                val id = obj.optString("id").takeIf { it.isNotBlank() } ?: return@mapNotNull null
                ShareOrderItem(id = id, pinned = obj.optBoolean("pinned", false))
            }
        }
    }.getOrDefault(emptyList())
    val knownIds = catalog.map { it.id }.toSet()
    val known = saved.filter { it.id in knownIds }.distinctBy { it.id }
    val seen = known.map { it.id }.toSet()
    val missing = catalog.filter { it.id !in seen }.map { ShareOrderItem(it.id, it.defaultPinned) }
    return known + missing
}

fun saveShareOrder(store: LocalStore, scope: String, items: List<ShareOrderItem>) {
    val arr = JSONArray().apply {
        items.forEach { item ->
            put(JSONObject().apply {
                put("id", item.id)
                put("pinned", item.pinned)
            })
        }
    }
    store.kvPut(shareOrderKey(scope), arr.toString())
}

fun findFirstUrl(text: String): String? =
    Regex("https?://\\S+").find(text)?.value?.trimEnd('.', ',', '，', '。', ')', '）', ']', '"', '\'')

private fun shareFileUri(context: Context, path: String): Pair<Uri, String>? {
    val file = File(path)
    if (!file.exists() || !file.isFile) return null
    val mime = when (file.extension.lowercase()) {
        "png" -> "image/png"
        "webp" -> "image/webp"
        "gif" -> "image/gif"
        "jpg", "jpeg" -> "image/jpeg"
        else -> "application/octet-stream"
    }
    return runCatching {
        FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file) to mime
    }.getOrNull()
}

/** 系统分享（OS 能力）：文本或本地图片文件，走系统分享目标选择器。 */
fun systemShareTextOrImage(context: Context, title: String, text: String, imagePath: String? = null) {
    val image = imagePath?.let { shareFileUri(context, it) }
    val intent = if (image != null) {
        Intent(Intent.ACTION_SEND).apply {
            type = image.second
            putExtra(Intent.EXTRA_STREAM, image.first)
            clipData = ClipData.newUri(context.contentResolver, "image", image.first)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            if (text.isNotBlank()) putExtra(Intent.EXTRA_TEXT, text)
        }
    } else {
        Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_TEXT, text.ifBlank { title })
        }
    }
    runCatching {
        context.startActivity(Intent.createChooser(intent, title))
    }
}

/** 保存图片到系统相册（Android 10+ MediaStore Pictures/ZakChat；旧系统写入应用图片目录）。 */
fun saveImageToGallery(context: Context, path: String, displayName: String): Boolean = runCatching {
    val file = File(path)
    if (!file.exists() || !file.isFile) return false
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val resolver = context.contentResolver
        val mime = if (file.extension.equals("png", ignoreCase = true)) "image/png" else "image/jpeg"
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, displayName.ifBlank { file.name })
            put(MediaStore.Images.Media.MIME_TYPE, mime)
            put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/ZakChat")
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: return false
        val written = runCatching {
            resolver.openOutputStream(uri)?.use { out -> file.inputStream().use { it.copyTo(out) } } != null
        }.getOrDefault(false)
        if (!written) {
            runCatching { resolver.delete(uri, null, null) }
            return false
        }
        val done = ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }
        resolver.update(uri, done, null, null)
        true
    } else {
        val dir = File(context.getExternalFilesDir(Environment.DIRECTORY_PICTURES), "ZakChat").apply { mkdirs() }
        val target = File(dir, displayName.ifBlank { file.name })
        file.inputStream().use { input -> target.outputStream().use { input.copyTo(it) } }
        true
    }
}.getOrDefault(false)

/** 保存普通文件到应用下载目录（无需存储权限），返回是否成功。 */
fun saveFileToDownloads(context: Context, path: String, displayName: String): Boolean = runCatching {
    val file = File(path)
    if (!file.exists() || !file.isFile) return false
    val dir = File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "ZakChat").apply { mkdirs() }
    val target = File(dir, displayName.ifBlank { file.name })
    file.inputStream().use { input -> target.outputStream().use { input.copyTo(it) } }
    true
}.getOrDefault(false)

private fun httpGetBytes(url: String, connectTimeoutMs: Int = 12000, readTimeoutMs: Int = 60000): ByteArray? = runCatching {
    val conn = URL(url).openConnection() as HttpURLConnection
    try {
        conn.connectTimeout = connectTimeoutMs
        conn.readTimeout = readTimeoutMs
        conn.instanceFollowRedirects = true
        conn.requestMethod = "GET"
        conn.setRequestProperty("Accept", "*/*")
        if (conn.responseCode !in 200..299) return@runCatching null
        conn.inputStream.use { it.readBytes() }
    } finally {
        conn.disconnect()
    }
}.getOrNull()

private fun localAttachmentFile(attachment: Attachment): File? {
    val raw = attachment.path.trim()
    if (raw.isEmpty()) return null
    val path = if (raw.startsWith("file://")) Uri.parse(raw).path ?: raw else raw
    val file = File(path)
    return file.takeIf { it.exists() && it.isFile }
}

private suspend fun resolveAttachmentDownloadUrls(graph: AppGraph, attachment: Attachment): List<String> {
    val base = graph.api.baseUrl.trimEnd('/')
    val candidates = ArrayList<String>()
    fun add(raw: String?) {
        val value = raw?.trim().orEmpty()
        if (value.isEmpty()) return
        val url = when {
            value.startsWith("http://") || value.startsWith("https://") -> value
            value.startsWith("/api/") -> base + value
            else -> return
        }
        if (url !in candidates) candidates += url
    }
    add(attachment.remoteUrl)
    add(attachment.stableUrl)
    attachment.remoteId?.takeIf { it.isNotBlank() }?.let { id ->
        runCatching { graph.mediaUrls.refresh(id) }.getOrNull()?.let { add(it) }
    }
    add(attachment.path)
    return candidates
}

/** 读取附件字节：本地文件直接读取；远端附件（稳定内容地址/签名地址）按需下载。 */
suspend fun downloadAttachmentBytes(graph: AppGraph, attachment: Attachment): ByteArray? = withContext(Dispatchers.IO) {
    localAttachmentFile(attachment)?.let { file ->
        return@withContext runCatching { file.readBytes() }.getOrNull()
    }
    for (url in resolveAttachmentDownloadUrls(graph, attachment)) {
        val bytes = httpGetBytes(url)
        if (bytes != null && bytes.isNotEmpty()) return@withContext bytes
    }
    null
}

/** 保存附件到应用下载目录（兼容本地文件与远端稳定 URL 附件），返回是否成功。 */
suspend fun saveAttachmentToDownloads(context: Context, graph: AppGraph, attachment: Attachment): Boolean = withContext(Dispatchers.IO) {
    localAttachmentFile(attachment)?.let { file ->
        return@withContext saveFileToDownloads(context, file.absolutePath, attachment.name.ifBlank { file.name })
    }
    val bytes = downloadAttachmentBytes(graph, attachment) ?: return@withContext false
    runCatching {
        val dir = File(context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS), "ZakChat").apply { mkdirs() }
        val target = File(dir, attachment.name.ifBlank { "zakchat_${System.currentTimeMillis()}" })
        target.outputStream().use { it.write(bytes) }
        true
    }.getOrDefault(false)
}

private fun saveImageBytesToGallery(context: Context, bytes: ByteArray, displayName: String, mime: String): Boolean = runCatching {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
        val resolver = context.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, displayName.ifBlank { "zakchat_${System.currentTimeMillis()}.jpg" })
            put(MediaStore.Images.Media.MIME_TYPE, mime.ifBlank { "image/jpeg" })
            put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/ZakChat")
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: return false
        val written = runCatching {
            resolver.openOutputStream(uri)?.use { it.write(bytes) } != null
        }.getOrDefault(false)
        if (!written) {
            runCatching { resolver.delete(uri, null, null) }
            return false
        }
        val done = ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }
        resolver.update(uri, done, null, null)
        true
    } else {
        val dir = File(context.getExternalFilesDir(Environment.DIRECTORY_PICTURES), "ZakChat").apply { mkdirs() }
        File(dir, displayName.ifBlank { "zakchat_${System.currentTimeMillis()}.jpg" }).writeBytes(bytes)
        true
    }
}.getOrDefault(false)

/** 保存图片附件到系统相册（兼容本地文件与远端稳定 URL 附件），返回是否成功。 */
suspend fun saveAttachmentToGallery(context: Context, graph: AppGraph, attachment: Attachment): Boolean = withContext(Dispatchers.IO) {
    localAttachmentFile(attachment)?.let { file ->
        return@withContext saveImageToGallery(context, file.absolutePath, attachment.name.ifBlank { file.name })
    }
    val bytes = downloadAttachmentBytes(graph, attachment) ?: return@withContext false
    saveImageBytesToGallery(context, bytes, attachment.name.ifBlank { "zakchat_${System.currentTimeMillis()}.jpg" }, attachment.mime)
}
