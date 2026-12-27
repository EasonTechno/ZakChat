<div align="center">

<img src="assets/banner.svg" alt="ZakChat — 独立即时通讯客户端" width="100%" />

<br/>

<img src="assets/icon.svg" alt="ZakChat 简约线条图标" width="72" height="72" />

### ZakChat · 独立即时通讯客户端

**独立于 RainChat 的 IM 客户端：Android（Jetpack Compose + mochi-compose）+ Rust 服务端 + 虚拟联系人。**

<sub>Independent IM client · Android + Rust server · virtual contacts · moments · realtime sync</sub>

<p>
  <img alt="platform" src="https://img.shields.io/badge/platform-Android%2015%2B-7C6CF6?style=flat-square&labelColor=0B1020" />
  <img alt="server" src="https://img.shields.io/badge/server-Rust%20%C2%B7%20Axum%20%C2%B7%20PostgreSQL-22D3EE?style=flat-square&labelColor=0B1020" />
  <img alt="release" src="https://img.shields.io/github/v/release/EasonTechno/ZakChat?style=flat-square&labelColor=0B1020&color=818CF8" />
  <img alt="status" src="https://img.shields.io/badge/status-0.1.2%20released-F472B6?style=flat-square&labelColor=0B1020" />
  <img alt="license" src="https://img.shields.io/badge/license-MIT-7C6CF6?style=flat-square&labelColor=0B1020" />
</p>

<p>
  <a href="#-一句话定位">定位</a> ·
  <a href="#-特性">特性</a> ·
  <a href="#-界面">界面</a> ·
  <a href="#-架构与技术栈">架构</a> ·
  <a href="#-下载与安装">下载</a> ·
  <a href="#-产品矩阵">产品矩阵</a>
</p>

</div>

---

## ✦ 一句话定位

> **ZakChat 是一个完全独立于 RainChat 的即时通讯客户端**：Android 端采用 mochi-compose 组件体系与 SQLite 本地优先；配套 Rust 服务端提供认证、好友与群组、朋友圈、虚拟联系人与实时同步；服务端未启动时，所有页面仍可作为本地 IM 正常使用。

## ✦ 特性

<table>
  <tr>
    <td width="50%" valign="top">💬 <b>即时消息与群聊</b><br/>单聊 / 群聊、@ 提及、回复、图片与多图轮播、分享面板、长按菜单与消息状态。</td>
    <td width="50%" valign="top">🌿 <b>朋友圈</b><br/>动态发布、多图九宫格、评论、封面与背景设置，支持长按预览与大图查看。</td>
  </tr>
  <tr>
    <td width="50%" valign="top">🧠 <b>虚拟联系人</b><br/>本地规则自动回复、「代它说话」、资料与记忆 / 日志 / 策略面板，适合作为 AI 联系人实验场。</td>
    <td width="50%" valign="top">🔐 <b>账号与引导</b><br/>邮箱验证码注册、密码校验、昵称与头像引导、登录态恢复、应用锁（Passcode）。</td>
  </tr>
  <tr>
    <td width="50%" valign="top">⚡ <b>实时同步</b><br/>REST + WebSocket 实时通道，同步会话 / 消息 / 好友请求 / 群组 / 朋友圈；断网自动降级为本地模式。</td>
    <td width="50%" valign="top">🎨 <b>外观与本地优先</b><br/>胶囊底栏、衬线大标题、种子色与液态玻璃外观；SQLite + 应用私有媒体目录，图片经 Coil 加载。</td>
  </tr>
</table>

## ✦ 界面

<p align="center">
  <img src="docs/screenshots/home.png" alt="ZakChat 首页" width="23%" />
  <img src="docs/screenshots/chat.png" alt="ZakChat 聊天" width="23%" />
  <img src="docs/screenshots/moments.png" alt="ZakChat 朋友圈" width="23%" />
  <img src="docs/screenshots/group-chat.png" alt="ZakChat 群聊" width="23%" />
</p>
<p align="center"><sub>首页 · 聊天 · 朋友圈 · 群聊 — Android 实机截图（v0.1.1）</sub></p>

<p align="center">
  <img src="docs/screenshots/login.png" alt="ZakChat 登录" width="23%" />
</p>
<p align="center"><sub>登录页 · 邮箱验证码注册与登录</sub></p>

## ✦ 架构与技术栈

```
ZakChat/
├── app/     Android 客户端（Kotlin 2.3 · Jetpack Compose · mochi-compose 0.7.1 · SQLite · Coil）
├── server/  Rust 服务端（Axum 0.8 · SQLx / PostgreSQL 16 · Redis 7 · S3/MinIO · WebSocket）
├── infra/   Docker Compose 编排（PostgreSQL + pgvector · Redis · MinIO · gateway · sandbox）
└── docs/    规格 · 架构 · 数据模型 · OpenAPI 契约
```

| 层 | 技术 |
| --- | --- |
| Android UI | Jetpack Compose + **mochi-compose / mochi-icons / mochi-markdown**，本地 SQLite（10 张表），Coil 图片加载 |
| 服务端 | Rust 1.85 · Axum · SQLx（PostgreSQL 16 + pgvector）· Redis · S3 兼容存储 · Argon2 / JWT |
| 实时与媒体 | WebSocket 实时通道、图片上传、朋友圈 / 消息同步、MobileIMSDK 唤醒 sidecar |
| 虚拟联系人 | 本地规则引擎 + 服务端回复 / 蒸馏 worker + 沙箱网关（隔离容器执行） |
| 部署 | Docker Compose 多网络隔离（edge / internal / sandbox / egress） |

更多细节见 [`app/README.md`](app/README.md)、[`server/README.md`](server/README.md)、[`infra/README.md`](infra/README.md) 与 [`docs/`](docs/)。

## ✦ 下载与安装

### 从 GitHub Releases 下载（推荐）

| 版本 | 日期 | 产物 | 下载 |
| --- | --- | --- | --- |
| **v0.1.2** | 2026-12-27 | Android APK（约 12 MB） | [ZakChat-0.1.2-release.apk](https://github.com/EasonTechno/ZakChat/releases/download/v0.1.2/ZakChat-0.1.2-release.apk) |
| **v0.1.1** | 2026-12-26 | Android APK（约 12 MB） | [ZakChat-0.1.1-release.apk](https://github.com/EasonTechno/ZakChat/releases/download/v0.1.1/ZakChat-0.1.1-release.apk) |

- 全部版本与更新日志：[GitHub Releases](https://github.com/EasonTechno/ZakChat/releases)
- 安装：将 APK 传到 Android 手机后点击安装（或 `adb install -r ZakChat-0.1.2-release.apk`）。

### 从源码构建

```bash
# Android 客户端（需要 JDK 17 + Android SDK，compileSdk 36）
cd app
./scripts/publish-mochi-local.sh   # 首次需要把 mochi-compose 0.7.1 发布到 mavenLocal
./gradlew assembleDebug

# Rust 服务端
cd server
cargo build --release

# 全栈（PostgreSQL / Redis / MinIO / gateway / API）
cd infra
cp .env.example .env
docker compose up -d
```

## ✦ 产品矩阵

<p align="center"><img src="assets/matrix-overview.svg" alt="Zak 产品矩阵总览" width="100%" /></p>

| 层级 | 产品 | 一句话定位 | 发布 |
| --- | --- | --- | --- |
| 用户级 | **[ZakChat](https://github.com/EasonTechno/ZakChat)** | 独立即时通讯客户端（Android + Rust 服务端） | [Releases](https://github.com/EasonTechno/ZakChat/releases) · **v0.1.2** |
| 用户级 | [ZakMusic](https://github.com/EasonTechno/ZakMusic) | 个人音乐应用 | [Releases](https://github.com/EasonTechno/ZakMusic/releases) |
| 用户级 | [ZakTodo](https://github.com/EasonTechno/ZakTodo) | 跨平台待办与日历（Android / iOS / Web + 服务端） | [Releases](https://github.com/EasonTechno/ZakTodo/releases) |
| 开发者级 | [LinkerFrame](https://github.com/EasonTechno/LinkerFrame) | 写一次后端页面逻辑，编译 React / Vue / Flutter 多端 UI | [Releases](https://github.com/EasonTechno/LinkerFrame/releases) |
| 竞赛生态 | [USACO AKer](https://github.com/EasonTechno/USACO-AKer) | USACO 竞赛备赛桌面工作台 | [Releases](https://github.com/EasonTechno/USACO-AKer/releases) |
| 竞赛生态 | [USACO Cert](https://github.com/EasonTechno/USACO-Cert) | USACO 成绩纪念证书申请与验证（非官方） | [Releases](https://github.com/EasonTechno/USACO-Cert/releases) |

> **归档（暂停维护）**：InstaBox · ZakAgent — 保留归档，不再更新。
> **发布渠道**：矩阵项目统一以 GitHub 为唯一发布渠道（源码 + Releases）；Gitee 仅保留私有归档，不再自动同步。
> 🌐 个人主页：[imnzak.cn](https://imnzak.cn) · 作者：[Eason Zhao (@EasonTechno)](https://github.com/EasonTechno)

## ✦ License

MIT License · © 2026 Eason Zhao（[@EasonTechno](https://github.com/EasonTechno)）

ZakChat 为独立个人项目，与 RainChat 无代码继承关系；mochi-compose 等第三方组件遵循其各自许可证。
