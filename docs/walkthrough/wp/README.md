# WP-1–WP-5 验收记录骨架总览

> 配套：[../README.md](../README.md)（A/B 统一模板与硬约束）、[../journeys.md](../journeys.md)、[../record-template.md](../record-template.md)、[../evidence-naming.md](../evidence-naming.md)、[../screenshot-manifest.md](../screenshot-manifest.md)
> 使用：本目录每份 `wp-N-*.md` 事先写好了该工作包每条 P0/P1 的 A/B 验收标准与证据列；WP 交付后由交付 worker 先自验填表，再由 Chief/总验收 worker 独立复跑并填“复验/结论”。结果列初始值均为 `待验收`。
> 基线：gap 报告 `/tmp/zakchat-qq-gap.md` §3（80 项）与 §5.1（工作包归属）；Android 0.1.7（versionCode 8）+ 服务端 0.1.7（`main` `d36972a`）/ 0.1.8 服务端分支（`455815a`）。

## 状态总表（由 Chief / 总验收 worker 更新）

| WP | 名称 | 对应文件 | P0 条数 | P1 条数 | 交付分支/commit | 版本 | 自动化（Rust/Android/QA） | A 腿 | B 腿 | 总验收状态 | 备注 |
|---|---|---|---:|---:|---|---|---|---|---|---|---|
| WP-1 | 服务端核心与安全（`server/` + `docs/openapi.yaml`） | [wp-1-server.md](wp-1-server.md) | 13 | 30 | 待填 | 待填 | 待填 | 待填 | 待填 | 待验收 | 0.1.8 分支已交付部分能力（AI 卡片/媒体/群代发） |
| WP-2 | Android 消息核心体验 + 数据层（`app/`） | [wp-2-android-chat.md](wp-2-android-chat.md) | 8 | 12 | 待填 | 待填 | 待填 | 待填 | 待填 | 待验收 | ChatScreen/LocalRepositories/API 数据层 owner |
| WP-3 | Android 关系链 / 群 / 通知 / 账号安全 / 设置 / 平台 | [wp-3-android-social-settings.md](wp-3-android-social-settings.md) | 7 | 20 | 待填 | 待填 | 待填 | 待填 | 待填 | 待验收 | G1 关系+群 UI；G2 通知+账号+设置+平台 |
| WP-4 | Android 朋友圈 | [wp-4-moments.md](wp-4-moments.md) | 0 | 6 | 待填 | 待填 | 待填 | 待填 | 待填 | 待验收 | 无 P0，全部 P1（依赖 WP-1/2 契约） |
| WP-5 | Android 虚拟联系人专项 | [wp-5-virtual.md](wp-5-virtual.md) | 4 | 2 | 待填 | 待填 | 待填 | 待填 | 待填 | 待验收 | owner 四条追加重点（去文案/代发媒体/群代发/AI 媒体全穿透） |

> P0/P1 条数按 gap 报告 §3 中各域计数统计的“相关条目”：WP 只承担其中自己负责的部分（服务端/客户端）；跨 WP 条目在各自文件均列出并标注“本 WP 交付点”，同一条目由 Chief 汇总两侧结果判总 PASS。

## 运行 Gate（每个 WP 交付时执行）

```bash
# 静态门禁（只读源码/文档）
./qa/check_ui_policy.sh
./qa/check_no_virtual_copy.sh --baseline   # WP-5 交付后必须改为无参数 PASS
python3 qa/check_doc_drift.py

# 服务端（WP-1 及其他改服务端的 WP）
cd server && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test --workspace

# Android（WP-2/3/4/5）
cd app && ./gradlew :app:assembleDebug :app:lint :app:testReleaseUnitTest

# HTTP 验收探针（dev/staging，禁止默认写生产）
QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_a_leg.py --strict
QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_b_leg.py --strict
# 可选：真实沙箱工作区（仅测试环境）
QA_TEST_SANDBOX=1 QA_BASE_URL=http://127.0.0.1:8080 python3 qa/smoke_b_leg.py
```

## 每个 WP 文件的结构

1. **范围与所有权**（gap §5.1 原文摘要、共享文件归属提醒）
2. **P0 验收矩阵**（编号/优先级/本 WP 交付点/A 腿/B 腿/自动化与测试/结果-证据/缺陷备注）——全部 A/B 标准含 owner 四条强制项
3. **P1 验收矩阵**（同上；含 owner 决策 OD 标记）
4. **交付物与测试清单**（必须附带的测试/契约/截图/脚本）
5. **自验 → 复验记录**（交付 worker 与总验收 worker 填；结论 `PENDING/PASS/FAIL/BLOCKED/N/A`）
6. **缺陷清单**

## owner 四条强制项（所有 WP 每条验收均适用）

1. **每功能真人式完整用一遍 + 虚拟联系人/代发同样完整用一遍**（A/B 两腿；不适用项填 C 理由并验证不阻断/无专属文案）。
2. **AI 发图片/文件**：虚拟联系人 AI 回复支持图片/文件（0.1.8 服务端 `vc_media_flow`/`workspace_send_file`；客户端按 WP-2/5 交付）；与普通图片/文件气泡一致、无 AI 标识。
3. **群聊代发**：owner 以虚拟联系人身份在群聊发送文字/图片/文件（0.1.8 服务端 + WP-5/2 客户端入口）；群成员看到普通角色消息。
4. **除面板外无虚拟联系人文案**：普通 UI/通知/系统消息/错误文案 0 命中（`qa/check_no_virtual_copy.sh`），仅控制面板/创建/口令/POV 页允许。

## 工作包交付交接要求（发 Chief）

- commit/分支、构建产物/版本、`cargo`/`gradle`/lint/单测结果、`qa/smoke_*` 输出（`--strict`）
- 本 WP 文件已填的验收矩阵（A/B 证据路径、截图/录屏、缺陷单）
- 变更文件清单与文档回写需求（若涉及 `docs/spec.md`/`roadmap.md`/`mochi-components.md`/`app/README.md`/`server/README.md`，提交给 WP-6/Chief 合入）
- 工作树干净；未触碰生产 `82.156.99.214`/签名密钥；证据已脱敏
