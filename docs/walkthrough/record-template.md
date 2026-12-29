# 单条验收记录模板（复制后填写）

> 使用说明：每条旅程 × 每个 WP 条目各复制一份（可放 `qa/evidence/<run-id>/records/` 或 PR 描述）；结果只允许 `PASS` / `FAIL` / `BLOCKED` / `N/A` / `PENDING`（定义见 [README.md](README.md) §2.1）。证据路径相对 `qa/evidence/<run-id>/`；无证据不得标 `PASS`。命令/输出不得含 token/key/生产密码。

---

## 基本信息

| 字段 | 内容 |
|---|---|
| 条目/旅程编号 | `J__` / `MSG-__` / `CONV-__` / `REL-__` / `GRP-__` / `MOM-__` / `SET-__` / `VC-__` |
| 级别 | P0 / P1 / P2（本轮验收范围） |
| 责任 WP | WP-1 服务端 / WP-2 消息核心 / WP-3 关系·群·通知·设置 / WP-4 朋友圈 / WP-5 虚拟专项 / WP-6 验收文档 |
| 交付分支 / commit | |
| App 版本 / versionCode | 0.1.7（或本次交付版本） |
| 服务端 commit / 版本 | 如 `455815a`（0.1.8） / 自填 |
| 环境 | `QA_BASE_URL=http://127.0.0.1:8080`（dev/staging；**非生产**） |
| 设备 / Android | `emulator-5554`（API __）/ 真机 __（需 Chief 窗口）；多端：__ |
| 验收人 / 日期 | |

## 前置条件（逐项勾选）

- [ ] 已完成静态门禁：`./qa/check_ui_policy.sh`、`python3 qa/check_doc_drift.py`（+ `qa/check_no_virtual_copy.sh --baseline`）
- [ ] 数据/账号已准备（合成 QA 账号 `qa_*`、`QaPassw0rd!2026`；无真实 PII）
- [ ] 对应 WP 交付已合入当前构建（列出 commit / APK / 服务端版本）
- [ ] 网络/多端/弱网/重启条件可控
- [ ] 记录环境文件 `env.md` 已生成

## A 腿：普通用户真人流程

**操作步骤（可执行 UI 点击 / adb / HTTP）**
1. UI：…
2. adb：`./qa/ui_walkthrough.sh shot Jxx-.../A/Jxx-A-01-...`
3. HTTP：`curl ...` / `qa/smoke_a_leg.py` 第 __ 节

**预期结果**
- [ ] 入口 → 操作 → 发送/提交 → 对方看到 → 重启 App → 多端同步 → 弱网/失败重试 → 撤回/删除/退出 全闭环
- [ ] 空态 / 加载态 / 错误态 / 重试 覆盖
- [ ] 无演示数据、无多余解释文案
- [ ] 界面与 mochi 官方 demo 并排对照通过（截图/录屏）
- [ ] （有 UI 时）`./gradlew :app:lint` 0 error、无 material3/material.icons

**实际结果**：`PASS / FAIL / BLOCKED / N/A / PENDING` — 说明：

**A 证据**

| 类型 | 路径 |
|---|---|
| 截图 | `Jxx-.../A/Jxx-A-01-xxx.png` |
| 录屏 | `Jxx-.../A/Jxx-A-02-xxx-rec.mp4` |
| UI dump | `Jxx-.../A/Jxx-A-01-xxx.ui.xml` |
| HTTP/命令 | `Jxx-.../api/Jxx-A-xxx.log` |

## B 腿：虚拟联系人 / 代发（POV）流程

**操作步骤**
1. 面板/资料页五连击头像 → 4 位口令 → 控制面板选择对应入口（或直接以虚拟联系人身份/代发接口）
2. UI：…
3. HTTP：`qa/smoke_b_leg.py` 第 __ 节；`POST /virtual-contacts/{id}/impersonate` / `/pov/*` …

**必检强制项（owner 四条）**
- [ ] 入口、表现、文案与普通联系人完全一致（除控制面板/创建/口令/POV 页外无「虚拟联系人/AI/自动回复/代发/机器人」专属文案、徽标、分区或样式）
- [ ] owner 代发（单聊/群聊；文字/图片/文件）产生与普通消息一致的消息/附件，接收方看到普通角色消息
- [ ] AI 回复支持图片/文件（VC-04 / 0.1.8 服务端 `workspace_send_file`；客户端按交付范围）
- [ ] 虚拟联系人产生的数据（AI 回复、代发消息、群内行为、可见性、通知、搜索/收藏/转发/草稿/撤回/已读）与真人路径同规则，多端/重启/离线恢复后一致
- [ ] 天然不适用项（改密、注销、设备管理、青少年模式、应用锁等）：不阻断、无专属文案、不产生错误数据；代发会话/消息按规则处理（结果填 `N/A` + 理由）
- [ ] 虚拟联系人自己视角 + owner 代发/虚拟联系人 POV 视角均完整走一遍

**预期结果**
- [ ] 与 A 腿逐项对齐（气泡/附件/长按/撤回/多端/重启/弱网）
- [ ] 非创建者调用控制面一律 403 `not_virtual_owner`；非成员/权限边界正确
- [ ] 错误/系统消息/通知文案中性（0.1.8 服务端已中性化；客户端按 WP 交付）
- [ ] 面板内允许专属文案，返回普通界面无残留提示

**实际结果**：`PASS / FAIL / BLOCKED / N/A / PENDING` — 说明：

**B 证据**

| 类型 | 路径 |
|---|---|
| 截图 | `Jxx-.../B/Jxx-B-01-xxx.png` |
| 录屏 | `Jxx-.../B/Jxx-B-02-xxx-rec.mp4` |
| HTTP/命令 | `Jxx-.../api/Jxx-B-xxx.log` |

## 自动化证据

| 命令 | 结果 | 说明/日志 |
|---|---|---|
| `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace` | 待填 | WP-1 交付时必填 |
| `./gradlew :app:assembleDebug :app:lint :app:testReleaseUnitTest` | 待填 | WP-2/3/4/5 交付时必填 |
| `QA_BASE_URL=… python3 qa/smoke_a_leg.py`（交付 Gate 用 `--strict`） | 待填 | A 腿 HTTP |
| `QA_BASE_URL=… python3 qa/smoke_b_leg.py`（交付 Gate 用 `--strict`） | 待填 | B 腿 HTTP |
| `./qa/check_ui_policy.sh` / `python3 qa/check_doc_drift.py` / `./qa/check_no_virtual_copy.sh` | 待填 | 静态门禁 |
| 新增/相关测试（文件路径） | 待填 | 如 `vc_media_flow.rs`、`impersonation_group_media_flow.rs` |

## 缺陷与阻塞

| 缺陷 ID | 级别（Blocker/Critical/Major/Minor） | 复现步骤 | 证据 | 责任 WP | 修复状态 |
|---|---|---|---|---|---|
| | | | | | |

**阻塞说明（BLOCKED 必填）**：依赖项 / 环境条件 / 最小复现条件：

## 最终判定

- [ ] 结论：`PASS / FAIL / BLOCKED / N/A / PENDING`
- 验收人签名 / 日期：
- 复验结论（总验收 worker 填写）：`PASS / FAIL` — commit / 证据路径：
- 备注（owner 决策编号 OD-__ / 后续迭代项）：
