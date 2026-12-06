#!/usr/bin/env bash
# 把交叉编译出的 JNI 库复制进 Android 工程（默认 app/src/main/jniLibs）。
set -euo pipefail
cd "$(dirname "$0")/.."

TARGET_DIR="${1:-${XIME_APP_JNILIBS:-}}"
if [ -z "$TARGET_DIR" ]; then
  echo "usage: tools/install_android_libs.sh /path/to/app/src/main/jniLibs" >&2
  exit 2
fi
if [ ! -d "$TARGET_DIR" ]; then
  echo "not a directory: $TARGET_DIR" >&2
  exit 2
fi

for abi in aarch64-linux-android x86_64-linux-android; do
  lib="target/$abi/debug/libxime_jni.so"
  if [ ! -f "$lib" ]; then
    echo "missing $lib; run tools/android_build.sh first" >&2
    exit 2
  fi
  mkdir -p "$TARGET_DIR/$abi"
  cp "$lib" "$TARGET_DIR/$abi/libxime_jni.so"
  cp "$lib" "$TARGET_DIR/$abi/librime_jni.so"
  echo "installed $abi -> $TARGET_DIR/$abi"
done
