# WP-1 服务端核心与安全 — 验收记录骨架

> 范围（gap §5.1）：`server/` + `docs/openapi.yaml`；覆盖服务端侧的 MSG/CONV/REL/GRP/MOM/SET/VC 契约与实现；首个冻结契约（先出 OpenAPI diff 给客户端）。基线：0.1.7（`main` `d36972a`）；**0.1.8 服务端分支 `EasonZhao/zakchat-rust-server` `455815a`（`verify/018-server` `ef747e5` 合并验证）** 已交付 AI 自由卡片、AI 媒体消息、群聊代发、文案中性化。
> 所有权：`server/**`、`docs/openapi.yaml`、`server/migrations/**` 仅 WP-1 可改；WP-6 不改 openapi（只读解析）。
> 状态：`待验收`（本文件为骨架，交付 worker 自验后填“实测结果/证据”，Chief/总验收 worker 填“复验/结论”）。
> 强制项：owner 四条（见 [README.md](README.md)）逐条纳入 A/B 验收；A=真人完整闭环，B=虚拟联系人/代发（POV）同路径。

## 1. P0 验收矩阵（13 条相关 P0）

| 编号 | 名称 | 本 WP 交付点（服务端/契约） | A 腿验收（真人） | B 腿验收（虚拟联系人/代发） | 自动化/测试证据 | 实测结果 | 证据/缺陷 |
|---|---|---|---|---|---|---|---|
| MSG-01 | 消息搜索（会话内+全局） | `messages.content` `gin_trgm_ops` 索引；`GET /conversations/{id}/messages/search`、`GET /messages/search`（成员校验、type/from/时间/分页、命中高亮字段）；OpenAPI 更新 | 200 条含文字/图片/文件/撤回消息，会话内与全局搜索均命中并可定位上下文；空/错误/分页正确 | AI 回复、代发消息（含 0.1.8 媒体）可被搜到，结果无 AI 专属标签；POV 视图一致；群内代发可搜索 | `cargo test` 搜索集成测试 + `route_parity`；`qa/smoke_a_leg.py` §5 搜索断言 `--strict` | 待验收 | |
| MSG-02 | 历史分页/日期跳转（服务端） | 复核 `before_seq`/`after_seq`/`has_more`/`next_*` 边界；`cleared_before_seq` 过滤；撤回消息分页语义 | 500 条历史向上/向下分页无漏重；单条/跳转边界正确；已清空历史不可见 | 虚拟联系人长对话、群聊代发历史同样可分页；AI/代发消息 `seq` 连续、多端一致 | `#[sqlx::test]`/集成测试；`qa/smoke_a_leg.py` §5 分页 | 待验收 | |
| MSG-03 | 文件消息交互（服务端） | 现有 `/media/{id}/content` 权限校验；文件消息稳定 URL/下载；大文件/路径安全复核 | 5MB/50MB 文件可下载（含 Range/HEAD/ETag）；非成员 403；超限/非法 MIME 拒绝 | AI/代发/群代发文件同样可下载；权限按会话成员校验，无 AI 专属/代发泄漏 | `media_content_flow.rs` 等；`qa/smoke_a_leg.py` §5；`qa/smoke_b_leg.py` §3 | 待验收 | |
| MSG-09 | 撤回/删除与附件失效（服务端） | 撤回/删除墓碑（`delete_kind`/`deleted_by`）复核；**撤回/删除后稳定 content token 失效（403/404）**；群主/管理员删除入口语义 | 2 分钟内撤回；超时失败提示（客户端）；删除无时限；旧稳定 URL 访问撤回图片 403/404；群主/管理员可删非系统消息 | owner 撤回/删除其虚拟联系人 AI/代发消息不限时；附件同样失效；群主可删除群内代发/AI 消息；墓碑文案中性 | 新增集成测试（旧 token 403/404）；`qa/smoke_a_leg.py` §5 撤回后 403 断言（`--strict`） | 待验收 | |
| CONV-02 | 离线推送与后台（服务端） | `PushProvider` trait + 推送 outbox；`PUT /me/devices/{id}` push token 更新；事件入队/重试/离线标记（厂商通道选型见 OD-01，可先 Log/Noop） | 断网/杀进程后消息到达（按选定通道）；上线 `/sync/events` 补齐无漏；设备 token 更新可查 | AI 回复/代发消息同样入推送队列并遵守静音/勿扰；通知文案中性（无 AI/虚拟字样） | 集成测试（outbox/token）；`route_parity`；OpenAPI 更新；日志证据 | 待验收 | 厂商通道需 owner OD-01；本地通知部分归 WP-3 |
| CONV-07 | 媒体安全与上传校验 | content 令牌失效（撤回/删除后不可读）、`complete` HEAD 校验大小/MIME/哈希、用途限额/MIME 黑名单、孤儿清理 worker、API 限流、重置密码 revoke devices+kick | 超大/非法 MIME 被拒（413/422）；篡改大小失败；孤儿附件 24h 清理；重置密码后其他设备被踢；token 存储见 WP-3/2 | 代发/AI 媒体同规则（含 AI 附件），撤回后附件失效；权限校验不阻碍代发会话成员读取 | 专项集成测试；`server/scripts`/`qa/` 安全探针；`check-sandbox-secrets.sh` 不涉 | 待验收 | 与 WP-2/3 客户端 token 存储联动 |
| REL-01 | 好友备注（服务端） | `friendships.remark` 或 `friendship_remarks` + `PATCH /friends/{user_id}` + sync；OpenAPI/schema | 改备注 200；`GET /friends`、会话/资料返回备注；清空恢复昵称；多端 sync 一致；非法/超长校验 | 可给虚拟联系人设备注，服务端无特殊分支；代发/POV 会话标题使用备注；`not_virtual_owner` 不涉及 | 集成测试 + `route_parity`；`qa/smoke_a_leg.py` §4 备注断言（`--strict`） | 待验收 | |
| REL-03 | 黑名单/拉黑（服务端） | `user_blocks` 表 + `POST/DELETE/GET /blocks`；发送消息/好友申请校验（私聊拒绝、加好友拒绝）；群内规则按 owner 约定 | 拉黑后对方私聊发送被拒（明确错误码）、好友申请被拒；移出恢复；群聊按约定规则；列表/分页 | 可拉黑虚拟联系人，服务端按普通用户处理；代发/POV 被同样拦截；不泄露控制面数据 | 集成测试（权限/状态）；`route_parity`；`qa/smoke_b_leg.py` 可扩探针 | 待验收 | 群内是否屏蔽待 owner 确认（建议先私聊+加好友） |
| GRP-01 | @全体成员（服务端） | `mention_all`（或约定值）；仅 owner/admin 校验（OD-09 建议）；sync/realtime payload；OpenAPI 更新 | 群主/管理员 @全体成功，普通成员直接 API 403；全体成员收到标记/未读逻辑正确 | 虚拟联系人被 @ 触发不被 @全体误触发（除非 `group_reply_mode=all`）；代发 @全体默认无权限拒绝；文案中性 | 集成测试（权限矩阵）+ `route_parity`；`qa/smoke_a_leg.py` §6 断言启用后 `--strict` | 待验收 | OD-09 待 owner 确认（建议仅 owner/admin） |
| GRP-02 | 禁言（单人/全员/定时/解除 + 代发/AI 遵守） | `muted_until` double-option 解禁（置 null）；群 `mute_all` 字段/接口；`impersonate` 与 AI 回复检查禁言（OD-08）；禁言系统消息 | 管理员禁言 1 小时→成员发送 403 `muted`+UI 提示；解禁恢复；全员禁言生效；非管理员 403 | 被禁言的虚拟联系人停止 AI 自动回复且不可代发；`impersonate` 被拦截（403 muted）；解除恢复；系统消息无 AI 专属文案 | 集成测试 + `route_parity`；`qa/smoke_a_leg.py` §6 解禁断言、`qa/smoke_b_leg.py` §4 禁言代发断言（`--strict`） | 待验收 | OD-08 待 owner 确认 |
| VC-02 | 代发支持图片/文件（服务端） | `POST /virtual-contacts/{id}/impersonate` 已支持 text/image/file（0.1.7/0.1.8）：附件归属/归属校验（owner 的 `chat_image`/`chat_file`）、禁言/mentions/POV 会话同步复核 | （A 腿由 WP-2 验证普通发送图片/文件） | owner 代发文字/图片/文件均 201（`sender_id=VC, source=impersonation, actor_id=owner`）；接收端可查看/下载/转发/撤回；幂等；群/单聊；多端同 id/seq；被禁言拦截 | `impersonation_group_media_flow.rs`、`vc_media_flow.rs`；`qa/smoke_b_leg.py` §3–4（`--strict`） | 待验收 | 客户端放开归 WP-2/5（VC-02 UI） |
| VC-03 | 群聊代发（服务端） | `POST .../impersonate` 支持群会话；创建者与虚拟联系人均须为群活跃成员（0.1.8）；`group_id` 正确；权限 403 `not_in_conversation`/`not_virtual_owner`；同步/实时/附件下载 | （A 腿由 WP-2/5 验证群内普通成员发送） | owner 群代发 text/image/file 成功；群成员可见并下载；非创建者 403；创建者离群 403 `not_in_conversation`；私聊 POV 仍可用；群禁言/解散规则生效；无专属文案 | `impersonation_group_media_flow.rs`；`qa/smoke_b_leg.py` §4（`--strict`） | 待验收 | 客户端入口归 WP-5/2（VC-03 UI） |
| VC-05 | 全功能穿透虚拟联系人/代发（服务端横向） | 逐项复核服务端规则对虚拟联系人/代发一致：搜索/收藏/草稿/通知/转发/可见范围/群管理/撤回/已读/POV 同步；修复差异（如代发不写 outbox、POV 历史限制） | （A 腿由各 UI WP 验证） | 全部涉及聊天条目通过 A+B 两腿；服务端对 AI/代发消息按普通消息同规则处理；无任何「虚拟联系人/AI」专属错误/系统文案（0.1.8 中性化） | 跨域集成测试回归；`qa/smoke_b_leg.py --strict`；错误文案 grep 断言 | 待验收 | 横向协作：WP-2/3/4/5 |

## 2. P1 验收矩阵（30 条相关 P1）

| 编号 | 名称 | 本 WP 交付点 | A 腿验收要点 | B 腿验收要点 | 自动化/证据 | 实测结果 | 证据/缺陷 |
|---|---|---|---|---|---|---|---|
| MSG-04 | 收藏服务端化 | `favorites` 表 + `POST/DELETE/GET /favorites` + sync；快照/分页/搜索 | 收藏文字/图片/文件/动态，跨设备/重装可见并可取消 | 虚拟联系人单聊/群/代发消息可收藏并同步，无专属标签 | 集成测试 + `route_parity`；`qa/smoke_a_leg.py` 补断言 | 待验收 | |
| MSG-05 | 草稿同步 | `conversation_members.draft` 或 `drafts` 表 + PATCH（文本+附件 id）+ sync | 文本+2 图草稿杀进程恢复/多端同步/发送后清空 | 虚拟联系人/代发会话草稿同样保存/同步，附件不丢 | 集成测试；`route_parity` | 待验收 | |
| MSG-06 | 转发增强（结构化合并/多选） | `POST /messages/forward`（目标列表/mode/结构化 payload；附件复制或引用校验） | 20 条含图/文件/引用合并转发到群/好友，接收端逐条可打开 | 虚拟联系人代发/群消息可逐条/合并转发并显示为虚拟联系人；代发会话可接收 | 集成测试；`route_parity` | 待验收 | |
| MSG-07 | 长按菜单/链接（服务端部分） | 消息详情/保存/收藏接口支撑；链接元数据（如需要） | 长按保存图片/文件、收藏、复制链接、消息详情 | 虚拟联系人图片/文件/链接同样可保存/打开 | 契约测试 + 手工 | 待验收 | 主要归客户端 |
| MSG-08 | 多图体验（服务端） | 附件数量上限（单条消息最多 9 张）与多图附件校验/顺序元数据复核；原图/压缩参数约定（客户端 G1 编辑已移除，不涉编辑器） | 一次选 9 图发送/接收（九宫格/横滑由客户端）；第 10 张被拒；多端图片可加载 | 虚拟联系人单聊/群聊多图一致；代发可发多图（VC-02，服务端附件支持）；无专属文案 | 集成测试（附件数量校验）+ 手工 J08；`qa/smoke_a_leg.py` §5 | 待验收 | |
| MSG-12 | 语音消息（owner OD-03，条件项） | 按 owner 决策：若批新增 `content_type=voice`/audio attachment/时长；若不批保持无 voice 枚举/无半成品（客户端移除权限/入口） | 批后：真人录音发送/播放/暂停/倍速/听筒/转文字；不批：无入口、无死权限、无残留 | 批后：虚拟联系人可收发语音、代发可发；不批：两腿均无入口/无残留、无专属文案 | 依赖 OD-03；`qa/check_ui_policy.sh` | 待验收 | 当前不做（mochi 无录音组件） |
| MSG-10 | 在线状态/自定义状态/正在输入 | presence（WS/Redis + `last_active_at` 暴露）、typing 轻量事件（节流不落库）、可选自定义状态 | 双账号看到在线/离开/自定义状态与正在输入，可关闭 | 虚拟联系人在线状态按策略像真人（不显示 AI）；代发时对方看到正在输入；群成员无 AI 标签 | 集成测试 + 契约；手工 | 待验收 | 自定义状态可后置 |
| CONV-03 | 免打扰/勿扰真实生效（服务端） | 未读统计/推送过滤 `is_muted`；可选 `muted_until`/勿扰时间；`@我` 可突破（若实现） | 静音会话/全局勿扰不推送、不计总未读或按设置，关闭恢复 | 虚拟联系人群聊 AI 回复遵守免打扰；代发消息同样；@我规则一致 | 集成测试；`qa/smoke_a_leg.py` 补未读断言 | 待验收 | |
| CONV-05 | 会话删除/清空语义多端一致 | `conversation_members.hidden_at/cleared_before_seq` + `DELETE /conversations/{id}`/`POST .../clear` + `conversation.removed` 事件 | A 删除会话 B 端隐藏；对方再发恢复/按策略；清空仅清本人 | 虚拟联系人会话同；代发会话删除/恢复隔离 | 集成测试 + `route_parity`；`qa/smoke_a_leg.py` 可扩 | 待验收 | |
| CONV-06 | 多端同步正确性 | bootstrap 补全实体（群/朋友圈/申请）/事务一致/过滤吊销设备；cursor 边界；发 `conversation.updated/removed`；`conversation.read` 可选推发送者；保留期清理 worker；实时 outbox 重试 | A 手机/B 平板同时操作/离线 5 分钟，2s 内会话/消息/已读/群/好友/朋友圈/草稿一致 | 虚拟联系人 AI/代发消息两端同 id/seq；代发会话状态/草稿/已读一致；重装历史完整 | 集成测试 + `sync` 脚本；`qa/smoke_a_leg.py` §8 | 待验收 | 保留期策略 OD-10 |
| REL-02 | 好友分组/星标/特别关心 | `friend_groups`/`group_id`/`is_starred`/`is_special` + API + sync | 建分组/移动/重命名/删除、星标/特别关心并多端同步；特别关心提醒高亮 | 虚拟联系人可被分组/星标/特别关心且无差异；代发消息继承其分组/星标规则 | 集成测试 + `route_parity` | 待验收 | |
| REL-04 | 举报/投诉/防骚扰 | `reports` 表 + `POST /reports`（对象/原因/证据）+ 管理审计接口；陌生人限制/防骚扰开关 | 举报用户/群/消息落库可管理，提交有确认/回执；陌生人限制生效 | 举报虚拟联系人/代发消息入口一致（无专属文案），记录可区分对象但 UI 不暴露；代发会话一致 | 集成测试 + `route_parity` | 待验收 | |
| REL-05 | 添加好友体验（服务端） | `friendship.source`、重复申请幂等、批量接口（可选）；搜索候选接口（若需） | 搜昵称候选→选定发送、验证消息/来源正确、批量接受/拒绝 | 虚拟联系人出现在候选且同体验；可被申请（auto-accept 规则不变）；POV 发起申请无 AI 专属文案 | 集成测试；`qa/smoke_a_leg.py` §4 / `qa/smoke_b_leg.py` §2/§5 | 待验收 | |
| REL-06 | 好友资料卡增强 | `GET /users/{id}` 补 `mutual_groups/mutual_friends`（按关系）与 profile 扩展字段；`/users/{id}/moments` 复核 | 资料卡显示 zakId/共同群/共同好友、按可见性看动态 | 虚拟联系人资料卡与普通好友一致（不显示虚拟/AI 标签），共同群正确；代发视角一致 | 集成测试 + 契约 | 待验收 | |
| REL-07 | 朋友权限 | `friend_permissions` 表（hide_moments/mute/blocked/hide_presence）接入 moment feed/通知/在线可见性 | 设「不看 TA」feed 过滤；「不让 TA 看」对方不可见我的朋友圈；屏蔽消息不通知 | 对虚拟联系人设同权限并生效；代发/POV 一致；无 AI 专属文案 | 集成测试 + 契约 | 待验收 | |
| GRP-03 | 群昵称（服务端） | 复核 `group_nickname` API；消息 sender 视图/成员列表返回群昵称（如需） | 改群昵称后消息发送者/成员列表显示新昵称、多端同步、可清空恢复 | 虚拟联系人可设群昵称且显示一致（无 AI 标签）；代发消息显示当前群昵称 | 集成测试；`qa/smoke_a_leg.py` §6 | 待验收 | |
| GRP-04 | 群头像（服务端） | 已有 `avatar_attachment_id` API；复核附件 purpose/权限/稳定 URL | 群主/管理员上传群头像后各端显示，失败回退成员堆叠 | 含虚拟成员的群头像正常；代发视角一致 | 集成测试 | 待验收 | |
| GRP-05 | 群系统消息/公告已读/解散批处理 | 各群操作写 system 消息（入群/退群/踢人/改名/公告/转让/禁言/解散/虚拟注销）；解散批量 `left_at`；公告更新/已读（若做） | 各操作出现正确系统消息且历史可读；公告确认已读；解散后发消息 403 | 虚拟联系人加入/移出/注销产生正确系统消息（无 AI 专属标记）；代发操作产生系统消息 | 集成测试；`qa/smoke_a_leg.py` §6 | 待验收 | |
| GRP-06 | 加群方式 | `group_no/public/join_mode/join_questions/welcome` + `join_requests` 表 + `GET /groups/search` + `POST /groups/{id}/join` + 审批接口 | 群号/搜索申请入群，管理员审批后加入并收到欢迎；关闭搜索搜不到 | 虚拟联系人可被邀请/申请加入（按规则），成员列表无 AI 专属文案；代发视角一致 | 集成测试 + `route_parity` | 待验收 | |
| MOM-01 | 朋友圈可见范围扩展 | `moment_visibility` 扩 `private/custom` + `moment_visibility_users` 表（allow/deny）+ 统一 `can_view`/feed SQL | 发布仅自己/部分好友/不给谁看，各账号可见性矩阵正确 | 对虚拟联系人好友关系同样生效；虚拟联系人发动态按 owner 决策遵循同规则；代发一致 | 集成测试 + 契约 | 待验收 | |
| MOM-02 | Feed 分页/我的动态/他人主页（服务端） | 复核 cursor/limit 边界；`/users/{id}/moments` | 200 条动态滚动分页无重漏；按可见性查看他人动态 | 虚拟联系人动态同展示（无专属样式）；代发/转发/查看一致 | 集成测试；`qa/smoke_a_leg.py` §7 | 待验收 | |
| MOM-03 | 点赞列表/评论权限/分页（服务端） | 复核点赞幂等/计数、评论删除权限、评论分页、点赞列表 | 点赞幂等；非作者删除 403；评论分页 | 虚拟联系人点赞/评论正常出现，可被点赞/评论；代发视角一致 | 集成测试；`qa/smoke_a_leg.py` §7 | 待验收 | |
| MOM-04 | 朋友圈草稿/失败重试/删除确认（服务端支撑） | 发布接口幂等/错误语义；删除/置顶/编辑/定时（P2 可选） | 草稿恢复（客户端为主）；删除确认；失败重试 | 虚拟联系人/代发相关动态草稿与发布路径一致（若开放 POV 发动态需 owner）；无演示数据 | 契约测试 + 手工 | 待验收 | |
| MOM-05 | 动态分享卡片（服务端） | 新 moment 分享消息类型或 `meta.moment_id` + 可见性校验（失效降级） | 转发动态到好友/群显示卡片并可打开原动态，不可见降级提示 | 虚拟联系人单聊/群聊可接收动态卡片；代发可发送分享（owner 允许时） | 集成测试 + `route_parity` | 待验收 | |
| MOM-06 | 互动通知（服务端） | 通知聚合（点赞/评论/回复，分页）；评论点赞表/API（可选） | 被点赞/评论/回复收到应用内与系统通知，点击跳动态；评论点赞/分页可用 | 虚拟联系人产生/收到的互动按 owner 策略通知（无 AI 专属文案）；代发一致 | 集成测试 + 契约 | 待验收 | |
| SET-01 | 设备管理（服务端） | `GET /me/devices`（仅活跃，标 current device_id）；登录记录可选；已有 `DELETE /me/devices/{id}` 复核 | A/B 两台设备登录，A 看到 B 并下线，B 立刻回登录页/无法同步 | 虚拟联系人无设备（不显示）；代发会话随设备下线同步失效；无演示数据 | 集成测试 + `route_parity`；`qa/smoke_a_leg.py` 可扩 | 待验收 | |
| SET-02 | 修改密码/重置吊销（服务端） | `PUT /me/password` 复核；重置密码补 revoke devices+kick（0.1.7 缺） | 改密后其他设备被踢回登录、旧密码失效；重置后所有设备失效 | 虚拟联系人无登录入口不受影响；代发会话按登录态失效正确处理；错误提示正确 | 集成测试；`qa/smoke_a_leg.py` §3/§11 | 待验收 | |
| SET-03 | 账号注销（服务端） | `DELETE /me/account`（密码/验证码确认、软删、吊销会话/设备、踢 IM、处理好友/群/虚拟联系人/朋友圈策略；冷静期 OD-10） | 注销后无法登录、好友/群显示已注销、消息保留按约定 | 虚拟联系人只能由 owner 删除（现有路径）；注销真人账号时其虚拟联系人按策略处理并通知相关群；代发一致 | 集成测试 + `route_parity` | 待验收 | OD-10 冷静期待 owner |
| SET-04 | 隐私设置（服务端部分） | `users.privacy` 字段接入搜索/好友申请/在线状态；锁屏隐藏等客户端 | 设加我方式为需验证/禁止后他人无法直接申请；隐私项生效 | 虚拟联系人遵守相同隐私规则；应用锁不影响虚拟联系人生路径；代发一致 | 集成测试 + 契约 | 待验收 | |
| VC-04 | AI 自动回复支持图片/文件（服务端，0.1.8 已交付） | `ReplyGeneration::Reply.attachments`（workspace 路径/已有 attachment_id + caption）；`workspace_send_file` 工具（经网关/worker 内部端点，`services/reply_media.rs` 读工作区文件→对象存储→`uploader_id=虚拟联系人` 附件）；BYOK 结构化输出 `{"text","attachments"}`（最多 9 个）；`ReplyWorker` 落库 `content_type=image|file`、`source='ai'`、`client_msg_id=run_id`；越界/非法路径忽略仅文本；附件复用稳定 URL + 成员鉴权 | 真人对普通好友发图片/文件基线；AI 媒体在会话内可打开/下载 | 向虚拟联系人请求发图片/文件 → AI 回复含图片/文件消息（与普通结构一致），可查看/下载/转发/收藏/撤回，多端一致；与代发媒体同会话并存无差别；无 AI 标识/专属文案（除 owner 面板）；大小/类型限制与安全（OD-07） | `server/tests/vc_media_flow.rs`、`services/ai_cards.rs`/`reply_media.rs` 单测、`scripts/smoke_prod_018.py`（分支）；客户端配合归 WP-2/5 | 待验收 | 0.1.8 服务端分支（`455815a`）已交付；客户端接入后按 J26 验收 |

> 说明：`VC-04`（AI 媒体）为 P1，0.1.8 服务端已交付（`vc_media_flow.rs`、`workspace_send_file`、`reply_media.rs`），本表已列服务端验收，客户端侧见 [wp-5-virtual.md](wp-5-virtual.md)/[wp-2-android-chat.md](wp-2-android-chat.md) 与 `server/README.md` 0.1.8 小节；`VC-06` 面板为客户端 P1（归 WP-5）；`VC-07` 为 P2（owner OD-13）。`MSG-12`（语音 P1 需 owner OD-03）、`MSG-13`（视频 P2）、`REL-11`（二维码 P2）等不在本轮默认范围，若 owner 批准另立验收。

## 3. 交付物与测试清单（WP-1）

- [ ] OpenAPI 契约 diff（新路径/operationId/错误码/示例；`docs/openapi.yaml` 可解析、`$ref`/operationId 唯一）；`route_parity` 覆盖新增 operation
- [ ] 新增迁移编号预分配（`server/migrations/20261230*.sql`，空库可重放、幂等）；`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test --workspace` 全绿
- [ ] 每个 P0 条目至少 1 个 `#[sqlx::test]`/集成测试 + A/B 两腿证据（`qa/smoke_a_leg.py --strict`、`qa/smoke_b_leg.py --strict`）
- [ ] 0.1.8 已交付项复验：`ai_suggestions_cards_flow.rs`、`vc_media_flow.rs`、`impersonation_group_media_flow.rs`、`services/ai_cards.rs` 单测、`scripts/smoke_prod_018.py`（**仅对测试环境/生产只读冒烟由发布流程执行，不在本验收默认操作生产**）
- [ ] 媒体安全专项：撤回/删除后旧 token 403/404、complete 校验、孤儿清理、限流、重置密码踢设备
- [ ] 错误/系统消息中性化验证：普通聊天系统消息与服务端错误文案不含「虚拟联系人」（0.1.8 已做，回归）；错误码契约不变
- [ ] 权限矩阵：非 owner 403 `not_virtual_owner`、非成员/非群主等边界、`not_in_conversation`（群聊代发创建者离群）
- [ ] 文档回写需求清单（提交给 WP-6/Chief）：`docs/spec.md` 契约变更、`server/README.md`、`docs/data-model.md` 表/迁移、`docs/architecture.md`

## 4. 自验 / 复验记录

| 阶段 | 执行人 | 日期 | commit/分支 | 自动化结果 | A 腿 | B 腿 | 结论 | 备注 |
|---|---|---|---|---|---|---|---|---|
| 交付自验 | | | | | | | 待填 | |
| 总验收复验 | | | | | | | 待填 | |

## 5. 缺陷清单

| 缺陷 ID | 级别 | 条目 | 复现步骤 | 证据路径 | 修复状态 |
|---|---|---|---|---|---|
| | | | | | |
