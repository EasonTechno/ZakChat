# 截图 / 录屏必拍清单（按旅程与腿）

> 配套：[README.md](README.md)、[journeys.md](journeys.md)、[evidence-naming.md](evidence-naming.md)、`qa/screenshot-checklist.md`（精简勾选版）
> 命名：`Jxx-<slug>/<A|B>/Jxx-<A|B>-<NN>-<描述>.png`（或 `.mp4`）；证据放 `qa/evidence/<run-id>/`，**不提交入库**。
> 每张截图须满足：真实数据（无演示数据）、空态/加载/错误/数据态按触发点覆盖；含虚拟联系人内容时普通界面不得出现「虚拟联系人/AI/自动回复/代发/机器人」文案/徽标/样式（面板/创建/口令/POV 页允许）。所有截图需脱敏（无 token/密码/真实邮箱/手机号）。

## 通用必拍（所有 UI 旅程共享）

| # | 内容 | 文件名示例 | 说明 |
|---|---|---|---|
| G1 | 底部 4 Tab 主壳（主页/消息/朋友圈/我的） | `J0x-shell/A/J0x-A-01-main-tabs.png` | 证明底部 Tab 顺序、无独立通讯录 Tab |
| G2 | 空态截图（每页至少一张） | `J0x-*/A/J0x-A-02-empty.png` | 新账号/空列表，无演示数据 |
| G3 | 加载/错误/重试（至少一个页面） | `J0x-*/A/J0x-A-03-error-retry.png` | 断网/错 key/服务端不可用 |
| G4 | mochi 官方 demo 并排对照 | `J0x-*/A/J0x-A-04-demo-compare.png` | 左官方/右 ZakChat 或录屏对照 |
| G5 | 面板外无虚拟专属文案（普通路径切图） | `J28-copy/A/J28-A-01..12-*.png` | 见 J28 专项清单 |

## 逐旅程清单（A 腿 / B 腿）

### J01 注册 / 邮箱验证码 / 登录
- [ ] A：登录页 `J01-auth/A/J01-A-01-login.png`
- [ ] A：注册 + 验证码/冷却 `J01-auth/A/J01-A-02-register.png`、`J01-A-03-code-countdown.png`（如 MAIL_ENABLED）
- [ ] A：登录后主页/恢复会话 `J01-auth/A/J01-A-04-home-after-login.png`
- [ ] B：虚拟账号登录被拒/或等价请求日志 `J01-auth/B/J01-B-01-virtual-login-403.png`（文案中性）
- [ ] 对照：输入页/按钮 loading 与官方 `TextInputPage`/`LoadingButtonDemo` 并排

### J02 找回密码 / 登出
- [ ] A：忘记密码 Sheet `J02-auth/A/J02-A-01-forgot-sheet.png`
- [ ] A：重置成功/错误提示 `J02-auth/A/J02-A-02-reset-ok.png`
- [ ] A：退出登录确认 `J02-auth/A/J02-A-03-logout-confirm.png`
- [ ] B：登录页/重置流程无虚拟专属文案 `J02-auth/B/J02-B-01-auth-no-vc-copy.png`

### J03 资料 + 头像 + 我的
- [ ] A：我的页（头像/ZakID/邮箱/设置入口）`J03-profile/A/J03-A-01-me.png`
- [ ] A：编辑资料 + Photo Picker `J03-profile/A/J03-A-02-edit.png`
- [ ] A：保存后头像更新（重进/多端）`J03-profile/A/J03-A-03-me-saved.png`
- [ ] B：虚拟联系人资料页（与普通好友一致）`J03-profile/B/J03-B-01-virtual-profile.png`
- [ ] 失败态：头像加载失败重试（0.1.7 403 恢复提示）`J03-profile/A/J03-A-04-avatar-retry.png`（如可复现）

### J04 添加好友 / 申请审批
- [ ] A：添加好友 Sheet `J04-friends/A/J04-A-01-add-friend-sheet.png`
- [ ] A：收到申请/新的朋友 `J04-friends/A/J04-A-02-request-received.png`
- [ ] A：接受后联系人/会话出现 `J04-friends/A/J04-A-03-accepted.png`
- [ ] B：B 申请虚拟联系人 pending `J04-friends/B/J04-B-01-vc-request-pending.png`
- [ ] B：auto_accept_friends 自动通过 `J04-friends/B/J04-B-02-auto-accepted.png`
- [ ] B：POV 以虚拟联系人发申请 `J04-friends/B/J04-B-03-pov-request.png`

### J05 资料页 / 备注 / 删除
- [ ] A：好友资料页 `J05-profile-ops/A/J05-A-01-profile.png`
- [ ] A：备注编辑/生效（若 REL-01 已交付）`J05-profile-ops/A/J05-A-02-remark.png`
- [ ] A：删除好友确认 `J05-profile-ops/A/J05-A-03-delete-confirm.png`
- [ ] A：黑名单管理（若 REL-03 已交付）`J05-profile-ops/A/J05-A-04-blocklist.png`
- [ ] B：虚拟联系人资料页无专属标签 `J05-profile-ops/B/J05-B-01-vc-profile-no-label.png`
- [ ] B：对虚拟联系人设备注/拉黑 `J05-profile-ops/B/J05-B-02-vc-remark-block.png`

### J06 联系人列表（搜索 / 分组 / 星标）
- [ ] A：联系人列表 + 字母索引 `J06-contacts/A/J06-A-01-list.png`
- [ ] A：搜索过滤结果 `J06-contacts/A/J06-A-02-search.png`
- [ ] A：分组/星标（若 REL-02 交付）`J06-contacts/A/J06-A-03-groups-star.png`
- [ ] B：虚拟联系人在同列表同分组（无标签）`J06-contacts/B/J06-B-01-vc-in-list.png`

### J07 文本 / 撤回 / 删除 / 引用
- [ ] A：发送文本 + 状态 `J07-text/A/J07-A-01-send-text.png`
- [ ] A：引用回复 `J07-text/A/J07-A-02-reply.png`
- [ ] A：撤回窗口外提示/失败 `J07-text/A/J07-A-03-recall-failed-hint.png`
- [ ] A：删除确认 `J07-text/A/J07-A-04-delete-confirm.png`
- [ ] A：撤回/删除墓碑 `J07-text/A/J07-A-05-recall-tombstone.png`
- [ ] B：虚拟联系人 AI 回复气泡（无 AI 标签）`J07-text/B/J07-B-01-vc-reply.png`
- [ ] B：owner 撤回代发/AI 消息（不限时）`J07-text/B/J07-B-02-vc-owner-recall.png`

### J08 图片 / 多图
- [ ] A：单图发送/接收气泡 `J08-images/A/J08-A-01-send-image.png`
- [ ] A：Lightbox 放大/页码 `J08-images/A/J08-A-02-lightbox.png`
- [ ] A：9 宫格/多图叠放 `J08-images/A/J08-A-03-multi-grid.png`
- [ ] A：长按保存/转发菜单 `J08-images/A/J08-A-04-longpress-save.png`
- [ ] B：虚拟联系人图片消息（同普通）`J08-images/B/J08-B-01-vc-image.png`
- [ ] B：AI 回复图片（VC-04 / 0.1.8）`J08-images/B/J08-B-02-ai-image-reply.png`（交付后）

### J09 文件
- [ ] A：文件气泡（名称/大小）`J09-files/A/J09-A-01-file-bubble.png`
- [ ] A：点击下载进度 `J09-files/A/J09-A-02-download-progress.png`
- [ ] A：系统打开方式/保存 `J09-files/A/J09-A-03-open-with.png`
- [ ] B：虚拟联系人/代发文件气泡 `J09-files/B/J09-B-01-vc-file.png`
- [ ] B：AI 文件回复可下载（0.1.8 + VC-04）`J09-files/B/J09-B-02-ai-file-reply.png`

### J10 分页 / 搜索
- [ ] A：向上加载更多 `J10-history/A/J10-A-01-load-more.png`
- [ ] A：日期跳转 `J10-history/A/J10-A-02-date-jump.png`
- [ ] A：会话内搜索命中高亮 `J10-history/A/J10-A-03-search-hit.png`
- [ ] A：全局搜索（消息页）`J10-history/A/J10-A-04-global-search.png`
- [ ] B：虚拟联系人/代发历史搜索无 AI 标签 `J10-history/B/J10-B-01-vc-search.png`
- [ ] B：POV 会话历史分页 `J10-history/B/J10-B-02-pov-history.png`

### J11 多选转发 / 合并转发
- [ ] A：多选态 + 顶栏计数 `J11-forward/A/J11-A-01-multiselect.png`
- [ ] A：多目标选择 `J11-forward/A/J11-A-02-targets.png`
- [ ] A：合并记录卡片与查看器 `J11-forward/A/J11-A-03-record-card.png`
- [ ] B：虚拟联系人代发消息被转发（无 AI 标识）`J11-forward/B/J11-B-01-vc-forwarded.png`

### J12 长按菜单 / 链接
- [ ] A：文本/图片/文件长按菜单 `J12-menu/A/J12-A-01-text-menu.png`、`J12-A-02-image-menu.png`
- [ ] A：链接卡片/内置浏览器打开 `J12-menu/A/J12-A-03-link-open.png`
- [ ] A：消息详情（若 MSG-07 交付）`J12-menu/A/J12-A-04-message-detail.png`
- [ ] B：虚拟联系人消息菜单一致 `J12-menu/B/J12-B-01-vc-menu.png`

### J13 通知 / 离线 / 免打扰
- [ ] A：系统通知栏（普通/群）`J13-notify/A/J13-A-01-notification.png`
- [ ] A：点击通知进入会话 `J13-notify/A/J13-A-02-tap-open-chat.png`
- [ ] A：静音/免打扰无通知 `J13-notify/A/J13-A-03-muted-no-notify.png`
- [ ] A：断网/离线横幅与恢复 `J13-notify/A/J13-A-04-offline-banner.png`
- [ ] B：虚拟联系人 AI 回复通知（中性文案）`J13-notify/B/J13-B-01-vc-notify-neutral.png`
- [ ] B：代发消息通知 `J13-notify/B/J13-B-02-impersonate-notify.png`

### J14 建群 / 拉人 / 公告 / 转让 / 解散
- [ ] A：发起群聊选人 `J14-groups/A/J14-A-01-create.png`
- [ ] A：群设置/公告 `J14-groups/A/J14-A-02-announcement.png`
- [ ] A：成员列表/转让/解散确认 `J14-groups/A/J14-A-03-dissolve.png`
- [ ] A：群系统消息 `J14-groups/A/J14-A-04-system-msg.png`
- [ ] B：含虚拟联系人的群（成员无标签）`J14-groups/B/J14-B-01-group-with-vc.png`
- [ ] B：虚拟联系人相关系统消息（中性）`J14-groups/B/J14-B-02-vc-system-msg.png`

### J15 @ / @全体 / 群昵称 / 群头像
- [ ] A：@ 候选/提及芯片 `J15-group-meta/A/J15-A-01-mention.png`
- [ ] A：@全体（权限）`J15-group-meta/A/J15-A-02-mention-all.png`
- [ ] A：群昵称编辑/展示 `J15-group-meta/A/J15-A-03-group-nickname.png`
- [ ] A：群头像设置/展示 `J15-group-meta/A/J15-A-04-group-avatar.png`
- [ ] B：虚拟联系人被 @ 触发/群昵称一致 `J15-group-meta/B/J15-B-01-vc-mention.png`、`J15-B-02-vc-group-nickname.png`

### J16 禁言
- [ ] A：禁言时长选择 `J16-mute/A/J16-A-01-mute-dialog.png`
- [ ] A：被禁言输入禁用/提示 `J16-mute/A/J16-A-02-muted-send-disabled.png`
- [ ] A：解除禁言恢复 `J16-mute/A/J16-A-03-unmuted.png`
- [ ] A：全员禁言开关 `J16-mute/A/J16-A-04-mute-all.png`
- [ ] B：虚拟联系人被禁言/代发拦截提示 `J16-mute/B/J16-B-01-vc-muted-impersonate.png`
- [ ] B：禁言后 AI 停止回复 `J16-mute/B/J16-B-02-vc-ai-stopped.png`

### J17 群成员 / 系统消息
- [ ] A：成员列表/筛选 `J17-members/A/J17-A-01-members.png`
- [ ] A：各类系统消息历史 `J17-members/A/J17-A-02-system-msgs.png`
- [ ] A：设管理员/移除/转让 `J17-members/A/J17-A-03-transfer.png`
- [ ] B：虚拟成员行无 AI 标签 `J17-members/B/J17-B-01-vc-member-row.png`
- [ ] B：虚拟注销/移出系统消息 `J17-members/B/J17-B-02-vc-system-msg.png`

### J18 朋友圈发布 / 图片 / 可见范围 / 草稿
- [ ] A：发布页（正文/图片/可见范围）`J18-moments/A/J18-A-01-compose.png`
- [ ] A：全宽封面设置 `J18-moments/A/J18-A-02-cover.png`
- [ ] A：可见范围矩阵（B/C 视角）`J18-moments/A/J18-A-03-visibility.png`
- [ ] A：草稿恢复 `J18-moments/A/J18-A-04-draft-restore.png`
- [ ] A：删除确认 `J18-moments/A/J18-A-05-delete-confirm.png`
- [ ] B：虚拟联系人好友可见性校验 `J18-moments/B/J18-B-01-vc-visibility.png`

### J19 点赞 / 评论 / 删除权限
- [ ] A：乐观点赞/取消 `J19-interactions/A/J19-A-01-like-optimistic.png`
- [ ] A：点赞列表 `J19-interactions/A/J19-A-02-like-list.png`
- [ ] A：评论/回复层级 `J19-interactions/A/J19-A-03-comments.png`
- [ ] A：非作者无删除入口/403 `J19-interactions/A/J19-A-04-comment-delete-perm.png`
- [ ] B：虚拟联系人点赞/评论（头像同普通）`J19-interactions/B/J19-B-01-vc-like-comment.png`

### J20 转发卡片 / 分页 / 他人主页
- [ ] A：动态分享卡片（会话/群）`J20-moment-extra/A/J20-A-01-share-card.png`
- [ ] A：feed 分页 `J20-moment-extra/A/J20-A-02-feed-paging.png`
- [ ] A：他人主页/我的动态筛选 `J20-moment-extra/A/J20-A-03-user-moments.png`
- [ ] B：虚拟联系人动态/主页无 AI 样式 `J20-moment-extra/B/J20-B-01-vc-moments.png`

### J21 输入 `virtual` 创建虚拟联系人
- [ ] A：添加好友输入 `virtual` `J21-vc-create/A/J21-A-01-add-friend-virtual.png`
- [ ] A：新建联系人向导（头像/昵称/简介/4 位口令）`J21-vc-create/A/J21-A-02-create-wizard.png`
- [ ] A：创建成功资料页/联系人（无标签）`J21-vc-create/A/J21-A-03-created-profile.png`
- [ ] B：其他账号/普通入口看不到虚拟专属文案 `J21-vc-create/B/J21-B-01-no-virtual-entry-other.png`
- [ ] 录屏（可选）：创建全流程 `J21-vc-create/A/J21-A-04-create-rec.mp4`

### J22 虚拟联系人好友申请审批 / POV 申请
- [ ] A：B 发申请 `J22-vc-friend/A/J22-A-01-friend-request.png`
- [ ] A：接受后直达会话 `J22-vc-friend/A/J22-A-02-accepted-chat.png`
- [ ] B：面板「好友」Tab 审批队列 `J22-vc-friend/B/J22-B-01-panel-approve.png`
- [ ] B：POV 发起好友申请 `J22-vc-friend/B/J22-B-02-pov-request.png`
- [ ] B：非 owner 403 `J22-vc-friend/B/J22-B-03-forbidden-403.png`（或日志）

### J23 资料页五连击头像 + 口令 + 控制面板
- [ ] A：资料页头像（点击前）`J23-vc-panel/A/J23-A-01-profile-avatar-tap.png`
- [ ] A：全屏口令验证页 `J23-vc-panel/A/J23-A-02-unlock-screen.png`
- [ ] A：口令错误提示 `J23-vc-panel/A/J23-A-03-unlock-error.png`
- [ ] A：控制面板 7 Tab（策略/人格/代发/好友/记忆/日志/沙箱）逐 Tab 各一张 `J23-vc-panel/A/J23-A-04-panel-policy.png`…`J23-A-10-panel-sandbox.png`
- [ ] B：非 owner 资料页无入口 `J23-vc-panel/B/J23-B-01-nonowner-no-entry.png`
- [ ] B：POV 视角/代发横幅 `J23-vc-panel/B/J23-B-02-pov-view.png`
- [ ] 录屏：五连击 → 口令 → 面板 `J23-vc-panel/A/J23-A-11-unlock-panel-rec.mp4`

### J24 单聊代发文字 / 图片 / 文件
- [ ] A：普通用户发送文字/图片/文件基线 `J24-vc-impersonate/A/J24-A-01-user-text-image-file.png`
- [ ] B：POV 代发文字 `J24-vc-impersonate/B/J24-B-01-imp-text.png`
- [ ] B：代发图片（接收方气泡与普通一致）`J24-vc-impersonate/B/J24-B-02-imp-image.png`
- [ ] B：代发文件 + 下载 `J24-vc-impersonate/B/J24-B-03-imp-file-download.png`
- [ ] B：重启/多端一致 `J24-vc-impersonate/B/J24-B-04-pov-relaunch.png`

### J25 群聊代发（文字 / 图片 / 文件）
- [ ] A：普通成员群内发送三类基线 `J25-vc-group/A/J25-A-01-group-user-send.png`
- [ ] B：群代发文字 `J25-vc-group/B/J25-B-01-imp-group-text.png`
- [ ] B：群代发图片/文件 + 成员下载 `J25-vc-group/B/J25-B-02-imp-group-image-file.png`
- [ ] B：代发横幅 + 退出 POV `J25-vc-group/B/J25-B-03-group-banner-exit.png`
- [ ] B：创建者不在群 403 `J25-vc-group/B/J25-B-04-owner-not-in-group-403.png`（或日志）

### J26 AI 回复（含图片/文件）/ 人格 / 记忆来源
- [ ] A：普通聊天基线 `J26-vc-ai/A/J26-A-01-user-chat.png`
- [ ] B：虚拟联系人 AI 文本回复（无 AI 标签）`J26-vc-ai/B/J26-B-01-ai-reply.png`
- [ ] B：AI 回复图片（0.1.8 + VC-04）`J26-vc-ai/B/J26-B-02-ai-image.png`
- [ ] B：AI 回复文件（0.1.8 + VC-04）`J26-vc-ai/B/J26-B-03-ai-file.png`
- [ ] B：记忆来源标签/筛选（manual/impersonation/ai）`J26-vc-ai/B/J26-B-04-memory-sources.png`
- [ ] B：七维人格/蒸馏历史 `J26-vc-ai/B/J26-B-05-persona-dims.png`
- [ ] B：Run 日志/事件筛选 `J26-vc-ai/B/J26-B-06-run-log.png`
- [ ] B：无 BYOK 降级/错误 `J26-vc-ai/B/J26-B-07-ai-error.png`

### J27 沙箱 / 工作区（双手）
- [ ] A：普通账号无沙箱入口 `J27-sandbox/A/J27-A-01-no-sandbox-entry.png`
- [ ] B：沙箱状态/启停/重启 `J27-sandbox/B/J27-B-01-sandbox-status.png`
- [ ] B：exec 输出/exit code `J27-sandbox/B/J27-B-02-exec-output.png`
- [ ] B：工作区列表/配额/下载/软删 `J27-sandbox/B/J27-B-03-workspace-list.png`
- [ ] B：AI `workspace_send_file` 发文件消息 `J27-sandbox/B/J27-B-04-ai-workspace-file.png`

### J28 去虚拟文案走查（全量截图）
- [ ] A：登录/注册 `J28-copy/A/J28-A-01-login.png`
- [ ] A：主页/主页卡片 `J28-copy/A/J28-A-02-home.png`
- [ ] A：消息聊天列表 `J28-copy/A/J28-A-03-chats.png`
- [ ] A：消息联系人列表 `J28-copy/A/J28-A-04-contacts.png`
- [ ] A：与普通好友聊天页 `J28-copy/A/J28-A-05-chat-direct.png`
- [ ] A：与虚拟联系人聊天页（应无差异/无标签）`J28-copy/A/J28-A-06-chat-vc.png`
- [ ] A：群聊/群成员/群设置 `J28-copy/A/J28-A-07-group.png`
- [ ] A：朋友圈 `J28-copy/A/J28-A-08-moments.png`
- [ ] A：普通好友资料页/虚拟联系人资料页（无标签/无面板按钮）`J28-copy/A/J28-A-09-profile.png`、`J28-A-10-vc-profile.png`
- [ ] A：设置/通知/AI 设置/关于 `J28-copy/A/J28-A-11-settings.png`、`J28-A-12-ai-settings.png`
- [ ] A：通知栏（AI/代发消息通知中性）`J28-copy/A/J28-A-13-notification.png`
- [ ] B：POV 代发视角（仅此允许专属横幅）`J28-copy/B/J28-B-01-pov.png`
- [ ] B：控制面板/口令/创建向导（允许专属文案清单）`J28-copy/B/J28-B-02-panel.png`
- [ ] 命令输出：`J28-copy/J28-command.txt`（`check_no_virtual_copy.sh` 输出）

### J29 AI 设置 BYOK + 智能建议自由卡片
- [ ] A：AI 设置（Provider/Base URL/模型/Key 掩码）`J29-ai/A/J29-A-01-ai-settings.png`
- [ ] A：测试失败错误提示 `J29-ai/A/J29-A-02-test-error.png`
- [ ] A：测试成功/已配置 `J29-ai/A/J29-A-03-test-ok.png`
- [ ] A：主页智能建议卡（cards/items 空态与数据态）`J29-ai/A/J29-A-04-suggestions-card.png`
- [ ] A：无 key 降级（不造假）`J29-ai/A/J29-A-05-degraded.png`
- [ ] B：AI 设置页脚中性文案 `J29-ai/B/J29-B-01-ai-settings-neutral.png`
- [ ] B：虚拟联系人复用同一 BYOK 回复 `J29-ai/B/J29-B-02-vc-uses-byok.png`

### J30 设置 / 设备管理 / 账号安全
- [ ] A：设备管理列表 `J30-settings/A/J30-A-01-devices.png`
- [ ] A：修改密码 `J30-settings/A/J30-A-02-password-change.png`
- [ ] A：下线其他设备/被踢出 `J30-settings/A/J30-A-03-logout-other.png`
- [ ] A：注销账号确认 `J30-settings/A/J30-A-04-account-delete.png`
- [ ] A：存储清理/自动下载 `J30-settings/A/J30-A-05-storage.png`
- [ ] B：虚拟联系人不在设备列表 `J30-settings/B/J30-B-01-vc-not-in-devices.png`
- [ ] B：注销/改密后虚拟联系人策略表现 `J30-settings/B/J30-B-02-account-delete-vc-policy.png`

### J31 软件内更新 / 最新版
- [ ] A：关于页检查更新 `J31-update/A/J31-A-01-about-update.png`
- [ ] A：发现新版本/更新日志 `J31-update/A/J31-A-02-update-available.png`
- [ ] A：下载进度 `J31-update/A/J31-A-03-download-progress.png`
- [ ] A：安装权限弹窗/安装完成重启 `J31-update/A/J31-A-04-install-prompt.png`
- [ ] A：已是最新提示 `J31-update/A/J31-A-05-up-to-date.png`
- [ ] B：更新后虚拟联系人/代发历史完整 `J31-update/B/J31-B-01-vc-after-update.png`

### J32 平板 / 无障碍 / 主题
- [ ] A：宽屏双栏/NavigationRail `J32-platform/A/J32-A-01-tablet-split.png`（`*-landscape.png`）
- [ ] A：深色/浅色/iOS 配色/液态玻璃 `J32-platform/A/J32-A-02-dark-theme.png`
- [ ] A：TalkBack 焦点/朗读 `J32-platform/A/J32-A-03-talkback.png`
- [ ] A：字号/聊天背景（若 SET-05 交付）`J32-platform/A/J32-A-04-font-bg.png`
- [ ] B：虚拟联系人会话/面板宽屏 `J32-platform/B/J32-B-01-vc-tablet.png`
- [ ] B：POV 会话 TalkBack 无专属词 `J32-platform/B/J32-B-02-pov-talkback.png`

### J33 不做项无入口
- [ ] A：聊天输入栏/附件 tray（无语音/视频入口）`J33-out-of-scope/A/J33-A-01-composer-tray.png`
- [ ] A：群设置/群工具（无空壳入口）`J33-out-of-scope/A/J33-A-02-group-settings.png`
- [ ] A：设置页（无青少年/多语言/深链等空壳）`J33-out-of-scope/A/J33-A-03-settings.png`
- [ ] A：添加好友/资料页（无二维码/扫一扫/红包/位置）`J33-out-of-scope/A/J33-A-04-add-friend.png`
- [ ] B：POV 代发输入栏（无未批准入口/残留）`J33-out-of-scope/B/J33-B-01-pov-composer.png`

## 必拍录屏（除各旅程标注外）

| 场景 | 文件名示例 | 时长/内容 |
|---|---|---|
| 主页卡堆手势/展开/重排 | `J0x-home/A/…-home-deck-rec.mp4` | 15–30s：划卡轮转、展开五卡、排序 |
| 消息页 右上角 聊天/联系人切换 | `J04-friends/A/…-messages-switch-rec.mp4` | 10s：切换保留滚动/搜索 |
| 聊天发送/长按/撤回动效 | `J07-text/A/…-chat-menu-rec.mp4` | 15s，对照官方 `ComposerBarPage` |
| 控制面板 Tab 与抽屉/Sheet | `J23-vc-panel/A/…-panel-rec.mp4` | 20s |
| 代发 POV 进入/发送/退出 | `J25-vc-group/B/…-pov-rec.mp4` | 30s |
| 朋友圈发布/点赞/评论 Sheet | `J18-moments/A/…-moments-rec.mp4` | 20s，对照官方 `EditableGridPage`/`ShareSheetPage` |

> 完整勾选版可直接使用 `qa/screenshot-checklist.md`（与本文清单一一对应）。
