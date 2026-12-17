#!/usr/bin/env bash
# W0.5 快速差分：用已冻结的 C++ oracle golden trace 驱动 Rust 侧部署与逐步比较。
# 不编译参考实现，可用于每个 PR；大模型/真实用户数据见 check_optional.sh。
#
# 用法: check_golden.sh <shared_dir> <cases.json> <golden.jsonl> [ledger.json]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
SHARED="${1:?shared_dir required}"
CASES="${2:?cases.json required}"
GOLDEN="${3:?golden.jsonl required}"
LEDGER="${4:-}"

[ -d "$SHARED" ] || { echo "shared_dir 不存在: $SHARED" >&2; exit 2; }
[ -f "$CASES" ] || { echo "cases 不存在: $CASES" >&2; exit 2; }
[ -f "$GOLDEN" ] || { echo "golden trace 不存在: $GOLDEN" >&2; exit 2; }
[ -z "$LEDGER" ] || [ -f "$LEDGER" ] || { echo "ledger 不存在: $LEDGER" >&2; exit 2; }

WORK="$(mktemp -d "${TMPDIR:-/tmp}/xime-w0-golden-XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/data"
cp -R "$SHARED/." "$WORK/data/"
rm -rf "$WORK/data"/*.userdb "$WORK/data"/*.userdb-wal "$WORK/data"/*.userdb.bak \
  "$WORK/data"/installation.yaml 2>/dev/null || true

cd "$ROOT"
ARGS=(--cases "$CASES" --dir "$WORK/data" --trace "$GOLDEN")
if [ -n "$LEDGER" ]; then
  ARGS+=(--ledger "$LEDGER")
fi
cargo run --quiet -p oracle-diff --bin oracle-diff -- "${ARGS[@]}"
