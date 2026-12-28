#!/usr/bin/env bash
# Local self-test for infra/scripts/install-apk.sh (no network / no server).
# Verifies: metadata written, old APKs deleted (only one left), sha256/size
# checks reject tampering without changing the live release, rollback works.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
INSTALL="$ROOT/infra/scripts/install-apk.sh"
TMP="$(mktemp -d "${TMPDIR:-/tmp}/zakchat-install-test-XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
DIR="$TMP/releases"

sha_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | awk '{print $1}'; else shasum -a 256 "$1" | awk '{print $1}'; fi
}
size_of() { wc -c < "$1" | tr -d ' '; }
install_apk() {
  local apk="$1" name="$2" code="$3" notes="$4"
  bash "$INSTALL" --apk "$apk" --version-name "$name" --version-code "$code" \
    --sha256 "$(sha_of "$apk")" --size "$(size_of "$apk")" --notes "$notes" \
    --releases-dir "$DIR" --published-at "2026-12-28T12:00:00Z"
}
check_meta() {
  local name="$1" code="$2" sha="$3" size="$4" notes="$5"
  NAME="$name" CODE="$code" SHA="$sha" SIZE="$size" NOTES="$notes" DIR="$DIR" python3 - <<'PY'
import json, os
meta = json.load(open(os.path.join(os.environ["DIR"], "latest.json"), encoding="utf-8"))
assert meta["versionName"] == os.environ["NAME"], meta
assert meta["versionCode"] == int(os.environ["CODE"]), meta
assert meta["sha256"] == os.environ["SHA"], meta
assert meta["size"] == int(os.environ["SIZE"]), meta
assert meta["notes"] == os.environ["NOTES"], meta
assert meta["published_at"] == "2026-12-28T12:00:00Z", meta
files = [f for f in os.listdir(os.environ["DIR"]) if f.endswith(".apk")]
assert files == ["ZakChat-latest.apk"], files
apk = open(os.path.join(os.environ["DIR"], "ZakChat-latest.apk"), "rb").read()
assert len(apk) == int(os.environ["SIZE"]), len(apk)
PY
}

# 1) First release
printf 'apk-v1-bytes' > "$TMP/v1.apk"
install_apk "$TMP/v1.apk" "0.1.5" 6 "首个版本"
check_meta "0.1.5" 6 "$(sha_of "$TMP/v1.apk")" "$(size_of "$TMP/v1.apk")" "首个版本"
cp "$DIR/ZakChat-latest.apk" "$TMP/downloaded-v1.apk"
[[ "$(sha_of "$TMP/downloaded-v1.apk")" == "$(sha_of "$TMP/v1.apk")" ]]

# 2) New release replaces latest and deletes any stale APK package
printf 'stale-0914-package' > "$DIR/ZakChat-0.1.4-hands.apk"
printf 'apk-v2-bytes-longer-payload' > "$TMP/v2.apk"
install_apk "$TMP/v2.apk" "0.1.6" 7 "第二版 notes"
check_meta "0.1.6" 7 "$(sha_of "$TMP/v2.apk")" "$(size_of "$TMP/v2.apk")" "第二版 notes"
[[ ! -e "$DIR/ZakChat-0.1.4-hands.apk" ]]
cmp -s "$DIR/ZakChat-latest.apk" "$TMP/v2.apk"

# 3) Tampered metadata is rejected and does not disturb the live release
printf 'tampered' > "$TMP/bad.apk"
if bash "$INSTALL" --apk "$TMP/bad.apk" --version-name "9.9.9" --version-code 99 \
  --sha256 "$(printf '0%.0s' {1..64})" --size "$(size_of "$TMP/bad.apk")" \
  --notes "bad" --releases-dir "$DIR" >/dev/null 2>&1; then
  echo "FAIL: tampered sha256 was accepted" >&2; exit 1
fi
check_meta "0.1.6" 7 "$(sha_of "$TMP/v2.apk")" "$(size_of "$TMP/v2.apk")" "第二版 notes"

# 4) Wrong declared size is rejected
if bash "$INSTALL" --apk "$TMP/v1.apk" --version-name "0.1.5" --version-code 6 \
  --sha256 "$(sha_of "$TMP/v1.apk")" --size 999999 --notes "bad" \
  --releases-dir "$DIR" >/dev/null 2>&1; then
  echo "FAIL: wrong size was accepted" >&2; exit 1
fi
check_meta "0.1.6" 7 "$(sha_of "$TMP/v2.apk")" "$(size_of "$TMP/v2.apk")" "第二版 notes"

# 5) Rollback = re-publishing the previous APK; still only one package kept
install_apk "$TMP/v1.apk" "0.1.5" 6 "回滚到 0.1.5"
check_meta "0.1.5" 6 "$(sha_of "$TMP/v1.apk")" "$(size_of "$TMP/v1.apk")" "回滚到 0.1.5"

echo "RELEASE_INSTALL_TEST_OK"
