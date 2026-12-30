#!/usr/bin/env bash
# VC-01 / owner 追加第 4 条门禁：普通 UI 路径不得出现「虚拟联系人 / AI 专属代发」等文案。
#
# 规则：扫描 app/src/main/java/com/zakchat/android/ui 下 Kotlin 源文件中**双引号字符串字面量**里的
# 虚拟联系人专属词；允许清单仅为：
#   - ui/screens/VirtualContactScreens.kt （隐藏创建向导/口令页/控制面板，属于面板流程）
#   - ui/screens/ImpersonationScreen.kt  （POV 虚拟联系人视角页面）
# 面板/口令/创建流程之外的普通聊天、会话列表、联系人、群聊、朋友圈、资料、设置、通知、AI 设置必须 0 命中。
#
# 0.1.7 基线已知 1 处：AiSettingsScreen.kt:283「主页智能建议与虚拟联系人共用」（VC-01，待 WP-5/WP-3 修复）。
# 用法：
#   qa/check_no_virtual_copy.sh               # 严格门禁：任何命中（含已知基线）退出码 1；0 命中退出码 0
#   qa/check_no_virtual_copy.sh --baseline    # 0.1.7 基线对照：仅当命中恰好是已知那一行时退出码 0（WARN）；WP-5 修复后不带 --baseline 也必须 0
set -euo pipefail
ALLOW_BASELINE="${QA_ALLOW_KNOWN_BASELINE:-0}"
if [[ "${1:-}" == "--baseline" ]]; then ALLOW_BASELINE=1; fi
KNOWN_BASELINE_RE='AiSettingsScreen\.kt:283:.*主页智能建议与虚拟联系人共用' 
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
UI_DIR="$ROOT/app/src/main/java/com/zakchat/android/ui"

if [[ ! -d "$UI_DIR" ]]; then
  echo "未找到 UI 目录：$UI_DIR" >&2
  exit 2
fi

hits="$(
  grep -rnE '"[^"]*(虚拟联系人|虚拟账号|自动回复|代发|以它身份|它说话|机器人)[^"]*"' "$UI_DIR" \
    --include='*.kt' 2>/dev/null \
    | grep -v '/ui/screens/VirtualContactScreens.kt:' \
    | grep -v '/ui/screens/ImpersonationScreen.kt:' \
    || true
)"

if [[ -n "$hits" ]]; then
  other_hits="$(printf '%s\n' "$hits" | grep -vE "$KNOWN_BASELINE_RE" || true)"
  if [[ "$ALLOW_BASELINE" == "1" && -z "$other_hits" ]]; then
    echo "WARN VC-01（baseline）：仅命中 0.1.7 已知基线 1 处（AiSettingsScreen.kt:283），其余普通 UI 路径 0 命中。"
    echo "$hits"
    echo "提示：WP-5/VC-01 修复后请执行不带 --baseline 的严格门禁。"
    exit 0
  fi
  echo "FAIL VC-01：普通 UI 路径存在虚拟联系人专属文案（应仅在控制面板/创建/口令页出现）："
  echo "$hits"
  if [[ "$ALLOW_BASELINE" == "1" && -n "$other_hits" ]]; then
    echo
    echo "（--baseline 仅允许 AiSettingsScreen.kt:283 已知基线；以下为新增命中：）"
    echo "$other_hits"
  fi
  echo
  echo "修复提示：把文案改为中性通用表述（例如 AI 设置页脚改为「一个人一套 Key，主页智能建议与 AI 功能共用。」），"
  echo "并补充截图走查证据到 docs/walkthrough/wp/wp-5-virtual.md。"
  exit 1
fi

echo "PASS VC-01：普通 UI 路径 0 处虚拟联系人专属文案（面板/创建/口令/POV 页除外）。"

# 附加提示（不阻塞）：普通 UI 中涉及 AI 的可见文案清单，供走查核对是否属于通用 AI 功能（如「AI 设置」「AI 建议」）。
echo "--- 参考：普通 UI 中 AI 文案出现位置（人工确认属于通用 AI 功能而非虚拟联系人提示） ---"
grep -rnE '"[^"]*AI[^"]*"' "$UI_DIR" --include='*.kt' 2>/dev/null \
  | grep -v '/ui/screens/VirtualContactScreens.kt:' \
  | grep -v '/ui/screens/ImpersonationScreen.kt:' \
  | head -40 || true
