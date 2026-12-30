# PROGRESS — libxime 行为对齐移植

> 总计划：[plan.md](plan.md)（W0–W8 工作包与验收矩阵）
> 历史轮次日志：[local_docs/progress.md](local_docs/progress.md)（第 1–384 轮）
> 交付状态快照：[local_docs/final-status.md](local_docs/final-status.md)
> 重要决策：[DECISIONS.md](DECISIONS.md)

## 当前基线

- Rust 基线：`7e9add6`（W1.7 increment 5 filters 迁引擎组件 + increment 6 影子提交/option_state 收口已提交；W2.1 max_sentences/cutoff 未提交）
- `cargo test --workspace --offline --no-fail-fast`（macOS）：**1079 passed / 0 failed / 17 ignored**（2026-12-21；上列 + `navigator_syllable_jump_position_*` 2 条 + `fluid_editor_return_after_confirm_commits_composition` 1 条）
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。
  - 修复基线的 2 个失败用例（`dict` `predictive_lookup` / `predictive_lookup_follows_prism_order`）：它们断言的是旧排序（同层按字母序），而 HEAD 已按 C++ `compare_head_entries` 改为「剩余码长度 → chunk 头权重降序 → 插入序」，同步改断言。
  - 跨平台测试补齐（W0.6）：`common` 日志的 fd/byte 用例按 `cfg(unix)` 隔离、`lua_runtime_test` 的 `package.path` 路径统一 `/`、`resource_resolver_test::resolve_path` 改用临时目录断言，Windows 全量测试不再有编译/运行失败。
  - 合成差分：382 cases，0 未解释差异（**23 条已登记**，0 过期；分布 W3.7 Lua 23；W4.4 correction 5 条与 T9 `t9-nav-left` 8 条均 2026-12-19 消解；W2.6 contextual 轮次新增 `minimal_contextual_table`/`minimal_contextual_fluid`/`minimal_contextual_limit` 3 例）；W2 新增 `minimal_multi_sentence`、`minimal_table_compare`/`minimal_script_compare`、`minimal_table_homographs`、`minimal_history`/`minimal_echo`、`minimal_script_sentence_off`、`minimal_reverse_filter_ns`、`minimal_reverse_filter_multi`、`minimal_canonicalize`、`minimal_spelling_delimiter`、`minimal_script_exclude`、`minimal_predict_translator`、`minimal_predict_binder`、`minimal_has_menu_ascii_binder`、`minimal_binder_sequence`、`minimal_select_alt`、`minimal_editor_char_noop`、`minimal_fluid`、`minimal_fluid_core`、`minimal_fluid_hints`、`minimal_fluid_direct_char`、`minimal_fluid_toggle_f5`、`minimal_express_toggle_f5`、`minimal_express_raw_f5`、`minimal_express_script_f5`、`minimal_recognizer_space`、`minimal_recognizer_space_on`、`minimal_recognizer_tail`、`minimal_paging_binder`、`minimal_max_word_length`、`minimal_core_word_length`、`minimal_user_dict_off`、`minimal_script_no_completion`、`minimal_script_correction`、`minimal_speller_auto`、`minimal_auto_clear_auto`、`minimal_auto_clear_max_length`、`minimal_speller_auto_pattern`、`minimal_auto_clear_manual`、`minimal_speller_max_length_no_auto`、`minimal_speller_auto_prev`、`minimal_speller_use_space`、`minimal_punct_space`、`minimal_punct_pair_quote`、`minimal_punct_value`、`minimal_digit_separator`、`minimal_reverse_meta`、`minimal_reverse_completion_comment`、`minimal_cjk_minifier`、`minimal_speller_auto_recurse`、`minimal_radio`/`minimal_contextual_table`/`minimal_contextual_fluid`/`minimal_contextual_limit`/`minimal_nav_before`/`minimal_nav_after` 方案与 116 例全部 0 差；组合区 preedit 回退消解 6 条（133→127），reverse_lookup 查询/影子门控消解 38 条（127→89），句候选学习消解 4 条 files 登记（89→85），Predictor 生命周期消解 28 条 W2.7 登记（85→57），句候选 spelling_hints comment 消解 18 条 W7.6 旧登记（57→39），用户库 double 输出精度消解 1 条 W4.7 格式登记（39→38），Memory 事务回滚消解最后 1 条 W4.7 登记（38→37），golden 201 行（后续 W2 轮次重生成至 229 行）。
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
| W2 Gears/Translator/Poet | ⚠️ 进行中 | W2.1 TranslatorOptions + `max_sentences`/cutoff 多句 Poet + `max_word_length`/`core_word_length` 配置解析与 max_word_length 单元素超额禁学完成；W2.2 脚本恒造句、`canonicalize` 拼写投影、`spelling_hints` delimiter 连接与 user_phrase 注释/排序、句候选词图黑名单过滤、句候选完整编码学习、句候选 spelling_hints 原始拼写 comment、提交 UpdateElements 组件学习/用户库 double 输出精度已对齐并加差分、reverse 系列旧差异清零；W2.3 完整 Poet（DP/BeamSearch/CompareStyle including LeftAssociate/context/max_sentences/cutoff/增量 lattice 复用）完成；W2.6 `single_char_filter`/`reverse_lookup_filter`（原地注释 + 实例命名空间配置 + 多实例 append/comment_format 叠加）已对齐、`contextual_translation` 引擎/影子双路径（组类型按原权重+grammar+句尾重排、非组直通、Replenish 32 未消费窗口、fluid 多段当前段 preceding 与句候选 offset）已对齐；W2.5 preedit 回退/`\t` 占位、`key_binder` 条件与翻页状态、`speller` auto_clear auto/max_length/manual、auto_select 最长码/pattern 整串匹配、AutoSelectAtMaxCodeLength、AutoSelectPreviousMatch 直接匹配与 FindEarlierMatch 缩短/递归拆分（一次按键多段上屏）、`Editor::Confirm` fluid 空尾段 fallback 提交（双空格提交 composition）已对齐；W2.7 引擎菜单 Merged 顺序 + history/echo + `reverse_lookup_translator` 查询口径/prefix+suffix 独立剥离/`tips` prompt/target 精确解析/entry comment 回退/预测补全重复词条 uniquified/影子路径门控 + Predictor 占位段生命周期已对齐，账本 W2.7 清零（总账本 39）；W2.4/W2.6 表编码器学习/查询链路对齐（D-123，367 cases 0 差异）；剩余 `enable_*` 余项、core_word_length/UpdateElements 组件学习衰减细化、其余 processor/filter/special translator |
| W3 Lua 兼容层 | ✅ 完成 | W3.0–W3.9 全部完成：luna-core 4.0.3 + libc 本地时区、KeyEvent/KeySequence/真实对象/Config arena/Dictionary/UserDb/TableDb/Reverse/OpenCC/Regex、候选 wire/真惰性调用协议/组件生命周期、通知器直连真实 Context + 双向写回、万象兼容清单与 Component/sample 桥接（D-128–D-140） |
| W4 词典/算法/存储 | ✅ 完成 | W4.1–W4.9 完成：编译器 import_tables/权重%/preset/encoder 范围/reverse+DictSettings/原子 staging；ScriptEncoder+TableEncoder 短语与排除；真正 TryExtend 缓存；Darts 纠错+EditDistanceCorrector+Prism v4；Prism/Table 内存模型 no-leak/Arc 页；LookupAll/单优先队列；用户库 WriteBatch/dirty 确认/3 秒事务/encoded/只读禁用；LevelDB 元数据/user_id/plain uniform 备份恢复合并；C++ 产物交叉测试 |
| W5 API/JNI/配置/部署 | ✅ 完成 | W5.1–W5.9 完成：会话隔离、提交队列、Context API/KeySequence、异步维护线程与部署任务、配置 ABI/签名、Levers patch/单选组/用户词库导出导入备份恢复、JNI 能力替换与 ABI 决策（D-143） |
| W6 Octagram | ✅ 完成 | W6.1–W6.6 完成：参考编码复刻（含漏移位碰撞）、C++/Rust `.gram` 双向互读与编码向量对照、真实 gram Poet 评分、切方案清理/降级、mmap+弱引用共享、`build_grammar` CLI 与金文件 |
| W7 T9 | ⚠️ 部分 | W7.1 PinyinMap、W7.2 消费计算完成（413 音节/声调归一/顺序/缓存/金文件与 C++ 实时差分；right_commit_utils 对齐、真实 RIME 候选 end/code 查询、JNI rime_consumed 优先，用户词整段消费策略待 W7.4/W7.9）；Buffer/右选/撤销/过滤/学习核心在；主处理器全状态、组件注册、schema 补丁、引擎级差分待补 |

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

### 本轮（W2.1：`max_sentences`/`sentence_cutoff_threshold` 多句 Poet，2026-12-18）

- [x] **Poet 多句 beam 搜索**：`engine/src/poet.rs` 新增 `Poet::make_sentences_with_grammar`，对齐 C++ `Poet::MakeSentences`——按末尾词合并的 beam 状态、每位置按权重降序保留 `max_sentences*3` 条、相同文本 hash 保留更高权重、排除 `0→total_length` 单词边；grammar 上下文首词取 preceding_text、后续取最近两词拼接（`Line::context` 口径）；`Grammar::Evaluate` 无 grammar 时按 `GRAMMAR_PENALTY` 计权；结果按权重降序、相对差 `|cur-last|/|last| > cutoff` 逐条截断且 cutoff 按 `1-1/max_sentences` 加速。
- [x] **ScriptTranslator 接入**：`translate_in` 按 `contextual_suggestions` 计算 preceding（段前 `get_text_before` 或提交历史末条）并暂存 `preceding_text` 供造句；`max_sentences > 1` 走 `dict::translator::make_sentence_candidates` 产出多条句候选（在合并流最前连续输出），`==1` 保持原 DP 单句路径；`poet_word_graph`/`sentence_candidate_from_poet` 抽出共用。
- [x] **夹具与差分**：`build_fixtures.py` 新增 `minimal_multi_sentence`（grammar + `max_sentences: 4` + `sentence_cutoff_threshold: 0.5`）；合成 cases 追加 `multi-sentence-baidusileba`、`multi-sentence-nihaoshijie` 2 例；全量 **95 cases / 0 未解释 / 133 条已登记 / 0 过期**，`check_golden.sh` rc=0，golden 95 行。
- [x] 回归：`engine/tests/poet_test.rs` 新增 `make_sentences_orders_by_weight_and_applies_cutoff`、`make_sentences_feeds_preceding_then_last_two_words_to_grammar`；全量 **1032 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.3：单句 grammar BeamSearch 与上下文，2026-12-18）

- [x] **Poet 单句 BeamSearch**：`Poet::make_sentence_with_context` 在 grammar 存在时走 `make_sentence_beam_search`——状态按 `last_word` 分桶，每层按权重降序取前 7 条展开，同末词仅权重严格增大时替换（默认 `CompareWeight` 口径），末尾取权重最大；无 grammar 保持动态规划；`make_sentence_with_options`/`make_sentence_with_grammar` 统一经该入口。
- [x] **grammar 上下文**：BeamSearch 展开时首词使用传入 `preceding_text`，后续使用当前行 `context`（最近两词拼接）；`dict::translator::make_sentence_candidate_with_context` 透传 preceding；`ScriptTranslator` 单句与 `make_table_sentence` 使用 `translate_in` 快照的 `preceding_text`，影子/直接调用保持空串。
- [x] **回归**：`poet_test::single_beam_sentence_uses_preceding_and_last_two_word_context` 用记录 grammar 断言查询上下文序列 `前文|甲`、`甲|乙`、`甲乙|丙`、`乙丙|丁`，并验证仅「乙丙」上下文偏爱时选择「丁」；全量 95 cases 0 未解释 / 133 条已登记 / 0 过期，`check_golden.sh` rc=0，golden 不变；全量 **1033 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.3/W2.4：码表 `LeftAssociateCompare` 平局，2026-12-18）

- [x] **Poet 比较策略**：`CompareStyle::{Weight, LeftAssociate}` 接入 DP 与 BeamSearch——权重严格小者劣；`LeftAssociate` 等权时词数多者劣（少词优先），同词数时词长序列字典序小者劣（更大词长优先）；BeamSearch top7 排序、同末词替换与终态取优均使用该策略，DP 状态替换同口径。
- [x] **翻译器选择**：`dict::translator::make_sentence_candidate_with_context` 增 compare 参数；`ScriptTranslator` 码表 `make_table_sentence` 用 `LeftAssociate`，脚本路径用 `Weight`；兜底 `make_sentence_candidate` 默认 `Weight`。
- [x] **差分夹具**：`build_fixtures.py` 新增等权词典 `compare.dict.yaml` 与 `minimal_table_compare`/`minimal_script_compare` 方案、cases 追加 `table-compare-tie-abc`/`script-compare-tie-abc` 2 例。C++ oracle：输入 abc 时码表输出 `甲乙`（词长 [2,1]），脚本输出 `丙丁`（先插入 [1,2]），Rust 两侧均 0 差；全量 **97 cases / 0 未解释 / 133 条已登记 / 0 过期**，`check_golden.sh` rc=0，golden 97 行。
- [x] **回归**：`poet_test` 新增 `left_associate_prefers_larger_word_lengths_on_equal_weight`、`left_associate_prefers_fewer_words_on_equal_weight`；全量 **1035 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.6：`single_char_filter` 解包 genuine 与显示文本长度，2026-12-18）

- [x] **引擎组件** `engine::filter::SingleCharFilter`：判定表类候选改用 `candidate::get_genuine_candidate(Some(&candidate))` 解包 Shadow/Uniquified（递归协议），并要求内层为 `PhraseCandidate` 且类型 `table`/`user_table`；单字长度改取外层候选显示文本 `candidate.text()`（同 C++ `unistrlen(cand->text())`），而非内层词条文本；候选仍按原序输出（top 单字、bottom 多字、rest 非表段）。
- [x] **影子/合并侧** `gears::single_char_filter::reorder`：同样改用 `get_genuine_candidate` + `PhraseCandidate` 判定表类，单字按外层文本计数，修正 OpenCC ShadowCandidate（外层类型 `simplified`、文本转换后）被误判为非表导致整个运行截断的问题。
- [x] **测试**：更新既有 `single_char_filter_hoists_table_single_chars` 使用 `PhraseCandidate`（同 C++ `As<Phrase>` 口径）；新增 `single_char_filter_unwraps_shadow_and_uses_display_text_length`（外层 shadow 文本转多字后归 bottom）与 `engine_single_char_filter_unwraps_shadow_candidates`；全量 **1037 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **97 cases / 0 未解释 / 133 条已登记 / 0 过期**，`check_golden.sh` rc=0，golden 不变。未提交 git

### 本轮（W2.6：`reverse_lookup_filter` 原地注释与包装保持，2026-12-18）

- [x] **genuine 解包与结构保留**：`gears::reverse_lookup::ReverseLookupFilter::process` 改用 `get_genuine_candidate` 递归解包 Shadow/Uniquified；仅真实 `PhraseCandidate`/`SentenceCandidate` 克隆后 `set_comment`，再沿原 Shadow/Uniquified 包装链重建（新增 `ShadowCandidate::with_item`、`UniquifiedCandidate::with_replaced_item`，`SentenceCandidate` 补 `Clone`）；外层类型/文本/自身注释/继承设置与 Uniquified 其余成员保留；非 Phrase 的 SimpleCandidate 按 C++ `As<Phrase>` 直接不改（不再重建为 SimpleCandidate）。
- [x] **回归**：`crates/gears/src/reverse_lookup.rs` 模块内新增 3 条（真实 ReverseDb）：`reverse_filter_preserves_shadow_wrapper_and_inner_comment`、`reverse_filter_preserves_uniquified_and_sentence_structure`、`reverse_filter_leaves_non_phrase_candidates_untouched`；全量 **1040 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **97 cases / 0 未解释 / 133 条已登记 / 0 过期**，`check_golden.sh` rc=0，golden 不变。未提交 git

### 本轮（W2.5：组合区 preedit 回退与 `\t` 占位，2026-12-18）

- [x] **高亮候选 preedit 回退**：`Session::preedit_text` 对高亮候选无 preedit 时改为按 `segment.start..segment.end` 回显原输入（对齐 C++ `Composition::GetPreedit` 的 `else end=at(i).end; preedit.text += input_.substr(start,end-start)`），不再错误显示候选文本；`segment_end` 按分支取候选 end 或段 end；候选 preedit 含 `\t` 时按 C++ 拆分：只显示前半，仅 caret 位于该候选 end 且 end==完整输入长度时显示后半提示。
- [x] **回归与账本**：新增 `crates/api/tests/w2_history_preedit_test.rs`（history 候选 preedit 为空时组合区 preedit 为原输入 `hist`、候选 preedit 保持空）；全量 **1041 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **97 cases / 0 未解释**，修复同时消解 6 条旧账本差异（lua-translate/lua-select 各 2、correction-typo/correction-typo-space 各 1；133 → **127 条已登记 / 0 过期**），golden 不变（`cmp=0`），`check_golden.sh` rc=0。未提交 git
- [x] 后续 W2.7 已修复并收编：临时 `minimal_history` 差分发现的 step8 多翻译器候选顺序/uniquifier 失真已随引擎菜单整体搬运（见下节）消解；`minimal_history`/`minimal_echo` 3 例已纳入合成套件与 golden。

### 本轮（W2.7：引擎菜单 Merged 顺序保持与 history/echo 差分，2026-12-18）

- [x] **引擎菜单整体搬运**：`Menu::all_candidates` 调用 `prepare_all` 让 `MergedTranslation`/外层 filters（含 uniquifier 补丁）完全结算后克隆候选；`Session::take_last_segment_translations` 不再拆成「已备候选 + 去 uniquifier 的原始链接」，而是返回保持引擎最终顺序的单一 FIFO 流；context 兜底菜单仍走原路径。
- [x] **Session 引擎路径不再重排**：移除按 script/others 分类后拼接 `script_system` 的逻辑，按引擎菜单顺序把脚本候选（仍按启用 simplifier 转换）与其他翻译器候选直接写入 `collected`；echo `raw` 仍进入 `echo_pending` 按原规则决定去留；`has_reliable_phrase` 区分影子与引擎路径；影子路径保持原 script 合并逻辑。
- [x] **夹具/差分**：`build_fixtures.py` 新增 `minimal_history`（script+history，`history/input=hi`、size2、quality1000、tag abc）与 `minimal_echo`（script+echo）；cases 追加 `history-translator-recall`、`echo-translator-raw`、`echo-translator-suppressed` 3 例；历史回填多翻译器 step8 现与 C++ 同为 `好(uniquified,q1000), 你(phrase,q1000), 哈, 㓎`，全量 **100 cases / 0 未解释 / 127 条已登记 / 0 过期**；golden 重生成 100 行，`check_golden.sh` rc=0。
- [x] 全量 **1041 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.2：脚本翻译器忽略码表专用 `enable_sentence`，2026-12-18）

- [x] **开关口径**：C++ `ScriptTranslator` 不读取 `enable_sentence`（仅 `TableTranslator` 持有该字段并门控回退造句）；Rust `ScriptTranslator::translate` 共用的配置字段此前在脚本造句条件里误加 `&& self.enable_sentence`。移除脚本路径门控并注明仅码表读取；`translate_table` 的 `if self.enable_sentence` 保持不变。
- [x] **夹具/差分**：`build_fixtures.py` 新增 `minimal_script_sentence_off`（script_translator + `enable_sentence: false`）；cases 追加 `script-sentence-ignores-enable-sentence`（`baid` 仍产出 `百度` sentence 候选，其余同普通脚本方案）；全量 **101 cases / 0 未解释 / 127 条已登记 / 0 过期**，golden 101 行，`check_golden.sh` rc=0；全量 **1041 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.7：`reverse_lookup_translator` 查询口径与影子路径门控，2026-12-18）

- [x] **查询路径对齐**：`ReverseLookup::from_config_with_namespace` 增读 `{ns}/delimiter`（回退 `speller/delimiter`）、`strict_spelling`；`enable_completion` 未显式配置时默认 **false**（对齐 C++ 构造中 `GetBool` 失败即 set false 的覆盖）。默认路径改回 C++ `else` 分支：`Syllabifier::with_options(delimiters, true, strict_spelling)` 建音节图（consumed 必须等于 code 字节长度），`Dictionary::lookup(graph,0)` 仅取 `rbegin` 最高终点桶且 `end == consumed`，桶内顺序沿用字典查询顺序；显式 `enable_completion: true` 时只走 `lookup_words_limited(code, predictive=true, 100)`，移除此前错误的「平铺 + 切分化」合并双路与额外加词。
- [x] **影子路径门控**：`Session::set_input` 的 `shadow_path` 改为「引擎无产出 **且** 方案未声明 `engine/translators`」；显式声明引擎翻译器（如仅 `reverse_lookup_translator` / `correction_translator`）时无候选即空，不再在 `Engine` 返回空后回退 Session 影子 ScriptTranslator 多出候选（修复 reverse-nihao 在 `nih`/`niha` 多 1 候选与 correction-typo 首步 menu.count 多候选）。
- [x] **差分/账本**：既有 `reverse-ni`、`reverse-ni-partial`、`reverse-ni-select`、`reverse-ni-filter`、`reverse-nihao-filter`、`reverse-ni-select-filter` 6 例全部转 0 差，消解 36 条旧 W2.2 登记 + 2 条 W4.4 旧登记；账本 **127 → 89 条（0 过期 / 0 未解释）**，golden 不变（`cmp=0`），`check_golden.sh` rc=0；全量 **1041 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.6：`reverse_lookup_filter@rev` 多实例命名空间配置，2026-12-18）

- [x] **命名空间归一**：`ReverseLookupFilter::from_config` 按 C++ Ticket 口径将裸名 `reverse_lookup_filter`/`filter` 归一为 `reverse_lookup`，`@rev` 用 `rev`；读取顺序统一为 `{namespace}` → 传入 `name_space` → `reverse_lookup_filter` 回退。
- [x] **反查词典选择**：`{namespace}/dictionary` 优先（`@rev` 读 `rev/dictionary`，同 C++ `ReverseLookupDictionary` Ticket 命名空间），其次 `name_space/dictionary`，最后兼容旧 `reverse_lookup_filter/target`/`reverse_lookup/target` 的 `target/dictionary` 与 `translator/dictionary` 回退；bool（overwrite/append）、tags、comment_format 同步归一读取。
- [x] **差分夹具**：`build_fixtures.py` 新增 `minimal_reverse_filter_ns`（script_translator + `reverse_lookup_filter@rev` + `rev/dictionary: compare`）；cases 追加 `reverse-filter-namespace-dictionary`（输入 `ni` 候选「你」保持空注释；旧实现误读 test.reverse.bin 会注释 `ni`）；全量 **102 cases / 0 未解释 / 89 条已登记 / 0 过期**，golden 重生成 102 行，`check_golden.sh` rc=0；全量 **1041 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.2：句候选完整编码与提交学习，2026-12-18）

- [x] **SentenceCandidate 编码**：`engine::candidate::SentenceCandidate` 增 `code_string: Option<String>` 字段（Clone/Default 自动包含）与 `set_code_string`，`Candidate::code()` 返回其值；`dict::translator::sentence_candidate_from_poet` 增加 code_string 参数并写入；新增 `sentence_code_string(dictionary, sentence)` 将每个组件 `PhraseEntry.code`（音节 id 序列）经 `Dictionary::decode` 解码后按空格拼接，供单句/多句句候选统一设置。
- [x] **提交学习**：`Session::learn_selected_entry` 仅跳过 `prediction`，不再跳过 `sentence`；提交句候选时 `candidate.code()` 现给出完整音节串，按普通用户词更新并落盘（C++ `ScriptTranslator::Memorize(CommitEntry)` 以完整 entry 学习句候选；本轮只做整体句条目学习，组件元素 `UpdateElements`/`core_word_length`/`max_word_length` 细分衰减仍待后续）。
- [x] **验证**：全量 **102 cases / 0 未解释 / 85 条已登记 / 0 过期**，golden 与 C++ oracle trace 不变（`cmp=0`），`check_golden.sh` rc=0；消解 4 条 files 旧登记（`min-baidu-space`、`grammar-baidu-select`、`t9-643-space`、`t9-6464-space`，均写出 `test.userdb` 句候选条目且计数/权重/时间一致）；全量 **1041 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.3：增量 grammar 造句路径，2026-12-18）

- [x] **增量入口分流**：新增 `Poet::make_sentence_incremental_with_context_and_grammar(graph,total,preceding,grammar)`；`grammar` 为 `Some` 时按当前 grammar 对象、preceding 文本与句尾长度重新执行全长 BeamSearch（不读取/stale DP 状态，确保 grammar/context/is_rear 与全量一致）；`grammar` 为 `None` 时沿用既有 DP 增量缓存；原 `make_sentence_incremental_with_grammar` 委派新入口。
- [x] **回归**：`engine/tests/poet_test.rs` 新增 `incremental_grammar_matches_full_and_tracks_preceding_and_grammar_object`——先 total=2 前缀再扩到 total=3，与全长 BeamSearch 结果相等；更换 grammar 对象（偏好由 丙→丁）与前文文本（前文→另文）后结果与记录到的查询上下文均更新；全量 **1042 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **102 cases / 0 未解释 / 85 条已登记 / 0 过期**，golden 不变（`cmp=0`），`check_golden.sh` rc=0。未提交 git
- [ ] 说明：本阶段为保证正确性优先，grammar 增量采用全长重算（未复用 BeamStates lattice；无 grammar 才有真正 DP 状态复用）；后续做 T9 增量接入时可再做 lattice 状态复用优化。

### 本轮（W2.2：脚本 `canonicalize` 拼写投影，2026-12-18）

- [x] **配置与字段**：`ScriptTranslator` 新增 `canonicalizer: Option<algo::algebra::Projection>`；`configure_with_namespace` 读取 `{ns}/canonicalize` ConfigList，`Projection::load` 成功才启用（失败/缺失为 None），默认 None；Table 等其它 Syllabifier 保持 `None`。
- [x] **音节图投影**：脚本 `translate` 构造 `Syllabifier::with_options(&delimiters, enable_completion, strict_spelling, self.canonicalizer.as_mut())`；Syllabifier 在查 prism 前对每个输入切片应用 canonicalizer 投影再取拼写，对齐 C++ `ScriptSyllabifier` 传入 `translator->canonicalizer()` 的行为。
- [x] **差分夹具**：`build_fixtures.py` 新增 `minimal_canonicalize`（script_translator + `canonicalize: ["derive/^nii$/ni/"]`）；cases 追加 `script-canonicalize-ni`（输入 `nii` 命中「你」，end=3、preedit `nii`、quality 同完整音节)；全量 **103 cases / 0 未解释 / 85 条已登记 / 0 过期**，golden 重生成 103 行，`check_golden.sh` rc=0；全量 **1042 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.2：`spelling_hints` 原始拼写分隔符，2026-12-18）

- [x] **拼写注释口径**：`translate_script_phrases` 中 `spelling_hints`/`always_show_comments` 使用的原始拼写由 `decoded.join(" ")` 改为 `decoded.join(&delimiter.to_string())`（`delimiter` 取 `{ns}/delimiter` 或 `speller/delimiter` 首字符，默认空格），随后照旧套 `comment_format`，对齐 C++ `ScriptTranslator::Spell` 的 `boost::join(syllables, string(1, delim delimiters_.at(0)))`；`PhraseCandidate` 的 `code_string` 仍保持空格分隔。
- [x] **差分夹具**：`build_fixtures.py` 新增 `minimal_spelling_delimiter`（script_translator + `delimiter: "'"` + `spelling_hints: 3` + `always_show_comments: true`）；cases 追加 `script-spelling-hints-delimiter`（输入 `haha`：候选「㓎哈」comment `ha'ha`，输入 `hah` 中步 preedit `ha'h`）；全量 **104 cases / 0 未解释 / 85 条已登记 / 0 过期**，golden 重生成 104 行，`check_golden.sh` rc=0；全量 **1042 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.3：增量 BeamSearch lattice 状态复用，2026-12-18）

- [x] **缓存结构**：`Poet` 新增 `beam_incremental_{graph,total,states,preceding,grammar}`；`BeamStates = BTreeMap<usize,BTreeMap<last_word,BeamLine>>`；`beam_incremental_grammar` 存 grammar 对象身份（`*const dyn Grammar` data ptr）。抽出 `beam_top`（top7 按 compare）、`expand_beam_edge`（按 start/end/entries 扩展，context 首词 preceding、后续最近两词，权重 `source+entry+grammar`）、`extract_best_beam_line` 共用，全长 `make_sentence_beam_search` 同步复用。
- [x] **复用判定与增量步骤**：仅当 `total_length > old_total`、preceding 文本相同、grammar 对象相同、缓存图为新图子集（旧 start/end 桶与词条列表完全保留）、且存在指向旧终点的入边时复用（对齐 C++ `MakeSentenceIncrementalWithStrategy<BeamSearch>` 的调用前提）；复用时先清空 `states[old_total]`，对每个 `start<old_total` 且 `graph[start]` 含 `old_total` 边的情况用缓存 `beam_top(start)` 重算该边（`rear_end=usize::MAX` 即 `is_rear=false`、不排除单词边）；随后对所有可达 `start<total_length` 展开 `end >= old_total+1` 的新桶（`rear_end=total_length`、排除 `0→total` 整句单词边）；最后 `extract_best_beam_line(total)`；任一条件不满足则全量重建缓存。无 grammar 的 DP 增量路径保持原逻辑。
- [x] **验证**：新增 `poet_test::incremental_grammar_lattice_reuse_matches_full_across_growth`（LCG 随机生成多组增长图，max_len 3/6/12/20，逐步 total 与 fresh Poet 全长 `make_sentence_with_context_and_compare` 完全相等）；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **104 cases / 0 未解释 / 85 条已登记 / 0 过期**，golden 不变（`cmp=0`），`check_golden.sh` rc=0。未提交 git

### 本轮（W2.3：增量入口支持 `LeftAssociateCompare`，2026-12-18）

- [x] `Poet` 增 `beam_incremental_compare: RefCell<Option<CompareStyle>>` 缓存键；复用要求 compare 相同，否则重建缓存。
- [x] 新增公开 `make_sentence_incremental_with_context_and_compare(graph,total,preceding,grammar,compare)`；`make_sentence_incremental_with_context_and_grammar` 委派 `Weight`。grammar Some 时 compare 传入 `make_sentence_incremental_beam` 并作用于 `beam_top`/`expand_beam_edge`/`extract_best_beam_line`/缓存复用；grammar None 且非 Weight 时走全长 DP（Weight 保留原 DP 增量缓存）。
- [x] `poet_test::incremental_grammar_lattice_reuse_matches_full_across_growth` 扩展为逐 `CompareStyle::{Weight, LeftAssociate}` 校验增量与全长一致；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **104 cases / 0 未解释 / 85 条已登记 / 0 过期**，golden 不变，`check_golden.sh` rc=0。未提交 git；W2.3 计划项（完整 Poet）全部子项完成。

### 本轮（W2.7：Predictor 生命周期与占位段，2026-12-18）

- [x] **prediction 占位段**：`Session::refresh_prediction` 在 predictor 命中且 `predictor.translate()` 非空时检测 schema `engine/translators` 是否声明 `predict_translator`（含 `@ns`）；未声明时不再往 context 菜单塞候选，而是向 `Context.composition` 追加 `Segment::new(end,end)`，`status=Guess`、tags `prediction`/`placeholder`、空 `Menu`，随后 `notify_update()`（commit 后通知序列变为 `commit, update, update, select`）。
- [x] **占位段按键语义**：`process_key` 检测末段 `prediction` tag：Backspace/Escape → `clear_prediction()` + `context.clear()`（仅 `update`，无 `unhandled_key`/学习回滚）；空格 → 手动 `notify_commit` + `context.clear`（只发 commit/update）+ 写入 `raw ""` 全量提交历史 + `last_committed=""` + `last_commit_type="raw"` + Lua memorize（不学习用户词）；数字 1–9 → 消耗无通知（空预测段无候选）；占位段保持 composing。
- [x] **状态与通知顺序**：`Session::get_status.is_composing` 改用 `Context::is_composing()`（输入或组合非空）；`Engine` 新增 `select_covering_input_deferred`（执行原生选择/提交与 sync 但不发 `notify_select`），`Session::select_candidate_from_key` 用它并在 `complete_full_selection`（含 refresh_prediction）后补发 `notify_select`，使预测候选场景通知顺序与 C++ 一致。
- [x] **夹具/测试**：`minimal_predict` 相关 `predict-commit`/`predict-next`/`predict-select`/`predict-backspace` 全部与 oracle 0 差，消解全部 28 条 W2.7 predictor 旧登记（账本 **85 → 57 条 / 0 过期 / 0 未解释**），golden 未变（`cmp=0`），`check_golden.sh` rc=0；`api_session_test` 5 个预测 API 测试与 `w1_7_increment6_test` schema 显式补 `engine/translators: [predict_translator]`（走既有 context 候选路径；`predict_translator` 组件真实接入占位段菜单仍为后续项）；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.2：句候选词图 `dictionary_exclude` 黑名单，2026-12-18）

- [x] **词图过滤**：`poet_word_graph` 增 `blacklist: Option<&HashSet<String>>`，遍历词典桶时先过滤黑名单词条与 charset（改为 filter 后 `.take(max_homophones)`，保证被过滤词条不占同音名额）；`make_sentence_candidate_with_context`/`make_sentence_candidates` 透传该参数；Script/Table 全部造句调用传 `Some(&self.blacklist)`，公共旧入口/影子 `make_sentence_candidate` 保持 None。
- [x] **夹具/差分**：`build_fixtures.py` 新增 `exclude.dict.yaml`（`甲乙\tjiayi`、`丙\tbing`）、方案 `minimal_script_exclude`（script_translator + `dictionary_exclude: ["甲乙"]`）与 cases `script-sentence-excludes-blacklisted`（输入 `jiayibing`，黑名单阻断唯一造句路径，所有步候选为空；未过滤时会出现「甲乙丙」sentence）；全量 **105 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 105 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.7：`predict_translator` 真实候选路径接入预测占位段，2026-12-18）

- [x] **占位段菜单 + 上下文候选**：`Session::refresh_prediction` 当 schema 声明 `predict_translator`（含 `@ns`）时同样创建 `prediction/placeholder` 段（status Guess，start=end=input bytes），将 grammar 排序后的 prediction 候选同时装入段菜单（独立 `Menu` + `FifoTranslation`，`prepare(100)`）与既有 context 菜单；完成后 `notify_update()` 发第二个 update。
- [x] **按键语义**：`process_key` prediction 占位段分支对真实候选段同样处理 Backspace/Escape（`clear_prediction()` + `context.clear()`，accepted、仅 update、无 unhandled/学习回滚），保持通知顺序与 C++ Predictor/Engine 一致。
- [x] **差分夹具**：`build_fixtures.py` 新增 `minimal_predict_translator`（predictor processor + script_translator + predict_translator，predictor db/max_iterations）；cases 追加 `predict-translator-after-commit`（n,i,space）与 `predict-translator-backspace`（末尾 BackSpace），均带 `options: {prediction: true}`；oracle 中 step2 通知 `commit,update,update,select`、预测候选「世界」在占位段菜单、Backspace consumed 且 files 快照为空，Rust 全字段 0 差；全量 **107 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 107 行，`check_golden.sh` rc=0；API `backspace_clears_prediction_candidates` 断言按 C++ Predictor accepted 更新；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.7：预测候选真实选择路径，2026-12-18）

- [x] **占位段按键门控**：`process_key` prediction 占位段分支新增 `prediction_menu_empty` 判定（末段 `menu` 为 None 或 `candidate_count()==0`）。Backspace/Escape 始终由预测分支消费清除；空格 raw "" 提交与数字 1–9 空消耗仅对**空预测段**（无 `predict_translator` 方案的 `prediction/placeholder`）生效；占位段有真实候选时把空格/数字交还正常引擎管线。
- [x] **真实候选选择验证**：`predict_translator` 方案下，Context 菜单含「世界」prediction 候选，空格/数字 1 由 ExpressEditor/Selector 选中并提交：commit_history 依次追加 `{"type":"phrase","text":"你"}`、`{"type":"prediction","text":"世界"}`，通知 `commit,update,select`，prediction 候选不学习；新增 `predict-translator-space-select`（space）与 `predict-translator-digit-select`（1）2 例，全量 **109 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 109 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`key_binder` 条件与翻页状态对齐，2026-12-18）

- [x] **条件口径**：`binding_condition_matches` 改只读 `&Context` 并对齐 C++ `KeyBindingConditions`——`composing` 用 `Context::is_composing()`（输入非空或组合非空，预测占位段也算 composing）；`has_menu` 要求 `Context::has_menu()` 且 `!ascii_mode`；`predicting` 仅看组合末段是否带 `prediction` tag（不再看菜单首候选类型）；`paging` 仅看末段是否带 `paging` tag（不再等同 `menu().is_some()`）。
- [x] **翻页 tag / 高亮**：`Session::page_down/page_up` 实际翻页后向组合末段插入 `paging` tag（对齐 C++ `Selector::PreviousPage/NextPage`）；`Context::highlight` 更新 `highlighted_index` 时同步设置组合末段 `selected_index`（对齐 C++ `Context::Highlight`）。
- [x] **差分夹具**：新增 `minimal_predict_binder`（predicting 绑 `Control+r` send z、composing 绑 `Control+t` send x）、`minimal_has_menu_ascii_binder`（`Control+a set_option ascii_mode`、`has_menu` 时 `Control+r` select minimal_table）、`minimal_paging_binder`（menu page_size 2、`paging` 时 `Control+r` select minimal_table）；cases 追加 5 例 `predict-binder-predicting`、`predict-binder-composing`、`binder-has-menu-ascii`、`binder-paging-before`、`binder-paging-after`，全部与 oracle 0 差；全量 **114 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 114 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.1/W2.2：`max_word_length` 学习词长门控，2026-12-18）

- [x] **配置字段**：`ScriptTranslator` 增 `max_word_length: i32` 与 `core_word_length: i32`（默认0，0 表示不限/关闭），`configure_with_namespace` 读 `{ns}/max_word_length`、`{ns}/core_word_length`，公开 `max_word_length()`/`core_word_length()` getter。
- [x] **学习门控**：`Session::learn_selected_entry` 在取得候选 `code` 后读取主 translator `max_word_length`，`>0` 且 `code.split_whitespace().count()`（解码音节数）超限时直接返回不写用户库（对应 C++ `SaveCommitEntry` 中 `exceed_upperlimit(commit_entry.Length(), max_word_length())` 对单元素词条不 Memorize；`UpdateElements` 组件细化/`core_word_length` 分段拼接衰减暂未实现）。
- [x] **差分夹具**：`build_fixtures.py` 新增 `minimal_max_word_length`（script_translator + `max_word_length: 1`）与 `learn-max-word-length-skips-long` 用例（`haha` 空格提交两音节「㓎哈」，oracle files 快照 `{}`）；Rust 修复后 writes {} 对齐，旧实现会写入 test.userdb；全量 **115 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 115 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Speller` `auto_clear: auto` 与自动上屏最长码夹具，2026-12-18）

- [x] **auto_clear auto**：`Session::maybe_auto_select` 在 `candidate_count == 0` 时，`auto_clear == "auto"` 直接 `set_input("")` 并返回，不再被 `max_code_length > 0` 门控挡住；对齐 C++ `Speller::AutoClear` 的 `kClearAuto` 语义（无候选即 Clear；清空后 input/preedit 空、caret 0、not composing、两次 update：push input 与 clear）。`max_length`/`manual` 的 pre-push 清理与 `AutoSelectPreviousMatch/FindEarlierMatch` 仍未实现（最大码现有 Rust 行为保留以兼容既有 API 测试）。
- [x] **夹具/差分**：新增 `auto.dict.yaml`（单条 `你\tni\t10`）、`minimal_speller_auto`（table_translator + `speller.auto_select: true` + `max_code_length: 2`）、`minimal_auto_clear_auto`（仅 speller/selector/express_editor + `speller.auto_clear: auto`、无 max_code_length）；cases 追加 `speller-auto-select-max-code`（n,i：唯一 table 候选自动上屏 你、通知 update/commit/update/select）与 `speller-auto-clear-no-candidate`（z,z 均清空、通知 update/update、not composing），修复前 10 条字段差异，修复后全量 **117 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 117 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Speller` `auto_clear: max_length` 前置清理，2026-12-18）

- [x] **前置清理时序**：`Speller::process_key`（`gears/src/key_pipeline.rs`）在验证按键并通过首音节校验后、`push_input` 之前，对齐 C++ `Speller::ProcessKeyEvent` 的预清理分支：`auto_clear` 为 `max_length`/`manual` 且 `context.menu().is_none()` 时，`manual` 或 `max_code_length<=0` 或 `input.len()>=max_code_length` 即 `context.clear()`（一次 update），再 `push_input`（再一次 update）；`Session::maybe_auto_select` 的 `candidate_count==0` 分支只保留 `auto_clear=="auto"` 的后置清理，不再在 `max_length` 下按旧时序清空。
- [x] **夹具/差分**：新增 `minimal_auto_clear_max_length`（仅 speller/selector/express_editor，`auto_clear: max_length` + `max_code_length: 2`）与 `speller-auto-clear-max-length`（z,z,z：前两键输入 `zz`；第三键清除旧 `zz` 再写入 z，通知两次 update）；修复前 6 条字段差异（step1/step2），修复后全量 **118 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 118 行，`check_golden.sh` rc=0；API `speller_auto_clears_at_max_length_without_candidates` 断言同步为 C++ 语义（两键 `zz`、第三键 `z`）；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git（`manual` 共用同一分支实现但未单独夹具；`AutoSelectPreviousMatch`/`FindEarlierMatch` 仍未移植）

### 本轮（W2.5：`auto_select_pattern` 整串匹配对齐，2026-12-18）

- [x] **模式匹配口径**：`Session::maybe_auto_select` 的 `auto_select_pattern` 分支改用字节切片截取候选 code（`start = candidate.start()`，`end = start + candidate.end()` 截断到输入长度，对齐 C++ `input.substr(cand->start(), cand->end())` 第二参为长度的写法），并将 `Regex::is_match` 改为 `Regex::find` 要求 `found.start()==0 && found.end()==code.len()`，等价 C++ `boost::regex_match(code, auto_select_pattern_)` 的整串匹配。
- [x] **夹具/差分**：新增 `minimal_speller_auto_pattern`（table_translator + `auto` 词典 + `speller.auto_select: true` + `auto_select_pattern: "n"`）与 `speller-auto-select-pattern-full-match`（输入 n,i：step2 输入 `ni`、唯一 `table` 候选「你」，code `"ni"` 不整串匹配 `"n"`，不自动上屏，保持输入 `ni`；旧 `is_match` 会误自动上屏提交「你」）；全量 **119 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 119 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`auto_clear: manual` 差分验证，2026-12-18）

- [x] 新增 `minimal_auto_clear_manual`（仅 speller/selector/express_editor，`speller.auto_clear: manual`，无 max_code_length）与 `speller-auto-clear-manual`（z,z）用例：oracle/Rust 每一步前置清理（空或旧输入）再写入 z，notifications `["update","update"]`，保持输入 z、composing true，全部 0 差；复用上一轮 `Speller::process_key` 的 `manual`/`max_length` 共用前置清理分支，无需额外代码修改。
- [x] 全量合成差分 **120 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 120 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`AutoSelectAtMaxCodeLength` 下一首字母前确认，2026-12-18）

- [x] **实现**：`Session::process_key` 在交给引擎前，对非 release、无 ctrl/alt/super 的可打印键检查 `speller/max_code_length > 0` 与有效首字母条件（alphabet/initials/delimiter、`use_space` 与 Shift 语义）；若当前 Context 菜单高亮候选 `end == input.len()`、`end-start >= max_code_length`、genuine 为 `SimpleCandidate` 或 `table/user_table` `PhraseCandidate` 且候选起点后的输入不含 delimiters（`is_auto_select_at_max_code_length` 谓词，对齐 C++ `Speller::AutoSelectAtMaxCodeLength`），先调用 `Session::select_candidate(index)` 确认上屏并完成学习/历史/通知，再正常处理当前键；`auto_select` 开关不影响此路径（对应 C++ 独立于 `auto_select_` 的前置确认）。
- [x] **夹具/差分**：新增 `minimal_speller_max_length_no_auto`（table_translator + auto 词典 + `max_code_length: 2`、auto_select 默认 false）与 `speller-max-code-confirms-before-next`（n,i,h：第三键先提交「你」、学习 `auto.userdb`，随后输入 h，segs guess h，通知 `commit,update,select,update`）；修复前 8 条字段差异 + files 差异，修复后全量 **121 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 121 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Speller::AutoSelectPreviousMatch` 直接复用前次匹配，2026-12-18）

- [x] **实现**：抽出 `speller_candidate_auto_selectable`（`SimpleCandidate` 或 `table/user_table` `PhraseCandidate`）。`Session::process_key` 在调用引擎前（`speller/auto_select: true` 且 Context `has_menu()`）快照当前高亮候选；按键后 `after != before` 分支 `set_input(&after)` 后，若新输入无候选且 `after.len() > previous.end()`，截取 `converted = after[..previous.end()]`，确认候选整串可自动上屏且候选起点后无 delimiter，则按 C++ `AutoSelectPreviousMatch`（`_auto_commit=true`）顺序：`notify_select` → `notify_update`（对应 `set_input(converted)`）→ `finish_selected_candidate`（提交文本、学习到用户库、推 `table` 历史）→ `push_commit_record("raw","")`（C++ `Commit()` 对余串的空 raw 记录）→ `notify_commit` → `notify_update` → `set_input(rest)` 重组余串（再发 update）并返回；`finish_selected_candidate` 可见性调整 `pub(crate)` 供复用。
- [x] **夹具/差分**：新增 `auto_multi.dict.yaml`（`你\tni\t20`、`泥\tni\t10`）、`minimal_speller_auto_prev`（table_translator + auto_multi + `auto_select: true`，无 max_code_length/pattern）与 `speller-auto-select-previous-match`（n,i,h：ni 有两个 table 候选不触发唯一自动上屏；按 h 后无候选，复用前段首选「你」提交并学习 `auto_multi.userdb`、历史 `table 你 + raw ""`、余串 h 组合、通知 `update,select,update,commit,update,update`）；修复前 8 字段 + files 差异，修复后全字段 0 差；全量 **122 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 122 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git（`FindEarlierMatch` 递归缩短 converted 分支未移植）

### 本轮（W2.5：`FindEarlierMatch` 缩短输入复用更早候选，2026-12-18）

- [x] **实现**：`Session::process_key` 直接复用前次候选失败后，在 `previous.start()+1..previous.end()` 逆序逐字符截断 `after[..end]` 前缀并 `set_input(prefix)` 让引擎重建菜单；遇无菜单即停止，否则检查高亮候选整串覆盖 `end`、`speller_candidate_auto_selectable` 且 prefix 候选起点后无 delimiter。命中时取 `selected_text/type`，调用 `engine.commit_composition()` 直接提交（只写 Context 提交历史 `table 你`，不走 Session 学习故 files 为空，对齐 C++ 在处理器内 `ctx->Commit()`），补齐 `last_committed/last_commit_type`，`set_input(rest=after[end..])` 重组余串，并补发两次显式 update 以匹配 C++ 在 Commit/重组后的通知序列（oracle 该步 4 次 post-commit update）；循环未命中则 `set_input(&after)` 恢复原输入。
- [x] **夹具/差分**：`auto_multi.dict.yaml` 增加 `你哈\tniha\t5`（输入 nih 仅 `completion` 候选，不可自动上屏）；新增 `speller-auto-select-earlier-match`（n,i,h,z：前次菜单 completion「你哈」直接复用失败，z 后无菜单，FindEarlier 缩至 `ni` 命中 table「你」，最终提交「你」、历史仅 table 你、files `{}`、余串 `hz`、通知 `update,update,commit,update,update,update,update`）；修复前 7 条字段差异，修复后全字段 0 差；全量 **123 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 123 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git（FindEarlierMatch 提交后继续递归切分余串分支未移植）

### 本轮（W2.2 user_phrase 注释排序 + W2.6 叠加反查滤镜差分覆盖，2026-12-18）

- [x] **W2.2 用户词 spelling_hints**：新增相邻用例 `spelling-hints-learn-user-phrase`（reset_user true：`minimal_spelling_delimiter` 下 h,a,h,a,space 学习 `ha ha \t㓎哈`）与 `spelling-hints-user-phrase-comment`（reset_user false：再输 h,a,h,a，在 hah/haha 用户词「㓎哈」以 `user_phrase` 第 2 步出现，comment `ha'ha` 按 delimiter 首字符连接、preedit/quality 含用户权重加成与系统短语排序一致），oracle/Rust 全字段 0 差，无需改代码。
- [x] **W2.6 多实例反查滤镜**：新增 `minimal_reverse_filter_multi`（filters `reverse_lookup_filter@a` → `reverse_lookup_filter@b` → uniquifier；`a/dictionary: test` + comment_format `xform/^ni$/a/`，`b/dictionary: test` + `append_comment: true` + comment_format `xform/^ni$/b/`）与 `reverse-filter-instances-append`（n,i：你 comment `a b`、你好 `nihao nihao`、诺 `no no` 按系统 comment 追加），oracle/Rust 全字段 0 差，确认叠加顺序、实例命名空间配置与 append/comment_format 语义已对齐，无需改代码。
- [x] 全量合成差分 **126 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 126 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git；本轮仅新增差分夹具，未修改业务代码。

### 本轮（W2.7：`reverse_lookup_translator` prefix/suffix 剥离与 `tips` prompt，2026-12-18）

- [x] **prefix/suffix 独立剥离**：`ReverseLookup::translate` 改为先检测并剥离 `prefix`，再在剩余 code 上检测并剥离 `suffix`；修复旧链式 `.strip_prefix().unwrap_or(input).strip_suffix().unwrap_or(input)` 在前缀命中但后缀缺失时回退到原串（导致 code 仍含 prefix、词典查询失败）的 bug。
- [x] **tips prompt 管线**：`engine::translator::Translator` trait 增 `take_prompt(&mut self)->Option<String>` 默认 None；`Engine::translate_segments` 每次调用 translator 后取 prompt 写回当前 `segment.prompt`；`ReverseLookupTranslator` 增 `pending_prompt`，当 `lookup.prefix` 非空且该段输入以其开头时产生 `lookup.tips`（对齐 C++ `ReverseLookupTranslator::Query` 在 prefix 剥离 `start>0` 时设置 `segment.prompt = tips_`）。
- [x] **夹具/差分**：新增 `minimal_reverse_meta`（MINIMAL_REVERSE_SCHEMA + `prefix: "r"` + `tips: "反查提示"`，不设 suffix）与 `reverse-prefix-tips-prompt`（r,n,i：每步 segment prompt `反查提示`；`rn` 出现 reverse_lookup 候选「你」(comment ni, preedit rn, start0 end2)、「你好」(nihao)、「诺」(no)；`rni` 命中「你」end3）；修复后全字段 0 差；全量 **127 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 127 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.7：`reverse_lookup_translator` target 解析与 entry comment 回退，2026-12-18）

- [x] **target 精确解析**：`ReverseLookup` 的 `reverse` 改为 `Option<ReverseDb>`；`from_config_with_namespace` 读取 `{ns}/target`（默认 `translator`），仅按 `{target}/dictionary` 查找反向库名并加载 reverse.bin，目标词典配置缺失时 `None`（不再错误回退 `translator/dictionary`）；词典本体仍由 `{ns}/dictionary` 加载，翻译器在无反向库时仍可输出候选。
- [x] **entry comment 回退**：`ReverseLookup::translate` 中反向库存在且查到非空 tips 时套 `comment_format`；否则使用主词典 `DictEntry.comment` 原样作为 comment（不套 formatter），对齐 C++ `ReverseLookupTranslation::Peek` 的 `!tips.empty() ? tips : entry->comment`。
- [x] **夹具/差分**：新增 `minimal_reverse_completion_comment`（dictionary auto + `enable_completion: true` + `target: compare`，schema 无 `compare/dictionary` 故反向库缺失）与 `reverse-completion-entry-comment`（n：候选「你」type reverse_lookup、comment `~i`（补全 entry.comment）、preedit n、start0 end1；修复前 comment 误用 test 反向库 `ni`，共 5 条字段差）；另记录：用 test 多词词典时 C++ `LookupWords` 预测补全返回重复词条并由 uniquifier 折叠为 `uniquified`，Rust 去重实现与其尚未对齐（本次自动词典单候选不涉及）；全量 **128 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 128 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.7：反查翻译器预测补全保留重复词条 + Uniquified，2026-12-18）

- [x] **Dictionary 去重开关**：`lookup_words_filtered_limited` 内部拆出 `lookup_words_filtered_limited_inner(..., dedup: bool)`；`lookup_words_limited` 保持 dedup=true（script/table 补全既有去重不变）；新增 `lookup_words_limited_with_duplicates(code,predictive,limit)` dedup=false 保留 C++ `LookupWords` 原始迭代流中同 text/code 的重复词条。
- [x] **反查翻译器接入**：`ReverseLookup::translate` 的 `enable_completion` 分支改用 `lookup_words_limited_with_duplicates`；重复候选交由引擎 `UniquifiedTranslation` 原地折叠为首条 `uniquified` 外层（依赖 D-020 前已有 UniquifiedCandidate/merge 实现），与 C++ 的候选数、类型与顺序一致。
- [x] **夹具/差分**：`minimal_reverse_completion_comment` 改回 `dictionary: test`（保留 target compare 反向库缺失）；用例 `reverse-completion-entry-comment`（n：`uniquified` 你 comment `~i`、`reverse_lookup` 诺 `~o`、`uniquified` 你好 `~ihao`）与新增 `reverse-completion-entry-comment-h`（h：哈/㓎/好全部 `uniquified`，comment `~a`/`~ao`）与 oracle 全字段 0 差；此前的 `dictionary: auto` 单候选夹具已被覆盖；全量 **129 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 重生成 129 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.2：句候选 `spelling_hints` 原始拼写 comment，2026-12-18）

- [x] **实现**：`sentence_candidate_from_poet` 新增 `spelling_hints: usize`、`always_show_comments: bool`、`comment_format: &[(Regex,String)]` 参数（加 `#[allow(clippy::too_many_arguments)]`）；用该句 `code_string` 的音节 tokens 按 `delimiters` 首字符连接成 spelling；若非空且 `tokens.len() <= spelling_hints` 且 `(always_show_comments || spelling != preedit)`，则 `comment = apply_format(comment_format, spelling)`，对齐 C++ `ScriptTranslation::Peek` 对 Sentence 调 `ScriptSyllabifier::GetOriginalSpelling` → `Spell(code)` 的 comment；`make_sentence_candidate_with_context`/`make_sentence_candidates` 透传；Script 翻译器传自身 `spelling_hints/always_show_comments/comment_format`，影子公共入口与 Table 造句传 `0,false,&[]`（Table 句仍由外层设 `☯`）。
- [x] **夹具/差分**：相邻用例 `learn-phrase-component-before-sentence`（先学习用户词 㓎哈）与 `sentence-spelling-comment-user-phrase`（schema `minimal_spelling_delimiter`，h,a,h,a,n,i：用户词+系统词生成的 sentence「㓎哈你」comment `ha'ha'ni`、preedit `ha'ha'n`/`ha'ha'ni`）；修复前 step4/5 comment 缺失差异 2 条，修复后 0 差；并一次消解 18 条旧 W7.6 T9 sentence comment/preedit ledger 登记（账本 **57 → 39 条**，分布 W3.7 Lua 23 / W4.4 correction 5 / W7.6 T9 2 / W7.3 5 / W4.7 2 / W7.9 2）。
- [x] 全量 **131 cases / 0 未解释 / 39 条已登记 / 0 过期**，golden 重生成 131 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git
- [ ] 新发现：句候选提交时 C++ `ScriptTranslator::Memorize → UpdateElements` 会在 `elements>1` 且存在 `code.size>1` 时对每个元素 `user_dict.UpdateEntry(e,0)`（如已学习 㓎哈变 `c=1 d=1.09501 t=2`、新建 `你 c=0 d=0.1 t=3`，tick 推进），Rust `learn_selected_entry` 仅整句 `update_entry(1)`；本次夹具只到输入未提交句子以免混淆，后续实现组件 UpdateElements

### 本轮（W2.2/W4.7：句提交 UpdateElements 组件学习 + 用户库 double 输出精度，2026-12-18）

- [x] **组件 UpdateElements**：`Session::select_candidate`/`select_candidate_from_key` 从 genuine `SentenceCandidate.components()` 快照组件并透传 `complete_full_selection`/`finish_selected_candidate`/`learn_selected_entry`（其余调用传 None）；`learn_selected_entry` 在用户词启用且非 prediction 时，若 `components.len()>1` 且存在 `code.len()>1` 的组件，按顺序对每个组件 `user_dict.update_entry(entry, 0)`（复用 custom_code，新组件以 c=0 建项并推进 tick），随后仍按 `max_word_length` 门控决定整词 `update_entry(...,1)`；对齐 C++ `ScriptTranslator::Memorize` 先 `UpdateElements` 再整句学习、`SaveCommitEntry` 超限仅 UpdateElements 语义。
- [x] **UserDbValue double 精度**：`dict/src/user_db.rs` 新增 `format_cpp_double`（近似 C++ ostream 默认 `%.6g`：6 位有效数字，[-4,6) 指数走定点并去尾零，其余走科学计数法 `e±NN`，负零归一），`pack` 的 `d=` 改用它；如 `1.0950124791926823` 输出 `1.09501`、`0.9950124791926823` 输出 `0.995012`。
- [x] **夹具/差分**：新增第三相邻用例 `learn-sentence-updates-components`（`minimal_spelling_delimiter`；先学前两例再提交 sentence「㓎哈你」）：files 精确对齐 `ha ha \t㓎哈 c=1 d=1.09501 t=2`、`ha ha ni \t㓎哈你 c=1 d=1 t=4`、`ni \t你 c=0 d=0.1 t=3`；全量 **132 cases / 0 未解释 / 38 条已登记 / 0 过期**，golden 重生成 132 行，`check_golden.sh` rc=0；W4.7 `min-learn-commit-again-case-files` 格式旧账本条目变 stale 已删除，W4.7 仅剩 `idle-backspace-after-space-case-files`（回滚后 c=-1 条目保留差异，按新格式更新登记值）；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W4.7：Memory 事务回滚撤销未处理 BackSpace 前次学习，2026-12-18）

- [x] **内存事务**：`Session::learn_selected_entry` 在用户词开启且非 prediction 时先 `commit_pending_transaction()` 结束旧窗口再 `new_transaction()` 建 entries+tick 快照；组件 UpdateElements 与整词 UpdateEntry 的 touched entries 均记录到 `learned_entries`。
- [x] **回滚持久化**：`UserDictionary` 新增 `raw_key(entry)`（同 UpdateEntry 拼 key，custom_code 或 translate_code）与 `packed_entry(key)`（当前内存 StoredEntry 打包值）；`UserDbWriter` 队列改 `UserDbOp::{Update,Delete}` 按序执行 update/erase，新增 `push_ops`；`Session::revert_user_dict_transaction` 恢复快照后，对 touched keys 按恢复后的内存生成 Update(旧值)/Delete(新增键) 投递写线程（删除先前异步落盘的 learned 条目）；tabledb 走 `persist_user_dict` 全量重导。
- [x] **未处理键生命周期**：`on_unhandled_key` BackSpace 调 `revert_user_dict_transaction(&learned_entries)` 后不落 c=-1；非 BackSpace unhandled 调 `commit_pending_transaction()` 确认窗口；`idle-backspace-after-space-case-files` files 恢复 `{}` 与 oracle 一致，旧 W4.7 账本条目 stale 删除；账本 **38 → 37 条**（W3.7 Lua 23 / W4.4 correction 5 / W7.3 T9 5 / W7.6 T9 2 / W7.9 T9 2，W4.7 清零）；全量 **132 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 不变（`cmp=0`），`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.1：`core_word_length()` 口径与单候选学习差分，2026-12-18）

- [x] **getter 口径**：`ScriptTranslator::core_word_length()` 对齐 C++ `ScriptTranslator::core_word_length() const`——`max_word_length > 0` 时返回 `min(core_word_length, max_word_length)`，否则原 `core_word_length`；未改变当前单候选学习路径（getter 供后续多段队列拼接使用）。
- [x] **夹具/差分**：新增 `minimal_core_word_length`（script_translator + `core_word_length: 4`）与 `learn-core-word-duplicate-save`（n,i,space）用例；oracle files 为 `ni \t你 c=1 d=1 t=1`，确认单元素队列在 `ConcatenatePhrases` 的 `j++` 退出路径只保存一次，Rust 现有单候选一次学习与 oracle 0 差；全量 **133 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 133 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git（多段 queue 的 core 长度截断/重复保存与 `CommitEntry` 队列仍待实现）

### 本轮（W2.1：`enable_user_dict: false` 学习门控与查询屏蔽差分覆盖，2026-12-18）

- [x] 新增 `minimal_user_dict_off`（`minimal_schema(..., "script_translator")` 将模板 `translator.enable_user_dict: true` 替换为 false，避免生成重复 YAML 键）与 3 个差分用例：`user-dict-off-learn-skipped`（n,i,space：commit 你，files `{}` 不学习）、`user-dict-on-seed-for-off`（先以 `minimal_spelling_delimiter` 学习 㓎哈写入 test.userdb）、`user-dict-off-hides-learned`（reset_user false 切换 off 方案，hah/haha 不出现 user_phrase，仅系统 phrase，files 仅保留种子）。
- [x] oracle/Rust 全字段 0 差，确认 translator 配置 `enable_user_dict` 已同时门控用户词加载查询与提交学习（对齐 C++ UserDictionaryComponent 在 ticket translator 上读取 enable_user_dict false 返回 null 用户库的行为）；无业务代码修改。全量 **136 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 136 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.2：`enable_completion: false` 差分覆盖，2026-12-18）

- [x] 新增 `minimal_script_no_completion`（script_translator + `enable_completion: false`）与 3 个差分用例：`script-no-completion-prefix`（b：系统 phrase 仍出把/百度/吧/北京/百）、`script-no-completion-full`（ba：把/吧）、`script-no-completion-hides-user-predictive`（接前序用户库种子 㓎哈、reset_user false，hah：仅系统 phrase 㓎哈，无 user_phrase 预测补全）。
- [x] oracle/Rust 全字段 0 差，确认 C++ `Evaluate` 的 `predict_word`/user lookup predictive 深度与 `enable_completion` 门控在 Rust `ScriptTranslator` 已对齐（系统脚本音节图本身不因该开关隐藏前缀候选，仅用户词预测深度归零）；无业务代码修改。全量 **139 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 139 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Speller` `use_space` 空格仍须属于 delimiter 校验，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `Speller::process_key` 输入字符校验去掉 `ch != ' '` 豁免，统一为 `if !alphabet.contains(ch) && !delimiters.contains(ch) { Noop }`；`use_space` 仅取消空格提前 Noop 的特判，空格仍须属于 alphabet/delimiters（对齐 C++ `belongs_to(ch, alphabet_) && !belongs_to(ch, delimiters_)`）。
- [x] **夹具/差分**：新增 `minimal_speller_use_space`（speller `delimiter: "'"` 不含空格 + `use_space: true`）与 `speller-use-space-not-delimiter`（n,i,space：空格不被 speller 消费，交编辑器确认「你」，提交历史 phrase 你，通知 `commit,update,select`，input 清空）；修复前 10 条字段差异 + files，修复后 0 差；`key_pipeline_test::speller_use_space_appends_space` 配置补 `speller/delimiter: " '"`（空格在 delimiter 中才 Accepted）。全量 **140 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 140 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.6：`cjk_minifier` 别名过滤差分覆盖，2026-12-18）

- [x] 新增 `minimal_cjk_minifier`（standard script_translator 链复用 `minimal_schema` 的 extra filters 参数传 `cjk_minifier`）与 `cjk-minifier-ha`（h,a）、`cjk-minifier-ha2`（h,a,h,a）2 例；oracle/Rust 候选均为过滤扩展 CJK 后的 好/哈，全字段 0 差，确认 Deploy 对 `cjk_minifier` 别名的组件注册与默认命名空间过滤行为已对齐 C++ `CharsetFilter`；无业务代码修改。全量 **142 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 142 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Punctuator` `use_space` 与 map `commit` 通知时序，2026-12-18）

- [x] **use_space**：`gears/src/key_pipeline.rs` `Punctuator::process_key` 读取 `punctuator/use_space`；组合中空格仅在 `!use_space` 时作选词 Noop；`use_space: true` 且标点定义存在时，空输入按 map `commit` 先 `push_input(键)` 再 `request_commit`，非空输入（已有词典段）仅 `push_input(空格)` 保留组合与候选（对齐 C++ Punctuator PushInput 后仅当末段 tag punct 才 AutoCommit）。
- [x] **通知时序**：map `commit` 直出分支不再在处理器内提前 `set_input("")`/`clear_menu`，由 `Session` `settle_pending_commit` → `commit_text_typed` 发 `notify_commit` 后 `engine.set_input("")` 发 update，结果通知序列 `["update","commit","update"]`（对齐 C++ `Commit()` 的 commit→Clear update）；非 map 直出保持原路径。
- [x] **夹具/差分**：新增 `minimal_punct_space`（`punctuator.use_space: true` + half_shape `" ": {commit: "　"}`）与 `punct-space-alone`（space：提交全角空格 `　`，历史 punct，通知 update/commit/update）、`punct-space-composing`（n,space：保持输入 `n `、preedit `n `、composing true、仍 3 候选、无提交/学习 files 空、通知 update）用例；修复前 11 条字段差异+files，修复后全字段 0 差；全量 **144 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 144 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Punctuator` 配对符号通知/select 对齐，2026-12-18）

- [x] **Context**：新增 `request_commit_selected(text, type)` = `request_commit` 后置 `pending_commit_select=true`，供处理器表达“确认选中候选后提交”。
- [x] **Punctuator pair 分支**：`pending_pair` 闭合（同键第二次）与 `pair` 打开两分支改为先 `context.push_input(&key_text)`（发初始 update），再 `context.request_commit_selected(prefix+符号,"punct")`；移除处理器内 `set_input("")`/`clear_menu`，交 Session `settle_pending_commit` → `commit_text_typed` 发 commit 与清空 update，随后 `notify_select`，通知序列 `["update","commit","update","select"]` 对齐 C++ `PairPunct→ConfirmCurrentSelection` 选中直出。
- [x] **夹具/差分**：新增 `minimal_punct_pair_quote`（speller delimiter 仅空格 + punctuator half_shape `"'": { pair: ['‘', '’'] }`）与 `punct-pair-quote-once`（'→‘，历史 punct ‘）、`punct-pair-quote-twice`（','→先 ‘ 后 ’，历史两条 punct）2 例；修复前 3 条 notifications 差异，修复后全字段 0 差；全量 **146 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 146 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Punctuator` 唯一值标点通知/select 对齐，2026-12-18）

- [x] **唯一值标点直出**：`commit_immediately` 区分 `ConfigItem::Value`（C++ `ConfirmUniquePunct → ConfirmCurrentSelection`，带 select）与 map `commit`（C++ `AutoCommitPunct → Context::Commit`，无 select）；Value 分支同样先 `push_input(&key_text)`，再 `request_commit_selected(prefix+symbol, "punct")`；map commit 保持 `request_commit`；两类均在提交前保留输入/菜单，由 `commit_text_typed` 清空并发后置 update。
- [x] **夹具/差分**：新增 `minimal_punct_value`（half_shape `".": "。"`）与 `punct-unique-value-period`（`.`：提交「。」、历史 type punct、通知 `update,commit,update,select`）用例；修复前 1 条 notifications 差异，修复后全字段 0 差；全量 **147 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 147 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：交替标点静默切换 + 混合段整串提交，2026-12-18）

- [x] **交替标点静默切换**：`Context::highlight_silent`（clamp 菜单数并同步末段 `selected_index`，不发 update）；`Punctuator` 列表候选同键重复分支改用 `highlight_silent(next)`，对齐 C++ `AlternatePunct` 只移动选中项不触发 update；新增 `min-punct-period-twice`（`.` 两次：preedit 。→．、菜单 selected_index=1、step1 无通知）修复前 1 条 notifications 差异，修复后 0 差。
- [x] **混合段整串提交**：移除 Punctuator 对 composing 空格的旁路确认（C++ `!use_space && space && IsComposing` 直接 Noop 交编辑器）；`Session::select_candidate_from_key` 当 composition 段数 >1 时捕获前段各 segment 的选中 genuine 候选，`engine.select(index)` 提交整串（`commit_composition` 写入 phrase 你+punct 。 两条历史），逐前段候选 `learn_selected_entry`（学习 你，punct 不学习），同步 Session `last_committed/last_commit_type/commit_serial`、Lua 历史、编码历史与预测刷新。新增 `min-punct-period-space`（n,i,.,space：commit `你。`、history phrase 你 + punct 。、files `ni 你 c=1 d=1 t=1`、通知 commit,update,select），修复前 5 条字段差异 + files；修复后全字段 0 差。
- [x] 全量 **149 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 149 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Punctuator` 数字分隔符 commit 路径，2026-12-18）

- [x] **数字分隔符 commit**：`gears/src/key_pipeline.rs` 新增 `is_after_digit_number`（提交历史末条 type 为 thru/raw 且 text 末字节为 ASCII 数字）；`Punctuator::process_key` 读取 `punctuator/digit_separators`（默认 `.:`）与 `punctuator/digit_separator_action`；当 action=="commit"、组合为空、处于数字后、当前字符属于分隔符且有 punct 定义时，`push_input(分隔符)`（update）→ `request_commit(分隔符,"punct")`（Session settle notify_commit + 清空 update），直接提交 punct 分隔符（对齐 C++ ConvertDigitSeparator 的 push→punct_number 翻译→digit_separator_commit Commit 行为）。
- [x] **夹具/差分**：新增 `minimal_digit_separator`（punctuator `digit_separator_action: commit`）与 `punct-digit-separator-commit`（`1` 未处理记 thru；`.` 提交 punct `.`、通知 `update,commit,update`、input 清空；`2` 未处理记 thru）用例；修复前 13 条字段差异，修复后全字段 0 差；全量 **150 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 150 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git（非 commit 模式暂未实现：`punct_number` segment/tag + PunctTranslator 原样候选 + Forward/下一数字键合并 abort/commit 流程）

### 本轮（W2.4：码表 `max_homographs` 普通查询差分覆盖，2026-12-18）

- [x] 新增 `minimal_table_homographs`（table_translator + `translator/max_homographs: 2`）与 `table-homographs-shi`（s/sh/shi 三步）用例；oracle/Rust 全字段 0 差：`s`→completion 死/是/世/十/世界，`sh`→completion 是/世/十/世界，`shi`→table 是/世/十 + completion 世界。确认普通码表查询不按 max_homographs 截断（该参数用于造句词图每桶同音收集上限），无需业务代码修改。全量 **151 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 151 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`key_binder` `send` / `send_sequence` 差分覆盖，2026-12-18）

- [x] 新增 `minimal_binder_sequence`（key_binder bindings F1 `send_sequence: "ni"`、F2 `send: "a"`）与 `binder-send-sequence-ni`（F1→input/preedit `ni`、两次 update、菜单「你」phrase）、`binder-send-single-a`（F2→input `a`、一次 update、菜单「爱」phrase）2 例；oracle/Rust 全字段 0 差，确认合成键按序回放与输入构建通知次数已对齐，无需业务代码修改。全量 **153 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 153 行，`check_golden.sh` rc=0；全量 **1043 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W4.7：用户库 double 格式单测固化，2026-12-18）

- [x] 在 `dict/src/user_db.rs` 增加 `#[cfg(test)] mod tests` 两条：`format_cpp_double_matches_default_ostream_precision` 覆盖 0/1/0.1/1.095012479→1.09501/0.995012479→0.995012/123456/1000000→1e+06/0.0001/0.000099→9.9e-05；`user_db_value_pack_uses_cpp_double_format` 验证 `c=1 d=1.09501 t=2`。无业务逻辑改动；全量测试 **1045 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **153 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 153 行不变，`check_golden.sh` rc=0。未提交 git

### 本轮（W2.5：Speller use_space 与 Context highlight_silent 单测固化，2026-12-18）

- [x] `gears/tests/key_pipeline_test.rs` 新增 `speller_use_space_still_requires_space_in_delimiter`：delimiter "'" + use_space true 下空格仍 Noop、input 保持 `a`；`engine/tests/context_test.rs` 新增 `highlight_silent_updates_segment_without_update_notification`：菜单 3 候选+组合段，silent highlight(2) 更新 highlighted_index 与末段 selected_index 且 update_serial 不变。无业务代码改动；全量测试 **1047 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **153 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 不变，`check_golden.sh` rc=0。未提交 git

### 本轮（W2.5：`Speller` `expecting_an_initial` 当前段起点条件，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `Speller::process_key` 中 `expecting_an_initial` 条件补齐 `caret == context.composition().get_current_start_position()`（对齐 C++ `ctx->composition().GetCurrentStartPosition()`），当前段起点处期待首字母，不再仅按前一个字符 finals/非 alphabet 判断。
- [x] **单测**：`key_pipeline_test::speller_expects_initial_at_current_segment_start`（alphabet zb、initials z；input zb、末段空段 [2,2]、caret2：b Noop 保持 zb，z Accepted）；全量 **1048 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **153 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 不变，`check_golden.sh` rc=0。未提交 git

### 本轮（W2.5：`Punctuator` 数字分隔符非 commit / Forward 完整路径，2026-12-18）

- [x] **punct_number 段与翻译**：`PunctSegmentorWithConfig` 保存 `digit_separators`（默认 `.:`），start=0 且当前分隔符在数字后时 tag `punct_number`；`PunctTranslator` 增 `punct_number` 分支输出原始分隔符候选（type punct、one-key preedit）；同时修正按当前段 `input` 匹配 tag/坐标（避免翻译多段时对后续 raw 段误用前段 punct_number 生成候选导致 `.2` 合并错误）。
- [x] **默认 Forward 与下一数字提交**：`Context` 增 `request/take_pending_digit_separator_forward`（Session `set_input` 后对 composition `forward()` 并清 context menu，得到 `[punct_number guess, empty void]`、menu0、input/preedit `.`、通知 update）与 `request/take_pending_commit_composition`；Punctuator 默认 action 检测数字后分隔符 push_input+request_forward；下一数字/空格在 comp[0] punct_number 覆盖整串时 `abort_composition()` → `push_input(input+ch)` → request_commit_composition；Session 在该标记下执行 `engine.commit_composition()`（提交 `.2`、历史 `punct "."` + `raw "2"`、通知 `update,abort,update,commit,update`）并同步 Session last_committed/type/serial、Lua/encode/refresh。
- [x] **夹具/差分**：新增 `punct-digit-separator-forward`（`minimal` 默认配置 `1 . 2`）覆盖非 commit 路径；修复前 step1/2 共 8 条字段差异（含 commit `.22`、history punct `.2`），修复后全字段 0 差；全量 **154 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 154 行，`check_golden.sh` rc=0；全量 **1048 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Punctuator` 数字分隔符再解释为普通标点，2026-12-18）

- [x] **ReconvertDigitSeparatorAsPunct**：Punctuator 在默认非 commit 数字分隔符状态（input 恰等于分隔符且 comp[0] tag punct_number）再次按同键时，不再追加输入：把 comp[0] tag 改为 `punct`、status=Void，调用 `reopen_previous_segment()` trim 尾部空 void 段并发 update；Engine 重组后得到单段 `[punct guess]`、input `.`、preedit `。`、菜单两候选 。/．。
- [x] **夹具/差分**：新增 `punct-digit-separator-reconvert`（minimal `1 . .`）用例；修复前 step2 9 条字段差异（input `..`、tags punct_number、menu 单候选 `.` 等），修复后全字段 0 差；全量 **155 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 155 行，`check_golden.sh` rc=0；全量 **1048 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Recognizer` `use_space` 开关对齐，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `Recognizer::process_key` 读 `recognizer/use_space`（默认 false），空格仅在 `use_space` 为 true 时参与模式匹配（其他可打印字符 `0x21..0x7e`）；对齐 C++ `(use_space_ && ch==' ') || (ch>0x20 && ch<0x7f)`，避免未开 `use_space` 时尾部含空格 pattern 抢先消费空格。
- [x] **夹具/差分**：新增 `minimal_recognizer_space`（recognizer patterns `space_pair: "^n $"`）与 `recognizer-space-ignored-without-use-space`（n,space：空格不被识别器消费，ExpressEditor 确认「你」，学习 test.userdb，通知 commit,update,select）用例；修复前 10 条字段差异 + files，修复后全字段 0 差；全量 **156 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 156 行，`check_golden.sh` rc=0；全量 **1048 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Selector` 小键盘数字选词，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `Selector::process_key` 按 keycode 判定选词数字：ASCII `0x31..0x39`/`0x30` 与 X11 keypad `KP_1..KP_9`/`KP_0`（`0xffb1..0xffb9`/`0xffb0`）均映射到 1..9/0 的候选下标（同 C++ `Selector::ProcessKeyEvent` 的 `XK_0..XK_9` 与 `XK_KP_0..XK_KP_9` 分支）；`menu/alternative_select_keys` 仍按字符匹配。
- [x] **夹具/差分**：新增 `select-keypad-digit`（minimal `b, KP_2`：第 2 候选「百度」提交，历史 phrase 百度，通知 `commit,update,select`）用例；修复前 KP_2 未被 Selector 消费无提交，修复后全字段 0 差；全量 **157 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 157 行，`check_golden.sh` rc=0；全量 **1048 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Navigator` 小键盘导航与光标移动通知，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `Navigator::process_key` 支持 keypad：`KP_Home(0xff95)`/`KP_End(0xff9c)` 同 Home/End；`KP_Left/KP_Up(0xff96/0xff97)` 光标左移一字符，`KP_Right/KP_Down(0xff98/0xff99)` 右移一字符；Home/End 及 keypad 左右移动后 `notify_update()` 触发 Engine sync compose（对齐 C++ set_caret_pos update），左右移动前 `clear_menu()` 以按 caret 前缀重建 segment 菜单与 context 菜单。
- [x] **夹具/差分**：新增 `navigator-keypad-home`（n,i,KP_Home：caret0、通知 update）与 `navigator-keypad-left`（n,i,KP_Left：caret1、active 前缀 n 对应的 segments[0].end1/menu3 候选 你/你好/诺/preedit n/quality n）2 例；修复前分别 1/6 条字段差异，修复后全字段 0 差；全量 **159 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 159 行，`check_golden.sh` rc=0；全量 **1048 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：Selector/Navigator keypad 单测固化，2026-12-18）

- [x] `gears/tests/key_pipeline_test.rs` 新增 `selector_keypad_digit_selects_candidate`（菜单 a/b/c，KP_2→take_pending_select_index Some(1)）与 `navigator_keypad_moves_caret_and_notifies_update`（input ni，KP_Left 0xff96→caret1 且 update_serial 增加）；无业务代码改动。
- [x] 全量测试 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分沿用上一轮代码结果 **159 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 159 行不变。未提交 git

### 本轮（W2.5：`Selector` alternative_select_keys 排他 + `ExpressEditor` DirectCommit，2026-12-18）

- [x] **Selector**：`menu/alternative_select_keys` 非空且非 ctrl 时只按该串字符定位候选下标，不再回退 ASCII/小键盘数字（对齐 C++ if/else if）；空配置保持数字+KP 数字路径。
- [x] **ExpressEditor DirectCommit**：非 fluid 且无 ctrl/alt/super 的可打印 0x21..0x7e 字符在正在组合时 `request_commit_composition()` 并返回 `Rejected`（对齐 C++ `Editor::DirectCommit`: ctx->Commit()+kRejected）；fluid 则 push_input+begin_editing Accepted。Context 新增 `has_pending_commit_composition`，Engine process_key_inner 在存在 pending commit composition 时暂缓 `notify_unhandled_key`；Session pending commit composition 处理提交/同步后若 accepted=false 则 `notify_unhandled_key` + `on_unhandled_key`（写入 thru 记录）并返回 false。
- [x] **夹具/差分**：新增 `minimal_select_alt`（`menu.alternative_select_keys: "asdf"`）与 `select-alternative-keys-disable-digits`（b,2：2 不触发选词，编辑器 DirectCommit 提交 phrase 把，随后 unhandled_key:2 记 thru 2，通知 commit,update,unhandled_key:2，files 空）用例；修复前 5 条字段差异+files，修复后全字段 0 差；全量 **160 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 160 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`editor/char_handler` 配置与 `ExpressEditor` 字符处理器分派，2026-12-18）

- [x] `gears/src/key_pipeline.rs` `ExpressEditor` 新增 `char_handler: EditorCharHandler::{DirectCommit,AddToInput,Noop}`：`ExpressEditor::default()` DirectCommit、`ExpressEditor::fluid()` AddToInput；`ensure_loaded` 读 `editor/char_handler`（`direct_commit`/`add_to_input`/`noop`，非法保留默认），未绑定可打印字符 0x21..0x7e 按配置分派（不再仅按 fluid 固定）；`editor/bindings` 解析在无 map 时不再提前 return（先读 char_handler）。
- [x] **夹具/差分**：新增 `minimal_editor_char_noop`（`editor: {char_handler: noop}`）与 `editor-char-handler-noop-keeps-composition`（b,`;`：`;` 未绑定，不提交组合，保持 input b/preedit b/段 abc guess/4 候选；unhandled_key:semicolon 仅记 thru `;`，files 空）用例；修复前会按默认 DirectCommit 提交 把，修复后全字段 0 差；全量 **161 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 161 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`Recognizer` `GetMatch` 起点与 confirmed 约束，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `Recognizer::process_key` 对 input+ch 从 `composition.get_confirmed_position()` 起的 active input 执行 `Regex::find`，仅当匹配终点覆盖 active input 末尾且绝对起点（confirmed + found.start）等于 `composition.get_current_end_position()` 或任一 segment.start 时接受（对齐 C++ `RecognizerPatterns::GetMatch`：boost regex_search(active_input) 后 end==input.length 且 start==j/segment start）。
- [x] **夹具/差分**：新增 `minimal_recognizer_tail`（recognizer pattern `late_match: "i;"`）与 `recognizer-rejects-mid-token-match`（n,i,`;`：`i;` 起点在当前段中间不允许，识别器不消费 `;`，Editor DirectCommit 提交 phrase 你、unhandled_key:semicolon 记 thru `;`，通知 commit,update,unhandled_key:semicolon）用例；修复前旧全串 find 会误接受 `;` 保持组合，修复后全字段 0 差；全量 **162 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 162 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.5：`fluid_editor` `AddToInput` 已选段 + raw 尾段菜单/preedit 对齐，2026-12-18）

- [x] **实现**：`ExpressEditor::fluid` 未绑定可打印字符默认 AddToInput（push_input+begin_editing Accepted）已有；Session::set_input 检测实际 Engine composition 末段 tag `raw` 且前段含选中 `abc` 候选时清空 context 菜单并跳过 engine_links 搬运（保持组合段/已选候选供 preedit 渲染，不把前段或整串旧候选暴露为 context 菜单），得到 input `b;`、segments [(0,1 abc guess menu),(1,2 raw guess menu)]、context menu0、preedit `把;`、通知 update。
- [x] **夹具/差分**：新增 `minimal_fluid`（standard processors 的 express_editor 替换 fluid_editor）与 `fluid-editor-adds-unbound-char`（b,`;`）用例；修复前 menu.count 与 preedit（Rust `把b;`/5 候选）差异，修复后全字段 0 差；全量 **163 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 163 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（fluid_editor 空格 Confirm 选中但不 auto_commit，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `ExpressEditor::run_action(Confirm)` 在 `self.fluid && context.menu().is_some()` 时不再走 select_menu_candidate 提交路径，而是清 context 菜单并 `request_confirm_selection()`；Engine.process_key_impl 调 `confirm_current_selection` → mark_confirmed_selection/OnSelect，因 `_auto_commit=false` 只 forward 空尾段并发 `select` 通知，不提交不学习（express 保持原提交路径）。
- [x] **夹具/差分**：新增 `fluid-editor-space-confirm`（minimal_fluid b,space：input b、preedit 把、commit空、history空、segments [abc [0,1] confirmed, void [1,1]]、menu0、通知仅 select、files 空）用例；修复前 9 条字段差异+files，修复后全字段 0 差；全量 **164 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 164 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（ScriptTranslator `effective_input` 多段片段绝对偏移，2026-12-18）

- [x] **修复**：`dict/src/translator.rs` `effective_input` 在非空 `segmentation.input()` 与传入段切片长度不同时，查找当前未翻译（status<Guess）且 tag 匹配的段并返回绝对 `segment.start`（旧空 Segmentation 测试/找不到场景保留 offset0 回退），使 `translate_script_phrases` 的 PhraseCandidate start/end 与 GraphSyllabifier origin 使用绝对坐标；`fluid_editor` 确认段后继续输入 n/i 的候选 start/end 与 preedit 正确。
- [x] **夹具/差分**：新增 `fluid-editor-second-segment`（minimal_fluid b,space,n,i：第二段候选 start1/end2（n）/end3（ni）、preedit `把n`/`把ni`，段 abc confirmed + abc guess）用例；修复前 10 条字段差异（候选 start/end 相对0、preedit `把nn`/`把nii`），修复后全字段 0 差；全量 **165 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 165 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（fluid_editor Return CommitComposition 整串提交 + confirmed 候选学习，2026-12-18）

- [x] **实现**：`ExpressEditor::run_action(CommitComposition)` 在 fluid+context 菜单且 `composition.back().get_selected_candidate().is_some()` 时 `request_confirm_selection()+request_commit_composition()`；Engine pending confirm 走 OnSelect 确认当前段并 notify_select，随后 Session pending commit composition 处理提交整串（历史 phrase 把/phrase 你/raw ""、通知 select,commit,update）。各处 fluid 分支仅在段有 selected candidate 时生效，无段菜单的 Session 阴影 API 路径保留旧 select/commit 行为。
- [x] **学习收尾**：Session pending commit composition 提交前捕获 status>=Confirmed 且带 code 的已选候选，按段序 `learn_selected_entry`（files ba 把 c=1 d=1 t=1、ni 你 c=1 d=1 t=2），last_commit_type 取末候选类型；Guess 段 DirectCommit 与 punct digit 不学习保持。修复首轮全量测试中 `fluid_editor_return_commits_composition` 阴影路径回归（1050 passed）。
- [x] **夹具/差分**：新增 `fluid-editor-enter-commit`（minimal_fluid b,space,n,i,Return：commit 把你、files 两学习词）用例；修复前 10 条字段差异+files，修复后全字段 0 差；全量 **166 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 166 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（多段 confirmed 提交与 core_word_length: 2 差分覆盖，2026-12-18）

- [x] **夹具/差分**：新增 `minimal_fluid_core`（fluid_editor + `translator/core_word_length: 2`）与 `fluid-core-word-multi-confirmed`（b,space,n,i,Return：首段把 confirmed、第二段你确认后整串提交）用例；oracle/Rust 全字段 0 差：commit 把你、history phrase 把+phrase 你+raw ""、通知 select,commit,update、files `ba \t把 c=1 d=1 t=1` 与 `ni \t你 c=1 d=1 t=2`（无额外合并词条），确认 D-081 confirmed 段分别学习在此配置下与 C++ 输出一致，无业务代码修改；全量 **167 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 167 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（fluid_editor Ctrl+Return CommitRawInput 清理未确认段提交，2026-12-18）

- [x] **实现**：`gears/src/key_pipeline.rs` `ExpressEditor::run_action` 将 `CommitRawInput` 从 `CommitScriptText` 拆开；input 非空且正在组合时 `clear_non_confirmed_composition()` 清除尾部未确认 guess 段（保留 confirmed 段并 forward 空尾段）+`request_commit_composition()`；Session pending commit 提交 Engine.commit_composition：confirmed 把 + 尾 raw `ni` → commit `把ni`、history phrase 把/raw ""/raw "ni"（raw 来自空尾段+剩余输入）、通知 commit,update，仅学习 confirmed 的 把（files ba 把 c=1 d=1 t=1）；无组合时保持 raw 提交回退。
- [x] **夹具/差分**：新增 `fluid-editor-ctrl-return-raw`（minimal_fluid b,space,n,i,Control+Return：commit 把ni、3 条历史记录、仅学习 把）用例，修复前 commit bni/单 raw/无 files（5 条字段差异+files），修复后全字段 0 差；另新增 `fluid-editor-backspace-after-confirm`（b,space,BackSpace：confirmed 把退回 guess b、input b/preedit b/menu4 候选/通知 update）覆盖用例 0 差；全量 **169 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 169 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（fluid_editor Shift+Return CommitScriptText 脚本文本上屏，2026-12-18）

- [x] **实现**：`engine/src/composition.rs` 抽自由函数 `script_text(segmentation, keep_selection)`（Composition::get_script_text 委托）；`ExpressEditor::run_action(CommitScriptText)` 改为 `context.request_script_commit()`；`Context` 增 pending_script_commit 与 request/take；Session 按键后检测该标记，取 `script_text(context.composition(), true)`（confirmed 把文本 + guess 你 preedit ni → `把ni`）写 last_committed/last_commit_type，随后 `context.clear()` 仅发 update，不写 commit_history/不学习/files 不变。
- [x] **夹具/差分**：新增 `fluid-editor-shift-return-script`（minimal_fluid b,space,n,i,Shift+Return：commit 字段 `把ni`、history 空、通知仅 update、files 空）用例；修复前 commit `bni`、history 单 raw、通知 commit+update，修复后全字段 0 差；全量 **170 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 170 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Editor CommitComment 空注释仍消费按键，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `ExpressEditor::run_action(CommitComment)`：有候选但 comment 为空时不再 `return Noop`，不请求提交/不改输入/不通知，最终 `Accepted`，对齐 C++ `Editor::CommitComment`（仅 comment 非空才 sink+Clear，但函数恒 true）。
- [x] **夹具/差分**：新增 `fluid-editor-commit-comment`（minimal_fluid b,space,n,i,Control+Shift+Return：input bni、preedit 把ni、菜单 你 phrase comment空、commit/history 空、通知 []）用例；修复前通知多 `unhandled_key:Shift+Control+Return`，修复后全字段 0 差；全量 **171 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 171 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Editor Escape CancelComposition 清除未确认段保留 confirmed 前缀，2026-12-18）

- [x] **修复**：`api/src/session/input.rs` Session::set_input 的混合前缀判定将尾段条件从仅 tag raw 扩展为 `tag raw || segment.start==segment.end`：当已选前缀（前段 abc 已选候选）后接空 guess 尾段时，清 context 菜单并跳过旧候选链接搬运，保留组合供 preedit 渲染。`ExpressEditor::CancelComposition` 已走 clear_previous_segment/clear 路径，Escape 将 bni 回退 b 保留 confirmed 把 + 空 guess [1,1]。
- [x] **夹具/差分**：新增 `fluid-editor-escape-after-confirm`（minimal_fluid b,space,n,i,Escape：input b、preedit 把、context menu0、segments abc confirmed [0,1] + 空 guess [1,1]、通知 update）用例；修复前 preedit 把b/menu5，修复后全字段 0 差；全量 **172 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 172 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Editor Ctrl+BackSpace BackToPreviousSyllable 先 reset composition 再 reopen，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `ExpressEditor::run_action(BackToPreviousSyllable)` pop_input 成功后先 `composition_mut().reset(&current_input)`，等效 C++ PopInput 同步 update 触发 Engine Compose 弹出未确认尾段/forward 空段，再 `reopen_previous_segment()` trim 空尾段并将 confirmed 段 reopen 为 guess 并第二次 notify_update；fluid bni 按 Ctrl+BackSpace 后最终单段 abc [0,1] guess、menu5、preedit b、通知 update×2。
- [x] **夹具/差分**：新增 `fluid-editor-ctrl-backspace-syllable`（minimal_fluid b,space,n,i,Control+BackSpace）用例；修复前 preedit 把、segments confirmed+空段、menu0、单 update，修复后全字段 0 差；全量 **173 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 173 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Editor Ctrl+Delete DeleteCandidate：XK_DELETE 修正与撤词不移除当前菜单，2026-12-18）

- [x] **修复 keycode**：`gears/src/key_pipeline.rs` `XK_DELETE` 由错误 `0xff9f`（KP_Delete）改为 `0xffff`（X11 Delete，key_table Delete 0xffff / C++ Editor bindings）；此前 Ctrl+Delete 完全未绑定落入 unhandled_key:Control+Delete。
- [x] **撤词不撤显示**：`EditorAction::DeleteCandidate` 改为 `context.request_delete_candidate()`；Session 按键后处理：读取 context 菜单高亮候选，存在则先 `notify_update`，按候选 code/text 对用户库 `update_entry(-1)` 并 persist（prediction/sentence 跳过），再 `notify_delete` + `run_lua_delete`，但不 remove_candidate，当前菜单仍保留原5候选；files `ba 把 c=-1 d=0 t=1`、通知 update,delete。单测更新为 `editor_delete_candidate_requests_session_delete`（0xffff Ctrl、pending=false→true）。
- [x] **夹具/差分**：新增 `fluid-editor-control-delete-candidate`（minimal_fluid b,Control+Delete）用例；修复后全字段 0 差；全量 **174 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 重生成 174 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Editor DeleteChar 无字符可删仍 Accepted + 清零 t9-delete 通知登记，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `ExpressEditor::run_action(DeleteChar)`：调用 `context.delete_input(1)` 后恒返回 `Accepted`（C++ Editor::DeleteChar 调 DeleteInput 后 return true；无可删位置时不发 update 但按键不 unhandled）。b 光标末尾按 Delete 得 input b/preedit b/菜单5/通知 []，不再出现 `unhandled_key:Delete`。
- [x] **夹具/差分/账本**：新增 `fluid-editor-delete-at-end`（minimal_fluid b,Delete）用例，修复后全字段 0 差；运行差分报 stale `t9-delete-2-notifications`，确认该 W7.9 登记因 Delete 不再 unhandled 而自动消解，删除账本条目（37→36），W7.9 余 `t9-nav-left` notifications 1 条；全量 **175 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 175 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（ScriptTranslator enable_correction 探测与回退记录，2026-12-18）

- [ ] **探测结论（未落地）**：临时给 `ScriptTranslator` 加 `enable_correction` 并调用既有 `algo::NearSearchCorrector`，用 oracle 方案 `translator/enable_correction: true` 采集 `n`,`o`：C++ 输入 n 菜单仍 3 候选 你/你好/诺；输入 no 菜单 诺(正常 no)+你(纠错 ni, quality 1.0000000100000006)。Rust 因 `NearSearchCorrector::search` 简化实现把 n 的邻键 b/m 也加入纠错音节边，输入 n 错产 把/百度/吧/北京/百 5 候选，差异 4 条。该接线与临时夹具已全部撤回（translator.rs 无残留、fixtures 恢复 65 schemas→clean build），待按 C++ `NearSearchCorrector::ToleranceSearch` 重写 corrector 并处理 path is_correction/credibility 与 max_corrections=4 后再落地。
- [x] 回退后干净重建 fixtures 复验：合成差分 **175 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 175 行 `cmp=0`；未提交 git。

### 本轮（ScriptTranslator enable_correction 落地 + corrector 单字符邻键门控，2026-12-18）

- [x] **实现**：`dict/src/translator.rs` ScriptTranslator 新增 `enable_correction: bool`（默认 false，`configure_with_namespace` 读 `{namespace}/enable_correction`）；`translate` 中开启时调用 `syllabifier.enable_correction(NearSearchCorrector::new())`，将纠错音节边注入 Script 词图。
- [x] **corrector 修正**：`algo/src/corrector.rs` `NearSearchCorrector::search` 仅在 `len >= 2` 时展开键盘邻键替换（转置已要求len>=2），避免单字符拼音缩写前缀 n 经邻键 b/m 被误当成 ba 等合法音节；保留完整匹配与原样插入及既有 replaced/transpose 行为。
- [x] **夹具/差分**：新增 `minimal_script_correction`（`translator/enable_correction: true`）与 `script-correction-near-neighbor-o`（n,o）：输入 n 仍正常候选 你/你好/诺，输入 no 输出正常 诺(no)+纠错 你(ni，quality 1.0000000100000006、preedit no)；修复前 Rust 因单字符邻键误产 把/百度/吧等5候选/4条差异，修复后全字段 **0 差**；全量 **176 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 176 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（ScriptTranslator 近邻纠错多位置组合枚举，2026-12-18）

- [x] **修复**：`algo/src/corrector.rs` `NearSearchCorrector::search` 对长度>=2 前缀不再只枚举单处键盘邻键替换，改用递归 `collect_variants` 在最多5处位置选择原字符或邻键替换（distance 累计阈值5，对齐 C++ ToleranceSearch 传入 threshold=5），并保留原样完整匹配与相邻转置。输入 bo 现在同时产出单处替换 b→n 的 诺(no) 与两处替换 b→n,o→i 的 你(ni)。
- [x] **夹具/差分**：新增 `script-correction-first-letter-neighbor`（minimal_script_correction b,o：2候选 你 quality1.0000000100000006 preedit bo + 诺 quality1.0000000080000002 preedit bo）用例；修复前仅单候选 诺（menu.count/text 2条差异），修复后全字段 0 差；全量 **177 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 177 行，`check_golden.sh` rc=0；全量 **1050 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（近邻纠错多位置组合单测固化，2026-12-18）

- [x] `algo/tests/corrector_test.rs` 新增 `case_near_multi_position_substitute`：prism 音节 ni/no，输入 bo，断言 edge[0][2] 同时存在 is_correction 标记的 ni 与 no；锁定 D-092 递归多位置邻键替换行为，无业务代码改动。
- [x] 全量测试 **1051 passed / 0 failed / 17 ignored**（新增1条），fmt/clippy 通过；合成差分沿用 D-092 实现结果 **177 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 177 行 `cmp=0`。未提交 git

### 本轮（Recognizer use_space: true 空格消费差分覆盖，2026-12-18）

- [x] **夹具/差分**：新增 `minimal_recognizer_space_on`（recognizer `use_space: true` + `space_pair: "^n $"`）与 `recognizer-space-consumed-with-use-space`（n,space：input/preedit `n `、单段 abc [0,2] tags 含 space_pair status guess、菜单 你/你好/诺、通知 update）覆盖用例，oracle/Rust 全字段 0 差，确认 D-071 的 use_space 启用分支与 pattern tag 注入已对齐，无需业务代码修改；全量 **178 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 178 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Navigator KP_Right/KP_Down 到末尾回绕 GoHome，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `Navigator::process_key` 的 `0xff98 | 0xff99`（KP_Right/KP_Down → RightByChar）分支在 caret 后无字符且 caret>0 时 `begin_editing()` + `set_caret_pos(0)` + `notify_update()`，对齐 C++ `MoveRight || GoHome`；不回绕时仍清菜单并右移一字符。
- [x] **夹具/差分**：新增 `navigator-keypad-right-wraps`（minimal n,i,KP_Right：input ni、caret_pos0、preedit ni、菜单 你 phrase、通知 update）用例；修复前 caret2/通知空（2条字段差异），修复后全字段 0 差；全量 **179 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 179 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Navigator KP_Left/KP_Up 到开头回绕到末尾，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `Navigator::process_key` `0xff96 | 0xff97`（KP_Left/KP_Up → LeftByChar）分支增加 else if caret==0 && input非空：`begin_editing` + `set_caret_pos(input.len())` + `notify_update()`，对齐 C++ `MoveLeft || GoToEnd`；不回绕时仍清菜单左移一字符并发 update。
- [x] **夹具/差分**：新增 `navigator-keypad-left-wraps`（minimal n,i,KP_Home,KP_Left：KP_Home 后 caret0；KP_Left 回绕到 caret2、input/preedit ni、菜单 你 phrase、通知 update）用例；修复前 caret0/通知空（2条字段差异），修复后全字段 0 差；全量 **180 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 180 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（ExpressEditor Home + Delete 中间删字符差分覆盖，2026-12-18）

- [x] **夹具/差分**：新增 `editor-home-delete-char`（minimal n,i,Home,Delete）：Home 后 input/preedit ni、caret0、菜单 你、通知 update；Delete 后 input/preedit i、caret0、菜单空、通知 update；oracle/Rust 全字段 0 差，确认 XK_DELETE=0xffff 修正后普通 DeleteChar 绑定及 caret 重组/通知已对齐 C++，无需业务代码修改；全量 **181 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 181 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Navigator Ctrl+Left/Ctrl+Right 音节移动后 notify_update，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` Navigator ctrl 分支：`XK_LEFT` previous_syllable_start、`XK_RIGHT` next_syllable_end 设置 caret 后补 `notify_update()`；同时 ExpressEditor ctrl 左右分支也补 notify（一般由先行的 Navigator 消费）；对齐 C++ LeftBySyllable/RightBySyllable 的 update 通知，使引擎按新 caret 重组并刷新菜单。
- [x] **夹具/差分**：新增 `editor-control-left-syllable`（minimal n,i,h,a,o,Control+Left：caret0、preedit nihao、段 [0,5] guess、菜单 你好/你、通知 update）用例；修复前通知为空（1条字段差异），修复后全字段 0 差；全量 **182 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 182 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Editor CommitComment 非空注释 sink+Clear 不写历史，2026-12-18）

- [x] **实现**：`engine/src/context.rs` 新增 `pending_sink_text: Option<String>` 与 `request_sink_text/take_pending_sink_text`；`gears/src/key_pipeline.rs` `run_action(CommitComment)` 对非空 comment 改 `request_sink_text(comment)`，不再 request_commit raw 或手工清输入/菜单；`api/src/session/input.rs` 按键后处理 pending sink text：last_committed=comment、last_commit_type raw，`context.clear()` 仅发 update，不写 commit_history/不学习/不 notify commit，返回 accepted。
- [x] **夹具/差分**：新增 `minimal_fluid_hints`（fluid_editor + translator spelling_hints:1 + always_show_comments:true）与 `fluid-editor-commit-comment-text`（b,space,n,i,Control+Shift+Return：选中 你 comment ni）用例；oracle/Rust 均 commit字段 ni、history空、通知仅 update、files空；修复前 Rust history.len1、通知 update+commit（2条字段差异），修复后全字段 0 差；空注释仍 Accepted 无通知（D-085）保持；全量 **183 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 183 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Navigator Ctrl+Left/Ctrl+Right 无位移不发 update，2026-12-18）

- [x] **修正**：`gears/src/key_pipeline.rs` Navigator ctrl 分支不再无条件 notify：仅当 target != caret 时 begin_editing/set_caret_pos/notify_update；两端无位移时不改状态不通知但仍 Accepted。修复上轮在末尾按 Ctrl+Right 多发的 update（Oracle 通知为空）。
- [x] **夹具/差分**：新增 `editor-control-right-syllable`（minimal n,i,h,a,o,Control+Right：最终 caret5、preedit nihao、菜单 你好/你、通知 []）用例，修复前多1条 update 通知，修复后全字段 0 差；既有 Control+Left 实际移动仍通知 update；全量 **184 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 184 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Navigator Ctrl+Left 起始边界不动/不通知覆盖，2026-12-18）

- [x] **夹具/差分**：新增 `editor-control-left-at-start`（minimal n,i,KP_Home,Control+Left：KP_Home 使 caret0，Ctrl+Left 仍 caret0、input/preedit ni、菜单 你 phrase、通知 []）覆盖用例，oracle/Rust 全字段 0 差，确认 D-100 的 target==caret 保护覆盖左边界，无需业务代码修改；全量 **185 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 185 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（Navigator Ctrl+Right 从开头实际移动/通知覆盖，2026-12-18）

- [x] **夹具/差分**：新增 `editor-control-right-syllable-step`（minimal n,i,h,a,o,KP_Home,Control+Right：KP_Home 使 caret0，Ctrl+Right 后 caret5、input/preedit nihao、单段 [0,5] guess、菜单 你好/你、通知 update）用例，oracle/Rust 全字段 0 差，确认 D-100 target!=caret 实际移动分支通知与光标位置正确，无需业务代码修改；全量 **186 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 186 行，`check_golden.sh` rc=0；全量 **1051 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（NearSearchCorrector 完整键盘邻键表 + 数字键容差单测，2026-12-18）

- [x] **实现**：`algo/src/corrector.rs` `keyboard_neighbors` 从仅 a-z 字母扩展到 C++ `keyboard_map` 全部可打印按键：数字 `1..0`、`- = [ ] \ ; ' , . /` 的邻键映射（如 `1→2 q w`、`0→9 - o p [`、`;→l '` 等），补齐数字/标点键盘容差布局。
- [x] **单测/验证**：`corrector_test` 新增 `case_near_digit_keyboard_neighbor`（prism 音节 1i、2i，输入 1i → edge[0][2] 中 2i 标记 is_correction）；全量测试 **1052 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **186 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 186 行 `cmp=0`。未提交 git

### 本轮（fluid_editor 配置 char_handler direct_commit 覆盖默认 AddToInput，2026-12-18）

- [x] **夹具/差分**：新增 `minimal_fluid_direct_char`（fluid_editor + editor.char_handler direct_commit）与 `fluid-editor-direct-char-override`（b,`;`：未绑定字符走 DirectCommit 提交 phrase 把，history phrase 把+thru `;`、通知 commit,update,unhandled_key:semicolon、files空）用例；oracle/Rust 全字段 0 差，确认 D-076 配置读取优先级能覆盖 fluid 默认 AddToInput，无需业务代码修改；全量 **187 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 187 行，`check_golden.sh` rc=0；全量 **1052 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（fluid_editor F5 toggle_selection 选中但不 auto_commit，2026-12-18）

- [x] **修复**：`gears/src/key_pipeline.rs` `run_action(ToggleSelection)`：`reopen_previous_segment()` 失败且 context 有菜单时，若 fluid 且 composition.back 已有 selected candidate，则清 context 菜单 + `request_confirm_selection()`（Engine ConfirmCurrentSelection→OnSelect 按 `_auto_commit=false` 标段 Confirmed/forward 空尾段/notify_select，不提交不学习）；express 与阴影无段候选路径保持原 select_menu_candidate。
- [x] **夹具/差分**：新增 `minimal_fluid_toggle_f5`（fluid_editor + editor.bindings F5: toggle_selection）与 `fluid-editor-toggle-selection-f5`（b,F5：input b、preedit 把、commit/history 空、segments abc confirmed + void [1,1]、菜单空、通知仅 select、files空）用例；修复前 Rust 错误提交 把并学习 files/通知 commit,update,select（9条字段差异+files），修复后全字段 0 差；全量 **188 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 188 行，`check_golden.sh` rc=0；全量 **1052 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（ExpressEditor F5 toggle_selection 自动提交对照覆盖，2026-12-18）

- [x] **夹具/差分**：新增 `minimal_express_toggle_f5`（express_editor + editor.bindings F5: toggle_selection）与 `express-editor-toggle-selection-f5`（b,F5：commit 把、history phrase 把、菜单空、通知 commit,update,select、files `ba 把 c=1 d=1 t=1`）用例；oracle/Rust 全字段 0 差，与 D-105 fluid 下仅 select 不提交/不学习形成对照，确认配置化 toggle_selection 两种编辑器 auto_commit 分支均正确，无需业务代码修改；全量 **189 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 189 行，`check_golden.sh` rc=0；全量 **1052 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（ExpressEditor F5 commit_raw_input 对照覆盖，2026-12-18）

- [x] **夹具/差分**：新增 `minimal_express_raw_f5`（editor.bindings F5: commit_raw_input）与 `express-editor-commit-raw-f5`（b,F5：最终 input/preedit 空、commit `b`、history phrase→单 raw `b`、菜单空、通知 commit,update、files空）用例；oracle/Rust 全字段 0 差，确认 D-083 的 CommitRawInput 在 express 单段 guess 组合下提交 raw `b`、清组合及通知口径正确，无需业务代码修改；全量 **190 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 190 行，`check_golden.sh` rc=0；全量 **1052 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（ExpressEditor F5 commit_script_text 对照覆盖，2026-12-18）

- [x] **夹具/差分**：新增 `minimal_express_script_f5`（editor.bindings F5: commit_script_text）与 `express-editor-commit-script-f5`（b,F5：guess 段 preedit b 经 sink 直接上屏；commit字段 b、input/preedit空、history空、通知仅 update、files空）用例；oracle/Rust 全字段 0 差，确认 D-084 的 script_text 与仅 clear/update 语义同样适用于 express 自定义绑定，无需业务代码修改；全量 **191 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 191 行，`check_golden.sh` rc=0；全量 **1052 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 下一步

- [x] Round 63 残余已解决：`fluid_editor` `AddToInput` 已选段+raw 尾段菜单/preedit 对齐（D-078）。

- [x] W1.7 increment 5：filters 迁引擎组件（`reverse_lookup_filter`、`contextual_suggestions` 重排、charset/single_char filter、t9 单字提权、`lua_filters` 懒挂）
- [x] W1.7 increment 6：影子提交（挂起提交统一结算/合成键 fallback 缓冲口径对齐）+ `option_state` 镜像收口
- [ ] W2 进行中：继续 W2.1/W2.2 剩余 `enable_*`（补全限制/纠错待做）、句子提交 `UpdateElements`/`core_word_length` 分段学习/衰减细化、用户库浮点精度/事务回滚、纠错与 T9 增量、`canonicalize` 更多规则/错误回退；W2.5 `speller` `FindEarlierMatch` 提交后递归切分余串分支；W2.7 `schema_list`/`switch` 等；W2.6 剩余 reverse_lookup_filter tag 差分、memory 完整学习、unity_table_encoder、cjk_minifier
- [ ] 无 `engine` 段 schema 的 fill-in 分歧（C++ 空链透传 vs Rust 补标准链，D-010 延伸；probe2 nd-* 记录）
- [ ] 合成账本剩余簇：23 条（W3.7 Lua 23：`lua-translate` 10 / `lua-select` 13，最末一簇）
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
- 2026-12-19 续做 W2.5 `Editor::Confirm` fallback 提交语义：先用 C++ oracle 造 probe 定位——fluid editor 输入完整编码连按两次空格，C++ `Confirm = ConfirmCurrentSelection() || Commit()`，首次空格确认候选并 forward 出空尾段，再次空格对空尾段确认失败转 `Commit()` 提交整个 composition（「你好」+ raw 空尾段）并学习用户词；Rust `EditorAction::Confirm` 原在无菜单可确认、input 非空时直接 `request_commit(input,"raw")`，把整串编码当 raw 上屏且不学习（probe 5 条差异）。改为 composition 末段为 `end==start` 且无选中候选的空尾段时走 `request_commit_composition()`（express_editor 首次空格即 `_auto_commit` 提交、无 translator 纯输入末段是 `end!=start` 的 raw 段，均不受影响）。新增 `fluid-editor-two-space-commits`（minimal_fluid，nihao+双空格）用例 + `api_session_test::fluid_editor_two_spaces_commit_confirmed_composition` 回归（回退修复即失败，确认捕获修复点）；golden 与 cases 192 例，192 cases / 0 未解释 / 36 条已登记 / 0 过期；全量 1053 passed / 0 failed / 17 ignored；fmt/clippy 通过。未提交 git。
- 排障备忘：`cp` 恢复源码会保留旧 mtime，cargo 可能不重编该 crate，导致"改了没生效"的假象（本次 fluid 回归反复失败即此因）；用 `touch <file>` 或 `cargo clean -p <crate>` 强制重编。

### 本轮（W2.5：`Speller::FindEarlierMatch` 递归拆分分支，2026-12-19）

- [x] **oracle 定位递归语义**：造 probe（`auto_recurse` 词典 你=ni / 你哈=niha / 哈=h，`minimal_speller_auto_recurse` 关 `enable_sentence`）实跑 C++，确认 `FindEarlierMatch` 在缩到首个可自动上屏候选（`ni` 提「你」）并提交后，若余串 `hz` 无菜单、但更短前缀 `h` 命中表类「哈」，会按余串当前段起止**递归再提交一次**——一次按键产出两段提交、commit 文本累积「你哈」、通知 `update,update,commit,update,update,update,commit,update,update`。修复前 Rust 只有首段提交且余串停在 `hz`（8 条差异）。
- [x] **实现**：`Session::find_earlier_match(start, end, delimiters)` 复刻 C++ 循环——从 `end-1` 向 `start+1` 逐字节 `set_input` 重建菜单（每次一 update）、命中整串可自动上屏的 table/Simple 候选即 `commit_composition()`；提交后余串无菜单且 `composition.get_current_start_position()==0`（C++ `end` 归零条件）时按余串当前段起止递归；未命中恢复整串。提交文本按 C++ commit 缓冲口径**累积**到同一 `last_committed`（「你」+「哈」→「你哈」）。替换原先写死的「首次提交 + 两次 `notify_update()`」失败路径模拟（那两次 update 实为 C++ 递归未命中时的 `set_input` + 恢复）。
- [x] **回归/差分**：新增 `api_session_test::speller_find_earlier_match_recurses_on_remaining_input`（断言 commit「你哈」、历史两条 table、余串 z）。夹具新增 `auto_recurse.dict.yaml` + `minimal_speller_auto_recurse` + `speller-auto-select-recursive-match` 用例；C++ oracle 重生成 193 行 golden（前 192 行逐字节不变），全量 **193 cases / 0 未解释 / 36 条已登记 / 0 过期**，`check_golden.sh` rc=0。
- [x] 全量 **1054 passed / 0 failed / 17 ignored**，`cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。

### 本轮（W2 剩余项推进：simplifier 配置对齐，2026-12-19）

- [x] **W2 剩余项盘点**：plan.md 里 W2 未勾的 W2.1/W2.2 剩余（enable_*、core_word_length 分段拼接、纠错、T9 增量）、W2.4/W2.5/W2.6/W2.7/W2.8 中，纠错接入（D-091/D-092）、黑名单、`enable_user_dict`/`enable_completion`/`enable_sentence`、encoder 标记 `\x7fenc\x1f`、inline ascii/keypad/uppercase、schema_list/switch 基础组件、contextual 类型分组、memory 事务回滚均已在基线或前几轮实现，主体不缺。
- [x] **差分可行性排查**：core_word_length 分段拼接（`ConcatenatePhrases` 的 queue 跨 commit 累积）用 `minimal_fluid_core` 造多组 probe（n,i,Return,h,a,o,space,Return 等），oracle 的 files 只产出单词 `ni 你`/`hao 好`——正常按键路径下 C++ 每段 confirm 即 flush queue，`queue_` 不会累积多个 intelligible phrase，故无可观察差异；simplifier 需 opencc `.ocd2` 数据，oracle fixture 无编译产物，无法差分；schema_list 时间排序/switch 单选折叠属 switcher 会话语义，oracle harness 走普通 session 无通路。三项均改走源码级对齐+单测。
- [x] **simplifier 配置对齐（W2.6/W2.8）**：`SimplifierConfig::from_schema` 补 `tip` 别名、`option_name` 缺省 `simplification`、`random` 读取；`Converter::random_convert` 默认方法 + `Opencc` 实现（`rand()%NumValues` 选一形式）；`Simplifier::convert` random 分支。新增 `simplifier_test` 2 条。全量 **1056 passed / 0 failed / 17 ignored**，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过，合成差分 193 cases 0 未解释 / 36 已登记 / 0 过期，`check_golden.sh` rc=0。未提交 git。


### 本轮（W2.7-S 独立立项落地：Switcher 会话与 user_config 持久化，2026-12-19）

- [x] **立项**：新增 `local_docs/proj-w2.7-switcher.md`（Switcher 本体 + `user.yaml`）与 `local_docs/proj-w2.8-opencc.md`（OpenCC 差分数据链路与词级转换对齐），plan.md W2.7/W2.8 挂接。
- [x] **oracle 可达性确认**：`default.yaml` 加 `switcher: {caption, hotkeys:[F4], save_options, fold_options, option_list_separator}` 后用普通会话就能唤出 Switcher——F4 后 status schema=`.default`、preedit=`prompt`、options=`{_fold_options, dumb}`、菜单为「当前方案（折叠态包成 `unfold`）/ 折叠摘要 / 开关 / 其余方案」；Down 移动高亮加 `paging` tag，Space/数字选择，Esc 退出，激活态 F4 跳下一个 `schema` 候选，选中方案触发 `update,option:*` 通知并写 `user.yaml`。
- [x] **实现 S1–S4**：新增 `crates/api/src/user_config.rs`（`<data_dir>/user.yaml`）、`crates/api/src/session/switcher.rs`（`SwitcherSettings`/`Switcher`/`SwitcherAction`、方案列表 `case` 条件 + `schema_access_time` 倒序 + `fix_schema_list_order`、`switches` toggle/radio/折叠摘要、默认 `selector` 键位与数字选择、Space/Return/Esc、`HighlightNextSchema`）；`Context` 增 `set_switcher_prompt`/`replace_switcher_menu`/`set_segment_selected_index`/`set_option_without_refresh`；`Session` 增 `switcher`/`user_config`/`switcher_schema_entries`/`pending_switch_schema`，`process_key` 顶部接 Switcher，`get_context`/`get_status` 与 `active_context*` 激活分支；门面 `switch_schema` 写 `previously_selected_schema`/`schema_access_time` 并落盘、会话创建时 `RestoreSavedOptions`；`oracle-diff::capture_step` 改读 active context。
- [x] **差分与回归**：两侧 `reset_user` 同步清 `user.yaml`；用例新增可选 `user_yaml` 预置（固定 `schema_access_time`）；夹具 `build_fixtures.py` 的 `default.yaml` 加 `switcher:` 段、`mode/wubi`、`case` 条件条目（`minimal_table` 假条件隐藏、`minimal_select` 真条件保留），新增 `minimal_radio` 方案；`synthetic.json` 追加 8 例 `switcher-*`（含 radio 归一、toggle 持久化与跨用例恢复、recency 排序、case 过滤）；重生成 golden 201 行（旧 193 例中仅 `speller-auto-clear-max-length` 的 C++ options map 多记录两个 false 键，比对归一后无实质变化；golden 可由干净夹具逐字节复现），**201 cases / 0 未解释 / 36 条已登记 / 0 过期**；新增 `crates/api/tests/w2_7_switcher_test.rs` 5 条（打开/展开/切换并落盘、恢复、recency 与 `fix_schema_list_order`、Esc 与切方案、radio 归一）。
- [x] 全量 **1061 passed / 0 failed / 17 ignored**，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。后续小项见立项文档 §7（`.default` 初始方案恢复、Switcher 内部 `key_binder`/`selector/*` 配置与 `page_down_cycle`）。

### 本轮（W2.8-O OpenCC 差分链路起步：O1–O3 部分，2026-12-19）

- [x] **O1 数据进夹具**：新增 `tools/oracle-fixtures/opencc/`（官方 `t2s.json` + `CJK_Compatibility_Ideographs`/`TSPhrases`/`TSCharactersExt`/`TSCharacters` 四个 ocd2，约 104KB）；`build_fixtures.py` 复制到夹具 `opencc/`，新增 `trad.dict.yaml`（裡/裏/體/電話/臺）与 `minimal_simplifier`（`filters: [uniquifier, simplifier@simplifier]`，`simplifier/opencc_config: t2s.json`、`tips: all`）。
- [x] **O2 oracle 首例**：`minimal_simplifier` + `l`/`i` + `options: {simplification: true}` 实跑 C++：候选 `里` comment `〔裡〕`/`〔裏〕` type `simplified`（2 条，说明 C++ 过滤链是 uniquifier 先、simplifier 后）。
- [x] **O3 部分**：`attach_simplifier` 门控改按 `{ns}/option_name`（缺省 `simplification`，`legacy` 保留）；`Opencc::from_named` 文件优先于内置配置；tips 缺省引号改 `〔〕`。探针差异 12 → 2 条，剩余 `menu.count`（C++ 2 / Rust 1，uniquifier 与 simplifier 过滤顺序在 Rust 侧相反）待后续处理。探针未入 golden，`synthetic` 仍 201 cases / 0 未解释 / 36 条已登记 / 0 过期。

### 本轮（W2.8-O 收口：OpenCC 官方 MARISA ocd2 读取 + 词级多形式 + O4 全矩阵，2026-12-19）

- [x] **O3 filter 顺序语义**：`api/src/session/input.rs` 引擎路径（`engine/filters` 已挂 `uniquifier` 先于 `simplifier`）在 Session 收集后仅当 `shadow_path || enabled_simplifiers.is_empty()` 才再包 `UniquifiedTranslation`；simplifier 展开后的同形候选不再被二次合并。`l,i` 得 2 条 simplified `里`（comment `〔裡〕`/`〔裏〕`），差异清零。
- [x] **OpenCC 官方 ocd2 读取层**：新增 `crates/gears/src/opencc_dict.rs`（依赖 `rsmarisa`/`serde_json`）：解析 OpenCC JSON 配置（group short_circuit/union、ocd2/marisa），读取 `OPENCC_MARISA_0.2.5` trie（common_prefix_search/lookup）与尾部 SerializedValues；实现 `ConvertText` 贪心最长前缀、`ConvertWord` 精确多值匹配/未命中链式部分转换/至少一次整词命中才返回 forms（对齐 C++ `opencc.cc`）。`Opencc::from_file` 对 JSON 配置优先构建 `OpenccChain`；`Opencc::convert_text/convert_word` 接入链；`attach_simplifier` 先查 `data_dir/opencc` 文件再回退内置。夹具新增官方 `s2t.json` + `STPhrases/STPhrases_GeneratedFromRegionalPhrases/STCharacters.ocd2`（约 1.1MB）与 `simp.dict.yaml`（发/后/干/里/头发）。
- [x] **O4 差分矩阵 16 例**：`minimal_simplifier`（t2s）加 none/char/comment/format/excluded/option 变体与 s2t/inherit_on/inherit_off 方案；`simplifier-t2s-l-i`、`-none-li`、`-char-li`、`-char-dianhua`、`-all-dianhua`、`-comment-li`、`-format-li`、`-excluded-li`、`-option-li`、`-s2t-multi-fa`（發/髮 两 simplified 各 comment 〔发〕）、`-s2t-original-hou`（後 simplified+原样后 phrase）、`-s2t-word-toufa`（頭髮）、`-inherit-on/off-fa`（原注释 fa 保留/丢弃）。s2t 多形式初始 5 条 menu.count 差异，接入 MARISA 链后全部 0 差；全量 **215 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 215 行，`check_golden.sh` rc=0。
- [x] 全量测试 **1061 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。plan.md W2.8 勾选，`local_docs/proj-w2.8-opencc.md` O1–O5 完成。

### 补充（W2.2 纠错候选上限 4 差分探针，2026-12-19）

- [x] **夹具/差分**：新增 `corr_many.dict.yaml`（波 bo100 / 诺 no90 / 你 ni80 / 比 bi70 / 窝 vo60 / 微 vi50 / 哦 ob40）、`minimal_script_correction_many`（`translator/enable_correction: true` + `menu/page_size: 10`）与 `script-correction-limit-four`（bo：oracle/Rust 均只显示 波 + 4 个纠错 诺/你/比/窝，limit 后 微/哦 不出现）、`script-correction-normal-vi`（vi：微 + 邻键纠错 波/比/窝，0 差）2 例；确认当前 Rust/引擎候选路径在 page_size 10 下与该上限行为一致，无业务代码修改；全量 **217 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 217 行，`check_golden.sh` rc=0；全量 **1061 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git

### 本轮（W2.4 Table 用户词短语进入 Poet 造句词图，2026-12-19）

- [x] **实现**：`crates/dict/src/translator.rs` `make_table_sentence` 不再只以主词典构造词图，新增 `table_word_graph`：对每个音节图可达起点调用 `UserDictionary::lookup_phrases`（按 `enable_user_dict` 与 `disable_user_dict_for_patterns` 门控，charset filter 生效），把 `UserPhraseMatch` 转 `PhraseEntry`（text/code_ids/custom_code/weight/quality_len）先放入 `start→end` 桶，再以 `max_homographs` 剩余容量追加主词典条目（对齐 C++ `TableTranslator::MakeSentence` user_dict → dict 的桶填充顺序）；句子直接用 `Poet::make_sentence_with_context_and_compare`（`LeftAssociate`）与 `sentence_candidate_from_poet`。
- [x] **回归**：`dict/tests/table_sentence_test.rs` 新增 `user_phrase_participates_in_table_sentence_graph`（系统词 你 ni100/好 hao90/吗 ma80：nihaoma 首选句 `你好吗`；设置用户词典 `ni hao \t泥好` 高权重后同输入首选句 `泥好吗`），验证用户短语确实参与 Poet 词图而非仅作生成后的额外候选；原 4 条 table_sentence 回归保持通过。
- [x] 全量 **1062 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **217 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 217 行 cmp=0（未新增动态学习型 oracle 夹具）。未提交 git

### 本轮（W2.8 OpenCC RandomConvertText 逐前缀随机取形式，2026-12-19）

- [x] **实现**：`crates/gears/src/opencc_dict.rs` DictNode 增 `convert_text_with(text, pick)`，`OpenccChain::random_convert_text` 对每个 conversion 链节点逐位置取 `match_prefix` 命中的 forms 并用 RNG 选择（对应 C++ `Opencc::RandomConvertText` 的 `rand() % matched->NumValues()`），未匹配字符原样前进；`Opencc::random_convert_text_with_seed` 用可复现伪随机源驱动链，`Converter::random_convert` 对官方 MARISA 链使用时间 seed 调该方法，非 MARISA 路径保留旧 forms 回退。
- [x] **单测/验证**：新增 `gears/tests/opencc_random_test.rs::marisa_random_convert_picks_each_prefix_independently`：官方 s2t 链对 `发后` 64 个 seed 均只产生 {發後,發后,髮後,髮后} 中结果且覆盖多个组合，确认两个位置独立随机而非整串单形式随机。全量 **1063 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **217 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 217 行 cmp=0。未提交 git。

### 本轮（W2.2 纠错上限 4 真正限流 + W2.7 Switcher page_down_cycle/懒菜单，2026-12-19）

- [x] **W2.2 `max_corrections=4`**：`dict/src/translator.rs` 新增 `is_correction_path(graph, code, end)` 沿音节图 edges 检查路径 props.is_correction，`translate_script_phrases` 对纠错候选累计计数，第5个起跳过（对齐 C++ `ScriptTranslation::Next` 的 `correction_count_ > max_corrections_`）；oracle-diff 对 `.default` Switcher raw 菜单口径暴露此前页面快照掩盖的差异：bo 原 Rust 7 候选（含 微/哦）vs C++ 5，修复后 波+诺/你/比/窝一致；新增 `translator_options_test::near_correction_limited_to_four_candidates` 回归。
- [x] **W2.7 Switcher `page_down_cycle`**：`SwitcherSettings` 增 `page_down_cycle`（读 default.yaml `menu/page_down_cycle`）；`switcher_selector_key` NextPage 先 `menu.prepare(page_start+page_size)` 展开 raw 菜单；当 `count <= page_start` 且 cycle=true 回卷 index=0 并 `highlight_with_tag` 打 `paging`（否则消费无动作）；Context Switcher 菜单改 `FifoTranslation` 懒加载并在 refresh 后 `prepare(page_size)`，raw candidate_count 初始5、NextPage 后10 与 C++ 一致；`oracle-diff` 对 `.default` 活跃 Switcher 采 raw active context menu，普通会话保持原 page 快照；新增 `switcher-page-down-cycle`（F4,Page_Down：selected_index0、tags paging、menu raw count10）用例。默认 `default.yaml` 加 `menu/page_down_cycle: true`。
- [x] 全量 **220 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 218 行，`check_golden.sh` rc=0；全量 **1064 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。

### 本轮（W2.7 Switcher `.default` CreateSchema 初始方案恢复，2026-12-19）

- [x] **实现**：`crates/api/src/user_config.rs` 增 `get_string`；`crates/api/src/session/switcher.rs` 增 `Session::create_default_schema_id`（对齐 C++ `Switcher::CreateSchema`：`fix_schema_list_order` 为真忽略 previous；否则读取 `user.yaml` 的 `var/previously_selected_schema`，仅当该 id 仍存在于当前经 case 过滤的 schema_list 时恢复，缺失/不在列表回退首项）；`deploy/schema.rs::switch_schema` 对 `schema_id == ".default"` 解析为实际方案后递归切换（避免把 `.default` 当普通 schema id）。
- [x] **回归**：`api/tests/w2_7_switcher_test.rs` 新增 `default_schema_restores_previous_or_schema_list_first`：预置 `previous=alt` 时 `.default` → `alt`；`fix_schema_list_order=true` 时忽略 previous → `minimal`。全量 **1065 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **220 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 220 行 cmp=0。未提交 git。

### 本轮（W2.7 Switcher alternative_select_keys 自定义选词键，2026-12-19）

- [x] **实现**：`SwitcherSettings` 新读 `menu/alternative_select_keys`；`switcher_selector_key` 当 alternative_select_keys 非空且非 ctrl 时仅用其字符位置映射候选下标，不再回退 ASCII/KP 数字（对齐 C++ Selector 分支）；空配置保留原 1..9/0 与 KP 数字路径。
- [x] **回归/验证**：`w2_7_switcher_test::switcher_alternative_select_keys_replace_digits`（default.yaml menu 配 `alternative_select_keys: "asdf"`；F4 折叠菜单后数字2不选中仍 .default；f 位于串下标3选中第3候选 third）。全量 **1066 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **220 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 220 行 cmp=0。未提交 git。

### 本轮（W2.8 OpenCC normalization 归一化阶段，2026-12-19）

- [x] **实现**：`gears/src/opencc_dict.rs` OpenccChain 解析 OpenCC JSON 顶层 `normalization`（CJK_Compatibility_Ideographs 等 DictNode）并在 `convert_text` 中先执行 normalization 再执行 conversion_chain（对齐 C++ ConfigBasedConverter(单阶段 normalization, main)）；`convert_word`/`random_convert_text` 保持仅主链，对齐 librime `Opencc::ConvertWord/RandomConvertText` 直接遍历 converter_->GetConversionChain() 不含 normalization。
- [x] **单测/验证**：新增 `gears/tests/opencc_normalization_test.rs::t2s_convert_text_applies_normalization_before_conversion`（官方 t2s 配置 U+F900 豈→豈→岂、U+FA0C 兀→兀）。全量 **1067 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **220 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 220 行 cmp=0。未提交 git。

### 本轮（W2.8 OpenCC normalization 差分夹具验证，2026-12-19）

- [x] **夹具/差分**：新增 `compat.dict.yaml`（兼容表意字 豈 kao10 / 兀 wu10）、`minimal_simplifier_compat`（simplifier@simplifier + opencc_config t2s.json + tips all）与 `simplifier-normalization-compat-kao`（input kao→岂 simplified comment〔豈〕 preedit kao）、`simplifier-normalization-compat-wu`（wu→兀 simplified comment〔兀〕）2 例；C++ OpenCC 归一化 + Rust 自研链（normalization 先于 conversion_chain）全字段 0 差；全量 **220 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 重生成 220 行，`check_golden.sh` rc=0；全量 **1067 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。

### 本轮（W2.4 Table UnityTableEncoder 派生词进入 Poet 词图，2026-12-19）

- [x] **实现**：`dict/src/user_dictionary.rs` 增 `lookup_encoded_phrases`（内部 `lookup_phrases_with_key_prefix`，prefix 以 `\x7fenc\x1f` 初始化后按原音节 DFS，兼容编码派生词 key）；`ScriptTranslator` 增 `enable_encoder`（configure 读 `{ns}/enable_encoder`）；`table_word_graph` 新增 encode_phrases 参数：普通用户短语填桶后，若启用 encoder，对每个 graph 顶点查 encoded phrases，仅对当前 start→end 桶为空时填入 PhraseEntry（对齐 C++ TableTranslator::MakeSentence 中 encoder_->LookupPhrases 的 `if (!homographs.empty()) continue` 顺序，主词典随后以余量填充）。
- [x] **回归/验证**：新增 `table_sentence_test::encoded_user_phrase_participates_in_table_sentence_graph`（用户库仅写 `\x7fenc\x1fni hao \t泥好`，enable_encoder:true；系统 你/好/吗 下输入 nihaoma 首选句 泥好吗）；全量 **1068 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **220 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 220 行 cmp=0。未提交 git。

### 本轮（W4.4 correction 侧信道双门控 + TapsFor 对齐，2026-12-19）

- [x] **根因**：C++ oracle `run_case` 只调 `correction_set_taps`、从不调 `correction_set_enabled`（真机仅 JNI `nativeSetEnabled` 调）→ `CorrectionPriors::enabled()` 恒 false，C++ 侧恒 priors-off（menu.count=0、space 提交 raw `ni`）；Rust 侧只有 schema `correction/enable` 一道门且 `Session::set_correction_enabled` 直接覆盖 `config.enable`（schema 门与宿主门混一）→ Rust 出纠错候选 诺 并 space 提交，账本 5 条（`correction-typo`/`correction-typo-space`）。两端词典权重域实证一致（你 lang=4.605=ln(100)）；手算 C++ enable=1 时 gain=4.738 ≥ margin 2.0 同样命中 诺 → 新 golden 应与 Rust 现行为一致。correction 候选为 SimpleCandidate 非 Phrase 且 `minimal_correction` 无 Memory，不学习，files 保持 `{}`。
- [x] **Rust**：`scoring::align_taps` 移植 C++ `CorrectionPriors::TapsFor`（取尾部 `code.len()` 个、逐位置字母比对、不一致标 `has_offset=false`、`matched*2 < n` 或长度不足拒绝）；`CorrectionTranslator` 增 `priors_enabled` 字段，`set_enabled` 只设宿主 flag 不再覆盖 `config.enable`；translate 门控 `config.enable && priors_enabled`，taps 经 `align_taps` 后再进 scorer。
- [x] **oracle harness**：`oracle.cpp` `run_case` taps 非空时补 `correction_set_enabled(1)`；`oracle-diff` 在 `set_correction_taps` 后补 `set_correction_enabled(sid, true)`——两端对齐真机 JNI 路径（taps 与 enable 同发）。
- [x] **差分/golden/账本**：C++ 重跑 220 例，新 trace 与旧 golden 仅 `correction-typo`/`correction-typo-space` 两行变化（menu.count 0→1、候选 诺/纠错/correction quality 0.5、commit `ni`→`诺`、history raw→correction/text 诺），其余 218 行逐字节不变；golden 重生成 220 行；账本 36→31 条（W4.4 5 条清零）；`check_golden.sh` **220 cases / 0 未解释 / 31 条已登记 / 0 过期**。
- [x] **测试**：`align_taps` 单测 2 条（尾部取段+不一致标记、半匹配阈值+长度不足）；新增 `correction_requires_host_side_channel_enabled`（宿主门控未设无 correction 候选、设后出 诺/correction）固化双门控；既有 6 处 taps 测试补 `set_correction_enabled`（tags/synthetic/nearby/patch/wubi×2——其中 wubi 两条为 ignored 真实词典用例）。全量 **1071 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。

### 本轮（W2.5/W7.3：Navigator 普通 Left/Right 光标导航 + context 菜单镜像重建，2026-12-19）

- [x] **根因**：`t9-nav-left`（6,4,Left，schema `minimal_t9`）账本 8 条全在 step 2。C++：Selector 的 stacked 键位不绑 Left/Right（键位表无绑定即 kNoop，不经 Prev/NextCandidate）→ `Navigator::Rewind` → `MoveLeft` → `set_caret_pos(1)` → update_notifier → `OnContextUpdate`→`Compose`（active_input `input[0..caret]`="6"，段 0..2→0..1，T9 菜单重译 5 候选）→ `RimeGetContext` 直接读末段段菜单。Rust：Navigator 把带菜单的 Left/Right 当高亮移动（linear 行为，saturating 无变化吞键）、无菜单时无 caret 分支 → Left 完全无效（caret/segments-end/menu/preedit/quality/notifications 8 条）。
- [x] **Navigator**：普通 Left/Right（非 Ctrl/KP、`!_vertical`）按 C++ Rewind/Forward 落地——`begin_editing` + 多段且 caret 落顶点时 spans 跳转（`navigator_jump_left/right` 移植 `JumpLeft/JumpRight` loop 分支，含 `skip_delimiters_backward/forward` 与 `speller/delimiter`）否则 MoveLeft/MoveRight 逐字符；恒消费按键，caret 移动才 `notify_update`（`sync_composition` 重组）。高亮分支仅 linear 布局保留（`_linear`/`_horizontal` 选项；C++ Selector linear 键位 Prev/NextCandidate 语义：caret 在末尾才高亮、Next 越尾吞键、Prev 首候选回还 Navigator、打 `paging` 标签）。
- [x] **镜像重建**：C++ `RimeGetContext` 读末段段菜单，Rust `get_context`/`preedit_text` 读会话 context 菜单镜像（W1.7 管线叠用户词/句候选/lua 懒过滤）。输入不变分支：镜像为空照旧重建；重组时另需 `last_key_recomposed`（Engine 新标志）+ `last_compose_retranslated`（`translate_segments` 新翻译段时置位）+ `segment_menu_diverges`（逐位 text/comment/preedit 比较）——保留段的懒链可能已被管线掏空（回归 `editor-control-right-syllable-step`：段菜单余 1 条，照搬把正确的 2 条镜像写坏），内容相同则跳过（回归 `binder-paging-after`：选项刷新重译后内容一致，重建引发高亮钳位多发 update）。
- [x] **测试**：Navigator 单测新增 2 条（`navigator_arrows_move_caret_in_stacked_layout` 逐字符+边界不动不通知、`navigator_left_jumps_between_syllable_spans` 多段顶点跳转+迴转）；既有 `navigator_highlights_candidates_with_arrows` 改显式设 `_linear`；全量 **1073 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。
- [x] **差分**：C++ 重跑 trace 与 golden 逐字节一致（仅 Rust 改动，golden 不变）；账本 **31 → 23 条**（W7.3 5 / W7.6 2 / W7.9 1 清零，余 W3.7 Lua 23）；`check_golden.sh` **220 cases / 0 未解释 / 23 条已登记 / 0 过期**。未提交 git。


### 本轮（W2.6：`contextual_translation` 引擎/影子双路径 + 多段 fluid 上下文对齐，2026-12-19）

- [x] **引擎 Replenish 窗口**：C++ `ContextualTranslation::Replenish` 的 `kContextualSearchLimit=32` 按 `cache_.size() + queue.size() < 32` 判断，`cache_` 随 `Next()` pop 递减即逐批补充；Rust `ContextualTranslation` 用整个 `cache.len()` 计入已消费部分，32 条后不再拉取（大页菜单截断）。改按 `cache.len().saturating_sub(cache_pos) + queue.len()`；新增 `engine/tests/contextual_test.rs` 2 条（40 条分 32+8 两批降序、类型分组/非组直通）。
- [x] **影子路径口径**：`api/src/rerank.rs` 重写为 C++ 分组门（仅 `phrase`/`user_phrase`/`table`/`user_table`/`completion` 入组）+ 组内 `PhraseEntry.weight + grammar.query(preceding, text, is_rear = end == input_len)` 重排、Phrase 原地写回权重、非组类型先排空当前组后直通；preceding 取提交历史末条（`GetPrecedingText(start=0)`）；新增 `api_session_test::contextual_rerank_gates_nongroup_and_marks_rear`。
- [x] **引擎多段 fluid 上下文**：`ScriptTranslator::translate_in` 原对 `segmentation.segments().iter().find(tag 匹配)` 取到首段（fluid 已确认前缀段 start=0）导致 preceding 恒空；且 `Engine::compose` 翻译期间把组合移出 context，`context.composition().get_text_before` 读到空组合。改为定位当前未翻译段（`status < Guess` 首个匹配段）并从工作 `segmentation` 取 `get_text_before(segment.start)`；`ContextualWeighted` 传段输入切片（对齐 C++ `is_rear` 相对段长度语义）。同轮修正 `ScriptTranslator` 句候选补 `sentence.offset(offset)`（多段绝对位置，`ScriptTranslation` 的 `sentence->Offset(start_)`）与 `has_reliable_phrase` 的 `candidate.start() == offset` 判定（否则多段有严格匹配也会误造句）。
- [x] **夹具/差分**：`build_fixtures.py` 增 `CONTEXTUAL_DICT`（`a` 单码 40 词条）与 `minimal_contextual_table`/`minimal_contextual_fluid`/`minimal_contextual_limit`（`menu/page_size: 50`）、`zh.gram` 重生成（新增 `crates/plugin-octagram/examples/gen_fixture_gram.rs`：`你好世`/`把世`/`你世`/`是$`）；`synthetic.json` 追加 `contextual-table-reorder`/`contextual-fluid-before-text`/`contextual-over-limit` 3 例（223 cases）；`oracle-diff` 普通会话改按 C++ `RimeGetContext` 口径先以 schema `menu/page_size` 预取再 `CreatePage(5,0)`、输出 `candidate_count()` 已备全量（原固定 `CreatePage(5,0)` 导致大页方案少采候选）。C++ oracle 重生成 golden 223 行（旧 220 例仅 `contextual-nihao-shijie` 随新 zh.gram 变化，Rust 同步 0 差），**223 cases / 0 未解释 / 23 条已登记 / 0 过期**，`check_golden.sh` rc=0。
- [x] 全量 **1076 passed / 0 failed / 17 ignored**，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。


### 本轮（W2.5：`navigator/syllable_jump_position` + Ctrl 音节跳转 + ScriptTranslator 全输入长度质量口径，2026-12-20）

- [x] **问题定位**：探针（`ni'hao` 细分隔符输入 + `navigator: syllable_jump_position: before_delimiter`/`after_delimiter`）实跑 C++ oracle 与 Rust 差分 41 条。两处根因：① C++ `Navigator::JumpLeft/JumpRight` 按 spans 求落点后，`before_delimiter` 用 `ToSyllableEnd`（`SkipDelimiterBackward`，`speller/delimiter`）回退分隔符之前；`LeftBySyllable/RightBySyllable` 就是 `JumpLeft/JumpRight(confirmed_pos, loop=true)`；Rust Ctrl+Left/Right 用 `previous_stop/next_stop` 简化（越过分隔符、Ctrl+Right 在 caret3 卡住不跳到 6）且未读配置。② C++ `ScriptTranslator::Query` 的 `end_of_input_ = context()->input().length()`（完整上下文输入，非截断到 caret 的活动段），`full_code_length = end_of_input_ - start_` 用于 quality 分母、`predict_word`、`has_reliable_phrase` 与用户词严格匹配；Rust 原用段切片长度，caret 移入中部时 quality 从 C++ 0.500001 变 1.000001、菜单/重组与 `PreferUserPhrase` 判定也错位。
- [x] **实现**：`crates/gears/src/key_pipeline.rs` Navigator 读取 `navigator/syllable_jump_position`，`navigator_jump_left/right` 增加 `before_delimiter` 落点回退；Ctrl+Left/Right 统一走两个 Jump helper（含 `span_end>=end_of_translation → end_of_input` 回落、确认位置 `get_confirmed_position` 起点、恒 `begin_editing`、仅光标变化时 `notify_update`）。`crates/dict/src/translator.rs` 抽出 `translate_with_end_of_input(input, segmentation, Option<usize>)`：`translate_in` 传 `context.input().len()`，无上下文入口回退段长；`full_code_length = end_of_input - offset` 传入 `translate_script_phrases` 与 `merge_script_candidates`，`predict_word` 改 `offset + consumed == end_of_input`，`has_reliable_phrase` 按 `offset + consumed`。
- [x] **夹具/差分**：`build_fixtures.py` 新增 `minimal_nav_before`/`minimal_nav_after`（插在 `minimal_t9` **之前**：C++ 部署用最后一个引用 `test` 词典的方案的 `speller/algebra` 生成 `test.prism.bin`，排末尾会把全量 quality 前缀改掉）；`synthetic.json` 追加 6 例 `navigator-before-delimiter-{ctrl-left,left-arrow,ctrl-left-twice,ctrl-right,no-delim}` 与 `navigator-after-delimiter-ctrl-right`；C++ 重生成 golden 229 行（旧 223 行逐字节不变，可由干净夹具复现），**229 cases / 0 未解释 / 23 条已登记 / 0 过期**，`check_golden.sh` rc=0。
- [x] **回归/验证**：新增 `key_pipeline_test::navigator_syllable_jump_position_before_delimiter` 与 `api_session_test::navigator_before_delimiter_jumps_before_delimiter_and_recomposes`；全量 **1078 passed / 0 failed / 17 ignored**，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。


### 本轮（W2.4/W2.6：表编码器学习与查询链路对齐，2026-12-20）

- [x] **规则编码器接入**：`dict::dictionary::load_encoder` 从词典 yaml 头读取 `encoder/rules`；`Session` 随 `attach_dictionary` 缓存 `TableEncoder`，换方案/换词典即失效。`translator/encode_commit_history` 缺省由 `false` 改为 `true`、`translator/max_phrase_length` 缺省由 `0` 改为 `5`，对齐 C++ `TableTranslator`。
- [x] **提交学习**：`Session::dfs_encode_phrase` 按 UTF-8 单字递归，逐字取 `lookup_stems → reverse.lookup`，过滤 `encoder.is_code_excluded`，按 `encoder/rules` 合成编码（32 次 DFS 上限）；`encode_phrase` 写 `\x7fenc\x1f` 前缀用户词条并持久化。`learn_selected_entry` 的表翻译器分支按 C++ `TableTranslator::Memorize`：多元素先 `UpdateEntry(e,1)`，再 `EncodePhrase(text,"1")`；历史短语按 `EncodePhrase(phrase,"0")`，不再套脚本翻译器 `UpdateElements(0)`。
- [x] **查询/排序**：`UserDictionary::lookup_words` 的 exact 查询才扫 encoded 派生词，predictive 查询只扫普通用户词；derived 词条 `constructed=true`、comment 为 ` \u{262f} `。`TableEntryTranslation::fetch_user` 先取精确普通+派生用户词，命中即短路；`prefer_user` 对 table 精确候选与 constructed 用户词按 C++ `PreferUserPhrase` 判优；`peek` 在 `(Some(user), None)` 时保留 user-only 候选，修复 `nh` 输入下派生词候选丢失。
- [x] **差分/验证**：专项探针 7 例（`enc-basic`、`enc-learn-two`、`enc-learn-two-lookup`、`enc-sentence`、`enc-sentence-select`、`enc-sentence-lookup`、`table-paged-multi`）修复前 files/menu/quality 差异全部清零；合成全量 **367 cases / 0 差异 / 23 条已登记 / 0 过期**，`check_golden.sh` rc=0；全量 **1078 passed / 0 failed / 17 ignored**，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。


### 本轮（W2.5：`Editor::CommitComposition` fallback 提交，2026-12-20）

- [x] **问题定位**：专项探针（`minimal_fluid` / `minimal_fluid_core` 下 `b,n,i,space,Return`）暴露 C++/Rust 10 条差异：C++ 在空格确认句候选「把你」后 Return 提交「把你」并学习 `ba ni \t把你 c=1`，Rust 却把整串编码 `bni` 当 raw 上屏、files 空、历史仅 1 条 raw。对照 `minimal_fluid` 与 `minimal_fluid_core` 均复现，确认与 `core_word_length` 无关；另测 `max_word_length` 超限 `UpdateElements` / `enable_*` 开关均已对齐（探针 0 差）。
- [x] **修复**：`crates/gears/src/key_pipeline.rs` 的 `EditorAction::CommitComposition` 分支在菜单为空、末段为 `end==start` 且无选中候选的空尾段时改走 `request_commit_composition()`（对齐 C++ `ConfirmCurrentSelection() || Commit()` 的 `Commit()` 分支），不再 `request_commit(input,"raw")`。express_editor 的 Return 绑定 `CommitRawInput` 不受影响。
- [x] **验证**：探针 5 例 10 差 → 0 差；新用例 `fluid-sentence-confirm-then-return-commits-sentence` 入合成夹具，C++ oracle 重生成 golden 368 行（旧 367 行逐字节不变），合成全量 **368 cases / 0 差异 / 23 条已登记 / 0 过期**；新增 `api_session_test::fluid_editor_return_after_confirm_commits_composition` 回归；全量 **1079 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。


### 本轮（W2.1/W2.2：`ConcatenatePhrases` 学习队列跨提交合并，2026-12-20）

- [x] **问题定位**：探针确认 C++ `ScriptTranslator::queue_` 是翻译器成员、跨提交保留——express 编辑器输入非字母字符（大写 `N`；数字会被默认 select_keys 消费触发 OnSelect 自动提交）直达 `Editor::DirectCommit` 提交全 guess 组合，短语入队不 flush，下次确认时按 `ConcatenatePhrases` 合并学习（`kCore<=0` 整队一条 `nihao ma \t你好吗 c=1`；`core_word_length: 4` 滑窗分组保存全部前缀子条目，t=1..6 顺序对齐）；码表翻译器走基类 `Memory::ProcessSegmentOnCommit` 的局部 `commit_entry`，不跨提交。另发现 Rust `composition_learning_snapshot` 的 `filter_map` 丢弃无候选段，使 fluid 组合内裸字符段（`N` 段）这一 flush 边界消失。
- [x] **修复**：`Session` 增跨提交 `learn_queue`；`finish_engine_commit` 分流 script/table，script 侧每次提交先 `commit_pending_transaction + new_transaction`（C++ `OnCommit::StartSession`），flush 走 `concatenate_phrases`（`kCore<=0` 整队一条，否则滑窗分组）与 `save_commit_entry`（超 `max_word_length` 只 `UpdateElements`，否则 `UpdateElements + UpdateEntry(combined,1)`）；`composition_learning_snapshot` 为无候选段保留空标记（未识别即 flush 边界）；`last_commit_type` 跳过空标记。
- [x] **验证**：探针 5 例 3 差 → 0 差；新用例 5 例（`learn-queue-express-direct-commit-combined`、`learn-queue-express-direct-commit-persist-only`、`learn-queue-express-core-upper`、`learn-queue-express-core-three`、`learn-queue-fluid-upper-flush-boundary`）入合成夹具，C++ oracle 重生成 golden 373 行（旧 368 行逐字节不变），合成全量 **373 cases / 0 差异 / 23 条已登记 / 0 过期**；全量 **1079 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。

### 本轮（W2.5：数字分隔符 Forward 固化 + user_table 候选编码串修复，2026-12-21）

- [x] **问题定位**：盘点 plan 过时注记——`Punctuator` 数字分隔符默认非 commit 的 `Forward()`/`punct_number` 段 + 下一数字键合并提交路径、`FindEarlierMatch` 递归拆分分支实际均已实现（`punct-digit-separator-forward`/`-reconvert`、`speller-auto-select-recursive-match` 用例已 0 差）；但暴力探针 `h,a,h,a`（minimal_speller_auto_recurse 形式方案 + auto_split 词典：你=ni/哈=ha/你哈=niha）暴露 1 条 files 差异：C++ userdb `ha \t哈 c=2 d=1.99501 t=2`（第二次提交 user_table 候选也累积学习），Rust `c=1 d=1 t=1`。根因：`TableEntryTranslation::fetch_user` 的用户词候选 `code_string` 用 `entry.code`（code ids）decode，用户词条不走主词典 code ids → 空串，`learn_selected_entry` 空 code 门控跳过学习。
- [x] **修复**：`entry.code` 为空时回退 `entry.custom_code`（userdb 存储串，同 C++ `Phrase::code()` 对用户词返回音节串）。
- [x] **固化**：`minimal_digit_separator_fwd` 方案（默认非 commit）与 `digit-separator-fwd-*` 5 例（Forward 留 punct_number 段、下一数字键 AbortComposition+PushInput 合并提交 `1.2`、同键 reconvert 弹交替标点、Commit+space 后续）；`minimal_speller_auto_split` 方案（auto_split 词典）与 `speller-auto-user-table-repeat-*` 4 例（双提交 userdb 累积、FindEarlierMatch 缩短路径、余串命中、z 无菜单基线）。C++ 重生成 golden 382 行（378 行逐字节不变），**382 cases / 0 差异 / 23 条已登记 / 0 过期**；全量 **1079 passed / 0 failed / 17 ignored**，fmt/clippy 通过；生产代码无新增 unwrap/expect/DBG。未提交 git。

### 本轮（W2 关账：逐项审计 + plan 销账，2026-12-21）

- [x] **审计**：对 W2 顶层未勾项逐条核对实现——`enable_*` 全量开关（`enable_completion`/`enable_word_completion` 缺省回落/`enable_sentence`/`enable_user_dict`/`enable_charset_filter`/`enable_correction`/`enable_encoder`/`strict_spelling`/`encode_commit_history`）逐项确认读取且消费；W2.4 独立配置与惰性扩容（`fetch`/`fetch_user` 的 `LazyTableTranslation` 语义）；W2.5 全部 processor 组件（ascii_composer/recognizer/key_binder/speller/punctuator/selector/navigator/express/fluid）在 `key_pipeline.rs`；W2.6 reverse_lookup_filter 多实例/tags/原地注释、single_char_filter genuine 解包、cjk_minifier（charset_filter）、unity_table_encoder（D-123）、memory 学习（D-125）。
- [x] **结论**：W2 剩余清单中「学习衰减属 W4.7、纠错接入属 W4.4、T9 增量属 W7」均为按计划划归其他工作包的事项，不阻塞 W2 收口；W2.1/W2.2/W2.4/W2.5/W2.6 顶层全部打勾并写入关账注记（销账依据 + 差分证据）。
- [x] **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过；全量测试 0 failed；`check_golden.sh` **382 cases / 0 差异 / 23 条已登记 / 0 过期** rc=0。无代码改动，未提交 git。

### 本轮（W3 开工：分支 w3-lua，W3.0 路线冻结 + W3.1 本机时区，2026-12-21）

- [x] **分支**：按用户要求从 main 切出 `w3-lua` 开发分支。
- [x] **W3.0 决策门**（D-128）：对比两条路线后冻结——保留 luna-core（路线 2）。关键证据：luna-core 标准库完整、唯一硬缺口是 os.date/os.time UTC-only（而万象需要本地时区）；C++ 参考嵌入 PUC Lua 5.4，探针实测输出 `2026-12-21|+0800|CST`；路线 1 需重写 ~1500 行绑定为 unsafe C FFI，风险远大于收益。
- [x] **vendor**：luna-core 4.0.3 源码入仓 `crates/luna-core`（VENDOR.md 记录补丁清单），plugin-lua 改 path 依赖，vendored crate 单独放宽 clippy lints 保持上游排版。
- [x] **W3.1 本机时区补丁**：unix64 下 `os.date`（无 `!`）走 `localtime_r`、`os.time(table)` 走 libc `mktime`（isdst 按 PUC `getboolfield` 语义）、`%z`/`%Z`/`%+` 用真实 gmtoff/zone（原硬编码 `+0000`/`UTC`）；非 unix64 保留上游回退。
- [x] **验证**：plugin-lua 新增 2 测试（期望值经 libc 独立计算）；oracle/Rust 探针 `os.date("%Y-%m-%d|%z|%Z")` 逐字段一致；golden **382 cases / 0 差异 / 23 条已登记 / 0 过期**；全量测试 **1199 passed / 0 failed**（132 个测试目标，含 vendored luna-core 自带单测）；fmt/clippy 通过。未提交 git。
- 附带发现：夹具 shim 的 table-yield 仅 Rust 支持、C++ 只收真 `Candidate`（账本 23 条 W3.7 登记差异根源，后续夹具应改真 Candidate）；两个 `lua_translator@*` 共存时第二个候选可能丢失（待 W3.7 排查）。

### 本轮（W3.1 收口：rime_api/log/require/rime.lua，2026-12-21）

- [x] **rime_api 全表对齐 C++ `RimeApiReg`**：VM 创建即安装（globals.lua）；`get_rime_version`="1.18.0"、`get_sync_dir`="sync"、`get_user_id`="unknown"；修复 `get_user_data_dir` 返回 table 的 bug；打通 `traits.distribution_*` → `XimeApi::set_distribution_identity` → lua 链路（c_api `initialize` 同步注入；oracle-diff 注入 "oracle" 对齐 driver）。
- [x] **新增 regex_match/search/replace**：boost::regex 语义（match 整串、search 全捕获组、replace format_all `$&`/`` $` ``/`$'`/`$$`/`$N`）。
- [x] **get_time_ms** 改单调钟；**log.info/warning/error** 真输出；**package.path** 补 `?/init.lua` 并修复 user/shared 顺序 bug；**rime.lua** 错误不吞。
- [x] **验证**：plugin-lua 新增 6 测试全过；两侧探针 rime_api 输出逐字段一致（43 差全为已登记形态）；golden **382/0/23/0**；**1205 passed / 0 failed**；fmt/clippy 过。未提交 git。
- 附带发现：多 lua_translator 共存**无候选丢失**——之前观察到的丢失源于夹具 shim 的 table-yield（C++ 不支持、Rust 候选位置错位）；探针全用真 `Candidate` 后两侧一致。

### 本轮（W3.2：KeyEvent/KeySequence 接真实实现，2026-12-21）

- [x] **key_mt 修正**：X11 标准位掩码（修复 super 位 16→1<<26、补 caps、release 恒 false 三个行为错误）；repr/parse 走 native（engine::key_event 全表），移除 `_repr` 缓存与自制 named 表。
- [x] **KeySequence 新增**：构造/repr 往返/parse 失败清空/toKeyEvent，对齐 C++ `KeySequenceReg`。
- [x] **验证**：plugin-lua 新增 4 测试全过；两侧探针 key 候选文本零差异；golden **382/0/23/0**；**1209 passed / 0 failed**；fmt/clippy 过。未提交 git。

### 本轮（W3.3 第一刀：Engine + Context API 面对齐，2026-12-21）

- [x] **Context**：补 9 方法（get_script_text/push_input/pop_input/delete_input/confirm_previous_selection/reopen_previous_selection/clear_previous_segment/reopen_previous_segment/clear_transient_options）+ caret_pos 属性 + commit_history 属性对象；get_property 空串语义、select/highlight/confirm/commit 返回值对齐。
- [x] **Engine/Schema**：compose/apply_schema/active_engine/process_key(bool)；Schema 属性化（schema_id/schema_name/page_size/select_keys）。
- [x] **config_mt 对齐 C++ ConfigValue**：修掉数值配置（page_size 等）读不到的 bug（YAML 标量存 String，get_int 原只认 number）。
- [x] **验证**：plugin-lua 新增 6 测试（41 passed）；两侧探针只读面 ctx 候选零差异；golden **382/0/23/0**；**1215 passed / 0 failed**；fmt/clippy 过。未提交 git。
- 剩余（归 W3.7）：Context 写操作对引擎真状态的即时联动（活对象回接，需 Session/Engine 共享 Context）。

### 本轮（W3.3 第二刀：Composition / Segmentation / Segment，2026-12-21）

- [x] **Segment**：`segment_mt` 全方法（clear/close/reopen/has_tag/get_candidate_at/get_selected_candidate/active_text/spans）+ 全局 `Segment(start,end)`；`start↔_start` 同义；`tags` 读取改副本（对齐 C++ 按值返回 std::set，`seg.tags["x"]=true` 不再回流）。
- [x] **Segmentation**：reset_input/add_segment 三规则/forward/trim/get_at 等 14 方法 + input/size 属性；兼容旧夹具 add_segment(start,end,tags)。
- [x] **Composition**：push_back 值拷贝、has_finished_composition 退格判定、spans 等；继承 Segmentation 方法。
- [x] **translator 调用前刷新真组合**：新增 `set_engine_composition`/`run_translator_with_input`，修掉「translator 看到的 ctx.composition 是上一轮分段且 status 恒 kGuess」的真实差异（C++ `(0,2)/kVoid` vs Rust `(0,1)/kGuess`）；translator 的 `segment` 参数按真实段取。
- [x] **验证**：plugin-lua 新增 3 测试全过（44 passed）；两侧探针 8 用例 seg 候选文本零差异（剩余 47 差为既有 sentence/preedit 形态）；golden **382/0/23/0**；**1218 passed / 0 failed**；fmt/clippy 过。未提交 git。
- 下一步：W3.3 其余对象（Spans 属性化、Candidate/Translation/Menu/Phrase/Sentence/CommitEntry）。

### 本轮（W3.3 第三刀：Spans 属性化对齐，2026-12-21）

- [x] **spans_mt 重写**：`count`/`vertices`/`_start`/`_end` 改属性（C++ `SpansReg` vars_get）；remove `count()`/`vertices()` 方法、`iter()`、`add()`；新增 `add_span`/`add_vertex`/`previous_stop`/`next_stop`/`has_vertex`/`count_between`，语义对照 `translator_commons.cc`（二分去重、副本 getter、负值忽略 setter、开区间计数）。
- [x] **调用点**：prelude 两处 `spans:add` → `add_span`；旧测试 2 处改属性式。
- [x] **验证**：plugin-lua 新增 1 测试（45 passed）；两侧探针 9 用例（新增 ri 全 API）spans 候选零差异；golden **382/0/23/0**；**1219 passed / 0 failed**；fmt/clippy 过。未提交 git。
- 下一步：W3.3 其余对象（Candidate/Translation/Menu/Phrase/Sentence/CommitEntry——`cand_mt:spans` 返回 Spans 对象归此轮）。

### 本轮（W3.3 第四刀：Candidate/Phrase/Sentence/Translation/Menu/CommitEntry 收口 + 候选 wire，2026-12-21）

- [x] **候选视图模型**：Candidate/Phrase/Sentence 三视图（独立 metatable 属性/方法）；`get_dynamic_type`/`get_genuine(s)`/`to_phrase`/`to_sentence`/`to_shadow_candidate`/`to_uniquified_candidate`/`append`/`spans()` 返回 Spans 对象，setter 按 C++ dynamic_cast 限制（Phrase text 改写无效）；ShadowCandidate 忽略 inherit 第 5 参（C++ 绑定行为）。
- [x] **Code/DictEntry/Phrase/Sentence**：Code push/print；DictEntry 拷贝/字段/code 副本语义；Phrase(memory,...) 共享 entry、code 活引用、lang_name；Sentence 无全局构造器（对齐 C++）经 wire/内部工厂构造，word_lengths 副本、entrys 副本、entry 活；`Memory.lang_name` 改属性并从 schema 字典取语言名。
- [x] **Translation/Menu/CommitEntry**：Translation(func,..) 构造预取、iter 共享游标、exhausted 属性；Menu MergedTranslation 选举+prepare 懒拉取（candidate_count=已备数）；CommitEntry 三方法无字段；`__xime_run_memorize` 传 CommitEntry。
- [x] **Rust→Lua 候选 wire 全字段**：`encode_candidate_blob`（Phrase/Sentence Entry/Code/spans/word_lengths/components + Shadow/Uniquified 递归）接入 run_filter/流式 filter_step/processor 上下文候选；修 `decode_candidates` 分号切断 bug；SegmentReg::spans 仅 genuine Phrase 贡献。
- [x] **验证**：plugin-lua 新增 4 测试（49 passed）；api 2 个旧测试改 ShadowCandidate 改写；两侧探针 a–k 逐字段零差异，objf 真实 Phrase/Sentence 字段零差异（仅 Sentence entry.weight 差：grammar 缺省惩罚 -12 vs -13.8155，归 W6；合并候选 comment 归属差归 W3.7）；金标清 10 条过期登记（23→13），golden **382/0 差异/13 登记/0 过期**；全量 **1223 passed / 0 failed**；fmt/clippy 过。未提交 git。
- 下一步：W3.4 Config/ConfigValue/List/Map/Item（或 W3.7 调用协议/活对象回接；W3.3 对象 API 面已收口，活对象回接与 W3.7/W6 残差见 D-134）。

### 本轮（W3.4：Config 对象族化到 Rust arena 后端 + 引擎回写，2026-12-21）

- [x] **Rust 后端 `native/config.rs`**：节点 arena（id 模拟 shared_ptr，0=空指针）+ `ConfigStore`；`__xime_config_call` 单入口覆盖 Config/ConfigItem/ConfigValue/ConfigList/ConfigMap 全方法/属性；构造器 `Config(path)`/`ConfigValue(x)`/`ConfigList()`/`ConfigMap()`。
- [x] **路径与 COW**：`/@n`、`@next`、`@before n`、`@after n`、`@last`；写路径沿途浅克隆容器（旧句柄留旧节点，探针 cow=5|changed）、缺失容器按下一路径键定型（x/y/z/@0/a）、类型冲突失败不改树；`is_*` 复现 C++ `!p || ...` 怪癖。
- [x] **标量语义**：GetBool（仅 true/false 大小写无关）、GetInt（0x 十六进制全串→int 截断，回退 stoi 前缀，越界失败）、GetDouble（十进制/十六进制浮点/inf/nan 前缀扫描，含 `-0` 符号、溢出失败）、SetDouble（`%.6f`）；`v.value = 布尔` 报参数错误。
- [x] **静态类型视图**：5 个 metatable；`element`/`get_item`/`get_value`/`get_list`/`get_map`/`get_obj` 按 C++ pushdata 静态类型；set_* 与 list/map 变更参数类型检查；每次返回新包装表（`==` 恒 false）。
- [x] **YAML 读写**：纯 Rust 发射器对齐 C++ `EmitYaml`+yaml-cpp（缩进 2、depth>=3 flow、Literal/DoubleQuoted、空容器、无末尾换行），7 个探针文件逐字节一致；加载经 config crate，空/注释目录文件按空文档成功、失败清空根。
- [x] **回写引擎**：`set_schema_config` 导入 arena 为 schema_bound 条目，`take_schema_config_update` 按 generation 取修改快照；`Session::run_lua_update` 末 `sync_lua_schema_config` 回写 `engine.schema.config`（api 测试实证）。
- [x] **Schema 对象**：`native_schema_source` 改为编译后返回 Config 对象 id；Schema/env schema 代理对象（name/page_size/select_keys 按 `FetchUsefulConfigItems`；config 赋值报参数错误）；保留 get_id/get_name 扩展。
- [x] **清理与测试**：删除旧 prelude 配置表实现与 convert 的 lua_literal/config_item_to_lua；api 更新 2 条（map:get_value API、Schema 属性断言）+ 新增 `lua_config_writes_back_to_engine_schema`；plugin-lua 新增 4 条（ConfigValue/List+Map/路径+COW/文件+写回快照，53 passed）。
- [x] **验证**：两侧探针 13 用例（ca–cl）除 `tostring(bad.config)` 表示外逐字段零差异，7 个保存 YAML 逐字节一致；golden **382 cases / 0 差异 / 13 登记 / 0 过期**；全量 **1228 passed / 0 failed**；fmt/clippy 过。未提交 git。
- 下一步：W3.5 Dictionary/UserDictionary/Iterator/Memory（或 W3.7 调用协议/活对象回接；W3.4 边界见 D-135）。

### 本轮（W3.5：完整 Dictionary/UserDictionary/Iterator/Memory，2026-12-21）

- [x] **真实查询语义**：`Dictionary::lookup_words_iter(code,predictive,limit)` 返回 `(prism 命中键数, 词条)`，`limit` 按 C++ `ExpandSearch` 上限（0→不限）且保留重复词条；`UserDictionary::lookup_words_cpp` 复刻 `UserDictionary::LookupWords`（DB 键前缀扫描、`is_exact_match` 看 `key[len]==' '`、非预测遇非精确即停、limit 只限非精确、精确段权重降序稳定排序、`custom_code` 保留尾空格、多音节精确前缀怪癖）；新增 `UserDictionary::loaded()/has_dirty()`，`ensure_user_dict` 调 `load()`，`run_lua_update` 末按 dirty 统一落盘。
- [x] **Dictionary/UserDictionary 对象**：`mem.dict`/`mem.user_dict` 影子对象对齐 C++ 绑定（`lookup_words` 返回迭代器对象、`decode` 返回音节字符串数组并遇空截断、`name`/`loaded`/`tick` 属性、`UserDictionary:update_entry` 语言名门控）；native 词条 wire 扩为 8 字段（text/comment/preedit/weight/commit_count/custom_code/remaining_code_length/code ids），Lua 解码为 `DictEntry` 对象。
- [x] **迭代器与 Memory**：`__xime_make_entry_iterator` 改为只有 `iter()` 方法与 `exhausted`/`size` 属性（移除影子 peek/next；`iter()` 返回 `(next_func, iterator)`，通用 for / `iter_dict`/`iter_user` 可用）；`Memory` namespace 缺省 `"translator"`，按 `{ns}/dictionary`、`enable_user_dict`、`user_dict` 与 `Language::get_language_component` 决定 dict/user/lang_name 归属（native info 提供 present/name/loaded/tick）；`dict_lookup` 返回 prism 键数>0 且固定重置 iter（limit=ExpandSearch 上限）；`user_lookup` 重置 uter；`decode` 走 `Dictionary::Decode`；`update_userdict`/`update_entry`/`update_candidate`（Sentence 上游 bug 照抄、语言门控）/`start_session`/`finish_session`/`discard_session`（native 事务）/`disconnect` 按 C++ 实现；`memorize` 单槽覆盖、空文本不回调、错误 log.error 不中止。
- [x] **CommitEntry**：`get/update_entry/update` 对齐 `CommitEntryReg`（memory/user loaded 检查、`update` 逐元素 `UpdateEntry(e, commit)` 恒 true、`update_entry` 返回实际更新结果）。
- [x] **测试**：plugin-lua 更新 2 条旧影子测试 + 新增 4 条（字典查询/预测/迭代/decode 截断、用户查询/更新/语言门控/事务/删除、update_candidate 门控 + 单槽 memorize + CommitEntry get/update、enable_user_dict 关闭）；api `lua_memory_iterators_and_userdict_fields` 改默认 namespace（旧脚本传 `"test"` namespace 在 C++ 下无 `test/dictionary` 应为空）。
- [x] **验证**：`check_golden.sh` synthetic **382 cases / 0 差异 / 13 条登记 / 0 过期**；全量 **1232 passed / 0 failed**；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。
- 边界（归 W3.7）：迭代器为 eager 快照；`run_lua_memorize(text)` 仍只传提交文本构造单元素 CommitEntry（真实组合 elements/code 待调用协议重做）；对象为影子表 + native 共享状态而非 userdata 指针；引擎侧 `UserDictionary::lookup_words` 特化路径未动。
- 下一步：W3.6 Reverse/OpenCC/Regex/UserDb/TableDb/DbAccessor（或 W3.7 调用协议/活对象回接）。

### 本轮（W3.6：Reverse/OpenCC/Regex/UserDb/TableDb/DbAccessor，2026-12-22）

- [x] **路径解析**：新增 `native/paths.rs`，读 `configure_search_paths` 注入的 `__xime_user_dir`/`__xime_shared_dir`，未配置回退 `data_dirs()[memory_id]`（`set_data_dir`）；`absolute` 对齐 `std::filesystem::absolute`。
- [x] **Reverse**：`reverses()` 改 `Arc<ReverseDb>` + 句柄注册表；`ReverseLookup` 先查注册表再按 user/shared `artifact_path("{name}.reverse.bin")` 加载，失败 nil；`ReverseDb(file)` 按 user/shared 原路径解析、缺失/损坏仍返回对象（lookup 空串）；`lookup_stems` 走 `\x1fstem`。
- [x] **OpenCC**：`Opencc(filename)` 仅从 user/shared `opencc/` 加载（去掉内置配置回退/猜名），失败记录日志返回 nil；保留 `OpenCC` 别名；`convert_text/convert` 未变化返回原串、`convert_word` 返回 Lua 数组/nil、新增 `random_convert_text`（`gears::Opencc::random_convert_text`，`Converter::random_convert` 委托）；错误不静默。
- [x] **Regex**：非法 pattern 抛带原因 Lua error；`find/match` 搜索首匹配，`is_match` 改整串匹配（对齐 `rime_api.regex_match`）。
- [x] **UserDb / TableDb**：`LevelDbUserDb` 增 `open_read_only`（`create_if_missing=false`）、元数据仅缺失时创建；新增 `PlainUserDb` 实现 C++ `plain_userdb` TSV（`# Rime user dictionary`、`#@` 元数据、`code\tphrase\tvalue`、加载补 code 尾空格/无效行跳过/元数据持久化）；native 重写 userdb：user 优先/shared 回退、`.userdb`/`.userdb.txt`、构造不打开、真实 `open/open_read_only/close` 状态（LevelDb 只读失败保持 read_only=true、TextDb false）、`_loaded/read_only/disabled/name/file_name` 属性、`disable/enable` 仅标志、未加载/只读拒写、`fetch` nil 语义；`UserDb` 缺 name/class 报错、未知 class nil。
- [x] **DbAccessor**：`query(prefix)` 快照游标，`reset/jump` 对齐 LevelDb 恒 true / TextDb `lower_bound != end`，`iter()` 返回 `(next_func, accessor)`，`\x01` 元数据查询去 key 首字节（仅 LevelDb），未加载 query 返回 nil。
- [x] **测试与验证**：plugin-lua 新增 5 条（反查路径/stems、OpenCC 路径/转换、Regex 语义/错误、LevelDb 生命周期+只读、TableDb 格式/accessor/shared 回退）；api 更新 4 条旧影子脚本（3 个 UserDb 测试补 class/open/close，OpenCC 测试链接部署夹具）。golden **382 cases / 0 差异 / 13 登记 / 0 过期**；全量 **1237 passed / 0 failed**；`cargo fmt --all -- --check`、变化 crate clippy 通过。未提交 git。
- 边界：LevelDB 只读在封装层拦写（`rusty-leveldb` 4.0 无只读选项）；`DbAccessor` 为 query 时快照；对象为影子表+原生句柄；`Regex` 为本仓既有扩展按 boost 语义对齐；deployed staging 目录由 `artifact_path` 近似。
- 下一步：W3.8 接通通知器（option/property/update/select/commit/delete 与真实 Engine 状态双向同步；修正 `super` 位、上下文选项读取、候选菜单和选中项）。

### 本轮（W3.7：调用协议重做与全字段候选，2026-12-22）

- [x] **双向候选 wire 全字段**：Rust→Lua 扩展 Entry 为 10 字段（含 `quality_len`/`matching_code_size`）+ Simple preedit/code、Phrase/Sentence `code_string`；Lua→Rust 新增 `__xime_encode_candidate_wire`/`__xime_candidate_state` 完整编码并解码为真实 `CandidatePtr`（Simple/Phrase/Sentence/Shadow/Uniquified 全字段、spans、entry、components、word_lengths、type、code、quality/start/end 覆盖）；engine `SentenceCandidate` 增类型保留与 `restore`，`ShadowCandidate`/`UniquifiedCandidate` 保留基类边界覆盖；native 词条 wire 同步扩 10 字段。
- [x] **translator 真惰性协程**：Lua 侧 pending translations 注册表 + `__xime_translator_begin/step/release`；构造即预取首候选（对齐 `LuaTranslation` ctor `Next()`），`LuaTranslator` 返回惰性 `Translation`（peek/next 逐次 resume），耗尽/错误返回 nil；非 Candidate yield 按 C++ `resume<an<Candidate>>` 拒绝并记 `LuaTranslation::Next error(2): ...`。
- [x] **filter 真惰性、三参数 CandidateList 与候选保留**：filter begin/step 改为真拉取（无上游需求时绝不预取；apply 仅预取首个候选）；传入第三参不透明 CandidateList 标记；流式输出直接解码为真实 `CandidatePtr`（不再重建 Simple），标签门控/候选全字段往返保留；错误停止并记录，不再静默清空。
- [x] **真实 Segment/tags/status 与初始化/回调错误**：`tags_match` 收真实引擎 Segment（含 status/tags）并支持 `(seg, env)` 两参；translator/filter 在调用前同步真实 composition/segment；`init_component` 复用 raw_init 语义记录 autoload/subtable/init/func 错误（`Lua Compoment of ...`），按 C++ Ticket 解析模块 `*klass`、`@alias`、`name_space`；每个组件实例独立 env key，`fini`/tags_match/func 绑定到实例。
- [x] **Drop/fini/GC 与 CommitEntry elements**：LuaTranslator/LuaFilter/LuaProcessor/LuaSegmentor drop 调用组件 `fini` 并按 C++ 析构日志格式记录错误；LuaTranslation 析构触发 GC 节拍（每 256 次 full collect，其余 `step 32`）；`run_lua_memorize` 支持真实 `PhraseEntry` components 构造 CommitEntry elements。
- [x] **测试与验证**：plugin-lua 新增 5 条（翻译惰性预取、filter 全字段+第三参、filter 忽略输入零上游拉取、独立 env/fini/init 错误可见、非 Candidate 拒绝+CommitEntry 真实元素）→ 67 passed；api `schema_lua_translator_adds_candidates` 改用真实 Candidate；golden 清空 13 条 W3.7 登记（`lua-translate`/`lua-select` 的菜单候选/preedit/学习 userdb 全对齐）→ **382 cases / 0 差异 / 0 登记 / 0 过期**；全量测试全过；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。
- 边界（归 W3.8/W3.9）：上下文/Menu/Segment 的写操作仍是影子表，未做 userdata 指针级即时回写与 notifier 双向同步；`Component.*` 仅保留既有字典查询面，sample/wanxiang 的高级脚本兼容归 W3.9。

### 本轮（W3.8：通知器直连与 Context 双向同步，2026-12-22）

- [x] **真实 Context 快照同步**：新增 `LuaRuntime::sync_context`：把 Engine Context 的 input/caret、composition segments（status/tags/selected_index/prompt/段菜单候选）、context 菜单候选与高亮、options 集合、properties map、commit history 与 composition commit text 同步到 Lua；prelude `__xime_update_context` 原位刷新共享 options/properties、重建 Segment/menu 静态视图，`ctx:has_menu()`/`ctx:get_selected_candidate()`/`ctx:get_commit_text()` 按真实组合与菜单读取。
- [x] **通知器直连 Engine Context**：`Session::attach_lua_notifiers` 将 update/select/commit/delete/option_update/property_update/unhandled_key 逐 runtime 接到真实 Engine Context 通知器，回调前先 `sync_context`；schema 切换前按连接 id 断开；`set_input` 内 `engine.set_input` 的中间 update 用抑制标志暂缓，组合完成后统一发最终 update；原有手动 fire_update/option/property/select/delete/commit 调用移除或置空避免重复。
- [x] **Lua → Engine 写回**：`ctx:set_option/set_property/clear/clear_transient_options/push_input/pop_input/delete_input/highlight` 及 select/delete/confirm/commit action 写入回写队列（wire 自定界 ContextOps），processor 路径立刻应用到 `&mut Context`，其余在 Session/facade 安全点 `drain_lua_writes` 应用；应用期间临时抑制通知器避免与 Lua 本地通知重复，通知回调里直接改 `ctx.input` 也会被 shadow diff 收集为 `set_input`。
- [x] **处理器/翻译器/filter 同步**：LuaProcessor 增加按真实 Context 同步并读取高亮下标；LuaTranslator::translate_in 与 LuaFilter::apply_with_context 调用前同步完整 Context（保留段快照覆盖）；Segmentor 同步 Context；上下文选项在 translator/filter/processor 中可读。
- [x] **init 时机与去重**：schema 装配路径为每个 Lua processor/segmentor/translator/filter 预分配稳定 env key 并在 `switch_schema` 时初始化一次（`bound` 构造器复用 env），消除取消预初始化后通知器注册过晚与 filtering 影子重复 init；`super` 位沿用 X11 `1<<26` 并新增 API 验证。
- [x] **测试与验证**：api 新增 `lua_notifiers_sync_real_context_state_and_writes`（通知日志覆盖 option/property/update 菜单与选中项/select/commit，filter 与 notifier 写回选项/属性）与 `lua_processor_context_writes_and_super_bit`（processor 读取选项、写回选项/属性、super 位提交）→ api 179 passed；plugin-lua 67 passed；golden **382 cases / 0 差异 / 0 登记 / 0 过期**；全 workspace 测试全过；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。
- 边界：Lua 侧 Context 仍是影子表/队列回写而非 C++ userdata 指针；回调内 select/confirm 等 action 在安全点应用（非同步重入整个 Engine 管线）；高级 `Component.*`/sample/wanxiang 兼容留 W3.9。

### 本轮（W3.9：万象兼容清单与高级脚本回归，2026-12-22）

- [x] **兼容清单与验收入口**：新增 `tools/wanxiang-compat.md`（逐脚本/能力/回归矩阵）；`tools/wanxiang_acceptance.sh` 扩展运行全脚本 init、auto_phrase、partial_commit、key_binder/super_sequence/charset_filter/super_lookup/super_tips/日期/user_predict 与 super_lookup 回归。
- [x] **正则与初始化错误**：`algo` 切 `fancy-regex` 支持 lookaround/反向引用（修复万象复杂 `erase`/recognizer 模式被拒）；`wanxiang_compat_test` 全量 require/init 脚本并捕获 `log.error` 断言零隐藏错误；坏 `init`/autoload 缺失模块错误真实上报；通知器回调错误统一记录 `Context::Notifier error(2)`，不再被 pcall 静默吞掉。
- [x] **Context/Segment 活状态补齐**：`Segment.prompt` 写入回真实 Context（`segment_prompt` op，修复 raw 字段绕过 `__newindex`）；`clear_non_confirmed_composition`/`refresh_non_confirmed_composition` 对齐移除未确认段并通知；空输入不伪造组合段；`commit_history` 保留类型并实现反向 `iter()` 返回 `(cursor, record)`；`engine:process_key` 合成键写回；`Composition:add_segment` 回写并标记 attached；Session 在写回导致组合变化时重新 `compose()` 并同步段菜单（支持 user_predict 空段预测 panel）；组件 init 期间 property/option 写入经队列落到真实 Context。
- [x] **Component/sample 桥接**：补全 `Component.Processor/Segmentor/Filter/Translator/ScriptTranslator/TableTranslator`（4 参 schema、klass@alias、属性表、query/start/finish/discard/memorize/update_entry/disconnect/set_memorize_callback、applies_to_segment/apply/proceed/process_key_event）与 `Switcher` 方法面；新增非环境测试 `component_compat_test` 覆盖 sample 接口、property/空段 panel/commit_history 与回调错误日志。
- [x] **真实万象脚本回归**：plugin-lua 新增 `wanxiang_scripts_initialize_without_hidden_errors`、`auto_phrase_writes_user_dictionary_entry`（真实 auto_phrase 多段提交写入用户词典）；api 新增 `wanxiang_compat` 8 例：key_binder 自定义 match/send_sequence（含合成键）、charset_filter 配置规则、super_tips prompt+提交、shijian 日期本地时区、super_lookup 辅助码过滤/拒绝、super_sequence 手动排序持久化、auto_phrase、user_predict 学习/预测 panel（v18.4+ 包存在时运行，旧包显式跳过）。
- [x] **验证**：`WANXIANG_LUA=/tmp/wx-pkg tools/wanxiang_acceptance.sh` 全绿；`WANXIANG_LUA=/tmp/wx-new/lua` 的 user_predict 学习/预测回归通过；synthetic golden **382 cases / 0 差异 / 0 登记 / 0 过期**；全 workspace 测试通过；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。
- 边界：万象包自身不含 `lua/data` 时代码文件加载由部署目录提供；`user_predict` v18.4+ 新增 helper 位于包内 `wanxiang.lua`，旧包测试跳过；Context 交互仍为影子表+队列回写，非 C++ userdata 指针级同步重入。

### 本轮（CI 候选对齐测试修复，2026-12-23）

- [x] **`AutoSelectPreviousMatch` 门控**：`crates/api/src/session/input.rs` 补 `max_code_length <= 0 && auto_select_pattern.is_empty()` 条件（对齐 C++ 早退），修复 `max_code_length: 4` 的五笔在未知 4 码（wubi98 抽样条目）上误上屏前缀候选并残留余串的问题（231 条假 commit/候选差异归零）。
- [x] **`LookupWords` 首个 chunk 不排序**：`DictEntryIterator` 首次输出不经 `Sort`，`crates/dict/src/dictionary.rs` 先按 prism 展开序原样输出首桶再对剩余桶堆序择优；修复 `bgf`（隔墙/卫士）与 `dcn`（雄居/友情）2 条补全顺序差异；同步修正 `dictionary_compiler_test` 两个排序断言。
- [x] **差异账本**：registry 清理已修好的 `a`/`e`/`nan`/`pyu` 4 条 candidate-set 登记（14→10）。对齐结果 **1000 条 / 980 一致 / 20 已知（candidate-set 10、order 10）/ 0 未登记 / 0 过期**。
- [x] **验证**：`cargo test --workspace` 全过、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。未提交 git。

### 本轮（W4.1–W4.5 / W4.7–W4.9 收口，2026-12-23）

- [x] **W4.1 DictCompiler**：`expand_dict_files` 只展开一层 `import_tables` 并跳过自引用，checksum 按展开文件 + 自定义 `vocabulary` 词表计算；`CompileState` 按参考收集行/columns/stems，权重 `%`/空权重回落 preset（`vocabulary` 文件名发现、BTreeMap 顺序、min/max 仅过滤 preset 词条）、显式词条豁免 encoder/阈值，无编码词条与 preset 走 encoder；table/prism/reverse 写临时文件后 rename；规则编码词典生成 `reverse.bin` 并写入 `DictSettings`（`ReverseDb::build_codes_with_settings`/`save` 支持 settings 字段）。
- [x] **W4.2 Encoder**：`algo::encoder` 新增 `ScriptEncoder`（最长词优先、32 字符/32 条上限）、`TableEncoder::encode_phrase`（逐字符取码、排除过滤、32 条上限）、`significant_encodings`（相对总权重 5% 阈值、按编码排序）、`max_phrase_length` 上限 32、`exclude_patterns` 整串匹配；`EntryCollector` 增加 `ScriptPhraseEncoder` 并接入新接口。
- [x] **W4.3 Spelling/Syllabifier**：`algo` 继续使用 `fancy-regex` 支持 lookaround/反向引用；`reorder` 与参考 `calculus.cc` 一致保留；`Syllabifier` 实现真正增量缓存 `TryExtendSyllableGraph`（顶点按优先级重新入队续跑 BFS、缓存图快照在剪枝/补全之前、仅纯数字且无 corrector/strict/数字分隔符入缓存、指纹/选项/分隔符变化回退全量），并补缓存失效测试。
- [x] **W4.4 纠错**：`NearSearchCorrector` 改为 Darts 状态转移容错搜索（`Darts::traverse_to`、键盘邻键、阈值 5、多位置替换、最小距离保留）；Syllabifier 调用侧只收 normal 且非纠错描述符、纠错 credibility 固定 -4.60517，更新 transpose 为参考禁用行为；`Prism::effective_max_key_length` 修复 v4 上限 0；新增 `EditDistanceCorrector`（伤删 trie/tips、RestrictedDistance/LevenshteinDistance/ToleranceSearch）。
- [x] **W4.5 二进制/内存模型**：`Prism` 自持镜像 Vector（`from_owned`），删除 `PRISM_BYTES`/`Box::leak` 永久泄漏；Table 页/长词条用 `Arc<[Entry]>`/`Arc<[LongEntry]>` 共享，查询只克隆 Arc，`Table::load` 直接读文件；修复 long-entry `from_long_entries` 丢失累计 credibility/quality_len；交叉测试验证 C++ 可加载 Rust 产物。
- [x] **W4.7 用户词典**：`sync_to_leveldb` 使用 `LevelDbUserDb::write_batch` 原子写并仅在成功后确认 dirty；后台写线程 `drain_dirty_entries` + `confirm_dirty_entries`（值未变才清）；事务 3 秒回滚窗口、新事务确认旧快照、回滚按差重建 dirty；`load_from_leveldb` 不标脏；encoded 词条 StoredEntry code 去前缀、精确查询普通词先于 encoded；`readonly`/`disabled` 标志门控加载/查询/写入。
- [x] **W4.8 持久化互操作**：LevelDB 元数据补可选 `/user_id`（仅缺失 `/db_name` 时创建、不覆盖已有值），Session/API 写线程/同步/恢复传入 name+user_id；损坏库恢复改为 `.userdb.old` 重命名后重建；新增 plain userdb 解析/写入 helper、`UserDictionary::export_plain_tsv`/`import_plain_tsv`（UserDbMerger 语义）、`LevelDbUserDb::uniform_backup/uniform_restore/merge_restore`；`UserDictManager`/C API backup/restore/API import/restore 改走 plain 快照。
- [x] **W4.9 C++ 交叉测试**：新增 `crates/dict/tests/w4_cpp_cross_test.rs`（本机 oracle 存在时运行），覆盖 Rust 编译 main+pack 规则/preset/百分比 → C++ 加载查询 → C++ 纠错插件 → C++ 写 userdb → Rust 读取/损坏 CURRENT 修复 → Rust 同步 → C++ 再读。
- [x] 新增/更新测试：`compiler_w4_test.rs` 5 条、`dictionary_query_test.rs` 4 条、`w4_cpp_cross_test.rs` 1 条、`user_dictionary_test.rs` +5 条（dirty/事务/encoded/plain/readonly）、`user_db_test.rs` +2 条（metadata/uniform merge）、algo corrector/encoder/syllabifier 测试若干。验证：synthetic golden **382 cases / 0 差异 / 0 登记 / 0 过期**；全 workspace 测试 **1270 passed / 0 failed / 32 ignored**；fmt/clippy 通过。分支 `w4-dict-storage`；未提交 git。

### 本轮（W4.6：查询接口对齐，2026-12-23）

- [x] **`Dictionary` 完整查询参数**：新增 `lookup_full(graph, start, blacklist, predict_word, initial_credibility, min_end_pos)`；`lookup` 委托默认参数；长码词条 `match_extra_code` 透传 `predict_word`，`initial_credibility` 叠加到词条权重，`min_end_pos` 过滤旧终点桶。`storage::Table` 新增 `query_with_min_end_pos`（委托 `query_multi`）。
- [x] **多起点 `LookupAll`**：新增 `Dictionary::lookup_all(graph, start_positions, blacklist, predict_word, min_end_pos)`，调用 `Table::query_multi` 单次多源 BFS；`min_end_pos` 非 0 时按 `max_span * 3` 计算 `min_start_pos` 裁剪起点；结果按 `start -> end -> entries` 分组并过滤空桶。
- [x] **跨 pack 单一优先队列**：`LookupWords` 改为每个 `(匹配键, 拼写, 码表)` 一个 chunk，`Dictionary::lookup/lookup_all` 为每个终点收集各码表 chunk 后由同一队列按「精确在前 → 剩余码短优先 → credibility+weight 降序 → 插入序」取出；`LookupWords` 保持首个 chunk 顺序输出、其余走堆序；`lookup` 不再对整桶做全局权重排序（保留 chunk 内存储顺序与 chunk 间优先队列顺序）。
- [x] **用户词典查询选项与脚本预测**：`UserPhraseMatch` 查询新增 `lookup_phrases_with_options(... initial_credibility, min_end_pos ...)`（`min_end_pos` 过滤精确/预测桶，`initial_credibility` 参与权重累加，`start_pos >= interpreted_length` 返回空）；`ScriptTranslator::translate_script_phrases` 透传 `enable_word_completion && offset + consumed == end_of_input` 的 `predict_word`，候选类型改按 `entry.is_predictive_match()` 判定 completion。
- [x] **测试与验证**：新增 `crates/dict/tests/dictionary_query_test.rs` 4 条（`lookup_all` 分组/min_end_pos 与单起点一致、`predict_word` 长码预测桶/初始 credibility/min_end_pos/黑名单、跨 pack 单一队列与 `LookupWords` 首 chunk 规则、用户词典选项过滤与权重叠加）；synthetic golden **382 cases / 0 差异 / 0 登记 / 0 过期**；全 workspace 测试 **1251 passed / 0 failed / 32 ignored**；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。分支 `w4-dict-storage`；未提交 git。


### 本轮（W5 API/JNI/配置/部署/Levers，2026-12-23）

- [x] **W5.1 会话隔离**：`XimeApi` 的会话 option/property/status/page_size/input 按 `session_id` 读写并更新活跃时间；`cleanup_all_sessions`/`cleanup_stale_sessions`（5 分钟）落地；`w5_1_session_state_isolation` 覆盖双会话独立与清理。
- [x] **W5.2 提交队列**：Session 新增 `commit_buffer`，所有上屏入口（选择/原始提交/合成提交/后处理器 sink）累加并修复同键提交顺序（全角数字 `．２` 与 golden 对齐）；`get_commit` 读取即清，C API `commit_composition` 与 raw commit 区分，JNI `getComposition/nativeCommit` 不再重复旧值；`w5_2_commit_queue_and_semantics` 覆盖。
- [x] **W5.3 Context/候选/按键 API**：C API `get_context` 输出 preedit/composition/commit preview/select keys/labels/整页候选，`candidate_list_*` 跨页迭代，`get_candidate_preview`、`simulate_key_sequence` 完整 KeySequence、`change_page`/highlight/delete/state label；`w5_3_context_candidates_and_keys` 覆盖。
- [x] **W5.4 维护生命周期**：新增 `maintenance.rs` 异步线程与 running 状态、join/finalize、部署通知；`deploy/tasks.rs` 实现 `installation_update`/`workspace_update`/`detect_modifications`/`schema_update`/`config_file_update`/`prebuild_all_schemas`/`symlinking_prebuilt_dictionaries`/`user_dict_upgrade`/`user_dict_sync`/`backup_config_files`/`cleanup_trash`/`clean_old_log_files`，未知与需参数任务返回 false；`w5_4_maintenance_and_tasks` 覆盖旧日志清理/异步部署/修改检测/garbage 移入 trash。
- [x] **W5.5 配置 ABI**：`config_open`/`schema_open` 按 staging → prebuilt 解析，`user_config_open` 读写 `user.yaml` 自动保存；`config_get_*` 严格 bool/int(0x)/double/string、`config_get_cstring` 指针保活、`config_get_item`/`set_item`/`clear`/list/map 迭代键 `@n`/`path`、`config_update_signature` ctime 风格签名；`w5_5_config_abi_and_user_config` 覆盖。
- [x] **W5.6 Levers**：`c_api_levers.rs` 按参考读取 staging/prebuilt 基配置与 custom、写 `patch/` 与单选组、签名；`customize_bool/int/double/string/item`、`select_schemas`、schema list 元信息、`set_hotkeys` 按参考返回 false；用户词库 `backup/restore/export/import` 走真实 LevelDB/plain 兼容格式并校验 `db_type/db_name`；`levers_api_test` 新增 `user_dict_export_import_backup_restore`。
- [x] **W5.7 部署与数据管理**：配置编译写入 staging（custom patch 应用）；schema 部署/预构建/词典同步/用户词合并/plain uniform 备份恢复/旧垃圾只移动不删除/日志清理与参考任务名对齐；`w5_7_deploy_tasks_and_user_dict_sync` 覆盖。
- [x] **W5.8 JNI**：替换 `nativeToggleAsciiMode`/`nativeIsAsciiMode`/维护/同步/T9 补丁/模块查询等空实现；`nativeInitialize` 接入 user/shared traits、`nativeSetPageSize` 按方案覆盖并重建应用、`nativeDeploy`/`nativeSyncUserData` 走异步维护与会话重建、用户词库操作前关闭会话后恢复方案、`nativeGetComposition` 一次性返回 preedit/候选/commit/ascii/T9 面板；宿主 JNI 冒烟更新为 `user.yaml`/`t9_digit_user.userdb` 与读清提交语义（本机缺 `javac` 未执行，C API/JNI Rust 编译与 clippy 通过）。
- [x] **W5.9 ABI 决策**：保留 `Xime*` 命名与镜像布局版本化 C API（不直接替换 `rime_get_api/rime_api.h`），由 C harness 与 API 回归保证符号语义/调用结果一致（D-143）。
- [x] **验证**：`cargo test --workspace --offline --no-fail-fast` 全过（1277 passed / 0 failed / 32 ignored）；synthetic golden **382 cases / 0 差异 / 0 登记 / 0 过期**；`c api smoke ok`；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。
- 边界：JNI 宿主 JVM 冒烟因环境无 `javac` 未在本机执行；`Android cross build` 未在本机执行；C 函数表与上游同名但按项目约定使用 `Xime*` 命名，不提供二进制 drop-in `rime_*` 符号。


### 本轮（W6.1–W6.5：Octagram 编码/二进制互操作/生命周期/资源共享，2026-12-28）

- [x] **W6.1 编码策略落地**：`plugin-octagram::encoding::encode` 按 D-003 复刻参考 fork 实际行为（CJK 主区 `[0x4000,0xA000)` 两字节分支不变；第二循环漏 `u <<= 7`，假名/西里尔/Hangul/emoji/扩展区/标点重复输出同一 7 位组并产生参考同款碰撞）；oracle 新增 `probe-encode` / `probe-gram-lookup`（本机忽略目录 `tools/oracle`），Rust 与参考编码向量逐字节一致（`cpp_encoding_vectors_match_reference`）。
- [x] **W6.2 二进制互操作**：新增 `crates/plugin-octagram/tests/octagram_cpp_cross_test.rs`（oracle/build_grammar 存在时运行）：C++ `build_grammar` 生成的 `.gram` → Rust `GramDb` 查询结果与 C++ `GramDb::Lookup` 完全一致；Rust `GramDbBuilder` 产物（7 组多语种搭配 + 1024 条 CJK 填充 = 1031 条词条）→ C++ 读取查询一致；覆盖 CJK、扩展区、假名、西里尔、Hangul、emoji、标点。`GramDb::open` 去掉 `try_into().unwrap()`，`GramDbBuilder::build/build_text` 改返回 `io::Result`（去掉 `expect`）；`tools/oracle/build.sh` 本地增加 `build_grammar` 目标。
- [x] **W6.3 真实 Poet 语法评分**：交叉测试用 C++ 生成的真实 `.gram` 直接驱动 Rust `Octagram::query` 评分；既有 Poet BeamSearch/preceding/多句/增量 cache 测试保持通过；合成 golden 382 cases 仍 0 差异。
- [x] **W6.4 生命周期**：切方案先清空 `session.grammar` 与 `SharedResources::clear_grammar`，再按新方案配置构造 `Octagram`（始终存在实例；无 `grammar/language`、文件缺失/损坏时 db=None，返回默认 non_collocation_penalty -12，对齐参考始终注册的 grammar 组件）；新增 `grammar_lifecycle_clears_and_falls_back` 覆盖无 grammar 方案切换、切回、坏文件降级。附带：grammar 缺省惩罚统一为 -12，D-134 记录的 Sentence `entry.weight` 残差原因消除。
- [x] **W6.5 资源共享**：`GramDb` 持有只读 `MappedFile`（不再整文件 `to_vec` 复制），Darts 单位表仍解析为自有数组；`GramDb::open_shared` 按（路径、大小、mtime）弱引用缓存，跨会话共享、最后一个引用释放后回收（文件变化不命中旧缓存）；`Octagram` 持有 `Arc<GramDb>`，session schema 加载改用共享入口。新增 `shared_open_reuses_until_released`。
- [x] **验证**：`cargo test --workspace` 全过（140 个测试目标 0 failed）；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；`plugin-octagram` 6 单测 + 2 C++ 交叉测试通过。
- 边界/后续：W6.6 可选 `build_grammar` CLI 未做；Darts 仍拷贝 units 数组（非零拷贝映射）；本地 C++ 探针位于 gitignore 的 `tools/oracle`，CI 无 oracle 时交叉测试跳过。未提交 git（分支 `w6-octagram`）。

### 本轮（W6.6：`build_grammar` CLI 与金文件，2026-12-28）

- [x] **W6.6 工具**：新增 `crates/plugin-octagram/src/bin/build_grammar.rs`：位置参数为语言（缺省 `zh-hant`），默认输出当前目录 `<language>.gram`；支持 `-i/--input <FILE>`、`-o/--output <FILE>`（含 `--input=`/`--output=` 写法）与 `-h/--help`；输入空白分隔 `key value` 对，校验权重为有限正数；退出码 0 成功、1 读取/解析/构建/写入错误、2 参数错误。编码与排序沿用 `GramDbBuilder::build_text`（`encoding::encode` + 按编码字节排序），未修改库 API。
- [x] **金文件与契约测试**：新增 `crates/plugin-octagram/tests/build_grammar_cli_test.rs`，配套 `tests/data/build_grammar_input.txt` 与 `tests/data/build_grammar.golden`；覆盖 stdin 输出、`-i/-o` 文件输出、缺省语言 `zh-hant`、金文件字节一致、四组中文/假名搭配查询值与空输入可打开；错误路径覆盖缺权重、非法/非正/非有限权重、缺失文件、未知选项、缺参数与多余位置参数，并确认失败时不写出产物文件。
- [x] **验证**：`cargo test --workspace --quiet` 全过（142 个测试目标 0 failed）；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；`plugin-octagram` 新增 2 个 CLI 测试通过。
- 边界：重复 key 沿用 `DartsBuilder` 去重（稳定排序后首条生效），参考 C++ 实现在重复 key 下分值未定义（实测为 0），本 CLI 仅定义自身确定行为；`.gram` 字节布局与 C++ `MappedFile` 产物不逐字节一致，互操作以查询语义为准（由 W6.2 交叉测试覆盖）。未提交 git（分支 `w6-octagram`）。

### 本轮（W7.1：PinyinMap 完整对齐，2026-12-28）

- [x] **音表与顺序**：`crates/plugin-t9/src/pinyin_map.rs` 采用参考 `T9PinyinMap` 的 413 音节表（同序补入缺失 9 个：`chua/den/dia/fiao/kei/lo/nun/rua/tei`），预建 `code→音节组` 映射；`first_syllable_options` 从 `min(6, len)` 到 1 取数字前缀精确查组、组内按音节表序去重输出 `(pinyin, len)`，不足 `max_results` 时追加首键字母回退（去重）；`max_results=0` 与 C++ 一致（有精确组时返回首项，否则为空）。
- [x] **贪婪分割**：`greedy_split` 改为对齐参考：每轮 `first_syllable_options(剩余数字, 1)` 取首项推进 `digit_length`，空输入/非法数字/非字符边界安全退出；新增 9 个音节都能被对应数字码检出。
- [x] **声调归一与编码**：`preedit::tone_to_ascii` 与参考 `ToneToAscii` 逐码点一致（不再用 Unicode lower）；`pinyin_to_digit_code` 先 `normalize_pinyin_comment`（仅保留 ASCII 字母/空格/声调映射，其余丢弃），归一化为空或含空格无法映射返回 `None`；成功结果存 `OnceLock<Mutex<HashMap<String,String>>>` 缓存（失败不缓存）；`right_commit_utils::pinyin_to_digit_code` 委托同实现，消除重复逻辑。
- [x] **差分与金文件**：`tools/oracle/oracle.cpp` 新增批处理探针 `probe-pinyin-map`（options/greedy/code/normalize，行格式 `kind\targ...\tresult`）；生成 `crates/plugin-t9/tests/data/pinyin_map_golden.tsv`（2041 例：413 音节码与全部音节 code、全部 1..3 位数字组合的 options/greedy、长串与非法输入、max_results 0/1/.../100、声调/标点/Unicode 边界）；新增 `t9_pinyin_map_golden_test.rs` 逐行校验，新增可选 `t9_pinyin_map_cpp_cross_test.rs`（本机 oracle 可用时穷举 1..4 位数字 options/greedy 与边界共 9583 例实时比对，CI 无 oracle 自动跳过）；`t9_pinyin_map_test.rs` 增补 4 项顺序/边界/声调断言。
- [x] **验证**：`cargo test --workspace --quiet` 全过（144 个测试目标 0 failed）；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；`plugin-t9` 新增 PinyinMap 测试全过（含 9583 例 C++ 实时差分）。
- [x] **工具链与 CI 统一**：新增根 `rust-toolchain.toml` 固定 `1.101.0`（`clippy`/`rustfmt`）；CI 四个 job 全部改为 `dtolnay/rust-toolchain@master` + 顶层 `RUST_TOOLCHAIN: "1.101.0"`，test job 校验 `rust-toolchain.toml` 与 CI 变量一致；使用 1.101.0 工具链复跑并修复新 lint（字符范围模式、`mapped_file` 测试模块位置）。
- 边界：`panel_state::get_first_syllable_options` 仍为旧的首键字母回退占位（计划 W7.7 面板状态时接入完整列表）；`LettersForDigit` 未作为独立公开 API 暴露（本 crate 暂无调用）；本地探针位于 gitignore 的 `tools/oracle`。未提交 git（分支 `w7-t9`）。

### 本轮（W7.2：T9 消费计算与真实候选查询，2026-12-28）

- [x] **right_commit_utils 对齐参考**：`parse_syllables` 改为仅 `' '/'\t'/'\''/'\n'/'\r'` 五个 ASCII 分隔符、token 含 ASCII 字母才保留；`compute_consumed_digits_from_pinyin` 改为字节比较避免非 ASCII 边界 panic，去掉 `first_syllable_length` 近似表，末尾回退改用 `FirstSyllableOptions(segment,1)`，无可用音节返回 `NoMatch/0`；多音节首音匹配失败保持 `NoMatch/0`，完整/部分匹配状态与参考一致。
- [x] **候选 end() 换算**：新增 `count_digits_in_prefix(rime_input,end)`（`end` 截断到输入字节长度、统计 ASCII 数字）；API 新增 `T9RimeCandidate`、`Session::t9_query_rime_candidate` 与 `XimeApi::t9_query_rime_candidate`，遍历组合各段菜单已准备候选，按归一化 comment + text 双条件匹配 genuine，返回 `end()` 换算消费位数、`code`、文本与 `is_t9_user`；`processor::right_commit` 增加 `rime_consumed_digits` 参数并优先使用，JNI `nativeT9SelectCandidate` 接入查询（无匹配保持本地计算回退）。
- [x] **差分与金文件**：oracle 新增 `probe-right-commit-utils`；生成 `crates/plugin-t9/tests/data/right_commit_utils_golden.tsv`（857 例）与 `t9_right_commit_utils_golden_test.rs`，新增可选 `t9_right_commit_utils_cpp_cross_test.rs` 实时差分；`t9_right_commit_utils_test.rs` 增补分隔符/回退/状态/声调/`count_digits_in_prefix` 断言；API 回归 `t9_query_rime_candidate_uses_candidate_end_and_derived_spelling` 用真实 T9 schema 验证 `64426`、`64'426`、声调 `nì hào`、同注释不同文本 `你号`。
- [x] **验证**：`cargo test -p plugin-t9 --quiet` 全过；`cargo test -p api --test api_session_test --quiet` 181 passed / 1 ignored；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。
- 边界：`is_t9_user` 已由候选查询捕获，但候选整段消费分支依赖 W7.4 策略移植与 W7.9 T9 用户词召回；`code` 捕获暂取候选自身 `code()`，t9_filter Phrase 码缓存属 W7.6；未提交 git（分支 `w7-t9`）。

### 本轮（W7.7 / W7.8 / W7.10：面板状态、日期翻译与补丁核对，2026-12-28）

- [x] **W7.7 面板状态**：`get_left_panel_state` 在 `unassigned` 非空时清空 `selected_pinyin`/`selected_digit_length`；`panel_digits` 按 `unassigned → selection_candidate_digits → separator_consumed_digits` 多级回退；`get_first_syllable_options` 接入 `pinyin_map` 并输出 `pinyin|len`；`t9_panel_state_test` 新增 4 项断言。
- [x] **W7.8 DateTranslator**：中文触发词表对齐参考（preedit `j t`、digit_code `5468426`、short_code `518`、short_code_delim `5'8` 等）；本地 `pinyin_to_digit_code` 去除空格/`'` 后映射；API `T9DateTranslation` 携带 `idx` 并按参考 `Compare` 规则插入；`t9_date_translator_test` 4 项与 API `t9_date_translator_idx_controls_insert_position` 通过。
- [x] **W7.10 组件注册与补丁**：核对 `ensure_t9_schema_patches` 与参考 `DoEnsureT9SchemaPatches`；修正空 schema 文件命中即停探查；抽出 `ensure_t9_schema_patches_in(schema, user_dir, shared_dir)`；JNI 新增 6 项补丁测试（跳过非 T9、组件注入幂等、schema_id/preedit filter、畸形 packs 修复与 dict/table 判定、旧补丁迁移、导入词库块修复）。
- [x] **验证**：`cargo test --workspace --quiet` 147 个测试目标 0 failed；`cargo test -p xime-jni` 8 passed；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。未提交 git（分支 `w7-t9`）。
- 下一步：W7.3 状态机/Buffer/Processor 完整按键与重建、W7.4 三种右选策略全分支、W7.5 UndoModel、W7.6 T9Filter、W7.9 用户词闭环、W7.11 差分与持久化测试。


### 本轮（W7.3/W7.4/W7.5/W7.6/W7.9，2026-12-28）

- [x] **W7.5 UndoModel**：`undo_model.rs` 按参考完整重写（`delete_min_pos`、阶段 B 位置删除、AbbrevBackspace、联动撤销防连击、RC 释放数字回收/不完整合并、TailConsume 顺序恢复、LC 栈同步、ToBuffer 空段跳过与分隔符钳制）；49 项撤销场景测试全过，移除生产 `expect`。
- [x] **W7.4 右选三策略**：新增 `apostrophe_strategy.rs` 与 `letter_buffer_strategy.rs`，补齐 `DigitSegmentStrategy::handle`；`right_commit_handler.rs` 重写为参考协调器（ClassifyRoute/消费计算/RemoveConsumedSelections/RestorePrevState/策略分发/undo 同步），`RightCommitContext` 携带 `undo_model`；75 项右选处理器测试通过。
- [x] **W7.3 处理器/状态机**：`T9Processor` 持 `Arc<Mutex<SharedT9>>` 活跃共享（JNI 静态入口复用，去掉每键克隆回写）；补齐分隔符 `1`/`'` 语义、左栏锁定、左选与替换选择、`left_panel_mode` 判定、zombie RC/Flush 待发送动作、外部清空同步、undo 派生状态机、回退撤销右选计数；状态机 Idle/Input 清空 `confirmed_pinyin_before_selection`；API 分隔符测试按参考先删末尾分隔符。
- [x] **W7.6 T9Filter**：`is_promotable_single`（真实 PhraseCandidate、单音节 code、单汉字 ≥U+3400、非 completion、start=0）接入窗口与显式路径；Phrase 真实码缓存并供候选查询回退；`'t9` 包装/genuine 保持不变。
- [x] **W7.9 用户词闭环**：API `t9_memorize`/`t9_forget`：Syllabifier+Prism 解析原生音节码优先写 RIME userdb 并持久化；不可解析返回 false 由 JNI 回退数字词库；右选查询缓存 (text, code) 捕获，Forget 校验后回滚；JNI `nativeT9SelectCandidate` 不再无条件写数字库并透传 `is_t9_user`，`nativeT9Memorize/Forget` 先走 userdb。新增 `t9_memorize_prefers_rime_userdb_and_forgets` 覆盖重启召回/回滚，`t9_cross_round_state_sequence_stays_consistent` 覆盖跨轮状态机。
- [x] **验证**：`cargo test --workspace --quiet` 147 个测试目标 0 failed；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。未提交 git（分支 `w7-t9`）。
- 下一步：W7.11 真实 `t9_real` 套件差分（需 T9 数据目录）；其余 W7 功能项已勾选。

### 本轮（W7.11 收尾：真实 T9 场景实时差分，2026-12-28）

- [x] **真实 T9 差分打通**：确认 `t9_pinyin.schema.yaml` 与 `pinyin_simp` 共享词典（旧记录中的 `t9_pinyin.dict.yaml` 并非依赖），以本机 XimeYi 内置数据 + `default.yaml`（含 `punctuator` 预设）构造 `T9_DATA_DIR`，新增 `tools/oracle-fixtures/check_t9_live_diff.sh` 用同一目录驱动 C++ oracle 与 libxime 实时差分 26 个真实 T9 场景。
- [x] **修复真实差异**：`crates/dict/src/translator.rs::syllabify_path` 对齐 C++ `ScriptSyllabifier::GetPreeditString`——输出末尾已是分隔符（如 `'`）时不再追加首个分隔符，消除 `"64'6"` 被拼成 `"64' 6"` 导致 30 条 preedit 差异；新增 `syllabify_path_keeps_existing_separator_without_extra_space` 回归单测。
- [x] **已知差异账本**：剩余 15 条（5 个用例 × 3 字段）均为段菜单搬运预拉全量候选导致深处重复文本被懒去重提前合并，对应既有 W7.6/W7.11 登记类别，登记在 `tools/oracle-fixtures/ledgers/t9_real_live.json`；尝试惰性搬运会破坏合成 golden（529 条差异），按最小修改原则保留现架构。
- [x] **验证**：`cargo test --workspace --quiet` 147 个测试目标 0 failed；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；真实 T9 实时差分 **26 cases / 0 差异（15 条已登记）/ 0 过期**；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过。W7 全部子项完成，未提交 git（分支 `w7-t9`；工作区改动待提交）。

### 本轮（W8.1：oracle 场景性能基准与 M6 预算，2026-12-28）

- [x] **基准工具**：新增 `tools/oracle-bench`（加入 workspace members）：`src/main.rs` 复用 oracle 场景口径驱动 `XimeApi`，采集 `process_key + get_context` 的输入到首屏延迟（全量/冷首键/热键 p50/p95/p99/max）、按键区间进程 CPU（冷/热分离）、场景 setup CPU、峰值与稳态 RSS、并发存活会话增长（含检查点与销毁后 RSS）；支持 `--iterations/--warmup/--sessions/--budget/--json/--only/--no-deploy`，按 `budget.json` 判定并在超预算时退出码 1；`cargo test -p oracle-bench` 3 项纯函数测试覆盖分位数与预算判定。
- [x] **M6 预算与实测**：`tools/oracle-bench/budget.json` 设定 `hot_p95_us 2000`、`hot_p99_us 5000`、`cold_p95_us 20000`、`cpu_per_hot_key_us 1000`、`peak_rss_mb 512`、`steady_rss_mb 384`、`session_growth_mb_per_session 1.0`；`tools/oracle-bench/run.sh` 一键复测。`tools/oracle-bench/run.sh` 实测：synthetic 热 p95 797us / p99 1154us / 冷 p95 355us / CPU 223us/热键 / 峰值 30.7MB / 稳态 25.2MB / 会话增长 0.041MB/会话；t9_real 热 p95 21us / p99 25us / 冷 p95 6639us / CPU 10us/热键 / 峰值 397MB / 稳态 192MB / 会话增长 0.323MB/会话，两套场景均达到预算。
- [x] **已知热点（留 W8.2）**：wubi86 场景（含 `lua_translator@*uuid`）诊断热 p95 134ms、CPU 54.6ms/热键；禁用该 Lua translator 后降至热 p95 2.1ms、CPU 2.1ms/热键，根因为 `plugin-lua::runtime::sync_context` 每键全量同步菜单候选。按最小修改原则本轮不在 W8.1 重构 Lua 运行时，`budget.json` 的 `note` 明确该场景仅诊断不计入预算。
- [x] **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet`（0 failed）；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**。本轮未修改任何 `crates/` 运行时代码，仅新增基准工具与 workspace 成员。未提交 git（分支 `w7-t9`）。

### 本轮（W8.2.1：Lua sync_context 惰性菜单，2026-12-28）

- [x] **根因定位**：`sync_context` 每键把 `segment.menu` 全量候选编码成 Lua 源码并由每个 env 重建静态菜单；wubi86 单键 `g` 有 4206 个候选 / 530KB wire，且每键调用两次，单次 `sync_context` 约 130ms。
- [x] **惰性菜单**：`LuaRuntime` 新增 `runtime_id`；`sync_context` 仅保存 `Vec<CandidatePtr>` 快照（按 runtime 覆盖，替换即释放旧快照）并同步菜单规模，Lua 侧 `menu_methods` 按需通过 `__xime_lua_menu_candidate` 取单个候选 wire 并缓存；保留原 `__xime_make_static_menu` 路径兼容 `set_engine_segments` 等旧调用。新增 `plugin-lua` 单测 `sync_context_lazy_menu_reads_deep_candidates`（500 候选深处取值、越界、空判断与快照替换）。
- [x] **实测**：`tools/oracle-bench/run.sh` 中 wubi86 诊断热 p95 134ms→2.264ms、CPU/热键 54.6ms→2.744ms（峰值 109.7MB→78.0MB）；synthetic 与 t9_real 仍达到预算（热 p95 844us/29us、CPU 229us/11us 每热键）。剩余 wubi 冷键首次词典翻译约 35~75ms 留 W8.2 后续项。
- [x] **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet`（0 failed）；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；真实 T9 实时差分 **26 cases / 0 差异（15 条已登记）/ 0 过期**。未提交 git（分支 `w7-t9`）。

### 本轮（W8.2.2：有界日志，2026-12-29）

- [x] **磁盘日志上限**：`crates/common/src/logging.rs` 为每个 severity 日志文件加 4 MiB 上限（`MAX_LOG_FILE_BYTES`），跟踪已写字节数，写入前若超过上限则截断重写并重置计数；`initialize` 时以现有文件大小初始化计数，`shutdown` 清零。新增 `truncates_log_file_after_size_cap` 集成测试（写入 6 MiB 后校验大小与最新消息保留）。
- [x] **Lua 内存日志上限**：`crates/luna-core/src/vm/exec.rs` 的 `emit_warn` 将未闭合 `to_cont` 拼接缓冲限制为 64 KiB，`warn_log` 仅保留最近 256 条（`WARN_BUF_LIMIT` / `WARN_LOG_LIMIT`），避免长会话 `warn` 持续调用导致内存无限增长；新增 `warn_log_and_buffer_are_bounded` 单测。
- [x] **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet`（0 failed）；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；真实 T9 实时差分 **26 cases / 0 未登记 / 15 已登记 / 0 过期**。未提交 git（分支 `w7-t9`）。

### 本轮（W8.2.3：消除永久缓存，2026-12-29）

- [x] **Lua 原生资源随 runtime 回收**：`luna-core` `Vm` 新增宿主标识 `set_host_id`/`host_id`；`plugin-lua` 新增 `native/resources.rs` 按 `runtime_id` 记录正则/OpenCC/反查句柄/用户库/访问器/Projection/词典句柄，`LuaRuntime::drop` 调用 `clear_runtime` 逐表移除并清空菜单快照；配置 arena 由单一全局 `ConfigStore` 改为每 runtime 独立 `Arc<Mutex<ConfigStore>>`（`config_store(runtime_id)`/`release_runtime`），运行时销毁整份释放。
- [x] **其余有界化**：`plugin-t9::pinyin_map` 拼音码缓存上限 4096（超限整体清空）；C API `runtime().input_cache` 在 `destroy_session`/`cleanup_all_sessions`/`cleanup_stale_sessions` 清理；`luna-core/VENDOR.md` 记录 `host_id` 补丁。
- [x] **测试**：`plugin-lua` 单测 `runtime_drop_releases_native_registries`（runtime 存活时正则/反查/Projection/配置存在，drop 后计数回落到基线）；`plugin-t9` 单测 `pinyin_code_cache_is_bounded`。
- [x] **实测**：`tools/oracle-bench/run.sh` synthetic 热 p95 793us / 冷 p95 350us / CPU 212us / 峰值 41.6MB / 会话增长 0.134MB；t9_real 热 p95 22us / 冷 p95 6433us / CPU 10.3us / 峰值 386.5MB / 会话增长 0.619MB；两套场景均达到预算（会话增长指标为并发存活会话口径，低于 1MB/会话预算）。
- [x] **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet`（0 failed）；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；真实 T9 实时差分 **26 cases / 0 未登记 / 15 已登记 / 0 过期**。未提交 git（分支 `w7-t9`）。

### 本轮（2026-12-29：按 plan-alignment-review 逐项修复）

- [x] **W5.1**：`Session::switch_schema` 接收 `schema/name`（无配置为 `<id>?`），status/schema 通知使用真实显示名；新增回归测试。
- [x] **W2.6/W2.8**：注册裸 `simplifier` 到引擎 filter 链（默认 `t2s.json`，`{ns}/option_name` 门控、`{ns}/*` 配置）；OpenCC 配置 user→shared `opencc/` 解析、缺失不再回退内置配置/名称猜测；删除 legacy 强制开关路径。
- [x] **W2.1/W2.7**：`script_translator`/`table_translator` 独立模式；`echo_translator@ns`、多实例 `history_translator@ns`、`correction_translator@ns` 全量按处方注册。
- [x] **W3.1**：`rime_api.get_sync_dir` 动态注入（installation_update 同步 runtime）；`get_time_ms` 对齐 C++ steady_clock 绝对单调毫秒（macOS CLOCK_MONOTONIC_RAW）。
- [x] **W4.1/W6.4**：preset vocabulary 与 `.gram` user→shared 解析并在 deploy checksum 复用；补 shared 测试。
- [x] **W4.8/W5.6**：Levers restore 严格 userdb 元数据；switcher init 不自动 Load；save_settings 返回语义对齐。
- [x] **W5.3**：C ABI context/status/candidate preview 数据大小与清零、hide_candidate 不填 select_keys/labels。
- [x] **W5.4/W5.7**：ConfigCompiler 编译配置/方案 + custom patch + `__build_info`/ConfigNeedsUpdate/TrashDeprecatedUserCopy；schema_update 不复制源方案；workspace_update 按 schema_list/依赖编译并同步 build 产物；移除 `.xime_deployed`。
- [x] **W5.5/W5.8**：schema/config 共享 ConfigData 缓存与 page_size 写回；UserConfig 外部文件同步；JNI 空值语义、bypass 独立会话+comment、T9 路径 `t9_digit.userdb`、T9 活跃检查/返回值/异步 flush、RimeComposition 参数顺序；更新 jni smoke/c api smoke。
- [x] **W7.3/W7.9/W7.10**：T9 异步 pending/flush 模型、数字词库事务写、Forget 真实返回、JNI T9 入口语义、strip legacy 换行。
- [x] **W8.2 部分**：OpenCC ocd2 去 `Box::leak`（Trie::read）；schema config 缓存 64 条淘汰与部署清理。
- [x] **文档**：plan.md 更新参考 hash/账本计数/20 处状态与修复记录，审查文档追加修复进展。
- 验证：`cargo test --workspace --quiet` 全过；合成 golden 382/0/0/0；`c_api_smoke.sh`、`jni_smoke.sh` 通过；fmt/clippy 通过。未提交 git（分支 `w7-t9`）。
- 未闭环：W1.7 影子路径、W2.4/W3.9/W7.6/W7.9/W7.11 已登记真实差异、Lua 活对象模型、W8.2 expect/unwrap 清理、W8.3/W8.4/W8.5。

### 本轮（2026-12-29：真实套件差异清零与引擎翻译流修复）

- [x] **W2.4 五笔码表顺序**：`crates/dict/src/dictionary.rs` 修复 `syllable[code.len()..]` 非字符边界 panic；`drain_first_then_heap` 对齐 C++ `DictEntryIterator::FindNextEntry`（首个 chunk 只先出头一条，随后所有 chunk 按堆序弹出），wubi 87 条差异清零、seed 2 条清零，`ledgers/wubi.json` 与 `known-diffs.json` 清空；同步 `lookup_uses_single_priority_queue_across_packs` 的 `lookup_words` 期望为堆序。
- [x] **W7.6/W7.9/W7.11 T9 真实套件清零**：T9 引擎链路惰性搬运 + 跳过脚本 eager 文本去重交由菜单懒 uniquifier；`MergedTranslation` 移除耗尽子流前先取走 `take_replacements` 合并补丁（修复首页末槽 `uniquified` 丢失，补 `translation_test` 回归）；真实 T9 `t9_real` 26 cases 0 差异、实时 C++ 差分 `t9_real_live` 26 cases 0 差异，两本账本均已清空。
- [x] **T9 候选查询**：`Session::t9_query_rime_candidate` 优先遍历 context 菜单完整候选流（逐页惰性 `get_candidate_at` 拉取），再回退段菜单已预备候选；修复 `t9_query_rime_candidate_uses_candidate_end_and_derived_spelling` 在惰性菜单下找不到非首页候选。
- [x] **验证**：`cargo test --workspace --quiet` 全过、`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`tools/c_api_smoke.sh`、`tools/jni_smoke.sh` 通过；合成 golden **382/0/0/0**；`T9_DATA_DIR=... check_optional.sh` **26 cases / 0 差异 / 0 过期**；`check_t9_live_diff.sh` **26 cases / 0 差异 / 0 过期**。未提交 git（分支 `w7-t9`）。

### 本轮（2026-12-29：W3.9 万象真实方案差异清零）

- [x] **引擎与运行时**：Lua filter 在 `FILTER_NEED_INPUT` 前已 yield 的候选保留（新增分批拉取只用于连续只吃输入不出候选的全量收集型 filter）；`effective_input` 多段输入按当前段切片与 tag 严格匹配；移除 Session 开始处错误清理活跃 filter 协程的逻辑；翻译器装配失败回退 `EmptyTranslator` 不再伪造 echo。
- [x] **词库/棱柱/拼写代数**：`DartsBuilder` 支持大偏移编码（>=2^21 走 OFFSET_BIT 分支并按低 8 位对齐），修复 `wanxiang_english` 大棱柱退化为空数组；`Transformation` 复刻 Boost 格式串 `$N/${N}/$&`、`\L/\U/\E/\l/\u` 大小写转换；修复 `xform/pattern//` 空替换解析（`dict/translator`、`simplifier`、`reverse_lookup`）；`remaining_code_length` 按参考实现字节截断语义判定 completion。
- [x] **反查/通知**：反查候选按当前段 start/end 定位；`ReverseDb::Build` 同文本按音节串 UTF-8 升序；按键处理期间暂缓 update 派发，待 Lua 翻译写入（property 等）落 Context 后补发（非 property 通知前先补发暂存 update），并在 Session 补发 update 后同步 `Engine` 已组合序号。
- [x] **验证**：完整 `WANXIANG_DIR=... check_optional.sh` **13 cases / 0 差异**（旧账本 543 条已全部过期并清空）；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet` 全过；合成 golden **382/0/0/0**；五笔 **10/0**、T9 真实套件 **26/0**；`tools/c_api_smoke.sh`、`tools/jni_smoke.sh` 通过。未自行提交 git（分支 `w7-t9`）。

### 本轮（2026-12-30：W8.2.4 清理 expect/unwrap 与收窄全局锁）

- [x] **生产 expect/unwrap 清零**：`crates/*/src`（排除 vendored `luna-core`）生产路径由 251 处降为 0。193 处 `.lock().expect(..)` 改为 `unwrap_or_else(|poisoned| poisoned.into_inner())` 恢复毒锁（对齐 C++ 无 poison 语义）；其余涉及 `CString` 默认值、`engine` 可选组件实例（let-else）、`segmentation` 尾段、`dictionary` accessor 空条目、`predict`/`correction`/`prism`/`string_table` 字节解析与降级、`plugin-lua` 正则捕获组，以及 JNI 字符串/数组/对象构造失败时返回 null/继续（不再 panic 跨 FFI 边界）。
- [x] **收窄全局锁**：`plugin-lua` 原生注册表改为按句柄/按状态加锁——`dictionaries()` 值改 `Arc<Mutex<DictionaryState>>`（10 处调用点先克隆句柄再锁单条，I/O 与查词不再占用全局锁）；`user_dbs()`/`accessors()` 同理（15 处）；`projections()` 值改 `Arc<Mutex<Projection>>`（3 处，加载/应用在全局锁外执行）；`regex` 克隆 `Regex` 后在锁外匹配；`opencc` 存 `Arc<Opencc>` 后在锁外转换；`reverse_handles` 克隆 `Arc<ReverseDb>` 后在锁外查询；`menu` 快照克隆 `CandidatePtr` 后在锁外编码。
- [x] **保留锁边界**：C API/JNI 单例 `XimeApi` 全局锁（保护非 Sync 的会话集合与调用顺序）、日志写入锁（保证文件顺序与大小计数）、配置缓存锁（短临界区/文件加载在锁外）、共享字典/prism 缓存锁（加载在锁外）保留；`dict` 进程级共享缓存策略与重复映射/整表克隆留后续 W8.2 子项。
- [x] **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet`（0 failed）；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；真实 T9 实时差分 **26 cases / 0 差异 / 0 过期**；`tools/oracle-bench/run.sh` synthetic 热 p95 784us / 冷 p95 836us / CPU 231us / 峰值 27.0MB / 会话增长 0.161MB，t9_real 热 p95 14us / 冷 p95 6.3ms / CPU 4us / 峰值 398MB / 会话增长 0.797MB，两套均达到预算。未提交 git（分支 `w7-t9`）。

### 本轮（2026-12-30：W8.2.5 重复映射与整表克隆审计）

- [x] **重复映射收口**：T9 拼音→数字映射统一到 `pinyin_map::letter_to_digit`（`pub(crate)`）；删除 `digit_userdict_core` 内重复 match 与 `date_translator::pinyin_to_digit_code` 重复映射（保留其跳过空格/撇号、非字母原样保留的日期触发词语义）；`right_commit_utils::pinyin_to_digit_code` 保持既有别名转发。
- [x] **整表克隆消除**：
  - `UserDictionary` 事务：`new_transaction` 不再克隆整张 `entries` BTreeMap，改为每事务记录被改键原值的撤销日志（`insert_raw` / `import_merge` / `update_entry_with_prefix` 三处写入前记录）；`revert_recent_transaction` 只回滚变更键并同步 dirty，不再克隆当前表与快照。`update_entry_with_prefix` 读取现有条目也改为只取 `commits/dee/tick`，去掉整条 `StoredEntry` 两次字符串克隆。新增 `transaction_rollback_restores_only_changed_entries` 回归测试。
  - 按键标点路径不再每键克隆整份 schema `Config`：`Engine::with_context_and_config` 提供不冲突的 `&mut Context` + `&Config` 借用，`Session` 两处改为闭包调用；`Switcher` 解析 `switches` 直接借用方案配置。
  - `encode_commit_history` 不再 `to_vec()` 复制提交历史，借用历史只收集待编码短语后再写回。
  - `Menu` 新增 `all_candidates_slice` / `candidates_slice`，宿主读取全量候选与菜单搬运直接遍历切片，不再整表克隆 `Vec<CandidatePtr>`。
  - `UserConfig` 的 `get_bool/get_int/get_string` 兜底分支改为直接借用内存配置，不再每次读取克隆整份 `Config`。
- [x] **审计边界（保留项）**：分页 `create_page` 按页大小复制候选（返回所有权所需）；部署/C API `clone_config`/共享配置缓存返回调用方持有的配置副本（部署或显式 API 语义）；纠错 `CorrectionConfig` 为扁平小结构每次翻译克隆；T9 状态历史为有界输入流。`dict` 进程级共享缓存策略（是否弱引用/淘汰）留 W8.2 最后一项确认。
- [x] **验证**：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet`（0 failed）；合成 golden **382 cases / 0 差异**；真实 T9 实时差分 **26 cases / 0 差异**；`oracle-bench` synthetic 热 p95 781us / t9_real 18us / 两套预算均达标。未提交 git（分支 `w7-t9`）。
