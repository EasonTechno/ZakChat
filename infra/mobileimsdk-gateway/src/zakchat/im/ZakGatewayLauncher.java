package zakchat.im;

import com.google.gson.Gson;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;

import io.netty.channel.Channel;
import io.netty.handler.ssl.SslContextBuilder;

import net.x52im.mobileimsdk.server.ServerLauncher;
import net.x52im.mobileimsdk.server.event.MessageQoSEventListenerS2C;
import net.x52im.mobileimsdk.server.event.ServerEventListener;
import net.x52im.mobileimsdk.server.network.Gateway;
import net.x52im.mobileimsdk.server.network.GatewayTCP;
import net.x52im.mobileimsdk.server.network.MBObserver;
import net.x52im.mobileimsdk.server.processor.OnlineProcessor;
import net.x52im.mobileimsdk.server.protocal.Protocal;
import net.x52im.mobileimsdk.server.qos.QoS4ReciveDaemonC2S;
import net.x52im.mobileimsdk.server.qos.QoS4SendDaemonS2C;
import net.x52im.mobileimsdk.server.utils.LocalSendHelper;
import net.x52im.mobileimsdk.server.utils.ServerToolKits;

import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.InetSocketAddress;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Locale;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;

/**
 * ZakChat MobileIMSDK sidecar (MobileIMSDKServer_Open v6.4).
 *
 * <p>Responsibilities (docs/architecture.md ADR-003 / ADR-005):
 * <ul>
 *   <li>TCP 8901 only ({@code GatewayTCP}), no UDP/WebSocket gateways.</li>
 *   <li>{@code onUserLoginVerify}: offline HS256 JWT verification with the
 *       shared {@code IM_JWT_SECRET} ({@code typ=im}, {@code sub=im_user_id},
 *       {@code uid}, {@code did}, {@code exp}); rejects tokens whose
 *       {@code sub != "u"+hex(uid)+"d"+sha256(did)[0..12]}.</li>
 *   <li>{@code POST /internal/push}: delivers the Rust {@code RealtimeEnvelope}
 *       JSON string to each target {@code im_user_id} via
 *       {@code LocalSendHelper.sendData(..., QoS=true, typeu=1001)}.</li>
 *   <li>{@code POST /internal/kick}: kicks an {@code im_user_id} offline via
 *       {@code LocalSendHelper.sendKickout}.</li>
 *   <li>{@code GET /internal/healthz}, {@code GET /internal/online/{id}}.</li>
 * </ul>
 *
 * The sidecar is a pure S2C wake-up channel: application messages are never
 * accepted C2S/C2C (REST + sync_events is the source of truth).
 */
public class ZakGatewayLauncher {
    private static final Gson GSON = new Gson();
    private static final int MAX_BODY_BYTES = 1024 * 1024;

    private static String internalToken;
    private static String[] jwtSecrets;
    private static HttpServer httpServer;

    public static void main(String[] args) throws Exception {
        int tcpPort = intEnv("IM_TCP_PORT", 8901);
        int httpPort = intEnv("IM_HTTP_PORT", 8099);
        int frameMax = intEnv("IM_TCP_FRAME_MAX", 65536);
        int httpThreads = intEnv("IM_HTTP_THREADS", 4);
        boolean useTls = boolEnv("IM_USE_TLS", false);

        loadJwtSecrets();
        internalToken = envOpt("IM_INTERNAL_TOKEN");
        if (internalToken == null || internalToken.isEmpty()) {
            internalToken = envRequired("INTERNAL_TOKEN");
        }
        if (internalToken.length() < 8) {
            throw new IllegalStateException("internal token is too short");
        }

        // Only TCP gateway (TCP 8901); no UDP/WebSocket listeners.
        GatewayTCP.PORT = tcpPort;
        GatewayTCP.TCP_FRAME_MAX_BODY_LENGTH = frameMax;
        ServerLauncher.supportedGateways = Gateway.SOCKET_TYPE_TCP;
        ServerLauncher.bridgeEnabled = false;
        ServerToolKits.setSenseModeTCP(ServerToolKits.SenseModeTCP.MODE_5S);
        QoS4SendDaemonS2C.getInstance().setDebugable(false);
        QoS4ReciveDaemonC2S.getInstance().setDebugable(false);

        if (useTls) {
            String certPath = envRequired("IM_TLS_CERT_PATH");
            String keyPath = envRequired("IM_TLS_KEY_PATH");
            GatewayTCP.sslContext = SslContextBuilder
                    .forServer(new File(certPath), new File(keyPath))
                    .build();
        }

        final Launcher launcher = new Launcher();
        launcher.startup();

        httpServer = HttpServer.create(new InetSocketAddress("0.0.0.0", httpPort), 64);
        httpServer.createContext("/internal/healthz", ZakGatewayLauncher::handleHealth);
        httpServer.createContext("/internal/push", ZakGatewayLauncher::handlePush);
        httpServer.createContext("/internal/kick", ZakGatewayLauncher::handleKick);
        httpServer.createContext("/internal/online/", ZakGatewayLauncher::handleOnline);
        httpServer.setExecutor(Executors.newFixedThreadPool(Math.max(1, httpThreads)));
        httpServer.start();

        Runtime.getRuntime().addShutdownHook(new Thread(() -> {
            try {
                if (httpServer != null) {
                    httpServer.stop(0);
                }
                launcher.shutdown();
            } catch (Exception ignored) {
                // best-effort shutdown
            }
        }));

        System.out.println("[zakchat-im] ready tcp=" + tcpPort + " http=" + httpPort
                + " frame_max=" + frameMax + " tls=" + useTls);
        new CountDownLatch(1).await();
    }

    private static class Launcher extends ServerLauncher {
        Launcher() throws IOException {
            super();
        }

        @Override
        protected void initListeners() {
            this.setServerEventListener(new AuthAndDropListener());
            this.setServerMessageQoSEventListener(new QosListener());
        }
    }

    // ------------------------------------------------------------------
    // MobileIMSDK event listener: login verification + S2C-only policy
    // ------------------------------------------------------------------
    static class AuthAndDropListener implements ServerEventListener {
        @Override
        public int onUserLoginVerify(String userId, String token, String extra, Channel session) {
            if (verifyImToken(token, userId)) {
                return 0;
            }
            System.out.println("[zakchat-im] login rejected userId=" + safe(userId));
            // MobileIMSDK business error codes must be >= 1025.
            return 1025;
        }

        @Override
        public void onUserLoginSucess(String userId, String extra, Channel session) {
            System.out.println("[zakchat-im] login ok userId=" + safe(userId));
        }

        @Override
        public void onUserLogout(String userId, Channel session, int beKickoutCode) {
            System.out.println("[zakchat-im] logout userId=" + safe(userId)
                    + " beKickoutCode=" + beKickoutCode);
        }

        @Override
        public boolean onTransferMessage4C2SBefore(Protocal p, Channel session) {
            // App-level C2S messages are not supported (REST is the only write path).
            return false;
        }

        @Override
        public boolean onTransferMessage4C2CBefore(Protocal p, Channel session) {
            return false;
        }

        @Override
        public boolean onTransferMessage4C2S(Protocal p, Channel session) {
            return false;
        }

        @Override
        public void onTransferMessage4C2C(Protocal p) {
            // dropped
        }

        @Override
        public boolean onTransferMessage_RealTimeSendFaild(Protocal p) {
            // No offline store here; clients reconcile via /sync/events.
            return false;
        }

        @Override
        public void onTransferMessage4C2C_AfterBridge(Protocal p) {
            // bridge disabled
        }
    }

    static class QosListener implements MessageQoSEventListenerS2C {
        @Override
        public void messagesLost(ArrayList<Protocal> lostMessages) {
            System.out.println("[zakchat-im] qos messagesLost count="
                    + (lostMessages == null ? 0 : lostMessages.size()));
        }

        @Override
        public void messagesBeReceived(String theFingerPrint) {
            // no-op
        }
    }

    // ------------------------------------------------------------------
    // JWT verification (HS256, same claims as Rust auth::jwt)
    // ------------------------------------------------------------------
    private static synchronized void loadJwtSecrets() {
        if (jwtSecrets != null) {
            return;
        }
        String secret = envRequired("IM_JWT_SECRET");
        String prev = envOpt("IM_JWT_SECRET_PREV");
        jwtSecrets = prev == null || prev.isEmpty()
                ? new String[]{secret}
                : new String[]{secret, prev};
    }

    static boolean verifyImToken(String token, String expectedUserId) {
        if (token == null || expectedUserId == null || expectedUserId.isEmpty()) {
            return false;
        }
        loadJwtSecrets();
        String[] parts = token.split("\\.");
        if (parts.length != 3) {
            return false;
        }
        try {
            Base64.Decoder decoder = Base64.getUrlDecoder();
            byte[] headerBytes = decoder.decode(parts[0]);
            byte[] payloadBytes = decoder.decode(parts[1]);
            byte[] signature = decoder.decode(parts[2]);
            JsonObject header = JsonParser.parseString(
                    new String(headerBytes, StandardCharsets.UTF_8)).getAsJsonObject();
            if (!header.has("alg") || !"HS256".equals(header.get("alg").getAsString())) {
                return false;
            }
            String signingInput = parts[0] + "." + parts[1];
            boolean signatureOk = false;
            for (String secret : jwtSecrets) {
                Mac mac = Mac.getInstance("HmacSHA256");
                mac.init(new SecretKeySpec(secret.getBytes(StandardCharsets.UTF_8), "HmacSHA256"));
                byte[] expected = mac.doFinal(signingInput.getBytes(StandardCharsets.UTF_8));
                if (MessageDigest.isEqual(expected, signature)) {
                    signatureOk = true;
                    break;
                }
            }
            if (!signatureOk) {
                return false;
            }
            JsonObject claims = JsonParser.parseString(
                    new String(payloadBytes, StandardCharsets.UTF_8)).getAsJsonObject();
            if (!"im".equals(asString(claims, "typ"))) {
                return false;
            }
            String sub = asString(claims, "sub");
            String uid = asString(claims, "uid");
            String did = asString(claims, "did");
            if (sub == null || uid == null || did == null || did.isEmpty()) {
                return false;
            }
            if (!sub.equals(expectedUserId)) {
                return false;
            }
            if (!sub.equals(expectedImUserId(uid, did))) {
                return false;
            }
            long exp = claims.has("exp") ? claims.get("exp").getAsLong() : 0L;
            long now = System.currentTimeMillis() / 1000L;
            return exp > now;
        } catch (Exception e) {
            return false;
        }
    }

    static String expectedImUserId(String uid, String did) {
        try {
            String uidHex = uid.replace("-", "").toLowerCase(Locale.ROOT);
            if (!uidHex.matches("[0-9a-f]{32}")) {
                return "";
            }
            byte[] digest = MessageDigest.getInstance("SHA-256")
                    .digest(did.getBytes(StandardCharsets.UTF_8));
            StringBuilder hex = new StringBuilder(digest.length * 2);
            for (byte b : digest) {
                hex.append(String.format("%02x", b));
            }
            return "u" + uidHex + "d" + hex.substring(0, 12);
        } catch (Exception e) {
            return "";
        }
    }

    // ------------------------------------------------------------------
    // Internal HTTP bridge
    // ------------------------------------------------------------------
    private static void handleHealth(HttpExchange exchange) throws IOException {
        if (!"GET".equalsIgnoreCase(exchange.getRequestMethod())) {
            respondError(exchange, 405, "method_not_allowed", "GET required");
            return;
        }
        JsonObject body = new JsonObject();
        body.addProperty("status", "ok");
        body.addProperty("service", "mobileimsdk-gateway");
        body.addProperty("tcp_port", GatewayTCP.PORT);
        body.addProperty("online_sessions",
                OnlineProcessor.getInstance().getOnlineSessions().size());
        respond(exchange, 200, body);
    }

    private static void handleOnline(HttpExchange exchange) throws IOException {
        if (!requireInternalToken(exchange)) {
            return;
        }
        if (!"GET".equalsIgnoreCase(exchange.getRequestMethod())) {
            respondError(exchange, 405, "method_not_allowed", "GET required");
            return;
        }
        String path = exchange.getRequestURI().getPath();
        String prefix = "/internal/online/";
        String imUserId = path.length() > prefix.length() ? path.substring(prefix.length()) : "";
        if (imUserId.isEmpty()) {
            respondError(exchange, 400, "bad_request", "missing im_user_id");
            return;
        }
        Channel session = OnlineProcessor.getInstance().getOnlineSession(imUserId);
        JsonObject body = new JsonObject();
        body.addProperty("im_user_id", imUserId);
        body.addProperty("online", session != null && session.isActive());
        respond(exchange, 200, body);
    }

    private static void handlePush(HttpExchange exchange) throws IOException {
        if (!requireInternalToken(exchange)) {
            return;
        }
        if (!"POST".equalsIgnoreCase(exchange.getRequestMethod())) {
            respondError(exchange, 405, "method_not_allowed", "POST required");
            return;
        }
        String raw = readBody(exchange);
        if (raw == null) {
            return;
        }
        JsonObject request;
        try {
            request = JsonParser.parseString(raw).getAsJsonObject();
        } catch (Exception e) {
            respondError(exchange, 400, "bad_request", "invalid JSON body");
            return;
        }
        if (!request.has("targets") || !request.get("targets").isJsonArray()
                || !request.has("envelope")) {
            respondError(exchange, 422, "validation_error", "targets[] and envelope are required");
            return;
        }
        JsonArray targets = request.getAsJsonArray("targets");
        String envelopeJson = GSON.toJson(request.get("envelope"));
        JsonArray results = new JsonArray();
        for (JsonElement targetElement : targets) {
            String target = targetElement.getAsString();
            Channel session = OnlineProcessor.getInstance().getOnlineSession(target);
            boolean online = session != null && session.isActive();
            boolean sent = false;
            if (online) {
                sent = deliver(target, envelopeJson);
            }
            JsonObject result = new JsonObject();
            result.addProperty("target", target);
            result.addProperty("online", online);
            result.addProperty("sent", sent);
            results.add(result);
        }
        JsonObject response = new JsonObject();
        response.add("results", results);
        respond(exchange, 200, response);
    }

    private static boolean deliver(String target, String envelopeJson) {
        final CountDownLatch latch = new CountDownLatch(1);
        final boolean[] ok = {false};
        try {
            LocalSendHelper.sendData(target, envelopeJson, true, 1001, new MBObserver() {
                @Override
                public void update(boolean sendOK, Object extraObj) {
                    ok[0] = sendOK;
                    latch.countDown();
                }
            });
            latch.await(2, TimeUnit.SECONDS);
            return ok[0];
        } catch (Exception e) {
            System.out.println("[zakchat-im] push failed target=" + safe(target)
                    + " error=" + e.getMessage());
            return false;
        }
    }

    private static void handleKick(HttpExchange exchange) throws IOException {
        if (!requireInternalToken(exchange)) {
            return;
        }
        if (!"POST".equalsIgnoreCase(exchange.getRequestMethod())) {
            respondError(exchange, 405, "method_not_allowed", "POST required");
            return;
        }
        String raw = readBody(exchange);
        if (raw == null) {
            return;
        }
        JsonObject request;
        try {
            request = JsonParser.parseString(raw).getAsJsonObject();
        } catch (Exception e) {
            respondError(exchange, 400, "bad_request", "invalid JSON body");
            return;
        }
        String imUserId = asString(request, "im_user_id");
        if (imUserId == null || imUserId.isEmpty()) {
            respondError(exchange, 422, "validation_error", "im_user_id is required");
            return;
        }
        int code = request.has("code") ? request.get("code").getAsInt() : 2;
        String reason = asString(request, "reason");
        if (reason == null || reason.isEmpty()) {
            reason = "device_removed_or_password_changed";
        }
        Channel session = OnlineProcessor.getInstance().getOnlineSession(imUserId);
        boolean online = session != null && session.isActive();
        boolean kicked = false;
        if (online) {
            try {
                LocalSendHelper.sendKickout(session, imUserId, code, reason);
                kicked = true;
            } catch (Exception e) {
                System.out.println("[zakchat-im] kick failed target=" + safe(imUserId)
                        + " error=" + e.getMessage());
            }
        }
        JsonObject response = new JsonObject();
        response.addProperty("im_user_id", imUserId);
        response.addProperty("online", online);
        response.addProperty("kicked", kicked);
        respond(exchange, 200, response);
    }

    private static boolean requireInternalToken(HttpExchange exchange) throws IOException {
        String provided = exchange.getRequestHeaders().getFirst("X-Internal-Token");
        if (provided == null || !MessageDigest.isEqual(
                provided.getBytes(StandardCharsets.UTF_8),
                internalToken.getBytes(StandardCharsets.UTF_8))) {
            respondError(exchange, 401, "invalid_internal_token",
                    "missing or invalid X-Internal-Token");
            return false;
        }
        return true;
    }

    private static String readBody(HttpExchange exchange) throws IOException {
        try (InputStream in = exchange.getRequestBody();
             ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] buffer = new byte[4096];
            int total = 0;
            int n;
            while ((n = in.read(buffer)) != -1) {
                total += n;
                if (total > MAX_BODY_BYTES) {
                    respondError(exchange, 413, "payload_too_large", "body exceeds 1 MiB");
                    return null;
                }
                out.write(buffer, 0, n);
            }
            return out.toString(StandardCharsets.UTF_8);
        }
    }

    private static void respondError(HttpExchange exchange, int status, String code, String message)
            throws IOException {
        JsonObject error = new JsonObject();
        error.addProperty("code", code);
        error.addProperty("message", message);
        JsonObject body = new JsonObject();
        body.add("error", error);
        respond(exchange, status, body);
    }

    private static void respond(HttpExchange exchange, int status, JsonObject body)
            throws IOException {
        byte[] bytes = GSON.toJson(body).getBytes(StandardCharsets.UTF_8);
        exchange.getResponseHeaders().set("Content-Type", "application/json; charset=utf-8");
        exchange.sendResponseHeaders(status, bytes.length);
        try (OutputStream out = exchange.getResponseBody()) {
            out.write(bytes);
        } catch (IOException ignored) {
            // client disconnected
        }
    }

    // ------------------------------------------------------------------
    // helpers
    // ------------------------------------------------------------------
    private static String asString(JsonObject object, String key) {
        if (object == null || !object.has(key) || object.get(key).isJsonNull()) {
            return null;
        }
        try {
            return object.get(key).getAsString();
        } catch (Exception e) {
            return null;
        }
    }

    private static String safe(String value) {
        return value == null ? "" : value.replaceAll("[^a-zA-Z0-9_\\-]", "_");
    }

    private static String envOpt(String key) {
        String value = System.getenv(key);
        if (value == null) {
            return null;
        }
        value = value.trim();
        return value.isEmpty() ? null : value;
    }

    private static String envRequired(String key) {
        String value = envOpt(key);
        if (value == null) {
            throw new IllegalStateException("missing required environment variable " + key);
        }
        return value;
    }

    private static int intEnv(String key, int defaultValue) {
        String value = envOpt(key);
        if (value == null) {
            return defaultValue;
        }
        return Integer.parseInt(value);
    }

    private static boolean boolEnv(String key, boolean defaultValue) {
        String value = envOpt(key);
        if (value == null) {
            return defaultValue;
        }
        return value.equalsIgnoreCase("true") || value.equals("1");
    }
}
