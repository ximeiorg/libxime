#!/usr/bin/env bash
# W0.5 按需套件：真实大词典/万象包/真实用户词库不进入 PR 必跑，显式提供目录才执行。
#
# 可选环境变量：
#   WUBI_DIR（或 RIME_WUBI_DIR） 公开 rime-wubi 2.2.2 解压目录 -> wubi
#   T9_DATA_DIR                 含 t9_pinyin/t9_pinyin.dict.yaml 的真实数据目录 -> t9_real
#   WANXIANG_DIR                万象基础包（含 wanxiang.schema.yaml、dicts/、lua/）-> wanxiang
# 未提供的套件明确打印 skip，不读取机器私有状态，不默认使用本机目录。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
FIX="$ROOT/tools/oracle-fixtures"

run_suite() {
  local label="$1" shared="$2" cases="$3" golden="$4" ledger="$5"
  echo "== W0.5 optional: $label =="
  "$FIX/check_golden.sh" "$shared" "$FIX/cases/$cases" "$FIX/golden/$golden" "$FIX/ledgers/$ledger"
}

WUBI_DIR="${WUBI_DIR:-${RIME_WUBI_DIR:-}}"
if [ -n "$WUBI_DIR" ]; then
  run_suite "real-wubi" "$WUBI_DIR" wubi.json wubi.jsonl wubi.json
else
  echo "skip real-wubi: WUBI_DIR 未设置"
fi

if [ -n "${T9_DATA_DIR:-}" ]; then
  run_suite "real-t9" "$T9_DATA_DIR" t9_real.json t9_real.jsonl t9_real.json
else
  echo "skip real-t9: T9_DATA_DIR 未设置"
fi

if [ -n "${WANXIANG_DIR:-}" ]; then
  WORK="$(mktemp -d "${TMPDIR:-/tmp}/xime-w0-wanxiang-XXXXXX")"
  trap 'rm -rf "$WORK"' EXIT
  mkdir -p "$WORK/wanxiang"
  cp -R "$WANXIANG_DIR/." "$WORK/wanxiang/"
  rm -rf "$WORK/wanxiang/custom"
  mkdir -p "$WORK/wanxiang/build"
  cp "$WORK/wanxiang/default.yaml" "$WORK/wanxiang/build/default.yaml"
  run_suite "wanxiang" "$WORK/wanxiang" wanxiang.json wanxiang.jsonl wanxiang.json
else
  echo "skip wanxiang: WANXIANG_DIR 未设置"
fi
