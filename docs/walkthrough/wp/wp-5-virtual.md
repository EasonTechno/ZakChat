# WP-5 Android 虚拟联系人专项 — 验收记录骨架

> 范围（gap §5.1）：VC-01（AI 设置等其余文案，WP-3 配合）、VC-02/03 的虚拟侧 UI/入口/横幅（ChatScreen 由 WP-2 代改）、VC-04 客户端配合、VC-05 验收推进、VC-06、VC-07（若 owner 批）。
> 唯一所有权：`VirtualContactScreens.kt`、`ImpersonationScreen.kt`、`AiSettingsScreen.kt`、新增 `ui/virtual/**`、`ui/impersonation/**`；不改 `ChatScreen`/`LocalRepositories`/`ZakChatApi`（由 WP-2 按契约加 POV/代发媒体/横幅支持）；不改 `server`（WP-1）。
> 基线：Android 0.1.7；已知缺口：`AiSettingsScreen.kt:283` 残留「虚拟联系人」文案；代发客户端硬限制纯文字；无群聊代发入口（`ImpersonationScreen`/`Routes.virtualActAs` 未接线）；面板代发仅好友列表；无「以 XX 身份发言」横幅/退出。状态：`待验收`。
> **owner 四条追加为本包核心强制项**（见 [README.md](README.md)）：① 每功能真人式完整用一遍 + 代发兼容；② AI 发图片/文件；③ 群聊代发；④ 除面板外无虚拟联系人文案。

## 1. P0 验收矩阵（4 条 + owner 追加）

| 编号 | 名称 | 本 WP 交付点（虚拟侧 UI/入口） | A 腿验收（真人） | B 腿验收（虚拟联系人/代发） | 自动化/测试证据 | 实测结果 | 证据/缺陷 |
|---|---|---|---|---|---|---|---|
| VC-01 | 去虚拟联系人专属文案/提示（除面板外无差别） | 修复 `AiSettingsScreen.kt:283` footer（改中性如「一个人一套 Key，主页智能建议与 AI 功能共用。」）；全仓普通 UI 路径排查去除「虚拟联系人/AI/自动回复/代发/机器人」专属提示（面板/创建/口令/POV 除外）；修正创建页与实际资料页五连击不一致文案；创建页保留必要说明但不暴露多余入口 | 截图走查普通聊天/会话列表/群聊/联系人/资料页/朋友圈/通知/设置/AI 设置/登录/关于，无任何 AI/虚拟/代发专属文案或样式（J28） | 虚拟联系人视角与代发（POV）会话同样无专属提示（仅 owner 控制面板/创建/口令页可见）；无多余解释文案、无演示数据；`qa/check_no_virtual_copy.sh`（无参数）0 命中 | `./qa/check_no_virtual_copy.sh --baseline`（基线）→ 无参数 PASS；J28 全量截图；`qa/check_ui_policy.sh` | 待验收 | 基线已知唯一 `AiSettingsScreen.kt:283`；创建页 footer 文字属创建流程但需与资料页实测一致 |
| VC-02 | 代发支持图片/文件（客户端放开，UI/入口侧） | 移除代发纯文字限制提示（`ChatScreen.kt:471`，与 WP-2 协同）；代发 UI 走统一附件选择/上传/`impersonate` 带 `attachment_ids`；补代发 mentions/@、引用、草稿、失败重试/outbox、多端同步（面板/入口协调；ChatScreen/LocalRepositories 由 WP-2 改） | （A 腿见 WP-2 MSG-03/08 普通发送） | owner 以虚拟联系人身份在单聊/群聊发送文字/图片/文件，接收方看到与普通联系人完全一致气泡；可查看/下载/转发/搜索/收藏/撤回/引用；多端同 id/seq、重装历史一致；被禁言按规则拦截；虚拟联系人本人与 owner 代发视角均可完整用一遍（J24） | 手工 J24 全链路截图/录屏；`qa/smoke_b_leg.py --strict` §3（服务端已验证）；客户端单测随 WP-2 | 待验收 | 服务端 0.1.7/0.1.8 已支持；UI 入口在面板/资料页；ChatScreen 改动提给 WP-2 |
| VC-03 | 群聊代发入口 + POV 会话/入口接通 + 代发横幅/退出 + 统一同步 | 控制面板「代发」页加「群聊」分区（虚拟联系人所在群，含普通群）+ POV 会话列表入口；接通 `Routes.virtualActAs`（`ImpersonationScreen` 接线）；POV 群会话拉取群资料/成员/公告；代发横幅（仅 owner）与退出按钮（ChatScreen 由 WP-2 代改）；代发走统一 outbox/失败重试 | （A 腿为群内普通成员发送） | owner 从控制面板进入虚拟联系人所在任意群，以虚拟联系人身份发文字/图片/文件，群成员看到虚拟联系人消息（其他成员无代发标记、无专属文案）；多端/离线/撤回/删除/搜索/收藏/通知一致；代发视角可自由切换单聊/群聊，退出后回普通账号视角不串会话；群禁言/解散规则正确拦截；虚拟联系人自己/代发两端完整走一遍（J25） | 手工 J25 截图/录屏；`qa/smoke_b_leg.py --strict` §4；`impersonation_group_media_flow.rs` 服务端 | 待验收 | 服务端 0.1.8 已支持；ChatScreen POV 群 UI/横幅归 WP-2 |
| VC-05 | 全功能穿透虚拟联系人/代发（横向验收与修复） | 牵头组织「真人完整用一遍 + 虚拟联系人单聊/群聊/代发完整用一遍」两轮走查（J01–J33）；汇总并推动修复客户端过滤差异（POV 会话列表、代发 outbox、POV 历史拉取等，需 WP-2/3/4 协作的以 diff 提给对应 owner） | （A 腿由各 UI WP 验证） | 全部 80 项中涉聊天的条目均通过 A+B 验收；专项回归两轮走查；无任何「虚拟联系人/AI」专属文案/样式/错误提示（除控制面板）；owner 第 1/2/3/4 条全部有证据 | `qa/smoke_a_leg.py --strict` + `qa/smoke_b_leg.py --strict` + `qa/check_no_virtual_copy.sh`；J28 全量；验收包归档 | 待验收 | 横向协作：WP-2/3/4 |

> 0.1.8 服务端已交付的相关能力（需客户端配合验收）：AI 媒体消息（`vc_media_flow.rs`、`workspace_send_file`）、群聊代发（`impersonation_group_media_flow.rs`）、文案中性化（服务端错误/系统消息）。客户端交付后按 J24/J25/J26 验收并回写 `app/README.md`/`docs/mochi-components.md`（交 WP-6）。

## 2. P1 验收矩阵（2 条）

| 编号 | 名称 | 本 WP 交付点 | A 腿验收要点 | B 腿验收要点 | 自动化/证据 | 实测结果 | 证据/缺陷 |
|---|---|---|---|---|---|---|---|
| VC-04 | AI 自动回复支持图片/文件（客户端配合） | 配合 WP-1 0.1.8 协议与客户端渲染（普通图片/文件气泡；无需 AI 专属 UI）；面板/日志展示 AI 媒体 Run 事件；workspace 文件浏览/下载入口（面板内） | 真人对普通好友发送图片/文件基线；AI 媒体可在会话内打开 | 真人向虚拟联系人请求「发一张…/发个文件」，AI 回复含图片/文件消息，可查看/下载/转发/收藏/撤回，多端一致，大小/类型限制生效；AI 媒体与代发媒体同会话并存、展示无差别；无 AI 标识/专属文案（除 owner 面板日志）；安全/成本达标（OD-07） | 服务端 `vc_media_flow.rs`；手工 J26 截图/录屏（需真实 BYOK + 沙箱/workspace 文件）；客户端单测随 WP-2 | 待验收 | OD-07 协议已由 0.1.8 服务端实现（仅图/文件、workspace；owner 决策确认） |
| VC-06 | 控制面板完善（按好友策略编辑、人格编辑、Run/思考日志详情、POV 好友申请/会话） | 面板 7 Tab（策略/人格/代发/好友/记忆/日志/沙箱）：按好友覆盖编辑 UI（API 已有）、人格编辑/保存、Run 列表/详情/事件过滤（`fetchRuns/fetchRunEvents`）、POV 好友申请/会话接通、workspace 文件浏览/下载（已有 API）、群聊代发分区（VC-03） | （A 腿由普通账号验证无面板入口/无专属文案） | 面板内（允许虚拟专属文案）：owner 可编辑按好友策略/人格并在对方发消息时生效；Run 日志实时/可暂停/筛选；POV 申请可通过/拒绝；workspace 可查看下载；代发/普通用户视角不受面板影响；崩溃/错误态友好 | 手工 J23/J26/J27 截图/录屏；面板错误态/空态；`qa/smoke_b_leg.py` §6–9 | 待验收 | 面板当前 7 Tab 已有骨架；缺策略编辑/人格编辑/Run 详情/群代发分区/POV 接通 |

> VC-07（`is_virtual/source/meta` API 层收敛）为 P2（owner OD-13），本轮仅做 UI 层无差别；如 owner 批准另行验收。owner 第 2 条 AI 发图片/文件已由 VC-04 承载；owner 第 3 条群聊代发由 VC-03 承载。

## 3. 交付物与测试清单（WP-5）

- [ ] `./gradlew :app:assembleDebug :app:lint :app:testReleaseUnitTest` 全过；无 material3/material.icons
- [ ] `./qa/check_no_virtual_copy.sh`（无参数）PASS；`--baseline` 仅用于 0.1.7 基线对照证据
- [ ] J21/J22/J23/J24/J25/J26/J27/J28 A/B 截图 + 录屏 + 命令输出（按 `evidence-naming.md`）
- [ ] POV 代发图片/文件/群聊全链路；AI 媒体（VC-04，需服务端 0.1.8 + BYOK + 沙箱）证据；面板策略/人格/日志/POV 申请/workspace
- [ ] 非 owner 403 `not_virtual_owner` 矩阵（`qa/smoke_b_leg.py` §8）与 UI 隐藏/错误提示一致
- [ ] 无演示数据/多余解释文案；创建/口令/面板/POV 允许清单在 J28 记录中标注
- [ ] 文档回写需求（提交 WP-6/Chief）：`app/README.md`、`docs/mochi-components.md`、`docs/spec.md` 虚拟入口/面板/代发媒体/AI 媒体
- [ ] 与 WP-2 的 ChatScreen POV 代发媒体/横幅/退出 diff 清单已交付并合入；与 WP-3 的普通 UI 文案排查已协同

## 4. 自验 / 复验记录

| 阶段 | 执行人 | 日期 | commit/分支 | 自动化结果 | A 腿 | B 腿 | 结论 | 备注 |
|---|---|---|---|---|---|---|---|---|
| 交付自验 | | | | | | | 待填 | |
| 总验收复验 | | | | | | | 待填 | |

## 5. 缺陷清单

| 缺陷 ID | 级别 | 条目 | 复现步骤 | 证据路径 | 修复状态 |
|---|---|---|---|---|---|
| | | | | | |
