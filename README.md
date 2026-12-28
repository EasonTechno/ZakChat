<p align="center">
  <img src="assets/hero.png" alt="ZakChat — 独立即时通讯客户端" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/EasonTechno/ZakChat/releases/download/v0.1.5/ZakChat-0.1.5-release.apk"><b>下载 v0.1.5 APK</b></a>
  &nbsp;·&nbsp;
  <a href="https://82.156.99.214/healthz">服务状态</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/EasonTechno/ZakChat/releases">Releases</a>
  &nbsp;·&nbsp;
  <a href="https://imnzak.cn">imnzak.cn</a>
</p>

<p align="center">
  <img src="assets/screens-1.png" alt="ZakChat 0.1.5 真实截图：主页五卡堆叠、卡堆拖拽手势、联系人拼音索引" width="100%" />
</p>

<p align="center">
  <img src="assets/screens-2.png" alt="ZakChat 0.1.5 真实截图：表情入口、表情面板、表情输入" width="100%" />
</p>

<p align="center"><sub><b>产品矩阵</b> · <b>ZakChat</b> · <a href="https://github.com/EasonTechno/ZakMusic">ZakMusic</a> · <a href="https://github.com/EasonTechno/ZakTodo">ZakTodo</a> · <a href="https://github.com/EasonTechno/LinkerFrame">LinkerFrame</a> · <a href="https://github.com/EasonTechno/USACO-AKer">USACO AKer</a> · <a href="https://github.com/EasonTechno/USACO-Cert">USACO Cert</a></sub></p>

---

<details>
<summary><b>技术栈 · 构建 · License</b></summary>

- **Android**：Kotlin 2.3 · Jetpack Compose · mochi-compose 0.7.1 · SQLite 本地优先 · Coil
- **服务端**：Rust 1.85 · Axum · PostgreSQL 16 · Redis · MinIO/S3 · WebSocket
- **0.1.5 更新**：主页卡堆手势重做（起手抬起 / 全方向跟手 / 飞出轮转 / 堆叠态禁滚）；虚拟联系人界面与普通联系人一致（去提示条）；聊天表情面板；联系人索引与头像首字母拉丁化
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
