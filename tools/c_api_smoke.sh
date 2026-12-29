#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"

cargo build -p xime-jni
dir="$(mktemp -d)"
trap 'rm -rf "$dir"' EXIT
cat > "$dir/smoke.schema.yaml" <<'YAML'
schema:
  schema_id: smoke
  name: Smoke
translator:
  dictionary: smoke
YAML
cat > "$dir/smoke.dict.yaml" <<'YAML'
---
name: smoke
version: "1"
sort: original
...
你	ni	10
YAML
cat > "$dir/default.yaml" <<'YAML'
schema_list:
  - schema: smoke
YAML

case "$(uname -s)" in
  Darwin) lib="$CARGO_TARGET_DIR/debug/libxime_jni.dylib" ;;
  *) lib="$CARGO_TARGET_DIR/debug/libxime_jni.so" ;;
esac
# Keep both the static archive and dylib path available to the linker.
if [ ! -f "$lib" ]; then
  echo "missing JNI library: $lib" >&2
  exit 1
fi
cc -std=c11 -Wall -Wextra -Iinclude tools/c_api_smoke.c "$lib" \
  -Wl,-rpath,"$CARGO_TARGET_DIR/debug" -o "$CARGO_TARGET_DIR/c_api_smoke"
"$CARGO_TARGET_DIR/c_api_smoke" "$dir"
