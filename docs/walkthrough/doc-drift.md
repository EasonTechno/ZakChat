# WP-6 文档漂移回写记录与遗留项

> 基线：Android **0.1.7**（versionCode 8，`app/build.gradle.kts:17-18`）+ 服务端 `main` `d36972a`；服务端 0.1.8 能力在 `EasonZhao/zakchat-rust-server` `455815a`（`verify/018-server` `ef747e5` 合并验证），`docs/openapi.yaml`（本工作树 0.1.7）为 **82 paths / 110 operations**。
> 本文记录 WP-6 本轮对 5 份自有文档的回写内容、代码依据与仍需其他 owner 处理的遗留项；供 Chief/后续 owner/总验收 worker 核对。

## 1. 本轮已回写（2026-12-29）

| 文档 | 漂移项（旧） | 现状（新，代码依据） | 处理 |
|---|---|---|---|
| `docs/spec.md` | §8.3 App 内图片编辑（G1 方案 C）仍写已实现/可进入编辑器 | **G1 图片编辑已于 0.1.6 整体移除**：`app/src/main` 无 `ImageEditorScreen`/editor 路由/`editor/canvas` 豁免，选图走系统 Photo Picker/相机后直接压缩上传（`AppGraph`/`MediaUploader`/`ProfileEditScreen`/`ChatScreen`/`MomentComposeScreen`）；`qa/check_ui_policy.sh` 断言 | 改写 §8.3 为"已移除"；移除 §13/§14 中"方案 C 已实现"表述；保留 G2 Coil；G1 是否恢复留 OD-02 |
| `docs/spec.md` | §1/§5.1/§7.5 写主页固定五卡顺序不可变、消息页切换在标题栏下方 | 实际：主页 `HomeCardDeck` 卡堆（顶卡 + 4 张后叠，拖动/划出轮转、点按/按钮展开为五张竖卡；右上角 `arrow-up-down` 打开排序 Sheet；顺序与顶卡由 `HomeDeckRepository` DataStore 持久化；默认顺序 智能日程/待处理消息/今日总结/智能建议/智能控制）；消息页切换控件在**标题栏右上角**紧凑 `MochiSegmentedControl`（`MessagesTab.kt:120-142`，`width=132dp, height=30dp`） | 改写 §1 原则 7、§5.1、§7.5、§14.1 第 6/7 条与验收点 |
| `docs/spec.md` | §10.1 入口写"我的 → 我的虚拟联系人列表 / 聊天页右上角控制面板" | 实际：无列表入口；`消息 → 联系人 → 新的朋友/添加好友` 输入好友 ID `virtual`（trim/大小写不敏感）进入 `VirtualContactCreateScreen`（`ContactsExtraScreens.kt:205-211`）；创建后在**资料页头像** 3 秒窗口内五连击 → 全屏口令 → 控制面板（`VirtualContactScreens.kt:298-332,409-444`）。普通资料页/聊天页无「控制面板」入口；聊天顶栏头像仅单击进资料页（`ChatHeaderAvatar.kt`） | 改写 §10.1/§10.2/§10.3；明确创建页 footer 当前仍写「会话页…五连击」为残留文案（见 §2.1） |
| `docs/spec.md` | §10.2 面板 Tab 写 概览/人格/策略/运行/记忆/沙箱 等 | 实际 0.1.7 面板 7 Tab：**策略 / 人格 / 代发 / 好友 / 记忆 / 日志 / 沙箱**（`VirtualContactScreens.kt:735-741`）；策略含自动回复/允许工具/自动通过好友/按好友覆盖/回复风格/人格；人格含七维蒸馏/历史/应用；代发当前仅好友列表（群聊代发由 VC-03 补）；好友含 POV 列表与申请审批；记忆来源筛选/新增/删除/清空；日志；沙箱 | 更新 §10.2/§10.3 |
| `docs/spec.md` | 缺少 AI BYOK / immortal 七维人格 / 记忆来源 / 沙箱双手 / 工作区 / 软件内更新的规格描述；§9.4 把 `allowTools=false` 写"不注册任何工具" | 实际：0.1.3 BYOK（`user_ai_settings` AES-256-GCM、`/me/ai-config`、测试接口、智能建议）；七维人格蒸馏（`closeness/initiative/stability/expressiveness/humor/boundaries/routine` + quirks/catchphrases/topics/summary，immortal-skill-7d-v1）；0.1.7 记忆来源 `manual/impersonation/ai`；0.1.8 服务端 AI 自由卡片/AI 媒体/群聊代发/文案中性化；沙箱持久工作区 `{WORKSPACE_ROOT}/{contact_id}` + `workspace_*` 工具 + owner workspace API；`GET /app/latest` 软件内更新（0.1.5）；`allowTools=false` 只保留基线 `memory_search`+`reply`，网关 403 `tool_not_allowed` | 新增 §8.5（软件内更新）、§9.7 双手/工作区段落、§9.13（AI 能力与配置）、§9.12 补充验收 20–23；修 §9.4；§11 错误文案示例中性化；§14 增补 0.1.2–0.1.8 决策 |
| `docs/spec.md` | §8.2 写"所有下载使用短时预签名 URL，不暴露永久公网地址"；§8.1 说 complete 校验对象 | 实际 0.1.5/0.1.7：DTO `url` 为**稳定不过期内容 URL** `/api/v1/media/{id}/content?token=...`；头像附件公开可读 + 长缓存/ETag；complete 目前只记元数据（未 HEAD 校验，WP-1 P1 补齐）；孤儿清理未实现（WP-1 P1） | 修正 §8.2 描述并标注 0.1.7 现状差异 |
| `docs/roadmap.md` | 写 `openapi.yaml` 85 个操作；P2 交付物/验收仍含"图片编辑器 S15/G1 方案 C"；主页"固定五卡"；消息页切换"标题栏下方"；测试账号 `Creator（is_elite=true）`/`NonOwnerElite`；Elite 仍列待定；缺虚拟入口/0.1.7/0.1.8 状态 | 当前 `docs/openapi.yaml` **82 paths / 110 operations**（脚本解析核对）；G1 已于 0.1.6 移除；主页卡堆可重排；消息切换在右上角；Elite 0.1.2 已取消（`is_elite` 仅兼容）；虚拟入口 `virtual` + 资料页五连击 + 4 位口令；0.1.7 已上线、0.1.8 服务端在分支 | 更新 P0/P1/P2/P3 验收与 Gate、§6.3/§8/§9；新增 §10 "0.1.2–0.1.8 已交付与当前基线" |
| `docs/mochi-components.md` | §0/§3.1/S15/§6.1/§6.2/§7/§8 仍写 G1 方案 C 已批准、编辑器入口/白名单；消息页切换在标题栏下；主页固定五卡；虚拟入口"我的虚拟联系人列表"、资料页控制面板按钮、虚拟联系人标签；面板 6 Tab | 与实现一致：G1 0.1.6 移除（无豁免白名单，仅 Coil 白名单）；主页 `HomeCardDeck` 卡堆 + 排序 Sheet；消息页切换右上角；虚拟入口 `virtual` + 资料页五连击 + 口令；普通资料页无控制面板按钮/无虚拟标签；面板 7 Tab；实际接入清单见新增 §9 | 改写 §0/§2 相关行/§3.1/§4 S04-S16/§6/§7/§8，并新增 §9 "0.1.7 实际接入组件与实现现状" |
| `app/README.md` | 整体停留在 0.1.6 前：称 G1 图片编辑已实现（含 `editor` 路由/`ImageEditorScreen`/Coil 描述）；主页固定五卡；消息页切换标题栏下方；虚拟入口旧描述；无 0.1.7 内容（AI 配置/记忆来源/封面/头像恢复/更新） | 重写为 0.1.7 现状（versionCode 8 / 0.1.7）：G1 已移除；主页卡堆可重排（`HomeDeckRepository`）；消息页右上角切换；虚拟入口 `virtual` + 资料页头像五连击 + 口令 + 面板 7 Tab；AI BYOK（Provider 预设含 OpenCode Go）、OpenCode 预设、头像稳定 URL/磁盘缓存/403 恢复、朋友圈全宽封面、记忆来源标签、软件内更新；0.1.8 服务端能力与客户端待交付项单列 | 全量重写 `app/README.md`（简版准确版） |
| `server/README.md` | 缺 0.1.8 章节（AI 自由卡片/AI 媒体/群聊代发/文案中性化）；`routes` 仍写"110 个 operation"正确但需与 0.1.8 对齐；其余 0.1.7 描述基本准确 | 0.1.8 分支 `455815a` 已实现 `AI_SUGGESTIONS` 卡片、`workspace_send_file`/AI 媒体消息、群聊代发、文案中性化；测试 `ai_suggestions_cards_flow.rs`/`vc_media_flow.rs`/`impersonation_group_media_flow.rs`/`smoke_prod_018.py` | 追加上方 0.1.8 小节（自分支同步，注明本工作树代码基线为 0.1.7、该节描述 0.1.8 服务端交付）；更新 `services/` 列表（`ai_cards`/`reply_media`）；保留 0.1.7/0.1.5 等历史与已知差异 |

## 2. 仍需其他 owner / 后续 worker 处理的遗留项

### 2.1 代码/文案（不在 WP-6 所有权，需 WP-5/WP-2/其他 owner）

| # | 遗留 | 证据 | 责任 |
|---|---|---|---|
| D1 | `AiSettingsScreen.kt:283` footer 仍写「一个人一套 Key，主页智能建议与虚拟联系人共用。」（VC-01 / owner 第 4 条；0.1.7 普通 UI 唯一已知命中） | `qa/check_no_virtual_copy.sh`（默认 FAIL，`--baseline` 视为已知基线） | WP-5（VC-01）/ WP-3 |
| D2 | 创建向导 footer 写「创建后按普通联系人展示；会话页连续轻点顶部头像 5 次并输入访问密码可打开控制面板。」——实际五连击在**资料页头像**（`ChatHeaderAvatar` 单击进资料页），且标点/表述易误解；属创建/面板流程允许区域，但需与实现一致 | `VirtualContactScreens.kt:212` vs `:301-328`、`ChatHeaderAvatar.kt` | WP-5 |
| D2b | `VirtualContactCreateScreen` 中「创建后按普通联系人展示」与 `ChatScreen.kt` 代发限制提示「目前仅支持文字消息」（VC-02 功能补齐后消失） | `ChatScreen.kt:471` | WP-2/5 |
| D3 | 0.1.7 客户端代发仍硬限制纯文字（`ChatScreen.kt:467-491`、`LocalRepositories.kt:1973-1988`），服务端 0.1.8 已支持 text/image/file；面板「代发」仅好友列表无群聊入口、`ImpersonationScreen`/`Routes.virtualActAs` 未接线；无「以 XX 身份」横幅/退出 | gap 报告 VC-02/03；`ChatScreen.kt:467-491`；`UiGlue.kt:110`；`ZakChatApp.kt:218-219` | WP-2/5 |
| D4 | 0.1.7 客户端 AI 自动回复/智能建议尚未消费 0.1.8 `cards` HTML 卡片与 AI 媒体消息（服务端已有 `AI_SUGGESTIONS`/`vc_media_flow`）；客户端接入后需按 J26/J29 验收并更新 `app/README.md`/`mochi-components.md` | 0.1.8 分支 `455815a`；app 当前仅 `AiConfig`/items | WP-2/5 + WP-6 文档回写 |
| D5 | `SettingsScreens.kt:382` About 页 `FreebuffZMark` 用 Compose `Canvas` 绘制品牌标识（非 G1 编辑器、非可复用控件）；是否属 G10 允许边界需 owner 确认；当前 `qa/check_ui_policy.sh` 仅检查 editor 相关 | `SettingsScreens.kt:382-405` | owner / WP-3 |
| D6 | 0.1.7 客户端 `AndroidManifest.xml` 残留 `RECORD_AUDIO` 权限（G5 语音不做，未用） | gap 报告 MSG-12；`AndroidManifest.xml:6` | WP-3 / owner OD-03 |

### 2.2 其他文档（非 WP-6 所有权）

| # | 文档 | 遗留 | 建议 owner |
|---|---|---|---|
| O1 | `docs/openapi.yaml` | 当前工作树为 0.1.7（82 paths / 110 operations）；0.1.8 服务端分支已把 `info.version` 改 0.1.8 并新增 `AiSuggestionCard`/`cards` 等契约（`docs/openapi.yaml` 在本工作树不可改）。合并 0.1.8 后路径/操作数会变化，WP-6 脚本 `qa/check_doc_drift.py` 动态解析 openapi，无需硬编码，但 roadmap/server README 中的数字需随 openapi 合并版本复核 | WP-1 |
| O2 | `docs/architecture.md` | 仍含 ADR-013 图片编辑器特批豁免/G1 方案 C、§6.3 Pi 容器常驻服务旧描述、`im_user_id` 47 字符笔误、MobileIMSDK sidecar 现状等（gap 报告 §5/§3 S15）；不在 WP-6 所有权 | 对应文档 owner / Chief 安排 |
| O3 | `docs/data-model.md` | 表数量/枚举与 0.1.2–0.1.8 新增迁移（`user_ai_settings`、`vc_persona_distill_jobs`、`email_codes` 等）需核对；G1/虚拟入口/消息页不在 data-model 范围 | 对应文档 owner / WP-1 |
| O4 | 根 `README.md` | 当前只到 0.1.7 更新摘要；0.1.8 发布后需更新版本/截图/下载链接 | 发布 owner |
| O5 | `server/README.md` 0.1.8 小节 | 本轮从 0.1.8 分支同步写入，但工作树 `server/` 代码基线仍是 0.1.7；合入 0.1.8 到 main 时请复核小节与实际一致（尤其 `routes` operation 数、环境变量、`worker.env` 的 `S3_INTERNAL_ENDPOINT`） | WP-1 / 发布 owner |

## 3. 本轮文档修改命令（可复核）

```bash
python3 qa/check_doc_drift.py          # 解析 docs/openapi.yaml → 82 paths / 110 operations；校验回写断言
./qa/check_ui_policy.sh                # mochi 100% / G1 已移除 / Coil 仅基础设施
./qa/check_no_virtual_copy.sh --baseline  # 0.1.7 基线唯一已知 AiSettingsScreen.kt:283；WP-5 修复后需无参数 PASS
```

> 变更基线（工具输出）见本轮提交信息与验收报告；若后续代码/契约版本升级，先运行 `python3 qa/check_doc_drift.py` 复验并同步上方数字。
