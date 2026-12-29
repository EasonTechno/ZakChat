# ZakChat QA 脚本与清单（WP-6）

> 配套：[`docs/walkthrough/README.md`](../docs/walkthrough/README.md)（A/B 统一验收模板）、[`docs/walkthrough/journeys.md`](../docs/walkthrough/journeys.md)（J01–J33）、[`docs/walkthrough/wp/`](../docs/walkthrough/wp/README.md)（WP-1–5 验收骨架）、[`docs/walkthrough/screenshot-manifest.md`](../docs/walkthrough/screenshot-manifest.md)、[`docs/walkthrough/evidence-naming.md`](../docs/walkthrough/evidence-naming.md)
> 原则：**只读/只验收**；不写死真实密钥/生产密码；默认拒绝生产 `82.156.99.214`（除非显式 `QA_ALLOW_PROD=1`）；不操作模拟器外的设备（真机需 Chief 窗口）；证据不入库（`qa/evidence/` 已在 `qa/.gitignore`）。

## 1. 文件清单

| 文件 | 用途 | 是否可写生产 | 说明 |
|---|---|---|---|
| `lib_http.py` | 公共 HTTP 工具（仅标准库）：`call`/`get_raw`/`put_raw`/`register`/`login`/`upload_media`/`Reporter`（PASS/FAIL/PENDING/SKIP，`--strict` 将 PENDING 计 FAIL） | 默认拒绝（host=82.156.99.214 时退出） | 供 `smoke_a_leg.py`/`smoke_b_leg.py` 及后续 WP 验收脚本复用 |
| `smoke_a_leg.py` | **A 腿 HTTP 冒烟**：healthz/readyz → 邮箱验证码探测 → 注册/登录/刷新 → 资料+头像 → 好友申请/接受（备注 PENDING） → 私聊文本/图片/文件/幂等/分页/引用/已读/撤回/删除/旧 URL 失效 PENDING/搜索 PENDING → 群建群/公告/拉人/群昵称/禁言/解禁 PENDING/@全体 SKIP/解散 → 朋友圈发布/可见性/点赞/评论/删除 → sync bootstrap/events → AI BYOK（假 key 失败路径）/智能建议降级（cards PENDING） → `/app/latest` → 越权探针 | 默认拒绝 | 用合成账号 `qa_*` + `QaPassw0rd!2026`；**不调用真实模型/不写生产** |
| `smoke_b_leg.py` | **B 腿 HTTP 冒烟**：创建虚拟联系人（无 Elite 门槛）→ 好友申请审批/自动通过/按好友覆盖 → 单聊 + 代发 text/image/file（直连 POV）→ 群聊代发 + 权限边界/禁言 PENDING/系统文案中性化 PENDING → POV 好友/会话/申请 → 记忆来源 manual/impersonation/ai + 按来源清空 → 人格蒸馏（样本不足/无 key 显式失败）→ 控制面 403 矩阵 → 工作区列表/越界（`QA_TEST_SANDBOX=1` 时沙箱 exec 写入/下载/软删） → 0.1.8 能力探测（cards/提示 AI 媒体） → 墓碑（删除/历史/发送 409/错误文案中性 PENDING） | 默认拒绝 | 服务端 0.1.8 能力（群聊代发/AI 卡片）在 0.1.8 环境 `--strict` 必须 PASS |
| `check_ui_policy.sh` | 静态门禁：100% mochi（无 material3/material.icons/第三方 UI）、mochi 0.7.1、**G1 图片编辑 0.1.6 已移除**（无 editor 源码/路由/Canvas 豁免）、Coil 2.7.0 仅非 UI 基础设施 | 只读 | 替代 roadmap 旧文档引用的不存在脚本 `infra/scripts/check-ui-policy.sh` |
| `check_no_virtual_copy.sh` | 静态门禁 VC-01 / owner 第 4 条：扫描 `app/src/main/java/com/zakchat/android/ui` 字符串字面量中的 虚拟联系人/虚拟账号/自动回复/代发/以它身份/它说话/机器人；排除 `VirtualContactScreens.kt`（面板/创建/口令）与 `ImpersonationScreen.kt`（POV） | 只读 | 默认**严格**（任何命中 exit 1）；`--baseline`（或 `QA_ALLOW_KNOWN_BASELINE=1`）仅放行 0.1.7 已知基线 `AiSettingsScreen.kt:283`，其余仍 FAIL。**WP-5 修复后必须无参数 PASS** |
| `check_doc_drift.py` | 文档漂移一致性：解析 `docs/openapi.yaml` 当前 path/operation 数（本基线 82/110），校验 roadmap/server README 数字一致；校验 G1 已移除、主页卡堆、消息页右上角切换、虚拟隐藏入口（`virtual`+五连击+口令）、Elite 取消、`/app/latest`、`workspace`、0.1.8、记忆来源等断言 | 只读 | 若 openapi 合并 0.1.8 后 path/op 数变化，脚本自动采用新值；若文档未同步会列出失败项 |
| `ui_walkthrough.sh` | 人工走查采集助手：`env`（写 `env.md`）/`open`/`shot <name>`/`ui <name>`/`rec-start <name>`/`rec-pull <name>`/`steps`；`<name>` 可带旅程/腿子目录（如 `J07-text/A/J07-A-01-send-text`），自动建目录 | 仅 adb 模拟器（默认 `emulator-*`；真机需 `QA_ALLOW_PHYSICAL=1`） | 不做任何生产/签名操作；录屏默认 ≤60s |
| `run_gates.sh` | 总编排：静态门禁（`check_ui_policy.sh`、`check_no_virtual_copy.sh`、`check_doc_drift.py`）+ 可选 HTTP 探针（需显式设置 `QA_BASE_URL`，未设置则跳过并提示），输出汇总 | 只读/测试环境 | 安全保护：`QA_BASE_URL` 默认拒绝生产（由 `lib_http.py` 再次兜底）；不自动写生产 |
| `screenshot-checklist.md` | 截图/录屏勾选清单（与 `docs/walkthrough/screenshot-manifest.md` 对应） | 只读 | 执行时逐项打勾，文件放 `qa/evidence/<run-id>/` |
| `.gitignore` | 忽略 `evidence/`（原始证据不入库） | — | 不要 `git add -f` 提交证据 |
| `evidence/` | 运行时证据目录（不入库；当前为空占位） | — | 目录结构/命名见 `docs/walkthrough/evidence-naming.md` |

## 2. 快速开始（安全默认）

```bash
# 0) 只读静态门禁（随时可跑，不依赖服务端）
./qa/check_ui_policy.sh
./qa/check_no_virtual_copy.sh --baseline   # 0.1.7 基线允许唯一 AiSettingsScreen.kt:283
python3 qa/check_doc_drift.py

# 1) 本地 dev/staging 起服务后执行 HTTP 探针（禁止指向生产；脚本默认拒绝）
export QA_BASE_URL=http://127.0.0.1:8080
python3 qa/smoke_a_leg.py
python3 qa/smoke_b_leg.py
# WP 交付 Gate：PENDING 视为 FAIL
python3 qa/smoke_a_leg.py --strict
python3 qa/smoke_b_leg.py --strict
# 可选：测试环境真实沙箱工作区/exec（需 SANDBOX_RUNNER=docker|local）
QA_TEST_SANDBOX=1 python3 qa/smoke_b_leg.py

# 2) 人工走查采集（模拟器 emulator-5554）
export QA_ANDROID_SERIAL=emulator-5554
export QA_RUN_ID=20261229-wp6-ab
./qa/ui_walkthrough.sh env
./qa/ui_walkthrough.sh shot J01-auth/A/J01-A-01-register
./qa/ui_walkthrough.sh ui   J01-auth/A/J01-A-01-register
./qa/ui_walkthrough.sh rec-start J25-vc-group/B/J25-B-03-group-banner-exit
./qa/ui_walkthrough.sh rec-pull  J25-vc-group/B/J25-B-03-group-banner-exit

# 3) 一键编排（静态 + 可选 HTTP）
BASELINE_VISUAL=1 ./qa/run_gates.sh
QA_BASE_URL=http://127.0.0.1:8080 ./qa/run_gates.sh
```

## 3. 常用环境变量

| 变量 | 默认 | 说明 |
|---|---|---|
| `QA_BASE_URL` | `http://127.0.0.1:8080` | dev/staging 服务地址；**生产 `82.156.99.214` 默认拒绝**（除非 `QA_ALLOW_PROD=1`，需 Chief 批准且自查清理） |
| `QA_SUFFIX` | 时间戳+随机 | 合成账号后缀；`smoke_*` 会打印 `QA_TEST_IDS` 供清理/复现 |
| `QA_PASSWORD` | `QaPassw0rd!2026` | 合成测试密码（非生产密码） |
| `QA_USE_EMAIL` / `QA_EMAIL_CODE` | 关 | `MAIL_ENABLED=true` 时用邮箱注册（`QA_USE_EMAIL=1` 且提供测试环境验证码；可用本地 mock Resend） |
| `QA_ALLOW_PROD` | 0 | 显式允许对生产执行（默认禁止；不要在验收中开启） |
| `QA_STRICT` / `--strict` | off | 把 `PENDING`（未合入 WP 缺口）计为 FAIL，用于 WP 交付 Gate |
| `QA_TEST_SANDBOX` | 0 | 在测试环境执行沙箱 start/exec/工作区读写/软删断言 |
| `QA_ALLOW_KNOWN_BASELINE` | 0 | 同 `check_no_virtual_copy.sh --baseline` |
| `QA_ANDROID_SERIAL` / `QA_ALLOW_PHYSICAL` | 空 / 0 | adb 设备；默认仅 `emulator-*`，真机需 `QA_ALLOW_PHYSICAL=1` |
| `QA_RUN_ID` / `QA_EVIDENCE_DIR` / `QA_PACKAGE` | 自动 / `qa/evidence/<run-id>` / `com.zakchat.android` | 证据目录与包名 |
| `QA_REC_LIMIT` | 60 | 录屏最长秒数 |

## 4. 0.1.7 基线预期结果（说明“为什么某些门禁当前会红”）

- `check_ui_policy.sh`：**PASS**（G1 已移除、mochi 0.7.1、Coil 仅基础设施）。
- `check_no_virtual_copy.sh --baseline`：**PASS/WARN**（仅放行 `AiSettingsScreen.kt:283`；无参数默认 **FAIL** 为已知待修复 VC-01，WP-5 交付后必须无参数 PASS）。
- `check_doc_drift.py`：**PASS**（已回写文档使断言通过；解析 82 paths / 110 operations）。
- `smoke_a_leg.py`（0.1.7 环境，无 `--strict`）：将出现 `PENDING`（WP-1 缺口：备注、搜索、撤回附件失效、解禁 null、cards 等）与 `SKIP`（@全体/全员禁言/@ 契约待冻结）；已有能力应 PASS；无 `--strict` 不计 FAIL。
- `smoke_b_leg.py`（0.1.7/0.1.8 环境，无 `--strict`）：已有能力 PASS；0.1.8 服务端的能力（群代发/卡片/中性文案）在 0.1.7 环境为 PENDING/失败；用 0.1.8 环境执行 `--strict` 应 PASS（除客户端未交付的探测跳过项）。
- 上述“PENDING”是**语义化验收状态**：对应 gap 报告里尚未交付的 WP 条目，交付后必须变 PASS（`--strict` 门禁）。

## 5. 安全与合规

1. **不写生产**：不要在验收脚本中设置 `QA_BASE_URL=https://82.156.99.214`；`lib_http.py` 默认 exit；生产只读冒烟由发布流程用 `server/scripts/smoke_prod_*.py`（不在 WP-6 范围）执行。
2. **不写死密钥/密码**：脚本仅使用合成测试密码 `QaPassw0rd!2026`；BYOK key 测试用假 key（`http://127.0.0.1:1/v1` + `qa-fake-key-0000`），真实 key 仅临时环境注入、不得进仓库/证据。
3. **证据脱敏**：命令输出/截图/XML 中不得含 token/API Key/真实邮箱/手机号/生产密码；按 `docs/walkthrough/evidence-naming.md` 执行；`qa/evidence/` 不入库。
4. **不触碰签名密钥/模拟器外设备**；不清理/不修改生产数据；测试数据限定 `qa_*` 前缀。
5. 脚本只增不改生产代码；发现服务端/客户端缺陷记入对应 `docs/walkthrough/wp/wp-*.md` 缺陷清单，由对应 WP 修复。

## 6. 新增/扩展脚本约定（后续 WP 验收）

- 复用 `lib_http.py` 的 `Reporter`（`pending=True` 标记未交付缺口）与 `upload_media`；不要复制密钥/生产地址。
- 每个新断言对应 `docs/walkthrough/journeys.md` 旅程与 `wp/wp-*.md` 行；在文件头 docstring 写覆盖范围、环境变量、是否可写生产（必须默认否）。
- 交付 Gate 必须支持 `--strict`（PENDING→FAIL）；脚本打印 `QA_TEST_IDS` 便于复现与清理（仅测试环境）。
- 截图/录屏用 `qa/ui_walkthrough.sh` 采集，命名遵循 `docs/walkthrough/evidence-naming.md`；证据不入库。
