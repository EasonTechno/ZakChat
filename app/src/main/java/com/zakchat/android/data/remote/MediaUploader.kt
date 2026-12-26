package com.zakchat.android.data.remote

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.model.UploadHeader
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.ByteArrayOutputStream
import java.io.File

/**
 * 媒体预签名上传（MinIO / S3 兼容）：
 * 图片先压缩（最长边 ≤ [maxDimension]、JPEG 质量 85）再申请预签名 PUT 直传，最后调用 complete 置 ready。
 * 附件上回填 `remoteId` / `remoteUrl`，失败重试时可直接复用已上传的附件 id。
 */
class MediaUploader(private val api: ZakChatApi) {

    private data class Prepared(val bytes: ByteArray, val filename: String, val mime: String, val width: Int?, val height: Int?)

    private fun prepare(file: File, attachment: Attachment, purpose: String, maxDimension: Int): Prepared {
        val isImage = attachment.mime.startsWith("image/") || purpose.endsWith("_image") || purpose == "avatar"
        if (!isImage) {
            return Prepared(file.readBytes(), attachment.name.ifBlank { file.name }, attachment.mime.ifBlank { "application/octet-stream" }, null, null)
        }
        val compressed = compressImage(file, maxDimension)
        if (compressed != null) return compressed
        // 解码失败时按原文件上传（例如无法解码的图片格式）
        return Prepared(file.readBytes(), attachment.name.ifBlank { file.name }, attachment.mime.ifBlank { "application/octet-stream" }, null, null)
    }

    private fun compressImage(file: File, maxDimension: Int): Prepared? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        val longest = maxOf(bounds.outWidth, bounds.outHeight)
        var sample = 1
        while (longest / (sample * 2) >= maxDimension) sample *= 2
        val opts = BitmapFactory.Options().apply { inSampleSize = sample }
        val decoded = BitmapFactory.decodeFile(file.absolutePath, opts) ?: return null
        val bitmap = try {
            val scale = maxDimension.toFloat() / maxOf(decoded.width, decoded.height)
            if (scale < 1f) {
                Bitmap.createScaledBitmap(
                    decoded,
                    (decoded.width * scale).toInt().coerceAtLeast(1),
                    (decoded.height * scale).toInt().coerceAtLeast(1),
                    true,
                ).also { if (it !== decoded) decoded.recycle() }
            } else {
                decoded
            }
        } catch (_: Throwable) {
            decoded
        }
        try {
            val out = ByteArrayOutputStream()
            val ok = bitmap.compress(Bitmap.CompressFormat.JPEG, 85, out)
            if (!ok || out.size() == 0) return null
            val baseName = file.nameWithoutExtension.ifBlank { "image" }.take(80)
            val filename = "$baseName.jpg"
            return Prepared(out.toByteArray(), filename, "image/jpeg", bitmap.width, bitmap.height)
        } finally {
            bitmap.recycle()
        }
    }

    /** 上传附件；已带 remoteId（此前已上传成功）时直接返回原值。 */
    suspend fun uploadAttachment(attachment: Attachment, purpose: String, maxDimension: Int = 1600): Attachment = withContext(Dispatchers.IO) {
        if (!attachment.remoteId.isNullOrBlank()) return@withContext attachment
        val file = File(attachment.path)
        if (!file.exists()) {
            throw ApiException("file_missing", "本地文件不存在：${attachment.name.ifBlank { file.name }}")
        }
        val prepared = prepare(file, attachment, purpose, maxDimension)
        val slot = api.createUpload(purpose, prepared.filename, prepared.mime, prepared.bytes.size.toLong())
        val headers = if (slot.headers.none { it.name.equals("Content-Type", true) }) {
            slot.headers + UploadHeader("Content-Type", prepared.mime)
        } else {
            slot.headers
        }
        api.uploadBytes(slot.uploadUrl, slot.method, headers, prepared.bytes, prepared.mime)
        val remote = api.completeUpload(slot.attachmentId, prepared.width, prepared.height)
        attachment.copy(
            remoteId = slot.attachmentId,
            remoteUrl = remote.url,
            name = prepared.filename.takeIf { attachment.name.isBlank() } ?: attachment.name,
            mime = prepared.mime,
            width = prepared.width ?: attachment.width,
            height = prepared.height ?: attachment.height,
            sizeBytes = prepared.bytes.size.toLong(),
        )
    }

    /** 上传本地头像文件，返回 attachment_id（用于 PATCH /me 或虚拟联系人）。 */
    suspend fun uploadAvatar(path: String): String = withContext(Dispatchers.IO) {
        val file = File(path)
        if (!file.exists()) throw ApiException("file_missing", "头像文件不存在")
        val fake = Attachment(id = "avatar", path = path, name = file.name, mime = guessImageMime(file.name))
        val uploaded = uploadAttachment(fake, purpose = "avatar", maxDimension = 512)
        uploaded.remoteId ?: throw ApiException("upload_failed", "头像上传未返回附件 ID")
    }

    private fun guessImageMime(name: String): String = when {
        name.endsWith(".png", true) -> "image/png"
        name.endsWith(".webp", true) -> "image/webp"
        else -> "image/jpeg"
    }
}
