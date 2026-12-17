# DECISIONS — 重要决策记录

> 格式：背景 → 决定 → 影响/回滚。plan.md §8 要求重大架构选择留档。

## D-001 命名与 crate 结构（第 41 轮）

- 项目统一 **Xime**：根包 `xime`，crate 去 `rime-` 前缀，公开类型 `XimeApi/XimeContext/XimeStatus`。
- 磁盘 magic 保留 `Rime::Prism/5.0`、`Rime::Table/4.0`、`Rime::Reverse/3.1` 等，保证旧数据兼容。

## D-002 Lua 运行时：luna-core 纯 Rust VM（事实决策，W3.0 待正式确认）

- 现状：`plugin-lua` 基于 `luna-core 4.0.3`（纯 Rust Lua VM），无 C/C++ 链接。
- 影响：T2（零 C/C++）档位成立；MNN 推理按 T2 排除，软失败。
- W3.0 要求：与「嵌入 PUC Lua 5.4 C 运行时」路线正式比较后冻结；在冻结前不建第二套兼容层。
- 倾向：保留 luna（已有大量绑定与万象脚本验收）；若差分证明 C ABI 语义（debug/getinfo/时区/C 模块）不可补，再评估切换。

## D-003 Octagram 编码：保留上游 fork 实际行为（第 372 轮）

- 决策：Rust 复刻参考 fork 的编码向量（含其多字节漏移位行为），保证现有 C++ 构建的 `.gram` 直接命中。
- 修正多字节漏移位只能走显式新格式版本/迁移工具，不默认破坏兼容。

## D-004 权重域约定（第 330 轮）

- Table 写 `log(weight)`；Dictionary 读回 `-log(1e8)+credibility`；候选 quality 用 `exp(weight)`。
- 已用 C++ `rime_ice` 产物逐候选验证一致（`cpp_compile_parity`）。

## D-005 磁盘格式兼容目标

- 默认兼容参考二进制布局与已有模型（Prism 4/5、Table 4.0、Reverse 3.1、Grammar 1.0、Predict 1.0、userdb LevelDB 元数据）。
- 修上游 bug 只能作为显式新版本/新选项，不静默破坏兼容。

## D-006 T9 数字用户库：LevelDB（第 381 轮）

- `t9_digit.userdb` 用 LevelDB，保留旧 TSV 迁移路径。

## D-007 参考 Oracle 版本冻结（本轮，W0.1）

- oracle 参考实现 = `Xime/app/src/main/jni` 源码树：librime `829c13a5`（1.18.0）+ lua/octagram/t9/correction/predict 插件 + Boost 1.89。
- host 构建（macOS arm64）由 `tools/oracle/` 的 CMake 复刻 jni 的依赖装配（bundled deps、header-only Boost、插件合并进 `rime-static`）。
- 构建产物版本戳写入 `tools/oracle/version-info.txt`；oracle 二进制 + 源码版本固定后不再漂移。

## D-008 W0 分层夹具与已知差异账本落点（2026-12-17）

- 背景：`tools/oracle/` 被 `.gitignore` 忽略（本地驱动的构建产物/工作日志）；分层夹具与 CI 需要可入库的稳定文本素材。
- 决定：可入库的夹具生成器、cases、golden trace、分套件账本放 `tools/oracle-fixtures/`；`tools/oracle/known-diffs.json` 保留 seed 套件。每个套件独立账本，严格匹配 case/step/field/input/cpp/rust，差异消失（过期）同样失败。
- 测试数据边界：PR 快速套件只用合成夹具 + 冻结 golden，不编译 C++ 参考；定时套件只拉公开固定版本 rime-wubi 2.2.2（其 golden 即由该包生成）；万象/T9 真实词典和用户数据只能显式 `WANXIANG_DIR`/`T9_DATA_DIR` 触发，不读本机默认路径。日期/时间类输出会随天漂移，不进入 golden。

## D-009 W0.2 写文件快照与 oracle trace 输出（2026-12-17）

- 背景：librime 运行期持有 userdb LevelDB 锁，进程内二次打开会崩；万象 Lua 可能向 stdout 打印日志。
- 决定：oracle 每个用例退出后由独立 `rime_snapshot` 读取 `*.userdb` 语义键值；oracle trace 支持 `XIME_ORACLE_TRACE_OUT` 独立文件，stdout 污染不影响 JSONL。用户词重置在夹具中按 `reset_user` 清理全部 `*.userdb*` 与 `installation.yaml`。

## D-010 W2.5 夹具与默认组件链口径（2026-12-17）

- 背景：`minimal_affix` 只声明 `engine/segmentors`，C++ golden 中所有按键均为未处理、输入始终为空；Rust 此前对空 `processors` 注入标准链，产生 103 条与 affix 算法本身无关的差异。
- 决定：严格对齐 C++ `ConcreteEngine::InitializeComponents`：只按 `engine/*` 声明创建组件，声明缺失即为空链；标准处理器/翻译器链仅用于无 schema 的简单会话。`minimal_affix` 保留空链定义，不伪造 golden；affix 分段语义由 `set_input` 级接口测试覆盖，后续有 oracle 环境再补完整链夹具。
- 影响/回滚：4 个依赖隐式默认链的 API 测试 schema 显式补 `engine/processors`；若恢复便利默认链，改动 `Engine::apply_schema` 条件即可，但会重新引入与 C++ 的组件装配偏差。
