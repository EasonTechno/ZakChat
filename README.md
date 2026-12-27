<p align="center">
  <img src="assets/hero.png" alt="ZakChat — 独立即时通讯客户端" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/EasonTechno/ZakChat/releases/download/v0.1.4/ZakChat-0.1.4-release.apk"><b>下载 v0.1.4 APK</b></a>
  &nbsp;·&nbsp;
  <a href="https://82.156.99.214/healthz">服务状态</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/EasonTechno/ZakChat/releases">Releases</a>
  &nbsp;·&nbsp;
  <a href="https://imnzak.cn">imnzak.cn</a>
</p>

<p align="center">
  <img src="assets/screens-1.png" alt="ZakChat 0.1.4 真实截图：主页五卡堆叠、控制面板代发、控制面板好友" width="100%" />
</p>

<p align="center">
  <img src="assets/screens-2.png" alt="ZakChat 0.1.4 真实截图：代发视角聊天、群聊、私聊无重复气泡" width="100%" />
</p>

<p align="center"><sub><b>产品矩阵</b> · <b>ZakChat</b> · <a href="https://github.com/EasonTechno/ZakMusic">ZakMusic</a> · <a href="https://github.com/EasonTechno/ZakTodo">ZakTodo</a> · <a href="https://github.com/EasonTechno/LinkerFrame">LinkerFrame</a> · <a href="https://github.com/EasonTechno/USACO-AKer">USACO AKer</a> · <a href="https://github.com/EasonTechno/USACO-Cert">USACO Cert</a></sub></p>

---

<details>
<summary><b>技术栈 · 构建 · License</b></summary>

- **Android**：Kotlin 2.3 · Jetpack Compose · mochi-compose 0.7.1 · SQLite 本地优先 · Coil
- **服务端**：Rust 1.85 · Axum · PostgreSQL 16 · Redis · MinIO/S3 · WebSocket
- **0.1.4 更新**：修复真机液态玻璃聊天页白屏与加载慢；主页五卡堆叠位置与跟手飞卡 / 展开动画；控制面板「代发 / 好友」简化；代发视角直接进入会话；私聊 / 群聊无重复气泡自愈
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
