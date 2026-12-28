# sandbox-pi 镜像

`docs/architecture.md` §6.3 的沙箱基础镜像 `zakchat/sandbox-pi:<tag>`：
Debian bookworm-slim + 非 root 用户 `pi`（uid/gid 10001）+ 常用工具（bash/curl/jq/python3/nodejs/npm）+ `/workspace`（命名卷挂载点）+ `entrypoint.sh`。

隔离与密钥边界由 `DockerSandboxOrchestrator` 在创建容器时强制（本镜像只提供非 root 与工具）：

- `--read-only`、`/tmp` tmpfs（`rw,noexec,nosuid,size=64m`）、`/workspace` 绑定宿主目录 `{WORKSPACE_ROOT}/{contact_id}`（持久化，重启/重建容器不丢；旧版命名卷 `vc-workspace-{id}` 删除时也会兼容清理）
- `--cap-drop=ALL`、`--security-opt no-new-privileges`、`--pids-limit=128`、`--memory=512m`、`--cpus=1.0`
- 内部网络 `zakchat_sandbox`（`internal: true`），仅可达 `sandbox-gateway`
- 容器常驻 env 仅 `VC_ID`、`GATEWAY_URL`、`WORKSPACE`；不挂载 docker socket
- 每次 Run 的短时 `SANDBOX_TOKEN` 通过 `docker exec -i -e` 注入，不落镜像/容器 env；容器内工具通过 `HTTP_PROXY`/`HTTPS_PROXY`（含一次性 token）经宿主网关白名单出网

## Pi 运行时（现成 agent CLI，可配置）

owner 决策：Pi 运行时使用现成 agent CLI。镜像默认不安装任何云端 CLI；构建时按需安装，例如：

```sh
docker build \
  --build-arg AGENT_CLI_INSTALL="npm install -g @anthropic-ai/claude-code" \
  -t zakchat/sandbox-pi:dev infra/sandbox
```

Worker 侧配置（`server/.env` 或 compose）：

```dotenv
SANDBOX_RUNNER=docker
SANDBOX_IMAGE=zakchat/sandbox-pi:dev
SANDBOX_NETWORK=zakchat_sandbox
SANDBOX_GATEWAY_URL=http://sandbox-gateway:8090
SANDBOX_PROXY_URL=http://sandbox-gateway:3128
PI_CLI_FORMAT=claude_stream_json
PI_CLI_COMMAND=claude
PI_CLI_ARGS=-p --output-format stream-json --verbose
```

也可使用任意实现 `pi_ndjson` 契约（stdin 读一个 `PiRunRequest` JSON，stdout 逐行输出 `PiRunEvent` JSON）的 CLI：`PI_CLI_FORMAT=pi_ndjson PI_CLI_COMMAND=<bin>`。
CLI 缺失时 `LocalPiCliExecutor` / `DockerExecPiExecutor` 返回显式 `NotConfigured` 错误（不伪造回复）。

镜像内置第一方 `pi-cli`（`/usr/local/bin/pi-cli`，源码 `pi_cli.py`）：按 `pi_ndjson` 契约运行 agent 循环，
经 `GATEWAY_URL` + 短时 `SANDBOX_TOKEN` 调 `/internal/sandbox/v1/llm/chat`；`workspace_*` 工具经
`/internal/sandbox/v1/tools/exec` 交给宿主 worker 执行（仅限工作区相对路径，路径逃逸/符号链接/配额在宿主编译层拒绝）；
`bash` 在容器内非 root `/workspace` 执行（20s 超时、输出截断）；`http_fetch` 走网关白名单/SSRF 防护。
无模型 key 时网关返回 503 `llm_not_configured`，`pi-cli` 输出 `error` 事件并非零退出（不伪造回复）。

镜像另含 `/opt/pi/smoke-agent-cli`（`smoke_agent_cli.py`）：不是默认运行时，仅在冒烟/测试时通过显式
`PI_CLI_COMMAND=/opt/pi/smoke-agent-cli` 使用，按固定顺序调用真实宿主工具端点完成列/写/读/改/移/搜/删/路径逃逸拒绝并输出最终回复。

> 与 `docs/architecture.md` §6.3 的差异：文档描述镜像内置 `/opt/pi/pi --serve`（HTTP :7070）；P2 实现按 owner 决策采用现成 agent CLI，经 `docker exec -i` 每次 Run 注入 stdin/stdout NDJSON（无容器内常驻 HTTP 服务；对应 `PiCliExecutor` 契约）。
