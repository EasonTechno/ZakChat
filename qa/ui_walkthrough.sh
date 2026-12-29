#!/usr/bin/env bash
# ZakChat A/B 人工走查采集助手（截图 / 录屏 / UI dump）。
# 只操作指定 emulator（默认要求 emulator-*），不做任何生产/签名操作。
#
# 用法：
#   QA_ANDROID_SERIAL=emulator-5554 QA_RUN_ID=20261229-wp6-ab ./qa/ui_walkthrough.sh env
#   QA_ANDROID_SERIAL=emulator-5554 QA_RUN_ID=20261229-wp6-ab ./qa/ui_walkthrough.sh open
#   QA_ANDROID_SERIAL=emulator-5554 QA_RUN_ID=20261229-wp6-ab ./qa/ui_walkthrough.sh shot J01-A-01-login
#   QA_ANDROID_SERIAL=emulator-5554 QA_RUN_ID=20261229-wp6-ab ./qa/ui_walkthrough.sh ui J01-A-01-login
#   QA_ANDROID_SERIAL=emulator-5554 QA_RUN_ID=20261229-wp6-ab ./qa/ui_walkthrough.sh rec-start J07-A
#   QA_ANDROID_SERIAL=emulator-5554 QA_RUN_ID=20261229-wp6-ab ./qa/ui_walkthrough.sh rec-pull J07-A
# 证据目录：qa/evidence/<QA_RUN_ID>/<name>.{png,xml,mp4}
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUN_ID="${QA_RUN_ID:-$(date +%Y%m%d-%H%M)-manual}"
EVID="${QA_EVIDENCE_DIR:-$ROOT/qa/evidence/$RUN_ID}"
PKG="${QA_PACKAGE:-com.zakchat.android}"

usage() {
  sed -n '2,20p' "$0" | sed 's/^# \{0,1\}//'
}

require_serial() {
  local serial="${QA_ANDROID_SERIAL:-}"
  if [[ -z "$serial" ]]; then
    echo "错误：请设置 QA_ANDROID_SERIAL（例如 emulator-5554）。" >&2
    exit 2
  fi
  if [[ "$serial" != emulator-* && "${QA_ALLOW_PHYSICAL:-0}" != "1" ]]; then
    echo "错误：默认只允许 emulator-*（当前 $serial）。如已获准使用真机请显式 QA_ALLOW_PHYSICAL=1。" >&2
    exit 2
  fi
  if ! command -v adb >/dev/null 2>&1; then
    echo "错误：未找到 adb。" >&2
    exit 2
  fi
  echo "$serial"
}

ensure_dir() { mkdir -p "$EVID"; }

# 输出文件路径：<name> 可包含旅程/腿子目录（如 J07-text/A/J07-A-01-send-text）；自动建父目录。
out_path() {
  local ext="$1" name="$2"
  local out="$EVID/${name}.${ext}"
  mkdir -p "$(dirname "$out")"
  echo "$out"
}

cmd="${1:-help}"
shift || true

case "$cmd" in
  help|-h|--help)
    usage
    ;;
  env)
    serial="$(require_serial)"
    ensure_dir
    {
      echo "# QA 走查环境记录"
      echo
      echo "- run_id: $RUN_ID"
      echo "- date: $(date -Iseconds)"
      echo "- base_url: ${QA_BASE_URL:-<未设置>}"
      echo "- app_version: ${QA_APP_VERSION:-0.1.7}"
      echo "- tester: ${QA_TESTER:-<填写>}"
      echo "- serial: $serial"
      echo "- device: $(adb -s "$serial" shell getprop ro.product.model 2>/dev/null | tr -d '\r')"
      echo "- android: $(adb -s "$serial" shell getprop ro.build.version.release 2>/dev/null | tr -d '\r') (API $(adb -s "$serial" shell getprop ro.build.version.sdk 2>/dev/null | tr -d '\r'))"
      echo "- build_fingerprint: $(adb -s "$serial" shell getprop ro.build.fingerprint 2>/dev/null | tr -d '\r')"
      echo "- app_version_installed: $(adb -s "$serial" shell dumpsys package "$PKG" 2>/dev/null | grep -m1 versionName | tr -d '\r' || true)"
      echo "- evidence_dir: qa/evidence/$RUN_ID"
      echo
      echo "> 不记录任何口令/Token/API Key；证据目录默认不入库，由 Chief 汇总到验收包。"
    } > "$EVID/env.md"
    echo "已写入 $EVID/env.md"
    ;;
  open)
    serial="$(require_serial)"
    adb -s "$serial" shell am start -n "$PKG/.MainActivity" >/dev/null
    echo "已启动 $PKG/.MainActivity"
    ;;
  shot)
    name="${1:?用法: shot <name>（例如 J01-auth/A/J01-A-01-login）}"
    serial="$(require_serial)"
    ensure_dir
    out="$(out_path png "$name")"
    adb -s "$serial" exec-out screencap -p > "$out"
    echo "$out"
    ;;
  ui)
    name="${1:?用法: ui <name>（例如 J01-auth/A/J01-A-02-register）}"
    serial="$(require_serial)"
    ensure_dir
    out="$(out_path xml "$name")"
    if adb -s "$serial" exec-out uiautomator dump /dev/tty > "$out" 2>/dev/null && [[ -s "$out" ]] && grep -q '<hierarchy' "$out"; then
      :
    else
      adb -s "$serial" shell uiautomator dump /sdcard/qa-ui.xml >/dev/null 2>&1 || true
      adb -s "$serial" exec-out cat /sdcard/qa-ui.xml > "$out" 2>/dev/null || true
      adb -s "$serial" shell rm -f /sdcard/qa-ui.xml >/dev/null 2>&1 || true
    fi
    echo "$out"
    ;;
  rec-start)
    name="${1:?用法: rec-start <name>（例如 J25-vc-group/B/J25-B-03-group-banner-exit）}"
    serial="$(require_serial)"
    ensure_dir
    limit="${QA_REC_LIMIT:-60}"
    dev_name="${name//\//__}"
    adb -s "$serial" shell screenrecord --time-limit "$limit" "/sdcard/qa-${dev_name}.mp4" >/dev/null 2>&1 &
    echo "已开始录屏（最长 ${limit}s）：/sdcard/qa-${dev_name}.mp4（拉取用 rec-pull ${name}）"
    ;;
  rec-pull)
    name="${1:?用法: rec-pull <name>}"
    serial="$(require_serial)"
    ensure_dir
    dev_name="${name//\//__}"
    out="$(out_path mp4 "$name")"
    adb -s "$serial" exec-out cat "/sdcard/qa-${dev_name}.mp4" > "$out"
    adb -s "$serial" shell rm -f "/sdcard/qa-${dev_name}.mp4" >/dev/null 2>&1 || true
    echo "$out"
    ;;
  steps)
    cat <<'EOF'
证据命名：<旅程目录>/<A|B>/<旅程编号>-<A|B>-<两位步骤序号>-<描述>.<png|mp4|xml>
示例：
  shot J01-auth/A/J01-A-01-register
  shot J23-vc-panel/A/J23-A-01-profile-avatar-tap
  shot J24-vc-impersonate/B/J24-B-02-imp-image
  shot J26-vc-ai/B/J26-B-02-ai-image
清单与预期见 docs/walkthrough/journeys.md、evidence-naming.md 与 screenshot-manifest.md。
EOF
    ;;
  *)
    echo "未知命令：$cmd" >&2
    usage >&2
    exit 2
    ;;
esac
