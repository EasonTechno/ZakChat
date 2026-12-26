#!/bin/sh
# Sandbox container entrypoint: validate non-secret wiring, then exec the
# container keepalive command. SANDBOX_TOKEN is intentionally NOT part of the
# container environment: the worker injects it per `docker exec -i` run.
set -eu

: "${VC_ID:?VC_ID is required}"
: "${GATEWAY_URL:?GATEWAY_URL is required}"
: "${WORKSPACE:=/workspace}"
export WORKSPACE

# Only the mount point should be writable; tolerate read-only / if the volume
# was not attached (the orchestrator always attaches it).
mkdir -p "$WORKSPACE" 2>/dev/null || true

exec "$@"
