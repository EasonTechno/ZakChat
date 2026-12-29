# ZakChat A/B 核心用户旅程清单（J01–J33）

> 配套：[README.md](README.md)（总模板与流程）、[evidence-naming.md](evidence-naming.md)、[screenshot-manifest.md](screenshot-manifest.md)、[record-template.md](record-template.md)、`qa/`
> 基线：Android **0.1.7**（versionCode 8）+ Rust 服务端（`main` `d36972a`；0.1.8 服务端能力见 `EasonZhao/zakchat-rust-server` `455815a` / `verify/018-server` `ef747e5`）
> 每行“A 腿”= 普通真人账号从 UI/HTTP 完整用一遍；“B 腿”= 同一账号 + 虚拟联系人 / owner 代发（POV）走同一路径；两者均含空态/加载/错误/重试与多端/重启/弱网检查。owner 四条追加为强制项：**① 每功能真人式完整用一遍 + 代发兼容；② AI 发图片/文件；③ 群聊代发；④ 除面板外无虚拟联系人文案**。

## 结果记录总表（执行时逐条更新；详细记录用 `record-template.md`）

| 旅程 | 名称 | A 腿 | A 证据 | B 腿 | B 证据 | 自动化（命令/结果） | 缺陷/备注 | 日期/验收人 |
|---|---|---|---|---|---|---|---|---|
| J01 | 注册 / 邮箱验证码 / 登录 | 待填 | | 待填（不适项填 C 理由） | | `qa/smoke_a_leg.py` §2–3 | | |
| J02 | 找回密码 / 登出 | 待填 | | 待填 | | 手工 + `qa/smoke_a_leg.py` §3 | | |
| J03 | 资料 + 头像 + 我的 | 待填 | | 待填 | | 手工 + `qa/smoke_a_leg.py` §3 | | |
| J04 | 添加好友 / 申请审批 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §4 / `qa/smoke_b_leg.py` §2 | | |
| J05 | 资料页 / 备注 / 删除 | 待填 | | 待填 | | 手工（REL-01/03 P0 待交付） | | |
| J06 | 联系人列表（搜索 / 分组 / 星标） | 待填 | | 待填 | | 手工 | | |
| J07 | 文本 / 撤回 / 删除 / 引用 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §5 | | |
| J08 | 图片 / 多图 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §5 | | |
| J09 | 文件 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §5 | | |
| J10 | 分页 / 搜索 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §5（搜索为 PENDING） | | |
| J11 | 多选转发 / 合并转发 | 待填 | | 待填 | | 手工 | | |
| J12 | 长按菜单 / 链接 | 待填 | | 待填 | | 手工 | | |
| J13 | 通知 / 离线 / 免打扰 | 待填 | | 待填 | | 手工（CONV-01/02 P0 待交付） | | |
| J14 | 建群 / 拉人 / 公告 / 转让 / 解散 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §6 | | |
| J15 | @ / @全体 / 群昵称 / 群头像 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §6（@全体 PENDING） | | |
| J16 | 禁言 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §6 / `qa/smoke_b_leg.py` §4 | | |
| J17 | 群成员 / 系统消息 | 待填 | | 待填 | | 手工 | | |
| J18 | 朋友圈发布 / 图片 / 可见范围 / 草稿 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §7 | | |
| J19 | 点赞 / 评论 / 删除权限 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §7 | | |
| J20 | 转发卡片 / 分页 / 他人主页 | 待填 | | 待填 | | 手工 | | |
| J21 | 输入 `virtual` 创建虚拟联系人 | 待填 | | 待填 | | 手工 + `qa/smoke_b_leg.py` §1 | | |
| J22 | 虚拟联系人好友申请审批 / POV 申请 | 待填 | | 待填 | | `qa/smoke_b_leg.py` §2/§5 | | |
| J23 | 资料页五连击头像 + 口令 + 控制面板 | 待填 | | 待填 | | 手工 | | |
| J24 | 单聊代发文字 / 图片 / 文件 | 待填 | | 待填 | | `qa/smoke_b_leg.py` §3 | | |
| J25 | 群聊代发（文字 / 图片 / 文件） | 待填 | | 待填 | | `qa/smoke_b_leg.py` §4（0.1.8 服务端） | | |
| J26 | AI 回复（含图片/文件）/ 人格 / 记忆来源 | 待填 | | 待填 | | `qa/smoke_b_leg.py` §6–7 + 集成测试 `vc_media_flow` | | |
| J27 | 沙箱 / 工作区（双手） | 待填 | | 待填 | | `qa/smoke_b_leg.py` §9（`QA_TEST_SANDBOX=1`） | | |
| J28 | 去虚拟文案走查 | 待填 | | 待填 | | `qa/check_no_virtual_copy.sh --baseline` | | |
| J29 | AI 设置 BYOK + 智能建议自由卡片 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §9 / `qa/smoke_b_leg.py` §10 | | |
| J30 | 设置 / 设备管理 / 账号安全 | 待填 | | 待填 | | 手工（SET P1 待交付） | | |
| J31 | 软件内更新 / 最新版 | 待填 | | 待填 | | `qa/smoke_a_leg.py` §10 | | |
| J32 | 平板 / 无障碍 / 主题 | 待填 | | 待填 | | 手工 | | |
| J33 | 不做项无入口（语音/视频/二维码/红包等） | 待填 | | 待填 | | 手工截图 + grep | | |

---

## 1. 账号与资料（J01–J03）

### J01 注册 / 邮箱验证码 / 登录
- **对应**：基础能力；SET-02/04；owner 第 1 条（A/B 两腿）、第 4 条（无虚拟文案）。
- **前置**：`QA_BASE_URL` 指向 dev/staging（非生产）；`MAIL_ENABLED` 状态已知（`false` 走 `503 mail_disabled` 兼容模式；`true` 用本地 mock Resend 或 `QA_USE_EMAIL=1 QA_EMAIL_CODE=<测试码>`）；设备 `emulator-5554` 已 `pm clear com.zakchat.android`。
- **操作步骤**：
  1. UI：启动 App → 进入登录/注册 → 切换注册 → 输入邮箱 → 点「发送邮箱验证码」→ 输入验证码/密码/昵称 → 提交；再退出登录用邮箱/用户名/ZakID 登录。
  2. HTTP：`curl -s -X POST "$QA_BASE_URL/api/v1/auth/email-code" -H 'Content-Type: application/json' -d '{"email":"qa_probe_'"$QA_SUFFIX"'@gmail.com","purpose":"register"}'`；`POST /api/v1/auth/register`（见 `qa/lib_http.py:register`）；`POST /api/v1/auth/login`；`POST /api/v1/auth/refresh`。
  3. 采集：`QA_ANDROID_SERIAL=emulator-5554 QA_RUN_ID=<run> ./qa/ui_walkthrough.sh shot J01-auth/A/J01-A-01-login`，`... ui J01-auth/A/J01-A-02-register`。
- **预期结果**：验证码接口 202 `{expires_in:600,resend_after:60}`（或 `503 mail_disabled` 兼容提示）；注册 201 返回 access/refresh token + `user.zak_id`；正确密码登录 200，错误密码 401 `invalid_credentials`；refresh 轮换新 token；界面无多余解释文案、错误用 `MochiDialog`/`MochiToast` 展示。
- **A 腿**：真人从注册到登录、杀进程重开仍保持登录态（恢复会话屏 → 主页）。
- **B 腿**：虚拟联系人不可登录（`POST /auth/login` 用其 `zak_id` → 403 `virtual_login_forbidden`，错误文案中性、不含「虚拟联系人」）；注册/登录页无任何虚拟联系人相关文案；虚拟联系人由 J21 创建后不影响普通登录流程。
- **证据命名**：`qa/evidence/<run-id>/J01-auth/A/J01-A-01-register.png`、`J01-A-02-login.png`、`J01-A-03-relaunch-resume.png`；B：`.../B/J01-B-01-virtual-login-403.png`（或日志 `J01-B-http.txt`）。
- **自动化/门禁**：`python3 qa/smoke_a_leg.py`（§2–3）；虚拟登录断言手工 curl（可随 WP 补入 `smoke_b_leg.py`）。
- **结果记录**：见总表 J01 行 + 单条记录模板。

### J02 找回密码 / 登出
- **对应**：SET-02/04；owner 第 1/4 条。
- **前置**：J01 账号可用；如需验证邮箱重置，`MAIL_ENABLED=true` + mock Resend 或测试验证码。
- **操作步骤**：
  1. UI 登录页 →「忘记密码？」`MochiSheet` → 输入邮箱 → 发送验证码 → 填写验证码与新密码 → 重置成功回登录页 → 新密码登录。
  2. UI 我的 → 退出登录 → 二次确认 → 回登录页；重新登录。
  3. HTTP：`POST /api/v1/auth/password/forgot`（恒 202 防枚举）；`POST /api/v1/auth/password/reset`；`POST /api/v1/auth/logout`。
- **预期结果**：forgot 恒 202；reset 204 后旧密码 401、新密码 200；重置后旧 refresh token 失效；登出清空本地缓存/媒体并停止同步；错误提示明确（`code_invalid`/`code_expired`/`rate_limited` 含重试秒数）。
- **A 腿**：真人走通忘记密码与登出再登录。
- **B 腿（C 不适用项）**：虚拟联系人无登录态/邮箱，不参与改密；验证该流程不阻断、不产生虚拟联系人数据、无专属文案；代发会话在登出后不泄漏（重新登录普通账号视角正常）。
- **证据命名**：`J02-auth/A/J02-A-01-forgot-sheet.png`、`J02-A-02-reset-ok.png`、`J02-A-03-logout-confirm.png`；B：`J02-auth/B/J02-B-01-no-virtual-copy.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py`（§3 登录；重置链路可手工/契约测试 `p3_email_code_contract_test.py` 参考）。
- **结果记录**：见总表。

### J03 资料 + 头像 + 我的
- **对应**：REL-08、SET-11、VC-01；G2 头像加载（0.1.7 稳定 URL/公开读/403 恢复）。
- **前置**：已登录；准备 1 张 >512px 头像图（本机相册/系统 Photo Picker）。
- **操作步骤**：
  1. UI：我的 → 编辑资料 → 选头像（系统 Photo Picker）→ 改昵称/签名 → 保存 → 返回我的页确认头像、昵称、ZakID、邮箱显示；退出重进/换端确认头像仍加载（0.1.7 磁盘缓存/重试）。
  2. HTTP：`POST /api/v1/media/uploads`（purpose=`avatar`）→ PUT → `complete` → `PATCH /api/v1/me {display_name,bio,avatar_attachment_id}` → `GET /api/v1/me`。
  3. adb：`ui J03-profile/A/J03-A-01-me`、`shot J03-profile/A/J03-A-02-profile-edit`、`shot J03-profile/A/J03-A-03-me-saved`。
- **预期结果**：头像上传压缩（512px）成功、`PATCH /me` 200 `profile_completed=true`；头像 URL 为稳定 `/api/v1/media/{id}/content?token=...`，未登录访问头像 200 且 `Cache-Control: public`；我的页入口（AI 设置/外观/通知/缓存与存储/服务端/内置浏览器/新手引导/关于/账号）完整；无演示数据、无虚拟联系人专属文案。
- **A 腿**：真人完整走通资料编辑 + 头像 + 我的页刷新/重启。
- **B 腿**：虚拟联系人资料页与普通好友一致（头像/昵称/简介/添加时间，无 AI/虚拟标签）；其头像同为稳定 URL、公开可读；owner 改资料后好友端多端同步；无专属提示。
- **证据命名**：`J03-profile/A/J03-A-01-me.png`、`J03-A-02-edit.png`、`J03-A-03-saved.png`；B：`J03-profile/B/J03-B-01-virtual-profile.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §3（头像/资料）；`qa/smoke_b_leg.py` §1（VC 头像/公开资料）。
- **结果记录**：见总表。

## 2. 关系链（J04–J06）

### J04 添加好友 / 申请审批
- **对应**：REL-05（P1 候选/验证消息）、VC-01/05。
- **前置**：两个合成账号 A、B；A 知道 B 的 ZakID/昵称。
- **操作步骤**：
  1. UI：A 消息 → 联系人 → 添加好友（`MochiSheet`）→ 输入 B 的 ZakID/昵称 → 验证消息 → 发送申请；B 在联系人/新朋友看到申请 → 通过/拒绝。
  2. HTTP：`POST /api/v1/friends/requests {user_id|zak_id, message}` → `GET /api/v1/friends/requests?direction=incoming&status=pending` → `POST /api/v1/friends/requests/{id}/accept|reject` → `GET /api/v1/friends`。
- **预期结果**：申请 201 pending；重复申请 409 `already_friends`；接受 200 accepted，双方 `/friends` 出现对方，多端同步；拒绝后不再出现申请；候选/来源/批量处理（REL-05 P1 交付后）。
- **A 腿**：真人双账号完整走通申请 → 接受 → 列表/聊天入口出现；空态/错误态/重试正常。
- **B 腿**：A 对虚拟联系人发起申请默认 pending（201 `auto_accepted=false`），owner 在面板/审批接口通过/拒绝；策略 `auto_accept_friends=true` 时自动 200；**候选/搜索/资料卡无虚拟专属文案**；POV 以虚拟联系人身份向 D 发起申请（`POST /virtual-contacts/{id}/pov/friends/requests`）D 收到普通 pending。
- **证据命名**：`J04-friends/A/J04-A-01-add-friend-sheet.png`、`J04-A-02-request-received.png`、`J04-A-03-accepted.png`；B：`J04-friends/B/J04-B-01-vc-request-pending.png`、`J04-B-02-auto-accepted.png`、`J04-B-03-pov-request.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §4；`qa/smoke_b_leg.py` §2、§5。
- **结果记录**：见总表。

### J05 资料页 / 备注 / 删除
- **对应**：REL-01（P0 备注）、REL-03（P0 黑名单）、REL-06（资料卡）、REL-10（删除确认）。
- **前置**：A/B 为好友。
- **操作步骤**：
  1. UI：聊天/联系人点资料页 → 查看头像/昵称/ZakID/共同群（REL-06 P1 后）/操作（发消息/设置备注/加入黑名单/举报/删除好友）。
  2. 备注：REL-01 交付后设置备注 → 检查会话列表/聊天标题/资料页显示并可多端同步，清空恢复昵称；当前基线无备注编辑入口，记为 PENDING/缺陷。
  3. 删除：删除好友 → 二次确认 → 关系移除；再申请按策略处理。
  4. HTTP：`PATCH /api/v1/friends/{user_id} {remark?}`（REL-01 契约冻结后）；`POST/DELETE/GET /api/v1/blocks`（REL-03）；`DELETE /api/v1/friends/{user_id}`。
- **预期结果**：资料页与普通好友结构一致；备注优先展示并同步；拉黑后对方私聊/加好友被拒、移出恢复；删除有确认且关系移除（双方）；不出现任何虚拟联系人专属文案。
- **A 腿**：真人对普通好友走通查看 → 备注 → 拉黑/移出 → 删除确认。
- **B 腿**：对虚拟联系人资料页执行同操作：可设备注且各端一致；可拉黑/举报虚拟联系人（入口/文案与普通好友完全一致，无专属提示；被拉黑后代发/POV 也按规则拦截）；删除好友不删除虚拟联系人本体/不破坏控制面板可达性（由资料页头像五连击进入）。
- **证据命名**：`J05-profile-ops/A/J05-A-01-profile.png`、`J05-A-02-remark.png`、`J05-A-03-delete-confirm.png`；B：`J05-profile-ops/B/J05-B-01-vc-profile-no-label.png`、`J05-B-02-vc-remark.png`、`J05-B-03-block-vc.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §4（备注为 PENDING）；手工走查为主。
- **结果记录**：见总表。

### J06 联系人列表（搜索 / 分组 / 星标）
- **对应**：REL-02（P1 分组/星标/特别关心）、REL-05、连到 J04。
- **前置**：好友 ≥5、包含普通与虚拟联系人、至少 1 个群。
- **操作步骤**：
  1. UI：消息 → 右上角切换「联系人」→ 搜索框输入昵称/ZakID → 查看字母索引 `MochiIndexBar` 筛选；长按/菜单设置星标/分组（REL-02 交付后）；好友申请角标/申请入口。
  2. adb：`shot J06-contacts/A/J06-A-01-contacts-list`、`shot J06-contacts/A/J06-A-02-contacts-search`。
- **预期结果**：联系人与虚拟联系人同构展示（同字母分组、同菜单、无“虚拟联系人”标签/分区/徽标）；搜索可按昵称/ZakID 过滤；分组/星标多端同步（交付后）；空态/离线缓存/错误重试正常。
- **A 腿**：真人完整走查列表、搜索、索引、分组、星标、申请入口。
- **B 腿**：虚拟联系人与普通好友同列表同规则；可被分组/星标/特别关心且 UI 无差异；代发消息继承其分组/星标规则；搜索无专属提示。
- **证据命名**：`J06-contacts/A/J06-A-01-list.png`、`J06-A-02-search.png`；B：`J06-contacts/B/J06-B-01-vc-in-list.png`、`J06-B-02-vc-grouped.png`。
- **自动化/门禁**：手工 + `qa/check_no_virtual_copy.sh --baseline`。
- **结果记录**：见总表。

## 3. 私聊与消息（J07–J13）

### J07 文本 / 撤回 / 删除 / 引用
- **对应**：MSG-07/09/17；CONV-05；owner 第 1/4 条。
- **前置**：A/B 为好友并打开直接会话；两台设备/两个账号观察。
- **操作步骤**：
  1. UI：A 发送文本 → B 实时收到；A 长按消息 → 复制/引用回复/转发/撤回（120s 内）/删除（无时限，确认）；撤回后 A 输入框可「重新编辑」（MSG-09 交付后）；B 看到墓碑「消息已撤回/已删除」；重启 App 后恢复。
  2. HTTP：`POST /conversations/{cid}/messages`（`client_msg_id` 幂等）；`DELETE /conversations/{cid}/messages/{mid}`（撤回）；`POST /conversations/{cid}/messages/{mid}/delete`（删除）；`GET .../messages?limit=&before_seq=`。
  3. 安全：撤回含图消息后旧稳定 URL 应 403/404（CONV-07 P0）。
- **预期结果**：发送乐观渲染 <100ms，seq 严格递增；同 `client_msg_id` 重发幂等；撤回/删除墓碑字段（`deleted`, `delete_kind`, `deleted_by`）与预览同步；超 120s 撤回明确提示失败；删除二次确认；引用已撤回消息发送 422；重试/失败态可见。
- **A 腿**：真人双端完整走通发文本 → 引用 → 撤回/删除 → 重启/多端一致。
- **B 腿**：向虚拟联系人发文本，AI 回复（配置 BYOK 后）与代发消息均可长按撤回/删除/引用/转发；owner 撤回其 `ai`/`impersonation` 消息不限时；墓碑/系统文案不含「虚拟联系人」；虚拟联系人会话与普通会话表现完全一致。
- **证据命名**：`J07-text/A/J07-A-01-send-text.png`、`J07-A-02-recall-failed-hint.png`、`J07-A-03-delete-confirm.png`、`J07-A-04-recall-tombstone.png`；B：`J07-text/B/J07-B-01-vc-reply.png`、`J07-B-02-vc-owner-recall.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §5；`qa/smoke_b_leg.py` §3（代发/墓碑）。
- **结果记录**：见总表。

### J08 图片 / 多图
- **对应**：MSG-03/07/08；CONV-07；owner 第 1/2/4 条。
- **前置**：系统相册准备 1 张与 9 张图；弱网可切换。
- **操作步骤**：
  1. UI：聊天页 + → 相册 → 选 1 张/9 张（多选/预览排序 MSG-08 交付后）→ 发送；对方收到后点开 `MochiLightbox` 双击缩放/拖动关闭；长按图片 → 保存到相册/转发/撤回；重启与第二设备确认一致。
  2. HTTP：`upload_media(purpose="chat_image")` → `POST /messages {content_type:"image", attachment_ids:[...]}`；`GET` 稳定 URL 下载；撤回后旧 URL 403/404。
- **预期结果**：图片压缩上传成功、气泡渲染（多图叠放/宫格 MSG-08 交付后）、Lightbox 正常；上传进度/失败重试；9 张上限；撤回后附件失效。
- **A 腿**：真人发 1/9 张图、查看、保存、撤回、重启/多端一致。
- **B 腿**：虚拟联系人可接收/发出图片；AI 回复含图片（VC-04，0.1.8 服务端 + 客户端接入后）与普通图片气泡完全一致；owner 代发图片（VC-02 交付后）可查看/下载/转发/撤回；无 AI 标签或专属样式。
- **证据命名**：`J08-images/A/J08-A-01-send-image.png`、`J08-A-02-lightbox.png`、`J08-A-03-multi-grid.png`；B：`J08-images/B/J08-B-01-vc-image.png`、`J08-B-02-ai-image-reply.png`（VC-04 后）。
- **自动化/门禁**：`qa/smoke_a_leg.py` §5（图片/稳定 URL/撤回后 403 PENDING）；`qa/smoke_b_leg.py` §3（代发图片）。
- **结果记录**：见总表。

### J09 文件
- **对应**：MSG-03/07；CONV-07；owner 第 2 条。
- **前置**：准备 ≤5MB 文本/PDF 文件与 50MB 大文件；两账号。
- **操作步骤**：
  1. UI：聊天 + → 文件（系统文件选择器）→ 发送 → 对方气泡显示文件名/大小 → 点击下载（进度）→ 系统「打开方式」/保存（MSG-03 交付后）；长按保存/转发/撤回。
  2. HTTP：`upload_media(purpose="chat_file")` → `POST /messages {content_type:"file", attachment_ids}` → 下载稳定 URL；非法 MIME/超限被拒（413/422）。
- **预期结果**：文件消息可点、可下载并显示进度、可系统打开/保存；下载后重启仍可读；撤回后链接失效；超限/非法类型申请阶段被拒。
- **A 腿**：真人收发 5MB/50MB 文件、下载打开、保存、撤回。
- **B 腿**：虚拟联系人/代发/AI 发出的文件均同样可下载打开（VC-02/VC-04 后）；AI 发文件与普通文件气泡无差异；无专属文案。
- **证据命名**：`J09-files/A/J09-A-01-file-bubble.png`、`J09-A-02-download-progress.png`、`J09-A-03-open-with.png`；B：`J09-files/B/J09-B-01-vc-file.png`、`J09-B-02-ai-file-reply.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §5（文件稳定 URL）；`qa/smoke_b_leg.py` §3（代发文件）。
- **结果记录**：见总表。

### J10 分页 / 搜索
- **对应**：MSG-01（P0 搜索）、MSG-02（P0 分页/日期跳转）。
- **前置**：预置 200–500 条消息（脚本/多账号写入），包含文字/图片/文件/撤回消息；虚拟联系人长对话样本。
- **操作步骤**：
  1. UI：聊天页向上滚动加载更多（消费 `next_before_seq`/`has_more`）；日期跳转与「回到底部/新消息」浮条；会话内搜索（MSG-01 交付后）与消息页全局搜索；命中高亮/定位。
  2. HTTP：`GET /conversations/{cid}/messages?before_seq=&limit=50`；`GET /conversations/{cid}/messages/search?q=`；`GET /messages/search?q=`（契约以 WP-1 为准）；探测命令见 `qa/smoke_a_leg.py` §5。
- **预期结果**：历史分页无漏无重、日期跳转准确、新消息不打断阅读；搜索覆盖文字/图片/文件，按发送者/时间筛选，命中可跳转；空结果/错误/重试完整；当前基线（0.1.7）仅最近 50 条、无搜索 → 记为 PENDING 直到 WP-1/2 交付。
- **A 腿**：真人 200+ 消息上下分页、跳转、搜索、重启后一致。
- **B 腿**：与虚拟联系人的长 AI 对话、代发/群代发历史同样可搜索/分页/跳转；AI/代发消息可被搜到且结果无 AI 专属标签；POV 视图搜索一致。
- **证据命名**：`J10-history/A/J10-A-01-load-more.png`、`J10-A-02-date-jump.png`、`J10-A-03-search-hit.png`；B：`J10-history/B/J10-B-01-vc-search.png`、`J10-B-02-pov-history.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §5（搜索 PENDING）；WP-1/2 交付后 `--strict` 必须 PASS。
- **结果记录**：见总表。

### J11 多选转发 / 合并转发
- **对应**：MSG-06（P1 结构化合并转发/多选目标）、MSG-17。
- **前置**：准备混合消息（文字/图片/文件/引用）；至少 2 个目标会话（好友/群/虚拟联系人）。
- **操作步骤**：
  1. UI：长按消息 → 多选 → 勾选 20 条 → 底部工具栏「转发」→ 选择多个目标 → 发送；接收端查看「聊天记录（N 条）」卡片并打开逐条查看/打开附件。
  2. HTTP：按 WP-1 `POST /messages/forward` 契约（契约冻结后）；当前基线为客户端逐条重发/合并文本 JSON。
- **预期结果**：多选目标、保留引用/提及、接收端逐条显示原类型并可打开附件；合并记录卡片可查看（媒体缩略 MSG-17）；失败可重试；不产生重复发送。
- **A 腿**：真人多选 20 条合并/逐条转发到群/好友并查看。
- **B 腿**：虚拟联系人单聊/群聊/代发消息可被逐条或合并转发并显示为虚拟联系人发送；代发会话可接收转发；展示无 AI 标识。
- **证据命名**：`J11-forward/A/J11-A-01-multiselect.png`、`J11-A-02-targets.png`、`J11-A-03-record-card.png`；B：`J11-forward/B/J11-B-01-vc-forwarded.png`。
- **自动化/门禁**：手工 + WP-1/2 契约测试。
- **结果记录**：见总表。

### J12 长按菜单 / 链接
- **对应**：MSG-07（P1 保存图片/文件、收藏、复制链接、消息详情、可点链接）。
- **前置**：含图片、文件、URL 文本、长文本的消息。
- **操作步骤**：
  1. UI：长按各类消息查看菜单项；点击气泡内 URL（`MochiWebPreviewCard`/`MochiBrowserSheet`）；长按图片保存、长按文件保存、长按链接复制/打开内置浏览器；查看消息详情。
  2. adb：`shot J12-menu/A/J12-A-01-text-menu` 等。
- **预期结果**：菜单与官方 demo `ContextMenuPage`/`MochiEditMenu` 一致；保存图片到相册成功；链接可点且内置浏览器打开；消息详情展示时间/发送者；文案无虚拟专属词。
- **A 腿**：真人对普通好友消息逐项验证长按菜单。
- **B 腿**：虚拟联系人发送的图片/文件/链接同样可保存/打开；AI/代发消息菜单一致，无专属项或提示。
- **证据命名**：`J12-menu/A/J12-A-01-text-menu.png`、`J12-A-02-image-save.png`、`J12-A-03-link-open.png`；B：`J12-menu/B/J12-B-01-vc-menu.png`。
- **自动化/门禁**：手工 + `qa/check_ui_policy.sh`。
- **结果记录**：见总表。

### J13 通知 / 离线 / 免打扰
- **对应**：CONV-01/02（P0 系统通知/离线推送）、CONV-03（P1 免打扰/勿扰真实生效）。
- **前置**：真机或模拟器 API 33+（授权 `POST_NOTIFICATIONS`）；A/B 两账号；可后台/杀进程/断网。
- **操作步骤**：
  1. UI：B 在前台/后台/杀进程状态，A 发消息 → B 收到系统通知（标题/正文中性）→ 点击跳对应会话；锁屏隐藏开关；免打扰/静音会话不通知；群免打扰与全局勿扰时段生效。
  2. 离线：飞行模式/断网期间 A 发 5 条 → B 恢复网络 → `/sync/events` 补齐无重复；杀进程后推送（厂商通道/WorkManager，CONV-02 交付后）。
  3. adb：`adb shell dumpsys notification --noredact | grep zakchat` 记录通知渠道；截图通知栏（脱敏）。
- **预期结果**：通知权限请求符合 G11；通知渠道（消息/群/服务）存在；点击跳会话；静音/免打扰不提醒；锁屏按设置隐藏内容；虚拟联系人 AI/代发通知无「AI/虚拟联系人」字样；离线恢复消息不丢。
- **A 腿**：真人双端验证前台/后台/杀进程/免打扰/离线恢复。
- **B 腿**：虚拟联系人 AI 回复/代发消息同样触发通知与点击跳转；通知文案与普通好友一致；静音/勿扰规则一致；代发会话通知可跳转且无专属文案。
- **证据命名**：`J13-notify/A/J13-A-01-notification.png`、`J13-A-02-tap-open-chat.png`、`J13-A-03-muted-no-notify.png`；B：`J13-notify/B/J13-B-01-vc-notify-neutral.png`、`J13-B-02-impersonate-notify.png`。
- **自动化/门禁**：手工 + 服务端 sync 探针（`qa/smoke_a_leg.py` §8）；CONV-02 交付后增加推送 token 探针。
- **结果记录**：见总表。

## 4. 群聊（J14–J17）

### J14 建群 / 拉人 / 公告 / 转让 / 解散
- **对应**：GRP-05（系统消息/公告已读/解散批处理）、GRP-06（加群方式，P1）、GRP-09（转让并退出）。
- **前置**：A/B/C 三账号；至少一个虚拟联系人 V。
- **操作步骤**：
  1. UI：消息 → 发起群聊 → 勾选 B/C/V → 创建 → 群设置改群名/公告 → 拉人 → 群主转让 → 解散（二次确认）。
  2. HTTP：`POST /api/v1/groups {name, member_ids}`；`PATCH /groups/{id}`；`POST /groups/{id}/members`；`POST /groups/{id}/transfer`；`DELETE /groups/{id}`；`POST /groups/{id}/leave`。
- **预期结果**：建群生成系统消息与会话；改名/公告/拉人/踢人/禁言/转让/解散均有正确系统消息且历史可读（GRP-05 交付后）；解散批量置 `left_at`、发消息 403 `group_dissolved`；公告跑马灯/确认已读；拉人上限校验（500/虚拟 10）。
- **A 腿**：真人完整建群到解散并逐项检查系统消息/权限/历史。
- **B 腿**：群内含虚拟联系人时：拉它入群/移出/群公告/转让/解散正常；虚拟联系人被移出/注销产生正确系统消息且**无 AI 专属标记**；owner 代发群操作（按 0.1.8 规则）产生普通系统/消息文案；无专属文案。
- **证据命名**：`J14-groups/A/J14-A-01-create.png`、`J14-A-02-announcement.png`、`J14-A-03-dissolve.png`；B：`J14-groups/B/J14-B-01-group-with-vc.png`、`J14-B-02-vc-system-msg.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §6；`qa/smoke_b_leg.py` §4。
- **结果记录**：见总表。

### J15 @ / @全体 / 群昵称 / 群头像
- **对应**：GRP-01（P0 @全体）、GRP-03（P1 群昵称）、GRP-04（P1 群头像）、GRP-05。
- **前置**：群内 A(owner)/B/C/V；A 为群主/管理员。
- **操作步骤**：
  1. UI：输入 `@` 选择成员/「全体成员」（GRP-01 交付后）→ 发送 → 被 @ 者收到高亮/强提醒；普通成员无 @全体入口且直接 API 403；群设置修改本人群昵称（管理员可改他人）；上传群头像 → 会话列表/群设置/聊天顶栏展示。
  2. HTTP：`POST /conversations/{gconv}/messages {mentions:[...]}`；群昵称 `PATCH /groups/{gid}/members/{uid} {group_nickname}`；群头像 `PATCH /groups/{gid} {avatar_attachment_id}`。
- **预期结果**：@ 候选条/提及芯片正确；@全体仅 owner/admin 可用并有强提醒；群昵称/群头像多端同步；含虚拟联系人的群操作正常；系统消息/文案无虚拟专属标记。
- **A 腿**：真人验证 @ 成员、@全体权限、改群昵称、换群头像、重启/多端一致。
- **B 腿**：虚拟联系人可被 @ 并触发（按 `group_reply_mode`）；AI/代发消息使用虚拟联系人当前群昵称且无 AI 标签；代发 @全体按规则（默认无权限拒绝）；群头像堆叠/含虚拟成员显示正常。
- **证据命名**：`J15-group-meta/A/J15-A-01-mention.png`、`J15-A-02-mention-all.png`、`J15-A-03-group-nickname.png`、`J15-A-04-group-avatar.png`；B：`J15-group-meta/B/J15-B-01-vc-mention.png`、`J15-B-02-vc-group-nickname.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §6（群昵称；@全体 PENDING）；`qa/smoke_b_leg.py` §4。
- **结果记录**：见总表。

### J16 禁言
- **对应**：GRP-02（P0 单人/全员/定时/解除 + 代发/AI 遵守）。
- **前置**：群内 A(owner)/B(成员)/V；准备 1 小时禁言时长。
- **操作步骤**：
  1. UI：群成员长按/菜单「禁言」→ `MochiDurationPicker` 选 1 小时 → 确认；B 尝试发消息（输入禁用/提示/403 muted）；A 解除禁言（`muted_until:null`）后 B 恢复；群设置「全员禁言」开关生效（GRP-02 交付后）。
  2. HTTP：`PATCH /groups/{gid}/members/{uid} {muted_until}`；B 发送 → 403 `muted`；`{muted_until:null}` 解禁（当前 0.1.7 服务端缺陷 PENDING）。
- **预期结果**：单人/全员禁言与解除生效并有系统消息；被禁言者 UI 禁用输入与明确提示（文案中性）；管理权限正确（非管理员 403）。
- **A 腿**：真人管理员/成员走通禁言→受限→解禁→恢复；全员禁言。
- **B 腿**：对虚拟联系人禁言按 OD-08：当虚拟联系人被禁言，AI 自动回复停止/不可代发，owner 代发被拦截并明确提示（`403 muted`），解除后恢复；禁言系统消息不含 AI 专属文案；代发视角表现一致。
- **证据命名**：`J16-mute/A/J16-A-01-mute-dialog.png`、`J16-A-02-muted-send-disabled.png`、`J16-A-03-unmuted.png`；B：`J16-mute/B/J16-B-01-vc-muted-impersonate.png`、`J16-B-02-vc-ai-stopped.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §6（禁言/解禁 PENDING）；`qa/smoke_b_leg.py` §4（禁言拦截代发 PENDING）。
- **结果记录**：见总表。

### J17 群成员 / 系统消息
- **对应**：GRP-05/08（成员筛选/头衔/移出理由）、GRP-06（加群审批/欢迎）。
- **前置**：群成员 ≥5 含虚拟联系人；有入群/退群/改名/公告/禁言/转让/解散等事件。
- **操作步骤**：
  1. UI：群设置 → 成员列表 → 搜索/角色筛选（GRP-08 交付后）→ 设管理员/移除/转让 → 检查聊天内各类系统消息渲染与历史；加群申请审批（GRP-06 交付后）。
  2. HTTP：`GET /groups/{id}`、`GET /groups/{id}/members`；各群操作产生 system 消息。
- **预期结果**：系统消息种类齐全、格式正确、历史可读；成员角色/墓碑展示正确；虚拟联系人在成员列表与普通成员一致（无 AI 标签，仅 owner 面板可见控制）；移除/转让权限正确。
- **A 腿**：真人逐项操作并验证成员管理与系统消息。
- **B 腿**：虚拟联系人加入/被移出/注销产生正确系统消息；成员行无虚拟专属文案/徽标/分区；代发视角一致；虚拟联系人不能成为群主（若规则）。
- **证据命名**：`J17-members/A/J17-A-01-members.png`、`J17-A-02-system-msgs.png`、`J17-A-03-transfer.png`；B：`J17-members/B/J17-B-01-vc-member-row.png`、`J17-B-02-vc-system-msg.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §6；手工。
- **结果记录**：见总表。

## 5. 朋友圈（J18–J20）

### J18 朋友圈发布 / 图片 / 可见范围 / 草稿
- **对应**：MOM-01（P1 可见范围）、MOM-02（P1 分页/我的动态/他人主页）、MOM-04（P1 草稿/删除确认）、MOM-07（范围外）。
- **前置**：A/B/C 三账号（好友/非好友）；准备 0/1/9 张图；0.1.7 顶部全宽封面可设置。
- **操作步骤**：
  1. UI：朋友圈 Tab → 发布 → 正文 + 选 0/1/9 图 → 选可见范围（好友/公开；MOM-01 交付后私密/部分好友/不给谁看）→ 发布；发布中切页/杀进程 → 恢复草稿（MOM-04 交付后）；删除动态（确认）。
  2. HTTP：`upload_media(purpose="moment_image")`；`POST /api/v1/moments {content, media, visibility}`；`GET /api/v1/moments/feed?limit=&cursor=`；`DELETE /api/v1/moments/{id}`。
- **预期结果**：0–9 图发布成功；可见性矩阵正确（好友可见/非好友不可见，公开所有人可见；扩展可见范围后矩阵正确）；顶部封面可更换/恢复默认；分页/我的动态/他人主页（MOM-02 后）；草稿恢复；删除确认；空态/加载/错误/重试完整；无演示数据。
- **A 腿**：真人发布 0/1/9 图与三种可见范围，B/C 视角校验，多端/重启一致。
- **B 腿**：对虚拟联系人好友关系同样遵守可见性（非好友 V 不可见 friends 动态）；虚拟联系人动态按展示规则无 AI 专属样式（若开放 POV 发动态按 owner 决策）；代发/转发一致。
- **证据命名**：`J18-moments/A/J18-A-01-compose.png`、`J18-A-02-cover.png`、`J18-A-03-visibility.png`、`J18-A-04-draft-restore.png`；B：`J18-moments/B/J18-B-01-vc-visibility.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §7（好友/非好友可见性）；`qa/smoke_b_leg.py` 无朋友圈（手工/契约）。
- **结果记录**：见总表。

### J19 点赞 / 评论 / 删除权限
- **对应**：MOM-03（P1 乐观点赞/点赞列表/评论删除权限/分页）、MOM-06（互动通知）。
- **前置**：A 发布动态；B/C 为好友/非好友；准备 ≥10 条评论。
- **操作步骤**：
  1. UI：B 点赞/取消（乐观更新/失败回滚）→ 点赞列表 Sheet；评论/回复/删除；非作者查看评论菜单（无删除入口）；A 查看互动通知（MOM-06 后）；评论分页。
  2. HTTP：`PUT/DELETE /moments/{id}/like`；`GET /moments/{id}/likes`；`POST /moments/{id}/comments`；`DELETE /moments/{id}/comments/{cid}`（非作者/无关用户应 403/404）。
- **预期结果**：点赞幂等、计数正确、乐观点赞不闪烁；点赞列表正确；仅评论作者/动态作者可删（服务端 403）；评论回复层级正确、分页加载；互动通知可点跳动态；无崩溃。
- **A 腿**：真人双端点赞/评论/回复/删除权限/分页/通知全流程。
- **B 腿**：虚拟联系人可点赞/评论且头像/昵称与普通用户一致；可被点赞/评论；代发视角一致；互动通知不含 AI 专属文案且规则一致。
- **证据命名**：`J19-interactions/A/J19-A-01-like-optimistic.png`、`J19-A-02-like-list.png`、`J19-A-03-comment-delete-perm.png`；B：`J19-interactions/B/J19-B-01-vc-like.png`、`J19-B-02-vc-comment.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §7（含无关用户删评论 PENDING）。
- **结果记录**：见总表。

### J20 转发卡片 / 分页 / 他人主页
- **对应**：MOM-02/05/06。
- **前置**：≥200 条动态（分页）；一条含图动态；A/B 好友。
- **操作步骤**：
  1. UI：动态分享 → 转发到好友/群 → 会话内显示动态卡片 → 点击打开原动态（不可见时降级提示）；滚动 feed 分页无重漏；资料卡/动态进入他人主页按可见性展示。
  2. HTTP：按 WP-1 动态分享消息类型契约（`meta.moment_id` 等，冻结后）；当前基线为普通图片/文字消息。
- **预期结果**：转发为结构化动态卡片（MOM-05 后）可打开原动态，不可见降级；分页无重漏；他人主页/我的动态筛选可用；虚拟联系人动态展示无专属样式。
- **A 腿**：真人转发动态到好友/群并打开原动态，分页/他人主页/我的动态验证。
- **B 腿**：虚拟联系人单聊/群聊可接收动态卡片；代发可发送分享卡片（owner 决策允许时）；虚拟联系人主页与普通好友一致。
- **证据命名**：`J20-moment-extra/A/J20-A-01-share-card.png`、`J20-A-02-feed-paging.png`、`J20-A-03-user-moments.png`；B：`J20-moment-extra/B/J20-B-01-vc-share-card.png`。
- **自动化/门禁**：手工 + WP-1/4 测试。
- **结果记录**：见总表。

## 6. 虚拟联系人专项（J21–J28，均含 A/B 强制项）

### J21 输入 `virtual` 创建虚拟联系人
- **对应**：VC-01（无专属文案，隐藏入口）、创建流程；Elite 已取消（任意已登录用户可创建）。
- **前置**：普通真人账号已登录；4 位口令（本地加盐 SHA-256，不传服务端）；准备头像图。
- **操作步骤**：
  1. UI：消息 → 右上角切换「联系人」→ 新的朋友/添加好友 → 好友 ID 输入 `virtual`（trim、大小写不敏感）→ 自动进入「新建联系人」向导（头像/昵称/简介/4 位访问密码）→ 保存 → 自动进入资料页/联系人列表。**注意**：创建页当前 footer 写「会话页连续轻点顶部头像 5 次」，实际五连击在**资料页头像**（见 [doc-drift.md](doc-drift.md) 遗留项）。
  2. HTTP：`upload_media(avatar)` → `POST /api/v1/virtual-contacts {display_name, avatar_attachment_id?, persona, ...}` → 201。
  3. 检查普通账号看不到任何虚拟联系人列表/入口文案；只有输入 `virtual` 才出现向导。
- **预期结果**：输入 `virtual` 才可进入向导；任意已登录用户均可创建（无 Elite 提示/门槛）；创建 201，生成 `is_virtual=true`、`owner_id`、`zak_id`，自动建立创建者好友关系；头像/昵称/简介校验正确；创建后与普通好友一致展示；创建页/普通页面无多余解释文案（除创建/口令/面板页）。
- **A 腿**：真人从零完整走一遍创建（含取消、校验失败、保存成功、重启仍在）。
- **B 腿**：创建出的虚拟联系人出现在联系人/搜索/群拉人候选，与普通好友同组件同文案；owner 通过控制面板看到其策略/记忆/日志；其他账号看不到任何创建/控制入口与专属文案；创建流程服务端错误文案中性（0.1.8）。
- **证据命名**：`J21-vc-create/A/J21-A-01-add-friend-virtual.png`、`J21-A-02-create-wizard.png`、`J21-A-03-created-profile.png`；B：`J21-vc-create/B/J21-B-01-no-virtual-entry-other.png`。
- **自动化/门禁**：`qa/smoke_b_leg.py` §1；`qa/check_no_virtual_copy.sh --baseline`。
- **结果记录**：见总表。

### J22 虚拟联系人好友申请审批 / POV 申请
- **对应**：VC-06（控制面板 POV 申请）、REL-05；0.1.2 审批规则。
- **前置**：B 账号向虚拟联系人发好友申请；owner 账号；策略默认 `auto_accept_friends=false`。
- **操作步骤**：
  1. UI：B 搜索 ZakID 添加好友 → 发送申请；owner 进入虚拟联系人资料页 → 五连击头像+口令 → 控制面板「好友」Tab → 通过/拒绝申请；开启默认策略 `auto_accept_friends=true` 后再试自动通过；面板 POV 以虚拟联系人身份向 D 发起申请/处理 incoming。
  2. HTTP：`POST /friends/requests {user_id|zak_id}` → `GET /virtual-contacts/{id}/friend-requests?direction=incoming&status=pending` → `POST .../{request_id}/accept|reject`；`PUT .../policies/default {auto_accept_friends}`；`POST .../pov/friends/requests {user_id}`。
- **预期结果**：默认 pending（201，`auto_accepted=false`）；owner 审批生效并创建直达会话；自动通过 200 `auto_accepted=true`；拒绝后不创建会话；POV 申请 D 收到正常 pending；审批入口与文案仅面板内可见，普通好友申请页无虚拟专属文案。
- **A 腿**：真人 B 对虚拟联系人走完申请→审批→拒绝/自动通过全流程，并检查 B 端文案中性、通知正常。
- **B 腿**：owner 在面板/接口完成审批与 POV 发起；非 owner 调用审批/POV 全部 403 `not_virtual_owner`；代发视角下申请列表与普通一致（仅面板内允许专属文案）。
- **证据命名**：`J22-vc-friend/A/J22-A-01-friend-request.png`、`J22-A-02-accepted-chat.png`；B：`J22-vc-friend/B/J22-B-01-panel-approve.png`、`J22-B-02-pov-request.png`、`J22-B-03-forbidden-403.png`。
- **自动化/门禁**：`qa/smoke_b_leg.py` §2、§5、§8。
- **结果记录**：见总表。

### J23 资料页五连击头像 + 口令 + 控制面板
- **对应**：VC-01（隐藏入口，普通 UI 无控制面板入口）、VC-06（面板 7 Tab 完善）。
- **前置**：owner 账号与自建虚拟联系人；本地 4 位口令已设置；准备好友/记忆/日志数据。
- **操作步骤**：
  1. UI：打开虚拟联系人**资料页**（聊天顶栏头像单击 → 资料页；或联系人列表点击）→ **3 秒窗口内连续轻点资料页头像 5 次** → 全屏口令验证页 → 输入 4 位口令（错误提示/重试）→ 进入控制面板；核对 7 Tab：策略/人格/代发/好友/记忆/日志/沙箱。
  2. 验证普通联系人单击头像只进资料页、不会误触发；非 owner 账号点击头像资料页无任何面板入口；聊天顶栏/会话列表/资料页无「控制面板」按钮或文案。
  3. adb：`shot` 五连击前/口令页/错误口令/面板各 Tab；录屏 `rec-start J23-vc-panel/B`。
- **预期结果**：3 秒内 5 次有效；口令错误有提示、正确进入面板；面板 7 Tab 可切换且状态保留；策略开关（自动回复/允许工具/自动通过好友）保存生效并 toast；人格七维展示/蒸馏/历史；代发 Tab（当前 0.1.7 仅好友列表，VC-03 后含群聊入口）；好友 Tab；记忆 Tab（来源筛选/新增/删除/按来源清空）；日志 Tab（筛选/清空/跟随）；沙箱 Tab 状态与入口；非 owner 无入口且直调 403；删除二次确认。
- **A 腿**：真人 owner 在普通资料页完成五连击→口令→面板→修改策略→返回聊天确认生效→重启 App 再次进入（口令本地存续）。
- **B 腿**：非 owner（B）打开同一资料页无面板入口/无任何专属提示，直调控制面 403 `not_virtual_owner`；POV 视角/面板内允许专属文案，但退出后普通界面无残留提示；虚拟联系人自己/代发两端均可完整操作一遍。
- **证据命名**：`J23-vc-panel/A/J23-A-01-profile-avatar-tap.png`、`J23-A-02-unlock-screen.png`、`J23-A-03-panel-policy.png`、`J23-A-04-panel-memory.png`；B：`J23-vc-panel/B/J23-B-01-nonowner-no-entry.png`、`J23-B-02-pov-view.png`。
- **自动化/门禁**：`qa/smoke_b_leg.py` §8（403 矩阵）；手工截图/录屏；`qa/check_no_virtual_copy.sh --baseline`。
- **结果记录**：见总表。

### J24 单聊代发文字 / 图片 / 文件
- **对应**：VC-02（P0 代发媒体客户端放开）、VC-05（全功能穿透）；0.1.8 服务端已支持 `text/image/file`。
- **前置**：owner 与虚拟联系人 V；V 与 B 为好友并有直接会话；准备图片与文件；当前基线 0.1.7 客户端代发仅文字（会弹出「目前仅支持文字消息」），WP-2/5 交付后放开。
- **操作步骤**：
  1. UI：owner 打开面板「代发」Tab → 选择好友 B → 进入 POV 会话（顶栏显示「以 XX 身份发言」/退出按钮，VC-03 后）→ 发送文字、图片、文件；B 端查看消息气泡/附件（查看/下载/转发/收藏/撤回/引用）。
  2. 多端/离线：重启 App、离线恢复后 B 端与 owner POV 端消息同 id/seq；B 端转发/撤回一致。
  3. HTTP：`POST /virtual-contacts/{vid}/impersonate {client_msg_id, conversation_id, content_type:"text|image|file", content?, attachment_ids?}`；重复 `client_msg_id` 幂等；B 用 `GET /conversations/{cid}/messages` 校验。
- **预期结果**：代发文字/图片/文件均 201，`sender_id=V`、`source=impersonation`、`actor_id=owner`；不触发 AI 回复；B 端展示与普通联系人完全一致（无代发标记/无 AI 文案）；附件稳定 URL 可下载；多端同 id/seq、重装历史一致；B 可正常回消息。
- **A 腿**：真人以普通好友身份向 B 发送文字/图片/文件，记录同一路径的基线表现（气泡、下载、撤回、转发、引用、重启/多端）。
- **B 腿**：owner 代发上述三类消息，接收方与 owner POV 视角逐项对齐 A 腿表现；代发历史可搜索/收藏/转发/撤回/删除（VC-05 后）；被禁言时按 GRP-02 规则拦截；虚拟联系人本人与 owner 代发视角均完整走一遍。
- **证据命名**：`J24-vc-impersonate/A/J24-A-01-user-text-image-file.png`；B：`J24-vc-impersonate/B/J24-B-01-imp-text.png`、`J24-B-02-imp-image.png`、`J24-B-03-imp-file-download.png`、`J24-B-04-pov-relaunch.png`。
- **自动化/门禁**：`qa/smoke_b_leg.py` §3（服务端代发 text/image/file/幂等/下载）；客户端放开后走 `--strict`。
- **结果记录**：见总表。

### J25 群聊代发（文字 / 图片 / 文件）
- **对应**：VC-03（P0 群聊代发入口/POV 接通/横幅退出）、VC-02、VC-05；0.1.8 服务端支持群聊代发（创建者须也在群内）。
- **前置**：群 G 包含 owner、B、虚拟联系人 V；准备图片/文件；当前 0.1.7 客户端面板无群列表、`ImpersonationScreen` 未接线（入口由 WP-5 交付）。
- **操作步骤**：
  1. UI：面板「代发」→ 群聊分区选择 G（VC-03 后）→ 以 V 身份发文字/图片/文件 → B 在群内看到 V 的消息（无代发标记）→ owner 退出 POV 回普通视角，不串会话；多端/离线/撤回/删除/搜索/收藏/通知一致。
  2. 权限：owner 不在群内的群代发应 403 `not_in_conversation`（0.1.8 规则）；非 owner 403 `not_virtual_owner`；V 被禁言按 OD-08 拦截。
  3. HTTP：`POST /virtual-contacts/{vid}/impersonate {conversation_id: group_conv}`；见 `qa/smoke_b_leg.py` §4。
- **预期结果**：群聊代发 text/image/file 成功，`group_id=G`、`sender_id=V`、`source=impersonation`；群成员通过正常消息列表/同步可见并下载附件；无 AI/虚拟专属文案；群设置/禁言/解散规则正确拦截；代发横幅明确且仅 owner 可见；POV 可自由切单聊/群聊。
- **A 腿**：普通群成员 B 在群里发送文字/图片/文件，校验群内表现、下载、撤回与通知。
- **B 腿**：owner 以 V 身份在群内发三类消息，B 端表现逐项对齐 A 腿；虚拟联系人自己的群消息与代发消息一致；owner/其他成员无专属文案；含虚拟成员的群管理（禁言/踢出/解散）表现正确。
- **证据命名**：`J25-vc-group/A/J25-A-01-group-user-send.png`；B：`J25-vc-group/B/J25-B-01-imp-group-text.png`、`J25-B-02-imp-group-image-file.png`、`J25-B-03-group-banner-exit.png`、`J25-B-04-owner-not-in-group-403.png`。
- **自动化/门禁**：`qa/smoke_b_leg.py` §4（0.1.8 服务端）；WP-1 集成测试 `impersonation_group_media_flow.rs`。
- **结果记录**：见总表。

### J26 AI 回复（含图片/文件）/ 人格 / 记忆来源
- **对应**：VC-04（P1 AI 媒体）、VC-05/06；AI BYOK / immortal 七维人格 / 记忆来源（manual/impersonation/ai）。
- **前置**：owner 已配置可用 BYOK（`PUT /me/ai-config`，真实 key 仅测试环境临时配置、不写入仓库/证据）；V 的 `auto_reply=true`、`allow_tools` 视场景；准备 ≥3 条代发文本样本；准备 0.1.8 服务端 + 支持 `workspace_send_file` 的沙箱。
- **操作步骤**：
  1. UI：B 向 V 发消息 → 观察 AI 自动回复（文本；VC-04 后在提示「发一张…/发个文件」时返回图片/文件消息）→ 长按查看/下载/转发/收藏/撤回；多端同一条。
  2. 面板「记忆」：查看 `manual/impersonation/ai` 来源标签与筛选；新增 manual、删除、按来源清空；代发文本自动生成 impersonation 记忆；AI 回复/`memory_save` 写 ai 记忆；蒸馏只读 impersonation（AI/manual 不进入样本）。
  3. 面板「人格」：查看七维（亲近度/主动度/情绪稳定/表达能力/幽默感/边界感/生活规律）+ quirks/catchphrases/topics/summary；样本不足（<3）报错；发起 preview→poll→apply；自动重蒸馏生效后回复语气变化。
  4. 面板「日志」：Run 列表/事件 `thought/tool_call/tool_result/llm_*/final`；无密钥明文；`allow_tools=false` 无 tool 事件且网关 403 `tool_not_allowed`。
  5. HTTP：`POST /virtual-contacts/{vid}/memories`、`GET .../memories?source=...`、`DELETE .../memories?source=...`；`POST .../persona/distillations`；`GET .../runs`；`POST /ai/suggestions`（卡片见 J29）。
- **预期结果**：AI 回复按人格/记忆/上下文生成；AI 媒体消息与普通图片/文件气泡完全一致、可下载/转发/撤回、无 AI 标识；记忆来源正确标注且全局唯一（跨群/会话一份）；蒸馏仅使用 impersonation 样本、无 key 显式失败不造假；Run 日志可读且不含密钥；0.1.8 服务端测试 `vc_media_flow.rs` 覆盖。
- **A 腿**：真人对普通好友发送文字/图片/文件并查看回复、重启/多端一致；记忆/人格（AI 设置 BYOK）配置从 UI 完成。
- **B 腿**：虚拟联系人在单聊/群聊的 AI 回复（文本/图片/文件）与第 3 方视角无差别；owner 面板可完整管理记忆/人格/策略/日志；代发与 AI 消息同会话并存、展示一致；**AI 发图片/文件（owner 第 2 条）A/B 均验收**；除面板外无虚拟专属文案。
- **证据命名**：`J26-vc-ai/A/J26-A-01-user-chat.png`；B：`J26-vc-ai/B/J26-B-01-ai-reply.png`、`J26-B-02-ai-image.png`、`J26-B-03-ai-file.png`、`J26-B-04-memory-sources.png`、`J26-B-05-persona-dims.png`、`J26-B-06-run-log.png`。
- **自动化/门禁**：`qa/smoke_b_leg.py` §6–7、§10；`server/tests/vc_media_flow.rs`、`vc_memory_sources_flow.rs`、`ai_byok_persona_flow.rs`。
- **结果记录**：见总表。

### J27 沙箱 / 工作区（双手）
- **对应**：VC-06（面板工作区）、9.7 沙箱/双手、0.1.8 `workspace_send_file`。
- **前置**：测试环境允许启动真实沙箱（`SANDBOX_RUNNER=docker|local`）；owner 与 V；设置 `QA_TEST_SANDBOX=1`。
- **操作步骤**：
  1. UI：面板「沙箱」Tab → 查看状态/启动/停止/重启 → 打开沙箱页 → 执行排障命令（如写 `/workspace/qa.txt` 并读取，超时 30s）→ 查看日志 stream 筛选；面板/接口查看工作区列表、下载、软删。
  2. HTTP：`POST /virtual-contacts/{vid}/sandbox/start|stop|restart|exec`；`GET .../sandbox`、`.../sandbox/logs`；`GET .../workspace?recursive=true`、`GET .../workspace/file?path=`、`DELETE .../workspace?path=`；路径越界 `../` 被拒。
  3. 安全：容器内 env/文件/网络探测 0 密钥泄漏；非白名单出网失败；`allow_tools=false` 伪造工具请求 403 `tool_not_allowed`；非 owner 控制面 403。
- **预期结果**：沙箱可启停/重启/exec（exit code/超时正确）；工作区持久（重启不丢）、配额/软删 `.trash`、路径逃逸拒绝；文件工具（workspace_*）限制在联系人工作区内；owner 面板列表/下载/删除可用；无 AI/虚拟文案外泄到普通 UI。
- **A 腿**：真人普通账号没有沙箱/工作区入口（仅 owner 面板），验证功能不阻断、无专属文案；普通聊天/群/媒体正常。
- **B 腿**：owner 完整走一遍面板沙箱/工作区操作 + 一次 AI 请求让 `workspace_send_file` 把工作区文件发成 AI 消息（需真实 BYOK+沙箱）；B 端收到图片/文件并可下载；非 owner 403；无专属文案外泄。
- **证据命名**：`J27-sandbox/A/J27-A-01-no-sandbox-entry.png`；B：`J27-sandbox/B/J27-B-01-sandbox-status.png`、`J27-B-02-exec-output.png`、`J27-B-03-workspace-list.png`、`J27-B-04-ai-workspace-file.png`。
- **自动化/门禁**：`QA_TEST_SANDBOX=1 python3 qa/smoke_b_leg.py` §9；服务端测试 `p2_sandbox_hands.rs`、`vc_media_flow.rs`；`infra/scripts/check-sandbox-secrets.sh`。
- **结果记录**：见总表。

### J28 去虚拟文案走查
- **对应**：VC-01（P0）；owner 第 4 条（除面板外无虚拟联系人文案）。
- **前置**：最新 APK；虚拟联系人 + 普通好友 + 群 + 朋友圈 + 通知 + AI 设置 + 设置页面都有数据可进入。
- **操作步骤**：
  1. 静态：`./qa/check_no_virtual_copy.sh --baseline`（0.1.7 基线允许唯一已知 `AiSettingsScreen.kt:283`；WP-5 交付后必须不带 `--baseline` 通过）。
  2. 人工：按 [screenshot-manifest.md](screenshot-manifest.md) 拍普通聊天/会话列表/联系人/群/朋友圈/资料/设置/通知/AI 设置/登录/关于/更新页；逐张确认无「虚拟联系人 / 虚拟账号 / AI / 自动回复 / 代发 / 机器人」专属文案、徽标、分区或样式；创建/口令/面板/POV 页允许并在记录中标注。
  3. 反向：通过面板内操作后返回普通界面，确认无残留 toast/标签/提示；TalkBack 朗读同样无专属词（SET-08 交付后）。
- **预期结果**：普通 UI 全路径 0 命中；通知/系统消息/错误文案中性（0.1.8 服务端已中性化，客户端提示随 WP-2/5 修复）；面板/创建/口令/POV 允许清单明确；无演示数据/多余解释文案。
- **A 腿**：普通用户视角全量截图走查（含空态/加载/错误态）。
- **B 腿**：虚拟联系人视角 & 代发 POV 视角同样检查（仅面板允许专属文案），并截图保存证据。
- **证据命名**：`J28-copy/A/J28-A-01-chat.png`…（按 manifest 清单）；B：`J28-copy/B/J28-B-01-pov.png`；门禁输出 `J28-copy/J28-command.txt`。
- **自动化/门禁**：`qa/check_no_virtual_copy.sh --baseline`（WP-5 交付后默认无参数必须 PASS）；`qa/check_ui_policy.sh`。
- **结果记录**：见总表。

## 7. AI / 设置 / 更新 / 平台（J29–J32）

### J29 AI 设置 BYOK + 智能建议自由卡片
- **对应**：AI BYOK（0.1.3/0.1.7）、智能建议自由卡片（0.1.8 服务端）、主页智能建议卡；VC-01（AI 设置页脚文案修复）。
- **前置**：测试账号；允许使用假 key 验证失败路径（`http://127.0.0.1:1/v1`），真实 key 仅测试环境临时注入且不入证据/仓库；0.1.8 服务端环境验证 cards。
- **操作步骤**：
  1. UI：我的 → AI 设置 → 选择 Provider（OpenAI/Anthropic/DeepSeek/OpenRouter/OpenCode Go/自定义）→ 填 Base URL/模型/Key → 保存 → 「测试」→ 成功/失败提示（`invalid_api_key`/`provider_http_400`/`network_*`）→ 删除配置；检查页脚文案不含「虚拟联系人」（WP-5 修复后）。
  2. UI：主页「智能建议」卡 → 加载/空态/错误/数据态；`cards` 渲染（0.1.8 客户端，HTML 卡片沙箱渲染）与换一批/单卡替换（若客户端接入）；无 key 时明确空态，不造假。
  3. HTTP：`GET/PUT/DELETE /api/v1/me/ai-config`；`POST /api/v1/me/ai-config/test`；`POST /api/v1/ai/suggestions {mode:"default|refresh|replace", replace_card_id, hint}`；无 key 降级 `{status:"ai_not_configured",degraded:true,items:[],cards:[]}`；限流 429 `rate_limited`+`Retry-After`。
- **预期结果**：BYOK 保存/掩码/测试/删除正常，错误语义明确且不泄露 key；建议卡片降级不造假、刷新/替换可用；首页不出现演示数据；AI 设置页无虚拟专属文案。
- **A 腿**：真人从设置到测试到主页建议卡完整走一遍（含失败路径与空态/重试）。
- **B 腿**：虚拟联系人 AI 回复复用同一 BYOK 配置（面板/聊天可见效果）；AI 设置/建议卡无专属文案；代发/POV 视角首页一致；面板内 Run/日志可核对 AI 调用。
- **证据命名**：`J29-ai/A/J29-A-01-ai-settings.png`、`J29-A-02-test-error.png`、`J29-A-03-cards.png`；B：`J29-ai/B/J29-B-01-vc-uses-byok.png`、`J29-B-02-ai-settings-neutral.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §9；`qa/smoke_b_leg.py` §10；`server/tests/ai_suggestions_cards_flow.rs`。
- **结果记录**：见总表。

### J30 设置 / 设备管理 / 账号安全
- **对应**：SET-01/02/03/04/05/08/11；CONV-03/10。
- **前置**：同一账号在两台设备（模拟器 + 第二设备）登录；准备修改密码/注销测试账号。
- **操作步骤**：
  1. UI：我的 → 设置相关（外观/通知/缓存与存储/服务端/AI 设置/关于）；账号安全：设备管理（列表/当前设备/下线其他设备）、修改密码（旧/新/确认）、注销账号（二次确认/冷静期说明）；应用锁/隐私设置（SET-04 交付后）；字体大小/聊天背景/深色启动（SET-05）；存储管理（按会话/类型清理、自动下载）。
  2. HTTP：`GET /me/devices`（SET-01 新契约）、`DELETE /me/devices/{id}`；`PUT /me/password`；`DELETE /me/account`（SET-03）；`GET/PUT/PATCH /me`。
- **预期结果**：设备列表显示当前设备、可下线其他设备并立即踢出；修改密码后其他设备回登录页、旧密码失效；重置密码吊销所有设备/踢下线；注销后无法登录、好友/群显示已注销、虚拟联系人按策略处理；开关/字体/存储清理实际生效；空态/错误提示正确。
- **A 腿**：真人双设备完整走一遍设备管理/改密/注销/存储清理/外观字体。
- **B 腿**：虚拟联系人无登录/设备（不出现在设备列表）；改密/注销不阻断虚拟联系人流程，代发会话随登录态正确失效/恢复；注销真人账号时其虚拟联系人按约定策略处理并在群内产生正确系统消息（无 AI 专属文案）；普通界面无虚拟专属文案。
- **证据命名**：`J30-settings/A/J30-A-01-devices.png`、`J30-A-02-password-change.png`、`J30-A-03-logout-other.png`；B：`J30-settings/B/J30-B-01-vc-not-in-devices.png`、`J30-B-02-account-delete-vc-policy.png`。
- **自动化/门禁**：手工 + WP-1/3 测试；`qa/smoke_a_leg.py` §3/§11 越权探针。
- **结果记录**：见总表。

### J31 软件内更新 / 最新版
- **对应**：0.1.5 服务端 `/app/latest` + 0.1.6 客户端软件内更新（SHA-256 / 安装权限）；最新版机制。
- **前置**：dev/staging 已发布 `APP_RELEASES_DIR` 下的 `ZakChat-latest.apk + latest.json`（或返回 404 验证未发布）；测试设备允许安装未知来源应用；当前安装旧版 APK。
- **操作步骤**：
  1. UI：我的 → 关于 ZakChat → 检查更新 → 有新版本提示/下载进度 → 校验 SHA-256 → 拉起安装权限（`REQUEST_INSTALL_PACKAGES`）→ 安装；已是最新提示「已是最新版本」；失败提示可重试。
  2. HTTP：`GET /api/v1/app/latest`（匿名，200 返回 `versionName/versionCode/apk_url/sha256/size/notes/published_at`，`Cache-Control: public, max-age=300`，ETag/304；未发布 404，元数据不一致 500）；`HEAD` APK 支持。
- **预期结果**：检查更新/下载/校验/安装链路可用；版本比较正确（versionCode/versionName）；未发布 404 有友好提示；下载中可取消/失败重试；不自动安装未校验包。
- **A 腿**：真人从旧版完整走一遍检查更新→下载→校验→安装→重启显示新版本；已最新提示正确。
- **B 腿**：更新检查不依赖登录态，虚拟联系人/代发会话不受影响；更新后虚拟联系人列表/会话/代发历史完整、无专属文案；面板入口仍可达。
- **证据命名**：`J31-update/A/J31-A-01-about-update.png`、`J31-A-02-download-progress.png`、`J31-A-03-install-prompt.png`；B：`J31-update/B/J31-B-01-vc-after-update.png`。
- **自动化/门禁**：`qa/smoke_a_leg.py` §10；服务端 `app_release_flow.rs`。
- **结果记录**：见总表。

### J32 平板 / 无障碍 / 主题
- **对应**：SET-05/07/08；默认液态玻璃；mochi 100% 门禁。
- **前置**：平板/横屏模拟器或真机（≥600dp/840dp）；开启 TalkBack；深/浅色切换。
- **操作步骤**：
  1. UI：旋转/分屏/宽屏查看 `MochiTabScaffold` 自动 NavigationRail 与 `MochiListDetailScaffold` 双栏；深色/浅色/iOS 配色/种子色/液态玻璃（真机）切换；TalkBack 走查登录→消息→聊天→发图→朋友圈→资料→设置；检查 44dp 触控区/朗读顺序/新消息播报。
  2. adb：`adb shell settings put secure enabled_accessibility_services ...`（按环境）；截图宽屏/深色/浅色/TalkBack 焦点；录屏动效。
- **预期结果**：宽屏双栏/导航栏无溢出、旋转不丢状态；深/浅色与液态玻璃与官方 demo 一致（模拟器 SwiftShader 回退日志）；TalkBack 完整走通、图标/头像/开关/按钮有朗读、虚拟页/代发会话无 AI 专属提示；无截断/重叠；`./gradlew :app:lint` 0 error。
- **A 腿**：真人模式走查普通账号全流程在平板/深色/TalkBack 下的表现。
- **B 腿**：虚拟联系人列表/资料/会话/控制面板/代发会话同在宽屏/深色/TalkBack 下验证；面板允许专属文案，普通界面无专属词；无布局溢出/缺失朗读。
- **证据命名**：`J32-platform/A/J32-A-01-tablet-split.png`、`J32-A-02-dark-theme.png`、`J32-A-03-talkback.png`；B：`J32-platform/B/J32-B-01-vc-tablet.png`、`J32-B-02-pov-talkback.png`。
- **自动化/门禁**：`./gradlew :app:lint`、`qa/check_ui_policy.sh`；手工对照官方 demo 并排截图。
- **结果记录**：见总表。

## 8. 范围边界（J33）

### J33 不做项无入口（语音/视频/二维码/红包等）
- **对应**：MSG-12/13/14/16、REL-11/12、GRP-07、MOM-07/08、SET-06/09/10、ECO-01..05（P2 / owner 待决）。
- **前置**：最新 APK；全页面可进入。
- **操作步骤**：
  1. 人工检查聊天输入栏/附件 tray/长按菜单/添加好友/资料页/朋友圈发布/群设置/设置页：不存在语音录制按钮、视频入口、扫码/二维码、红包/转账/位置/名片/小程序/机器人、群工具空壳、青少年模式/多语言/深链入口等（除非 owner 已批准 OD-03/04/05/12/14 并另立 spec 交付）。
  2. 静态：grep `RECORD_AUDIO` 权限/未用入口/空壳页面（`AndroidManifest.xml` 残留权限记录在案）；截图对照 [screenshot-manifest.md](screenshot-manifest.md) J33 清单。
- **预期结果**：无入口、无死权限、无半成品残留；无空壳页可点；如 owner 批后新增，另立旅程按 A/B 验收。
- **A 腿**：普通账号全页面确认无入口/无崩溃。
- **B 腿**：虚拟联系人会话/群/面板同样无未批准入口；代发/POV 无残留；无专属文案。
- **证据命名**：`J33-out-of-scope/A/J33-A-01-composer-tray.png`、`J33-A-02-group-settings.png`、`J33-A-03-settings.png`；B：`J33-out-of-scope/B/J33-B-01-pov-composer.png`。
- **自动化/门禁**：手工 + grep（`qa/check_ui_policy.sh`）。
- **结果记录**：见总表。

---

## 附：执行顺序建议（每轮 WP 交付）

1. 先跑静态门禁：`./qa/check_ui_policy.sh`、`qa/check_no_virtual_copy.sh --baseline`、`python3 qa/check_doc_drift.py`。
2. 跑 HTTP 探针：`QA_BASE_URL=<dev/staging> python3 qa/smoke_a_leg.py`、`python3 qa/smoke_b_leg.py`；交付 Gate 加 `--strict`。
3. 按受影响的 J 旅程做人工 A/B 走查（先 A 后 B，同一环境连续完成；证据按 `evidence-naming.md` 归档）。
4. 填 `record-template.md` + 对应 `wp/wp-*.md` 行 + 总表；缺陷单写清复现与责任 WP；把 commit/截图/报告路径回传 Chief。
5. 证据不入库（`qa/evidence/` 已在 `qa/.gitignore`）；只提交脚本、清单与文档。
