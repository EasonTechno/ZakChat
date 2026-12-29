# ZakChat A/B 统一验收与走查（WP-6）

> 状态：v1.1（2026-12-29，WP-6 交付）｜基线：Android **0.1.7**（versionCode 8，`app/build.gradle.kts:17-18`）+ 服务端 Rust（`main` `d36972a`；`0.1.8` 服务端分支 `EasonZhao/zakchat-rust-server` `455815a`，已由 `verify/018-server` `ef747e5` 合并验证、尚未进 main）
> 关联：[/tmp/zakchat-qq-gap.md](/tmp/zakchat-qq-gap.md)（QQ 差距报告 §4 验收模板、§5 工作包）、[/tmp/zakchat-qq-gap-detail.md](/tmp/zakchat-qq-gap-detail.md)、`qa/README.md`
> 约束：只验收 dev/staging，**不操作生产 `82.156.99.214`**、不接触签名密钥；模拟器仅 `emulator-5554`，真机需向 Chief 申请窗口；不修改生产数据。

## 目录

| 文件 | 用途 |
|---|---|
| 本文件 | A/B 统一验收模板、流程、环境、结果总表、交接要求 |
| [`journeys.md`](journeys.md) | 核心用户旅程清单（J01–J33）：前置、步骤（UI/adb/HTTP）、预期、A/B 两腿、证据 |
| [`evidence-naming.md`](evidence-naming.md) | 截图/录屏/命令输出目录与命名规范、脱敏要求 |
| [`record-template.md`](record-template.md) | 单条验收记录模板（A/B 两腿 + 强制项） |
| [`screenshot-manifest.md`](screenshot-manifest.md) | 截图/录屏必拍清单（按旅程/腿） |
| [`doc-drift.md`](doc-drift.md) | WP-6 文档漂移回写记录与遗留项（供后续 owner） |
| [`wp/README.md`](wp/README.md) | WP-1–WP-5 验收记录骨架总览 |
| [`wp/wp-1-server.md`](wp/wp-1-server.md) 等 | 各工作包 P0/P1 的 A/B 验收标准与证据列（结果待交付后填写） |

## 1. 硬约束（贯穿所有验收）

1. **A/B 两腿必验**（owner 追加第 1 条）：每个功能都必须通过「A 腿：真人账号像普通人一样完整用一遍」+「B 腿：同一账号 + 虚拟联系人/owner 代发（POV）走同一路径」。
2. **AI 发图片/文件**（owner 追加第 2 条）：虚拟联系人 AI 回复支持图片/文件消息（0.1.8 服务端 `vc_media_flow` / `workspace_send_file`；客户端见 VC-04/WP-2/5），与普通图片/文件气泡无差异。
3. **群聊代发**（owner 追加第 3 条）：owner 能以虚拟联系人身份在群聊发送文字/图片/文件（0.1.8 服务端；客户端入口 VC-03/WP-5），群成员看到的是普通角色消息。
4. **除面板外无虚拟联系人文案**（owner 追加第 4 条；VC-01）：普通聊天/会话列表/联系人/群/朋友圈/资料/设置/通知/AI 设置不得出现「虚拟联系人 / 自动回复 / 代发 / 机器人」等专属文案或样式；仅控制面板、隐藏创建/口令页、POV 视角页允许。门禁：`qa/check_no_virtual_copy.sh`（默认严格；0.1.7 基线已知 1 处 `AiSettingsScreen.kt:283`，基线对照用 `--baseline`，WP-5 修复后必须无参数 PASS）。
5. **mochi 100%**：UI 仅 mochi 组件（无 material3/material.icons/第三方 UI）；**G1 图片编辑已于 0.1.6 移除**（无 editor 路由/自写 Canvas/豁免）。门禁：`qa/check_ui_policy.sh` + `./gradlew :app:lint`。
6. **无演示数据、无多余解释文案**；空态/加载态/错误态/重试必须覆盖；界面与 mochi 官方 demo 并排对照（截图/录屏）。
7. 不提交密钥；证据脱敏（遮掉 token/密码/手机号/邮箱等真实个人信息，使用合成 QA 账号）。

## 2. A/B 统一验收模板（对应 gap 报告 §4）

**A 腿（真人完整用一遍）**：用合成真人测试账号（A=`qa_a_<suffix>`、B=`qa_b_<suffix>`、C=`qa_c_<suffix>`，多端：模拟器 + 第二设备）从入口完成：

`入口 → 操作 → 发送/提交 → 对方看到 → 重启 App → 多端同步 → 弱网/失败重试 → 撤回/删除/退出`
必须覆盖空态、加载态、错误态、重试；与 mochi 官方 demo 并排对照通过；App 内无演示数据/多余解释文案。

**B 腿（虚拟联系人/代发也能用）**：同一真人与一个虚拟联系人及 owner 代发（POV）走同一完整路径：

1. 虚拟联系人单聊/群聊中存在与真人完全一致的入口与表现（除控制面板/创建/口令/POV 页外无专属文案或样式）；
2. owner 经控制面板代发（文字/图片/文件/群聊）产生同样的消息/内容，接收方看到的发送者、气泡、资料卡与普通联系人一致；
3. 该功能对虚拟联系人产生的数据（AI 回复、代发消息、群内行为、可见性、通知、搜索/收藏/转发/草稿/撤回/已读）与真人路径同规则，多端/重启/离线恢复后一致；
4. 若功能对虚拟联系人天然不适用（改密、注销账号、青少年模式、应用锁等）：验证「不阻断、无专属文案、不产生错误数据；代发会话/消息按规则处理」并记 `N/A（C 腿）` 理由。

**记录要求**：每项交付附 A/B 两轮截图或录屏（`qa/evidence/<run-id>/Jxx-<slug>/<A|B>/`，命名见 `evidence-naming.md`，不得入库；记录表引用路径）；涉及 UI 与 mochi 官方 demo 并排对照；新增 API 有契约/集成测试与 `route_parity`；`cargo fmt/clippy/test`、Android 单测、`lint`（0 error）通过。

### 2.1 判定规则

| 判定 | 含义 |
|---|---|
| `PASS` | A/B（或 C 不适用）全部验收点满足，证据路径已填 |
| `FAIL` | 任一 A/B 点不满足；记录缺陷单号/复现步骤/证据 |
| `BLOCKED` | 依赖未合入/环境不可用；写明阻塞项与最小复现条件 |
| `N/A` | 功能对某一腿天然不适用；必须写理由与「不阻断、无专属文案」验证 |
| `PENDING` | QA 脚本中尚未合入 WP 缺口的探针（`--strict` Gate 时按 FAIL） |

### 2.2 必填证据列

每个 gap 条目记录：`A 结果`、`A 证据`、`B 结果`、`B 证据`、`契约/自动化证据`、`缺陷/备注`、`日期/验收人`。模板见 [`record-template.md`](record-template.md)。

## 3. 环境与测试数据

| 项 | 约定 |
|---|---|
| 服务端 | 仅 dev/staging：`QA_BASE_URL=http://127.0.0.1:8080` 或测试域名；**禁止默认指向生产**（`qa/lib_http.py` 对 `82.156.99.214` 默认拒绝，除非显式 `QA_ALLOW_PROD=1`） |
| 账号 | 合成 QA 账号：A=`qa_a_<suffix>`、B=`qa_b_<suffix>`、C=`qa_c_<suffix>`；虚拟联系人=`QA 角色 <suffix>`；密码使用测试值 `QaPassw0rd!2026`（非生产密码） |
| 邮箱验证码 | `MAIL_ENABLED=false` 时注册无需 code（验证码接口返回 503 `mail_disabled`）；`MAIL_ENABLED=true` 时用本地 mock Resend 或 `QA_USE_EMAIL=1 QA_EMAIL_CODE=<6位>`（测试环境专用） |
| 设备 | 模拟器 `emulator-5554`（仅此设备，需 Chief 窗口申请）；真机按 Chief 安排（`QA_ALLOW_PHYSICAL=1`）；测试 Android 版本按 roadmap §6.1 矩阵 |
| 清理 | 仅清理 QA 前缀数据；`prod` 不清理、不写入；测试环境可用 compose 重建 |
| 证据 | 本地 `qa/evidence/<run-id>/`（不入库，见 `evidence-naming.md`），汇总到验收包/报告 |

## 4. 执行流程（每个 WP 交付一轮）

1. **准备**：`git worktree` 确认基线/版本；`./qa/run_gates.sh`（或 `./qa/check_ui_policy.sh`、`./qa/check_no_virtual_copy.sh --baseline`、`python3 qa/check_doc_drift.py`）先跑静态门禁。
2. **自动探针**：`QA_BASE_URL=<dev/staging> ./qa/run_gates.sh` 或分别 `python3 qa/smoke_a_leg.py` / `python3 qa/smoke_b_leg.py`（A/B 腿）执行；证据保存 `qa/evidence/<run-id>/api/*.log`（脱敏）；WP Gate 用 `QA_STRICT=1` / `--strict`（PENDING 计 FAIL）。可选 `QA_TEST_SANDBOX=1` 验证真实沙箱/工作区。
3. **人工走查**：按 [`journeys.md`](journeys.md) 逐条 A/B 执行；用 `qa/ui_walkthrough.sh` 采集截图/录屏/UI dump（`<name>` 可带 `Jxx-*/A|B/` 子目录）；按 [`screenshot-manifest.md`](screenshot-manifest.md) 与 `qa/screenshot-checklist.md` 核对必拍项。
4. **填表**：更新 `docs/walkthrough/wp/wp-N-*.md` 结果列与 [`record-template.md`](record-template.md) 记录；缺陷写清单（ID/复现/证据/责任 WP）。
5. **文档核对**：实现/字段/文案变化同步回写文档（WP-6 负责的 5 份文档 + 其他 owner 的 `architecture.md`/`data-model.md`/`openapi.yaml` 提清单）。
6. **交接**：把 commit/分支、构建与测试命令结果、截图与报告路径、版本/变更摘要发给 Chief；Chief 转总验收 worker（dispatch `ctx_015f20eadfa4`）独立复跑并复验 A/B；问题转回修复后复验通过才合入发布；保持工作树干净。

## 5. 核心用户旅程（详见 [`journeys.md`](journeys.md)）

| 组 | 旅程 | 对应 gap 域 |
|---|---|---|
| 账号与资料 | J01 注册/邮箱验证码/登录；J02 找回密码/登出；J03 资料+头像+我的 | 基础能力 / SET |
| 关系链 | J04 添加好友/申请审批；J05 资料页/备注/删除；J06 联系人列表（搜索/分组/星标） | REL |
| 私聊 | J07 文本/撤回/删除/引用；J08 图片/多图；J09 文件；J10 分页/搜索；J11 多选转发；J12 长按菜单；J13 通知/离线 | MSG / CONV |
| 群聊 | J14 建群/拉人/公告/转让/解散；J15 @/@全体/群昵称/群头像；J16 禁言；J17 群成员/系统消息 | GRP |
| 朋友圈 | J18 发布/图片/可见范围/草稿；J19 点赞/评论/删除权限；J20 转发卡片/分页/他人主页 | MOM |
| 虚拟联系人 | J21 输入 `virtual` 创建；J22 好友申请审批；J23 五连击头像+口令+控制面板；J24 单聊代发文字/图片/文件；J25 群聊代发；J26 AI 回复（含 0.1.8 媒体）/人格/记忆来源；J27 沙箱/工作区；J28 去虚拟文案走查 | VC |
| AI/设置/更新 | J29 AI 设置 BYOK + 智能建议自由卡片；J30 设置/设备管理/账号安全；J31 软件内更新；J32 平板/无障碍/主题 | SET / AI / App |
| 边界 | J33 不做项无入口（语音/视频/二维码/红包等） | ECO / MSG |

## 6. 结果记录总表（由 Chief/各 WP 验收后填写）

| WP | 交付分支/commit | 版本 | 自动化结果 | A 腿 | B 腿 | 截图/报告路径 | 总验收状态 | 备注 |
|---|---|---|---|---|---|---|---|---|
| WP-1 服务端核心与安全 | 待填 | 0.1.8 / 待定 | 待填 | 待填 | 待填 | `docs/walkthrough/wp/wp-1-server.md` | 待验收 | |
| WP-2 Android 消息核心 | 待填 | 待填 | 待填 | 待填 | 待填 | `docs/walkthrough/wp/wp-2-android-chat.md` | 待验收 | |
| WP-3 Android 关系/群/通知/设置 | 待填 | 待填 | 待填 | 待填 | 待填 | `docs/walkthrough/wp/wp-3-android-social-settings.md` | 待验收 | |
| WP-4 Android 朋友圈 | 待填 | 待填 | 待填 | 待填 | 待填 | `docs/walkthrough/wp/wp-4-moments.md` | 待验收 | |
| WP-5 Android 虚拟联系人专项 | 待填 | 待填 | 待填 | 待填 | 待填 | `docs/walkthrough/wp/wp-5-virtual.md` | 待验收 | |
| WP-6 验收/文档/走查 | 本分支（待合入 main） | 文档 v1.1 | `run_gates.sh`：ui-policy PASS / no-virtual-copy `--baseline` PASS（严格模式已知 1 处）/ doc-drift PASS | 模板就绪 | 模板就绪 | 本目录 + `qa/` | 已交付（待合入） | 旅程 J01–J33、模板、WP-1–5 骨架、QA 脚本/清单、文档回写 |

## 7. 证据与命名

见 [`evidence-naming.md`](evidence-naming.md)：`qa/evidence/<run-id>/Jxx-<slug>/<A|B>/Jxx-<A|B>-<NN>-<描述>.<png|mp4|xml>`，命令输出放 `api/`；证据不提交入库（`qa/.gitignore` 忽略 `evidence/`）；从记录表链接路径与 `env.md`。

## 8. 可复现脚本 / 门禁（`qa/`）

```bash
# 一键编排（静态 + 可选 HTTP；未设置 QA_BASE_URL 时只跑静态）
./qa/run_gates.sh
BASELINE_VISUAL=1 ./qa/run_gates.sh
QA_BASE_URL=http://127.0.0.1:8080 QA_STRICT=1 ./qa/run_gates.sh

# 静态门禁（只读源码/文档）
./qa/check_ui_policy.sh                  # UI 100% mochi + G1 已移除 + Coil 仅基础设施
./qa/check_no_virtual_copy.sh --baseline # 0.1.7 基线允许唯一 AiSettingsScreen.kt:283；WP-5 修复后必须无参数 PASS
python3 qa/check_doc_drift.py            # 文档漂移一致性（openapi 110 ops / 82 paths 等）

# HTTP 探针（dev/staging；禁止默认指向生产）
QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_a_leg.py            # A 腿真人完整流程
QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_b_leg.py            # B 腿虚拟联系人/代发/POV/工作区/墓碑
QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_a_leg.py --strict   # WP 交付 Gate：PENDING 视为 FAIL
QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_b_leg.py --strict
QA_TEST_SANDBOX=1 QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_b_leg.py

# 人工走查采集（emulator-5554）
export QA_ANDROID_SERIAL=emulator-5554 QA_RUN_ID=20261229-wp6-ab
./qa/ui_walkthrough.sh env
./qa/ui_walkthrough.sh shot J07-text/A/J07-A-01-send-text
./qa/ui_walkthrough.sh rec-start J07-text/A/J07-A-02-chat-menu-rec && ./qa/ui_walkthrough.sh rec-pull J07-text/A/J07-A-02-chat-menu-rec
```

## 9. 文档漂移回写

见 [`doc-drift.md`](doc-drift.md)：本轮已回写 `docs/spec.md`、`docs/roadmap.md`、`docs/mochi-components.md`、`app/README.md`、`server/README.md`（G1 已移除、主页卡堆/排序、消息页右上角切换、虚拟隐藏入口 `virtual`+资料页头像五连击+口令、无 Elite、ZakID、BYOK/七维人格/记忆来源、沙箱双手/工作区、软件内更新、OpenAPI 82/110、mochi 实际接入）；`docs/openapi.yaml` 归 WP-1，`docs/architecture.md` / `docs/data-model.md` 非 WP-6 所有权，遗留项（含创建页 footer 五连击描述不一致、`FreebuffZMark` Canvas、`RECORD_AUDIO` 残留等）已在 `doc-drift.md` 记录。
