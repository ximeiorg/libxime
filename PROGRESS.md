# PROGRESS — libxime 行为对齐移植

> 总计划：[plan.md](plan.md)（W0–W8 工作包与验收矩阵）
> 历史轮次日志：[local_docs/progress.md](local_docs/progress.md)（第 1–384 轮）
> 交付状态快照：[local_docs/final-status.md](local_docs/final-status.md)
> 重要决策：[DECISIONS.md](DECISIONS.md)

## 当前基线

- Rust 基线：`394db3f`（W1.7 increment 4 已提交；increment 5 filters 迁引擎组件 + increment 6 影子提交/option_state 收口未提交）
- `cargo test --workspace --offline --no-fail-fast`（macOS）：**1030 passed / 0 failed / 17 ignored**（2026-12-18；increment 5 新增 charset/single_char/contextual 等测试 + increment 6 新增 `w1_7_increment6_test` 2 条）
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。
  - 修复基线的 2 个失败用例（`dict` `predictive_lookup` / `predictive_lookup_follows_prism_order`）：它们断言的是旧排序（同层按字母序），而 HEAD 已按 C++ `compare_head_entries` 改为「剩余码长度 → chunk 头权重降序 → 插入序」，同步改断言。
  - 跨平台测试补齐（W0.6）：`common` 日志的 fd/byte 用例按 `cfg(unix)` 隔离、`lua_runtime_test` 的 `package.path` 路径统一 `/`、`resource_resolver_test::resolve_path` 改用临时目录断言，Windows 全量测试不再有编译/运行失败。
  - 合成差分：93 cases，0 未解释差异（133 条已登记，0 过期）；increment 5 新增 charset/single_char/reverse_lookup_filter/contextual/table-charset 共 13 例并重生成 golden；increment 6 读取 Context 真实 `prediction` 选项后暴露并登记 10 条 W2.7 predictor 生命周期差异（122 → 133 条，旧 4 条过期登记消解）。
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
| W1 Engine/Context/Session | ✅ 完成 | W1.1–W1.8 全部完成；W1.7 increment 1–6 收口（Session translators 迁引擎链、码表造句簇/前缀词条/uter 合并、filters 迁引擎组件、影子提交/option_state 收口：提交历史单一存于 Context、挂起提交统一结算、选项只读 Context） |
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

### 本轮（W1.5 Filter 持久组件验证，2026-12-18）

- [x] 核对基线主体：`Engine::filter_instances` 按方案创建一次、按键不重建；`translate_segments` 逐未翻译段按 `condition_matches` + `applies_to_segment` 懒挂入；LuaFilter 的 tag/tags_match 门控走 session 侧 `apply_lazy_with_segments`（带真实 segments），engine 持久链只放无需 tag 门控的 uniquifier/t9_filter（C++ 两路径分工一致）
- [x] 新增 `engine/tests/filter_lifecycle_test.rs` 2 条：`filter_instance_created_once_and_reused_across_inputs`（工厂只建一次且跨输入复用、apply 按段累加）、`filter_applies_only_to_segments_matching_tag`（仅带 even tag 的段挂 filter，对齐 `TagMatching::TagsMatch`）；此前 W1.5 无测试固化语义
- [x] 全量 1003 passed / 0 failed / 17 ignored；`cargo fmt --all`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；合成账本无 W1.5 差异，无需改 golden

### 本轮（W1.8 ASCII 模式切换 / 方案切换对齐，2026-12-18）

- [x] 先用 C++ oracle 实跑 13 个 probe 场景取权威基准（空闲 BackSpace、切方案前后、CapsLock/Shift 切换、`good_old_caps_lock`），再逐项对齐 Rust 侧
- [x] **ASCII 模式切换**：删除「未配置 `ascii_composer/switch_key` 时直接翻转 `ascii_mode`」的 Rust 独有分支（C++ 此时 `caps_lock_switch_style_ == Noop`，CapsLock 落到 `unhandled_key`）；CapsLock 处理条件去掉多带的 `good_old_caps_lock`；`ProcessCapsLock` 新模式按 C++ 取 `!key_event.caps()`（宿主送的是切换前状态）而非翻转，并补 `toggle_with_caps_` 语义；`SwitchAsciiMode` 与第 6/7/8/9 步的组合判据改用 `!ctx->IsComposing()`
- [x] **方案切换**：`XimeApi::switch_schema` 按 C++ `Engine::ApplySchema` 顺序先 `context.clear()`（清输入与组合）再 `clear_transient_options()`（只清 `_` 前缀，原先 `clear_options()` 全清）；同步清会话侧影子状态（页码、音节跨度、预测链）
- [x] **option 通知**：`Context::set_option` 改为无条件发 option 通知（C++ `Context::set_option` 不做值比较），切方案后能产出 `update / option:_auto_commit / option:ascii_mode / option:ascii_punct` 序列
- [x] 回归：新增 `crates/api/tests/w1_8_regression_test.rs` 7 条；`api_session_test` 的 `caps_lock_toggles_ascii_mode_and_commits_ascii` 按 C++ 口径重写为 `caps_lock_switch_key_switches_ascii_mode_and_commits_ascii`
- [x] 差分：合成夹具新增 `caps`/`caps_old`/`minimal_select` 方案与 11 条用例（`idle-backspace*`、`capslock-no-switch-key`、`caps-clear*`、`caps-old*`、`shift-no-switch-key`、`select-schema*`），golden 与账本重生成；`reverse-ni*` 三例补齐用户库快照后差异消解（账本 -3 条），新增 `idle-backspace-after-space` 的 `files` 差异登记到 W4.7（C++ 用户库是事务式：写盘挂起到下一次未处理键再提交/回滚，Rust 直接写并把权重减到 -1）
- [x] 全量 1016 passed / 0 failed / 17 ignored；fmt/clippy 通过；合成差分 68 cases 0 未解释差异（141 条已登记、0 过期）。未提交 git

### 本轮（W1.8 剩余 — `ascii_composer/bindings`，2026-12-18）

- [x] **bindings 消费方**：`AsciiComposer::ensure_loaded` 读 `ascii_composer/bindings`（键=按键 repr、值=动作名），`commit_raw_input` / `commit_raw_input_with_space` 入 `BTreeMap<KeyEvent, RawInputAction>`，`noop` 解除绑定（同 C++ `Keymap::Bind(nullptr)` 的 erase 分支）；`ProcessKeyEvent` 在 ResetModifierState 之后、Ctrl/Alt/Super 放行之前精确查表，动作命中且 `raw_keys` 非空（或组合中）才消费——`raw_keys` 空时退回 `context.input()`，WithSpace 追加 `" "`，然后 `commit_and_reset`
- [x] **静默提交通道**：差分暴露 C++ `Engine::CommitText`（`AsciiComposer` 的 `CommitAndReset`、`CommitCode` 样式、inline-ascii 已修改分支、CapsLock 大写直出）直接落历史 + sink，**不经 `Context::Commit`、不发 commit 通知**（`Clear()` 只发 update）；Rust 新增 `Context::request_commit_silent` + Session `commit_engine_raw`（落历史、sink、清输入/菜单，不学习/不编码/不刷新预测/不发通知），gears 四处 `engine_->CommitText` 对应站点改用静默口径
- [x] 回归：`w1_8_regression_test` 新增 3 条（`ascii_composer_bindings_commit_raw_input` 含 commit 通知静默断言与历史 `raw` 记录、`_idle_binding_falls_through`、`_noop_unbinds_key`）
- [x] 差分：合成夹具新增 `bind`/`bind_noop` 方案与 6 例（`bind-commit-raw*`、`bind-idle-fallthrough`、`bind-after-commit`、`bind-noop-unbind-*`），probe 先以 6 例对齐 0 差异，golden 与账本重生成（74 cases / 141 条已登记 / 0 过期 / 0 未解释）
- [x] 全量 1019 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git

### 本轮（W1.7 increment 4 码表造句簇 + 注释清理，2026-12-18）

- [x] **码表造句**：`translate_table` 重写为 `TableTranslator::Query` 口径——主翻译（`TableEntryTranslation`）→ `enable_sentence` 且主翻译空时 `make_table_sentence` 回退造句（带前缀词条）→ `sentence_over_completion` 且首候选 completion 时句插队（`SentenceOverTranslation`）→ 空翻译弃掉 + `DistinctTranslation` 收尾
- [x] **前缀词条**：`prefix_entry_candidates` 双桶（码表/用户）按消费长度交错、同长用户词优先（`PreferUserPhrase`）；用户桶走 `UserDictionary::lookup_words`（无 pattern 门控）
- [x] **用户词并入主翻译流**：`TableEntryTranslation` 用户侧（`fetch_user` eager + `prefer_user` 偏好推进）；Session 用户兜底/raw_sentence/prefix_entries 只在影子路径恢复（`engine_links` 空判据门控）
- [x] **词图普通拼写过滤**：`retain_normal_spelling_edges`——`MakeSentence` 词图每匹配走 `LookupWords`（精确 + `type > kNormalSpelling` 过滤），缩写/简拼边不进图；Rust 音节图同步过滤 edges 与 indices（码表查询走 indices），修复 "shijien" 类悬尾借简拼边多出句候选；Session 影子 `sentence_candidate` 同用
- [x] **user_dictionary comment 合成**：`lookup_words` 未完成条目 `~` + 剩余码
- [x] 回归：`dict/tests/table_sentence_test.rs` 4 条（前缀词条形态 / 插队 / 对照 / 用户桶交错）
- [x] 差分：合成夹具新增 `minimal_table_over`/`minimal_table_off` 方案与 6 例，probe 6 例先对齐 0 差，golden 重生成（80 cases / 142 条已登记 / 0 过期 / 0 未解释）
- [x] **注释清理**：全项目注释去 C++/librime 引用（41 个 .rs 文件 288 处 + .py/.sh/.yml 少量；保留代码标识符/路径/数据键），`ded4000`
- [x] 全量 1023 passed / 0 failed / 17 ignored；fmt/clippy 通过

### 本轮（W1.7 increment 5：filters 迁引擎组件，2026-12-18）

- [x] **Filter trait `apply_with_context` 穿透**：`Engine::filter_instances` 链上组件按段/上下文生效（`contextual_suggestions` 重排、`charset_filter`、`single_char_filter`、t9 单字提权、`lua_filter` 懒挂）
- [x] **charset_filter 引擎组件**：`crates/engine/src/charset_filter.rs`（`CharsetFilterTranslation` 懒过滤 + `CharsetEngineFilter` 组件 + 扩展 CJK 判定）；`gears::charset_filter` 复用引擎实现
- [x] **single_char_filter / reverse_lookup_filter / t9 / lua_filter 组件化**：`reverse_lookup` 迁引擎（裸名 namespace）；`lua_filter` 引擎组件（协程延迟启动 + 快照同步 + self-heal 重挂）；t9 全数字门控 + 引擎侧主动 uniquify；Session 影子 filter 全部 `shadow_path` 门控
- [x] **contextual_suggestions**：`crates/engine/src/contextual.rs` `ContextualTranslation`（32 批 replenish + evaluate + grammar query 重排）经 `translate_in` 注入（有 grammar 且 preceding 非空才包）
- [x] **句候选目标长度修复**：`make_sentence_candidate` 的 Poet 目标长度由 `input.len()` 改为 `graph.interpreted_length`（同 C++ `MakeSentence`）——"shiji" 音节图 [0→3, 3→4] 时 `input.len()=5` 无路可走导致句候选丢失（是界）；修复后 `contextual-nihao-shijie` / `contextual-shijie-plain` 0 差
- [x] **码表 Query charset wrap**（子项 7）：`ScriptTranslator::translate_in` 记录 `extended_charset` 选项；`translate_table` 主翻译包 `CharsetFilterTranslation` 并丢弃已穷尽流；`make_table_sentence` / `prefix_entry_candidates` / `make_sentence_candidate` 透传 `filter_charset` 做词条级过滤（同 C++ `TableTranslator::Query`/`MakeSentence`）
- [x] 探针夹具：`minimal_table_charset`（`enable_charset_filter: true`）+ `table-charset-ha-plain`/`table-charset-ha-filtered`——对照 `[哈, 㓎, 好]` vs `[哈, 好]`，两侧 0 差
- [x] 收编：`cases/synthetic.json` 追加 13 例；`build_fixtures.py` 新增 `minimal_table_charset`；全量 `run-diff` 93 cases 0 未解释（127 条已登记，0 过期，18 条 reverse-filter 差异按既有 W2.2 登记）；golden 重生成；`check_golden.sh` 通过
- [x] 全量 1028 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git

### 本轮（W1.7 increment 6：影子提交与 option_state 收口，2026-12-18）

- [x] **`option_state` 镜像移除**：Session 不再维护选项缓存，`enabled_simplifiers` / `refresh_prediction` 直接读 `Context::get_option`；`settings::set_option`、`apply_schema`、部署初始化、`session/commit.rs` 的镜像写入全部删除；legacy simplifier 改为写 Context `legacy` 选项
- [x] **提交历史单一来源**：删除 `Session.commit_history` 影子 Vec，`Session::commit_history()` / `encode_commit_history` / `sync_commit_history` 都读 `Context::commit_history()`；`api::types::CommitRecord` 改为复用 `engine::context::CommitRecord`（engine 补 `PartialEq, Eq`）；`push_commit_history_sync` 仅负责把记录写 Context 或沿用引擎已写记录并同步 Lua
- [x] **挂起提交统一结算**：新增 `Session::discard_pending_commit` / `Session::settle_pending_commit`，`process_key` 与 `drain_synthetic_keys` 共用（静默提交、学习、commit、`notify_select` 后置、余段输入重组口径一致）；`Context::has_pending_commit` 供合成键路径决定先冲刷 fallback 缓冲
- [x] **修复重复写历史**：`complete_full_selection` 识别 `OnSelect` 在 `select` 内已自动 `commit_composition`（`commit_serial` 变化）的情形，不再二次写 Context；消除原先被影子历史掩盖的 Context 重复记录
- [x] 回归：新增 `crates/api/tests/w1_7_increment6_test.rs` 2 条——`option_toggled_by_key_binder_reaches_prediction`（key_binder 直接改 Context 选项即影响预测，旧镜像会落后）、`commit_history_lives_in_context_only`（Session/Context 历史同一份、未处理 BackSpace 同清）
- [x] 差分：全量 93 cases 0 未解释 / 0 过期（133 条已登记）；`check_golden.sh` 通过；全量 1030 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git

### 下一步

- [x] W1.7 increment 5：filters 迁引擎组件（`reverse_lookup_filter`、`contextual_suggestions` 重排、charset/single_char filter、t9 单字提权、`lua_filters` 懒挂）
- [x] W1.7 increment 6：影子提交（挂起提交统一结算/合成键 fallback 缓冲口径对齐）+ `option_state` 镜像收口
- [ ] 无 `engine` 段 schema 的 fill-in 分歧（C++ 空链透传 vs Rust 补标准链，D-010 延伸；probe2 nd-* 记录）
- [ ] 合成账本剩余簇：133 条（按账本 work_item 逐条修；含 increment 6 暴露的 10 条 W2.7 predictor 生命周期差异）
- [ ] W4.7 `UserDbValue::pack` 浮点格式（C++ `std::ostringstream` 默认 6 位有效数字 vs Rust 全精度）、用户库事务式写入与回滚、剩余用户库学习链路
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
- 2026-12-18 续做 W1.5：核对 Filter 持久主体已在基线（`filter_instances` 按方案建一次、逐段 `applies_to_segment` 懒挂入；LuaFilter tag 门控走 session 侧带真实 segments），新增 `filter_lifecycle_test` 2 条固化「工厂只建一次且跨输入复用」「仅匹配 tag 的段挂 filter」；全量 1003 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-18 续做 W1.8：先用 C++ oracle 实跑 13 个 probe 取权威基准，再对齐 ASCII 模式切换（CapsLock 只在配了 `switch_key` 时生效、新模式取 `!caps`、组合判据改 `!IsComposing()`）、方案切换（`ApplySchema` 顺序：`Clear()` + `ClearTransientOptions()`）、option 通知（无条件发）；新增 `w1_8_regression_test` 7 条并重写 CapsLock 回归；合成夹具加 3 方案 11 例、golden 与账本重生成（68 cases / 141 条已登记 / 0 过期，`reverse-ni*` 3 条消解、新增 1 条 W4.7 用户库事务差异）；全量 1016 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-18 续做 W1.8 剩余：接入 `ascii_composer/bindings`（`commit_raw_input` / `commit_raw_input_with_space` / `noop` 解绑，Ctrl/Alt/Super 放行前精确查表）；差分暴露 C++ `Engine::CommitText` 静默口径（直接落历史 + sink、不发 commit 通知），新增 `request_commit_silent` + Session `commit_engine_raw` 通道并迁移 gears 四处站点；`w1_8_regression_test` +3 条；合成夹具加 2 方案 6 例、golden 与账本重生成（74 cases / 141 条已登记 / 0 过期）；全量 1019 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-18 续做 W1.7 increment 1：Session 影子管线迁移——schema_list/switch/lua_translator@*/correction/t9_date 五类迁入引擎组件链（新 `session/translators.rs` 四个适配壳；correction 本体由 Session 持 `Arc<Mutex<..>>`、引擎链经壳借用，taps/用户词开关在 `engine.set_input` 前注入）；`set_input` 删手工拼装块，改为搬运引擎链接分类（`genuine_type` 剥 `'t9` 后缀，phrase/completion 入脚本合并组、其余按链序入 collected；末段段菜单优先、整串兜底菜单回退；空链回退 Session 影子翻译器）；差分调试确认 t9-643「你度」与 correction「诺」均为账本已登记差异（W7.6/W4.4，旧 trace 文件过期）；账本重生成 142 条（6 条过期消解 + 7 条 W4.4 新增）、74 cases 0 未解释 / 0 过期；全量 1019 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-18 续做 W1.7 increment 2：echo/history 翻译器迁入引擎组件链——`EchoAdapter`（段文本原样 `raw` 候选、quality -100，UniqueTranslation 压制改在分类侧）与 `HistoryAdapter`（`history/tag` 段门控默认 `abc`、`history/input` 匹配、提交历史倒序回填至 `history/size`、`@ns` 命名空间读 `{ns}/*`）；提交历史归 Context 所有（C++ 口径）：`push_commit_history` 同步推 Context、原生选择路径 `commit_composition` 已推不双推、`clear_commit_history` 同清；分类侧 `code()` 规则（只有带 code 的结构化候选进脚本合并组，历史 SimpleCandidate 按链序留在 collected）；`api_session_test` 2 条固化（history/echo）；74 cases 0 未解释（142 条账本不变）；全量 1019 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-18 续做 W1.7 increment 3：系统词/用户词/句候选交错与造句迁入引擎脚本翻译器——`ScriptTranslation::Evaluate` 口径（音节图系统词 + 用户词典查询 + reliable 判据 + Poet 造句 + 交错合并 + DistinctTranslation 去重）；新 `SharedResources`（user_dict `shared_clone` 共享内存、`Arc<dyn Grammar>`）经翻译器工厂注入，语法缺省时 Poet 照造句；`make_sentence_candidate`/`sentence_preedit`/`merge_script_candidates` 移入 dict crate；Session 脚本分支只剩去重 + opencc + 交错插回，分类扩为「带 code 结构化候选 + user_phrase/sentence → 脚本合并组」；影子翻译器无资源保持纯词流（lookup API 不变）；首轮差分暴露语法门误写 `Some(grammar)` 致 680 条差异，修后 74 cases 0 未解释（142 条账本）；全量 1019 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-18 W1.7 increment 3 收口：35 文件终审（dict 翻译器 Evaluate 流、Session set_input 瘦身、deploy 工厂资源注入、反查/echo/history/lua 适配壳、静默提交通道、Lua 通知链路、测试与夹具）；审查发现 `translate` 造句门未随共享资源门控——影子翻译器（`resources: None`，`lookup` API 与引擎兜底路径用）在 ≥2 音节且无整串严格匹配词时会经无语法 Poet 漏出句候选，与 D-014「影子保持纯词流」不符（既有 lookup 测试只测单音节 `ni`，未暴露）；造句门加 `resources.is_some()` 修正；PROGRESS/plan 现状账本计数 141→142 订正；复跑全量 1019/0/17、fmt/clippy、合成差分 74 cases 0 差异（142 登记 / 0 过期）后提交 git。
- 2026-12-18 续做 W1.7 increment 5：filters 迁引擎组件（Filter trait `apply_with_context` 穿透；charset/single_char/t9/reverse_lookup/lua_filter 组件化；contextual_suggestions 重排；码表 Query charset wrap + 词条级过滤）。定位并修复句候选丢失：`make_sentence_candidate` 的 Poet 目标长度误用 `input.len()`，改为音节图 `interpreted_length` 后 `contextual-nihao-shijie`/`contextual-shijie-plain` 0 差。收编 13 例（93 cases / 127 条已登记 / 0 过期 / 0 未解释），golden 重生成；全量 1028 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 2026-12-18 续做 W1.7 increment 6：移除 `option_state` 镜像与 `Session.commit_history` 影子存储（提交历史/选项均以 Context 为唯一来源，`api::CommitRecord` 复用 engine 类型）；挂起提交抽出 `discard_pending_commit`/`settle_pending_commit` 供主按键与合成键路径共用；修 `complete_full_selection` 在 `OnSelect` 已自动提交时重复写历史。新增 `w1_7_increment6_test` 2 条；读取真实 `prediction` 选项后激活 predictor，暴露并登记 10 条 W2.7 差异（账本 133 条 / 0 过期 / 0 未解释），golden 不变；全量 1030 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
