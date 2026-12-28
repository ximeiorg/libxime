#!/usr/bin/env bash
# W7.11 真实 T9 场景实时差分：同一份数据目录分别驱动 C++ oracle 与 libxime。
#
# 用法: T9_DATA_DIR=<含 t9_pinyin.schema.yaml、pinyin_simp.dict.yaml 与 default.yaml 的目录> \
#       tools/oracle-fixtures/check_t9_live_diff.sh
# 需要 tools/oracle/build/rime_oracle（tools/oracle/build.sh 构建）；未设置 T9_DATA_DIR 时跳过。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FIX="$ROOT/tools/oracle-fixtures"

if [ -z "${T9_DATA_DIR:-}" ]; then
  echo "skip real-t9 live diff: T9_DATA_DIR 未设置"
  exit 0
fi
if [ ! -x "$ROOT/tools/oracle/build/rime_oracle" ]; then
  echo "skip real-t9 live diff: 缺少 C++ oracle，请先运行 tools/oracle/build.sh" >&2
  exit 2
fi
[ -f "$T9_DATA_DIR/default.yaml" ] || {
  echo "T9_DATA_DIR 需含 default.yaml（含 schema_list 与 punctuator 预设）" >&2
  exit 2
}

WORK="$(mktemp -d "${TMPDIR:-/tmp}/xime-t9-live-XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
cp -R "$T9_DATA_DIR/." "$WORK/"
rm -f "$WORK"/*.userdb "$WORK"/*.userdb-wal "$WORK"/*.userdb.bak "$WORK"/installation.yaml 2>/dev/null || true

"$ROOT/tools/oracle/run-diff.sh" "$WORK" "$FIX/cases/t9_real.json" \
  --ledger "$FIX/ledgers/t9_real_live.json"
