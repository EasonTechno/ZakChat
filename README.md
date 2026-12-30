<p align="center">
  <img src="assets/hero.png" alt="ZakChat — 独立即时通讯客户端" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/EasonTechno/ZakChat/releases/download/v0.1.7/ZakChat-0.1.7-release.apk"><b>下载 v0.1.7 APK</b></a>
  &nbsp;·&nbsp;
  <a href="https://82.156.99.214/healthz">服务状态</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/EasonTechno/ZakChat/releases">Releases</a>
  &nbsp;·&nbsp;
  <a href="https://imnzak.cn">imnzak.cn</a>
</p>

<p align="center">
  <img src="assets/screens-1.png" alt="ZakChat 0.1.7 真实截图：朋友圈全宽封面、AI 设置、AI 连接测试" width="100%" />
</p>

<p align="center">
  <img src="assets/screens-2.png" alt="ZakChat 0.1.7 真实截图：记忆来源标签、头像加载与恢复、主页" width="100%" />
</p>

<p align="center"><sub><b>产品矩阵</b> · <b>ZakChat</b> · <a href="https://github.com/EasonTechno/ZakMusic">ZakMusic</a> · <a href="https://github.com/EasonTechno/ZakTodo">ZakTodo</a> · <a href="https://github.com/EasonTechno/LinkerFrame">LinkerFrame</a> · <a href="https://github.com/EasonTechno/USACO-AKer">USACO AKer</a> · <a href="https://github.com/EasonTechno/USACO-Cert">USACO Cert</a></sub></p>

---

<details>
<summary><b>技术栈 · 构建 · License</b></summary>

- **Android**：Kotlin 2.3 · Jetpack Compose · mochi-compose 0.7.1 · SQLite 本地优先 · Coil
- **服务端**：Rust 1.85 · Axum · PostgreSQL 16 · Redis · MinIO/S3 · WebSocket
- **0.1.7 更新**：头像加载与 403 自动恢复；AI 配置 / 错误提示优化；朋友圈全宽封面；记忆来源标签与筛选；在线 / 离线重启恢复
- **0.1.10 服务端更新**：人格蒸馏 `network_error` 根因修复（生产 worker 容器补 egress 网络 + 错误细分/`error_message`/`response_format` 回退）；主页 AI 建议卡片升级为 mochi 画板式 `cards[].blocks` 块组合（text/icon/timeline/chips/stat/progress/button/quote/divider/sparkline/bars，原生 Compose + Mochi 渲染；Android 0.1.10 接入）
- **0.1.11 服务端更新**：虚拟联系人默认策略新增 `auto_distill` 开关（默认 `false`，`GET/PUT /virtual-contacts/{id}/policies/default` 读写）；仅开启后新消息/代发才触发 15s 去抖自动人格蒸馏，默认不建自动 job、不花 token；手动蒸馏始终可用，记忆与回复不受影响
- **文档**：[`app/README.md`](app/README.md) · [`server/README.md`](server/README.md) · [`infra/README.md`](infra/README.md) · [`docs/`](docs/)

```bash
# Android（JDK 17 + Android SDK）
cd app && ./scripts/publish-mochi-local.sh && ./gradlew assembleDebug

# 服务端
cd server && cargo build --release

# 全栈
cd infra && cp .env.example .env && docker compose up -d
```

MIT License · © 2026 [Eason Zhao](https://imnzak.cn) · [@EasonTechno](https://github.com/EasonTechno)
</details>
