package com.zakchat.android.data.remote

import android.util.Base64
import com.zakchat.android.data.model.ImCredentials
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import java.io.BufferedInputStream
import java.io.EOFException
import java.io.InputStream
import java.net.InetSocketAddress
import java.net.Socket
import java.net.SocketTimeoutException
import java.net.URL
import java.net.URLEncoder
import java.security.SecureRandom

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
 * 与 WS 开发通道共用同一套 SyncManager 唤醒逻辑。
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

/**
 * 实时 WS 开发通道（`/api/v1/realtime/ws?token=<access_token>`）。
 * 仅依赖 JDK Socket 实现 RFC6455 客户端握手、文本帧读取与 ping/pong；断线指数退避重连。
 */
class WsRealtimeTransport(
    private val baseUrlProvider: () -> String,
    private val tokenProvider: () -> String?,
) : RealtimeTransport {
    override val channelName: String = "ws-dev"

    @Volatile
    private var running = false
    private var job: Job? = null
    private var socket: Socket? = null
    private var wake: ((String) -> Unit)? = null
    private var stateSink: ((String) -> Unit)? = null
    private val random = SecureRandom()

    override fun start(scope: CoroutineScope, onWake: (String) -> Unit, onState: (String) -> Unit) {
        wake = onWake
        stateSink = onState
        running = true
        job?.cancel()
        job = scope.launch(Dispatchers.IO) { loop() }
    }

    override fun stop() {
        running = false
        runCatching { socket?.close() }
        socket = null
        job?.cancel()
        job = null
        stateSink?.invoke("ws-stopped")
    }

    private suspend fun loop() {
        var backoff = 1000L
        while (running && currentCoroutineContextIsActive()) {
            val token = tokenProvider()?.takeIf { it.isNotBlank() }
            if (token == null) {
                stateSink?.invoke("ws-no-token")
                delay(2000)
                continue
            }
            val startedAt = System.currentTimeMillis()
            try {
                stateSink?.invoke("ws-connecting")
                val base = baseUrlProvider().trim().trimEnd('/')
                val parsed = URL(if (base.contains("://")) base else "http://$base")
                val secure = parsed.protocol == "https" || parsed.protocol == "wss"
                if (secure) {
                    stateSink?.invoke("ws-tls-unsupported")
                    delay(5000)
                    continue
                }
                val host = parsed.host
                val port = if (parsed.port > 0) parsed.port else 80
                val basePath = parsed.path.orEmpty().trimEnd('/')
                val path = "$basePath/api/v1/realtime/ws?token=${URLEncoder.encode(token, "UTF-8")}"
                val sock = Socket()
                socket = sock
                sock.connect(InetSocketAddress(host, port), 8000)
                sock.soTimeout = 20000
                val input = BufferedInputStream(sock.getInputStream())
                val output = sock.getOutputStream()
                val keyBytes = ByteArray(16).also { random.nextBytes(it) }
                val key = Base64.encodeToString(keyBytes, Base64.NO_WRAP)
                val hostHeader = if (port == 80) host else "$host:$port"
                val request = "GET $path HTTP/1.1\r\n" +
                    "Host: $hostHeader\r\n" +
                    "Upgrade: websocket\r\n" +
                    "Connection: Upgrade\r\n" +
                    "Sec-WebSocket-Key: $key\r\n" +
                    "Sec-WebSocket-Version: 13\r\n\r\n"
                output.write(request.toByteArray(Charsets.UTF_8))
                output.flush()
                val header = readHttpHeader(input)
                if (!header.startsWith("HTTP/1.1 101") && !header.startsWith("HTTP/1.0 101")) {
                    stateSink?.invoke("ws-handshake-failed")
                    sock.close()
                    delay(backoff)
                    backoff = (backoff * 2).coerceAtMost(10000)
                    continue
                }
                stateSink?.invoke("ws-connected")
                backoff = 1000L
                readFrames(input, output, sock)
                val lasted = System.currentTimeMillis() - startedAt
                if (lasted > 15000) backoff = 1000L
            } catch (_: SocketTimeoutException) {
                // 由 readFrames 内部处理；此处仅兜底
            } catch (_: Throwable) {
                // 连接失败 → 退避重连
            } finally {
                runCatching { socket?.close() }
                socket = null
            }
            if (running) {
                stateSink?.invoke("ws-disconnected")
                delay(backoff)
                backoff = (backoff * 2).coerceAtMost(10000)
            }
        }
    }

    private fun currentCoroutineContextIsActive(): Boolean = true

    private fun readHttpHeader(input: InputStream): String {
        val sb = StringBuilder()
        var last4 = 0
        while (true) {
            val b = input.read()
            if (b == -1) throw EOFException("handshake closed")
            sb.append(b.toChar())
            last4 = (last4 shl 8) or b
            if (last4 == 0x0D0A0D0A) break
            if (sb.length > 16384) throw IllegalStateException("handshake too large")
        }
        return sb.toString()
    }

    private suspend fun readFrames(input: InputStream, output: java.io.OutputStream, sock: Socket) {
        while (running && !sock.isClosed) {
            val b1 = try {
                input.read()
            } catch (_: SocketTimeoutException) {
                sendFrame(output, opcode = 0x9, payload = ByteArray(0))
                continue
            }
            if (b1 == -1) break
            val b2 = input.read()
            if (b2 == -1) break
            val opcode = b1 and 0x0F
            val masked = (b2 and 0x80) != 0
            var length = (b2 and 0x7F).toLong()
            if (length == 126L) {
                val hi = input.read().also { if (it < 0) return }.toLong()
                val lo = input.read().also { if (it < 0) return }.toLong()
                length = (hi shl 8) or lo
            } else if (length == 127L) {
                var v = 0L
                repeat(8) {
                    val x = input.read()
                    if (x < 0) return
                    v = (v shl 8) or x.toLong()
                }
                length = v
            }
            if (length < 0 || length > 8 * 1024 * 1024) break
            val maskKey = if (masked) ByteArray(4) { input.read().takeIf { it >= 0 }?.toByte() ?: 0 } else null
            val payload = ByteArray(length.toInt())
            var offset = 0
            while (offset < payload.size) {
                val n = input.read(payload, offset, payload.size - offset)
                if (n < 0) throw EOFException("frame closed")
                offset += n
            }
            if (maskKey != null) {
                for (i in payload.indices) payload[i] = (payload[i].toInt() xor maskKey[i % 4].toInt()).toByte()
            }
            when (opcode) {
                0x1 -> handleText(String(payload, Charsets.UTF_8))
                0x8 -> return
                0x9 -> sendFrame(output, opcode = 0xA, payload = payload)
                0xA -> Unit
                else -> Unit
            }
        }
    }

    private fun handleText(text: String) {
        val type = runCatching { JSONObject(text).optString("type") }.getOrDefault("")
        when (type) {
            "", "pong", "connected" -> {
                if (type == "connected") stateSink?.invoke("ws-connected")
            }
            else -> wake?.invoke(text)
        }
    }

    private fun sendFrame(output: java.io.OutputStream, opcode: Int, payload: ByteArray) {
        val mask = ByteArray(4).also { random.nextBytes(it) }
        val header = ArrayList<Byte>(6 + payload.size)
        header.add((0x80 or opcode).toByte())
        when {
            payload.size < 126 -> header.add((0x80 or payload.size).toByte())
            payload.size <= 0xFFFF -> {
                header.add((0x80 or 126).toByte())
                header.add(((payload.size shr 8) and 0xFF).toByte())
                header.add((payload.size and 0xFF).toByte())
            }
            else -> {
                header.add((0x80 or 127).toByte())
                for (i in 7 downTo 0) header.add(((payload.size.toLong() shr (8 * i)) and 0xFF).toByte())
            }
        }
        mask.forEach { header.add(it) }
        val maskedPayload = ByteArray(payload.size) { i -> (payload[i].toInt() xor mask[i % 4].toInt()).toByte() }
        synchronized(output) {
            output.write(header.toByteArray())
            output.write(maskedPayload)
            output.flush()
        }
    }
}
