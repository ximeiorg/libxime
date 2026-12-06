#!/usr/bin/env bash
# 交叉编译 Android JNI 动态库（默认 arm64-v8a + x86_64）。
set -euo pipefail
cd "$(dirname "$0")/.."

NDK="${ANDROID_NDK_HOME:-$HOME/Library/Android/sdk/ndk/29.0.14206865}"
TOOLCHAIN="$NDK/toolchains/llvm/prebuilt/darwin-x86_64/bin"
if [ ! -d "$TOOLCHAIN" ]; then
  echo "NDK toolchain not found: $TOOLCHAIN" >&2
  exit 1
fi
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
PROFILE="${PROFILE:-debug}"
if [ "$PROFILE" = "release" ]; then
  BUILD_FLAGS=--release
else
  BUILD_FLAGS=
fi

build_target() {
  local target="$1" clang="$2"
  echo "==> $target"
  local linker_var="CARGO_TARGET_$(echo "$target" | tr 'a-z-' 'A-Z_')_LINKER"
  local cc_var="CC_${target//-/_}"
  env "$linker_var=$TOOLCHAIN/$clang" "$cc_var=$TOOLCHAIN/$clang" \
    cargo build -p xime-jni --target "$target" $BUILD_FLAGS
  local so="target/$target/$PROFILE/libxime_jni.so"
  # Android 旧入口仍按 System.loadLibrary("rime_jni") 加载；保留兼容文件名。
  cp "$so" "target/$target/$PROFILE/librime_jni.so"
  file "$so"
  "$TOOLCHAIN/llvm-nm" -D "$so" | grep -c Java_
}

build_target aarch64-linux-android aarch64-linux-android21-clang
build_target x86_64-linux-android x86_64-linux-android21-clang
