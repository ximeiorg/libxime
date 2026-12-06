#!/usr/bin/env bash
# 编译 librime 对齐基准生成器。
#
# 需要：clang/cc、librime 的头文件与动态库。
# 默认使用同级 libximecore 里预编译的 librime：
#   ../../libximecore/librime/dist
# 也可用 RIME_DIST 指定目录（含 include/ 与 lib/）。
set -euo pipefail

cd "$(dirname "$0")"
RIME_DIST="${RIME_DIST:-$(cd ../../../libximecore/librime/dist 2>/dev/null && pwd || true)}"

if [ -z "${RIME_DIST}" ] || [ ! -d "${RIME_DIST}/include" ]; then
  echo "找不到 librime：请设置 RIME_DIST 指向含 include/ 与 lib/ 的目录" >&2
  exit 1
fi

cc -std=c11 -O2 \
  -I"${RIME_DIST}/include" \
  oracle.c \
  -L"${RIME_DIST}/lib" -lrime \
  -Wl,-rpath,"${RIME_DIST}/lib" \
  -o oracle

echo "已生成 $(pwd)/oracle"
