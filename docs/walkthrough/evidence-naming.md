# 证据存放与命名规范（截图 / 录屏 / 命令输出 / UI dump）

> 配套：[README.md](README.md)、[journeys.md](journeys.md)、[screenshot-manifest.md](screenshot-manifest.md)、[record-template.md](record-template.md)、`qa/ui_walkthrough.sh`
> 证据默认**不入库**（`qa/evidence/` 已写入 `qa/.gitignore`），仅在验收报告中引用路径；需要长期归档时由 Chief 汇总到验收包/发布附件。

## 1. 目录结构

```text
qa/evidence/<run-id>/
├── env.md                       # 环境与版本记录（由 qa/ui_walkthrough.sh env 生成；不含密钥）
├── manifest.md                  # 本次运行索引：旅程/腿/结果/证据文件/缺陷单（可手写或汇总）
├── J01-auth/
│   ├── A/                       # A 腿：真人用户完整流程
│   │   ├── J01-A-01-register.png
│   │   ├── J01-A-02-login.png
│   │   └── J01-A-03-relaunch-resume.mp4
│   ├── B/                       # B 腿：虚拟联系人 / 代发（POV）
│   │   └── J01-B-01-virtual-login-403.png
│   └── api/                     # 该旅程的 HTTP/命令输出（脱敏）
│       └── J01-A-smoke.log
├── J07-text/
│   ├── A/…                      # 注意：J07 的 A/B 放同一旅程目录的 A/ B/
│   └── B/…
└── ...
```

- `<run-id>`：`YYYYMMDD-<ticket|wpN>-<tester>`，例如 `20261229-wp6-ab`、`20261231-wp1-verify`。同一轮所有 WP/旅程使用同一 `<run-id>`。
- **旅程目录名**：使用 `Jxx-<short-slug>`（与 [journeys.md](journeys.md) 标题一致），如 `J01-auth`、`J07-text`、`J21-vc-create`、`J25-vc-group`。
- **腿目录**：`A/`（普通真人）、`B/`（虚拟联系人/代发）；不适用项（C 腿）记录在记录模板中，不建空目录也可建 `C/` 放“无入口/无专属文案”证据。
- **命令/HTTP 输出**：统一放 `api/`（或 `cmd/`）子目录，文件名 `Jxx-<A|B>-<slug>.log` / `.txt`；也可用 `Jxx-<A|B>-cmd.txt` 直接放腿目录（小项目）。

## 2. 文件命名规则（强制）

```text
<旅程编号>-<A|B|C>-<两位序号>-<短描述>.<png|mp4|xml|txt|json|log>
```

| 类型 | 后缀 | 示例 | 要求 |
|---|---|---|---|
| 截图 | `.png` | `J07-text/A/J07-A-01-send-text.png` | 竖屏原图（不二次压缩）；关键状态（空/加载/错误/成功/墓碑）各一张；需含完整状态栏/顶栏，必要时脱敏 |
| 录屏 | `.mp4` | `J25-vc-group/B/J25-B-03-group-banner-exit.mp4` | ≤ 60 秒（`screenrecord --time-limit 60`），≤ 720p，展示完整操作动效；命名 `*-rec.mp4` 或内嵌步骤名 |
| UI dump | `.xml` | `J09-files/A/J09-A-02-download-progress.ui.xml` | `uiautomator dump` 原文（可辅助核对文案/无障碍标签） |
| HTTP/命令输出 | `.txt` / `.log` | `J07-text/api/J07-A-smoke.log` | 首行写命令行（脱敏变量）、exit code、关键响应摘要；禁止完整 token/key |
| 结构化结果 | `.json` | `J29-ai/A/J29-A-02-test-error.json` | 仅保留断言字段/脱敏响应（如 `error.code`），不保留 `api_key`/`token` |
| 测试报告 | `.md` / `.html` | `J31-update/A/J31-A-report.md` | 可引用截图相对路径与命令块 |

- 序号 `01` 起，按执行顺序递增；同一旅程同一腿内唯一。
- 短描述用小写 kebab-case（`send-text`、`recall-tombstone`、`vc-image-reply`），不得含空格/中文/斜杠。
- 追加/重跑：同 `<run-id>` 内不得覆盖；用新 `<run-id>` 或在该文件后追加 `-r2`（如 `J07-A-01-send-text-r2.png`），并在 `manifest.md` 说明原因。
- 若工具 `qa/ui_walkthrough.sh` 的 `shot <name>` / `ui <name>` / `rec-pull <name>` 传入带子目录的 `name`（如 `J07-text/A/J07-A-01-send-text`），脚本会自动创建父目录并落到对应路径。

## 3. 采集合规与脱敏（硬约束）

1. **禁止真实密钥/口令**：截图/录屏/日志/XML 中不得出现 access/refresh token、`Authorization: Bearer ...`、API Key、生产密码、签名密钥、个人手机号/真实邮箱；测试统一使用合成账号 `qa_*` 与 `QaPassw0rd!2026`。
2. **脱敏操作**：若系统 UI 意外露出敏感值，用系统/图片编辑工具遮盖后再归档（或重拍）；命令输出用 `sed` 把 token 替换为 `***`；`env.md` 不写 `QA_PASSWORD`/key，只写 `QA_BASE_URL` host 与版本。
3. **不操作生产**：`QA_BASE_URL` 默认拒绝 `82.156.99.214`（除非显式 `QA_ALLOW_PROD=1` 且经 Chief 批准）；不得用生产账号做写操作；不操作模拟器外的设备（除非 Chief 给窗口）。
4. **不接触签名密钥**：证书/keystore/signingConfig 不进入走查与证据；`/app/latest` 校验只读元数据。
5. **证据不提交**：`qa/evidence/` 被 `qa/.gitignore` 忽略；不得用 `git add -f` 提交原始截图/日志；需要入库的仅脚本/清单/文档。
6. **截图隐私**：锁屏通知内容/隐私遮罩截图需遵守隐私设置验证要求（隐藏内容状态可拍；露出内容状态使用合成数据并脱敏）。
7. **屏幕方向/分辨率**：平板/横屏旅程单独命名 `*-landscape.png`/`*-tablet.png`；TalkBack 截图标注焦点所在控件。

## 4. 与记录表的对应关系

- 单条记录（[record-template.md](record-template.md)）的“A 证据 / B 证据 / 自动化证据”填写相对 `qa/evidence/<run-id>/` 的路径；无证据不得标 `PASS`。
- `docs/walkthrough/wp/wp-*.md` 的“证据”列填对应旅程目录或具体文件；总表填 `qa/evidence/<run-id>/Jxx-*`。
- 缺陷单引用证据时写文件路径 + 行/时间点（录屏写秒数），例如 `J24-vc-impersonate/B/J24-B-02-imp-image.mp4 @ 00:12`。
- 证据保留期：至发布后 90 天由 Chief 归档/清理；`qa/evidence` 本地目录可重跑恢复。

## 5. 快速命令（示例，非生产）

```bash
export QA_ANDROID_SERIAL=emulator-5554
export QA_RUN_ID=20261229-wp6-ab
export QA_BASE_URL=http://127.0.0.1:8080

./qa/ui_walkthrough.sh env
./qa/ui_walkthrough.sh shot J01-auth/A/J01-A-01-register
./qa/ui_walkthrough.sh ui   J01-auth/A/J01-A-01-register
./qa/ui_walkthrough.sh rec-start J25-vc-group/B/J25-B-03-group-banner-exit
./qa/ui_walkthrough.sh rec-pull  J25-vc-group/B/J25-B-03-group-banner-exit

# HTTP 探针输出归档（脱敏后写入 api/）
mkdir -p "qa/evidence/$QA_RUN_ID/J07-text/api"
python3 qa/smoke_a_leg.py 2>&1 | tee "qa/evidence/$QA_RUN_ID/J07-text/api/J07-A-smoke.log"
```

> 采集前先 `./qa/ui_walkthrough.sh env` 写环境文件；完成后在 `qa/evidence/<run-id>/manifest.md` 建索引（旅程、腿、结果、证据、缺陷单）。
