#!/usr/bin/env bash
# Server-side atomic installer for the single latest Android APK.
#
# Keeps ONLY the newest package in the releases directory:
#   <dir>/ZakChat-latest.apk  +  <dir>/latest.json  (metadata)
# Any other *.apk files and leftover temp files are removed. Re-running with an
# older APK is the rollback path (no history packages are retained on purpose).
set -euo pipefail

APK=""
VERSION_NAME=""
VERSION_CODE=""
SHA256=""
SIZE=""
NOTES=""
NOTES_B64=""
RELEASES_DIR="/opt/zakchat/releases"
PUBLISHED_AT=""

usage() {
  cat <<'EOF'
Usage: install-apk.sh --apk <file> --version-name <name> --version-code <n> \
         --sha256 <64-hex> --size <bytes> [--notes <text> | --notes-base64 <b64>] \
         [--releases-dir <dir>] [--published-at <iso8601-utc>]
EOF
}

die() { echo "install-apk: $*" >&2; exit 1; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --apk) APK="${2:-}"; shift 2 ;;
    --version-name) VERSION_NAME="${2:-}"; shift 2 ;;
    --version-code) VERSION_CODE="${2:-}"; shift 2 ;;
    --sha256) SHA256="${2:-}"; shift 2 ;;
    --size) SIZE="${2:-}"; shift 2 ;;
    --notes) NOTES="${2:-}"; shift 2 ;;
    --notes-base64) NOTES_B64="${2:-}"; shift 2 ;;
    --releases-dir) RELEASES_DIR="${2:-}"; shift 2 ;;
    --published-at) PUBLISHED_AT="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

[[ -n "$APK" && -f "$APK" ]] || die "--apk must point to an existing file"
[[ -n "$VERSION_NAME" ]] || die "--version-name is required"
[[ "$VERSION_CODE" =~ ^[0-9]+$ && "$VERSION_CODE" -gt 0 ]] || die "--version-code must be a positive integer"
SHA256="$(printf '%s' "$SHA256" | tr 'A-Z' 'a-z')"
[[ "$SHA256" =~ ^[0-9a-f]{64}$ ]] || die "--sha256 must be a 64-char hex digest"
[[ "$SIZE" =~ ^[0-9]+$ && "$SIZE" -gt 0 ]] || die "--size must be a positive integer"
[[ -n "$RELEASES_DIR" ]] || die "--releases-dir must not be empty"
command -v python3 >/dev/null 2>&1 || die "python3 is required to write latest.json"

if [[ -n "$NOTES_B64" ]]; then
  NOTES="$(printf '%s' "$NOTES_B64" | base64 --decode 2>/dev/null || printf '%s' "$NOTES_B64" | base64 -D)"
fi
if [[ -z "$PUBLISHED_AT" ]]; then
  PUBLISHED_AT="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
fi

sha_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    die "sha256sum/shasum not found"
  fi
}

actual_size="$(wc -c < "$APK" | tr -d ' ')"
actual_sha="$(sha_of "$APK")"
[[ "$actual_size" == "$SIZE" ]] || die "size mismatch: expected $SIZE, file is $actual_size"
[[ "$actual_sha" == "$SHA256" ]] || die "sha256 mismatch: expected $SHA256, file is $actual_sha"

mkdir -p "$RELEASES_DIR"
chmod 0755 "$RELEASES_DIR"

stamp="$(date -u +%Y%m%dT%H%M%SZ)"
incoming="$RELEASES_DIR/.incoming-$stamp-$$.apk"
meta_tmp="$RELEASES_DIR/.latest-$stamp-$$.json.tmp"
cleanup() { rm -f "$incoming" "$meta_tmp"; }
trap cleanup EXIT

cp "$APK" "$incoming"
chmod 0644 "$incoming"
[[ "$(sha_of "$incoming")" == "$SHA256" ]] || die "copied file checksum mismatch"

VERSION_NAME="$VERSION_NAME" VERSION_CODE="$VERSION_CODE" SHA256="$SHA256" \
  SIZE="$SIZE" NOTES="$NOTES" PUBLISHED_AT="$PUBLISHED_AT" python3 - "$meta_tmp" <<'PY'
import json, os, sys
meta = {
    "versionName": os.environ["VERSION_NAME"],
    "versionCode": int(os.environ["VERSION_CODE"]),
    "sha256": os.environ["SHA256"],
    "size": int(os.environ["SIZE"]),
    "notes": os.environ["NOTES"],
    "published_at": os.environ["PUBLISHED_AT"],
}
with open(sys.argv[1], "w", encoding="utf-8") as fh:
    fh.write(json.dumps(meta, ensure_ascii=False, indent=2) + "\n")
PY
chmod 0644 "$meta_tmp"

# Atomic replace: only the latest package remains afterwards.
mv -f "$incoming" "$RELEASES_DIR/ZakChat-latest.apk"
mv -f "$meta_tmp" "$RELEASES_DIR/latest.json"
find "$RELEASES_DIR" -maxdepth 1 -type f -name '*.apk' ! -name 'ZakChat-latest.apk' -delete
find "$RELEASES_DIR" -maxdepth 1 -type f -name '.incoming-*' -delete

apk_count="$(find "$RELEASES_DIR" -maxdepth 1 -type f -name '*.apk' | wc -l | tr -d ' ')"
[[ "$apk_count" == "1" ]] || die "expected exactly 1 APK in $RELEASES_DIR, found $apk_count"
trap - EXIT

echo "INSTALLED versionName=$VERSION_NAME versionCode=$VERSION_CODE sha256=$SHA256 size=$SIZE dir=$RELEASES_DIR"
