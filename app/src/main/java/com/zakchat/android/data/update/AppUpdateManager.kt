package com.zakchat.android.data.update

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import com.zakchat.android.BuildConfig
import com.zakchat.android.data.ServerPolicy
import com.zakchat.android.data.model.AppReleaseInfo
import com.zakchat.android.data.remote.ApiException
import com.zakchat.android.data.remote.ZakChatApi
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.Request
import java.io.File
import java.io.IOException
import java.security.MessageDigest

sealed interface UpdateCheckResult {
    data object UpToDate : UpdateCheckResult
    data class Available(val info: AppReleaseInfo) : UpdateCheckResult
    data class Error(val message: String) : UpdateCheckResult
}

sealed interface UpdateDownloadState {
    data object Idle : UpdateDownloadState
    data class Downloading(val bytes: Long, val total: Long, val progress: Float?) : UpdateDownloadState
    data object Verifying : UpdateDownloadState
    data class Ready(val filePath: String, val info: AppReleaseInfo) : UpdateDownloadState
    data class Failed(val message: String) : UpdateDownloadState
}

sealed interface ApkInstallResult {
    data object Started : ApkInstallResult
    data object NeedPermission : ApkInstallResult
    data class Error(val message: String) : ApkInstallResult
}

/** 软件内更新：静默/手动检查最新 APK → 下载（可取消/进度/后台）→ SHA-256 校验 → FileProvider 安装。 */
class AppUpdateManager(
    private val context: Context,
    private val api: ZakChatApi,
    private val scope: CoroutineScope,
) {
    private val _available = MutableStateFlow<AppReleaseInfo?>(null)
    val available: StateFlow<AppReleaseInfo?> = _available.asStateFlow()
    private val _dismissed = MutableStateFlow(false)
    val dismissed: StateFlow<Boolean> = _dismissed.asStateFlow()
    private val _download = MutableStateFlow<UpdateDownloadState>(UpdateDownloadState.Idle)
    val download: StateFlow<UpdateDownloadState> = _download.asStateFlow()
    private var job: Job? = null

    fun checkSilent() {
        scope.launch { runCatching { checkNow(silent = true) } }
    }

    suspend fun checkNow(silent: Boolean): UpdateCheckResult {
        return try {
            val info = api.fetchLatestApp()
            if (info == null || info.versionCode <= BuildConfig.VERSION_CODE) {
                if (!silent) _available.value = null
                UpdateCheckResult.UpToDate
            } else {
                _available.value = info
                _dismissed.value = false
                UpdateCheckResult.Available(info)
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            if (silent) {
                UpdateCheckResult.UpToDate
            } else {
                UpdateCheckResult.Error((e as? ApiException)?.userMessage() ?: e.message.orEmpty().ifBlank { "检查更新失败" })
            }
        }
    }

    fun dismiss() {
        _dismissed.value = true
    }

    fun startDownload() {
        val info = _available.value ?: return
        if (job?.isActive == true) return
        if (_download.value is UpdateDownloadState.Ready) {
            val ready = _download.value as UpdateDownloadState.Ready
            if (ready.info.versionCode == info.versionCode && File(ready.filePath).isFile) return
        }
        val dir = File(context.cacheDir, "updates").apply { mkdirs() }
        val safeName = info.versionName.ifBlank { "latest" }.replace(Regex("[^A-Za-z0-9._-]"), "_")
        val target = File(dir, "ZakChat-$safeName-release.apk")
        val temp = File(dir, target.name + ".part")
        _download.value = UpdateDownloadState.Downloading(0L, info.size, 0f)
        job = scope.launch(Dispatchers.IO) {
            try {
                val client = ServerPolicy.mediaClient()
                val request = Request.Builder().url(info.apkUrl).header("Accept", "application/octet-stream").build()
                val digest = MessageDigest.getInstance("SHA-256")
                var downloaded = 0L
                var total = info.size
                var lastEmit = 0L
                client.newCall(request).execute().use { response ->
                    if (!response.isSuccessful) throw IOException("下载服务返回 HTTP ${response.code}")
                    val body = response.body ?: throw IOException("下载响应为空")
                    val declared = body.contentLength()
                    if (total <= 0L && declared > 0L) total = declared
                    temp.outputStream().use { out ->
                        body.byteStream().use { input ->
                            val buffer = ByteArray(64 * 1024)
                            while (true) {
                                if (!isActive) throw CancellationException("cancelled")
                                val read = input.read(buffer)
                                if (read < 0) break
                                out.write(buffer, 0, read)
                                digest.update(buffer, 0, read)
                                downloaded += read
                                val now = System.currentTimeMillis()
                                if (now - lastEmit >= 80 || (total > 0 && downloaded >= total)) {
                                    lastEmit = now
                                    val progress = if (total > 0L) (downloaded.toFloat() / total).coerceIn(0f, 1f) else null
                                    _download.value = UpdateDownloadState.Downloading(downloaded, total, progress)
                                }
                            }
                        }
                    }
                }
                if (total > 0 && downloaded != total) throw IOException("下载不完整（$downloaded/$total）")
                _download.value = UpdateDownloadState.Verifying
                val actual = digest.digest().joinToString("") { "%02x".format(it) }
                val expected = info.sha256.trim().lowercase().removePrefix("sha256:")
                if (expected.isNotEmpty() && actual != expected) {
                    temp.delete()
                    _download.value = UpdateDownloadState.Failed("校验失败：安装包 SHA-256 不匹配，请重试")
                    return@launch
                }
                if (target.exists()) target.delete()
                if (!temp.renameTo(target)) throw IOException("无法保存安装包")
                _download.value = UpdateDownloadState.Ready(target.absolutePath, info)
            } catch (e: CancellationException) {
                temp.delete()
                _download.value = UpdateDownloadState.Idle
                throw e
            } catch (e: Exception) {
                temp.delete()
                _download.value = UpdateDownloadState.Failed(downloadError(e))
            }
        }
    }

    fun cancelDownload() {
        job?.cancel()
        job = null
        _download.value = UpdateDownloadState.Idle
    }

    private fun downloadError(e: Exception): String = when (e) {
        is ApiException -> e.userMessage()
        else -> "下载失败：${e.message?.ifBlank { "网络异常" } ?: "网络异常"}"
    }

    fun install(): ApkInstallResult {
        val ready = _download.value as? UpdateDownloadState.Ready ?: return ApkInstallResult.Error("安装包尚未下载完成")
        val file = File(ready.filePath)
        if (!file.isFile) return ApkInstallResult.Error("安装包不存在，请重新下载")
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !context.packageManager.canRequestPackageInstalls()) {
            return ApkInstallResult.NeedPermission
        }
        return try {
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            context.startActivity(intent)
            ApkInstallResult.Started
        } catch (e: SecurityException) {
            ApkInstallResult.Error("安装权限被拒绝")
        } catch (e: Exception) {
            ApkInstallResult.Error("无法启动安装：${e.message ?: "未知错误"}")
        }
    }

    fun openInstallPermissionSettings() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val intent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES).apply {
            data = Uri.parse("package:${context.packageName}")
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(intent) }
    }
}
