#!/usr/bin/env bash
# 第三方方案格式/词典/配置验收。
#
# 用法：
#   tools/verify-third-party.sh [rime-wanxiang-base.zip] [full_compiled.zip]
#
# 覆盖：
#   1. full_compiled/build 下所有 prism/table/reverse 可读；
#   2. wanxiang dicts 可编译为 table/prism；
#   3. schema/custom YAML 可加载。
# 不覆盖：Lua/OpenCC/MNN 相关运行时行为。
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BASE_ZIP="${1:-$HOME/Downloads/rime-wanxiang-base.zip}"
FULL_ZIP="${2:-$HOME/Downloads/full_compiled.zip}"
DEST="${DEST:-$ROOT/target/fixtures}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"

rm -rf "$DEST/full_compiled" "$DEST/wanxiang"
mkdir -p "$DEST/full_compiled" "$DEST/wanxiang"
unzip -q -o "$FULL_ZIP" -d "$DEST/full_compiled"
unzip -q -o "$BASE_ZIP" -d "$DEST/wanxiang"

echo "== prebuilt binaries =="
cargo run --release -q -p storage --example verify_third_party -- "$DEST/full_compiled/build"

echo "== schema YAML =="
cargo run --release -q -p config --example load_schema -- \
  "$DEST/wanxiang/wanxiang.schema.yaml" \
  "$DEST/wanxiang/wanxiang_abbrev.schema.yaml" \
  "$DEST/full_compiled/rime_ice.schema.yaml" \
  "$DEST/full_compiled/t9.schema.yaml" \
  "$DEST/full_compiled/double_pinyin.schema.yaml"

echo "== dictionaries =="
mkdir -p "$DEST/wanxiang/build"
for dict in cuoyin duoyin mixed t9_abbrev zi en mingren yiren diming; do
  cargo run --release -q -p dict --example compile_dict -- \
    "$DEST/wanxiang/dicts/$dict.dict.yaml" "$DEST/wanxiang/build"
done

echo "== engine dictionary typing =="
cargo run --release -q -p dict --example engine_type -- \
  "$DEST/full_compiled/build/rime_ice.table.bin" \
  "$DEST/full_compiled/build/rime_ice.prism.bin" nihao | tee /tmp/xime-engine-type.txt
grep -q '你好' /tmp/xime-engine-type.txt

echo "== jichu (large) =="
if [ "${INCLUDE_JICHU:-1}" = "1" ]; then
  cargo run --release -q -p dict --example compile_dict -- \
    "$DEST/wanxiang/dicts/jichu.dict.yaml" "$DEST/wanxiang/build"
fi
