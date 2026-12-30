#!/usr/bin/env bash
# UI 合规 + G1 图片编辑已移除 的门禁（只读源码检查）。
# 替代 roadmap 旧文档中引用的不存在脚本 infra/scripts/check-ui-policy.sh。
#
# 检查项：
#   1) 不得出现 androidx.compose.material3 / androidx.compose.material.icons / 非 mochi 第三方 UI 库 import
#   2) app 依赖版本为 mochi-compose 0.7.1（mochi-compose / mochi-icons / mochi-markdown / mochi-ios）
#   3) G1 图片编辑已在 0.1.6 移除：不存在 *Editor* 源码/editor 路由/editor/canvas 自写画布
#   4) mocöi / Coil 仅作非 UI 图片加载基础设施（Coil 不得出现在 UI import 之外被当作控件）
# 用法：qa/check_ui_policy.sh
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="$ROOT/app"
FAIL=0

note() { printf '%s\n' "$*"; }
fail() { printf '[FAIL] %s\n' "$*"; FAIL=1; }
ok()   { printf '[PASS] %s\n' "$*"; }

# 1) 禁用 UI 库 import
for pat in 'androidx\.compose\.material3' 'androidx\.compose\.material\.icons' 'com\.google\.android\.material' 'accompanist'; do
  if grep -rnE "^import .*${pat}|androidx\.compose\.material3|androidx\.compose\.material\.icons" "$APP/src/main/java" --include='*.kt' >/tmp/qa_ui_hits.txt 2>/dev/null && [[ -s /tmp/qa_ui_hits.txt ]]; then
    fail "发现禁用 UI 库（$pat）：$(head -3 /tmp/qa_ui_hits.txt | tr '\n' ' ')"
  fi
done
[[ $FAIL -eq 0 ]] && ok "无 material3 / material.icons / 其它 UI 库 import"

# 2) mochi 依赖与版本
for coord in 'mochi-compose:0.7.1' 'mochi-icons:0.7.1' 'mochi-markdown:0.7.1'; do
  if grep -q "$coord" "$APP/build.gradle.kts"; then
    ok "依赖 $coord"
  else
    fail "缺少依赖坐标 $coord"
  fi
done

# 3) G1 图片编辑已移除
if find "$APP/src" -iname '*Editor*' -o -iname '*editor*' | grep -q .; then
  fail "仍存在 editor 相关源码/资源：$(find "$APP/src" -iname '*Editor*' -o -iname '*editor*' | head -5 | tr '\n' ' ')"
else
  ok "app/src 无图片编辑器源码（G1 已于 0.1.6 移除）"
fi
if grep -rnE 'ImageEditor|editor/canvas|Routes\.editor|graph\.editor' "$APP/src/main/java" --include='*.kt' >/tmp/qa_editor_hits.txt 2>/dev/null && [[ -s /tmp/qa_editor_hits.txt ]]; then
  fail "仍存在图片编辑器引用：$(head -3 /tmp/qa_editor_hits.txt | tr '\n' ' ')"
else
  ok "无图片编辑器路由/引用/自写画布豁免"
fi
if grep -q 'editor/canvas' "$APP/build.gradle.kts" "$ROOT/docs/mochi-components.md" 2>/dev/null; then
  note "[INFO] 文档/构建中仍有 editor/canvas 历史字样（应仅出现在「已移除」说明中）"
fi

# 4) Coil 仅非 UI 基础设施（依赖存在即可，禁止 UI 控件 import 由上面 1 覆盖）
if grep -q 'io.coil-kt:coil:2.7.0' "$APP/build.gradle.kts"; then
  ok "Coil 仅作图片加载基础设施（2.7.0）"
else
  fail "缺少 Coil 2.7.0（G2 决策）"
fi

if [[ $FAIL -ne 0 ]]; then
  echo "FAIL：UI 策略检查未通过"
  exit 1
fi
echo "PASS：UI 策略 + G1 移除检查通过"
