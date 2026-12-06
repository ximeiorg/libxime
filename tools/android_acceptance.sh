#!/usr/bin/env bash
# Android 交付前本地可执行验收：Rust 测试/静态检查 + 宿主 JVM JNI + Android 交叉编译。
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

echo "==> cargo test --workspace"
cargo test --workspace --quiet

echo "==> cargo clippy"
cargo clippy --workspace --all-targets -- -D warnings

echo "==> cargo fmt --check"
cargo fmt --all -- --check

echo "==> JNI smoke (host JVM)"
./tools/jni_smoke.sh

echo "==> C API smoke (native C compiler)"
./tools/c_api_smoke.sh

echo "==> Android cross build"
./tools/android_build.sh

echo "android acceptance: ok"
