# ZakChat 截图 / 录屏勾选清单（QA 执行版）

> 与 `docs/walkthrough/screenshot-manifest.md` 一一对应；执行时复制/勾选。证据目录：`qa/evidence/<run-id>/`（不入库）；命名：`<旅程目录>/<A|B>/<Jxx>-<A|B>-<NN>-<描述>.<png|mp4|xml>`（见 `docs/walkthrough/evidence-naming.md`）。
> 公共要求：脱敏（无 token/密码/真实邮箱/手机号）；真实数据/空态（无演示数据）；普通界面无虚拟专属文案（面板/创建/口令/POV 除外）；UI 截图需含完整顶栏/状态；录屏 ≤60s。

## 0. 环境与门禁（先做）

- [ ] `./qa/ui_walkthrough.sh env` 生成 `env.md`（记录 run-id/设备/Android/版本/base_url host，不含密钥）
- [ ] `./qa/check_ui_policy.sh` 输出存档 `qa/evidence/<run-id>/gates/ui-policy.txt`
- [ ] `./qa/check_no_virtual_copy.sh --baseline` 输出存档 `gates/no-virtual-copy.txt`（WP-5 交付后改为无参数 PASS）
- [ ] `python3 qa/check_doc_drift.py` 输出存档 `gates/doc-drift.txt`
- [ ] `QA_BASE_URL=... python3 qa/smoke_a_leg.py` 输出 `api/smoke-a-leg.log`
- [ ] `QA_BASE_URL=... python3 qa/smoke_b_leg.py` 输出 `api/smoke-b-leg.log`

## 1. 账号与资料（J01–J03）

- [ ] J01-A 登录页 `J01-auth/A/J01-A-01-login.png`
- [ ] J01-A 注册+验证码/冷却 `J01-auth/A/J01-A-02-register.png`
- [ ] J01-A 登录后主页/恢复会话 `J01-auth/A/J01-A-03-home-after-login.png`
- [ ] J01-B 虚拟账号登录 403/中性文案 `J01-auth/B/J01-B-01-virtual-login-403.png`（或 log）
- [ ] J02-A 忘记密码 Sheet `J02-auth/A/J02-A-01-forgot-sheet.png`
- [ ] J02-A 重置成功 `J02-auth/A/J02-A-02-reset-ok.png`（如环境发信）
- [ ] J02-A 退出登录确认 `J02-auth/A/J02-A-03-logout-confirm.png`
- [ ] J02-B 认证页无虚拟文案 `J02-auth/B/J02-B-01-auth-no-vc-copy.png`
- [ ] J03-A 我的页 `J03-profile/A/J03-A-01-me.png`
- [ ] J03-A 编辑资料+头像 `J03-profile/A/J03-A-02-edit.png`
- [ ] J03-A 保存后/多端头像 `J03-profile/A/J03-A-03-me-saved.png`
- [ ] J03-A 头像失败重试（如可复现）`J03-profile/A/J03-A-04-avatar-retry.png`
- [ ] J03-B 虚拟联系人资料页 `J03-profile/B/J03-B-01-virtual-profile.png`

## 2. 关系链（J04–J06）

- [ ] J04-A 添加好友 Sheet `J04-friends/A/J04-A-01-add-friend-sheet.png`
- [ ] J04-A 新的朋友/申请收到 `J04-friends/A/J04-A-02-request-received.png`
- [ ] J04-A 接受后联系人/会话 `J04-friends/A/J04-A-03-accepted.png`
- [ ] J04-B 虚拟联系人 pending `J04-friends/B/J04-B-01-vc-request-pending.png`
- [ ] J04-B 自动通过 `J04-friends/B/J04-B-02-auto-accepted.png`
- [ ] J04-B POV 发起申请 `J04-friends/B/J04-B-03-pov-request.png`
- [ ] J05-A 好友资料页 `J05-profile-ops/A/J05-A-01-profile.png`
- [ ] J05-A 备注（REL-01 后）`J05-profile-ops/A/J05-A-02-remark.png`
- [ ] J05-A 删除确认 `J05-profile-ops/A/J05-A-03-delete-confirm.png`
- [ ] J05-A 黑名单（REL-03 后）`J05-profile-ops/A/J05-A-04-blocklist.png`
- [ ] J05-B 虚拟联系人资料无标签 `J05-profile-ops/B/J05-B-01-vc-profile-no-label.png`
- [ ] J05-B 虚拟联系人备注/拉黑 `J05-profile-ops/B/J05-B-02-vc-remark-block.png`
- [ ] J06-A 联系人列表+索引 `J06-contacts/A/J06-A-01-list.png`
- [ ] J06-A 搜索 `J06-contacts/A/J06-A-02-search.png`
- [ ] J06-A 分组/星标（REL-02 后）`J06-contacts/A/J06-A-03-groups-star.png`
- [ ] J06-B 列表内虚拟联系人（无差异）`J06-contacts/B/J06-B-01-vc-in-list.png`

## 3. 私聊与消息（J07–J13）

- [ ] J07-A 发送文本 `J07-text/A/J07-A-01-send-text.png`
- [ ] J07-A 引用回复 `J07-text/A/J07-A-02-reply.png`
- [ ] J07-A 撤回超时/失败提示 `J07-text/A/J07-A-03-recall-failed-hint.png`
- [ ] J07-A 删除确认 `J07-text/A/J07-A-04-delete-confirm.png`
- [ ] J07-A 撤回/删除墓碑 `J07-text/A/J07-A-05-recall-tombstone.png`
- [ ] J07-B 虚拟联系人 AI 回复（无标签）`J07-text/B/J07-B-01-vc-reply.png`
- [ ] J07-B owner 撤回 AI/代发（不限时）`J07-text/B/J07-B-02-vc-owner-recall.png`
- [ ] J08-A 单图收发 `J08-images/A/J08-A-01-send-image.png`
- [ ] J08-A Lightbox `J08-images/A/J08-A-02-lightbox.png`
- [ ] J08-A 多图宫格/叠放 `J08-images/A/J08-A-03-multi-grid.png`
- [ ] J08-A 长按保存/转发 `J08-images/A/J08-A-04-longpress-save.png`
- [ ] J08-B 虚拟联系人图片 `J08-images/B/J08-B-01-vc-image.png`
- [ ] J08-B AI 图片回复（VC-04 后）`J08-images/B/J08-B-02-ai-image-reply.png`
- [ ] J09-A 文件气泡 `J09-files/A/J09-A-01-file-bubble.png`
- [ ] J09-A 下载进度 `J09-files/A/J09-A-02-download-progress.png`
- [ ] J09-A 系统打开方式 `J09-files/A/J09-A-03-open-with.png`
- [ ] J09-B 虚拟联系人/代发文件 `J09-files/B/J09-B-01-vc-file.png`
- [ ] J09-B AI 文件回复（0.1.8+VC-04）`J09-files/B/J09-B-02-ai-file-reply.png`
- [ ] J10-A 加载更多 `J10-history/A/J10-A-01-load-more.png`
- [ ] J10-A 日期跳转 `J10-history/A/J10-A-02-date-jump.png`
- [ ] J10-A 会话内搜索 `J10-history/A/J10-A-03-search-hit.png`
- [ ] J10-A 全局搜索 `J10-history/A/J10-A-04-global-search.png`
- [ ] J10-B 虚拟联系人/代发搜索 `J10-history/B/J10-B-01-vc-search.png`
- [ ] J10-B POV 历史分页 `J10-history/B/J10-B-02-pov-history.png`
- [ ] J11-A 多选态 `J11-forward/A/J11-A-01-multiselect.png`
- [ ] J11-A 多目标 `J11-forward/A/J11-A-02-targets.png`
- [ ] J11-A 合并记录卡片 `J11-forward/A/J11-A-03-record-card.png`
- [ ] J11-B 虚拟联系人消息转发 `J11-forward/B/J11-B-01-vc-forwarded.png`
- [ ] J12-A 文本/图片/文件长按菜单 `J12-menu/A/J12-A-01-text-menu.png`、`J12-A-02-image-menu.png`
- [ ] J12-A 链接打开 `J12-menu/A/J12-A-03-link-open.png`
- [ ] J12-A 消息详情（MSG-07 后）`J12-menu/A/J12-A-04-message-detail.png`
- [ ] J12-B 虚拟联系人消息菜单 `J12-menu/B/J12-B-01-vc-menu.png`
- [ ] J13-A 系统通知栏 `J13-notify/A/J13-A-01-notification.png`
- [ ] J13-A 点击通知进会话 `J13-notify/A/J13-A-02-tap-open-chat.png`
- [ ] J13-A 静音/免打扰无通知 `J13-notify/A/J13-A-03-muted-no-notify.png`
- [ ] J13-A 离线横幅/恢复 `J13-notify/A/J13-A-04-offline-banner.png`
- [ ] J13-B 虚拟联系人 AI 通知（中性）`J13-notify/B/J13-B-01-vc-notify-neutral.png`
- [ ] J13-B 代发通知 `J13-notify/B/J13-B-02-impersonate-notify.png`

## 4. 群聊（J14–J17）

- [ ] J14-A 发起群聊 `J14-groups/A/J14-A-01-create.png`
- [ ] J14-A 群设置/公告 `J14-groups/A/J14-A-02-announcement.png`
- [ ] J14-A 解散/转让确认 `J14-groups/A/J14-A-03-dissolve.png`
- [ ] J14-A 群系统消息 `J14-groups/A/J14-A-04-system-msg.png`
- [ ] J14-B 含虚拟成员群 `J14-groups/B/J14-B-01-group-with-vc.png`
- [ ] J14-B 虚拟相关系统消息（中性）`J14-groups/B/J14-B-02-vc-system-msg.png`
- [ ] J15-A @ 候选 `J15-group-meta/A/J15-A-01-mention.png`
- [ ] J15-A @全体 `J15-group-meta/A/J15-A-02-mention-all.png`
- [ ] J15-A 群昵称 `J15-group-meta/A/J15-A-03-group-nickname.png`
- [ ] J15-A 群头像 `J15-group-meta/A/J15-A-04-group-avatar.png`
- [ ] J15-B 虚拟联系人被 @ / 群昵称 `J15-group-meta/B/J15-B-01-vc-mention.png`、`J15-B-02-vc-group-nickname.png`
- [ ] J16-A 禁言时长 `J16-mute/A/J16-A-01-mute-dialog.png`
- [ ] J16-A 被禁言输入禁用 `J16-mute/A/J16-A-02-muted-send-disabled.png`
- [ ] J16-A 解禁恢复 `J16-mute/A/J16-A-03-unmuted.png`
- [ ] J16-A 全员禁言 `J16-mute/A/J16-A-04-mute-all.png`
- [ ] J16-B 代发被禁言拦截 `J16-mute/B/J16-B-01-vc-muted-impersonate.png`
- [ ] J16-B 禁言后 AI 停止 `J16-mute/B/J16-B-02-vc-ai-stopped.png`
- [ ] J17-A 成员列表/筛选 `J17-members/A/J17-A-01-members.png`
- [ ] J17-A 系统消息历史 `J17-members/A/J17-A-02-system-msgs.png`
- [ ] J17-A 管理员/移除/转让 `J17-members/A/J17-A-03-transfer.png`
- [ ] J17-B 虚拟成员行 `J17-members/B/J17-B-01-vc-member-row.png`
- [ ] J17-B 虚拟注销/移出系统消息 `J17-members/B/J17-B-02-vc-system-msg.png`

## 5. 朋友圈（J18–J20）

- [ ] J18-A 发布页 `J18-moments/A/J18-A-01-compose.png`
- [ ] J18-A 全宽封面 `J18-moments/A/J18-A-02-cover.png`
- [ ] J18-A 可见范围矩阵 `J18-moments/A/J18-A-03-visibility.png`
- [ ] J18-A 草稿恢复 `J18-moments/A/J18-A-04-draft-restore.png`
- [ ] J18-A 删除确认 `J18-moments/A/J18-A-05-delete-confirm.png`
- [ ] J18-B 虚拟联系人可见性 `J18-moments/B/J18-B-01-vc-visibility.png`
- [ ] J19-A 乐观点赞 `J19-interactions/A/J19-A-01-like-optimistic.png`
- [ ] J19-A 点赞列表 `J19-interactions/A/J19-A-02-like-list.png`
- [ ] J19-A 评论/回复 `J19-interactions/A/J19-A-03-comments.png`
- [ ] J19-A 非作者删除权限 `J19-interactions/A/J19-A-04-comment-delete-perm.png`
- [ ] J19-B 虚拟联系人点赞/评论 `J19-interactions/B/J19-B-01-vc-like-comment.png`
- [ ] J20-A 动态分享卡片 `J20-moment-extra/A/J20-A-01-share-card.png`
- [ ] J20-A feed 分页 `J20-moment-extra/A/J20-A-02-feed-paging.png`
- [ ] J20-A 他人主页/我的动态 `J20-moment-extra/A/J20-A-03-user-moments.png`
- [ ] J20-B 虚拟联系人动态/主页 `J20-moment-extra/B/J20-B-01-vc-moments.png`

## 6. 虚拟联系人专项（J21–J28）

- [ ] J21-A 输入 virtual `J21-vc-create/A/J21-A-01-add-friend-virtual.png`
- [ ] J21-A 新建向导 `J21-vc-create/A/J21-A-02-create-wizard.png`
- [ ] J21-A 创建成功资料页 `J21-vc-create/A/J21-A-03-created-profile.png`
- [ ] J21-B 其他账号无虚拟入口 `J21-vc-create/B/J21-B-01-no-virtual-entry-other.png`
- [ ] J22-A B 发起申请 `J22-vc-friend/A/J22-A-01-friend-request.png`
- [ ] J22-A 接受后会话 `J22-vc-friend/A/J22-A-02-accepted-chat.png`
- [ ] J22-B 面板好友审批 `J22-vc-friend/B/J22-B-01-panel-approve.png`
- [ ] J22-B POV 发起申请 `J22-vc-friend/B/J22-B-02-pov-request.png`
- [ ] J22-B 非 owner 403 `J22-vc-friend/B/J22-B-03-forbidden-403.png`（或 log）
- [ ] J23-A 资料页头像 `J23-vc-panel/A/J23-A-01-profile-avatar-tap.png`
- [ ] J23-A 全屏口令页 `J23-vc-panel/A/J23-A-02-unlock-screen.png`
- [ ] J23-A 口令错误 `J23-vc-panel/A/J23-A-03-unlock-error.png`
- [ ] J23-A 面板 7 Tab 各一张 `J23-vc-panel/A/J23-A-04-panel-policy.png`…`J23-A-10-panel-sandbox.png`
- [ ] J23-B 非 owner 无入口 `J23-vc-panel/B/J23-B-01-nonowner-no-entry.png`
- [ ] J23-B POV/代发横幅 `J23-vc-panel/B/J23-B-02-pov-view.png`
- [ ] J23 录屏 `J23-vc-panel/A/J23-A-11-unlock-panel-rec.mp4`
- [ ] J24-A 普通用户三类消息基线 `J24-vc-impersonate/A/J24-A-01-user-text-image-file.png`
- [ ] J24-B 代发文字 `J24-vc-impersonate/B/J24-B-01-imp-text.png`
- [ ] J24-B 代发图片 `J24-vc-impersonate/B/J24-B-02-imp-image.png`
- [ ] J24-B 代发文件+下载 `J24-vc-impersonate/B/J24-B-03-imp-file-download.png`
- [ ] J24-B 重启/多端一致 `J24-vc-impersonate/B/J24-B-04-pov-relaunch.png`
- [ ] J25-A 群内普通发送 `J25-vc-group/A/J25-A-01-group-user-send.png`
- [ ] J25-B 群代发文字 `J25-vc-group/B/J25-B-01-imp-group-text.png`
- [ ] J25-B 群代发图片/文件 `J25-vc-group/B/J25-B-02-imp-group-image-file.png`
- [ ] J25-B 代发横幅/退出 `J25-vc-group/B/J25-B-03-group-banner-exit.png`
- [ ] J25-B 创建者离群 403 `J25-vc-group/B/J25-B-04-owner-not-in-group-403.png`
- [ ] J26-A 普通聊天基线 `J26-vc-ai/A/J26-A-01-user-chat.png`
- [ ] J26-B AI 文本回复 `J26-vc-ai/B/J26-B-01-ai-reply.png`
- [ ] J26-B AI 图片回复 `J26-vc-ai/B/J26-B-02-ai-image.png`
- [ ] J26-B AI 文件回复 `J26-vc-ai/B/J26-B-03-ai-file.png`
- [ ] J26-B 记忆来源 `J26-vc-ai/B/J26-B-04-memory-sources.png`
- [ ] J26-B 七维人格/蒸馏 `J26-vc-ai/B/J26-B-05-persona-dims.png`
- [ ] J26-B Run 日志 `J26-vc-ai/B/J26-B-06-run-log.png`
- [ ] J26-B 无 BYOK 降级 `J26-vc-ai/B/J26-B-07-ai-error.png`
- [ ] J27-A 无沙箱入口 `J27-sandbox/A/J27-A-01-no-sandbox-entry.png`
- [ ] J27-B 沙箱状态 `J27-sandbox/B/J27-B-01-sandbox-status.png`
- [ ] J27-B exec 输出 `J27-sandbox/B/J27-B-02-exec-output.png`
- [ ] J27-B 工作区列表 `J27-sandbox/B/J27-B-03-workspace-list.png`
- [ ] J27-B AI workspace 文件消息 `J27-sandbox/B/J27-B-04-ai-workspace-file.png`
- [ ] J28 全量去文案截图 `J28-copy/A/J28-A-01-login.png` … `J28-A-13-notification.png`；B：`J28-B-01-pov.png`、`J28-B-02-panel.png`
- [ ] J28 命令输出 `J28-copy/J28-command.txt`

## 7. AI / 设置 / 更新 / 平台（J29–J32）

- [ ] J29-A AI 设置 `J29-ai/A/J29-A-01-ai-settings.png`
- [ ] J29-A 测试失败 `J29-ai/A/J29-A-02-test-error.png`
- [ ] J29-A 测试成功 `J29-ai/A/J29-A-03-test-ok.png`
- [ ] J29-A 智能建议卡片 `J29-ai/A/J29-A-04-suggestions-card.png`
- [ ] J29-A 无 key 降级 `J29-ai/A/J29-A-05-degraded.png`
- [ ] J29-B AI 设置中性文案 `J29-ai/B/J29-B-01-ai-settings-neutral.png`
- [ ] J29-B 虚拟联系人复用 BYOK `J29-ai/B/J29-B-02-vc-uses-byok.png`
- [ ] J30-A 设备管理 `J30-settings/A/J30-A-01-devices.png`
- [ ] J30-A 修改密码 `J30-settings/A/J30-A-02-password-change.png`
- [ ] J30-A 下线其他设备 `J30-settings/A/J30-A-03-logout-other.png`
- [ ] J30-A 注销账号 `J30-settings/A/J30-A-04-account-delete.png`
- [ ] J30-A 存储清理 `J30-settings/A/J30-A-05-storage.png`
- [ ] J30-B 设备列表无虚拟联系人 `J30-settings/B/J30-B-01-vc-not-in-devices.png`
- [ ] J30-B 注销/改密虚拟策略 `J30-settings/B/J30-B-02-account-delete-vc-policy.png`
- [ ] J31-A 关于页检查更新 `J31-update/A/J31-A-01-about-update.png`
- [ ] J31-A 发现新版本 `J31-update/A/J31-A-02-update-available.png`
- [ ] J31-A 下载进度 `J31-update/A/J31-A-03-download-progress.png`
- [ ] J31-A 安装提示 `J31-update/A/J31-A-04-install-prompt.png`
- [ ] J31-A 已最新 `J31-update/A/J31-A-05-up-to-date.png`
- [ ] J31-B 更新后虚拟联系人/代发 `J31-update/B/J31-B-01-vc-after-update.png`
- [ ] J32-A 宽屏双栏 `J32-platform/A/J32-A-01-tablet-split.png`
- [ ] J32-A 深色/浅色/玻璃 `J32-platform/A/J32-A-02-dark-theme.png`
- [ ] J32-A TalkBack `J32-platform/A/J32-A-03-talkback.png`
- [ ] J32-A 字号/聊天背景 `J32-platform/A/J32-A-04-font-bg.png`
- [ ] J32-B 虚拟联系人/面板宽屏 `J32-platform/B/J32-B-01-vc-tablet.png`
- [ ] J32-B POV TalkBack `J32-platform/B/J32-B-02-pov-talkback.png`

## 8. 范围边界（J33）

- [ ] J33-A 输入栏/附件 tray 无未批准入口 `J33-out-of-scope/A/J33-A-01-composer-tray.png`
- [ ] J33-A 群设置无空壳 `J33-out-of-scope/A/J33-A-02-group-settings.png`
- [ ] J33-A 设置无空壳 `J33-out-of-scope/A/J33-A-03-settings.png`
- [ ] J33-A 添加好友/资料页无二维码/红包等 `J33-out-of-scope/A/J33-A-04-add-friend.png`
- [ ] J33-B POV 输入栏无残留 `J33-out-of-scope/B/J33-B-01-pov-composer.png`

## 9. 必拍录屏

- [ ] 主页卡堆手势/展开/重排 `J0x-home/A/home-deck-rec.mp4`
- [ ] 消息页右上角 聊天/联系人切换 `J04-friends/A/messages-switch-rec.mp4`
- [ ] 聊天发送/长按/撤回动效 `J07-text/A/chat-menu-rec.mp4`
- [ ] 控制面板 Tab/Sheet `J23-vc-panel/A/panel-rec.mp4`
- [ ] 代发 POV 进入/发送/退出 `J25-vc-group/B/pov-rec.mp4`
- [ ] 朋友圈发布/点赞/评论 Sheet `J18-moments/A/moments-rec.mp4`

## 10. 归档检查

- [ ] `qa/evidence/<run-id>/manifest.md` 索引已建（旅程/腿/结果/证据/缺陷单）
- [ ] 所有证据已脱敏（无 token/key/真实邮箱/手机号/生产密码）
- [ ] `git status` 不含 `qa/evidence/`（`.gitignore` 生效）
- [ ] 记录表已填：`docs/walkthrough/wp/wp-*.md` + `docs/walkthrough/journeys.md` 总表 + `record-template.md`
