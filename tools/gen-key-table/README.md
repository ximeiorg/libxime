# gen-key-table

从 C++ `librime/src/rime/key_table.cc` 生成 `crates/rime-core/src/key_table_data.rs`。

```bash
# 在 Xime 仓库根目录执行
clang++ -std=c++17 \
  -I app/src/main/jni/librime \
  -I app/src/main/jni/librime/src \
  -I app/src/main/jni/librime/include \
  tools/gen-key-table/keygen.cc -o /tmp/keygen

/tmp/keygen crates/rime-core/src/key_table_data.rs
```

约束：

- `NAME_TO_CODE` 按名称排序（重复名称取 `keys_by_keyval` 中第一次出现）；
- `CODE_TO_NAME` 按 keycode 排序（重复 keycode 取 `keys_by_name` 中第一次出现）；
- 生成文件不要手改；C++ 表更新后重跑本脚本。
