#!/usr/bin/env bash
# 真实数据验收：五笔词典 + WFQ 词频 + 邻键纠错。
set -euo pipefail
cd "$(dirname "$0")/.."

if [ -z "${XIME_WUBI_DICT:-}" ] || [ -z "${XIME_WUBI_FREQ:-}" ]; then
  echo "XIME_WUBI_DICT and XIME_WUBI_FREQ are required" >&2
  exit 2
fi

export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

if [ -n "${XIME_WUBI_ASSETS:-}" ]; then
  echo "==> wubi schema"
  cargo test -p api --test wubi_correction real_wubi_schema_switches_and_translates -- --ignored --nocapture
fi

echo "==> wubi freq table"
cargo test -p plugin-correction real_wubi_freq_table_loads -- --ignored --nocapture

echo "==> wubi correction"
cargo test -p api --test wubi_correction -- --ignored --nocapture

echo "==> wubi reverse"
cargo test -p api --test wubi_correction real_wubi_reverse_lookup -- --ignored --nocapture
