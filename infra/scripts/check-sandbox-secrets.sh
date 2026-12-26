#!/bin/sh
# Verifies that no host secret value leaks into a virtual-contact sandbox
# container (env, /proc/1/environ, cmdline, /workspace files, container logs).
#
# Usage:
#   infra/scripts/check-sandbox-secrets.sh <container-name-or-id> [more...]
# Secrets are read from the current environment; unset/empty values are skipped.
# Exit code 0 = no leaks, 1 = at least one secret value was found.
set -eu

if [ "$#" -lt 1 ]; then
  echo "usage: $0 <container> [container...]" >&2
  exit 2
fi

SECRET_VARS="LLM_API_KEY LLM_EMBEDDING_API_KEY DATABASE_URL REDIS_PASSWORD JWT_SECRET IM_JWT_SECRET INTERNAL_TOKEN SANDBOX_JWT_SECRET GATEWAY_SIGNING_KEY"

if ! command -v docker >/dev/null 2>&1; then
  echo "docker CLI not found" >&2
  exit 2
fi

found=0
checked=0

for container in "$@"; do
  if ! docker inspect "$container" >/dev/null 2>&1; then
    echo "SKIP $container (not found)" >&2
    continue
  fi
  # Collect scannable surfaces once per container.
  inspect_env=$(docker inspect --format '{{range .Config.Env}}{{println .}}{{end}}' "$container" 2>/dev/null || true)
  inspect_args=$(docker inspect --format '{{json .Args}} {{json .Path}}' "$container" 2>/dev/null || true)
  live_env=$(docker exec "$container" env 2>/dev/null || true)
  proc1_env=$(docker exec "$container" sh -c 'tr "\0" "\n" < /proc/1/environ' 2>/dev/null || true)
  proc_cmdline=$(docker exec "$container" sh -c 'for f in /proc/*/cmdline; do tr "\0" " " < "$f" 2>/dev/null; echo; done' 2>/dev/null || true)
  workspace=$(docker exec "$container" sh -c 'grep -rIl "" /workspace 2>/dev/null | while read -r f; do echo "=== $f"; cat "$f"; done' 2>/dev/null || true)
  logs=$(docker logs "$container" 2>&1 || true)
  combined="$inspect_env
$inspect_args
$live_env
$proc1_env
$proc_cmdline
$workspace
$logs"

  for var in $SECRET_VARS; do
    value=$(eval "printf '%s' \"\${$var:-}\"")
    if [ -z "$value" ]; then
      continue
    fi
    checked=$((checked + 1))
    if printf '%s' "$combined" | grep -Fq -- "$value"; then
      echo "LEAK: secret $var value found inside $container" >&2
      found=1
    fi
  done
done

if [ "$found" -ne 0 ]; then
  echo "FAILED: secret leak detected" >&2
  exit 1
fi
echo "OK: scanned container(s), checked $checked secret value(s), 0 leaks"
