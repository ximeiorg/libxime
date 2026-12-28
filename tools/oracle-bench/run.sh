#!/usr/bin/env bash
# W8.1 基准入口：以 oracle 场景校验 M6 预算，并输出 wubi 冷键诊断。
#
# 用法: tools/oracle-bench/run.sh [SYNTHETIC_DIR] [REAL_DATA_DIR]
# 默认真实数据目录可用 XIME_REAL_DATA_DIR 覆盖；不存在时仅跑 synthetic。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FIX="$ROOT/tools/oracle-fixtures"
TARGET_DIR="$(cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
BENCH="$TARGET_DIR/release/oracle-bench"
cargo build --quiet --offline --release -p oracle-bench

SYNTHETIC="${1:-/tmp/w0-fixtures/synthetic}"
REAL_DATA="${2:-${XIME_REAL_DATA_DIR:-$HOME/StudioProjects/Xime/app/src/main/assets/rime}}"

WORK="$(mktemp -d "${TMPDIR:-/tmp}/xime-bench-XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

if [ ! -f "$SYNTHETIC/default.yaml" ]; then
  python3 "$FIX/build_fixtures.py" "$WORK/fixtures"
  SYNTHETIC="$WORK/fixtures/synthetic"
fi
cp -R "$SYNTHETIC" "$WORK/synthetic"
echo "== synthetic =="
"$BENCH" --cases "$FIX/cases/synthetic.json" --dir "$WORK/synthetic" \
  --iterations 3 --warmup 1 --sessions 64 --json "$WORK/synthetic.json"

if [ -f "$REAL_DATA/default.yaml" ] && [ -f "$REAL_DATA/t9_pinyin.schema.yaml" ]; then
  cp -R "$REAL_DATA" "$WORK/real"
  python3 - "$WORK/real/default.yaml" <<'PY'
import sys
p = sys.argv[1]
s = open(p).read()
if "t9_pinyin" not in s:
    s = s.replace("  - schema: pinyin_simp\n", "  - schema: pinyin_simp\n  - schema: t9_pinyin\n", 1)
    open(p, "w").write(s)
PY
  echo "== t9_real =="
  "$BENCH" --cases "$FIX/cases/t9_real.json" --dir "$WORK/real" \
    --iterations 2 --warmup 1 --sessions 32 --json "$WORK/t9_real.json"
  echo "== wubi 诊断（不计入 W8.1 预算，冷键首次词典翻译开销）=="
  "$BENCH" --cases "$FIX/cases/wubi.json" --dir "$WORK/real" \
    --iterations 1 --warmup 0 --sessions 0 --no-deploy --json "$WORK/wubi.json" || true
fi
