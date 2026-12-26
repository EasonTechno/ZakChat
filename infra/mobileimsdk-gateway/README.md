# mobileimsdk-gateway（MobileIMSDK sidecar）

`docs/architecture.md` ADR-003 / ADR-005 与 roadmap §5.1.6 的方案 A sidecar：
只承担 **S2C 唤醒**（`typeu=1001`, `QoS=true`），业务消息/同步的唯一真相源仍是 Rust REST + PostgreSQL `sync_events`。

## 组件

- `src/zakchat/im/ZakGatewayLauncher.java`：`ServerLauncher` 子类，仅开 TCP `8901`；`onUserLoginVerify` 用共享 `IM_JWT_SECRET` 离线验签 HS256 JWT（`typ=im`、`sub=im_user_id`、`uid`、`did`、`exp`，并校验 `sub == u<uid_hex>d<sha256(did)[..12]>`，支持 `IM_JWT_SECRET_PREV` 双密钥过渡）；拒绝所有 C2S/C2C 应用消息。
- 内置 JDK `HttpServer`（默认 `8099`，仅内网）：
  - `POST /internal/push`（`X-Internal-Token`）：请求 `{"targets":["u…d…"],"envelope":{...}}`；逐目标调用 `LocalSendHelper.sendData(im_user_id, envelopeJson, QoS=true, typeu=1001)`，响应 `{"results":[{"target":"…","online":true,"sent":true}]}`。
  - `POST /internal/kick`（`X-Internal-Token`）：请求 `{"im_user_id":"…","code":2,"reason?":"…"}`；在线则 `LocalSendHelper.sendKickout`，响应 `{"im_user_id","online","kicked"}`。
  - `GET /internal/online/{im_user_id}`（`X-Internal-Token`）：`{"im_user_id","online"}`。
  - `GET /internal/healthz`（无鉴权）：`{"status":"ok","service":"mobileimsdk-gateway","tcp_port":8901,"online_sessions":N}`。
- `Dockerfile`：构建期从固定 commit（v6.4，`00d9eff4…`）下载 MobileIMSDKServer_Open 官方 `MobileIMSDKServer.jar` 与 Netty/Gson/Log4j 依赖，`javac` 编译后以 `10001:10001` 非 root 运行。

## 环境变量

| 变量 | 默认 | 说明 |
| --- | --- | --- |
| `IM_TCP_PORT` | `8901` | MobileIMSDK TCP 监听端口 |
| `IM_TCP_FRAME_MAX` | `65536` | 最大 TCP 帧体（字节） |
| `IM_HTTP_PORT` | `8099` | 内部 HTTP 桥端口（compose 内网） |
| `IM_JWT_SECRET`（≥32） | 必填 | 与 Rust `IM_JWT_SECRET` 一致，验签 `typ=im` JWT |
| `IM_JWT_SECRET_PREV` | 可选 | 轮换过渡期旧密钥 |
| `IM_INTERNAL_TOKEN` / `INTERNAL_TOKEN` | 必填 | 与 Rust `INTERNAL_TOKEN` 一致 |
| `IM_USE_TLS` / `IM_TLS_CERT_PATH` / `IM_TLS_KEY_PATH` | `false` | 开启 TCP TLS（Netty 需要 PKCS#8 私钥） |
| `JAVA_OPTS` | `-Xms128m -Xmx256m` | JVM 参数 |

## 构建与运行

```sh
docker build -t zakchat/mobileimsdk-gateway:dev infra/mobileimsdk-gateway
docker run --rm -p 8901:8901 -p 127.0.0.1:8099:8099 \
  -e IM_JWT_SECRET=... -e IM_INTERNAL_TOKEN=... \
  zakchat/mobileimsdk-gateway:dev
```

Compose 中见 `infra/docker-compose.yml` 的 `mobileimsdk-gateway` 服务（默认 profile `im`，或 `docker compose --profile app up -d` 一并启动）。
Rust 侧通过 `IM_SIDECAR_URL=http://mobileimsdk-gateway:8099` + `INTERNAL_TOKEN` 启用 `SidecarTransport`：
`devices` 表中活跃设备的 `im_user_id` 作为 `targets`，网络错误/5xx 按 `SIDECAR_RETRY_ATTEMPTS`/`SIDECAR_RETRY_BASE_MS` 退避重试；
设备删除/改密触发 `/internal/kick`。

## 已知缺口 / 后续

- Rust 侧尚未消费 `zakchat:realtime:retry` Stream 对离线目标做后台重试（当前离线设备依赖 `/api/v1/sync/events` 拉取补齐；sidecar 返回的 `offline` 结果已记录 warning）。
- 真实 Android 双设备 E2E（roadmap §5.1.6）需在模拟器/真机上配合官方 MobileIMSDK Android SDK 验证。
- P3 前按部署决策启用 TLS（`IM_USE_TLS=true` + 证书挂载）。
