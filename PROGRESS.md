# PROGRESS — libxime 行为对齐移植

> 总计划：[plan.md](plan.md)（W0–W8 工作包与验收矩阵）
> 历史轮次日志：[local_docs/progress.md](local_docs/progress.md)（第 1–384 轮）
> 交付状态快照：[local_docs/final-status.md](local_docs/final-status.md)
> 重要决策：[DECISIONS.md](DECISIONS.md)

## 当前基线

- Rust 基线：`dc95c6c`（+ plan.md 提交 `8d5703b`；本轮基于 `4a666b7`）
- `cargo test --workspace --offline --no-fail-fast`（Windows）：**992 passed / 0 failed / 17 ignored**（2026-12-17；macOS 另有 2 条 unix 日志用例）
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。
  - 修复基线的 2 个失败用例（`dict` `predictive_lookup` / `predictive_lookup_follows_prism_order`）：它们断言的是旧排序（同层按字母序），而 HEAD 已按 C++ `compare_head_entries` 改为「剩余码长度 → chunk 头权重降序 → 插入序」，同步改断言。
  - 跨平台测试补齐（W0.6）：`common` 日志的 fd/byte 用例按 `cfg(unix)` 隔离、`lua_runtime_test` 的 `package.path` 路径统一 `/`、`resource_resolver_test::resolve_path` 改用临时目录断言，Windows 全量测试不再有编译/运行失败。
  - 合成差分：54 cases，0 未解释差异（326 条已登记，0 过期）；账本按本轮新差异重生成。W2.2 用户词/句候选相关条目已清零（仅 `min-learn-commit-again` 的 `files` 浮点格式留在 W4.7）；本轮 W1.4/W1.1 改动后 9 条 T9 过期差异消解。
- 官方核心用例 216/216；T9 用例 348/348；JNI 70 符号；双 ABI Android 交叉编译通过
- C++ 参考实现：`/Users/kingzcheung/StudioProjects/Xime/app/src/main/jni`
  - `librime` @ `829c13a5`（1.18.0 fork，bundled deps：marisa/opencc/leveldb/yaml-cpp/spdlog）
  - `librime-lua`、`librime-octagram`、`librime-t9`、`librime-predict`、`librime-correction`
  - Boost 1.89（cmake 发行版，纯 header）
- 桌面参考构建（旧，1.17.0 dist，仅 wubi 基线用）：`/Users/kingzcheung/vscode/libimedesktop/librime/dist`

## 工作包追踪（对照 plan.md §4）

| 包 | 状态 | 备注 |
|---|---|---|
| W0 差分测试与 oracle | ✅ 基础设施完成 | 829c13a5 全插件 host oracle、JSONL trace（含用户库写文件快照）、分层夹具/黄金 trace、严格已知差异账本、CI 分层；已知差异 1600 条已逐条登记，行为修复留给后续包 |
| W1 Engine/Context/Session | ⚠️ 部分 | W1.1/W1.2/W1.4 完成（Context 数据模型、Phrase/Sentence 结构化 entry/spans、Segment.spans、原生 Compose/CalculateSegmentation/TranslateSegments 生命周期、翻译流类型）；Session 仍有影子管线（W1.3/W1.5/W1.7 未完成） |
| W2 Gears/Translator/Poet | ⚠️ 部分 | W2.1 Ticket 装配模型 + TranslatorOptions 按 namespace 读取完成；Script/Table/Poet 主路径在；BeamSearch 细节、各 processor 完整语义待差分 |
| W3 Lua 兼容层 | ⚠️ 部分 | luna-core 4.0.3 纯 Rust VM（事实决策见 DECISIONS）；KeyEvent/通知器/Config/Memory 大量对象待补 |
| W4 词典/算法/存储 | ⚠️ 部分 | 编译 checksum 已对齐 C++；Prism/Table 互读通过；Darts 零拷贝、用户词事务/恢复、LookupAll 多起点待补 |
| W5 API/JNI/配置/部署 | ⚠️ 部分 | 70 JNI 符号 + 版本化 C API；maintenance 线程、提交队列、配置 ABI、levers patch 待补 |
| W6 Octagram | ⚠️ 部分 | 编码策略已决策（保留上游行为）；BeamSearch 接入 Poet、生命周期、互读待补 |
| W7 T9 | ⚠️ 部分 | Buffer/右选/撤销/过滤/学习核心在；主处理器全状态、组件注册、schema 补丁、引擎级差分待补 |

## 本轮（W0 收尾）

- [x] 打卡：建 PROGRESS.md / DECISIONS.md（本文件）
- [x] W0.1 host 参考构建：jni/librime 829c13a5 + 全插件（lua/octagram/t9/correction/predict）在 macOS 原生机构建，固定版本 oracle（`tools/oracle/`，deploy/run/smoke 可跑）
- [x] W0.2 trace 格式定义（JSONL：input/preedit/segments/tags/status/caret/highlight/candidates/commit/通知）
- [x] W0.3 差分执行器（oracle driver + Rust 侧 driver + 比较器）（`tools/oracle-diff/` + `run-diff.sh`，seed 7 cases 跑通）
- [x] W0.4 分层 fixture（`tools/oracle-fixtures/`：合成最小/各 gear/插件最小、±grammar、五笔、T9、万象 base/common/advanced；`baidu`/`baidusileba` 句候选、选择、用户词学习；日期类不入 golden）
- [x] W0.5 CI 分层（PR `diff-quick` 走合成 golden；定时/手动 `diff-real-scheduled` 走公开 rime-wubi 2.2.2 golden；大模型/真实数据走 `check_optional.sh` 显式开关）
- [x] W0.6 测试可移植性（`crates/api/tests/common` 的 `link_dir`，三处测试迁入；Unix symlink / 非 Unix 复制）
- [x] W0.7 已知差异账本（seed `tools/oracle/known-diffs.json` 2 条；分层套件 `tools/oracle-fixtures/ledgers/*.json` 1831 条；`update_ledger.py` 生成，严格输入/output 匹配，未登记与过期均失败）
- [x] W0.2 写文件差异（`rime_snapshot` 在 oracle 退出后读 userdb，逐用例附加 `files` 并参与 Rust 对比）
- [x] oracle 驱动修复：`select_labels` 按 page_size 读取（C API 分配无结尾 NULL）、properties JSON 冒号补齐、oracle 输出走独立 trace 文件避免方案 Lua stdout 污染、correction taps 侧信道注入两端

### 本轮已修的真实缺陷（差分驱动）

- 引擎逐段翻译重写：`TranslateSegments` 口径（复用组合、逐段建菜单挂 segment、status Void→Guess）；菜单归属 C++ 同口径
- `script_translator` 引擎级工厂注册（此前只在 Session 影子管线，引擎逐段翻译拿不到）
- `_auto_commit` 选项：`create_session`/`switch_schema` 时写入（C++ `Editor::Editor` 同口径）
- ScriptTranslator preedit/comment 口径：preedit = 音节切分拼接（同 `GetPreeditString`）；comment 仅 `spelling_hints`/`always_show_comments` 开启时给（同 `GetOriginalSpelling` 门控）
- 标点同键换候选：输入未变时段菜单同步到 context 菜单（保留高亮）；`preedit_text` 末段以 context 高亮为准
- oracle 采集口径：menu 按 `CreatePage(5,0)` 同页吐候选；segments 用 `{count, items}` 包装

### 下一步

- [ ] W1.3 收尾/W1.7：Session 确认/取消等剩余路径继续走原生 `confirm_current_selection`/`abort_composition`，并迁出会话侧其余影子管线（W1.5/W1.6）
- [ ] W1.5 Filter 持久组件；W1.6 option/property/delete 通知与按段学习统一；W1.8 补方案切换异步化回归
- [ ] 合成账本剩余簇：122 条（W3.7 27、W2.7 22、W2.3 20、W7.6 20、W6.3 14、W4.4 8、W7.3 T9 5、W7.9 4、W4.7 2；按账本 work_item 逐条修）
- [ ] W4.7 `UserDbValue::pack` 浮点格式（C++ `std::ostringstream` 默认 6 位有效数字 vs Rust 全精度）及剩余用户库学习链路
- [ ] t9_flush() 挂接（`tools/oracle-diff` 每键调 `t9_flush`，引擎侧无对应入口）；T9 空格/候选路径（W7.3/W7.9）
- [ ] CI workflow 上线后复核 scheduled 真实词典任务与 PR 缓存命中

### 本轮（W1.6 剩余差异 + 基线修复，2026-12-17）

- [x] 基线 2 个失败用例对齐 C++ `compare_head_entries` 语义（`dictionary_compiler_test`）
- [x] select 通知只在候选确认/选择（`select_menu_candidate`）时发出：`pending_commit_select` 标记经 `Context` 传到会话；Return/标点直出等原始上屏只有 commit + update（`min-enter` 修复）
- [x] 未处理键进入提交历史（同 C++ `CommitHistory::Push(KeyEvent)`）：无修饰 BackSpace/Return 清空、可打印 ASCII 记 `thru`，并同步 Lua（`min-ascii` 修复）
- [x] 同步 7 条过期账本（`predict-*`、`t9-return`、`t9-empty-space` 等顺带消解）并重生成 `ledgers/synthetic.json`（558 条）
- [x] 新增 2 条回归测试：`raw_commit_emits_no_select_but_candidate_selection_does`、`unhandled_keys_enter_commit_history_as_thru`

### 本轮（W2.2 ScriptTranslator 用户词/句候选，2026-12-17）

- [x] 部署对齐 C++ `DictCompiler::Compile`：按 dict/schema checksum 判定重编、按 `default.yaml` `schema_list` 顺序编译（共享词典的 prism 由最后方案覆盖）、编译后清共享缓存（`deploy/mod.rs`、`dict/dictionary.rs`）
- [x] 差分执行器 `reset_user` 清进程级用户词典缓存（`XimeApi::reset_user_dict_cache`），跨用例学习状态不再泄漏
- [x] `UserDictionary::lookup_phrases`：同 C++ `Lookup/CacheLookup` 音节图 DFS，按音节拼 prefix、累加 credibility/quality_len、精确与预测（depth ≥ 4）分别招募、组内降序并把精确条目旋转到组首
- [x] `Session::set_input` 脚本翻译器候选流改为 `ScriptTranslation::PrepareCandidate` 语义：句候选 → 用户词/系统词按编码长度交替（同长用户优先、首候选系统严格匹配优先）；用户候选类型 `user_phrase`/`completion`、quality `exp(weight)+initial_quality+quality_len/full_code_length`、preedit/comment 格式化；外层同 `DistinctTranslation` 按文本去重；非脚本/无词典路径保留原用户词管线
- [x] 句候选音节图改用 schema `speller/delimiter`/`enable_completion`/`strict_spelling`；句/词 preedit 分隔符判定同 C++ `GetPreeditString`（前一字符是分隔符时不补空格），修复 `min-nihao` 句候选 `你好爱` 与 `min-apostrophe` preedit
- [x] 重生成 `ledgers/synthetic.json`：558 → 335 条，W2.2 条目清零（`min-learn-*`、`min-nihao*`、`min-apostrophe` 全部对齐）；`check_golden.sh` 0 未解释 / 0 过期
- [x] 测试更新：`deploy_schema_keeps_matching_prebuilt_table`（校验和一致才复用；伪造产物按 C++ 重编）；全量 951 passed / 0 failed；fmt/clippy 通过

### 本轮（W1.1/W1.4/W1.6 数据模型与翻译流，2026-12-17）

- [x] W1.4 翻译流：新增 `CacheTranslation`、`DistinctTranslation`、`PrefetchTranslation`（含同文本去重、预取填充语义）；`MergedTranslation` 与 `Menu::candidates` 共享实时已供候选列表；码表/脚本翻译器外包 `DistinctTranslation`；新增 `engine/tests/translation_test.rs` 6 条测试
- [x] W1.1 Context 数据模型：`properties`/`set_property`/`get_property`/property 通知、`clear_transient_options`、`composition_epoch`（严格追加不递增）、`is_composing`/`get_selected_candidate`；选择/编辑方法 `clear`/`abort_composition`/`select`/`delete_candidate`/`delete_current_selection`/`confirm_current_selection`/`begin_editing`/`reopen_previous_segment`/`clear_previous_segment`/`reopen_previous_selection`/`clear_non_confirmed_composition`/`refresh_non_confirmed_composition`
- [x] W1.1 UTF-8 字节位置：Context caret/输入增删按字节计；Speller/Navigator/ExpressEditor 与 `maybe_auto_select` 同步按字节处理；`set_caret_pos` 对非边界回退到字符起点避免 panic
- [x] W1.6 通知链路：`clear_composition` 改走 `Context::abort_composition`（补 abort 通知）；oracle-diff 采集并比较 `properties`，接入 property 通知 sink；新增 `context_byte_positions_and_methods` 回归测试
- [x] 重生成 `ledgers/synthetic.json`：335 → 326 条（9 条 T9 过期差异消解），`check_golden.sh` 0 未解释 / 0 过期；全量 958 passed / 0 failed；fmt/clippy 通过

### 本轮（W1.1 结构化候选与 spans，2026-12-17）

- [x] 新增 `engine::spans::Spans`：顶点递增去重、`add_vertex/add_span/add_spans`、`previous_stop/next_stop`、`count`/`count_in`、`has_vertex`、`as_spans`，对齐 C++ `Spans`
- [x] `engine::candidate` 新增 `PhraseEntry`（同 C++ `DictEntry`，含 `matching_code_size`/`quality_len`/`custom_code` 等及 exact/predictive 判定）、`PhraseCandidate`、`SentenceCandidate`（`extend`/`offset`/`components`/`word_lengths`）、`PhraseSyllabifier` 与 `GraphSyllabifier`（ScriptSyllabifier 语义）、`SentenceSyllabifier`、`StaticSpansSyllabifier`、`phrase_spans` 解包辅助；`Candidate::spans` 默认退化到 `[start,end]`
- [x] `Segment` 增加 `spans: Spans` 字段、`refresh_spans`/`effective_spans`（选中候选 Phrase spans + 段起止，同 lua `SegmentReg::spans`）；`Context::spans` 汇总各段（无段时回落到 Context 菜单高亮候选，再回落到旧 `syllable_spans`）；选择/删除/确认时刷新段 spans；`Session::set_input` 写入音节切分种子
- [x] 候选生成链路迁移：`dict::translator` 脚本/码表候选改 `PhraseCandidate`（脚本附 `GraphSyllabifier` spans、码表同 C++ 无 syllabifier），`Session` 用户词改 `PhraseCandidate`（`UserPhraseMatch` 增 `code_ids`/`vertices` 走静态 spans）、句候选改 `SentenceCandidate` + `GraphSyllabifier`；`Poet` 输出 `components: Vec<PhraseEntry>`（`PoetEntry` 别名 `PhraseEntry`）；`dict::DictEntry` 补 `preedit`/`matching_code_size` 并可转 `PhraseEntry`
- [x] Navigator/Editor 按音节跳转改用 `Context::spans()` 的 `previous_stop`/`next_stop`
- [x] 测试：`spans_test`（5 条）、`candidate_test` 新增 5 条、`context_test` 新增 Segment/Context spans 用例、`key_pipeline_test` 新增段 spans 导航用例；全量 970 passed / 0 failed；fmt/clippy 通过；合成差分 0 条差异（326 条已登记，0 过期）

### 本轮（W1.2 原生组合生命周期，2026-12-17）

- [x] `Engine` 拆出原生生命周期方法：`compose`（复用旧组合、按公共前缀保留段、caret 已确认位置后多译一段）、`calculate_segmentation`（多轮 segmentor + trim/forward）、`translate_segments`（只为 `status < Guess` 段建菜单、挂 filter、写回 Guess/menu/selected_index）
- [x] `Context` 增加 `update_serial`（每次 `notify_update` 递增）；`Engine::process_key` / `process_synthetic_key` 收尾调用 `sync_composition`，处理器改输入/清组合/高亮后自动 Compose（同 C++ `OnContextUpdate`）
- [x] 选项变化生命周期：`Context::set_option` 实际变更时按 C++ `OnOptionUpdate` 清未确认段（`refresh_non_confirmed_composition`），API `set_option` 后补 `sync_composition`；`Context::has_menu` 对齐 C++，承认组合末段非空菜单
- [x] 新增 `engine/tests/composition_lifecycle_test.rs` 5 条：处理器触发生成组合、同前缀已确认段保留且只译新段、caret 后只多译一段、选项变化清未确认段并重组、已译段不重复翻译
- [x] 全量 975 passed / 0 failed；fmt/clippy 通过；合成差分 0 条差异（326 条已登记，0 过期）

### 本轮（W1.3 原生选择语义，2026-12-17）

- [x] 跨平台测试基线：`logging_test` 两条 unix 专项用例按 `cfg(unix)` 隔离（`libc` 改为 unix dev-dependency）；`supports_require_and_coroutines` 的 Lua `package.path` 路径统一正斜杠；`resource_resolver_test::resolve_path` 用临时目录断言
- [x] `Engine::apply_schema` 按 C++ `Editor` 构造口径写入 `_auto_commit`（`express_editor` 真、`fluid_editor`/`fluency_editor` 假，无编辑器组件不设置），去掉 `create_session`/`switch_schema` 的无条件写入
- [x] `Engine` 原生选择：`select`/`confirm_current_selection` → `OnSelect`（`Segment::Close` 部分截断、到末尾确认后按 `_auto_commit` 提交或补空段、未到末尾 `Forward` + caret 推进 + `Compose` 余段重组）；`commit_composition` 按段写 `CommitHistory`（邻接同类型合并、确认段断组、raw 尾段）、记录 `committed_text`/`commit_serial`，通知顺序 `commit → update(clear) → select`
- [x] `Context` 拆分 `set_selected_candidate`/`mark_confirmed_selection` 状态部分供 Engine 编排；`CommitRecord` 增加 `commit_type` 与 20 条上限的 `push_commit_record`；`composition::commit_text` 供 Engine 复用
- [x] 新增 `engine/tests/selection_lifecycle_test.rs` 6 条：自动上屏提交与通知顺序、部分候选截断+余段重组、重开旧选择恢复段、非自动上屏补空段、raw 段确认提交、无效选择不通知
- [x] 合成差分 `check_golden.sh`：0 条未解释差异（326 条已登记，0 过期）；全量 977 passed / 0 failed；fmt/clippy 通过（未提交 git）

### 本轮（W1.7 候选选择原生流程，2026-12-17）

- [x] `Context`：`select_menu_candidate` 记录 `pending_select_index`；新增 `set_selected_candidate_covering_input` 与 `install_context_selection_menu`（将 Context 菜单前 `index+1` 个候选装入末段 `Segment.menu`，零长注入候选按整串输入归一化 `end=input.len()`，重建整段 Guess 组合）；`Engine` 新增 `select_covering_input`
- [x] `Session::select_candidate` 改走 `Engine::select`：部分候选截断后清空输入、提交已选部分、余下输入重新 `set_input` 重组；整段候选交给原生提交，`trim` 后无自动提交时补 `commit_composition`；保留 `finish_selected_candidate`（学习/Lua/预测/历史/`commit_serial`）
- [x] 按键路径（Selector/ExpressEditor 的 `select_menu_candidate`）经 `pending_select_index` 改走 `Session::select_candidate_from_key` → `Engine::select_covering_input`，同步清理旧 pending commit 字段
- [x] 新增 3 条引擎级回归：`backspace_rolls_back_confirmed_selection_to_guess`、`backspace_after_partial_selection_pops_input_and_recomposes`、`cancel_composition_clears_and_allows_fresh_input`（`selection_lifecycle_test` 9 passed）
- [x] 全量 980 passed / 0 failed / 17 ignored；`api_session_test` 165 passed / 1 ignored；fmt/clippy 通过；合成差分 54 cases 0 差异（326 条已登记，0 过期）；未提交 git

### 本轮（W2.4 TableTranslator 回退造句语义，2026-12-17）

- [x] 对齐 C++ `TableTranslator::Query`：主翻译器有候选（含 completion）时不生成句候选；`enable_sentence` 仅在无候选时回退造句并带前缀词条，`sentence_over_completion` 才允许句候选插队
- [x] `Session::set_input` 新增 `has_translation_candidates` 标记，只统计码表翻译器产出的候选，避免误伤无显式 `engine/translators` 的脚本回退路径；`prefix_entries` 现只在确有回退造句时追加
- [x] 新增回归 `table_translator_does_not_insert_sentence_when_completion_exists`（候选类型 completion、preedit 不插空格）；`table_translator_falls_back_to_sentence` 仍通过
- [x] 合成账本删除已消解的 37 条 W2.4 差异（326 → 289 条）；`check_golden.sh` 54 cases 0 差异 / 0 过期；全量 981 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git

### W2.5 默认链口径与 affix 对齐（2026-12-17）

- [x] 口径决策（DECISIONS D-010）：严格按 C++ `ConcreteEngine::InitializeComponents` 装配——显式 `engine` 段缺失的组件即空链；标准链仅用于无 schema 会话。`minimal_affix` 保留空链夹具，不伪造 golden；affix 分段由 `set_input` 级测试覆盖
- [x] `Engine::apply_schema` 改为按 `config.has_key("engine")` 决定是否注入默认 processors/translators；新增 2 条 `engine_pipeline_test`：`explicit_engine_section_disables_default_chain`、`schemaless_engine_uses_default_chain`
- [x] 4 份依赖隐式默认链的 API 测试 schema 显式补 `engine/processors`（t9 date、speller auto select、两处 punctuator），保持测试意图不变
- [x] 合成账本删除 103 条 affix 差异（289 → 186 条）；`check_golden.sh` 54 cases 0 差异 / 0 过期；全量 983 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git

### 本轮（W2.5 punctuator 对齐，2026-12-17）

- [x] `PunctTranslator` 对齐 C++ `CreatePunctCandidate`：段文本取键兼容「段文本/完整输入」两种口径；候选带全/半角 comment（`punct_comment`）与单键段 preedit
- [x] `take_last_segment_translation` 改为克隆已备候选（不再掏空段菜单），对齐 C++ `Composition` 段菜单持久语义，修复 `ni.` 非末段 preedit 取不到 `你`
- [x] 新增 2 条 API 回归：`punct_candidates_carry_full_shape_comment_and_preedit`、`punct_segment_after_phrase_keeps_selected_word_in_preedit`
- [x] 合成账本删除 13 条 punct 差异（186 → 173 条）；`check_golden.sh` 54 cases 0 差异 / 0 过期；全量 985 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git

### 本轮（W7.3 T9 单字提权与 uniquifier，2026-12-17）

- [x] 对齐 C++ `T9Filter`：有 `script_translator` 时默认 `single_char_promote_after=5`、数字开头门控；影子管线与引擎级 filter 共用 `promote_single_chars_window`（窗口首项与头部末项重叠）
- [x] 修复候选第 5 位 `uniquified` 语义：纯数字输入提权后主动合并重复单字；非数字/含分词键输入不误合并；共用函数加 `start==0` 与 completion 排除
- [x] 新增 API 回归 `t9_default_promotion_marks_duplicate_single_as_uniquified`
- [x] 合成账本删除 51 条 W7.3 cand4 差异（173 → 122 条）；`check_golden.sh` 54 cases 0 差异 / 0 过期；全量 986 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git

### 本轮（W2.1 Ticket 装配模型与 TranslatorOptions，2026-12-17）

- [x] 按 C++ `Ticket(klass@namespace)` 建装配模型：`engine::ticket::prescription_parts` 拆分 `klass@ns`（无 `@` 时 namespace 取组件类型 `translator`）；`Engine` 新增 `register_translator_ticket`（按 klass 注册、创建时把 namespace 传给工厂）与 `create_translator`（完整名工厂优先、否则 ticket 工厂）。零回退：所有无 `@` 的 prescription 仍走原完整名工厂
- [x] `ScriptTranslator::configure_with_namespace` 按 `{ns}` 读取 TranslatorOptions 全字段：delimiter（回退 speller/delimiter）、tag 覆盖首槽 + tags 追加、dictionary_exclude→blacklist（脚本/码表查询都过滤）、contextual_suggestions、max_sentences（clamp 1..100）、sentence_cutoff_threshold、disable_user_dict_for_patterns；`configure` 保留为默认 namespace=`translator`
- [x] 注册侧 `script_translator@ns`/`table_translator@ns` 按 namespace 读 dictionary/prism/packs，按 klass 注册一次 ticket 工厂，实现同 klass 多实例独立装配（影子管线不动，保护 W2.4 已对齐行为）
- [x] 新增回归：`translator_ticket_test` 3 例（namespaced 走 ticket 工厂、无 `@` 走兼容工厂、同 klass 双 namespace 独立实例）+ `translator_options_test` 3 例（默认 namespace、双 namespace 配置隔离、tag/tags 语义）
- [x] 合成 golden 54 cases 0 差异 / 0 过期（122 条已登记不变）；全量 992 passed / 0 failed；fmt/clippy 通过。未提交 git
- [ ] W2.1 剩余（合入 W2.2/W2.3）：max_sentences/cutoff 的 Poet 造句应用、`enable_*` 全量开关、学习衰减、纠错/T9 增量

## 上班打卡记录

- 读 plan.md、local_docs/progress.md、final-status.md、completeness-review.md；基线 949 tests 复核通过。
- 2026-12-17 续做 W0 剩余：读 PROGRESS/DECISIONS/plan，核对工作区既有未提交改动，不提交 git。

## 下班打卡记录

- 完成 W0.4/W0.5/W0.6/W0.7 与 W0.2 写文件比较；fmt/clippy 通过；全部 W0 套件本地实跑 0 未解释差异（seed 2、synthetic 557、wubi 87、t9_real 642、wanxiang 543 条已入账）。未提交 git。
- 2026-12-17 续做：修复基线 2 个排序测试；W1.6 通知/提交历史 3 条差异修复并重生成合成账本（558 条、0 未解释）；全量 951 passed / 0 failed；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W2.2：脚本翻译器用户词音节图查询、PrepareCandidate 交错合并、DistinctTranslation 去重、句候选分隔符/preedit 对齐、部署 checksum/schema_list/缓存复位；合成账本 335 条（W2.2 清零）、0 未解释；全量 951 passed / 0 failed；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W1：补齐 W1.4 翻译流类型与实时比较、W1.1 Context 数据模型/字节位置/选择编辑方法、W1.6 property/abort 通知链路；合成账本 326 条（9 条过期消解）、0 未解释；全量 958 passed / 0 failed；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W1.1 收尾：新增 `Spans`、`PhraseEntry`/`PhraseCandidate`/`SentenceCandidate`/syllabifier、`Segment.spans` 与 `Context::spans`，脚本/码表/用户词/句候选迁移到结构化候选，Poet 输出组件词条，Navigator/Editor 改走 `Spans`；合成差分 0 未解释（326 条已登记）；全量 970 passed / 0 failed；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W1.2：Engine 原生 `compose`/`calculate_segmentation`/`translate_segments`/`sync_composition`，Context `update_serial` 驱动按键收尾自动重组，选项变化清未确认段并重组，`has_menu` 认段菜单；新增 5 条生命周期测试；合成差分 0 未解释；全量 975 passed / 0 failed；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W1.3：修 Windows 测试可移植性（3 处）；`apply_schema` 按编辑器组件写 `_auto_commit`；Engine 原生 `select`/`confirm_current_selection`/`OnSelect`/`commit_composition` 与按段提交历史；新增 6 条选择生命周期测试；合成差分 0 未解释（326 条已登记）；全量 977 passed / 0 failed；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W1.7：Session 候选选择改走 Engine 原生流程（`select_candidate`/按键选择），`Context` 支持 Context 菜单装入段菜单与整串归一化；补 3 条引擎级回退/取消回归；全量 980 passed / 0 failed / 17 ignored；合成差分 0 差异；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W2.4：TableTranslator 有候选时不再插入句候选，仅无候选时按 C++ 回退造句并带前缀词条；新增回归测试，合成账本 W2.4 37 条清零（289 条）；全量 981 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W2.5：按 C++ `InitializeComponents` 收紧默认链，只按 `engine/*` 声明装配；`minimal_affix` 空链 golden 对齐，affix 103 条差异清零（186 条）；新增 2 条引擎链测试并修正 4 份测试 schema；全量 983 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W2.5 punctuator：`PunctTranslator` 对齐 `CreatePunctCandidate`（段文本取键、全/半角 comment、单键 preedit），段菜单改克隆保留（修 `ni.` 的 preedit）；13 条 punct 差异清零（173 条）；新增 2 条 API 回归；全量 985 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-17 续做 W7.3 T9：对齐 C++ `T9Filter` 默认单字提权（`script_translator` → `promote_after=5`）与窗口重叠算法，纯数字提权后主动合并重复单字为 `uniquified`；51 条 cand4 差异清零（122 条）；新增 1 条 API 回归；全量 986 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
