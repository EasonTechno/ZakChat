package com.zakchat.android.data.remote

import com.zakchat.android.data.ServerPolicy
import com.zakchat.android.data.model.ImCredentials
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONObject
import java.util.concurrent.TimeUnit

/**
 * 实时传输抽象。方案 A：REST + Postgres 是唯一真相源，实时通道只做唤醒提示；
 * 收到任意信封后客户端调用 `GET /api/v1/sync/events?cursor=` 增量同步。
 */
interface RealtimeTransport {
    val channelName: String

    /** 启动连接（在 [scope] 内循环重连）；[onWake] 在收到唤醒信封时回调原始 JSON。 */
    fun start(scope: CoroutineScope, onWake: (String) -> Unit, onState: (String) -> Unit)

    fun stop()
}

/**
 * MobileIMSDK sidecar 适配接口（保留）：
 * 官方 SDK 登录后把 `LocalSendHelper.sendData` 收到的 `RealtimeEnvelope` 字符串交给 [onSidecarEnvelope]，
 * 与 WS 通道共用同一套 SyncManager 唤醒逻辑。
 */
interface MobileImSdkBridge {
    /** 使用设备级 `im_user_id` 与 `typ=im` JWT 登录 MobileIMSDK（TCP）。 */
    suspend fun login(credentials: ImCredentials): Boolean
    fun logout()
}

object NoopMobileImSdkBridge : MobileImSdkBridge {
    override suspend fun login(credentials: ImCredentials): Boolean = false
    override fun logout() {}
}

class MobileImSdkRealtimeAdapter(
    private val api: ZakChatApi,
    private val session: SessionStore,
    private val bridge: MobileImSdkBridge = NoopMobileImSdkBridge,
) : RealtimeTransport {
    override val channelName: String = "mobileimsdk-sidecar"

    private var job: Job? = null
    private var wake: ((String) -> Unit)? = null
    private var stateSink: ((String) -> Unit)? = null

    override fun start(scope: CoroutineScope, onWake: (String) -> Unit, onState: (String) -> Unit) {
        if (!com.zakchat.android.BuildConfig.DEBUG) return
        wake = onWake
        stateSink = onState
        job?.cancel()
        job = scope.launch(Dispatchers.IO) {
            onState("im-credentials-loading")
            runCatching { api.imToken() }
                .onSuccess { im ->
                    session.updateIm(im)
                    onState(if (runCatching { bridge.login(im) }.getOrDefault(false)) "im-sidecar-connected" else "im-sidecar-unavailable")
                }
                .onFailure { onState("im-credentials-failed") }
        }
    }

    /** 供 MobileIMSDK SDK 收到的唤醒信封入口（保留适配接口）。 */
    fun onSidecarEnvelope(json: String) {
        wake?.invoke(json)
    }

    fun currentCredentials(): ImCredentials? = session.im.value

    override fun stop() {
        job?.cancel()
        job = null
        runCatching { bridge.logout() }
        stateSink?.invoke("im-sidecar-stopped")
    }
}

/** 由 OkHttp 执行 WSS 握手、证书链及 IP SAN 验证，不跟随重定向。 */
class WsRealtimeTransport(
    private val baseUrlProvider: () -> String,
    private val tokenProvider: () -> String?,
) : RealtimeTransport {
    override val channelName: String = "websocket"
    private val client = OkHttpClient.Builder()
        .followRedirects(false)
        .followSslRedirects(false)
        .pingInterval(20, TimeUnit.SECONDS)
        .build()
    private var job: Job? = null

    override fun start(scope: CoroutineScope, onWake: (String) -> Unit, onState: (String) -> Unit) {
        job?.cancel()
        job = scope.launch(Dispatchers.IO) {
            var backoff = 1000L
            while (isActive) {
                val token = tokenProvider()
                if (token.isNullOrBlank()) {
                    onState("ws-no-token")
                    delay(2000)
                    continue
                }
                onState("ws-connecting")
                val request = try {
                    ServerPolicy.realtimeRequest(baseUrlProvider, token)
                } catch (_: IllegalArgumentException) {
                    onState("ws-invalid-config")
                    delay(5000)
                    continue
                }
                val ended = CompletableDeferred<Unit>()
                val startedAt = System.nanoTime()
                val socket = client.newWebSocket(request, object : WebSocketListener() {
                    override fun onOpen(webSocket: WebSocket, response: Response) {
                        if (isActive) onState("ws-connected")
                    }

                    override fun onMessage(webSocket: WebSocket, text: String) {
                        if (!isActive) return
                        when (runCatching { JSONObject(text).optString("type") }.getOrNull()) {
                            null, "", "pong", "connected" -> Unit
                            else -> onWake(text)
                        }
                    }

                    override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                        webSocket.close(1000, null)
                    }

                    override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                        ended.complete(Unit)
                    }

                    override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                        ended.complete(Unit)
                    }
                })
                try {
                    ended.await()
                } finally {
                    socket.cancel()
                }
                onState("ws-disconnected")
                if (System.nanoTime() - startedAt > TimeUnit.SECONDS.toNanos(15)) backoff = 1000L
                delay(backoff)
                backoff = (backoff * 2).coerceAtMost(10000)
            }
        }
    }

    override fun stop() {
        job?.cancel()
        job = null
    }
}
