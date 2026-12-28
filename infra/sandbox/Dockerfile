# ZakChat sandbox base image (`zakchat/sandbox-pi:<tag>`).
#
# Security baseline (docs/architecture.md ADR-007 / spec §9.7):
#   - non-root uid/gid 10001:10001
#   - read-only rootfs is enforced at container create time by the orchestrator
#     (--read-only, tmpfs /tmp, named volume /workspace)
#   - no credentials baked into the image; SANDBOX_TOKEN is injected per exec
#
# The Pi runtime is an existing agent CLI (owner decision 2026-12-26). Install
# one at build time, e.g.:
#   docker build --build-arg AGENT_CLI_INSTALL="npm install -g @anthropic-ai/claude-code" \
#     -t zakchat/sandbox-pi:dev infra/sandbox
# then configure worker: PI_CLI_FORMAT=claude_stream_json PI_CLI_COMMAND=claude
# (defaults: PI_CLI_COMMAND=pi-cli PI_CLI_FORMAT=pi_ndjson, where pi-cli is any
# CLI accepting a PiRunRequest JSON on stdin and emitting PiRunEvent NDJSON).
ARG BASE_IMAGE=debian:bookworm-slim
FROM ${BASE_IMAGE}
# Optional APT mirror override for restricted networks, e.g.
#   --build-arg APT_MIRROR=mirrors.aliyun.com
ARG APT_MIRROR=""
ARG AGENT_CLI_INSTALL=""
RUN if [ -n "$APT_MIRROR" ]; then         sed -i "s|http://deb.debian.org|http://${APT_MIRROR}|g; s|http://security.debian.org|http://${APT_MIRROR}|g"             /etc/apt/sources.list.d/debian.sources 2>/dev/null || true;     fi \
    && apt-get update \
    && apt-get install -y --no-install-recommends \
        bash ca-certificates curl jq nodejs npm python3 \
    && rm -rf /var/lib/apt/lists/* \
    && if [ -n "$AGENT_CLI_INSTALL" ]; then sh -c "$AGENT_CLI_INSTALL"; fi \
    && groupadd -r -g 10001 pi \
    && useradd -r -u 10001 -g pi -m -d /home/pi -s /bin/bash pi \
    && mkdir -p /workspace /opt/pi \
    && chown -R 10001:10001 /workspace /opt/pi /home/pi
COPY entrypoint.sh /usr/local/bin/entrypoint.sh
COPY pi_cli.py /usr/local/bin/pi-cli
COPY smoke_agent_cli.py /opt/pi/smoke-agent-cli
RUN chmod 0755 /usr/local/bin/entrypoint.sh /usr/local/bin/pi-cli /opt/pi/smoke-agent-cli
USER 10001:10001
ENV GATEWAY_URL=http://sandbox-gateway:8090 \
    WORKSPACE=/workspace \
    HOME=/home/pi
WORKDIR /workspace
ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
# Keep the container alive; the agent CLI is launched per Run via `docker exec -i`.
CMD ["sleep", "infinity"]
