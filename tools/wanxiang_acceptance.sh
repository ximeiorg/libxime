#!/usr/bin/env bash
# 万象 Lua 脚本的 Rust 运行时验收（需要 WANXIANG_LUA 指向解包目录）。
set -euo pipefail
cd "$(dirname "$0")/.."

if [ -z "${WANXIANG_LUA:-}" ]; then
  echo "WANXIANG_LUA is required (path to a wanxiang lua directory)" >&2
  exit 2
fi

export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

SOURCE="${WANXIANG_LUA%/}"
if [ "$(basename "$SOURCE")" = "lua" ]; then
  ROOT="$(dirname "$SOURCE")"
else
  ROOT="$SOURCE"
  SOURCE="$SOURCE/lua"
fi

echo "==> super_filter"
WANXIANG_LUA="$ROOT" cargo test -p plugin-lua wanxiang_super_filter_smoke -- --ignored --nocapture

echo "==> scripts and auto_phrase"
WANXIANG_LUA="$SOURCE" cargo test -p plugin-lua --test wanxiang_compat_test -- --ignored --nocapture

echo "==> partial_commit"
WANXIANG_LUA="$SOURCE" cargo test -p api --test wanxiang_partial_commit -- --ignored --nocapture

echo "==> wanxiang compatibility"
WANXIANG_LUA="$SOURCE" cargo test -p api --test wanxiang_compat -- --ignored --nocapture

echo "==> super_lookup"
WANXIANG_LUA="$SOURCE" cargo test -p api --test api_session_test wanxiang_super_lookup_initializes_and_translates -- --ignored --nocapture

if [ -n "${WANXIANG_ROOT:-}" ]; then
  echo "==> full schema switch"
  WANXIANG_ROOT="$WANXIANG_ROOT" cargo test -p api --test wanxiang_full_switch -- --ignored --nocapture
fi
