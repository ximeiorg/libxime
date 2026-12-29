# Xime

纯 Rust 输入法引擎，提供 Android JNI 与 C ABI 两套接口。核心能力包括拼音/型码输入、
T9 九宫格、Lua 插件、预测、纠错与语法模型，不依赖 C/C++ 运行时。

## 状态

| 项目 | 结果 |
|---|---|
| Rust 工作区测试 | 1329 passed / 32 ignored |
| Clippy | 0 warning |
| 格式检查 | `cargo fmt --check` 通过 |
| Android 目标 | `aarch64-linux-android`、`x86_64-linux-android` |

MNN 神经校正不在当前范围内。Android 真机验收按计划暂缓，宿主 JVM 与交叉编译冒烟已覆盖。

## 结构

```text
crates/
  common/ config/ algo/ storage/ dict/ engine/
  gears/ levers/ api/
  plugin-t9/ plugin-lua/ plugin-octagram/ plugin-predict/ plugin-correction/
  jni/
xime                根包
include/xime_api.h  C ABI 头文件
tools/              JNI / Android / 第三方验收入口
local_docs/         设计与验收文档
```

磁盘文件方面，保持既有用户词典、码表、索引、反查、语法与预测等二进制格式的读写兼容，
已有数据无需重新生成。

## 构建与测试

Rust 工具链由仓库根目录 `rust-toolchain.toml` 固定为 `1.101.0`（含 clippy/rustfmt），CI 使用同一版本。

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

## C API

`include/xime_api.h` 同时提供：

- 扁平 `xime_*` C ABI，供 JNI 与测试使用；
- 版本化函数表 `xime_get_api()`，通过 `XIME_STRUCT_INIT` / `XIME_API_AVAILABLE`
  做结构体版本判断。

```bash
./tools/c_api_smoke.sh   # 真实 C 编译器 + 动态库 ABI 冒烟
```

## Android JNI

```bash
./tools/jni_smoke.sh        # 宿主 JVM 冒烟
./tools/android_build.sh    # arm64-v8a + x86_64
./tools/android_acceptance.sh
```

产物：

```text
target/aarch64-linux-android/debug/libxime_jni.so
target/x86_64-linux-android/debug/libxime_jni.so
```

## 第三方数据验收

```bash
./tools/verify-third-party.sh \
  ~/Downloads/base-data.zip \
  ~/Downloads/compiled-data.zip
```

脚本会校验词典、方案与预编译数据的加载、编译和查询结果。
