#!/usr/bin/env bash
# Publish the newest ZakChat APK to production (keeps only the latest package).
#
#   infra/scripts/publish-apk.sh ~/orca-artifacts/zakchat-release/ZakChat-0.1.5-release.apk \
#     --notes "更新说明"
#
# Reads versionName/versionCode from the APK via `apkanalyzer` (override with
# --version-name/--version-code). Uploads to the server temp dir, runs
# install-apk.sh via sudo (atomic replace + old package removal), then verifies
# GET /api/v1/app/latest and downloads apk_url checking size + sha256.
# Rollback: re-run this script with the previous APK file.
set -euo pipefail

usage() {
  cat <<'EOF'
Usage: publish-apk.sh <apk> [--notes <text>] [--version-name <name>] \
         [--version-code <n>] [--server <user@host>] [--key <ssh-key>] \
         [--public-base <https-origin>]
EOF
}

APK="${1:-}"
[[ -n "$APK" ]] || { usage; exit 2; }
shift || true
NOTES=""
VERSION_NAME=""
VERSION_CODE=""
SERVER="${ZAKCHAT_SERVER:-ubuntu@82.156.99.214}"
KEY="${SSH_KEY:-$HOME/.ssh/usaco-cert}"
PUBLIC_BASE="${ZAKCHAT_PUBLIC_BASE:-https://82.156.99.214}"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --notes) NOTES="${2:-}"; shift 2 ;;
    --version-name) VERSION_NAME="${2:-}"; shift 2 ;;
    --version-code) VERSION_CODE="${2:-}"; shift 2 ;;
    --server) SERVER="${2:-}"; shift 2 ;;
    --key) KEY="${2:-}"; shift 2 ;;
    --public-base) PUBLIC_BASE="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "publish-apk: unknown argument $1" >&2; exit 2 ;;
  esac
done

[[ -f "$APK" ]] || { echo "publish-apk: APK not found: $APK" >&2; exit 1; }
[[ -f "$KEY" ]] || { echo "publish-apk: SSH key not found: $KEY" >&2; exit 1; }
[[ -n "$VERSION_NAME" ]] || VERSION_NAME="$(apkanalyzer manifest version-name "$APK")"
[[ -n "$VERSION_CODE" ]] || VERSION_CODE="$(apkanalyzer manifest version-code "$APK")"
[[ -n "$VERSION_NAME" ]] || { echo "publish-apk: could not determine versionName" >&2; exit 1; }
[[ "$VERSION_CODE" =~ ^[0-9]+$ ]] || { echo "publish-apk: invalid versionCode: $VERSION_CODE" >&2; exit 1; }

sha_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | awk '{print $1}'; else shasum -a 256 "$1" | awk '{print $1}'; fi
}
SHA256="$(sha_of "$APK")"
SIZE="$(wc -c < "$APK" | tr -d ' ')"
NOTES_B64="$(printf '%s' "$NOTES" | base64 | tr -d '\n')"
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REMOTE_DIR="/tmp/zakchat-apk-$(date -u +%Y%m%dT%H%M%SZ)-$$"
SSH=(ssh -i "$KEY" -o BatchMode=yes -o ConnectTimeout=15 "$SERVER")
SCP=(scp -i "$KEY" -o BatchMode=yes -o ConnectTimeout=15)

cleanup_remote() { "${SSH[@]}" "rm -rf '$REMOTE_DIR'" >/dev/null 2>&1 || true; }
trap cleanup_remote EXIT

echo "publish-apk: uploading $(basename "$APK") ($SIZE bytes) v$VERSION_NAME ($VERSION_CODE)"
"${SSH[@]}" "mkdir -p '$REMOTE_DIR'"
"${SCP[@]}" "$APK" "$SERVER:$REMOTE_DIR/ZakChat-upload.apk" >/dev/null
"${SCP[@]}" "$SCRIPT_DIR/install-apk.sh" "$SERVER:$REMOTE_DIR/install-apk.sh" >/dev/null
"${SSH[@]}" "sudo bash '$REMOTE_DIR/install-apk.sh' --apk '$REMOTE_DIR/ZakChat-upload.apk' --version-name '$VERSION_NAME' --version-code '$VERSION_CODE' --sha256 '$SHA256' --size '$SIZE' --notes-base64 '$NOTES_B64'"
cleanup_remote
trap - EXIT

# Public verification: metadata + actual download size/sha256.
LATEST_JSON="$(curl -fsS --max-time 20 "$PUBLIC_BASE/api/v1/app/latest")"
LATEST_JSON="$LATEST_JSON" EXPECT_SHA="$SHA256" EXPECT_NAME="$VERSION_NAME" EXPECT_CODE="$VERSION_CODE" EXPECT_SIZE="$SIZE" python3 - <<'PY'
import json, os
latest = json.loads(os.environ["LATEST_JSON"])
assert latest["sha256"] == os.environ["EXPECT_SHA"], latest
assert latest["versionName"] == os.environ["EXPECT_NAME"], latest
assert int(latest["versionCode"]) == int(os.environ["EXPECT_CODE"]), latest
assert int(latest["size"]) == int(os.environ["EXPECT_SIZE"]), latest
assert latest["apk_url"].startswith("https://"), latest
print("metadata ok:", latest["apk_url"], latest["versionName"], latest["versionCode"])
PY
APK_URL="$(LATEST_JSON="$LATEST_JSON" python3 -c 'import json,os; print(json.loads(os.environ["LATEST_JSON"])["apk_url"])')"
TMP_APK="$(mktemp /tmp/zakchat-download-XXXXXX.apk)"
trap 'rm -f "$TMP_APK"' EXIT
curl -fsSL --max-time 120 -o "$TMP_APK" "$APK_URL"
[[ "$(wc -c < "$TMP_APK" | tr -d ' ')" == "$SIZE" ]] || { echo "publish-apk: downloaded size mismatch" >&2; exit 1; }
[[ "$(sha_of "$TMP_APK")" == "$SHA256" ]] || { echo "publish-apk: downloaded sha256 mismatch" >&2; exit 1; }
echo "PUBLISHED OK: $VERSION_NAME ($VERSION_CODE) sha256=$SHA256 size=$SIZE url=$APK_URL"
