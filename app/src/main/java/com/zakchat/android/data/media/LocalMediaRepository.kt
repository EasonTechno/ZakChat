package com.zakchat.android.data.media

import android.annotation.TargetApi
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.Build
import android.provider.OpenableColumns
import android.util.LruCache
import androidx.core.content.FileProvider
import com.zakchat.android.data.model.Attachment
import com.zakchat.android.data.repository.MediaRepository
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import java.io.File
import java.io.FileOutputStream
import java.util.UUID

class LocalMediaRepository(private val context: Context) : MediaRepository {
    private val mediaDir = File(context.filesDir, "media/" + com.zakchat.android.data.ServerPolicy.storageSuffix).apply { mkdirs() }
    private val cameraDir: File = File(context.cacheDir, "camera").apply { mkdirs() }

    private val cache = object : LruCache<String, Bitmap>(24 * 1024 * 1024) {
        override fun sizeOf(key: String, value: Bitmap): Int = value.byteCount
    }

    private val _revision = MutableStateFlow(0)
    override val revision: StateFlow<Int> = _revision.asStateFlow()

    override fun decodeBitmap(pathOrUri: String, maxSize: Int): Bitmap? {
        if (pathOrUri.isBlank()) return null
        val key = "$pathOrUri@$maxSize"
        cache.get(key)?.let { return it }
        val bitmap = runCatching { decodeInternal(pathOrUri, maxSize) }.getOrNull() ?: return null
        cache.put(key, bitmap)
        return bitmap
    }

    private fun decodeInternal(pathOrUri: String, maxSize: Int): Bitmap? {
        return if (pathOrUri.startsWith("content://")) {
            val uri = Uri.parse(pathOrUri)
            if (Build.VERSION.SDK_INT >= 28) decodeContentModern(uri, maxSize) else decodeContentLegacy(uri, maxSize)
        } else {
            val file = File(pathOrUri)
            if (!file.exists()) null else decodeFile(file, maxSize)
        }
    }

    @TargetApi(28)
    private fun decodeContentModern(uri: Uri, maxSize: Int): Bitmap? {
        val source = ImageDecoder.createSource(context.contentResolver, uri)
        return ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            val width = info.size.width
            val height = info.size.height
            val longest = maxOf(width, height)
            if (longest > maxSize && longest > 0) {
                val scale = maxSize.toFloat() / longest
                decoder.setTargetSize((width * scale).toInt().coerceAtLeast(1), (height * scale).toInt().coerceAtLeast(1))
            }
        }
    }

    private fun decodeContentLegacy(uri: Uri, maxSize: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
        val options = BitmapFactory.Options().apply { inSampleSize = sampleSize(bounds.outWidth, bounds.outHeight, maxSize) }
        return context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) }
    }

    private fun decodeFile(file: File, maxSize: Int): Bitmap? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        val options = BitmapFactory.Options().apply { inSampleSize = sampleSize(bounds.outWidth, bounds.outHeight, maxSize) }
        return BitmapFactory.decodeFile(file.absolutePath, options)
    }

    private fun sampleSize(width: Int, height: Int, maxSize: Int): Int {
        var sample = 1
        var longest = maxOf(width, height)
        while (longest / 2 >= maxSize) {
            longest /= 2
            sample *= 2
        }
        return sample
    }

    override suspend fun importImage(uri: Uri, maxDimension: Int): Attachment? = withContext(Dispatchers.IO) {
        runCatching {
            val bitmap = decodeInternal(uri.toString(), maxDimension) ?: return@runCatching null
            val timestamp = System.currentTimeMillis()
            val id = UUID.randomUUID().toString()
            val png = bitmap.hasAlpha()
            val file = File(mediaDir, "img_${timestamp}_${id.take(6)}.${if (png) "png" else "jpg"}")
            FileOutputStream(file).use { out ->
                bitmap.compress(if (png) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, 92, out)
            }
            val width = bitmap.width
            val height = bitmap.height
            _revision.value += 1
            Attachment(
                id = id,
                path = file.absolutePath,
                name = file.name,
                mime = if (png) "image/png" else "image/jpeg",
                width = width,
                height = height,
                sizeBytes = file.length(),
            )
        }.getOrNull()
    }

    override suspend fun importFile(uri: Uri, displayName: String?): Attachment? = withContext(Dispatchers.IO) {
        runCatching {
            var name = displayName
            var declaredSize = 0L
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val nameIndex = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (nameIndex >= 0 && name.isNullOrBlank()) name = cursor.getString(nameIndex)
                    val sizeIndex = cursor.getColumnIndex(OpenableColumns.SIZE)
                    if (sizeIndex >= 0 && !cursor.isNull(sizeIndex)) declaredSize = cursor.getLong(sizeIndex)
                }
            }
            val safeName = (name ?: "file.bin").substringAfterLast('/').take(80).ifBlank { "file.bin" }
            val id = UUID.randomUUID().toString()
            val file = File(mediaDir, "file_${System.currentTimeMillis()}_${id.take(6)}_$safeName")
            context.contentResolver.openInputStream(uri)?.use { input ->
                FileOutputStream(file).use { output -> input.copyTo(output) }
            } ?: return@runCatching null
            val mime = context.contentResolver.getType(uri) ?: "application/octet-stream"
            _revision.value += 1
            Attachment(
                id = id,
                path = file.absolutePath,
                name = safeName,
                mime = mime,
                sizeBytes = if (file.length() > 0) file.length() else declaredSize,
            )
        }.getOrNull()
    }

    override suspend fun saveEditedBitmap(bitmap: Bitmap, namePrefix: String): Attachment = withContext(Dispatchers.IO) {
        val timestamp = System.currentTimeMillis()
        val id = UUID.randomUUID().toString()
        val png = bitmap.hasAlpha()
        val file = File(mediaDir, "${namePrefix}_${timestamp}_${id.take(6)}.${if (png) "png" else "jpg"}")
        FileOutputStream(file).use { out ->
            bitmap.compress(if (png) Bitmap.CompressFormat.PNG else Bitmap.CompressFormat.JPEG, 92, out)
        }
        _revision.value += 1
        Attachment(
            id = id,
            path = file.absolutePath,
            name = file.name,
            mime = if (png) "image/png" else "image/jpeg",
            width = bitmap.width,
            height = bitmap.height,
            sizeBytes = file.length(),
        )
    }

    override fun createCameraOutputUri(): Uri {
        val file = File(cameraDir, "camera_${System.currentTimeMillis()}.jpg")
        return FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
    }

    override fun createAudioTempFile(): File = File(context.cacheDir, "voice_${System.currentTimeMillis()}.m4a")

    override suspend fun saveAudio(tempFile: File, durationMs: Long): Attachment? = withContext(Dispatchers.IO) {
        runCatching {
            if (!tempFile.exists() || tempFile.length() == 0L) return@runCatching null
            val id = UUID.randomUUID().toString()
            val target = File(mediaDir, "voice_${System.currentTimeMillis()}_${id.take(6)}.m4a")
            tempFile.copyTo(target, overwrite = true)
            tempFile.delete()
            _revision.value += 1
            Attachment(
                id = id,
                path = target.absolutePath,
                name = target.name,
                mime = "audio/mp4",
                durationMs = durationMs,
                sizeBytes = target.length(),
            )
        }.getOrNull()
    }

    override suspend fun mediaDirSizeBytes(): Long = withContext(Dispatchers.IO) {
        mediaDir.walkTopDown().filter { it.isFile }.sumOf { it.length() }
    }

    override suspend fun cacheSizeBytes(): Long = withContext(Dispatchers.IO) {
        cameraDir.walkTopDown().filter { it.isFile }.sumOf { it.length() } +
            (context.cacheDir.listFiles()?.filter { it.isFile }?.sumOf { it.length() } ?: 0L)
    }

    override suspend fun clearCaches() = withContext(Dispatchers.IO) {
        cameraDir.listFiles()?.forEach { it.delete() }
        cache.evictAll()
        _revision.value += 1
    }

    override suspend fun clearMedia() = withContext(Dispatchers.IO) {
        mediaDir.listFiles()?.forEach { it.delete() }
        cameraDir.listFiles()?.forEach { it.delete() }
        cache.evictAll()
        _revision.value += 1
    }

    override suspend fun deleteFile(path: String) = withContext(Dispatchers.IO) {
        val file = File(path)
        if (file.exists() && file.absolutePath.startsWith(mediaDir.absolutePath)) {
            file.delete()
            cache.remove("$path@1600")
            cache.remove("$path@512")
            _revision.value += 1
        }
    }

    override fun attachmentFromExistingFile(file: File, mime: String): Attachment? {
        if (!file.exists()) return null
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.absolutePath, bounds)
        return Attachment(
            id = UUID.randomUUID().toString(),
            path = file.absolutePath,
            name = file.name,
            mime = mime,
            width = bounds.outWidth.coerceAtLeast(0),
            height = bounds.outHeight.coerceAtLeast(0),
            sizeBytes = file.length(),
        )
    }
}
