#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
CARGO_TARGET_DIR="$PWD/target" cargo build -p xime-jni
out="target/jni-smoke"
rm -rf "$out"
mkdir -p "$out"
javac -d "$out" $(find tools/jni_smoke -name "*.java")
java -Djava.library.path=target/debug -cp "$out" com.kingzcheung.xime.rime.RimeEngine
