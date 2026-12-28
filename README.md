<p align="center">
  <img src="assets/hero.png" alt="ZakChat — 独立即时通讯客户端" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/EasonTechno/ZakChat/releases/download/v0.1.6/ZakChat-0.1.6-release.apk"><b>下载 v0.1.6 APK</b></a>
  &nbsp;·&nbsp;
  <a href="https://82.156.99.214/healthz">服务状态</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/EasonTechno/ZakChat/releases">Releases</a>
  &nbsp;·&nbsp;
  <a href="https://imnzak.cn">imnzak.cn</a>
</p>

<p align="center">
  <img src="assets/screens-1.png" alt="ZakChat 0.1.6 真实截图：主页智能建议、七维人格面板、软件内更新" width="100%" />
</p>

<p align="center">
  <img src="assets/screens-2.png" alt="ZakChat 0.1.6 真实截图：朋友圈照片堆叠、消息多选、聊天记录卡片" width="100%" />
</p>

<p align="center"><sub><b>产品矩阵</b> · <b>ZakChat</b> · <a href="https://github.com/EasonTechno/ZakMusic">ZakMusic</a> · <a href="https://github.com/EasonTechno/ZakTodo">ZakTodo</a> · <a href="https://github.com/EasonTechno/LinkerFrame">LinkerFrame</a> · <a href="https://github.com/EasonTechno/USACO-AKer">USACO AKer</a> · <a href="https://github.com/EasonTechno/USACO-Cert">USACO Cert</a></sub></p>

---

<details>
<summary><b>技术栈 · 构建 · License</b></summary>

- **Android**：Kotlin 2.3 · Jetpack Compose · mochi-compose 0.7.1 · SQLite 本地优先 · Coil
- **服务端**：Rust 1.85 · Axum · PostgreSQL 16 · Redis · MinIO/S3 · WebSocket
- **0.1.6 更新**：AI 设置（BYOK）与主页智能建议；虚拟联系人七维人格面板；主页记忆与卡片排序；撤回 / 删除修复；朋友圈图片加载；照片堆叠 + 数量胶囊；消息多选与聊天记录卡片；软件内更新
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
