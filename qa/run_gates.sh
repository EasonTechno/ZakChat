#!/usr/bin/env bash
# ZakChat WP-6 静态门禁 + 可选 HTTP 验收编排（只读/不写生产）。
#
# 用法：
#   ./qa/run_gates.sh                      # 只跑静态门禁（不访问网络）
#   QA_BASE_URL=http://127.0.0.1:8080 ./qa/run_gates.sh   # 额外跑 A/B HTTP 探针（dev/staging）
#   QA_BASE_URL=http://127.0.0.1:8080 QA_STRICT=1 ./qa/run_gates.sh  # WP 交付 Gate（PENDING 计 FAIL）
#   QA_TEST_SANDBOX=1 QA_BASE_URL=http://127.0.0.1:8080 ./qa/run_gates.sh  # 含真实沙箱工作区
#
# 安全：
# - 绝不默认访问生产 82.156.99.214（lib_http.py 会拒绝，除非显式 QA_ALLOW_PROD=1，勿在验收中开启）；
# - 不写死密钥/生产密码；不操作模拟器/真机；不修改代码/生产数据；证据/日志由调用者归档到 qa/evidence/<run-id>/。
set -uo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

fail=0
run_step() {
  local name="$1"; shift
  echo
  echo "===== [$name] $* ====="
  if "$@"; then
    echo "----- [$name] OK"
  else
    echo "----- [$name] FAILED (exit $?)"
    fail=1
  fi
}

echo "== ZakChat QA gates =="
echo "repo: $ROOT"
echo "date: $(date -Iseconds)"
echo "QA_BASE_URL: ${QA_BASE_URL:-<未设置：仅静态门禁>}"
echo "strict: ${QA_STRICT:-0}"

# ---------- 静态门禁 ----------
run_step "ui-policy" bash qa/check_ui_policy.sh
if [[ "${QA_ALLOW_KNOWN_BASELINE:-0}" == "1" || "${BASELINE_VISUAL:-0}" == "1" ]]; then
  run_step "no-virtual-copy (baseline)" bash qa/check_no_virtual_copy.sh --baseline
else
  run_step "no-virtual-copy" bash qa/check_no_virtual_copy.sh
fi
run_step "doc-drift" python3 qa/check_doc_drift.py

# ---------- HTTP 探针（仅当显式设置 QA_BASE_URL） ----------
if [[ -n "${QA_BASE_URL:-}" ]]; then
  if command -v python3 >/dev/null 2>&1; then
    strict_arg=""
    if [[ "${QA_STRICT:-0}" == "1" ]]; then strict_arg="--strict"; fi
    # shellcheck disable=SC2086
    run_step "smoke-a-leg" python3 qa/smoke_a_leg.py $strict_arg
    # shellcheck disable=SC2086
    run_step "smoke-b-leg" python3 qa/smoke_b_leg.py $strict_arg
  else
    echo "未找到 python3，跳过 HTTP 探针"; fail=1
  fi
else
  echo
  echo "-- 未设置 QA_BASE_URL：跳过 A/B HTTP 探针（如需执行：QA_BASE_URL=http://127.0.0.1:8080 ./qa/run_gates.sh）"
fi

echo
if [[ "$fail" -eq 0 ]]; then
  echo "== 全部执行步骤通过（或仅跳过） =="
  exit 0
fi
echo "== 存在失败步骤，见上方输出 =="
exit 1
