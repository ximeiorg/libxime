#!/usr/bin/env bash
# 用 C++ 版 librime 重新生成候选基准（crates/api/tests/data/*.librime.json）。
#
# 用法: ./tools/align/update-golden.sh <rime-wubi-2.2.2 解压目录>
#
# 需要 librime（默认取同级 libximecore 里预编译的 dist，可用 RIME_DIST 覆盖）。
set -euo pipefail

PKG="${1:?用法: update-golden.sh <rime-wubi 目录>}"
cd "$(dirname "$0")/.."
ROOT="$(cd .. && pwd)"

"$ROOT/tools/librime-oracle/build.sh"

USER_DIR="$(mktemp -d)"
trap 'rm -rf "$USER_DIR"' EXIT
cp -R "$PKG"/. "$USER_DIR"/
rm -rf "$USER_DIR/build"

# 编码表：固定种子从码表随机抽 1000 条（与测试共用同一份，见 sample-codes.py）。
CODES_FILE="$ROOT/crates/api/tests/data/rime-wubi-2.2.2.codes.txt"
"$ROOT/tools/align/sample-codes.py" "$PKG" 1000 "$CODES_FILE"
"$ROOT/tools/librime-oracle/oracle" "$USER_DIR" wubi86 --codes-file "$CODES_FILE" \
  > "$ROOT/crates/api/tests/data/rime-wubi-2.2.2.librime.json"

echo "已更新 crates/api/tests/data/rime-wubi-2.2.2.librime.json"
