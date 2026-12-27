package com.zakchat.android.data

import com.zakchat.android.BuildConfig
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.net.URL

internal object ServerPolicy {
    private val origin = BuildConfig.ZAKCHAT_DEFAULT_API_BASE_URL.toHttpUrl().also {
        check(BuildConfig.DEBUG || (it.isHttps && it.encodedPath == "/" && it.query == null && it.fragment == null))
    }

    // 旧版会话没有可信的来源标记；正式版从独立的会话、游标、待发队列和媒体目录启动。
    val storageSuffix = if (BuildConfig.DEBUG) "" else "_https_${origin.host}_${origin.port}"

    fun base(configured: () -> String): String =
        if (BuildConfig.DEBUG) configured().trim().trimEnd('/').removeSuffix("/api/v1")
        else BuildConfig.ZAKCHAT_DEFAULT_API_BASE_URL

    fun realtimeRequest(configured: () -> String, token: String): Request {
        val root = base(configured)
        val wsRoot = when {
            root.startsWith("https://") -> "wss://" + root.removePrefix("https://")
            BuildConfig.DEBUG && root.startsWith("http://") -> "ws://" + root.removePrefix("http://")
            else -> throw IllegalArgumentException("不支持的实时服务地址")
        }
        return Request.Builder().url("$wsRoot/api/v1/realtime/ws")
            .header("Authorization", "Bearer $token").build()
    }

    private fun checkMediaOrigin(url: HttpUrl) {
        if (!BuildConfig.DEBUG && (!url.isHttps || url.host != origin.host || url.port != origin.port ||
                url.username.isNotEmpty() || url.password.isNotEmpty())) {
            throw IOException("媒体地址必须与服务端同源且使用 HTTPS")
        }
    }

    fun uploadUrl(raw: String): URL {
        val url = raw.toHttpUrlOrNull() ?: throw IOException("无效的媒体上传地址")
        checkMediaOrigin(url)
        return url.toUrl()
    }

    fun mediaClient(): OkHttpClient = OkHttpClient.Builder()
        .followRedirects(BuildConfig.DEBUG)
        .followSslRedirects(BuildConfig.DEBUG)
        .addInterceptor { chain ->
            checkMediaOrigin(chain.request().url)
            chain.proceed(chain.request())
        }.build()
}
