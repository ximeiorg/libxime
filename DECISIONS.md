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

## D-011 `Engine::CommitText` 静默提交通道（2026-12-18，W1.8）

- 背景：C++ 有两条不同的上屏路径——`Context::Commit()`（gear 层：发 commit 通知 → `Clear()` 发 update；引擎 `OnCommit` 学习/编码/刷预测都挂在这里）与 `ConcreteEngine::CommitText`（直接 `commit_history().Push` + `sink_`，**不发任何通知**；`AsciiComposer` 的 `CommitAndReset`、`CommitCode` 样式、inline-ascii 已修改分支、CapsLock 大写直出全走后者）。Rust 侧 gear 只有 `Context::request_commit`，Session 一律走 `commit_text_typed`（发 commit 通知 + 学习/编码/预测刷新），差分暴露 bindings 上屏多出一条 commit 通知。
- 决定：`Context` 增加 `request_commit_silent`（`pending_commit_silent` 标记），Session 主路径对静默标记走 `commit_engine_raw`：落历史（`raw` 记录）、sink、清输入/菜单、递增 serial，但不发 commit/select 通知、不学习、不编码、不刷新预测（与 C++ 通知器缺席的效果一致）；gears 四处 `engine_->CommitText` 对应站点改用静默口径。`commit_text_typed` 原路径不动。
- 影响/回滚：`AsciiComposer` 的上屏从此不再进用户词学习/编码器（同 C++，`Memory`/`UnityTableEncoder`/预测器都挂在 commit 通知上）；若日后 C++ 侧改变该路径语义，只需把对应站点的 `request_commit_silent` 换回 `request_commit`。

## D-012 W1.7 increment 1：五类翻译器迁入引擎组件链与候选分类口径（2026-12-18）

- 背景：`Session::set_input` 仍手工拼装五类候选——schema_list/switch 前置块、lua_translators、correction、t9_date——与引擎组件链（W1.2 起逐段翻译）双轨并行。同轨候选会经引擎 t9 filter 包装（类型带 `'t9` 后缀），手工拼装块却按裸类型分流，两条路径的候选形态不一致。
- 决定：increment 1 迁五类——部署期按声明名 `register_translator` 注册适配壳（新 `crates/api/src/session/translators.rs`）：`SchemaListTranslator`（当前方案 ✓ 经 `schema_list_current` 共享 cell 回写）、`SwitchTranslator`（从 context 选项值构建）、`T9DateTranslator`（调 `plugin_t9::date_translator::query_now`）、`CorrectionAdapter`。correction 本体仍由 Session 持有（宿主侧 `set_correction_taps`/`set_correction_channel_params` 需要可变借用），经 `Arc<Mutex<CorrectionTranslator>>` 由引擎链实例借用；taps 与 `user_dict_disabled` 在 `engine.set_input` 之前注入（引擎链实例与 Session 共享同一本体）。echo_translator 与 history_translator 暂留 Session（后续轮迁）。
- 分类口径：`set_input` 搬运引擎链接（末段段菜单优先，无段菜单时回退整串兜底菜单；`drain_menu_translations` 取 prepared FIFO + 剥掉 uniquified source 的链接），空链回退 Session 影子翻译器。逐链接分类时 `genuine_type` 剥 `'t9` 后缀再判定：`phrase`/`completion` → 脚本合并组（与用户词、句候选交错），其余（sentence/correction/t9_date/uniquified 等）按链序入 collected。非脚本模式下 `has_translation_candidates` 仍按 table_translator 且 others 非空判定。
- 影响/回滚：correction 候选的 start/end 取段菜单首段边界（同 C++ 段翻译口径）；`session.correction` 从独占 `CorrectionTranslator` 变为 `Arc<Mutex<..>>`，两个宿主 setter 改 lock 转发。调试结论存档：t9-643「你度」preedit/comment 与 correction-typo「诺」候选均为账本已登记差异（W7.6/W4.4，几何先验待对齐），`tools/oracle/work/synthetic/trace.jsonl` 是 W1.8 重生成账本之前的旧 trace，不作权威基准；correction 3→1 命中数差异经旧式直调与引擎链调用对照实验确认与迁移无关（scorer 状态在迁移前即如此）。

## D-013 W1.7 increment 2：echo/history 迁移与提交历史归 Context（2026-12-18）

- 背景：increment 1 后 `echo_translator`（兜底 `raw` 候选）与 `history_translator`（历史回填）仍由 Session 手工拼装（两个 bool/配置字段 + `set_input` 两个拼装块）。C++ 里两者都是 gears 常规 Translator（`EchoTranslator`：段文本原样 `raw` 候选、quality -100、`EchoTranslation` UniqueTranslation 压制；`HistoryTranslator`：`history/tag` 段门控 + `history/input` 匹配、提交历史倒序回填、`history/size` 上限、ticket 命名空间裸名读 `history/*`、`@ns` 读 `{ns}/*`）。
- 决定：两者注册为引擎组件（`session/translators.rs` 的 `EchoAdapter`/`HistoryAdapter`），Session 字段与拼装块删除。**提交历史归 Context 所有**（C++ `Context::commit_history_` 口径）：Session `push_commit_history` 同步推 `Context::push_commit_record`，`clear_commit_history` 同清 Context（新增 `Context::clear_commit_history`）；原生选择路径 `commit_composition` 已推过 Context，`finish_selected_candidate` 经 `sync_context` 标志跳过双推（部分选择路径无预推、照推）。
- 分类口径：脚本合并组只收**带 `code()` 的结构化候选**（PhraseCandidate 等）——历史回填的 SimpleCandidate 无 code，按链序留在 collected（否则 commit_type 为 `phrase` 的历史候选会进合并组被去重吃掉或交错错位）；echo 的 `raw` 候选收集到 `echo_pending`，链接搬运完后按 UniqueTranslation 语义（collected 与 script_system 皆空才入列）决定去留。
- 影响/回滚：历史候选位置从「Session 前置」变为链序（同 C++ 声明序）；合成夹具无 echo/history 方案，74 cases 差分零影响，行为由 `api_session_test` 2 条固化（`history_translator_returns_recent_commits`、`echo_translator_returns_raw_input_when_empty`）。若日后 Context 历史双轨（Session vec + Context）需要再收敛，只需把 `push_commit_history_sync` 的 `sync_context` 站点收口。

## D-014 W1.7 increment 3：脚本翻译器 Evaluate 合并流与共享资源（2026-12-18）

- 背景：`set_input` 脚本分支仍手工拼装——音节图用户词查询、reliable 判据、Poet 造句、`merge_script_candidates` 三路交错、去重——C++ 里这些全在 `ScriptTranslation::Evaluate` 内部完成。Session 交错是引擎组件链之外的第二套合并逻辑。
- 决定：合并流迁入引擎 `ScriptTranslator::translate`（C++ `Evaluate` 口径）：系统词条候选 + 用户词典音节图查询（`enable_user_dict` + `disable_user_dict_for_patterns` 门控、`predict_word` 整串补全取深度 4）+ reliable 判据 + Poet 造句 + 交错合并 + `DistinctTranslation` 去重。共享资源走新 `dict::translator::SharedResources`：用户词典经 `UserDictionary::shared_clone`（内部全 `Arc<Mutex/Atomic>`，翻译器与 Session 共享同一份内存状态）；语法经 `Arc<dyn Grammar + Send + Sync>`。部署期工厂捕获 `Arc<SharedResources>`（完整名与 ticket 工厂都注入），`attach_user_dict`/grammar 站点回写。
- 归类口径：`merge_script_candidates`/`make_sentence_candidate`/`sentence_preedit` 移入 dict crate（Session 非脚本分支的 `sentence_candidate` 改调共享助手）；分类规则扩为「带 `code()` 的结构化候选 + `user_phrase`/`sentence` → 脚本合并组」（C++ 里用户词与句候选只出自 ScriptTranslation，故可安全归类）；Session 脚本分支只剩去重 + opencc 转换 + 交错插回。
- 影响/回滚：影子翻译器（`Session::translators`，`lookup` API 用）无资源注入，保持纯词流，lookup 行为不变；`table_mode` 造句与 prefix_entries 留后续轮（C++ `TableTranslator::Query` 的 `enable_sentence`）；语法缺省时 Poet 照造句（无上下文加权）——首轮差分曾把语法门误写成 `let Some(grammar)` 串联致 680 条句候选丢失，修正为门内取 `grammar` 可选项。若日后要还原 Session 交错，只需把合并流拆回分类前的三路。

## D-015 W1.7 increment 4：码表造句簇与词图普通拼写过滤（2026-12-18）

- 背景：码表路径 `translate_table` 只有精确/前缀补全查询；C++ `TableTranslator::Query` 还有造句回退（`MakeSentence` + 前缀词条）、`sentence_over_completion` 插队、用户词并入主翻译流（`uter_`）；Session 侧另有第二套用户兜底 / raw_sentence / prefix_entries。
- 决定：increment 4 迁入 `translate_table`——主翻译 `TableEntryTranslation`（用户侧 `fetch_user` eager 取齐 + `prefer_user` 偏好推进，C++ `TableTranslation::Peek/Next` 口径）→ `enable_sentence` 且主翻译空时 `make_table_sentence` 回退造句（带前缀词条）→ `sentence_over_completion` 且首候选是 completion 时句插队（`SentenceOverTranslation` 惰性合并）→ 空翻译弃掉 + `DistinctTranslation` 收尾。`prefix_entry_candidates` 双桶（码表/用户）按消费长度交错、同长用户词优先（`PreferUserPhrase`）。**Session 用户兜底 / raw_sentence / prefix_entries 只在影子路径恢复**（`engine_links` 空判据门控：声明引擎链的方案用户词已并入翻译流 = C++ uter 口径；无 `engine` 段的方案透传 = 影子语义）。
- 词图过滤：C++ `MakeSentence` 词图每个匹配走 `LookupWords`（predictive=false 走 `GetValue` 精确匹配 + `type > kNormalSpelling` 过滤），**缩写/简拼边不进图**；Rust 音节图保留缩写边（`Table::query` 遍历走 `graph.indices`），"shijien" 类悬尾借简拼边 n→ni 多出句候选。`retain_normal_spelling_edges` 同步过滤 edges 与 indices（Session 影子 `sentence_candidate` 同用）。
- 影响/回滚：`user_dictionary::lookup_words` 未完成条目合成 comment（`~` + 剩余码，C++ `UserDictionary::LookupWords` 口径）；`make_table_sentence`/`sentence_candidate` 词图不带补全边（悬尾借补全边会多消费一个音节）；`dict/tests/table_sentence_test.rs` 4 条固化前缀词条形态 / 插队 / 对照 / 用户桶；夹具 `minimal_table_over`/`minimal_table_off` + 6 例，golden 重生成（80 cases / 142 条已登记 / 0 过期）。若日后要还原 Session 交错，只需把用户兜底块从影子分支拆出。

## D-016 W1.7 increment 5：filters 迁引擎组件、句候选目标长度与码表 charset 过滤（2026-12-18）

- 背景：W1.7 increment 1–4 把 translators 迁入引擎组件链后，filters 仍有 Session 侧影子逻辑（charset/single_char/t9/reverse_lookup/lua/contextual）。同时 `contextual-nihao-shijie` 探针暴露 `shiji` 步「是界」句候选丢失：C++ `MakeSentence` 以音节图 `interpreted_length`（"shi"+"j"=4）为 Poet 目标，Rust `make_sentence_candidate` 误传 `input.len()`（5），图无 0→5 路径时 Poet 返回 None，句候选整条丢失。
- 决定：Filter trait 增加 `apply_with_context` 并按段穿透引擎 filter 链；`charset_filter`（`CharsetFilterTranslation` 懒过滤 + `CharsetEngineFilter`）、`single_char_filter`、t9、`reverse_lookup_filter`、`lua_filter` 迁为引擎组件，Session 影子 filter 全部 `shadow_path` 门控；`contextual_suggestions` 经 `ContextualTranslation`（engine 侧懒重排）在 `translate_in` 注入（有 grammar 且 preceding 非空才包）。**句候选目标长度改为 `graph.interpreted_length`**（与 C++ 一致，残余未解释输入不参与造句）。
- 码表 charset：`ScriptTranslator::translate_in` 记录 `extended_charset` 选项快照；`translate_table` 在主翻译后按 `enable_charset_filter && !extended_charset` 包 `CharsetFilterTranslation` 并丢弃已穷尽流（先于句回退/插队）；`make_table_sentence`/`prefix_entry_candidates`/`make_sentence_candidate` 透传 `filter_charset` 做词条级过滤（同 C++ `TableTranslator::Query`/`MakeSentence`）。脚本检索路径（LookupAll）不包 charset（同 C++）。
- 影响/回滚：`make_sentence_candidate` 新增第 8 参数 `filter_charset`（callers：table/script/api 影子三处），`allow(clippy::too_many_arguments)`。夹具新增 `minimal_table_charset` 两例对照（`[哈, 㓎, 好]` vs `[哈, 好]`）0 差。账本重生成注意：`update_ledger.py` 直接调 `oracle-diff --json`（不校验账本）且会写用户库；必须在**干净用户库 + 已部署产物**上运行，否则会把脏状态产生的瞬时差异（97 条）写进账本。共享目录取 `<out>/synthetic`（或把其内容平铺到根），否则两侧部署 0 个 schema。

## D-017 W1.7 increment 6：影子提交与 `option_state` 镜像收口（2026-12-18）

- 背景：increment 1–5 后引擎组件链已成为翻译/过滤主路径，但 Session 仍维护两份影子状态：①`option_state: BTreeMap<String,bool>` 镜像 Context 选项，只在 `api.set_option`/切方案初始化/switch 候选/CapsLock 等少数站点手工同步；由 schema `switches[].reset` 或 key_binder `toggle/set_option` 直接写 Context 的选项不会进镜像，导致 `refresh_prediction`、`enabled_simplifiers` 读到陈旧值。②`Session.commit_history` 影子 Vec 与 Lua 同步由 Session 维护，同时 `Engine::commit_composition` 已按 C++ 口径写 `Context.commit_history`；两条记录路径并存，`complete_full_selection` 在 `OnSelect` 已自动提交时还会再写一次 Context（旧影子历史掩盖了重复）。
- 决定：**选项只读 Context**——删除 `Session.option_state` 字段及全部镜像写入（`settings::set_option`、`apply_schema`、部署 `InitializeOptions`、facade 初始化、switch 候选、`process_key` 的 ascii_mode 同步）；`enabled_simplifiers` 与 `refresh_prediction` 改读 `Context::get_option`；legacy simplifier 挂载时写 Context `legacy=true`。**提交历史单一存于 Context**——删除 `Session.commit_history` 影子字段，`Session::commit_history`/`encode_commit_history`/`sync_commit_history`/`clear_commit_history` 均操作 Context；`api::types::CommitRecord` 改为 `pub use engine::context::CommitRecord`（engine 类型补 `PartialEq, Eq`），保持字段/API 形态不变。**挂起提交统一结算**——`discard_pending_commit`/`settle_pending_commit` 供 `process_key` 与 `drain_synthetic_keys` 共用（含静默提交走 `commit_engine_raw`、学习、`commit_text_typed`、`notify_select` 后置、余段输入重组）；`Context::has_pending_commit` 供合成键路径在结算前冲刷 fallback 缓冲。**修重复历史**——`complete_full_selection` 先看 `engine.commit_serial() != before_commit_serial` 判断 `OnSelect` 是否已自动 `commit_composition`，已提交则 `sync_context=false`，未提交则仅当 `commit_composition()` 返回 true 才跳过同步。
- 影响/回滚：读取真实 `prediction` 选项后，`minimal_predict` 等 golden 中 predictor 在 Session 路径被真正激活，原先被陈旧镜像抑制的 10 条 W2.7 差异显现（预测候选 `世界`、menu.count、commit/notifications，及 4 条旧登记变化）；按既有 W2.7「predictor 插件候选、预测链生命周期与通知待对齐参考实现」登记，账本 127 → 133 条（0 过期 / 0 未解释），golden（C++ oracle trace）未变。`api.session(id).commit_history()` 返回类型保持 `&[api::CommitRecord]`（现为 engine 类型别名）。合成键 fallback 缓冲保留：现有 API 约定 chord 输出累积为一次 `committed_text`（如 `AS`），结算仍走 Session 统一提交路径；若未来要对齐 C++ `Engine::CommitText` 逐键静默落 sink，可只改缓冲冲刷站点而不影响选项/历史单一来源。新增回归 `crates/api/tests/w1_7_increment6_test.rs` 2 条；全量 1030 passed / 0 failed / 17 ignored，fmt/clippy 通过。

## D-018 W2.1：`max_sentences`/`sentence_cutoff_threshold` 多句 Poet 与 grammar 上下文（2026-12-18）

- 背景：`TranslatorOptions` 已解析 `max_sentences`/`sentence_cutoff_threshold` 但 `ScriptTranslator` 只调用单句 DP，`Poet` 无多句 BeamSearch；grammar 评分上下文误用整句文本而非 C++ `Poet::MakeSentences` 的「首词 preceding_text、后续最近两词」。
- 决定：`engine::poet::Poet::make_sentences_with_grammar(graph,total_length,preceding_text,count,cutoff,grammar)` 按 C++ 实现：beam 状态按 `end_pos` 分组、列表权重降序、宽度 `count * 3`；每条新路径以 `source.weight + entry.weight + grammar.query(context, word, is_rear)`（无 grammar 用 `GRAMMAR_PENALTY`）计权；相同文本 hash 保留更高权重；排除整句单词边；末尾从 `states[total_length]` 取前 `count` 条，逐条按 `|cur-last|/|last| > cutoff` 截断并令 `cutoff *= 1 - 1/count`。`ScriptTranslator` 增加 `preceding_text` 快照字段（仅 `translate_in` 在 `contextual_suggestions` 时按段前/提交历史设置，翻译期间使用后清空；非 contextual 或影子 `translate` 为空串，同 C++ `GetPrecedingText`）；`max_sentences > 1` 时经 `make_sentence_candidates` 输出多条句候选连续置于合并流最前；`max_sentences == 1` 保留既有 DP 单句路径避免抖动。
- 影响/验证：新增 `minimal_multi_sentence` 夹具（grammar、`max_sentences: 4`、`sentence_cutoff_threshold: 0.5`）及 2 例差分，实测 C++ oracle 在不同阈值 0.05/0.2/0.5/1.0 下与 Rust 完全一致（0 差；0.5 时 baidusileba 部分步输出 2 句，nihaoshijie 多步被 cutoff 截断为 1 句，覆盖两种分支）；全量 95 cases 0 未解释，账本仍 133 条，golden 95 行。新增 `poet_test` 2 条覆盖权重排序/cutoff 与 preceding/最近两词语法上下文；全量 1032 passed / 0 failed / 17 ignored，fmt/clippy 通过。剩余单句 grammar 的 BeamSearch 与 `enable_*`/学习衰减/纠错/T9 增量属后续 W2.2/W2.3。

## D-019 W2.3：单句 grammar BeamSearch 与 preceding/最近两词上下文（2026-12-18）

- 背景：W2.1 已为 `max_sentences > 1` 实现多句 beam，但 `max_sentences == 1` 且有 grammar 的 Script/Table 单句路径仍走动态规划，且 grammar 查询 context 误用已累计整句文本（C++ 只有无 grammar 的 DP；有 grammar 时走 `BeamSearch`，state 为 `hash_map<last_word, Line>`，首词用 preceding_text、后续用最近两词 `Line::context`）。
- 决定：`Poet::make_sentence_with_context` 按 `grammar.is_some()` 分流：有 grammar 走 `make_sentence_beam_search`——每层按 `CompareWeight`（权重降序）取前 7 条 source candidate，逐边逐词条以 `grammar.query(context, word, is_rear)` 计算新行权重；目标状态按 `entry.text`（last_word）分桶，仅 `existing.weight < new.weight` 时替换；终点取权重最大行。`make_sentence_with_options`/`make_sentence_with_grammar` 统一经此入口；`dict::translator::make_sentence_candidate_with_context` 透传 preceding，`ScriptTranslator` 单句与 `make_table_sentence` 使用 `translate_in` 快照的 `preceding_text`，无 contextual 或影子调用为空串。
- 影响/验证：现有 `grammar-*`、`minimal_contextual`、真实 `zh.gram` 套件 95 cases 全量 0 未解释（golden 不变，账本 133 条不变），说明单句输出未抖动；新增 `poet_test::single_beam_sentence_uses_preceding_and_last_two_word_context` 以记录 grammar 断言上下文序列及选词，全量 1033 passed / 0 failed / 17 ignored、fmt/clippy 通过。剩余：Table 的 `LeftAssociateCompare` 平局（更少词/字典序词长）、grammar 增量 lattice 缓存复用、缓存失效包含 grammar 与句尾状态。

## D-020 W2.3/W2.4：码表 `LeftAssociateCompare` 平局策略（2026-12-18）

- 背景：C++ `ScriptTranslator` 用 `Poet(language, config)` 默认 `CompareWeight`（仅权重严格小者劣），`TableTranslator` 用 `Poet(language, config, LeftAssociateCompare)`：等权时词数少者优先，同词数时词长序列字典序小者劣（即更大词长序列优先）。Rust `Poet` DP/BeamSearch 此前只比较 `weight` 严格大小，等权分词永远保留先插入路径，码表造句在等权歧义切分下与参考不一致。
- 决定：`engine::poet` 新增 `CompareStyle::{Weight, LeftAssociate}` 与 `line_less(a_weight,a_lengths,b_weight,b_lengths,style)`；`Poet::make_sentence_with_context_and_compare` 按 grammar 分流 BeamSearch/DP 并下传比较策略，顶层 top7 排序、同末词替换、终态取优与 DP 状态替换全部按该策略判断（`Weight` 与原行为等价）。`dict::translator::make_sentence_candidate_with_context` 增 compare 参数：码表 `make_table_sentence` 传 `LeftAssociate`，脚本单句/兜底传 `Weight`；多句 `make_sentences_with_grammar` 仍按 C++ `MakeSentences` 权重降序（不使用 LeftAssociate）。
- 影响/验证：新增合成等权词典 `compare.dict.yaml`（甲=ab、乙=c、丙=a、丁=bc，权重均 10）与方案 `minimal_table_compare`/`minimal_script_compare` 及 2 例：输入 `abc` 时 oracle 码表句候选 `甲乙`（词长 [2,1]），脚本句候选 `丙丁`（先插入 [1,2]），Rust 结果与全字段 0 差；全量 97 cases / 0 未解释 / 133 条已登记 / 0 过期，golden 97 行，`check_golden.sh` rc=0。新增 `poet_test` 2 条分别构造同权词长与词数平局并验证策略差异；全量 1035 passed / 0 failed / 17 ignored，fmt/clippy 通过。增量 grammar 路径仍复用 DP（`make_sentence_incremental_with_grammar`），待后续对齐。

## D-021 W2.6：`single_char_filter` 解包 genuine 与显示文本长度（2026-12-18）

- 背景：C++ `SingleCharFirstTranslation::Rearrange` 对每个候选取 `Candidate::GetGenuineCandidate(cand)`，仅当真实候选是 `Phrase` 且类型为 `table`/`user_table` 才纳入连续表类运行；单字判定用外层 `cand->text()` 的字符数。Rust `engine::filter::SingleCharFilter` 只调用一次 `candidate.genuine()`（不解 Shadow 包装）且用内层 `genuine.text()` 计数；`gears::single_char_filter::reorder` 则直接看外层 `candidate_type()`/文本，OpenCC ShadowCandidate 外层类型为 `simplified` 时会把连续表类运行截断。
- 决定：两处统一改用 `engine::candidate::get_genuine_candidate(Some(&candidate))`（递归剥 ShadowCandidate 与 genuine 协议、处理 Uniquified 取首项），要求内层 downcast 为 `PhraseCandidate` 且 `candidate_type()` 为 `table`/`user_table`；单字按外层 `candidate.text().chars().count() == 1` 判定；输出仍保留原候选对象（Shadow 文本/注释不被替换）；首个非表类候选后其余按原序留在 rest。
- 影响/验证：更新 `gears/tests/filters_test.rs` 既有 `single_char_filter_hoists_table_single_chars` 使用 `PhraseCandidate`（`SimpleCandidate("table")` 在 C++ `As<Phrase>` 下不成立）；新增 2 条回归覆盖 Shadow 包装的内层类型判定、外层显示文本长度（`你` → `你好` 归 bottom）与引擎 Filter 包装路径。全量 1037 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 97 cases / 0 未解释 / 133 条已登记 / 0 过期，golden 不变；`check_golden.sh` rc=0。未新增差分方案（Shadow 场景由单元测试固化）。

## D-022 W2.6：`reverse_lookup_filter` 原地注释与包装保持（2026-12-18）

- 背景：C++ `ReverseLookupFilter::Process` 用 `Candidate::GetGenuineCandidate(cand)` 递归剥掉 Shadow/Uniquified 包装后，对真实 `Phrase`（含 `Sentence`）直接 `set_comment(codes)`（原地修改内层对象），外层包装保留在同一翻译流中；外层 `ShadowCandidate::comment()` 在自身注释为空且 `inherit_comment` 时继承内层新注释。Rust `process` 只调用一次 `candidate.genuine()`（Shadow/Uniquified 不走此协议），会把 `simplified` 包装误当真实候选：用简化后的文本反查、重建 `SimpleCandidate` 丢失 wrapping 与结构；Sentence 也会被降级重建。
- 决定：`process` 改用 `engine::candidate::get_genuine_candidate`；反查/注释格式化后，对 `PhraseCandidate` 或 `SentenceCandidate` 克隆并 `set_comment`，通过 `replace_genuine` 沿原包装链重建：`ShadowCandidate::with_item` 保留 type/text/comment/inherit_comment，`UniquifiedCandidate::with_replaced_item` 只替换对应成员保留其余 items/外层字段，`SentenceCandidate` 增 `derive(Clone)`。非 Phrase/Sentence 的真实候选按 C++ `As<Phrase>` 返回原候选不改；已有注释且未开 overwrite/append 的提前返回保持原逻辑。
- 影响/验证：`reverse_lookup.rs` 内嵌 3 条单元测试（构造真实 `ReverseDb` 与 Phrase/Shadow/Uniquified/Sentence/Simple 候选）验证 Shadow 外层与内层注释、Uniquified/Sentence 结构保留及 SimpleCandidate 不变；原有 API/差分 reverse 测试继续通过。全量 1040 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 97 cases / 0 未解释 / 133 条已登记 / 0 过期，golden 不变，`check_golden.sh` rc=0。剩余 W2.6：contextual_translation 类型门控核对、reverse_lookup_filter 多实例配置/tag 的更多差分夹具、memory 完整学习、unity_table_encoder、cjk_minifier 补测。

## D-023 W2.5：组合区 preedit 回退原输入与 `\t` 占位（2026-12-18）

- 背景：C++ `Composition::GetPreedit` 对高亮（最后）候选：有非空 `cand->preedit()` 时用 preedit，并处理其中 `\t`（前半总显示，后半仅 `caret_pos == cand->end() && end == full_input.length()` 时作为提示显示）；无 preedit（或候选不存在）时 `end=segment.end` 并回显 `input_.substr(start,end-start)`。Rust `Session::preedit_text` 在候选 preedit 为空时错误回退到 `candidate.text()`，导致 history/echo/lua/correction 这类无 preedit 的高亮候选把组合区替换为候选文本；同时未处理 `\t` 占位及非末段/末段 `segment_end` 差异。
- 决定：`preedit_text` 末段分支改为——preedit 空：回显原段输入切片（`segment_end` 保持 segment.end）；preedit 非空：`segment_end=candidate.end()`，若含 `\t` 拆前后半，仅 caret 在 segment_end 且 segment_end==input.len() 时拼接后半，否则只显示前半。非末段选中有候选时 `segment_end=candidate.end()`；无 preedit 的回退不再使用候选文本。行为由新增 `crates/api/tests/w2_history_preedit_test.rs` 固化。
- 影响/验证：全量测试 1041 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 97 cases / 0 未解释，修复同时消解 6 条旧账本差异（`lua-translate-0/1-preedit`、`lua-select-0/1-preedit`、`correction-typo-1-preedit`、`correction-typo-space-1-preedit`），账本 133 → 127 条 / 0 过期，golden 未变（C++ oracle trace `cmp=0`），`check_golden.sh` rc=0。探索备注：临时构造 `minimal_history`（script_translator + history_translator）差分发现另一处 W2.7 问题——引擎段菜单被 `has_more` 预取 1 条后，`Session::take_engine_translations` 把已备候选和原始链接拆开重新按 script/other 分类合并，绕过 `MergedTranslation` 的质量排序与全局同文本去重，导致 history 候选排在 script 候选之后且未与同文本合并；该 case 未纳入 golden（保持 97 例 0 未解释），待后续 W2.7 统一引擎菜单搬运流程时一起修复并收编 history/echo 最小方案。

## D-024 W2.7：引擎菜单整体搬运保持 Merged 顺序与全局去重（2026-12-18）

- 背景：D-023 探索发现 `minimal_history`（script_translator+history_translator）在 `hi` 步与 C++ 顺序/uniquifier 不符。根因：引擎 `translate_segments` 建好的段菜单已被 `install_context_menu_fallback` 的 `has_more()` 预取 1 条（history 高质量候选），`Session::take_last_segment_translations` 随后把已备候选克隆成一个 FIFO，再把 `menu.take_translations()` 剥掉 uniquifier 后的原始子链接（script 完整流、history 剩余流）拆成多个链接；分类循环再按「脚本候选暂存 `script_system`、其余进 collected」重组，导致绕过 `MergedTranslation` 质量排序、提前丢失唯一化合并并打乱已备候选位置（实际输出 `好, 哈, 㓎, 你`，应为 `好(uniquified), 你, 哈, 㓎`）。
- 决定：新增 `Menu::all_candidates()`：`prepare_all()` 将整条 `merged → filters` 链拉完并应用 `take_replacements` 合并补丁，再克隆最终 `candidates`（保留菜单本身供 preedit/选择）。`Session::take_last_segment_translations` 返回该快照构造的单条 FIFO 流；`Session::set_input` 引擎路径不再分类脚本组，按引擎菜单顺序把脚本候选（仍按旧规则套用已启用的 Session simplifier）和其他翻译器候选直接写入 `collected`；`raw` 仍延后到 `echo_pending`，`has_translation_candidates` 仍只对码表模式计非 raw 候选。影子路径（无引擎翻译输出）仍保留原 translators 分类/script 合并逻辑；`has_reliable_phrase` 仅在影子脚本路径查 `script_system`，其余查 `collected`。
- 影响/验证：`minimal_history`/`minimal_echo` 最小方案与 3 条差分（`history-translator-recall`、`echo-translator-raw`、`echo-translator-suppressed`）纳入 `tools/oracle-fixtures/build_fixtures.py` 与 `cases/synthetic.json`；临时 2 例 history/echo 探针先验证 0 差，全量 100 cases 0 未解释 / 127 条已登记 / 0 过期，golden 100 行，`check_golden.sh` rc=0。全量测试 1041 passed / 0 failed / 17 ignored，fmt/clippy 通过。注意 `all_candidates` 一次性结算引擎菜单（原 Session 分类也逐链接排干全部候选，性能同级）；未做 schema_list/switch 等其余 W2.7 特殊翻译器。D-023 中「待后续 W2.7」事项由本条完成。

## D-025 W2.2：脚本翻译器忽略码表专用 `enable_sentence`（2026-12-18）

- 背景：C++ `TableTranslator` 持有 `enable_sentence_`（默认 true）并只在码表 `Query` 空翻译回退造句处检查；`ScriptTranslation::Evaluate` 造句只有「至少两音节 + 无可靠整片/用户词 + max_sentences」条件，从不读取 `enable_sentence`。Rust 用同一 `ScriptTranslator` 承载脚本/码表，脚本造句分支误加了 `&& self.enable_sentence`，导致脚本方案配置 `enable_sentence: false` 时与参考实现分叉（本应仍出句候选）。
- 决定：移除脚本 `translate` 造句条件中的 `self.enable_sentence`（注释注明仅码表读取）；`translate_table` 中 `if self.enable_sentence` 与配置字段读取保持不动，保留码表方案 `minimal_table_off` 的既有对照。
- 影响/验证：新增 `minimal_script_sentence_off` 方案（script_translator + `enable_sentence: false`）与 `script-sentence-ignores-enable-sentence` 差分用例，oracle 在 `baid` 步输出 `百度` sentence 候选，Rust 0 差；全量 101 cases / 0 未解释 / 127 条已登记 / 0 过期，golden 101 行，`check_golden.sh` rc=0；全量 1041 passed / 0 failed / 17 ignored，fmt/clippy 通过。未新增 Rust 单元测试（行为由差分 golden 固化）。其余 `enable_*`：`enable_completion`/`strict_spelling`/`enable_word_completion`/`enable_user_dict`/`enable_sentence`(码表)/`enable_charset_filter`/`enable_encoder`/`encode_commit_history` 已接入读取，`enable_correction` 等纠错集成与学习长度选项属后续功能点。

## D-026 W2.7：`reverse_lookup_translator` 查询口径与影子路径门控（2026-12-18）

- 背景：账本 W2.2 名下 36 条差异（reverse-ni/partial/select/filter/nihao-filter 各步）实际来自 Rust 反查翻译器与 C++ 不同：①`enable_completion` 默认值错误——C++ `ReverseLookupTranslator::Initialize` 用 `GetBool` 读取，键缺失时立即 `options_->set_enable_completion(false)` 覆盖 `TranslatorOptions` 的默认 true；②Rust 默认走 `lookup_words_limited(...predictive=true)` 且开启时再叠加 `lookup_segmented_limited` 去重合并，顺序/集合与 C++ 默认的音节图 `Lookup` 最高终点桶不同；③即使引擎链显式声明翻译器且返回空，`Session::shadow_path = engine_links.is_empty()` 仍回退到 Session 影子 ScriptTranslator，导致 minimal_reverse 输入 `nih`/`niha` 多出候选（以及 correction-typo 首步多候选）。
- 决定：`ReverseLookup` 增 `delimiters`（`{ns}/delimiter` 回退 `speller/delimiter`）与 `strict_spelling` 字段，`enable_completion` 默认 false。`translate`：显式 `enable_completion: true` 仅调用 `dictionary.lookup_words_limited(code, true, 100)`；否则按 C++ else 分支用 `Syllabifier::with_options(delimiters, true, strict_spelling, None)` 构造 `SyllableGraph`，要求 `consumed == code.len()`，再 `dictionary.lookup(graph,0)` 取 `next_back()` 的最高终点桶，只有 `end as usize == consumed` 才作为候选。Session `shadow_path` 增加条件 `!has_engine_translators`（schema `engine/translators` 列表非空即视为显式引擎方案，引擎无产出不回退 Session 影子翻译器）；无 engine translators 的声明/无声明方案仍走影子路径。`ReverseLookupTranslation::Compare` 的自定义排序对多翻译器合并的影响暂未纳入（现 fixtures 仅单反查翻译器或加 filter）。
- 影响/验证：reverse-ni* 6 个既有夹具全部与 oracle 0 差，账本删除 38 条（36 条 reverse-ni* + `correction-typo-0-menu-count`/`correction-typo-space-0-menu-count`），**127 → 89 条**，0 过期 / 0 未解释，101 cases，golden 未变（`cmp=0`），`check_golden.sh` rc=0；全量 1041 passed / 0 failed / 17 ignored，fmt/clippy 通过。未新增 fixture（复用既有 reverse 6 例）；剩余 W2.7 reverse 元数据/多实例差分、schema_list/switch 等后续对齐。

## D-027 W2.6：`reverse_lookup_filter@rev` 多实例命名空间配置（2026-12-18）

- 背景：C++ `ReverseLookupFilter` 构造时若 ticket namespace 为 `filter`（裸名无 `@`）则归一 `name_space_="reverse_lookup"`，`@rev` 则用 `rev`；`Initialize` 以 `Ticket(engine_, name_space_)` 建 `ReverseLookupDictionary`，其 `Create` 读取 `{name_space}/dictionary`，bool/tags/comment_format 也从 `{name_space}/*` 读取。Rust `ReverseLookupFilter::from_config` 之前用 `reverse_lookup_filter/target`（或 `reverse_lookup/target`）决策 `target/dictionary`，完全忽略 `@rev` 实例自己的 `rev/dictionary`，导致多实例引用不同反查库时注释错误；裸名也未读取 `reverse_lookup/*` 的 tags/comment_format。
- 决定：`from_config` 计算 `namespace`（裸名/`filter` → `reverse_lookup`，否则原实例名）；`get_bool`、`tags`、`comment_format` 依次尝试 `{namespace}`、传入 `name_space`、`reverse_lookup_filter` 回退；反查词典名依次取 `{namespace}/dictionary`、`name_space/dictionary`，再回退旧的 `target/dictionary`（`reverse_lookup_filter/target`/`reverse_lookup/target`，默认 translator）与 `translator/dictionary`。保持对既有 API 测试旧式配置兼容。
- 影响/验证：新增 `minimal_reverse_filter_ns` 方案（script_translator + `reverse_lookup_filter@rev` + `rev/dictionary: compare`）与 `reverse-filter-namespace-dictionary` 差分用例：输入 `ni` 时「你」应保持空注释（compare 反查表没有「你」），旧实现读到 `test.reverse.bin` 会误注释 `ni`；全量 **102 cases / 0 未解释 / 89 条已登记 / 0 过期**，golden 102 行，`check_golden.sh` rc=0；全量 1041 passed / 0 failed / 17 ignored，fmt/clippy 通过。未新增 Rust 单元测试（差分 golden 固化）。

## D-028 W2.2：句候选完整编码与提交学习（2026-12-18）

- 背景：C++ `Memory::OnCommit` 将对齐的 `Sentence`（继承 `Phrase`）识别为可学习短语，`ScriptTranslation::MakeSentence` 组件词条 `DictEntry` 的 `code` 在 `Sentence::Extend` 累加；`CommitEntry::AppendPhrase(Sentence)` 追加 whole sentence text/code 后 `Memorize` 写入用户库，因此 `min-baidu-space`、`grammar-baidu-select`、`t9-643-space`、`t9-6464-space` 的 `test.userdb` 都含整句条目（如 `baidu si le ba \t百度死了把` c=1 d=1 t=1）。Rust `SentenceCandidate` 未实现 `Candidate::code()` 且 `Session::learn_selected_entry` 明确跳过 `candidate_type=="sentence"`，导致这些 files 快照为空/缺失。
- 决定：`SentenceCandidate` 增加 `code_string: Option<String>` 与 `set_code_string`，`Candidate::code()` 返回该串；`dict::translator::sentence_code_string` 用 `Dictionary::decode` 解码 `sentence.components` 中每个 `PhraseEntry.code` 的音节 id 并以空格连接（与普通候选 code 串一致）；`sentence_candidate_from_poet` 写入；`Session::learn_selected_entry` 仅跳过 `prediction`，句候选按完整 code 学习并持久化。未实现 C++ `UpdateElements` 对多字组件逐个 `UpdateEntry(e,0)` 及 `core_word_length`/`max_word_length` 截断/衰减策略（后续 W2.2/W4.7）。
- 影响/验证：102 cases 差分 0 未解释，files 快照一致，消解 4 条旧登记（`min-baidu-space-case-files`、`grammar-baidu-select-case-files`、`t9-643-space-case-files`、`t9-6464-space-case-files`；其中 W2.3 最后 1 条 files 差异一并清零），账本 89 → 85 条 / 0 过期；golden 未变（`cmp=0`），`check_golden.sh` rc=0；全量 1041 passed / 0 failed / 17 ignored，fmt/clippy 通过。未新增单元测试（files 差分覆盖）。

## D-029 W2.3：增量 grammar 造句路径正确性（2026-12-18）

- 背景：`Poet::make_sentence_incremental_with_grammar(graph,total,grammar)` 此前无论是否有 grammar 都走 DP 状态缓存（按 i32 position 单 State），有 grammar 时既不是 BeamSearch，也不感知给定 preceding 文本/grammar 变化，与 C++ `MakeSentenceIncrementalWithStrategy<BeamSearch>` 的语义不一致。
- 决定：新增 `Poet::make_sentence_incremental_with_context_and_grammar(graph,total,preceding,grammar)`；`grammar.is_some()` 时直接以当前 grammar/preceding/句尾长度重算全长 `BeamSearch`（`exclude_single_word=true`，与全量 `MakeSentence` 一致），不沿用 DP 缓存，天然避免 grammar 对象变化、preceding 变化或旧句尾 is_rear 标记残留；无 grammar 保留原 DP 增量缓存逻辑。`make_sentence_incremental_with_grammar` 委派此入口（preceding 为空）。本阶段未实现 C++ 的 `TypedLattice<BeamSearch>` 状态增量复用（会正确但全量重算）；当前 ScriptTranslator 主路径也不调用增量入口，属 API/后续 T9 增量基础。
- 影响/验证：新增 `poet_test::incremental_grammar_matches_full_and_tracks_preceding_and_grammar_object` 验证先 total=2 再 total=3 增量与全长一致、更换 grammar（丙→丁）及前文（前文→另文）后结果/查询上下文更新；全量 1042 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 102 cases / 0 未解释 / 85 条已登记 / 0 过期，golden 未变（`cmp=0`），`check_golden.sh` rc=0。后续优化：BeamSearch lattice 按旧终点重算 is_rear=false + 只扩新桶。

## D-030 W2.2：脚本 `canonicalize` 拼写投影（2026-12-18）

- 背景：C++ `ScriptTranslator` 构造时读取 `{ns}/canonicalize` ConfigList 并用 `Projection::Load` 放入 `canonicalizer_`，`ScriptSyllabifier` 将 `translator->canonicalizer()` 传给 `Syllabifier`；Rust `Syllabifier::with_options(..., None)` 始终未接该选项，导致依赖拼写别名/投影的方案无法命中词典（如输入 `nii` 经 `derive/^nii$/ni/` 应识别为 `ni` 音节并覆盖整个输入）。
- 决定：`ScriptTranslator` 增加 `canonicalizer: Option<Projection>`（默认 None）；`configure_with_namespace` 读 `{ns}/canonicalize`，构造 `Projection::new()` 并 `load(rules)` 成功才存入；脚本 `translate` 音节图构造传 `self.canonicalizer.as_mut()`；Table/码表、reverse lookup 等其它 `Syllabifier` 调用仍传 None（C++ 仅 ScriptSyllabifier 使用该投影）。`Projection` 计算均 Send，不影响 `ScriptTranslator: Send`。
- 影响/验证：新增 `minimal_canonicalize` 方案（script_translator，`canonicalize: ["derive/^nii$/ni/"]`）与 `script-canonicalize-ni` 差分用例：输入 `nii` oracle/Rust 均产出「你」phrase end3 preedit `nii` quality 同完整音节；全量 **103 cases / 0 未解释 / 85 条已登记 / 0 过期**，golden 103 行，`check_golden.sh` rc=0；全量 1042 passed / 0 failed / 17 ignored，fmt/clippy 通过。未新增 Rust 单测（差分 golden 固化）。

## D-031 W2.2：`spelling_hints` 原始拼写分隔符（2026-12-18）

- 背景：C++ `ScriptSyllabifier::GetOriginalSpelling` 中 `translator_->Spell(cand.code())` 用 `boost::join(syllables, string(1, delimiters_.at(0)))` 连接解码音节再套 comment_format；Rust `translate_script_phrases` 计算 comment 时误用 `code = decoded.join(" ")`（空格），当方案 `translator/delimiter` 首字符不是空格（如 `'`）且 `spelling_hints`/`always_show_comments` 开启时注释与参考不一致。
- 决定：comment 分支的 `spelling` 改为 `decoded.join(&delimiter.to_string())`（`delimiter` 已是 `delimiters` 首字符，默认空格）；`code_string` 字段仍以空格分隔（对应候选 code 归一存储/学习口径）。用户词分支 `merge_script_candidates` 已按 delimiter char 拼接，无需改动。
- 影响/验证：新增 `minimal_spelling_delimiter` 方案（script_translator + `delimiter: "'"` + `spelling_hints: 3` + `always_show_comments: true`）与 `script-spelling-hints-delimiter` 差分用例：输入 `hah`/`haha` 时「㓎哈」comment `ha'ha`、preedit 中间态 `ha'h`，Rust 与 oracle 0 差；全量 **104 cases / 0 未解释 / 85 条已登记 / 0 过期**，golden 104 行，`check_golden.sh` rc=0；全量 1042 passed / 0 failed / 17 ignored，fmt/clippy 通过。未新增 Rust 单测（差分 golden 固化）。

## D-032 W2.3：增量 BeamSearch lattice 状态复用（2026-12-18）

- 背景：D-029 为正确性让 grammar 增量每次全长重算；C++ `Poet::MakeSentenceIncrementalWithStrategy<BeamSearch>` 会复用 `TypedLattice<BeamSearch>::states`（按位置保存 `hash_map<last_word,Line>`），仅重算旧终点（is_rear 从 true 变 false）并展开新终点桶。合成场景（T9 增量 compose 等）需要该性能路径。
- 决定：`Poet` 增 `beam_incremental_graph/total/states/preceding/grammar` 缓存；规则与 C++ 对齐：`total>old_total`、preceding 与 grammar 对象地址相同、旧图仍是新图子集（旧桶条目不变）、存在指向 old_total 的入边才复用；复用步骤①清空 `states[old_total]`，对每个 `start<old_total` 且含 `→old_total` 边的状态用 `beam_top(start)` 调 `expand_beam_edge(..., rear_end=usize::MAX, exclude_single=false)` 重算（is_rear 恒 false）；②对所有有状态且 `start<total` 展开 `end >= old_total+1` 的新桶（`rear_end=total`，排除 `0→total`）；③`extract_best_beam_line(total)`。条件不满足则清空并从0全量重建缓存。抽出 `beam_top`/`expand_beam_edge`/`extract_best_beam_line` 供全量与增量共用；`make_sentence_incremental_beam` 仅处理 grammar Some（固定 CompareStyle::Weight），无 grammar DP 缓存原样保留。
- 影响/验证：新增 `poet_test::incremental_grammar_lattice_reuse_matches_full_across_growth`：对 max_len 3/6/12/20 的随机增长图逐长度比较增量与 fresh Poet 全长（相同 grammar/preceding/exclude_single_word），全部相等；既有 `incremental_grammar_matches_full_and_tracks_preceding_and_grammar_object`（切换 grammar/preceding 触发重建）继续通过；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 104 cases / 0 未解释 / 85 条已登记 / 0 过期，golden 未变（`cmp=0`），`check_golden.sh` rc=0。Table 的 LeftAssociateCompare 在增量入口的对应仍待后续。

## D-033 W2.3：增量入口支持 `LeftAssociateCompare`（2026-12-18）

- 背景：D-032 的 grammar 增量 BeamSearch 缓存固定使用 `CompareStyle::Weight`，Table 的 `LeftAssociate` 平局（少词优先、同词数更大词长优先）无法用于增量入口，W2.3 原“LeftAssociateCompare 破平局”与增量缓存组合仍缺。
- 决定：`Poet` 增 `beam_incremental_compare: RefCell<Option<CompareStyle>>` 作为缓存键（改变 compare 即全量重建）；新增公开 `make_sentence_incremental_with_context_and_compare(graph,total,preceding,grammar,compare)`；`make_sentence_incremental_with_context_and_grammar` 固定委派 `Weight`。grammar Some 时 compare 透传 `make_sentence_incremental_beam`，其 `beam_top`/`expand_beam_edge`（含旧终点 is_rear=false 重算与新桶）/`extract_best_beam_line`/缓存复用均按该策略；grammar None 且 compare != Weight 时回退全长 `make_sentence_with_context_and_compare`（排除整句单词边），Weight 保持原 DP 增量缓存。
- 影响/验证：`poet_test::incremental_grammar_lattice_reuse_matches_full_across_growth` 扩展为 `CompareStyle::Weight` 与 `LeftAssociate` 两种策略、四组 max_len 递增随机图逐长度与 fresh Poet 全长结果一致；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 104 cases / 0 未解释 / 85 条已登记 / 0 过期，golden 未变（`cmp=0`），`check_golden.sh` rc=0。W2.3 计划项（完整 Poet）各子项完成。

## D-034 W2.7：Predictor 占位段生命周期（无 `predict_translator` 方案，2026-12-18）

- 背景：C++ Predictor 是 Processor，在 `OnContextUpdate`（commit 后 `Clear` 触发的 update）里查 prediction db 命中后只调用 `CreatePredictSegment` 追加 `prediction/placeholder` 空段（`status=guess`）并再触发一次 update；候选由独立 `predict_translator` Translator 在 Compose 时按 `prediction` tag 生成。`minimal_predict` 只声明 `- predictor` processor、未声明 `predict_translator`，故 C++ golden：commit 后 segments=[placeholder prediction guess] composing=true、context menu count0、通知 `commit,update,update,select`；空格 commit raw ""（历史追加 raw ""）、Backspace 仅 update 清占位段、数字键 1 无变化。Rust 之前直接把 prediction 候选塞进 context 菜单、无占位段，28 条 W2.7 差异。
- 决定：`Session::refresh_prediction` 检查 schema `engine/translators` 是否含 `predict_translator`/`predict_translator@*`。未声明时：命中 db 且有候选 → 追加 `Segment(end,end)` status Guess、tags prediction/placeholder、空 `Menu` 到 Context composition，调用 `notify_update()` 并返回（不写 context menu）；声明时保留既有 context 菜单候选路径（API 测试行为，`predict_translator` 真正接到占位段菜单仍为后续）。`process_key` 在入口检测 `composition.back().has_tag("prediction")`：Backspace/Escape → `clear_prediction()` + `context.clear()`（仅 update）；空格 → 手动 `notify_commit` + `context.clear`（commit+update）+ `push_commit_record("raw","")` + last_committed="" + last_commit_type="raw" + `run_lua_memorize("")` + `clear_prediction()`；数字 1–9 → 直接返回 accepted 无通知；其余键交原引擎。`Session::get_status` 的 `is_composing` 改为 `self.engine.context().is_composing()`。`Engine::select_covering_input_deferred` 与 Session `select_candidate_from_key` 延迟 `notify_select` 到 `complete_full_selection` 之后，保证 commit→update(clear)→update(predictor)→select 顺序。
- 影响/验证：predict-* 4 组全部 0 差，删除 28 条 W2.7 旧账本（85 → 57 条，0 过期 / 0 未解释）；golden 104 行未变（`cmp=0`），`check_golden.sh` rc=0；`api_session_test` 5 个预测测试与 `w1_7_increment6_test` 的 schema 显式声明 `engine/translators: [predict_translator]`（继续走既有候选路径且全过）；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-035 W2.2：句候选词图 `dictionary_exclude` 黑名单（2026-12-18）

- 背景：C++ `ScriptTranslation::PrepareForMakingSentence` / `TableTranslator::MakeSentence` 构造 WordGraph 时 `dict_->Lookup(... &translator_->blacklist() ...)` / `LookupWords` 过滤黑名单词条，被 `dictionary_exclude` 排除的词不会参与 Poet 句候选；Rust `translate_script_phrases`/`TableEntryTranslation` 候选过滤了黑名单，但 `poet_word_graph(dictionary,...)` 调 `dictionary.lookup(graph,start,None)` 未过滤，且在 `.take(max_homophones)` 之前才检查 charset，被排除词仍可造句或占同音名额。
- 决定：`poet_word_graph` 增加 `blacklist: Option<&HashSet<String>>`，词典桶 entries 先 `.filter(|e| !blacklisted && !(filter_charset && !filter_text))` 再 `.take(max_homophones)`；`make_sentence_candidate_with_context`/`make_sentence_candidates` 增 blacklist 参数；Script `translate` 单句/多句与 Table `make_table_sentence` 传 `Some(&self.blacklist)`；公共旧 `make_sentence_candidate`/影子/API `sentence_candidate` 传 None（影子无 TranslatorOptions 黑名单）。`dictionary.lookup` 仍传 None（过滤集中在词图构建，保证与同音截取顺序正确）。
- 影响/验证：新增 `exclude.dict.yaml`（`甲乙=jiayi`、`丙=bing`）、`minimal_script_exclude`（script_translator，`dictionary_exclude: ["甲乙"]`）与 `script-sentence-excludes-blacklisted` 差分用例：输入 `jiayibing` 唯一覆盖路径靠被排除词「甲乙」，oracle/Rust 全部步骤候选为空（旧实现会产出「甲乙丙」sentence）；全量 **105 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 105 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未新增 Rust 单测（差分 golden 固化）。

## D-036 W2.7：`predict_translator` 候选路径接入预测占位段（2026-12-18）

- 背景：D-034 对未声明 `predict_translator` 的方案实现了 C++ Predictor 占位段空菜单生命周期；声明了 `predict_translator` 时 Rust 仍走旧的「仅 context 菜单候选、无占位段」分支，C++ 则由 PredictTranslator 在 `prediction/placeholder` 段菜单生成候选（candidate type prediction, start=end=input bytes）。需验证真实候选路径与 lifecycle 兼容。
- 决定：`refresh_prediction` 计算 `has_predict_translator` 后统一创建 `prediction/placeholder` 占位段（Guess）；有 translator 分支将 grammar 排序后的候选 `texts` 分别装入段菜单（`Menu::add_translation(Fifo)` + `prepare(100)`）与 context 菜单（保持 API `get_context.candidates` 可见），然后 `notify_update()`；无 translator 分支保持空 Menu。预测占位段在 `process_key` 的 Backspace/Escape 分支对真实候选段同样清除并 accepted；空格/数字特殊分支为无候选占位段语义（真实候选段上未做 C++ ExpressEditor/Selector 的逐键完整对齐，后续可加 fixture 验证选择预测候选）。
- 影响/验证：新增 `minimal_predict_translator` 方案（predictor + script_translator + predict_translator）与 `predict-translator-after-commit`、`predict-translator-backspace` 2 例（需 case `options: {prediction: true}`，否则 `prediction` 开关不激活）。与 oracle 全字段 0 差（含 step2 通知 `commit,update,update,select`、占位段 tags/status/menu、预测「世界」候选 quality0 type prediction start/end0，Backspace consumed 且 files 快照为空）；全量 **107 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 107 行，`check_golden.sh` rc=0；API `backspace_clears_prediction_candidates` 期望按 C++ 改为 accepted=true；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-037 W2.7：预测候选真实选择路径（2026-12-18）

- 背景：D-036 将 `predict_translator` 候选装入占位段菜单与 context 菜单；但 `process_key` 的 prediction 占位分支在空格/数字键上无条件拦截（为空占位段设计的 raw "" 提交/无通知消耗），真实候选段上会吞掉选择键，与 C++ ExpressEditor/Selector 选择 prediction 候选的行为不符。
- 决定：prediction 占位分支计算 `prediction_menu_empty = last_segment.menu is None || menu.borrow().candidate_count()==0`；Backspace/Escape 始终由预测分支 `clear_prediction + context.clear`（对真实候选段亦同，accepted、仅 update、无 unhandled/学习回滚）；空格 raw "" 手动提交与数字 1–9 空消耗仅在 `prediction_menu_empty` 下生效；占位段菜单非空时空格/数字交还引擎正常管线，由 ExpressEditor/Selector 经 Context 菜单选中 prediction 候选并提交（prediction 类型不学习）。
- 影响/验证：新增 `predict-translator-space-select`（n,i,space,space）与 `predict-translator-digit-select`（n,i,space,1）两例（`options.prediction=true`）；oracle 与 Rust 全字段 0 差：step3 提交 `世界` type prediction、history 追加 prediction 记录、segments空/menu空、通知 `commit,update,select`；全量 109 cases / 0 未解释 / 57 条已登记 / 0 过期，golden 109 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-038 W2.5：`key_binder` 条件与翻页状态对齐（2026-12-18）

- 背景：C++ `KeyBindingConditions`：`composing` iff `ctx->IsComposing()`；`has_menu` iff `ctx->HasMenu() && !ascii_mode`；`predicting` iff 组合末段带 `prediction` tag（与菜单候选无关，空预测占位段也算）；`paging` iff 末段带 `paging` tag（由 `Selector::PreviousPage/NextPage/PreviousCandidate/NextCandidate/Home/End` 置位）。Rust `binding_condition_matches` 此前 composing 仅看 input 非空、has_menu/paging 都退化为 `menu().is_some()`、predicting 看菜单首候选类型；`Context::highlight` 只改高亮不改末段 `selected_index`，翻页也不打 tag。
- 决定：`binding_condition_matches(&Context)` 按上述 tag/option 口径实现。`Session::page_down/page_up` 翻页成功后向 `composition.segments_mut().last_mut().tags` 插入 `paging`；`Context::highlight` 改变高亮时同步设置末段 `selected_index=index`。未在 `Context::highlight` 里无条件打 paging（会污染 t9-nav-left/right 等仅导航高亮的段 tags）。
- 影响/验证：新增 `minimal_predict_binder`（predicting→send z、composing→send x）、`minimal_has_menu_ascii_binder`（Control+a set ascii_mode，has_menu→select minimal_table）、`minimal_paging_binder`（page_size2，paging→select minimal_table）及 5 例：预测占位段上 predicting/composing 绑定触发后输入 z/x；ascii_mode 下 has_menu 不触发；未翻页 Control+r 不触发、Page_Down 后（selected_index=2、tags 含 paging）触发并切方案。脚本 select 动作的 update/option 通知序列亦与 oracle 一致（0 差）；全量 114 cases / 0 未解释 / 57 条已登记 / 0 过期，golden 114 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-039 W2.1/W2.2：`max_word_length` 学习词长门控（2026-12-18）

- 背景：C++ `ScriptTranslator` 读取 `{ns}/max_word_length`、`{ns}/core_word_length`，`SaveCommitEntry` 在 `exceed_upperlimit(commit_entry.Length(), max_word_length())` 时不 `Memorize` 而走 `UpdateElements`（仅多元素且含多码元素时逐个 `UpdateEntry(e,0)`）；Rust 未解析这两个选项且 `Session::learn_selected_entry` 总是学习任意长度候选。
- 决定：`ScriptTranslator` 增 `max_word_length/core_word_length: i32`（默认0）与 getter，`configure_with_namespace` 读 `{ns}/max_word_length`/`core_word_length`；`Session::learn_selected_entry` 在拿到 `code`（解码音节串）后，若主 translator 的 `max_word_length > 0` 且 `code.split_whitespace().count() > max_word_length` 直接跳过用户词写入（对齐单元素词条 `UpdateElements` 无操作的现状）。`core_word_length` 仅解析保存尚未影响 `ConcatenatePhrases` 分段队列；`UpdateElements` 多元素更新、`core_word_length` 截断/加速、完整衰减/浮点精度仍留后续。
- 影响/验证：新增 `minimal_max_word_length`（script_translator + `max_word_length: 1`）与 `learn-max-word-length-skips-long`（`haha` 空格提交两音节「㓎哈」：oracle files `{}`，旧 Rust 会写入 test.userdb）；全量 **115 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 115 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未新增单元测试（files 差分 golden 固化）。

## D-040 W2.5：`Speller` `auto_clear: auto` 与自动上屏夹具（2026-12-18）

- 背景：C++ `Speller::AutoClear` 对 `auto_clear: auto` 在输入后无菜单时无条件 `ctx->Clear()`（`kClearAuto` 不受 max_code_length 限制）；Rust `Session::maybe_auto_select` 旧实现 `!auto_clear.is_empty() && max_code_length > 0 && input_length >= max_code_length`，无 max_code_length 时 `auto` 不清空，导致 `z,z` 留在输入里且缺少第二次 update。另需验证 `auto_select: true` + max_code_length 的唯一 table 候选自动上屏路径。
- 决定：在 `candidate_count == 0` 分支先处理 `auto_clear == "auto"` → `self.set_input("")` 返回 true（对齐 C++ 无菜单即清空、input/preedit 空、not composing、update×2）；保留旧 max_length 条件以兼容既有 API 测试，`manual`/pre-push 清理与 `AutoSelectPreviousMatch`/`FindEarlierMatch` 暂未移植。`auto_select` 唯一候选路径已有行为经夹具确认与 oracle 一致。
- 影响/验证：新增 `auto.dict.yaml`、`minimal_speller_auto`（table_translator + speller auto_select:true + max_code_length:2）、`minimal_auto_clear_auto`（仅 speller/selector/express_editor + auto_clear:auto）及 `speller-auto-select-max-code`、`speller-auto-clear-no-candidate` 2 例；修复前 10 条字段差异，修复后全量 **117 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 117 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-041 W2.5：`Speller` `auto_clear: max_length` 前置清理（2026-12-18）

- 背景：C++ `Speller::ProcessKeyEvent` 对 `max_length`/`manual` 在写入新键前执行 `AutoClear`：当前无菜单且（manual 或 max_code_length<=0 或 input.length()>=max_code_length）时 `ctx->Clear()`，然后才 `PushInput(ch)`，因此 `z,z` 保留 `zz`，第三键先清空旧输入再写入得到 `z`，并产生 clear/push 两次 update。Rust 旧实现仅在 `Session::maybe_auto_select` 按键后按 `input_length>=max` 清空（第二键后即变空、第三键只有一次 update），且非 `auto` 的 `auto_clear` 值也受 `max_code_length>0` 限制。
- 决定：在 `gears/src/key_pipeline.rs` `Speller::process_key` 验证按键/首音节并准备 `push_input` 前插入 C++ 前置清理：`matches!(auto_clear, "max_length"|"manual") && context.menu().is_none()` 且条件满足则 `context.clear()`；`Session::maybe_auto_select` 无候选分支只保留 `auto_clear=="auto"` 的后置 `set_input("")`，删除旧的 max_length 后置清理。`AutoSelectAtMaxCodeLength` 仅由现有“下一键前”行为部分覆盖，`AutoSelectPreviousMatch`/`FindEarlierMatch` 仍未移植。
- 影响/验证：新增 `minimal_auto_clear_max_length`（speller `auto_clear: max_length` + `max_code_length: 2`）与 `speller-auto-clear-max-length`（z,z,z），修复前 6 条字段差异，修复后全量 **118 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 118 行，`check_golden.sh` rc=0；API `speller_auto_clears_at_max_length_without_candidates` 断言更新为两键 `zz`、第三键 `z`；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-042 W2.5：`auto_select_pattern` 整串匹配（2026-12-18）

- 背景：C++ `Speller::AutoSelectUniqueCandidate` 取 `code(input.substr(cand->start(), cand->end()))`（substr 第二参为长度），用 `boost::regex_match(code, auto_select_pattern_)` 要求整个 code 匹配模式；Rust `Session::maybe_auto_select` 旧代码按字符 `skip/take` 取候选 code 长度 `end-start`，且 `Regex::is_match` 只要求任意子串匹配，导致 `pattern: "n"` + code `"ni"` 被误判触发自动上屏。
- 决定：`pattern` 分支按字节切片 `input.as_bytes()[start..min(len,start+end)]`（start=candidate.start，长度=candidate.end）转 lossy str；用 `Regex::find` 并要求 `found.start()==0 && found.end()==code.len()` 模拟 `regex_match` 整串匹配。`auto_select_pattern` 为空时仍按 max_code_length 路径。
- 影响/验证：新增 `minimal_speller_auto_pattern`（table_translator + auto 词典 + auto_select:true + auto_select_pattern:"n"）与 `speller-auto-select-pattern-full-match`（n,i：step2 `ni`/唯一 table 候选「你」不满足整串 `"n"`，不自动上屏，保持输入 `ni`；旧实现会提交「你」）；全量 **119 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 119 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-043 W2.5：`auto_clear: manual` 差分验证（2026-12-18）

- 背景：D-041 在 `Speller::process_key` 以 `matches!(auto_clear, "max_length"|"manual")` 实现 C++ 前置清理，但仅 max_length 有差分夹具；需验证 `manual`（无 max_code_length）与 oracle 的输入/通知语义一致。
- 决定/结果：无需新增代码；新增 `minimal_auto_clear_manual`（仅 speller/selector/express_editor，`auto_clear: manual`）与 `speller-auto-clear-manual`（z,z）用例：每键因 `manual` 条件先 `context.clear()`（update）再 `push_input`（update），输入保持 z，notifications `["update","update"]`；oracle 与 Rust 全字段 0 差。
- 验证：全量 **120 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 120 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git；`AutoSelectAtMaxCodeLength`（auto_select=false 且未补全时）、`AutoSelectPreviousMatch`/`FindEarlierMatch` 仍未移植。

## D-044 W2.5：`Speller::AutoSelectAtMaxCodeLength` 下一首字母前确认（2026-12-18）

- 背景：C++ `Speller::ProcessKeyEvent` 对每个有效首字母在写入当前键前调用 `AutoSelectAtMaxCodeLength(ctx)`（独立于 `auto_select_`）：若当前有菜单、选中候选已达 `max_code_length`、覆盖输入末尾且为 table/user_table 或 Simple 候选、起点后无 delimiter，则 `ctx->ConfirmCurrentSelection()` 立即触发上屏/学习；随后当前键仍被写入并继续处理。Rust 此前仅在 `auto_select: true` 且唯一候选时自动上屏，`max_code_length` 下按下一首字母不会先确认旧候选。
- 决定：在 `Session::process_key` 交给引擎前实现同口径前置检查（非 release、无 ctrl/alt/super、有效可打印首字母按 alphabet/initials/use_space 判断；当前 Context 菜单高亮候选满足 `end==input.len()`、`end-start>=max_code_length`、genuine 为 SimpleCandidate 或候选类型 table/user_table 的 PhraseCandidate、候选起点后无 delimiter），命中后先 `Session::select_candidate(index)` 走原生完整选择/学习/历史/通知，再让当前键走引擎管线写入新输入。
- 影响/验证：新增 `minimal_speller_max_length_no_auto`（table_translator + auto 词典 + max_code_length:2、auto_select 默认 false）与 `speller-max-code-confirms-before-next`（n,i,h）；修复前第三键仍为 `nih` 无提交且 files 为空（8 字段差异 + files），修复后提交「你」并学习 auto.userdb、输入 h、通知 `commit,update,select,update`、全字段 0 差；全量 **121 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 121 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git；`AutoSelectPreviousMatch`/`FindEarlierMatch` 仍未移植。

## D-045 W2.5：`Speller::AutoSelectPreviousMatch` 直接复用前次匹配（2026-12-18）

- 背景：C++ `Speller::ProcessKeyEvent` 在 `auto_select` 且按键前有菜单时备份 `previous_segment`；PushInput 后若当前转换无菜单，则 `AutoSelectPreviousMatch` 在 `converted = input.substr(0, previous.end)` 上检查前段选中候选可自动上屏（Simple 或 table/user_table、covers end、无 delimiter），命中则换回 previous segment、`ConfirmCurrentSelection()`；`_auto_commit` 时 `Commit()` 并把余串重新 `set_input`。Rust 之前没有前次匹配复用，`ni` 多候选后按下一键会保留失败输入。
- 决定：`Session::process_key` 在引擎处理前以 `previous_auto_select_candidate` 快照高亮候选（auto_select 且 has_menu）；按键后 `set_input(&after)` 后若新菜单空、`after.len()>previous.end()`、converted 上候选可自动上屏且无 delimiter，则顺序发 `notify_select` → `notify_update`，调用 `finish_selected_candidate`（学习/历史/状态），追加 `push_commit_record("raw","")`（模拟 C++ Commit 产生的空 raw 记录）、`notify_commit` → `notify_update`，最后 `set_input(rest)` 重组余串并发其更新通知。抽出 `speller_candidate_auto_selectable` 复用。`finish_selected_candidate` 改 `pub(crate)`。
- 影响/验证：新增 `auto_multi.dict.yaml`（你 ni 20 / 泥 ni 10）、`minimal_speller_auto_prev`（table_translator + auto_multi + auto_select:true）与 `speller-auto-select-previous-match`（n,i,h）；修复前 8 字段 + files 差异，修复后提交「你」/学习 auto_multi.userdb/历史 table 你+raw ""/输入 h/通知 `update,select,update,commit,update,update` 全字段 0 差；全量 **122 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 122 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git；`FindEarlierMatch` 递归缩短 converted 的多余余串分支未移植。

## D-046 W2.5：`FindEarlierMatch` 缩短前缀复用更早候选（2026-12-18）

- 背景：C++ `Speller::AutoSelectPreviousMatch` 在直接 converted 不满足 `is_auto_selectable`（如前一键菜单是 `completion` Phrase）时调用 `FindEarlierMatch(ctx,start,end)`，从 `--end` 开始缩短 converted 并逐次 `set_input`，遇到无菜单停止；找到更短候选可自动上屏则 `_auto_commit` 下 `ctx->Commit()`（处理器内提交，不经过 select notifier 故不触发 Session 用户词学习）并 `set_input(rest)`。Rust D-045 仅实现直接复用。
- 决定：在 `Session::process_key` 直接复用失败的分支增加逆序 `for end in (start+1..previous.end()).rev()`：每步 `set_input(prefix)`，菜单空即 break，否则取高亮候选校验 `end==end`、可自动上屏、prefix 候选起点后无 delimiter；命中用 `engine.commit_composition()` 直接提交（历史记录由 Context `commit_composition` 推，Session `learn_selected_entry` 不调用），补设 `last_committed`/`last_commit_type`，`set_input(after[end..])` 重组余串，并补两次 `notify_update()` 匹配 C++ 该路径 4 次 post-commit update；循环失败恢复 `set_input(&after)`。C++ 提交后 `if !HasMenu && next_start==end` 递归切分余串分支未移植。
- 影响/验证：`auto_multi.dict.yaml` 增 `你哈\tniha\t5`；新增 `speller-auto-select-earlier-match`（n,i,h,z）；修复前 7 字段差异，修复后提交「你」、历史仅 table 你、files `{}`、余串 `hz`、通知 `update,update,commit,update,update,update,update` 全字段 0 差；全量 **123 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 123 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-047 W2.2/W2.6：user_phrase 注释排序与叠加反查滤镜差分覆盖（2026-12-18）

- 背景：D-031/D-035 修复了系统词 comment delimiter 与用户词合并逻辑，D-022/D-027 修复了 reverse_lookup_filter 原地注释与实例命名空间；但缺少用户词在 spelling_hints/delimiter 下的注释/排序差分，以及两个 reverse_lookup_filter 实例叠加（前一个设置、后一个 append + 各自 comment_format）的差分。
- 决定/结果：新增差分夹具固化为 golden，无需业务代码修改：① `spelling-hints-learn-user-phrase`（reset_user true）与相邻 `spelling-hints-user-phrase-comment`（reset_user false）验证 `minimal_spelling_delimiter` 学习 㓎哈 后重新输入时 user_phrase 候选第 2 步出现、comment `ha'ha`、quality 含用户权重加成且排序与 oracle 一致；② `minimal_reverse_filter_multi`（`reverse_lookup_filter@a` comment_format xform ni→a；`@b` append_comment true + xform ni→b）与 `reverse-filter-instances-append` 验证叠加后 你 comment `a b`、你好 `nihao nihao`、诺 `no no`。
- 验证：全量 **126 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 126 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-048 W2.7：`reverse_lookup_translator` prefix/suffix 剥离与 `tips` prompt（2026-12-18）

- 背景：C++ `ReverseLookupTranslator::Query` 先按 prefix 剥离求 start，再在剥离后 code 上按 suffix 裁尾；若 prefix 命中（start>0）则设置 `segment.prompt = tips_`。Rust `ReverseLookup::translate` 链式 `strip_prefix(...).unwrap_or(input).strip_suffix(...).unwrap_or(input)`：前缀命中而后缀不匹配时第二个 unwrap_or 回退原串导致查询失败；且无 segment prompt 管线。
- 决定：`ReverseLookup::translate` 改为顺序独立剥离 prefix/suffix（各自命中才改变 code）。`Translator` trait 增 `take_prompt`（默认 None）；`Engine::translate_segments` 在每段每次 translate 后若返回 Some(prompt) 则写回该 segment.prompt（即使无候选）。`ReverseLookupTranslator` 增 `pending_prompt`，tags 匹配后若 `{ns}/prefix` 非空且段输入以其开头，则 `pending_prompt=Some(lookup.tips)`，`take_prompt` 取走。C++ 中 entry->comment 回退仍保留后续。
- 影响/验证：新增 `minimal_reverse_meta`（MINIMAL_REVERSE_SCHEMA + prefix r + tips 反查提示，无 suffix）与 `reverse-prefix-tips-prompt`（r,n,i）；rn/rni 均输出 reverse_lookup 候选（你 comment ni/preedit rn start0 end2，rni 你 end3），segment prompt 每步“反查提示”，全字段 0 差；全量 **127 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 127 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-049 W2.7：`reverse_lookup_translator` target 精确解析与 entry comment 回退（2026-12-18）

- 背景：C++ `ReverseLookupTranslator::Initialize` 读 `{ns}/target`（默认 translator），以该 ticket 构造 ReverseLookupDictionary；其 `Create(Ticket)` 严格读 `{target}/dictionary`，缺失则 rev_dict null（不加载反向库）。Rust `from_config_with_namespace` 原用 `.get_string(target/dictionary).or_else(translator/dictionary)` 导致 `target: compare` 且无 `compare/dictionary` 时误载 test.reverse.bin；且 `translate` 丢弃 `DictEntry.comment`，而 C++ Peek 在反向 tips 空时回退 entry->comment（不套 comment_formatter）。
- 决定：`ReverseLookup.reverse` 改 `Option<ReverseDb>`；from_config 仅 `{target}/dictionary` 存在且 reverse.bin 可加载才 Some；`translate` 对反向 tips 非空时套 format_comment，否则 comment=entry.comment 原样。`ReverseLookupFilter` 独立路径不受影响。遗留：用 test 多词词典 `enable_completion:true` 时 C++ `LookupWords` 预测查询返回重复词条并由 uniquifier 折为 `uniquified`，Rust `lookup_words_limited` 去重后为 reverse_lookup；未改字典预测（避免影响 script/table 补全），夹具采用 auto 单词典规避。
- 验证：新增 `minimal_reverse_completion_comment`（dictionary auto、target compare、enable_completion true）与 `reverse-completion-entry-comment`（n：你 comment ~i、type reverse_lookup、preedit n、start0 end1）；修复前 5 条字段差（误用 test reverse 库 comment ni），修复后全字段 0 差；全量 **128 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 128 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-050 W2.7：反查翻译器预测补全保留重复词条与 Uniquified 折叠（2026-12-18）

- 背景：D-049 遗留发现 C++ `ReverseLookupTranslator` `enable_completion=true` 调用 `Dictionary::LookupWords(code,predictive=true)` 返回含重复词的迭代流（如 input n: 你×2,诺,你好×2；h: 哈/㓎×2,好），经 `uniquifier` filter 后输出「你/你好 type uniquified，诺 reverse_lookup」且 comments `~i/~o/~ihao`；Rust `Dictionary::lookup_words_limited` 末尾以 `seen` 去重导致候选为普通 reverse_lookup。script/table 的 `TableEntryTranslation` 也调用 `lookup_words_limited`，其预期去重不应受影响。
- 决定：`lookup_words_filtered_limited_inner(..., dedup: bool)` 承接实现；公开 `lookup_words_limited` 保持 dedup=true；新增 `lookup_words_limited_with_duplicates` dedup=false；仅 `ReverseLookup::translate` enable_completion 分支改调 duplicates 版本，让引擎 `UniquifiedTranslation::merge` 将同 text 词条折为 `UniquifiedCandidate("uniquified")`。未修改 Uniquified 逻辑（已有实现匹配）。
- 影响/验证：`minimal_reverse_completion_comment` 使用 `dictionary: test` + target compare（反向库缺失）+ enable_completion true；`reverse-completion-entry-comment`（n）与新增 `reverse-completion-entry-comment-h`（h）oracle/Rust 全字段 0 差（comments ~i/~o/~ihao/~a/~ao、类型 uniquified/reverse_lookup、顺序均一致）；全量 **129 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 129 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-051 W2.2：句候选 `spelling_hints` 原始拼写 comment（2026-12-18）

- 背景：C++ `ScriptTranslation::Peek` 对所有候选（含 Sentence）在 preedit 后检查空 comment：调 `ScriptSyllabifier::GetOriginalSpelling(*candidate)`，其 code().size()<=spelling_hints 时 `Spell(cand.code())` 以 delimiter 首字符连接音节并套 comment_formatter；Rust `sentence_candidate_from_poet` 仅设 preedit/code_string/未设 comment，导致含用户词的句候选（及 T9 产物句候选）comment 缺失；T9 旧 ledger 中 18 条由此同时过期。
- 决定：`sentence_candidate_from_poet` 加参数 spelling_hints/always_show_comments/comment_format；从 code_string split_whitespace tokens 用 delimiters 首字符 join 得 spelling，条件 `!empty && tokens.len()<=spelling_hints && (always_show_comments || spelling != preedit)` 时 comment=apply_format(comment_format,spelling)。公共 `make_sentence_candidate_with_context`/`make_sentence_candidates` 透传；Script 调用传 translator 配置，Table/影子公共默认 0,false,&[]（Table 外层覆盖 ☯）。
- 影响/验证：相邻用例 learn-phrase-component-before-sentence + sentence-spelling-comment-user-phrase（minimal_spelling_delimiter；hahani）验证 sentence「㓎哈你」comment ha'ha'ni、preedit ha'ha'n/ha'ha'ni；修复前 2 条 comment 差异，修复后 0；同时 18 条旧 W7.6 T9 comment/preedit ledger entries 变 stale 已删除（账本 57→39）；全量 131 cases / 0 未解释 / 39 条已登记 / 0 过期，golden 131 行，check_golden rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。发现 UpdateElements 组件学习残留记录于 PROGRESS/下一步。

## D-052 W2.2/W4.7：句提交 UpdateElements 组件学习与用户库 double 输出精度（2026-12-18）

- 背景：D-051 发现 C++ `ScriptTranslator::Memorize(commit_entry)` 先 `UpdateElements`（elements.size()>1 且存在 code.size()>1 时对每个元素 `user_dict.UpdateEntry(e,0)`），再 `UpdateEntry(commit_entry,1)`；Rust 仅整句更新，导致 files 缺组件权重更新与新建 c=0 组件。同时 `UserDbValue::pack` 的 `d={}` 用 Rust Display 全精度，而 C++ ostream 默认精度 6 显著位（如 1.09501、0.995012），W4.7 min-learn 账本即因此。
- 决定：select_candidate/select_candidate_from_key 从 genuine SentenceCandidate.components() 取 PhraseEntry 列表，经 complete_full_selection/finish_selected_candidate 透传至 learn_selected_entry；learn_selected_entry 先按组件顺序 update_entry(component,0)（custom_code/code 复用），再执行 max_word_length 门控与整句 update_entry(1)；未传组件/非句候选路径不变。`user_db.rs` 新增 format_cpp_double 近似 %.6g 并用于 pack 的 dee。
- 影响/验证：learn-sentence-updates-components（hahani+space）files 与 oracle 逐字节一致：㓎哈 c=1 d=1.09501 t=2、㓎哈你 c=1 d=1 t=4、你 c=0 d=0.1 t=3；min-learn-commit-again-case-files ledger 条目变 stale 删除；idle-backspace-after-space 旧条目的 rust 精确格式更新为 c=-1 d=0.995012 t=2 保留为 W4.7 唯一项（回滚后 c=-1 条目存储差异仍待后续）；全量 132 cases / 0 未解释 / 38 条已登记 / 0 过期，golden 132 行，check_golden rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-053 W4.7：Memory 事务回滚撤销未处理 BackSpace 前次学习（2026-12-18）

- 背景：C++ Memory::OnCommit 每 commit `StartSession → user_dict.NewTransaction`（内存快照），OnUnhandledKey 对无修饰 BackSpace 调 DiscardSession→RevertRecentTransaction 回滚事务（恢复 entries/tick 并丢弃本次提交的写入），其他未处理键 FinishSession 提交事务；Rust 旧 on_unhandled_key 对 learned_entries 调 update_entry(-1) 标记 c=-1 并落盘，导致 oracle files 为空而 Rust 留有负提交条目。
- 决定：learn_selected_entry 开头（user_dict 存在时）`commit_pending_transaction` 后 `new_transaction`；组件 UpdateElements touched entries 也记入 learned_entries。on_unhandled_key BackSpace 调 revert_user_dict_transaction：先用 raw_key 收集 touched keys，revert_recent_transaction 恢复 entries/tick，再按恢复后的 packed_entry 生成 UserDbOp::Update(旧值) 或 Delete(新键) 投递写线程（覆盖已异步落盘的本次写入；writer 队列按序 update/erase）；tabledb 模式重导整文件。非 BackSpace unhandled 调 commit_pending_transaction。注：未实现 C++ 3 秒墙钟窗口与真实 LevelDB WriteBatch 事务（WriteBatch/失败回滚仍列计划）；采用内存快照+补偿写达到相同语义。
- 影响/验证：idle-backspace-after-space files 恢复 {} 与 oracle 一致；删除最后一条 W4.7 (idle-backspace...) 账本，W4.7 清零，账本 38→37（W3.7 23 / W4.4 5 / W7.3 5 / W7.6 2 / W7.9 2）；全量 132 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 132 行不变（cmp=0），check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-054 W2.1：`core_word_length()` 取 min 口径与单候选学习夹具（2026-12-18）

- 背景：C++ `ScriptTranslator::core_word_length()` 在 max_word_length_>0 时返回 min(core_word_length_, max_word_length_)，否则原值；Rust getter 直接返回原值。另需确认核心词长开启时单候选学习不会被 C++ ConcatenatePhrases 重复保存：n=1 时 inner Save 后 j++ 退出，j!=i 不清空，最终 SaveCommitEntry 再保存一次？实际 oracle files 仅 c=1 d=1 t=1，因为 kCore>0 分支 j!=i 仍执行 commit_entry.Clear()（外层统一 Clear），最终 Save 空操作，故单候选只一次。
- 决定：getter 按 C++ 取 min。新增 `minimal_core_word_length`（script_translator + core_word_length:4）与 `learn-core-word-duplicate-save`（n,i,space）夹具固化单候选只学一次；未实现多段 queue core 长度截断/重复保存（当前 Session 逐候选学习而非 CommitEntry queue）。
- 验证：全量 133 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 133 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-055 W2.1：`enable_user_dict: false` 差分覆盖（2026-12-18）

- 背景：C++ UserDictionaryComponent::Create 读 translator/enable_user_dict，false 时返回 null 用户库，从而同时屏蔽用户词查询与提交学习；Rust Session 已有 user_dict_enabled 配置门控，但缺差分夹具，且模板已有 enable_user_dict: true 需替换避免重复 YAML 键。
- 决定/结果：新增 minimal_user_dict_off（翻译器 enable_user_dict:false）及 3 例覆盖：off 下 n,i,space 仍上屏系统候选但 files {}；先用 spelling delimiter 方案学 㓎哈（test.userdb c=1 d=1 t=1）后 reset_user false 切 off 方案输入 hah/haha，不出现 user_phrase，仅系统短语，files 保持种子不变。oracle/Rust 全字段 0 差，无需业务代码修改；另 core_word_length getter 已在本轮前期对齐 C++ min(core,max)（D-054）。
- 验证：全量 136 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 136 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-056 W2.2：`enable_completion: false` 差分覆盖（2026-12-18）

- 背景：C++ ScriptTranslator 将 TranslatorCommons enable_completion 传给 ScriptSyllabifier，并在 Evaluate 中 predict_word=enable_word_completion&&whole input；用户词 Lookup 的 predictive 深度由 predict_word 控制；系统字典 Lookup 也传 predict_word 但脚本 prefix 候选仍由音节图/系统候选流产生？需夹具确认 Rust 同口径。
- 决定/结果：新增 minimal_script_no_completion（enable_completion:false）及 3 例：script-no-completion-prefix(b→把/百度/吧/北京/百)、script-no-completion-full(ba→把/吧)、script-no-completion-hides-user-predictive（种子用户词 㓎哈，reset_user false，hah→仅系统 phrase 㓎哈无 user_phrase）。oracle/Rust 全字段 0 差，无需改代码。
- 验证：全量 139 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 139 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-057 W2.5：`Speller` `use_space` 空格须属于 delimiter（2026-12-18）

- 背景：C++ `Speller::ProcessKeyEvent` 先 `if (ch==XK_space && (!use_space_ || key_event.shift())) return kNoop;`，随后统一 `if (!belongs_to(ch, alphabet_) && !belongs_to(ch, delimiters_)) return kNoop;`；`use_space: true` 不解除非空格属于 alphabet/delimiters（默认方案 delimiter 含空格故正常，schema 仅配置 `delimiter: "'"` 时 C++ 不消费空格，由编辑器确认候选）。Rust 旧校验 `if ch != ' ' && ...` 对空格豁免导致错误接受并写入输入 "ni "。
- 决定：删除空格豁免，统一按 alphabet/delimiters 校验；现有 `key_pipeline_test::speller_use_space_appends_space` 夹具补 `speller/delimiter: " '"` 以反映方案实际含空格 delimiter。
- 影响/验证：新增 `minimal_speller_use_space`（delimiter "'" + use_space true）与 `speller-use-space-not-delimiter`（n,i,space）；修复前 10 字段差异+files，修复后空格落入 ExpressEditor 确认 你，通知 commit/update/select，全字段 0 差；全量 **140 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 140 行，`check_golden.sh` rc=0；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-058 W2.6：`cjk_minifier` 别名过滤差分覆盖（2026-12-18）

- 背景：C++ gears_module 将 cjk_minifier 注册为 CharsetFilter 别名组件，Deploy 已映射到 Rust CharsetEngineFilter；缺差分夹具确认标准链 filters 位置使用该别名时过滤扩展 CJK 与 charset_filter 一致。
- 决定/结果：新增 minimal_cjk_minifier（minimal_schema extra "    - cjk_minifier\n"）与 cjk-minifier-ha（h,a→好/哈，过滤 㓎）、cjk-minifier-ha2（h,a,h,a→每步仅好/哈）2 例；oracle/Rust 全字段 0 差，无需业务代码修改。
- 验证：全量 142 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 142 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-059 W2.5：`Punctuator` `use_space` 与 map `commit` 通知时序（2026-12-18）

- 背景：C++ Punctuator::ProcessKeyEvent 仅在 `!use_space_ && ch==space && ctx->IsComposing()` 时把空格让给选词；use_space true 且符号表定义空格时，PushInput(space) 后仅当末段 tag punct 才 Confirm/AutoCommit。Rust Punctuator 旧实现无视 use_space，在输入非空时无条件 Noop；且 map commit 直出直接在处理器内 set_input("") 不先 push_input，导致通知序列缺 update/顺序错（C++ update(push)->commit->update(Clear)）。
- 决定：读 punctuator/use_space；!use_space 保留原选词 Noop；use_space true + 有定义时，输入非空直接 push_input 空格（由 Session set_input 重组，候选来自原词典段），空输入按 map commit 先 push_input 后 request_commit，且不在处理器清输入/菜单，由 commit_text_typed 清空输入发后置 update。ConfigItem::Value/非 map 直出保持原逻辑。
- 影响/验证：新增 minimal_punct_space 与 punct-space-alone（space→全角空格，历史 punct，通知 update,commit,update）、punct-space-composing（n,space→输入/preedit `n `、composing、3 候选、files 空、通知 update）2 例；修复前 11 字段差异，修复后全字段 0 差；全量 144 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 144 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-060 W2.5：`Punctuator` 配对符号通知/select 对齐（2026-12-18）

- 背景：C++ Punctuator PairPunct 走 PushInput→候选翻译→PairPunct 调 ConfirmCurrentSelection（select 通知）经 OnSelect 提交，通知序列 update(push)→commit→update(clear)→select；Rust pair 分支直接 request_commit 后清空输入/菜单，只发 commit，缺初始 update/清空 update/select。
- 决定：Context 新增 request_commit_selected（request_commit 且 pending_commit_select=true）；Punctuator pair 打开与闭合分支先 push_input(key_text) 再 request_commit_selected，移除处理器内 set_input/clear_menu；Session settle 走 learn→commit_text_typed→selected 时 notify_select。
- 影响/验证：新增 minimal_punct_pair_quote（speller delimiter " "、punctuator half_shape "'" pair ['‘','’']）与 punct-pair-quote-once、punct-pair-quote-twice 两例；修复前 3 条 notifications 差异，修复后提交文本/历史 punct/通知 update,commit,update,select 全字段 0 差；全量 146 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 146 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-061 W2.5：`Punctuator` 唯一值标点通知/select 对齐（2026-12-18）

- 背景：C++ Punctuator 对 ConfigValue 定义走 ConfirmUniquePunct→ConfirmCurrentSelection（select 通知），对 map commit 走 AutoCommit→Commit（无 select）。Rust commit_immediately 此前两类都直接 request_commit 不推送输入，整串通知只有 commit。
- 决定：commit_immediately 判断 unique_value；Value 与 map commit 均先 push_input(key_text)（产生初始 update），Value 用 request_commit_selected、map commit 用 request_commit，移除处理器内 set_input/clear_menu 交由 commit_text_typed 清空后置 update；最终通知 Value `update,commit,update,select`，map `update,commit,update`。
- 影响/验证：新增 minimal_punct_value（half_shape ".": "。"）与 punct-unique-value-period（.→。历史 punct 通知 update,commit,update,select）用例；修复前 1 条 notifications 差异，修复后全字段 0 差；既有 punct-space-alone 仍 0 差；全量 147 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 147 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-062 W2.5：交替标点静默切换与混合段整串提交（2026-12-18）

- 背景：C++ Punctuator AlternatePunct 直接 `segment.selected_index=(+1)%count` 不触发 update；Rust `Context::highlight` 会 notify_update 导致重复标点按键通知多一条。另 C++ composing 时空格先由 Punctuator `!use_space && ch==space` 早退 Noop，交编辑器确认整串组合（phrase 你 + punct 。 → commit 你。、历史两条、学习 你）；Rust Punctuator 曾直接按菜单候选 punct commit 并 Session 覆盖选择把 composition 重置成整串仅候选 punct，丢前一词典段。
- 决定：Context 新增 highlight_silent（clamp+同步末段 selected_index，无通知），Punctuator 交替列表改用；删除 Punctuator composing 空格菜单确认旁路（只有 !use_space && is_composing 返回 Noop）。Session::select_candidate_from_key 在 composition segments >1 时捕获前段选中候选，调用 engine.select(index) 让 OnSelect→commit_composition 输出多段合并记录/文本，再逐前段 genuine 候选 learn_selected_entry，并同步 last_committed/last_commit_type/commit_serial、sync_commit_history、encode_commit_history、refresh_prediction；单段路径保持原 deferred select。
- 影响/验证：新增 min-punct-period-twice（. 两次→。／．，step1 无通知）与 min-punct-period-space（n,i,.,space→commit 你。、history phrase 你 + punct 。、files 学习 你、通知 commit,update,select）；修复前分别 1 条与 5 条+files 差异，修复后全字段 0 差；全量 149 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 149 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-063 W2.5：`Punctuator` 数字分隔符 commit 路径（2026-12-18）

- 背景：C++ Punctuator 默认 digit_separators ".:"，ConvertDigitSeparator 在组合为空且提交历史末条 thru/raw 以数字结尾时处理数字分隔符：PushInput(ch) 得 punct_number 段候选，digit_separator_action=="commit" 时 ctx->Commit() 立即提交该符号。Rust Punctuator 无任何数字分隔符逻辑，会按普通标点列表/直出处理导致文字变全角且不提交。
- 决定：新增 is_after_digit_number 辅助；Punctuator 在定义查表前读取 punctuator/digit_separators 与 digit_separator_action；当 action=="commit"、comp empty、after number、ch 属于 separators 且当前 shape/符号有 punct 定义时，push_input(key_text)+request_commit(key_text,"punct")（输出 "." 非全角）。仅实现 commit 动作；默认非 commit Forward/后续数字合并提交与 punct_number segment/tag 翻译未实现，后续补。
- 影响/验证：新增 minimal_digit_separator（digit_separator_action commit）与 punct-digit-separator-commit（1 未处理 thru、. 提交 punct "." 通知 update/commit/update、2 未处理 thru）；修复前 13 字段差异，修复后全字段 0 差；全量 150 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 150 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-064 W2.4：码表 `max_homographs` 普通查询差分覆盖（2026-12-18）

- 背景：C++ TableTranslator max_homographs 主要限制造句词图 collect_entries 对每 start/end 桶收集同音词数；普通 TableEntryTranslation 查询是否截断需差分确认。Rust configure 已读 table_translator/max_homographs 与 {namespace}/max_homographs。
- 决定/结果：新增 minimal_table_homographs（table_translator + translator/max_homographs:2）与 table-homographs-shi（s/h/i 序列）夹具；oracle/Rust 输出一致：s/sh 阶段 completion 集合与 shi 阶段 table 是/世/十+completion 世界（3 个 exact table 不被 max2 截断），说明普通查询均不按该参数截断，无需改代码。造句词图的 max_homographs 收集上限仍由既有 max(1) 实现覆盖，未新增该场景夹具。
- 验证：全量 151 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 151 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-065 W2.5：`key_binder` `send` / `send_sequence` 差分覆盖（2026-12-18）

- 背景：KeyBinder 支持 send 单键、send_sequence 多键合成并回放处理器链；Rust `push_synthetic_key` 顺序与 Session drain 已实现但缺差分验证。
- 决定/结果：新增 minimal_binder_sequence（F1 send_sequence:"ni"、F2 send:"a"）与 binder-send-sequence-ni（输入 ni、preedit ni、notifications update×2、菜单 你）、binder-send-single-a（输入 a、notification update、菜单 爱）；oracle/Rust 全字段 0 差，无业务代码修改。
- 验证：全量 153 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 153 行，check_golden rc=0；1043 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-066 W4.7：`format_cpp_double` / `UserDbValue::pack` 单测固化（2026-12-18）

- 背景：D-052 引入 format_cpp_double 近似 C++ ostream %.6g 并用于 UserDbValue::pack，之前仅靠差分 files 覆盖正常范围数值。
- 决定：在 dict/src/user_db.rs 增加单元测试验证定点/科学计数、去尾零、负零/0、1e+06、9.9e-05 与 pack 输出 c=1 d=1.09501 t=2；不改业务逻辑。
- 验证：全量 1045 passed / 0 failed / 17 ignored（新增 2 条），fmt/clippy 通过；合成差分 153 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 不变，check_golden rc=0。未提交 git。

## D-067 W2.5：Speller use_space 与 Context highlight_silent 单测固化（2026-12-18）

- 背景：D-057 修复 Speller 空格须属于 delimiter、D-062 新增 Context::highlight_silent，此前仅由差分用例间接覆盖。
- 决定：gears/tests/key_pipeline_test.rs 增 speller_use_space_still_requires_space_in_delimiter（delimiter "'" + use_space true → 空格 Noop、input 不变）；engine/tests/context_test.rs 增 highlight_silent_updates_segment_without_update_notification（3 候选菜单+段 selected_index0，silent highlight(2) 更新 selected_index=2 且 update_serial 不变）。无业务代码改动。
- 验证：全量 1047 passed / 0 failed / 17 ignored（新增 2 条），fmt/clippy 通过；合成差分 153 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 不变，check_golden rc=0。未提交 git。

## D-068 W2.5：`Speller` `expecting_an_initial` 当前段起点条件（2026-12-18）

- 背景：C++ expecting_an_initial(ctx,alphabet,finals)：caret_pos==0 或 caret_pos==composition.GetCurrentStartPosition() 即 true；否则看前一字符 finals 或不在 alphabet。Rust 缺第二个条件，在已确认段后的当前段起点若前一字符属于 alphabet 且非 finals，会错误允许非首字母继续拼写。
- 决定：条件改为 `if caret == 0 || caret == context.composition().get_current_start_position()`；新增单测 speller_expects_initial_at_current_segment_start（alphabet zb/initials z，input zb、末段空段 [2,2]、caret2：b Noop，z Accepted）。
- 验证：全量 1048 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 153 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 不变，check_golden rc=0。未提交 git。

## D-069 W2.5：`Punctuator` 数字分隔符非 commit / Forward 完整路径（2026-12-18）

- 背景：D-063 仅实现 digit_separator_action commit；默认非 commit 下 C++ ConvertDigitSeparator push '.'→punct_number 段翻译→Forward 新建空段，下一数字/空格在 comp[0] punct_number 覆盖输入时 abort→PushInput(拼接串)→Commit，历史 punct '.'+raw '2'、commit '.2'、通知 update,abort,update,commit,update。Rust 缺 punct_number segment/tag/翻译与 Forward/CommitComposition 流程。
- 决定：PunctSegmentorWithConfig 读 digit_separators，数字后分隔符 tag punct_number；PunctTranslator 新增 punct_number 分支并修正按当前段输入切片匹配 tag（避免后续 raw 段误用前段坐标）；Context 增 pending_digit_separator_forward 与 pending_commit_composition 及存取方法；Punctuator 默认 action 触发 forward，下一数字/空格拼接触发 abort+push+commit composition；Session 在 set_input 后应用 forward/清菜单，并在按键后处理 pending commit composition 提交全串与同步会话状态/历史/编码。
- 影响/验证：新增 punct-digit-separator-forward（minimal 1 . 2）：step1 得到 punct_number+empty void 段、menu0、preedit '.'、仅 update；step2 commit '.2'、history thru1+punct '.'+raw '2'、通知五连；修复前 8 条字段差，修复后全字段 0 差。全量 154 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 154 行，check_golden rc=0；1048 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-070 W2.5：`Punctuator` 数字分隔符再解释为普通标点（2026-12-18）

- 背景：C++ ReconvertDigitSeparatorAsPunct 在 input==key、comp[0] tag punct_number 时将 tag 改为 punct、status Void 并 ReopenPreviousSegment；默认 Forward 下重复按数字分隔符应回到普通标点候选而非追加输入。
- 决定：Punctuator 在数字分隔符默认路径前检测 input==ch 且 comp.first tag punct_number，修改段 tags/status Void 后 `context.reopen_previous_segment()`（trim 空末段并发 update）；Engine sync compose 重算为 punct 段。
- 影响/验证：新增 punct-digit-separator-reconvert（minimal 1 . .）：step2 input `.`、preedit `。`、segments 单 punct guess [0,1]、menu 。/．、通知 update；修复前 9 条字段差，修复后全字段 0 差；全量 155 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 155 行，check_golden rc=0；1048 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-071 W2.5：`Recognizer` `use_space` 开关（2026-12-18）

- 背景：C++ Recognizer 仅 `(use_space_ && ch==' ') || (ch>0x20 && ch<0x7f)` 才用 input+ch 做模式匹配；Rust 旧范围 0x20..0x7f 把空格无条件纳入，导致未启用 recognizer/use_space 时带尾部空格 pattern 抢先 PushInput 空格，阻止编辑器确认候选。
- 决定：Recognizer 读取 `recognizer/use_space` 默认 false，code==0x20 且未开启时 Noop；其他可打印字符匹配逻辑保持。
- 影响/验证：新增 minimal_recognizer_space（recognizer patterns space_pair "^n $"、未开 use_space）与 recognizer-space-ignored-without-use-space（n,space→编辑器确认 你、files 学习 ni 你、通知 commit,update,select）；修复前 10 条字段差异+files，修复后全字段 0 差；全量 156 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 156 行，check_golden rc=0；1048 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-072 W2.5：`Selector` 小键盘数字选词（2026-12-18）

- 背景：C++ Selector 用 keycode 判断 XK_0..9 与 XK_KP_0..9 映射候选下标；Rust 旧实现用 char::from_u32 后匹配 '1'..='9'/'0'，KP_1 等 0xffb1 非 ASCII 数字导致 Noop。
- 决定：Selector 按 keycode 匹配 ASCII 数字与 KP_0..KP_9（0xffb0..0xffb9）映射 ((offset+9)%10)；alternative_select_keys 仍在非 ctrl 时按字符定位下标优先。
- 影响/验证：新增 select-keypad-digit（minimal b,KP_2）选择第2候选「百度」并提交，历史 phrase 百度、通知 commit,update,select；修复前无提交，修复后全字段 0 差。全量 157 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 157 行，check_golden rc=0；1048 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-073 W2.5：`Navigator` 小键盘导航与光标移动通知（2026-12-18）

- 背景：C++ Navigator 默认 horizontal keymap 绑定 KP_Left→LeftByChar、KP_Right→RightByChar，vertical KP_Up/Down 同理；Home/End/KP_Home/KP_End 走 GoHome/GoToEnd；BeginMove/SetCaretPos 触发 update 使 Engine Compose 以 caret 前缀重组；Rust Navigator 不识别 keypad 且 set_caret_pos 后不 notify_update，导致 KP_Left 无菜单/状态更新。
- 决定：增加 keypad keycode 分支（0xff95/9c Home/End，0xff96/97 光标左移，0xff98/99 右移）；Home/End 与左右移动后 notify_update；左右移动前 clear_menu 让 Session 在 after==before 路径按 Engine 重组段菜单同步 context 菜单（Engine sync compose 以 input[..caret] 为 active）。
- 影响/验证：新增 navigator-keypad-home（n,i,KP_Home caret0+update）、navigator-keypad-left（n,i,KP_Left caret1+seg end1+menu3 你/你好/诺+preedit n+quality n）；修复前 7 字段差，修复后全字段 0 差；全量 159 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 159 行，check_golden rc=0；1048 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-074 W2.5：Selector/Navigator keypad 单测固化（2026-12-18）

- 背景：D-072/D-073 新增的小键盘选择/导航能力当时仅由差分 golden 覆盖。
- 决定：key_pipeline_test 新增 selector_keypad_digit_selects_candidate（3 候选菜单 + KeyEvent(0xffb2,0) → Accepted 且 pending_select_index Some(1)）与 navigator_keypad_moves_caret_and_notifies_update（input ni + KeyEvent(0xff96,0) → caret1 且 update_serial 增加）。无业务代码改动。
- 验证：全量 1050 passed / 0 failed / 17 ignored（新增 2 条），fmt/clippy 通过；合成差分 159 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 159 行不变。未提交 git。

## D-075 W2.5：Selector alternative_select_keys 排他 + ExpressEditor DirectCommit（2026-12-18）

- 背景：C++ Selector 在 select_keys 非空且非 ctrl 时只按该串定位下标（不匹配则 index -1），不再走数字分支；C++ Editor::ProcessKeyEvent 对未绑定可打印字符调 char_handler：ExpressEditor DirectCommit = ctx->Commit()+kRejected，FluidEditor AddToInput = PushInput+BeginEditing。Rust Selector 旧逻辑 alt_index.or_else(数字回退) 错选；ExpressEditor 无字符处理，未识别字符直接 Noop 留组合，不提交。
- 决定：Selector 分支改为 if-else：select_keys 非空且非 ctrl 仅查字符位置，否则 ASCII/KP 数字。ExpressEditor 在箭头绑定未命中后对 0x21..0x7e 无 ctrl/alt/super 字符：fluid→push_input+begin_editing Accepted；非 fluid 且 is_composing→request_commit_composition+Rejected。Context 增 has_pending_commit_composition；Engine 在 pending 时不发 unhandled 通知；Session pending commit 提交后若 accepted=false 补 notify_unhandled_key+on_unhandled_key 并返回 false，产生 commit,update,unhandled_key 顺序与 thru 记录。
- 影响/验证：新增 minimal_select_alt（alternative_select_keys asdf）与 select-alternative-keys-disable-digits（b,2）→2 不选词，DirectCommit 把，unhandled_key:2 记 thru，files 空；修复前 5 字段+files，修复后全字段 0 差；全量 160 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 160 行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-076 W2.5：`editor/char_handler` 配置与 ExpressEditor 字符处理器分派（2026-12-18）

- 背景：C++ Editor::LoadConfig 读 editor/char_handler 值 direct_commit/add_to_input/noop 覆盖默认 char_handler（express 默认 direct_commit、fluid 默认 add_to_input），未绑定可打印字符按该指针调用；Rust 之前仅按 fluid bool 固定分派且忽略配置，且 ensure_loaded 无 editor/bindings map 时提前返回。
- 决定：ExpressEditor 加 EditorCharHandler 枚举及字段，按配置覆盖；重排 ensure_loaded 使 char_handler 读取独立于 bindings map；process_key 未绑定可打印字符走 match handler：AddToInput push+begin Accepted，DirectCommit composing 时 request_commit_composition+Rejected，Noop 无动作。
- 影响/验证：新增 minimal_editor_char_noop 与 editor-char-handler-noop-keeps-composition（b,;）：Noop 下 ; 不提交组合，保持 input/preedit b、段 abc、菜单4候选，仅 unhandled_key:semicolon 与 thru `;`、files 空；修复前默认 DirectCommit 会提交 把，修复后全字段 0 差。全量 161 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 161 行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-077 W2.5：Recognizer GetMatch 起点与 confirmed 约束（2026-12-18）

- 背景：C++ RecognizerPatterns::GetMatch 从 confirmed position 开始取 active_input 做 boost regex_search；匹配 end 必须等于完整 input.length，且匹配起点 start 必须等于当前段终点 j=composition.GetCurrentEndPosition() 或等于某个既有 segment.start。Rust 旧代码对完整 input 用 Regex::find，仅要求 m.end()==input.len，未校验起点/confirmed，导致来自段中间的尾部子串匹配被误接受。
- 决定：Recognizer 计算 confirmed、active=input[confirmed..]、current_end 与 segment_starts；对每个 pattern Regex::find(active) 后要求 found.end()==active.len() 且 confirmed+found.start()==current_end 或 in segment_starts，再 push_input。
- 影响/验证：新增 minimal_recognizer_tail（late_match "i;"）与 recognizer-rejects-mid-token-match（n,i,;）：i; 从位置1匹配但当前段 end2/起点0不满足，Editor DirectCommit 提交 你、unhandled ; 经 thru；修复前旧实现误消费 ;，修复后全字段 0 差；全量 162 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 162 行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-078 W2.5：`fluid_editor` `AddToInput` 已选段 + raw 尾段菜单/preedit（2026-12-18）

- 背景：C++ FluidEditor 默认 char_handler AddToInput；组合 b（已选候选 把）时按未绑定 `;` 推入 input `b;` 并 BeginEditing，Composition 保留段 [0,1] abc（选中 把）+ [1,2] raw，Context 菜单为空，preedit 由 Composition 渲染为 `把;`。Rust push_input 后 Session::set_input 重新搬运引擎候选，得到旧整串 5 候选菜单与 preedit `把b;`。
- 决定：Session::set_input 从实际 Engine composition 判断「末段 tag raw 且段数>1 且前段存在 tag abc 的已选候选」时清空 context menu 并跳过 engine_links 搬运（影子路径因方案有 engine translators 不接管），保留 composition 段/已选候选用于 preedit/后续提交；fluid AddToInput 字符分派已在 D-076 实现。
- 影响/验证：新增 minimal_fluid 与 fluid-editor-adds-unbound-char（b,;）：input/preedit `b;`/`把;`、segments abc+raw 均 guess、context menu0、通知 update；修复前 menu.count/preedit 差异，修复后全字段 0 差；全量 163 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 163 行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-079 W2.5：fluid_editor 空格 Confirm 选中但不 auto_commit（2026-12-18）

- 背景：C++ FluidEditor 构造 Editor(ticket,false) 将 `_auto_commit=false`；空格绑定 Confirm→ctx->ConfirmCurrentSelection()||Commit，确认选中候选只经 OnSelect 走非 auto_commit 分支：段标 Confirmed + forward 空尾段 + select 通知，不提交不学习。Rust ExpressEditor Confirm 一直用 select_menu_candidate/pending_select_index，Session 按键路径总是提交，导致 fluid 空格错误提交 把 并写用户库。
- 决定：run_action(Confirm) 先判断 self.fluid && menu some：清 context 菜单后 request_confirm_selection() 返回 Accepted；Engine process_key_impl 收尾 take_pending_confirm_selection→confirm_current_selection(mark Selected→on_select sets Confirmed/forwards due auto false、notify_select、sync_composition)。ExpressEditor express 路径不变。
- 影响/验证：新增 fluid-editor-space-confirm（b,space）用例：input b、preedit 把、commit/history 空、segments abc confirmed + void、menu0、notifications [select]、files 空；修复前 9 字段差异+files，修复后全字段 0 差；全量 164 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 164 行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-080 W2.2/W2.5：ScriptTranslator effective_input 多段片段绝对偏移（2026-12-18）

- 背景：Engine::translate_segments 对每个待翻译段传 segment_input 切片，而 segmentation.input() 为 active 整串；Rust effective_input 旧条件 len(input)!=len(segmentation.input()) 直接返回 offset0，导致 fluid 确认首段后新脚本段候选坐标相对0、preedit 重复当前码。C++ 候选位置为整串绝对坐标。
- 决定：segmentation.is_empty→offset0；长度不同时，若 segmentation.input() 非空则查找 status<Guess 且 has_any_tag_in(tags) 的当前段返回 (input.to_string(),segment.start)，否则/未找到保持 offset0（兼容 table_sentence_test 用空 Segmentation 的直调）。translate_script_phrases 已按 offset 构造 PhraseCandidate start/end 与 GraphSyllabifier origin。
- 影响/验证：新增 fluid-editor-second-segment（b,space,n,i）：候选绝对 start1/end2 或 end3、preedit 把n/把ni，修复前10条字段差异，修复后全字段0差；全部既有 table_sentence 测试恢复通过。全量165 cases / 0未解释 / 37条已登记 / 0过期，golden165行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy通过。未提交 git。

## D-081 W2.5：fluid_editor Return CommitComposition 整串提交与 confirmed 候选学习（2026-12-18）

- 背景：C++ FluidEditor 默认 Return→CommitComposition：`ConfirmCurrentSelection() || Commit()` 后若 !HasMenu 则 ctx->Commit()；整串多段确认后直接提交，Memory/ScriptTranslator 对每个 Confirmed Phrase 学习。Rust CommitComposition 走 select_menu_candidate/pending select 只停在不提交状态，无历史与学习。
- 决定：ExpressEditor CommitComposition 在 fluid+context.menu some+当前段已有 selected candidate 时请求 confirm_selection 与 commit_composition；Engine pending confirm 内 OnSelect 确认末段发 select；Session pending commit composition 提交整串，在提交前捕获 status>=Confirmed 且 code Some 的已选候选逐段 learn_selected_entry，设置 last_commit_type 为末候选类型（无 confirmed 候选仍 punct）。为兼容 Session 阴影 API 路径（无 engine 段候选），fluid Confirm/CommitComposition 分支要求 back segment selected candidate 存在，否则走旧待选提交路径。
- 影响/验证：新增 fluid-editor-enter-commit（b,space,n,i,Return）→commit 把你、历史 phrase 把+phrase 你+raw ""、通知 select,commit,update、files ba 把 c1t1 + ni 你 c1t2；修复前10字段+files，修复后全字段0差；既有 API fluid_editor_return_commits_composition 回归已修复通过。全量166 cases / 0未解释 /37条已登记 /0过期，golden166行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy通过。未提交git。

## D-082 W2.5/W4.7：多段 confirmed 提交与 core_word_length: 2 差分覆盖（2026-12-18）

- 背景：D-081 实现 fluid_editor 整串提交时按 Confirmed 段顺序学习；需确认 C++ 在 core_word_length>0 下的多段整词提交/学习输出。新增 minimal_fluid_core（fluid_editor + translator/core_word_length:2）与 fluid-core-word-multi-confirmed（b,space,n,i,Return）。
- 结果：oracle/Rust 全字段0差：commit 把你、history phrase 把+phrase 你+raw ""、通知 select,commit,update，files 仅 ba \t把 c=1 d=1 t=1 与 ni \t你 c=1 d=1 t=2，无额外合并词条；确认该场景无需额外业务代码修改，保留夹具防回归。
- 验证：全量167 cases / 0未解释 /37条已登记 /0过期，golden167行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy通过。未提交git。

## D-083 W2.5：fluid_editor Ctrl+Return CommitRawInput 清理未确认段提交（2026-12-18）

- 背景：C++ Editor::CommitRawInput 调 ctx.ClearNonConfirmedComposition();ctx.Commit()。fluid Ctrl+Return 在 composition [confirmed 把,guess 你] 上移除 guess 段保留 confirmed，并提交整串剩余：commit 文本把ni、history phrase 把/raw ""/raw "ni"、仅 confirmed 学习、通知 commit,update。Rust 旧 CommitRawInput 与 CommitScriptText 合并为 request_commit(input,"raw")，提交 bni 单 raw 无学习。
- 决定：拆开 CommitRawInput：input 非空且 is_composing 时 clear_non_confirmed_composition() + request_commit_composition()；不组合时保持 request_commit raw。Engine.commit_composition 原逻辑自然生成 confirmed 把+空尾段 raw ""+input.len>end 尾 raw "ni"；Session pending commit 仅对 Confirmed 段学习 把。
- 影响/验证：新增 fluid-editor-ctrl-return-raw（b,space,n,i,Control+Return），修复前5字段+files，修复后全字段0差；新增 fluid-editor-backspace-after-confirm 覆盖用例0差；全量169 cases / 0未解释 /37条已登记 /0过期，golden169行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy通过。未提交git。

## D-084 W2.5：fluid_editor Shift+Return CommitScriptText 脚本文本上屏（2026-12-18）

- 背景：C++ Editor::CommitScriptText `engine_->sink()(ctx->GetScriptText()); ctx->Clear()`；fluid Shift+Return 在 composition [confirmed 把,guess 你] 上脚本文本为 把+ni=把ni，只直接上屏（记录 last commit 文本），不产生 commit 历史、不学习，通知仅 Clear 的 update。Rust 旧实现与 CommitRawInput 共用 request_commit(raw) 提交原始 bni 并写 history/notify commit。
- 决定：composition.rs 抽 pub fn script_text(&Segmentation, keep_selection)，Composition 方法委托；Context 添 pending_script_commit request/take；run_action(CommitScriptText) request_script_commit；Session 取 script_text(composition,true) 设 last_committed/last_commit_type，context.clear() 仅 update，返回 accepted；不触碰历史/文件/预测。
- 影响/验证：新增 fluid-editor-shift-return-script（b,space,n,i,Shift+Return）：commit 字段 把ni、history len0、notifications [update]、files {}；修复前3字段差异，修复后全字段0差；全量170 cases / 0未解释 /37条已登记 /0过期，golden170行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy通过。未提交git。

## D-085 W2.5：Editor CommitComment 空注释仍消费按键（2026-12-18）

- 背景：C++ Editor::CommitComment 若选中候选 comment 非空才 sink(comment)+Clear，但无论是否为空都返回 true（已处理）。Rust 旧实现 comment 为空直接 Noop，导致 fluid Ctrl+Shift+Return 无注释时落入 unhandled_key:Shift+Control+Return 通知。
- 决定：CommitComment 将空注释改为不执行提交但返回 Accepted；非空保持 request_commit(comment raw)/清输入/清菜单。
- 影响/验证：新增 fluid-editor-commit-comment（b,space,n,i,Control+Shift+Return）：最终 input bni、preedit 把ni、菜单 你 phrase comment空、commit/history 空、notifications []；修复前多 unhandled_key 通知，修复后全字段0差；全量171 cases / 0未解释 /37条已登记 /0过期，golden171行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy通过。未提交git。

## D-086 W2.5：Editor Escape CancelComposition 后 confirmed 前缀空尾段菜单/preedit（2026-12-18）

- 背景：C++ Editor::CancelComposition 优先 ClearPreviousSegment，否则 Clear；fluid 在 [confirmed 把,guess 你] 输入 bni 按 Escape 回退到 b，保留 confirmed 把并产生 [1,1] 空 guess 段，context 菜单为空、preedit 显示把并通知 update。Rust 段/输入已正确但 Session::set_input 重新搬运旧候选，菜单5、preedit 把b。
- 决定：Session::set_input 混合前缀判定尾段条件由仅 has_tag("raw") 扩为 `has_tag("raw") || start==end`，前段存在已选 abc 候选时清 context menu 并跳过 engine_links 搬运（raw 尾与空尾统一处理）。
- 影响/验证：新增 fluid-editor-escape-after-confirm（b,space,n,i,Escape）→input b、preedit 把、context menu0、segments confirmed abc [0,1]+空 guess [1,1]、通知 update；修复前 menu.count/preedit 字段差，修复后全字段0差；全量172 cases /0未解释 /37条已登记 /0过期，golden172行，check_golden rc=0；1050 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-087 W2.5：Editor Ctrl+BackSpace BackToPreviousSyllable 先 reset composition 再 reopen（2026-12-18）

- 背景：C++ BackToPreviousSyllable：ReopenPreviousSelection || ((pop_input_by_syllable||PopInput)&&ReopenPreviousSegment)。PopInput 的 update notifier 同步触发 Engine Compose：从旧 composition 弹出未确认尾段并 forward 空段；随后 ReopenPreviousSegment trim 空段，将 confirmed 段 Reopen 回 guess 并再 notify_update，故通知两次。Rust pop_input 仅标记 update，Engine compose 延后到处理器返回之后，而 reopen_previous_segment 在旧 composition 上 trim 失败，最终停在 confirmed+空段、单 update。
- 决定：BackToPreviousSyllable 在 popped 后先对 composition 手动 reset(current_input)（模拟同步 Compose 的 reset/forward），再 reopen_previous_segment()；更新不提前发通知，保持 pop 的一次+reopen 的第二次 update。
- 影响/验证：新增 fluid-editor-ctrl-backspace-syllable（b,space,n,i,Control+BackSpace）→最终单段 abc [0,1] guess、menu5、preedit b、notifications [update,update]；修复前5字段差异，修复后全字段0差；全量173 cases / 0未解释 /37条已登记 /0过期，golden173行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy通过。未提交git。

## D-088 W2.5：Editor Ctrl+Delete DeleteCandidate（XK_DELETE 修正 + 撤词不移除当前菜单，2026-12-18）

- 背景：Rust XK_DELETE 常量误为 0xff9f（KP_Delete），默认 editor bindings Control+Delete 不匹配正常 Delete 0xffff，按键落入 unhandled；另 EditorAction DeleteCandidate 同步 Context.delete_current_selection 只发 delete 且不触发用户库 c=-1；若直接调用 Session::delete_candidate 又会移除菜单候选，而 C++ Ctrl+Delete 只标记用户库 c=-1 并发 update/delete，不移除当前菜单显示。
- 决定：XK_DELETE 改为 0xffff；DeleteCandidate 请求 Context pending_delete_candidate；Session 处理该 pending：从 context.menu 取高亮候选，先 notify_update，再按 code/text 写用户库 update_entry(-1)+persist（排除 prediction/sentence），notify_delete+run_lua_delete，不 remove_candidate；单元测试改用 0xffff 并断言 pending 标记。
- 影响/验证：新增 fluid-editor-control-delete-candidate（b,Control+Delete）：菜单仍5候选、notifications [update,delete]、files ba 把 c=-1 d=0 t=1；修复后全字段0差；全量174 cases / 0未解释 /37条已登记 /0过期，golden174行，check_golden rc=0；1050 passed / 0 failed / 17 ignored，fmt/clippy通过。未提交git。

## D-089 W2.5：Editor DeleteChar 无字符可删仍 Accepted（2026-12-18）

- 背景：C++ Editor::DeleteChar 调 ctx->DeleteInput(); return true；无字符可删时 DeleteInput false 内部不通知但按键已处理，不会落入 unhandled。Rust DeleteChar 失败返回 Noop，按 Delete 在末尾发出 unhandled_key:Delete；此前 t9-delete 的 notifications ledger 登记中多余 unhandled_key:Delete 即此原因。
- 决定：DeleteChar 无论 delete_input 结果均 Accepted；正常删除仍由 delete_input 发 update。
- 影响/验证：新增 fluid-editor-delete-at-end（b,Delete）修复后全字段0差；旧 W7.9 t9-delete-2-notifications 成为 stale 并从 ledger 删除（37→36，W7.9余1条）。全量175 cases /0未解释 /36条已登记 /0过期，golden175行，check_golden rc=0；1050 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-090 W2.2：ScriptTranslator enable_correction 探测（未落地，2026-12-18）

- 探测：临时接入已有 algo::NearSearchCorrector；oracle translator/enable_correction=true 时输入 n 仅正常 你/你好/诺，输入 no 为 诺(no)+你(ni 纠错, quality 1.0000000100000006)。Rust 简化 corrector 把 n 的邻键 b/m 也注入图，n 错产 5 候选。因现有 algo corrector 单测固定当前简化行为，本轮不冒险重写；撤回 ScriptTranslator 字段/接线、临时 schema 与 case，工作区恢复上一轮结果。
- 验证：重生成干净 fixtures 后差分 175 cases /0未解释 /36条已登记 /0过期，golden175 cmp=0；待后续按 C++ ToleranceSearch 实现 corrector 与 max_corrections=4/path is_correction 语义再回归。

## D-091 W2.2：ScriptTranslator enable_correction 落地与 corrector 单字符邻键门控（2026-12-18）

- 背景：D-090 探测发现 Rust NearSearchCorrector 在单字符 n 上展开键盘邻键 b/m，经 Prism 单字母缩写扩展成 ba 等音节，导致 enable_correction 时 n 错产 把/百度等；C++ oracle n 只有正常候选，no 同时有正常 诺(no) 与纠错 你(ni, quality 1.0000000100000006)。C++ NearSearch 纠错需要真实音节多字符容差，不应作用于单字符缩写前缀。
- 决定：修正 corrector.rs search：键盘邻键替换循环由 `if len >= 2` 包裹（保留原样完整匹配插入、len>=2 转置）；ScriptTranslator 新增 enable_correction bool 默认 false 读 namespace 配置，translate 开启时 enable_correction(NearSearchCorrector::new())。
- 验证：新增 minimal_script_correction 与 script-correction-near-neighbor-o（n,o）；Rust 与 oracle 全字段0差（n 三候选正常，no 两候选 诺/你 + 正确 quality/preedit）；既有 algo corrector 单测与全量1050 passed / 0 failed / 17 ignored；合成差分176 cases / 0未解释 /36条已登记 /0过期，golden176行，check_golden rc=0；fmt/clippy通过。未提交git。

## D-092 W2.2：ScriptTranslator 近邻纠错多位置组合枚举（2026-12-18）

- 背景：D-091 后单处替换纠错已对齐，但输入 bo 时 C++ oracle 输出 2候选：你(ni，两处替换 b→n、o→i) quality1.0000000100000006 与 诺(no，一处替换 b→n) quality1.0000000080000002。Rust 旧 search 每个前缀只对每个位置单独替换一次，遗漏组合替换 ni→你，且排序/数量差。
- 决定：corrector.rs 增递归 collect_variants(prefix, position, distance, max_distance=5, variant,...)：每个位置选原字符（distance不变）或 keyboard_neighbors 替换（distance+1，仅distance<5），叶节点 distance>0 且 prism exact match 时记录；原样 prefix 与相邻转置保留。
- 影响/验证：新增 script-correction-first-letter-neighbor（minimal_script_correction b,o）→你+诺 两候选及各自 quality/preedit 与 oracle 全字段一致；修复前2字段差，修复后0差；既有 corrector 单测与全量1050 passed /0 failed /17 ignored，fmt/clippy通过；合成差分177 cases /0未解释 /36条已登记 /0过期，golden177行，check_golden rc=0。未提交git。

## D-093 W2.2：近邻纠错多位置组合单测固化（2026-12-18）

- 背景：D-092 递归 collect_variants 支持多位置邻键替换，需锁定 algo 层行为避免回归为单处替换。
- 决定：algo/tests/corrector_test.rs 新增 case_near_multi_position_substitute：build_prism(["ni","no"])，build("bo") 后 spellings=edge[0][2] 同时含 ids["no"] 与 ids["ni"] 且均 is_correction。无业务代码改动。
- 验证：全量1051 passed /0 failed /17 ignored（新增1条），fmt/clippy通过；合成差分177 cases /0未解释 /36条已登记 /0过期，golden177行 cmp=0。未提交git。

## D-094 W2.5：Recognizer use_space: true 空格消费差分覆盖（2026-12-18）

- 背景：D-071 仅验证未开 use_space 时空格不参与 pattern 匹配；需确认开启后可消费空格并注入 space_pair tag。
- 结果：新增 minimal_recognizer_space_on（recognizer/use_space:true + patterns space_pair "^n $"）与 recognizer-space-consumed-with-use-space（n,space）：oracle/Rust input/preedit `n `、段 [0,2] tags [abc,space_pair] guess、菜单 你/你好/诺、通知 update 全字段0差；无需业务代码修改。
- 验证：全量178 cases /0未解释 /36条已登记 /0过期，golden178行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-095 W2.5：Navigator KP_Right/KP_Down 到末尾回绕 GoHome（2026-12-18）

- 背景：C++ Navigator horizontal KP_Right / vertical KP_Down 绑定 RightByChar：BeginMove; MoveRight(ctx) || GoHome(ctx)，光标在末尾时循环回到开头并发 update。Rust 旧分支只在 Some(next) 时移动，末尾什么都不做，caret 留在2且无 update。
- 决定：0xff98|0xff99 分支增加 else if caret>0：begin_editing + set_caret_pos(0) + notify_update（不清 context 菜单，Engine 于 caret0 confirmed 位置重组整串保留候选）；有 next 时仍 clear_menu+set caret+notify。
- 验证：新增 navigator-keypad-right-wraps（n,i,KP_Right）：input ni、caret0、preedit ni、菜单 你 phrase、通知 update；修复前2字段差，修复后全字段0差；全量179 cases /0未解释 /36条已登记 /0过期，golden179行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-096 W2.5：Navigator KP_Left/KP_Up 到开头回绕到末尾（2026-12-18）

- 背景：C++ Navigator LeftByChar = BeginMove; MoveLeft(ctx)||GoToEnd(ctx)；KP_Home 将 caret 置0 后再按 KP_Left 应回绕到输入末尾并发 update。Rust 旧分支在 caret0 无 previous 时什么都不做，caret停0且无 update。
- 决定：0xff96|0xff97 分支增加 else if caret==0 && !input.is_empty()：begin_editing + set_caret_pos(input.len()) + notify_update，不清 context 菜单（保持你候选显示）；有 previous 时仍清菜单/左移/notify。
- 验证：新增 navigator-keypad-left-wraps（n,i,KP_Home,KP_Left）：最终 caret2、input/preedit ni、菜单你、通知 update；修复前2字段差，修复后全字段0差；全量180 cases /0未解释 /36条已登记 /0过期，golden180行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-097 W2.5：ExpressEditor Home + Delete 中间删字符差分覆盖（2026-12-18）

- 背景：D-088/D-089 修正 XK_DELETE=0xffff 与 DeleteChar 恒 Accepted 后，需覆盖正常可删除位置的 caret 编辑与通知口径。
- 结果：新增 editor-home-delete-char（minimal n,i,Home,Delete）：Home 后 caret0/input ni/菜单你/update；Delete 后 input i/preedit i/caret0/菜单空/update；oracle/Rust 全字段0差，无需业务代码修改。
- 验证：全量181 cases /0未解释 /36条已登记 /0过期，golden181行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-098 W2.5：Navigator Ctrl+Left/Ctrl+Right 音节移动后 notify_update（2026-12-18）

- 背景：C++ Navigator Ctrl+Left/Right 按音节移动光标（BeginMove+Move/Jump/SetCaretPos）会触发 update；Rust Navigator ctrl 分支 set_caret_pos 后未通知，Control+Left 输入 nihao 时 caret 已到0但 notifications 空，oracle 为 [update]。
- 决定：Navigator ctrl left/right 在 set_caret_pos(target) 后调用 notify_update()；ExpressEditor 的 ctrl 左右分支同步补 notify。普通无 ctrl 左右仍只高亮候选。
- 验证：新增 editor-control-left-syllable（minimal n,i,h,a,o,Control+Left）：caret0/preedit nihao/段[0,5]/菜单你好,你/通知 update；修复前1字段差，修复后全字段0差；全量182 cases /0未解释 /36条已登记 /0过期，golden182行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-099 W2.5：Editor CommitComment 非空注释 sink+Clear 不写历史（2026-12-18）

- 背景：C++ Editor::CommitComment 有选中候选且 comment 非空时 engine_->sink()(comment);ctx->Clear()，只直接上屏注释并清组合，通知仅 update 的 Clear，不产生 commit 通知/历史/学习。Rust 旧非空分支 request_commit(comment,"raw")+set_input("")+clear_menu，写 raw 历史并发 commit 通知。
- 决定：Context 加 pending_sink_text；run_action CommitComment 非空只 request_sink_text(comment)；Session 在按键后取 sink text，记录 last_committed/last_commit_type raw，context.clear() 只 update，不推历史/不 notify commit/不学习；空注释维持 D-085 accepted 无操作。
- 验证：新增 minimal_fluid_hints（fluid+spelling_hints:1+always_show_comments:true）与 fluid-editor-commit-comment-text（b,space,n,i,Control+Shift+Return）：commit字段 ni、history空、通知[update]、files空；修复前2字段差，修复后全字段0差；全量183 cases /0未解释 /36条已登记 /0过期，golden183行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-100 W2.5：Navigator Ctrl+Left/Ctrl+Right 无位移不发 update（2026-12-18）

- 背景：D-098 给 Navigator ctrl 左右分支直接 notify_update，导致光标已在末尾按 Control+Right（nihao）时 Rust 发 update，而 oracle 通知为空；C++ 仅实际移动音节时通知。
- 决定：ctrl 分支先比较 target 与 caret，只有 target != caret 才 begin_editing/set_caret_pos/notify_update；无位移仅 Accepted。ExpressEditor 的 ctrl 分支原本也是移动到不同位置才 notify。
- 验证：新增 editor-control-right-syllable（n,i,h,a,o,Control+Right）→caret5/preedit nihao/menu 你好,你/notifications []; 修复前1字段差，修复后全字段0差；既有 editor-control-left-syllable 仍通过；全量184 cases /0未解释 /36条已登记 /0过期，golden184行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-101 W2.5：Navigator Ctrl+Left 已在开头无位移不发 update 覆盖（2026-12-18）

- 背景：D-100 仅覆盖右边界 Ctrl+Right；需确认 caret0 时 Ctrl+Left 同样不通知。
- 结果：新增 editor-control-left-at-start（minimal n,i,KP_Home,Control+Left）→caret0、input/preedit ni、菜单你 phrase、notifications []；oracle/Rust 全字段0差，无需业务代码修改。
- 验证：全量185 cases /0未解释 /36条已登记 /0过期，golden185行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-102 W2.5：Navigator Ctrl+Right 从开头实际移动音节并发 update 覆盖（2026-12-18）

- 背景：D-100 仅覆盖末尾 no-op 与 D-101 起始 Ctrl+Left no-op；需覆盖 Ctrl+Right 从 caret0 实际移动到下一音节边界并通知。
- 结果：新增 editor-control-right-syllable-step（minimal n,i,h,a,o,KP_Home,Control+Right）→最终 caret5、input/preedit nihao、段 [0,5] guess、菜单 你好/你、通知 update；oracle/Rust 全字段0差，无需业务代码修改。
- 验证：全量186 cases /0未解释 /36条已登记 /0过期，golden186行，check_golden rc=0；1051 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-103 W2.2：NearSearchCorrector 完整键盘邻键表与数字键容差单测（2026-12-18）

- 背景：C++ keyboard_map 覆盖数字1..0与 - = [ ] \ ; ' , . / 等邻键；Rust corrector 仅 a-z，数字/标点 T9 或符号输入无容差替换。
- 决定：补齐 keyboard_neighbors 全部 C++ 映射，保留字母映射；algo/tests/corrector_test 新增 case_near_digit_keyboard_neighbor（prism 1i/2i, input 1i edge0->2 contains is_correction 2i）。
- 验证：全量1052 passed /0 failed /17 ignored（新增1条），fmt/clippy通过；合成差分186 cases /0未解释 /36条已登记 /0过期，golden186行 cmp=0。未提交git。

## D-104 W2.5：fluid_editor char_handler direct_commit 覆盖默认 AddToInput（2026-12-18）

- 背景：D-076 实现 editor/char_handler 配置覆盖；fluid 默认 char_handler 为 AddToInput，需验证显式 direct_commit 时未绑定可打印字符按 DirectCommit 提交组合而非追加输入。
- 结果：新增 minimal_fluid_direct_char（fluid_editor + editor.char_handler: direct_commit）与 fluid-editor-direct-char-override（b,`;`）：未绑定 ; 提交 phrase 把，history phrase 把+thru ;，通知 commit,update,unhandled_key:semicolon，files空；oracle/Rust 全字段0差，无需业务代码修改。
- 验证：全量187 cases /0未解释 /36条已登记 /0过期，golden187行，check_golden rc=0；1052 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-105 W2.5：fluid_editor F5 toggle_selection 选中但不 auto_commit（2026-12-18）

- 背景：C++ Editor::ToggleSelection = ReopenPreviousSegment() || ConfirmCurrentSelection()。FluidEditor auto_commit=false 时 ConfirmCurrentSelection 选择当前高亮候选并标 Confirmed/forward 空尾段/notify_select，不提交不学习。Rust ToggleSelection 总是 select_menu_candidate，Session 按键选词路径直接提交 把并学习。
- 决定：ToggleSelection 在 !ReopenPreviousSegment 后，若 fluid && context.menu().is_some() && composition.back selected candidate exists，则 clear_menu + request_confirm_selection；Express/无段候选阴影路径保持 select_menu_candidate。需用非 key_binder 抢占的 F5 自定义绑定验证（此前 Tab 测试被 key_binder send Right 干扰，不作为依据）。
- 验证：新增 minimal_fluid_toggle_f5（editor.bindings F5 toggle_selection）与 fluid-editor-toggle-selection-f5（b,F5）→input b/preedit 把/commit空/history空/segments abc confirmed+void/menu[]/notifications[select]/files{}；修复前9字段+files，修复后全字段0差；全量188 cases /0未解释 /36条已登记 /0过期，golden188行，check_golden rc=0；1052 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-106 W2.5：ExpressEditor F5 toggle_selection 自动提交对照覆盖（2026-12-18）

- 背景：D-105 修复 fluid toggle_selection 不自动提交；需验证 express_editor 同样绑定下 auto_commit=true 应提交并学习当前选中候选。
- 结果：新增 minimal_express_toggle_f5（editor.bindings F5 toggle_selection）与 express-editor-toggle-selection-f5（b,F5）：commit 把、history phrase 把、通知 commit,update,select、files ba 把 c=1 d=1 t=1；oracle/Rust 全字段0差，无需业务代码修改。
- 验证：全量189 cases /0未解释 /36条已登记 /0过期，golden189行，check_golden rc=0；1052 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-107 W2.5：ExpressEditor F5 commit_raw_input 对照覆盖（2026-12-18）

- 背景：D-083 实现 fluid Ctrl+Return CommitRawInput 清除未确认段；需覆盖 express 自定义 commit_raw_input 在单段 guess 组合 b 下的行为。
- 结果：新增 minimal_express_raw_f5（F5 commit_raw_input）与 express-editor-commit-raw-f5（b,F5）：最终 input/preedit 空、commit b、history 单 raw b、菜单空、通知 commit,update、files空；oracle/Rust 全字段0差，无需业务代码修改。
- 验证：全量190 cases /0未解释 /36条已登记 /0过期，golden190行，check_golden rc=0；1052 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-108 W2.5：ExpressEditor F5 commit_script_text 对照覆盖（2026-12-18）

- 背景：D-084 为 fluid Shift+Return CommitScriptText 实现 script_text sink/clear；需覆盖 express 自定义 commit_script_text 对单段 guess 的 preedit 文本上屏。
- 结果：新增 minimal_express_script_f5（F5 commit_script_text）与 express-editor-commit-script-f5（b,F5）：commit字段 b、input/preedit空、history空、通知[update]、files空；oracle/Rust 全字段0差，无需业务代码修改。
- 验证：全量191 cases /0未解释 /36条已登记 /0过期，golden191行，check_golden rc=0；1052 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-109 W2.6/W2.8：OpenCC 官方 MARISA ocd2 读取、词级多形式与 simplifier 过滤顺序（2026-12-19）

- 背景：ferrous-opencc 只提供整串 convert 且不读官方 OPENCC_MARISA_0.2.5 ocd2；t2s 因内置数据相同未暴露，s2t 多值词典（发→發/髮、后→後/后）Rust 仅出单形式，且 Session 在 simplifier 展开后再次套 UniquifiedTranslation 把不同繁体原文简体化后的同形候选误合并（menu.count 2→1）。
- 决定：新增 gears/src/opencc_dict.rs 最小读取层（rsmarisa 读 MARISA trie，解析 OpenCC SerializedValues，支持 group short_circuit/union、Match/MatchPrefix、ConvertWord、ConvertText），Opencc::from_file 对 JSON 配置优先使用；attach_simplifier 优先 data_dir/opencc；Session set_input 仅在 shadow_path 或无启用 simplifier 时做最终 uniquifier。夹具加入官方 s2t 配置及 ocd2 资产、simp 词典并建立 16 个 simplifier 差分用例。
- 验证：217 cases / 0 未解释 / 36 条已登记 / 0 过期，golden 217 行，check_golden rc=0；全量 1061 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-110 W2.2：纠错候选上限 4 差分探针（2026-12-19）

- 新增 corr_many 词典与 minimal_script_correction_many（enable_correction + page_size10）；输入 bo：oracle/Rust 菜单均 波(normal)+诺/你/比/窝 4 个纠错候选，微/哦不出现；输入 vi：微+波/比/窝 0 差。确认当前 Script 候选路径在上限观测形状上与 C++ 一致，无需业务代码改动；保留夹具防回归。
- 验证：全量217 cases /0未解释 /36条已登记 /0过期，golden217行，check_golden rc=0；1061 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-111 W2.4：Table 用户词典短语并入 Poet 造句词图（2026-12-19）

- 背景：C++ TableTranslator::MakeSentence 从 user_dict、encoder、主 dict 依次填充 WordGraph 的 start→end 桶（user 优先，桶满 max_homographs 后 dict 不再填），Poet 基于含用户词的图造句。Rust 原 make_table_sentence 只调用主 dictionary 构造 Poet 词图，用户词只出现在生成后的 prefix_entry_candidates。
- 决定：新增 table_word_graph，对音节图可达顶点执行 user_dict.lookup_phrases（非预测、enable_user_dict/disable pattern 门控、charset filter），转 PhraseEntry 后先填桶，再以剩余 max_homographs 追加主词典条目；make_table_sentence 使用该图调用 Poet（LeftAssociate）并沿用 sentence_candidate_from_poet。
- 验证：新增 table_sentence_test::user_phrase_participates_in_table_sentence_graph（系统句 你好吗 → 注入用户词 泥好 后 泥好吗），原有4条通过；全量1062 passed /0 failed /17 ignored，fmt/clippy通过；合成差分217 cases /0未解释 /36条已登记 /0过期，golden217行 cmp=0。未提交git。

## D-112 W2.8：OpenCC RandomConvertText 逐前缀独立随机（2026-12-19）

- 背景：旧 Opencc::random_convert 只从 convert_word 最终 forms 随机选；官方链多前缀转换（发后→發/髮 × 後/后）无法产生各位置独立组合，偏离 C++ RandomConvertText 对每个 MatchPrefix 的 rand()%NumValues。
- 决定：DictNode::convert_text_with 接收 pick(form_count)；OpenccChain::random_convert_text 沿每个前缀匹配点独立调用 pick 选值；Opencc::random_convert_text_with_seed 用 xorshift64 可复现驱动，生产 Converter::random_convert 以时间 seed 调用，非 MARISA 文本/内置路径保持旧 forms 逻辑。
- 验证：新增 opencc_random_test（s2t 发后，64 seeds 输出均在四种合法组合且覆盖>1种）；全量1063 passed /0 failed /17 ignored，fmt/clippy通过；合成差分217 cases /0未解释 /36条已登记 /0过期，golden217行 cmp=0。未提交git。

## D-113 W2.2/W2.7：纠错上限 4 真正限流与 Switcher page_down_cycle/懒菜单（2026-12-19）

- 背景：D-110 仅在 page 快照下未暴露上限；oracle-diff 对活跃 .default Switcher 改采 raw menu 后，script-correction-limit-four 显示 C++ 5 / Rust 7（Rust ScriptTranslator 无 max_corrections 跳过）。Switcher NextPage 未读 menu/page_down_cycle，也未 Prepare 下一页；Rust Switcher 菜单一次暴露全部 candidate_count，与 C++ Menu 懒 Prepare 5→10 不同。
- 决定：ScriptTranslator 逐候选用 graph path props.is_correction 判纠错并在第5个起 continue。SwitcherSettings 增 page_down_cycle；NextPage 先 menu.prepare(page_start+page_size)，末页 cycle=true 回卷0并打 paging；Context Switcher menu 改 FifoTranslation 并在 refresh 后 prepare(page_size)。oracle-diff 仅对 status.schema_id==".default" 读 raw active menu（其他保持 page 快照）。
- 验证：新增 switcher-page-down-cycle（F4,Page_Down raw count 5→10、selected_index0、paging）与 near_correction_limited_to_four_candidates；全量220 cases /0未解释 /36条已登记 /0过期，golden218行，check_golden rc=0；1064 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-114 W2.7：Switcher .default 初始方案恢复（CreateSchema）（2026-12-19）

- 背景：C++ Switcher::CreateSchema 在引擎 schema 为 `.default` 时按 user_config var/previously_selected_schema（非 fix_schema_list_order 且仍在 schema_list）或首项选择实际方案；Rust switch_schema 原仅接受显式方案 id，`.default` 无 schema 文件直接切成默认空方案。
- 决定：UserConfig 增 get_string；Session::create_default_schema_id 依 settings.fix_schema_list_order、user_config previous 与 bind 时已按 case 过滤的 switcher_schema_entries 解析；deploy::switch_schema 检测 `.default` 递归切到解析方案。会话创建仍由调用方显式切或传 `.default`（不改变既有 create_session 测试语义）。
- 验证：新增 w2_7_switcher_test::default_schema_restores_previous_or_schema_list_first（alt→alt；fix_order→minimal）；全量1065 passed /0 failed /17 ignored，fmt/clippy通过；合成差分220 cases /0未解释 /36条已登记 /0过期，golden218行 cmp=0。未提交git。

## D-115 W2.7：Switcher alternative_select_keys 自定义选词键（2026-12-19）

- 背景：Switcher 内部使用默认 Selector 键位；C++ Selector 当 menu/alternative_select_keys 非空且非 ctrl 时只按该串字符查下标，否则才 1..9/0 数字。Rust Switcher 之前仅支持数字/KP 数字。
- 决定：SwitcherSettings 读 menu/alternative_select_keys；switcher_selector_key 非空且非 ctrl、可打印 keycode 时查字符位置作为选词下标（无匹配返回 false，不回退数字），空时保留 (digit+9)%10 映射含 KP_0..9。
- 验证：新增 w2_7_switcher_test::switcher_alternative_select_keys_replace_digits（asdf 下数字2无效保持 .default，f=位置3选中 third）；全量1066 passed /0 failed /17 ignored，fmt/clippy通过；合成差分220 cases /0未解释 /36条已登记 /0过期，golden218行 cmp=0。未提交git。

## D-116 W2.8：OpenCC normalization 归一化阶段（2026-12-19）

- 背景：OpenCC JSON 的 normalization 数组在 C++ ConfigBasedConverter 中先于主 conversion_chain 执行（如 t2s 兼容表意文字 U+F900→豈→岂）；librime Opencc::ConvertWord/RandomConvertText 直接取 GetConversionChain() 不含 normalization。Rust 自研 OpenccChain 原忽略 normalization。
- 决定：OpenccChain 增 normalization: Vec<DictNode>，from_file 解析顶层 normalization，convert_text 先 normalization 后主链；convert_word 与 random_convert_text 仅主链。
- 验证：新增 opencc_normalization_test（官方 t2s：\u{F900}\u{FA0C}→岂兀）；全量1067 passed /0 failed /17 ignored，fmt/clippy通过；合成差分220 cases /0未解释 /36条已登记 /0过期，golden218行 cmp=0。未提交git。

## D-117 W2.8：OpenCC normalization 差分夹具验证（2026-12-19）

- 背景：D-116 为 normalization 仅做 Rust 单测；需 oracle 差分确认 C++ ConvertText 对兼容表意字先归一化再转简体。
- 结果：新增 compat.dict.yaml（豈 kao、兀 wu）、minimal_simplifier_compat 与 simplifier-normalization-compat-kao/wu；oracle/Rust 全字段0差（岂/兀 simplified + 原字注释〔豈〕/〔兀〕）。
- 验证：220 cases /0未解释 /36条已登记 /0过期，golden220行，check_golden rc=0；1067 passed /0 failed /17 ignored，fmt/clippy通过。未提交git。

## D-118 W2.4：Table UnityTableEncoder 派生词进入 Poet 词图（2026-12-19）

- 背景：C++ TableTranslator::MakeSentence 在 user_dict 后、dict 前，若 encoder_ loaded 则对 homographs 为空的桶通过 UnityTableEncoder::LookupPhrases（key 前缀 \x7fenc\x1f）填充规则编码派生用户词；Rust table_word_graph 仅查普通用户短语与主词典，忽略 Session learning 写入的 \x7fenc\x1f 条目。
- 决定：UserDictionary 增 lookup_encoded_phrases 通过 lookup_phrases_with_key_prefix 复用 DFS；ScriptTranslator 增 enable_encoder 配置；table_word_graph 在普通用户短语之后对 enable_encoder 且对应桶空时查 encoded phrases 并填桶，主词典续填余量。
- 验证：新增 encoded_user_phrase_participates_in_table_sentence_graph（仅 encoded key 泥好，nihaoma 首选 泥好吗）；全量1068 passed /0 failed /17 ignored，fmt/clippy通过；合成差分220 cases /0未解释 /36条已登记 /0过期，golden220行 cmp=0。未提交git。

## D-119 W4.4：correction 侧信道双门控 + TapsFor 对齐（2026-12-19）

- 背景：账本 W4.4 5 条（`correction-typo`/`correction-typo-space`，schema `minimal_correction`，keys n,i[,space]，taps n@(0,0)/i@(0.885,0)）。根因两端各半：C++ oracle `run_case` 只调 `correction_set_taps`、从不调 `correction_set_enabled`（真机仅 JNI `nativeSetEnabled` 调）→ `CorrectionPriors::enabled()` 恒 false，C++ 恒 priors-off（menu.count=0、space 提交 raw `ni`）；Rust 只有 schema `correction/enable` 一道门且 `Session::set_correction_enabled` 覆盖 `config.enable`，schema 门与宿主门混一 → Rust 出纠错候选 诺。实证两端词典权重域一致（你 lang=4.605=ln(100)，C++ 编译器同存 log(weight)、Peek 减 kS），手算 C++ enable=1 得 gain=4.738 ≥ margin 2.0（`patch_version` 未设走默认调参）同样命中 诺，即新 golden 与 Rust 现行为一致。correction 候选为 SimpleCandidate 非 Phrase 且方案无 Memory，不学习，files 保持 `{}`。
- 决定：Rust `CorrectionTranslator` 增 `priors_enabled` 字段（默认 false），`set_enabled` 只设该 flag 不再覆盖 `config.enable`，translate 门控 `config.enable && priors_enabled` 对齐 C++ 双层门控；taps 进分前经新增 `scoring::align_taps`（移植 `CorrectionPriors::TapsFor`：取尾部 `code.len()` 个、逐位置字母比对、不一致标 `has_offset=false`、`matched*2 < n` 或长度不足返回 None）。oracle harness 两端补 enable：`oracle.cpp` taps 非空时 `correction_set_enabled(1)`，`oracle-diff` `set_correction_taps` 后 `set_correction_enabled(sid, true)`——对齐真机 JNI 的 taps+enable 同发路径，而非改业务默认。
- 验证：C++ 重跑 220 例，新 trace 仅 correction-typo/-space 两行变化（menu.count 0→1、候选 诺/纠错/correction、commit `ni`→`诺`、history raw→correction），其余 218 行不变；golden 220 行重生成；账本 36→31 条（W4.4 清零）；`check_golden.sh` 220 cases / 0 未解释 / 31 条已登记 / 0 过期；新增 `align_taps` 单测 2 条与 `correction_requires_host_side_channel_enabled` 回归 1 条，既有 6 处 taps 测试补 enable；全量 1071 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-120 W2.5/W7.3：Navigator 普通 Left/Right 光标导航 + context 菜单镜像重建（2026-12-19）

- 背景：账本 `t9-nav-left` 8 条（keys 6,4,Left，schema `minimal_t9`）全在 step 2。C++：Selector 的 stacked 键位表不绑 Left/Right（`KeyBindingProcessor` 无绑定即 kNoop，不经 Prev/NextCandidate）→ `Navigator::Rewind` → `MoveLeft` → `set_caret_pos(1)` → update_notifier → `OnContextUpdate`→`Compose`（active_input=`input[0..caret]`="6"，段 0..2→0..1，T9 菜单重译 5 候选）→ `RimeGetContext` 直接读末段段菜单（C++ Context 无菜单成员，`HasMenu` 即末段菜单非空）。Rust：Navigator 把带菜单的 Left/Right 当高亮移动（linear 行为，saturating 无变化吞键）、无菜单时无 caret 分支 → Left 完全无效。
- 决定：① Rust Navigator 普通 Left/Right（非 Ctrl/KP、`!_vertical`）按 C++ Rewind/Forward 落地——`begin_editing` + 多段且 caret 落顶点时 spans 跳转（`navigator_jump_left/right` 移植 `JumpLeft/JumpRight` loop 分支，含 `SkipDelimiterBackward/Forward` 与 `speller/delimiter`）否则 MoveLeft/MoveRight 逐字符，恒消费按键、caret 移动才 `notify_update`；高亮分支仅 linear 布局保留（`_linear`/`_horizontal` 选项，C++ Selector linear 键位 Prev/NextCandidate 语义：caret 在末尾才高亮、Next 越尾吞键、Prev 首候选回还 Navigator、打 `paging` 标签）。② 镜像重建：C++ `RimeGetContext` 读末段段菜单，Rust `get_context`/`preedit_text` 读会话 context 菜单镜像（W1.7 管线叠用户词/句候选/lua 懒过滤），Session 输入不变分支在镜像为空时照旧重建，重组时另需 `last_key_recomposed`（Engine 新标志）+ `last_compose_retranslated`（`translate_segments` 新翻译段时置位）+ `segment_menu_diverges`（逐位 text/comment/preedit 比较）——保留段的懒链可能已被管线掏空（回归 `editor-control-right-syllable-step`：段菜单余 1 条，照搬把正确的 2 条镜像写坏），内容相同则跳过（回归 `binder-paging-after`：选项刷新重译后内容一致，重建引发高亮钳位多发 update）。
- 验证：`t9-nav-left` 探针 8→0 差；全量 220 例 C++ 重跑 trace 与 golden 逐字节一致（仅 Rust 改动，golden 不变）；两条回归探针清零；账本 31→23 条（W7.3 5 / W7.6 2 / W7.9 1 清零，余 W3.7 Lua 23）；`check_golden.sh` 220 cases / 0 未解释 / 23 条已登记 / 0 过期；Navigator 单测新增 2 条（stacked 逐字符+边界不动不通知、多段顶点跳转+迴转），既有高亮单测改显式设 `_linear`；全量 1073 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。


## D-121 W2.6：contextual_translation 引擎/影子双路径 + 多段 fluid 上下文（2026-12-19）

- 背景：C++ `ContextualTranslation::Replenish` 以 `cache_.size() + queue.size() < 32` 判断（`cache_` 随 `Next()` pop 递减，故 32 条后仍逐批补充），Rust 用整个 `cache.len()` 计入导致大页方案 32 后停止；影子路径 `rerank.rs` 未区分组类型、未把 grammar 查询加到原权重、`is_rear` 用整串长度；引擎 `ScriptTranslator::translate_in` 的 preceding 取首个匹配段且从已空的 `context.composition()` 取文本，多段 fluid（已确认前缀 + 待翻译段）下 preceding 恒空、句候选未做 `Offset(start_)`、`has_reliable_phrase` 按 `start == 0` 判定误造句。
- 决定：`ContextualTranslation::replenish` 改计未消费缓存（`cache.len().saturating_sub(cache_pos) + queue.len()`）；`rerank_contextual` 增加 `input_len` 参数并按 C++ 五类型分组门、`weight + grammar.query(preceding, text, is_rear)` 重排（Phrase 原地写回权重，非组直通，preceding 取提交历史末条）；`translate_in` 定位当前未翻译段（`status < Guess`）并从传入的工作 `segmentation.get_text_before(start)` 取前缀、`ContextualWeighted` 传段输入切片；Script 句候选补 `offset(offset)`、可靠整句判定改 `start == offset`。`oracle-diff` 普通会话菜单采集对齐 C++ `RimeGetContext`：先按 schema `menu/page_size` 预取，再 `CreatePage(5,0)`，按 `candidate_count()` 取已备全量。
- 验证：新增 `contextual-table-reorder`/`contextual-fluid-before-text`/`contextual-over-limit` 3 例与 `zh.gram` 新搭配（`gen_fixture_gram` 示例）；`engine/tests/contextual_test.rs` 2 条 + `api_session_test::contextual_rerank_gates_nongroup_and_marks_rear` 1 条；C++ oracle 重生成 golden 223 行；`check_golden.sh` 223 cases / 0 未解释 / 23 条已登记 / 0 过期；全量 1076 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。


## D-122 W2.5：`navigator/syllable_jump_position`、Ctrl 音节跳转与 ScriptTranslator `end_of_input_` 口径（2026-12-20）

- 背景：C++ `Navigator::JumpLeft/JumpRight` 在求得 spans 落点后，`navigator/syllable_jump_position == before_delimiter` 时再 `ToSyllableEnd`（`SkipDelimiterBackward`，分隔符取 `speller/delimiter`）；`LeftBySyllable`/`RightBySyllable` 直接调 `JumpLeft/JumpRight(confirmed_pos, loop=true)`（`JumpRight` 在 `span_end >= end_of_translation` 时落 `end_of_input`）。Rust Ctrl 分支用 `previous_stop/next_stop` 简化实现且未读配置。同时 C++ `ScriptTranslator::Query` 的 `end_of_input_ = context()->input().length()`（完整上下文输入长度而非截断到 caret 的段切片），`full_code_length = end_of_input_ - start_` 用于 quality 分母、`predict_word`（`start_ + consumed == end_of_input_`）、`has_reliable_phrase`（`consumed`）与用户词严格匹配；Rust 用段切片长度导致 caret 移入中部时质量与菜单错位（0.500001 vs 1.000001）。
- 决定：Navigator 统一走 `navigator_jump_left/right(..., before_delimiter)`，Ctrl+Left/Right 复用；`ScriptTranslator` 抽 `translate_with_end_of_input`，`translate_in` 传 `context.input().len()`，无上下文入口回退段长；`translate_script_phrases`/`merge_script_candidates` 显式接收 `full_code_length`。
- 夹具陷阱：新增使用 `test` 词典的方案必须放在 `minimal_t9` 之前——C++ deploy 对每个 schema 编译词典，最后一个引用该词典的方案的 `speller/algebra` 决定 `test.prism.bin`，放末尾会改变全量候选 quality。
- 验证：新增 `minimal_nav_before`/`minimal_nav_after` 与 6 例 `navigator-*`；golden 229 行（旧 223 行不变）全 0 差，229 cases / 0 未解释 / 23 已登记 / 0 过期；新增两条回归测试；全量 1078 passed / 0 failed / 17 ignored，fmt/clippy 通过。未提交 git。

## D-123 W2.4/W2.6：Table UnityTableEncoder 学习/查询全链路对齐（2026-12-20）

- 背景：`enc-learn-two-lookup`/`enc-sentence-select`/`enc-sentence-lookup` 探针显示 Rust 学习后 files 缺 `\x7fenc\x1fnh \t你好`，`nh` 查词时又多出补全候选、丢掉 constructed 用户词候选。根因有四处：Rust 未加载词典头 `encoder/rules`，`encode_commit_history`/`max_phrase_length` 缺省与 C++ 相反，历史派生词只写内存未持久化，且 `TableTranslator::Memorize` 与脚本翻译器 `UpdateElements(0)` 混用；查询侧 predictive/exact 未区分 encoded 前缀，`TableEntryTranslation::peek` 在 table 流为空时丢 user-only 候选，`PreferUserPhrase` 未纳入 constructed 标记。
- 决定：① `dictionary::load_encoder` 从词典 yaml 头装载 `TableEncoder`，Session 随附着词典缓存并在换词典时失效；`encode_commit_history` 缺省 true、`max_phrase_length` 缺省 5。② `dfs_encode_phrase` 复刻 C++ `UnityTableEncoder::DfsEncode`：逐字 `lookup_stems → reverse.lookup`，过滤 `exclude_patterns`，按 `encoder/rules` 合成，32 次 DFS 上限；派生词统一写 `\x7fenc\x1f` 前缀并持久化。③ `LearnSelectedEntry` 的表翻译器分支按 C++ `TableTranslator::Memorize`：多元素逐项 `UpdateEntry(e,1)` 后 `EncodePhrase(text,"1")`，提交历史按 `EncodePhrase(phrase,"0")`，不再套脚本分支。④ `UserDictionary` 区分 exact/predictive：仅 exact 扫 encoded 前缀，derived 词条标 `constructed` 且 comment 为 ` \u{262f} `；`TableEntryTranslation::fetch_user` 精确命中即短路，`prefer_user` 纳入 constructed，`peek` 保留 user-only 候选。
- 验证：专项 7 例 files/menu/quality 差异全部清零；合成全量 **367 cases / 0 差异 / 23 条已登记 / 0 过期**，`check_golden.sh` rc=0；全量 **1078 passed / 0 failed / 17 ignored**，`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --offline -- -D warnings` 通过。未提交 git。

## D-124 W2.5：`Editor::CommitComposition` 无菜单时提交 composition（2026-12-20）

- 背景：专项探针 `b,n,i,space,Return`（`minimal_fluid` 与 `minimal_fluid_core` 均复现）暴露 10 条差异：C++ 空格确认句候选「把你」后，Return 走 `Editor::CommitComposition`，因末段已被 `forward()` 成空尾段、菜单为空，落 `ctx->Commit()` 提交整个 composition——commit「把你」、历史 phrase sentence + raw ""、学习 `ba ni \t把你 c=1`；Rust 同分支在菜单为空时直接 `request_commit(input,"raw")`，把整串编码 `bni` 当 raw 上屏，丢掉已确认段与学习（files 空、历史仅 1 条 raw）。对照探针确认与 `core_word_length` / `max_word_length` / `enable_*` 无关（这些路径均 0 差）。
- 决定：`crates/gears/src/key_pipeline.rs` 的 `EditorAction::CommitComposition` 在菜单为空且组合末段为 `end==start` 且无选中候选时，改走 `request_commit_composition()`（对齐 C++ `ConfirmCurrentSelection() || Commit()` 的 `Commit()` 分支）；保留其余分支。express_editor 的 Return 绑定是 `CommitRawInput`，不受影响；`EditorAction::Confirm`（双空格）此前已按 D-079 做过同类修复。
- 验证：探针 5 例 10 差 → 0 差；新用例 `fluid-sentence-confirm-then-return-commits-sentence` 入合成夹具，C++ oracle 重生成 golden 368 行（旧 367 行逐字节不变）；新增 `api_session_test::fluid_editor_return_after_confirm_commits_composition` 回归。合成全量 **368 cases / 0 差异 / 23 条已登记 / 0 过期**；全量 **1079 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。

## D-125 W2.1/W2.2：`ScriptTranslator::ConcatenatePhrases` 学习队列跨提交合并（2026-12-20）

- 背景：C++ `ScriptTranslator` 的 `queue_` 是翻译器成员，`ProcessSegmentOnCommit` 在未识别段或 `>= Confirmed` 段才 flush——flush 边界之间的全 guess 提交（express `DirectCommit`、无菜单 `CommitComposition`）会把已识别短语留到下次提交合并学习。express 编辑器输入非字母字符（大写 `N`；注意数字被默认 select_keys 消费、走 OnSelect 自动提交而非 DirectCommit）即触发该路径：C++ 学到合并条目 `nihao ma \t你好吗 c=1`（kCore<=0 整队一条）或按 `core_word_length()` 滑窗分组的前缀子条目（`minimal_core_word_length` kCore=4 下 3 条/6 条，t 顺序 1..6 对齐 `SaveCommitEntry` 调用次序）；Rust 原实现逐段独立学习且 `pending` 每次 OnCommit 重建，跨提交队列丢失。另外 Rust `composition_learning_snapshot` 用 `filter_map` 丢掉无候选段，导致 fluid 组合内裸字符段（`N` 段，C++ 按未识别触发 flush）这一 flush 边界消失，把应分开保存的条目并成了合并条目。码表翻译器继承基类 `Memory`（局部 `commit_entry`、不跨提交），维持逐段学习。
- 决定：`Session` 增跨提交 `learn_queue`（仅脚本路径）；`finish_engine_commit` 每次 OnCommit 先 `commit_pending_transaction + new_transaction`（C++ `StartSession`，保证 BackSpace `RevertRecentTransaction` 能整体回滚本次提交学习），flush 时按 C++ `ConcatenatePhrases` 滑窗语义保存：`kCore<=0` 整队拼一条，`kCore>0` 对每个起点保存音节和不超过 core 的全部前缀子条目（`j==i` 时保存超长单条）；`save_commit_entry` 对齐 `SaveCommitEntry`（超 `max_word_length` 只 `UpdateElements`，否则 `UpdateElements + UpdateEntry(combined,1)`）。`composition_learning_snapshot` 为无候选段保留空标记（text/code/kind 空），`last_commit_type` 跳过空标记。
- 验证：探针 5 例 3 差 → 0 差；新用例 5 例入合成夹具，C++ oracle 重生成 golden 373 行（旧 368 行逐字节不变）；合成全量 **373 cases / 0 差异 / 23 条已登记 / 0 过期**；全量 **1079 passed / 0 failed / 17 ignored**，fmt/clippy 通过。未提交 git。

## D-126 W2.5：数字分隔符 Forward 固化 + user_table 候选编码串修复（2026-12-21）

- 背景：盘点发现 plan 中「数字分隔符默认非 commit 的 `Forward()` 路径」「`FindEarlierMatch` 递归拆分分支」两条注记过时（均已实现且有 0 差用例）。但暴力探针 `h,a,h,a`（表方案 + auto_split 词典）暴露真实缺陷：先 table 提交「哈」学习 `ha→哈 c=1`，再次输入 ha 时 reuse 前次匹配提交 **user_table** 候选，C++ 该次也累积学习（userdb `ha \t哈 c=2 d=1.99501 t=2`），Rust 只 `c=1`——`TableEntryTranslation::fetch_user` 的用户词候选 `code_string` 用 `entry.code`（code ids）经 `dictionary.decode` 生成，用户词典词条不走主词典 code ids（`code` 为空）→ code_string 空串，`learn_selected_entry` 空 code 门控跳过。script 路径（`UserPhraseMatch.code` 字符串）不受影响。
- 决定：`crates/dict/src/translator.rs` 的 `fetch_user` 在 `entry.code` 为空时回退 `entry.custom_code`（userdb 存储串，对齐 C++ `Phrase::code()` 对用户词返回音节串）。同时把数字分隔符 Forward 全链路固化进夹具：`minimal_digit_separator_fwd` 方案与 5 例（Forward 留 punct_number 段 + 空尾段、下一数字/空格键 `is_after_digit_separator` 分支 AbortComposition→PushInput(text+ch)→Commit 合并提交、同键再按 `ReconvertDigitSeparatorAsPunct` 弹交替标点、组合内段覆盖整输入判定）。
- 验证：探针 4 例 1 差 → 0 差；C++ 重生成 golden 382 行（378 行逐字节不变），合成全量 **382 cases / 0 差异 / 23 条已登记 / 0 过期**；全量 **1079 passed / 0 failed / 17 ignored**，fmt/clippy 通过；生产代码无新增 unwrap/expect/DBG。未提交 git。

## D-127 W2 关账：逐项审计销账，划归项明确归属（2026-12-21）

- 背景：W2 顶层项（W2.1/W2.2/W2.4/W2.5/W2.6）子条目早已全部完成且差分清零，但顶层框与「剩余」清单未销账，导致进度看起来未完成。本轮逐条审计实现与销账依据，不改代码。
- 决定：
  1. `enable_*` 全量开关确认为已读取且消费（`enable_word_completion` 缺省取 `enable_completion`；`encode_commit_history` 在 deploy 侧读取），W2.1/W2.2「剩余」中该项销账。
  2. 学习衰减（正提交 tick 与读时衰减）划归 W4.7、纠错接入划归 W4.4、T9 增量划归 W7——这三项在 plan 的对应工作包内有完整条目，W2 不重复实现；W2.2「剩余」据此收口。
  3. W2.4 惰性扩容确认对齐 C++ `LazyTableTranslation`（fetch/fetch_user 按需取数 + exhausted 语义）；W2.5 全部 processor 组件与 W2.6 全部 filter 组件逐项指出实现位置（`crates/gears/src/key_pipeline.rs`、`crates/gears/src/reverse_lookup.rs`、`crates/engine/src/charset_filter.rs` 等），顶层框全部打勾。
- 依据：合成 **382 cases / 0 差异 / 23 条已登记 / 0 过期**（`check_golden.sh` rc=0）；全量测试 0 failed；fmt/clippy 通过。生产代码无新增 unwrap/expect/DBG。未提交 git。

## D-128 W3.0：Lua 运行时路线冻结——保留 luna-core 并 vendor 入仓补 libc 时区（2026-12-21）

- 背景：W3.0 决策门要求在补 API 前比较两条路线。C++ 参考实现（`plugins/lua/thirdparty/lua5.4`）嵌入 PUC Lua 5.4，`os.date`/`os.time` 走 libc `localtime_r`/`mktime`；Rust 侧 plugin-lua（~1500 行绑定 + native 6 模块）建立在 luna-core 4.0.3 的 Rust API 上。
- 证据：
  1. luna-core 4.0.3 标准库盘点完整（base/coroutine/math/string/table/utf8/os_io/package/debug/bit32/gc/strformat/strpack），5.4 方言带方言级测试；
  2. 唯一硬缺口 = `os.date`/`os.time` UTC-only（`strip_prefix(b"!")` 后恒走纯 Rust `gmtime`，`%z` 硬编码 `+0000`、`%Z` 硬编码 `UTC`），而万象日期脚本依赖本地时区（plan W3.9「日期时区」）；
  3. 万象脚本无 C 扩展模块依赖；
  4. oracle 探针证实 C++ 侧输出 `2026-12-21|+0800|CST`（真实本地时区），UTC-only 的 Rust 侧无法对齐。
- 决定：选路线 2（保留 luna-core）。
  1. **vendor 入仓**：`crates/luna-core`（源码来自 crates.io 精确版本 4.0.3，MIT OR Apache-2.0；`VENDOR.md` 记录补丁清单），plugin-lua 改 path 依赖。放弃同级仓库 + `[patch]` 方案（用户确认入仓），补丁随 `w3-lua` 分支可审查；vendored crate 的 `[lints.clippy] all = "allow"` 保持上游排版式不动（re-vendor diff 干净），自有补丁由测试覆盖。
  2. **libc 本地时间补丁**（unix64，覆盖 macOS/Linux/64 位 Android；非 unix64 保留上游 UTC 回退）：`Tm` 增 `gmtoff`/`isdst`/`zone`；`os.date` 无 `!` 走 `localtime_r`、有 `!` 走 `gmtime_r`（均 libc）；`os.time(table)` 走 libc `mktime`，isdst 按 PUC `getboolfield`（缺省 -1 让 libc 判 DST）；5.3+ 规范化字段回写经本地时区；`%z`/`%Z`/`%+` 输出真实时区。
  3. **冻结**：仅此一套 Lua 兼容层；W3 后续缺口在 vendored 副本内逐项补齐并差分验证，不再引入第二套运行时。
- 验证：`plugin-lua` 新增 2 测试（期望值由测试经 libc 独立计算，不假设机器时区）全过；oracle/Rust 探针 `os.date("%Y-%m-%d|%z|%Z")` 输出逐字段一致；golden 382 cases / 0 差异 / 23 登记 / 0 过期；全量测试 0 failed；fmt/clippy 通过。未提交 git。
- 附带发现：夹具 shim 的 table-yield（`yield{...}`）仅 Rust 支持，C++ librime-lua 的 `yield` 是 `lua_yield` 只收真 `Candidate` userdata——这正是账本 23 条 W3.7 登记差异的根源；后续 Lua 差分夹具应改用真 `Candidate` 构造器（两边都有）。另见一个待查项：schema 挂两个 `lua_translator@*` 时，排第二个的候选可能丢失（探针观察，未入账，待 W3.7 排查）。

## D-129 W3.1：rime_api/log/require/rime.lua 全面对齐（2026-12-21）

- 背景：W3.1 剩余项收口。对照 C++ `types.cc` 的 `RimeApiReg`/`LogReg` 与 `modules.cc` 的 `lua_init`，逐项修复 Rust 侧偏差。
- 关键修正：
  1. **时机**：`rime_api` 与 `log` 全局改为 VM 创建即安装（新增 `globals.lua`，对齐 C++ `types_init` 在 `rime.lua` 之前建表），不再是 `configure_search_paths` 的临时表。
  2. **bug 修复**：`get_user_data_dir` 原返回单元素 table（`return {user}`），任何 concat 都会炸（prelude 的 UserDb 从未拿到路径）；改回 string。
  3. **值对齐**：`get_rime_version`="1.18.0"（参考树 CMake `set(rime_version 1.18.0)`）；`get_sync_dir`="sync"（`Deployer` 构造默认，原错回 user dir）；`get_user_id`="unknown"（`Deployer` 默认，原 "xime"）。
  4. **identity 链路打通**：新增 `XimeApi::set_distribution_identity`（`DistributionIdentity{name,code,version,user_id}`）→ `LuaRuntime::set_rime_api_identity`，`switch_schema` 组装时注入；c_api `initialize` 亦从 `XimeTraits.distribution_*` 注入（产品进程 setup 链路）。oracle-diff driver 注入 `"oracle"` 对齐 `oracle.cpp:632` 的 `traits.distribution_name="oracle"`。
  5. **regex 三函数**：`rime_api.regex_match/search/replace`（boost::regex 语义：match 整串；search 返回全部捕获组、未参与组空串、失败 nil；replace 全局替换 + format_all 的 `$&`/`` $` ``/`$'`/`$$`/`$N`）。`regex` crate 实现，非法 pattern 转 lua error（对齐 boost `regex_error` 可观察行为）。注：`%d` 这类 Lua 风格转义 boost 也不认，脚本须写 `\d`。
  6. **get_time_ms**：墙钟（`os.time()*1000`）改单调钟（`Instant`，对齐 C++ `steady_clock`）；`log.info/warning/error` 真输出（stderr），`warn/debug` 保留 no-op（C++ LogReg 无此二键，万象脚本习惯用）。
  7. **require/rime.lua**：package.path 前缀补 `?/init.lua` 两种形式 × user/shared，并修复顺序 bug（原循环各自插最前致 shared 反超 user，C++ 是 user 优先）；`rime.lua` 错误记录不吞（对齐 `LOG(ERROR)`）。
- 验证：plugin-lua 新增 6 测试全过；三 lua_translator（api/date/extra）+ 真 `Candidate` yield 探针两侧对比，rime_api 输出逐字段一致；剩余 43 差全为已登记形态（sentence `!` 后缀/空 preedit/preedit 分隔）。golden 382/0/23/0；1205 passed / 0 failed；fmt/clippy 过。未提交 git。
- 附带发现（W3.7 之前记录的「第二个 lua_translator 候选丢失」的真相）：夹具 shim 的 table-yield 候选在 Rust 侧参与合并排序，位置与 C++ 错位（C++ 只收真 Candidate）——探针全用真 `Candidate` 后两侧候选序列完全一致，多 lua_translator 共存本身没有丢失问题。

## D-130 W3.2：Lua KeyEvent/KeySequence 接真实实现（2026-12-21）

- 背景：prelude 的 `KeyEvent` 是自制 shim，与 C++ `KeyEventReg`/`KeySequenceReg` 有三处**行为错误**与多处语义缺口。engine 层 `KeyEvent`/`KeySequence`/`key_table`（X11 全表 2567 行，与 C++ `key_table.cc` 同源生成）早已完整，本轮全部接到 Lua。
- 修正的错误（原 shim）：
  1. `super()` 用位 16——X11 里 16 是 Mod5，Super 是 `1<<26`；`super+…` 组合键判断必错；
  2. `caps()` 缺失（Lock=2 无对应方法）；
  3. `release()` 读 `self._release` 字段——数字 modifier 构造时根本不存在，恒 false；
  4. `repr` 返回构造时的原始字符串缓存（`_repr`）或 `string.format("0x%x")`——C++ 是标准化 repr（修饰名循环+键名表+4/6 位 hex+`(unknown)`）；
  5. 字符串构造走自制 named 表（10 个键）——C++ 走全量 keysym 表。
- 决定：谓词（shift/ctrl/alt/caps/super/release）与 eq/lt 保持纯 Lua（位掩码是 X11 标准常量，与 `key_table.h` 同源）；查表类（repr/parse/KeySequence）经 native 桥（`native/key.rs` 4 函数）调 `engine::key_event`，单一真源。`KeySequence` 为全局构造器 + mt（repr/parse/toKeyEvent），对齐 C++ `KeySequenceReg`。
- 验证：plugin-lua 新增 4 测试（谓词位掩码、repr 含 hex 两档与 `(unknown)`、parse 失败语义与 eq/lt、KeySequence 往返/清空/toKeyEvent）；两侧探针 5 用例（真 `Candidate` yield，pcall 暴露错误）key 候选文本零差异；剩余 33 差全为已登记形态。golden 382/0/23/0；1209 passed / 0 failed；fmt/clippy 过。未提交 git。

## D-131 W3.3：Engine + Context API 面对齐（影子层），活对象联动归 W3.7（2026-12-21）

- 背景：W3.3 要求真实 userdata 对象。现实约束：Rust 侧 `Engine.context` 是值类型，Lua 调用发生在 Rust 持有 `&mut Session/&mut Engine` 的栈内，无法同时把真 Context 借给 Lua native（C++ 靠裸指针共享单线程）。因此 W3.3 拆两阶段：本轮做 **API 面与 Lua 可观察语义**（影子层），活对象回接随 W3.7 调用协议重做（需 Session/Engine 共享 Context 状态模型）。
- 本轮改动（对照 C++ `ContextReg`/`EngineReg`/`SchemaReg`/`ConfigValue`）：
  1. Context 补全 9 个缺失方法 + `caret_pos`/`commit_history` 属性（CommitHistory 对象 9 方法/属性）；`get_property` 语义修正为不存在返回空串（原 nil）；`select/highlight/confirm/commit` 返回值与 notifier 触发对齐；`is_composing` 含 composition 态。
  2. Engine 补 `compose`/`apply_schema`/`active_engine`；`process_key` 返回 bool。Schema 属性化（schema_id/schema_name/page_size/select_keys + 兼容 get_id/get_name）。
  3. `config_mt` 对齐 C++ `ConfigValue` 文本语义——**修掉 page_size 等数值配置读不到的 bug**：config crate 的 YAML 标量统一存 String，原 Lua get_int 只认 number。现 get_int 支持 0x hex/十进制前缀、get_bool 只认 true/false、get_string 标量转文本。
- 探针实证（6 用例只读面）：ctx 候选文本零差异。**已知架构差**：translator 路径下 Context 写操作（push_input/clear/selected 等）C++ 立即联动引擎（notifications 7 个 update、input 真变），Rust 影子只改 Lua 表（notifications 1 个、引擎 input 不变）——已记入 plan W3.3 剩余项，归 W3.7 活对象回接。
- 附带发现：C++ 侧 lua_translator 里 `ctx:set_option()` 触发 oracle SIGSEGV（-11，oracle 独有的重入崩溃？），探针回避该路径；`schema.config` 的 `get_string/get_int` 标量类型语义差异已由 ConfigValue 对齐解决。golden 382/0/23/0；1215 passed / 0 failed；fmt/clippy 过。未提交 git。

## D-132 W3.3：Composition / Segmentation / Segment 对齐 + translator 调用前刷新真组合（2026-12-21）

- 背景：W3.3 第二刀。按 C++ `SegmentReg`/`SegmentationReg`/`CompositionReg` 逐条对齐 Lua 影子对象，并用探针实证修掉一处真实差异（translator 看到的 composition 是上一轮分段）。
- 决定：
  1. **Segment**：`_start`/`_end`/`length`/`status`/`selected_index`/`prompt`/`menu` 属性 + `start↔_start` 同义；方法 `clear`（不清区间）/`close`/`reopen`（`start+length` 为原终点，等于 caret 恢复 partial 且回 kGuess，否则 kVoid，`<kSelected` 返回 false）/`has_tag`/`get_candidate_at`/`get_selected_candidate`/`active_text`（字节切片）/`spans`；`Segment(start,end)` 构造默认 status `kVoid`（C++ ctor 不设 status）。
  2. **`tags` 值语义**：C++ `vars_get tags` 是 `WRAPMEM_GET(T::tags)` 按值返回 `std::set`，探针实测 `seg.tags["abc"]=true` 不回流（has_tag false），必须 `seg.tags = Set{...}` 赋值。影子读 `seg.tags` 返回副本（`__xime_copy_set`），内部写 `_tags` 走 `__xime_seg_add_tag`。
  3. **Segmentation**：`reset_input` 按 diff_pos 保留前缀已确认段/pop 变更段/forward 空段；`add_segment` 左对齐规则 + 长覆盖短 + 等长合 tags（仍兼容旧夹具 `add_segment(start,end,tags)` 简写，直接追加）；`forward`/`trim`/`has_finished_segmentation`/`get_current_*`/`get_confirmed_position`/`get_segments`/`get_at`（0 基负索引）；属性 `input` setter 走 Reset、`size`。
  4. **Composition**：`push_back` 值拷贝、`has_finished_composition` 尾空段退格判定、`get_prompt`、`toSegmentation` 返回自身（C++ 由 dynamic_cast 返回 Segmentation*；影子同一对象同时具备两套方法）、`spans` 逐段累加。
  5. **translator 调用前刷新真组合**（修真实差异）：`engine.set_input` 内 `compose` → `translate_segments` 调 translator 时 `input.rs` 的 `set_engine_segments` 还没跑，影子 `__xime_engine_segments` 是上一轮分段；且影子把段 status 一律写 `kGuess`，C++ 翻译阶段新段是 `kVoid`。修法：`LuaRuntime::set_engine_composition(&Segmentation)`（含 status/tags 映射），`LuaTranslator::translate` 调用前刷新并 `run_translator_with_input(module, input, full_input)`（第三参进 `__xime_update_context` 使 `ctx.input`/composition input 是整串）；`__xime_translator_segment` 从真实段找回 translator 的 `segment` 参数（绝对坐标 + 真实 status）。`input.rs` 处的注入同步改用 `set_engine_composition`。
- 验证：plugin-lua 新增 3 测试（Segment/Segmentation/Composition 全方法）全过；两侧探针 8 用例（真 Candidate，覆盖构造、reopen、close、composition/Segmentation 只读面、translator segment 参数）seg 候选文本零差异；剩余 47 差全为既有 sentence `!`/preedit 形态。golden 382/0/23/0；1218 passed / 0 failed；fmt/clippy 过。未提交 git。
- 遗留（入 plan）：Composition/Segmentation 写操作（reset_input/forward/add_segment/push_back 等）不回流引擎真状态（同 D-131 的活对象边界，归 W3.7）；`Spans` 对象的属性/方法仍为旧影子形态（`count()`/`vertices()` 方法 + `iter()`，C++ 是 `count`/`vertices` 属性且无 `iter`——探针 rf/rg 因此改测别的，Spans 轮次对齐）。

## D-133 W3.3：Spans 属性化对齐 C++ `SpansReg`（2026-12-21）

- 背景：Rust 影子 `spans_mt` 原先是 `count()`/`vertices()` 方法 + 自造 `iter()`/`add()`，与 C++ `SpansReg`（`types.cc`）的**属性式**接口不一致（C++ `count`/`vertices` 是 `vars_get`；`add_span` 等才是方法），任何按 C++ 写的脚本（`spans.count`、`spans.vertices`）都会拿到 function 或报错。
- 决定（语义对照 `translator_commons.cc` 的 `Spans`，与 engine `spans.rs` 同源）：
  1. 属性：`count` = 顶点数-1（空 0）；`vertices` getter 返回升序顶点数组副本；`vertices` setter 清空后逐点重建（忽略负数，非 table 抛 `bad argument #2 to set_vertices (table expected, got ...)`）；`_start`/`_end` = 首/末顶点（空 0）。
  2. 方法：`add_vertex`（二分升序去重）、`add_span(start,end)`、`add_spans(other)`（读对方 `_vertices` 或 `vertices` 属性/纯表）、`previous_stop`/`next_stop`（严格小于/大于，找不到返回传入位置）、`has_vertex`、`count_between(start,end)`（开区间 `(start,end]`，与引擎 `count_in` 一致）、`clear`。
  3. 移除非 C++ 接口：`count()`/`vertices()` 方法、`iter()`、`add()`（prelude 内部改 `add_span`，两处旧测试改属性式）。
- 验证：新增测试 `spans_properties_and_methods_match_cpp`（全属性/方法分支）；golden 上两侧探针 9 用例（新增 `ri` 覆盖 `Spans()` 全 API；`rf`/`rg` 改用 C++ 属性式）spans 候选文本零差异；剩余 53 差为既有 sentence `!`/preedit 形态。golden 382/0/23/0；1219 passed / 0 failed；fmt/clippy 过。未提交 git。
- 遗留：`cand_mt:spans()` 影子仍返回 span 列表 `{{start,_end}}`，不是 Spans 对象（C++ `CandidateReg::spans` 返回 `Spans`）——归 Candidate/Phrase 轮次对齐。

## D-134 W3.3：Candidate / Phrase / Sentence / Translation / Menu / CommitEntry 对齐 + 候选 wire 全字段（2026-12-21）

- 背景：W3.3 收口轮（D-133 遗留 `cand_mt:spans` 返回 Spans 归此轮）。原影子候选是单一扁平表：`get_dynamic_type` 直接回 `type` 字段（C++ 是具体类）、`to_phrase/to_sentence` 恒返回自身、setter 无 dynamic_cast 限制、缺 Phrase/Sentence/DictEntry/Code/Menu/CommitEntry、Translation 无协程构造、Rust→Lua 只传 text/comment/type/start/end/quality（filter 看不到 Phrase/Sentence 字段）。
- 决定：
  1. **候选视图模型**：每个候选一份状态表，按 C++ pushdata 的静态类型挂不同 metatable 视图（Candidate / Phrase / Sentence），属性与方法各自照 `CandidateReg`/`PhraseReg`/`SentenceReg` 暴露；`to_phrase()/to_sentence()/toCandidate()` 返回对应视图。`get_dynamic_type` 读真实类；setter 按 C++ dynamic_cast：`text` 仅 Simple，`comment/preedit` 仅 Simple/Phrase/Sentence，Phrase `code` getter 返回 entry 活 Code（push 可回流），DictEntry `code` getter 返回副本（探针实证）；Lua `ShadowCandidate` 第 5 参 `inherit_comment` 被 C++ 绑定丢弃（恒按 true 构造），Rust 解码的 engine Shadow 保留其真实 inherit 标志。
  2. **Lua 可见的真实候选来自 wire 解码**：新增 `encode_candidate_blob`（class/type/start/end/quality/preedit + Entry/Code ids/spans/word_lengths/components + Shadow/Uniquified 递归），filter 非流式、`filter_step` 流式与 processor 上下文候选菜单统一走 wire；Lua `__xime_decode_candidate_blob` 重建状态并返回 Candidate 视图（对齐 C++ `Translation::Peek` 返回 `an<Candidate>`；filter 探针实证 Phrase/Sentence 在 Lua 侧只挂 CandidateReg 接口，要 Phrase 字段须 `to_phrase()`）。`set_schema_config` 注入 `__xime_language_name` 供 `lang_name`。
  3. **修复 `decode_candidates`**：原按 `;` 切记录会把文本含 `;` 的候选拆坏（探针 oe 的 349 字节摘要复现），改按长度前缀顺序解析。
  4. **Translation / Menu / CommitEntry**：`Translation(fn, ...)` 构造即预取、`iter()` 共享游标、`exhausted` 为属性；`Menu()` 完整实现 MergedTranslation 选举（含 C++ Elect 删项后 `k=0; ++k` 跳位语义）与 prepare/candidate_count 口径；CommitEntry 仅暴露 `get/update_entry/update`（variables_get 为空，不直接给 `.text`），`Memory.lang_name` 改属性。
  5. **测试更新**：api `schema_lua_filter_rewrites_candidates` / `lua_filter_reads_schema_config` 改用 `ShadowCandidate` 改写 Phrase 文本（C++ Phrase `set_text` no-op，旧测试断言的是 Rust 旧扁平模型行为）；plugin-lua 更新 Candidate/CommitEntry 两个旧测试 + 新增 4 个对象/wire 测试。
- 验证：探针 a–k（Candidate/Shadow/Uniquified/Phrase/DictEntry/Code/Translation/Menu/CommitEntry/Memory）候选文本与 C++ 逐字段一致；objf 探针（真实 filter 输入 Phrase/Sentence）字段/方法/spans/entry/entrys 逐字段一致。残差（均非对象层）：① Sentence `entry.weight`：C++ Poet 恒建 Octagram grammar（无 language 时 db 空，Query 返回默认 `non_collocation_penalty=-12`），Rust 无 grammar 用 `GRAMMAR_PENALTY=-13.8155`（每词差 1.8155，探针 -52.077308 vs -55.708329）——引擎层 grammar 缺省惩罚，归 W6/后续；② `"?!` 合并候选 comment 归属 obj vs seg（Session/engine 双路径候选顺序差，W3.7）。金标清理 10 条因候选修复而消失的登记（23→13），golden **382/0 差异/13 登记/0 过期**；全量测试 **1223 passed / 0 failed**；fmt/clippy 通过；未提交 git。
- 已知影子边界（归 W3.7/W6）：活对象回接仍归 W3.7（Context/Menu/Segment 写操作对引擎即时联动）；`Phrase.language` 属性返回 nil（C++ 是未包装的 Language* userdata 指针）；`p.entry.text = ...` 在 C++ 因 const 引用 userdata 报参数类型错误，影子允许写入（更宽松）；CommitEntry 影子只有提交文本单元素（无真实多短语 elements/code）；候选视图共享 canonical 表使 Lua `==` 对同一对象恒真（C++ 每次 pushdata 产生新 userdata 恒假，对象语义相同）。

## D-135 W3.4：Config 对象族化到 Rust arena 后端 + 引擎回写（2026-12-21）

- 背景：Lua 侧 Config 原先是纯 Lua 表影子（`__xime_wrap` + 数据副本）：缺 ConfigValue/ConfigList/ConfigMap 构造器与类型视图、`get_*`/`set_*` 只是扁平表查键、无 `/@n` 列表引用路径、无写路径 COW、无文件加载保存，且 `env.engine.schema.config` 是 `set_schema_config` 序列化出来的一次性字面量——Lua 写操作既不能回流引擎，也不符合 C++ `ConfigItemRef`/`shared_ptr<ConfigItem>` 语义。W3.4 要求完整 `Config*/ConfigValue/List/Map/Item`（只读/写入/构造/类型判断/列表操作/`/@n` 路径/加载保存/回写引擎）。
- 决定：
  1. **Rust arena 后端**：`crates/plugin-lua/src/native/config.rs` 建全局 `ConfigStore`（`Mutex`）：节点 `Vec<Option<Node>>` 下标即节点 id（0 为空指针/nil），`Node = Value(String) | List(Vec<u64>) | Map(BTreeMap<String,u64>)`；列表/映射成员保存节点 id 模拟 `shared_ptr<ConfigItem>`，`get_*` 返回同源节点（经句柄写入回流），`ConfigEntry { root, file_path, synced_generation, schema_bound }` 记录配置对象。Lua 侧只保留薄包装表 + 各自 metatable 视图（Config/ConfigItem/ConfigValue/ConfigList/ConfigMap），全部方法/属性经单入口 native `__xime_config_call(method, id, arg2, arg3)` 分派；每次 getter 生成新包装表（对齐 C++ 每次 pushdata 新 userdata，`==` 恒 false）。节点不随 Lua GC 回收（当前脚本创建配置量小；要精确回收需把包装表做成 userdata，记录为边界）。
  2. **路径与写语义**：`split_path` 对齐 `ConfigData::SplitPath`（trim_left `/` 后按 `/` 切，保留空段）；`is_list_ref`（`@` + alnum）与 `list_index_will_insert` 对齐 `ResolveListIndex`（`next`/`before`/`after`/`last` + 数字）；只读 `traverse` 严格按当前节点类型匹配（Map 键 / List `@n`）。写路径按 C++ 延迟 COW 效果实现：递归 `write_container` 先验证/浅克隆当前容器，再按「下一个路径键是否 `@` 引用」创建缺失容器（如 `x/y/z/@0/a` 使 z 成为 List、`@0` 成为 Map），失败丢弃克隆不改旧树；成功后替换根并递增 `generation`。因此旧句柄在路径写入后留在旧节点上（探针 `lh:get_value_at(0).value` 仍为 5，而 `c:get_string("a/l/@0")` 为 changed），但直接经句柄的修改（`list:append`）仍写回共享节点。
  3. **标量语义**：全字符串存储。`GetBool` 仅空串以外的大小写无关 `true`/`false`；`GetInt` 先 `0x` 十六进制全串（`strtoul` 规则，结果按 `u32 as i32` 截断，`0xFFFFFFFF`→-1），失败回退 `std::stoi` 前缀（跳过空白/符号/十进制数字、忽略尾部、i32 越界或无数字失败；`0x1fzz`→0、`" 42abc"`→42、`"2147483648"`→失败）；`GetDouble` 纯 Rust 前缀扫描器：inf/infinity/nan、十进制（可选小数点/指数，切片含符号保证 `-0`→`-0.0`）、`0x` 十六进制浮点（`0x1.8p1`→3.0）、尾部忽略、溢出（无限）失败；`SetDouble` 用 `format!("{:.6}")` 对齐 `std::to_string`（`2.5`→`2.500000`，inf/nan 特判）；标量 setter 经 `set_bool/int/double/string` 写入并创建容器。
  4. **类型视图**：严格照 C++ 静态类型挂 metatable：`get_item` → ConfigItem 视图（仅 `type`/`empty`/`get_value`/`get_list`/`get_map`/`get_obj`）；`get_value/list/map` 仅动态类型匹配时返回对应视图；`element` 属性返回同节点的 ConfigItem 视图；`ConfigList:get_at`/`ConfigMap:get` → ConfigItem，`get_value_at`/`get_value` → ConfigValue；`ConfigItem:get_obj()` 按动态类型返回具体视图。参数类型检查在 Lua 包装层做（`list:append/set_at/insert`、`map:set`、`Config:set_item` 只收 ConfigItem 视图；`set_value/list/map` 只收对应类型；`v.value = boolean` 按 `luaL_checkstring` 拒 bool、收数字转字符串）。
  5. **文件与 YAML**：加载读文件→`config::Config::from_yaml_str`（标量全字符串，与 C++ yaml-cpp `node.as<string>()` 语义一致）→导入 arena；空/仅注释/仅 `---`/`...` 文件按空文档成功且根为空（yaml-cpp `LoadFile("")` 行为）；不存在/解析失败先清空根再返回 false（C++ `LoadFromFile` 语义）。保存实现纯 Rust YAML发射器对齐 `EmitYaml` + yaml-cpp emitter：缩进 2；depth>=3 转 flow（`{k: v}` / `[a, b]`）；标量含 `\r`/`\n` 用 `|` 字面块（尾随换行多一个空行），否则非 `[A-Za-z0-9_.]` 或空串用双引号，rest 原样；map 键排序、null 值跳过；空容器在块值位置写 `\n  []` / `\n  {}`；文件末尾无换行。7 个探针文件与 C++ 逐字节一致。
  6. **引擎回写**：`LuaRuntime::set_schema_config` 把传入 `config::Config` 导入为 `schema_bound` 条目并 `__xime_set_config(id)`（Lua `__xime_config`/`schema.config` 即该对象）；`take_schema_config_update()` 按条目 `synced_generation == store.generation` 判断有无写入，有则导回 `config::Config` 并更新 synced 标记；`Session::run_lua_update` 末尾调 `sync_lua_schema_config` 把快照赋给 `engine.schema_mut().config_mut()`。注意全局 generation 也含独立 Config 写入，可能触发一次内容不变的回写（幂等、无害）。
  7. **Schema 对象**：`native_schema_source` 由返回 Lua 源码字符串改为用 `ConfigCompiler` 编译后 `import_config` 返回配置 id（失败/无数据目录返回空 Config 条目），`Schema()` 持有 Config 包装对象。`Schema`/env schema 改代理表（`__fields` + metatable）：`schema_id`/`schema_name`/`config`/`page_size`/`select_keys` 只读（`config`/`select_keys` 可写），`config` 赋值抛参数错误（C++ `set_config(Config*)` 因 Lua 只产出 `shared_ptr<Config>` userdata 必然 `todata` 失败，探针实证 `setcfg=ERR`），未知字段写入忽略（C++ vars_set 仅两项）；`FetchUsefulConfigItems` 口径：name 缺省 id、page_size 缺省/小于 1 为 5、select_keys 取 `menu/alternative_select_keys` 默认空串；保留 `get_id`/`get_name` 影子扩展（旧测试用）。`Memory(engine, schema)` 读 `schema.config:get_string` 继续工作（metatable 方法）。
  8. **清理**：删 `convert.rs` 的 `lua_literal`/`config_item_to_lua` 与 prelude 旧配置表实现（`map_mt`/`list_mt`/`__xime_wrap`/`__xime_lookup`/旧 `config_mt` 等）；api 旧测试 `lua_config_list_get_at_returns_value_wrapper` 的 `map:get_string("option")` 改为 `map:get_value("option").value`（C++ ConfigMap 无 `get_string`，旧影子私加接口）；`Schema` 相关测试扩展断言。
- 验证：两侧探针（`/tmp/w3p/lua/cfg.lua`，13 用例 ca–cl）覆盖构造/只读/is_* 怪癖/标量解析与设置器/List/Map/路径写与 COW/文件加载保存/Schema/数值边界（i32 溢出、`0x`、十六进制浮点、inf、`-0`）/空文件：唯一差异是 `tostring(bad.config)` 的表示（C++ userdata 类型名+地址 vs Lua `table: 地址`，非语义）；保存的 7 个 YAML 文件逐字节一致。测试：plugin-lua 新增 4 条（ConfigValue/List+Map/路径+COW/文件+写回），`lua_runtime_test` 53 passed；api 新增 `lua_config_writes_back_to_engine_schema`、更新 2 条，全量 **1228 passed / 0 failed**；golden **382 cases / 0 差异 / 13 登记 / 0 过期**；fmt/clippy 过；未提交 git。
- 已知边界（归 W3.5+ / 后续）：① arena 节点不随 Lua 对象 GC 释放（配置对象数量有限；精确保留需 userdata 包装 + __gc）；② `tostring(Config/ConfigItem/...)` 表现不同于 C++ userdata 指针串；③ `Schema` 对象是 Lua 代理表而非 userdata（语义已对齐：只读属性、config 赋值报错、select_keys 可写）；④ `Config` 写入回写引擎采用「key/更新后快照同步」而非共享同一 `Config` 引用，C++ 中在同一个按键内 Lua 组件与引擎组件交错读写同一 schema config 的时序差异需 W3.7 调用协议/共享存储统一处理（本机 api 测试覆盖跨轮可见性）；⑤ `get_double` 的极端 libc `strtod` 边界（如 nan 负载、极端次正规数 ERANGE）未逐位比对。

## D-136 W3.5：Dictionary/UserDictionary/Iterator/Memory 对齐 C++（2026-12-21）

- 背景：W3.4 前 Lua 侧 `Memory.dict`/`Memory.user_dict` 只是 `Memory` 构造时临时拼的扁平表：`dict:lookup_words` 返回数组（不是 `DictEntryIterator` 对象）、`decode` 误返回词条、`Memory:decode` 走 `dict_lookup` 返回词条、`update_userdict` 忽略 `custom_code` 与 Code ids 且用字符串 `code` 兼容旧表；`UserDictionary::lookup_words` 为引擎特化实现（`\x7fenc` 前缀 + 全量权重排序、`limit` 语义不同）；`dict_lookup` 的 `limit` 被当成结果条数截断而非 `ExpandSearch` 上限；`Memory` 没有 namespace/`schema` 归属（dict/user 恒存在）、`tick` 是静态字段、`start/finish/discard_session` 空实现、`update_candidate` 不区分 Sentence/Phrase 且无语言检查；`memorize` 往全局多回调数组追加（C++ 单槽覆盖）。
- 决定（对照 `librime-lua/src/types.cc` 的 `DictionaryReg`/`UserDictionaryReg`/`DictEntryIteratorReg`/`UserDictEntryIteratorReg`/`MemoryReg`/`LuaMemory` 与 `librime/src/rime/dict/dictionary.cc`/`user_dictionary.cc`/`gear/memory.cc`）：
  1. **查询数据源**：`Dictionary` 新增 `lookup_words_iter(code, predictive, limit)`，共享 `lookup_words_filtered_limited_counted` 返回 `(prism 命中键数, 词条)`，`limit=0` 转 `usize::MAX`（`ExpandSearch` 不限），保留重复词条（`dedup=false`）；`limit` 是 `ExpandSearch` 上限不是截断。`UserDictionary` 新增 `lookup_words_cpp(input, predictive, limit)`：按 BTreeMap 键（`code \ttext`）前缀范围扫描，`is_exact_match = len < key.len() && key[len]==' '`，非 predictive 遇非精确即停；`limit` 只限制非精确条目（0 不限）；精确前缀段按权重降序稳定排序；`custom_code` 保留键里的尾空格、`comment`/`remaining_code_length` 用 trim 后的全码算（含 C++ 对多音节码 `key[len]==' '` 判精确的怪癖照抄）。原引擎用 `lookup_words` 保持不动。
  2. **UserDictionary 加载标志/事务**：新增 `loaded()` / `has_dirty()`；`ensure_user_dict` 首次导入后调用 `load()`（对齐 Memory 构造 `user_dict_->Load()`）；`Session::run_lua_update` 末若 `user_dict.has_dirty()` 调用 `persist_user_dict()`（Lua 写入不阻塞在 native 内直接写 LevelDB，tabledb 也走统一持久化）。
  3. **Dictionary/UserDictionary 对象**：`mem.dict`/`mem.user_dict` 为带 id 的影子对象，方法/属性对齐 C++ 绑定：`Dictionary.lookup_words(code,predictive,limit)` → `DictEntryIterator`、`Dictionary.decode(code)` → 字符串数组（`Dictionary::Decode` 遇空音节返回已累积前缀）、`name`/`loaded`；`UserDictionary.lookup_words(code,predictive,limit)` → `UserDictEntryIterator`、`update_entry(entry, commits, prefix, lang_name)` 仅 `lang_name == name` 时更新、`name`/`loaded`/`tick`（动态读取）。两 native 查询统一用 8 字段 token wire（text/comment/preedit/weight/commit_count/custom_code/remaining_code_length/code ids），Lua 侧 `__xime_decode_entries` 解析为 `DictEntry` 对象；旧 `Component.Translator` 的 `__xime_dict_entries`/`__xime_named_dict_entries` 复用新编码并改 limit 语义。
  4. **迭代器**：`__xime_make_entry_iterator` 对齐 `DictEntryIterator`/`UserDictEntryIteratorReg`：只有 `iter()` 方法与 `exhausted`/`size` 属性（移除影子 `peek`/`next`）；`iter()` 返回 `(next_func, iterator)` 两值，通用 for 与 `iter_dict()/iter_user()` 均可用；`exhausted` 在返回最后一条后即为 true，`size` 为初始总条数（eager 快照流，与 C++ chunk 流可观察值对齐）。`Memory:dict_lookup` 返回 prism 命中键数 `> 0`（不是结果条数），固定重置 `_iter`；`user_lookup` 返回条目数 `> 0` 并重置 `_uter`；`dictiter_lookup`/`useriter_lookup` 返回对应迭代器。
  5. **Memory 构造与归属**：namespace 缺省 `"translator"`（C++ `Ticket(engine,"translator")`）；按 `{ns}/dictionary`、`{ns}/enable_user_dict`（缺省 true）、`{ns}/user_dict` 回退 `{ns}/dictionary` 再取 `Language::get_language_component`（首个 `.` 前部分，dot=0 返回整串）解析 dict/user 是否归属当前 runtime 注入状态（native `__xime_dict_info`/`__xime_user_info` 提供 present/name/loaded/tick）；`Memory.lang_name = user_dict ? user.name : dict ? language_component(dict.name) : ""`；`disconnect` 清 `_dict`/`_user_dict`（`lang_name` 随之空），不再暴露非 C++ 的 `clear_dict`/`clear_user`；写入未知属性忽略（`__newindex` 空）。
  6. **Memory 方法**：`decode(code)` 走 `Dictionary::Decode`（Code userdata，空音节截断返回前缀）；`update_userdict(entry,commits,prefix)` 需 user 存在且 loaded，`DictEntry` 字段转 native `__xime_user_update(id,text,custom_code,code_csv,commits,prefix)`（对裸表 `{text,code="..."}` 兼容映射 `code` 字符串→`custom_code`；Code 对象/数组→`code_csv`）；`update_entry(...,lang_name)` 需 loaded 且 `lang_name == language_->name()`；`update_candidate(candidate,commits)` 取 `GetGenuineCandidates` 逐项：Sentence 在语言相等时按 C++ 原文对每个 component 重复更新整句 entry（上游 bug 照抄），Phrase 语言相等才更新，其他类型跳过；`start_session`/`finish_session`/`discard_session` 调 native `__xime_user_transaction`（new/commit_pending/revert_recent）；`memorize(func)` 单槽覆盖，`__xime_run_memorize` 遍历 `__xime_memories` 只调用各 memory 当前 callback，空文本不回调（`CommitEntry::Save` 的 `!empty()`），回调错误 `log.error` 记录不中止。
  7. **CommitEntry**：`get/update_entry/update` 按 `CommitEntryReg`：`get()` 返回 elements；`update_entry` 与 `update` 检查 `memory` + user 存在且 loaded（无语言检查），`update` 逐个元素 `UpdateEntry(e, commit)` 且恒返回 true（即使更新失败）；元素来自 `__xime_new_commit_entry(memory, text)`（当前 harness 仍只给已提交文本单元素；真实组合 elements/code 见边界）。
  8. **会话字典命名**：`LuaRuntime::set_dictionary_named(dict, dict_name, user, user_name)`，schema 配置时传 `translator/dictionary` 与语言组件名；移除 runtime `set_user_db_path`（Lua 更新改走会话 dirty 落盘）。
- 验证：plugin-lua 更新 2 条旧影子测试（改用真实 dict fixture + 属性式 `ud.loaded/ud.name`、`mem.dict.name/loaded`）并新增 4 条：`memory_dictionary_iterator_and_decode_match_cpp`（查询/预测迭代/`iter()`/size/exhausted/`decode` 截断/字面字段）、`memory_user_lookup_update_and_transactions`（`lookup_words_cpp` 多音节精确前缀怪癖/语言拒绝/prefix 查询不命中/tick/事务回滚与提交/删除）、`memory_update_candidate_and_memorize_commit_entry`（Sentence/Phrase/Simple 门控、语言过滤、单槽 memorize、CommitEntry update/update_entry）、`memory_respects_enable_user_dict`；api `lua_memory_iterators_and_userdict_fields` 改默认 namespace（旧测试用 `"test"` namespace 依赖旧影子恒有 dict/user，C++ 下 `test/dictionary` 未配置即空）。golden **382 cases / 0 差异 / 13 登记 / 0 过期**；全量 **1232 passed / 0 failed**；fmt/clippy 通过；未提交 git。
- 已知边界（归 W3.7/后续）：① 迭代器为 eager 快照（观察值一致，非惰性 chunk 流；W3.7 调用协议再评估）；② Session `run_lua_memorize(text)` 仍只传提交文本构造单元素 CommitEntry，未带引擎组合真实 phrases/elements/code（对象三方法与记忆回调本身已对齐，真实多元素回传归 W3.7 调用协议/活对象回接）；③ `Dictionary`/`UserDictionary`/iterator 为 Lua 影子表 + native 共享状态，不是 C++ userdata 指针（`==` 语义与 GC 回收差异同 W3.3/W3.4 边界）；④ `UserDictionary::lookup_words` 引擎特化路径未改（`\x7fenc` 构造词条仍只由引擎翻译器路径处理）。

## D-137 W3.6：Reverse/OpenCC/Regex/UserDb/TableDb/DbAccessor 对齐 C++（2026-12-22）

- 背景：Lua 兼容层此前只有旧影子：`ReverseLookup`/`ReverseDb` 仅查 runtime 注册表且 `lookup_stems` 是 `lookup` 别名；`OpenCC` 构造走 `data_dirs` + 内置配置回退，未变化 `convert_text` 返回 nil 且缺 `random_convert_text`；`Regex` 非法 pattern 返回 nil、`is_match` 是子串匹配；`UserDb` 是内存表/简单 `key\tvalue` 文件，构造即「loaded」（`loaded()` 恒 true），无 `open/open_read_only/close`，缺 `_loaded/read_only/disabled/name/file_name`、`disable/enable`，`query` 只是内存/一次性数组且无 `reset/jump`，第二个参数缺失也接受；C++ 参考在 `librime-lua/src/types.cc`（`ReverseDbReg`）、`types_ext.cc`（`ReverseLookupDictionaryReg`/`DbAccessorReg`/`UserDbReg`）、`opencc.cc`（`OpenccReg`）、`librime/src/rime/dict/{reverse_lookup_dictionary,user_db,db,level_db,text_db,tsv}.cc`。
- 决定：
  1. **路径解析**：新增 `native/paths.rs`：读 Lua 全局 `__xime_user_dir`/`__xime_shared_dir`（`configure_search_paths` 注入），缺失回退 `data_dirs()[memory_id]`（`set_data_dir`），`absolute` 对齐 `std::filesystem::absolute`。`ReverseDb` 按 user 文件不存在且 shared 存在取 shared（`types.cc: COMPAT<Deployer>::new_ReverseDb`）；`UserDb`/`TableDb` 的 `FallbackResourceResolver::ResolvePath` 同样 user 优先/shared 回退；`Opencc` 依次 user/opencc、shared/opencc。
  2. **Reverse**：`reverses()` 改存 `Arc<ReverseDb>`；新增句柄注册表。`ReverseLookup(name)` 先取已注册（deploy 注入），否则从 user/shared `{name}.reverse.bin`（`storage::artifact_path` 兼容 `dir/build`）加载，失败 nil（C++ `make` 要求 `Create` 且 `Load()` 成功）；`ReverseDb(file)` 恒返回对象，加载失败/缺失时 `db=None`、`lookup` 空串（对齐 `ReverseDbReg::make` 忽略 Load 结果）。`lookup_stems` 真正查 `\x1fstem` 键。查询恒返回字符串。
  3. **OpenCC**：`Opencc(filename)` 严格按 user/shared `opencc/` 文件加载，不再回退 `BuiltinConfig`、不猜 `s2t` 名；失败记录 `lua Opencc error: [user|shared]/opencc/<file>` 返回 nil。全局提供 `Opencc`（C++ 名）并保留 `OpenCC` 别名。`convert_text/convert` 未变化返回原文本（原返回 nil），`convert_word` 直接返回 Lua 数组或 nil（去掉 `\x1f` 编码），新增 `random_convert_text` 调 `gears::Opencc::random_convert_text`（未变化原串）；`gears` 的 `Converter::random_convert` 改为委托该方法。
  4. **Regex**：作为本仓既有扩展按 `rime_api` 的 boost 语义对齐——非法 pattern 记录后返回带原因的 `LuaError`（对齐 W3.1 `compile_pattern`），`find/match` 为 `regex_search` 首匹配文本，`is_match` 改 `regex_match` 整串语义（`captures` 整串覆盖）。
  5. **UserDb/TableDb**：`dict::user_db` 增 `LevelDbUserDb::open_read_only`（`create_if_missing=false`；4.0 无只读选项，由 Lua 封装层只读态拦写）并把 `open` 的元数据改为 `meta_fetch("/db_name").is_none()` 才创建（对齐 `LevelDb::Open`/`TextDb::Open`）；新增独立 `PlainUserDb` 实现 C++ `UserDbWrapper<TextDb>` + `plain_userdb_format`：首行 `# Rime user dictionary`、`#@key\tvalue` 元数据（`/db_name`、`/rime_version`、`/db_type=userdb`）、`code\tphrase\tvalue` 条目；加载 trim_right、`#`/`#@`/`# no comment` 规则、`code` 无尾空格补空格、`row.size>=2` 且前两列非空否则跳过、value 第三列或空；保存 `formatter` 仅两段非空 key 才写并保留尾列空值；`open` 文件不存在即空库且不落盘直到修改，`open_read_only` 要求存在且失败不置只读，`close` 仅在 modified 时保存、清空；通用 `TextDb`/`UserDb` 不动以保持既有测试。native 重写 userdb 模块：`Backend::{Level,Plain}` + `read_only/disabled`；`UserDb` 构造不打开、未加载/只读拒写（`disable` 仅标志不拦读写，对齐 C++）；属性 `_loaded/read_only/disabled/name/file_name`（`file_name` 为绝对路径）；`disable/enable` 返回 nil、`open/open_read_only/close/update/erase` 返回 bool、`fetch` 返回 string/nil；未知 class 返回 nil、构造与缺参在 prelude 报参数错误。
  6. **DbAccessor**：native `query(prefix)` 导出全量有序快照 + 游标；`reset` 对齐 LevelDb 恒 true、TextDb `lower_bound != end`；`jump(key)` 同理；`next` 仅当游标键以 prefix 开头才返回，再推进；LevelDb 的 `prefix=="\x01"`（元数据查询）去掉 key 首字节，TextDb 不去；`iter()` 返回 `(next_func, accessor)` 通用 for 形态；查询未加载返回 nil（query 返回 0）。
  7. **测试**：plugin-lua 新增 5 条：`reverse_db_and_lookup_match_cpp_paths`、`opencc_global_matches_cpp_paths_and_methods`、`regex_global_matches_boost_semantics_and_errors`、`userdb_lifecycle_matches_cpp_semantics`（含只读打开与缺失库只读失败/重新 open）、`tabledb_plain_userdb_format_matches_cpp`（含加载补 code 尾空格、accessor reset/jump/iter、shared 回退与文件字节内容）；api 更新 4 条旧影子脚本：三个 UserDb 测试改 `UserDb(name, class)`+显式 `open/close`，`lua_opencc_and_regex_globals_work` 链接 `tools/oracle-fixtures/opencc` 到 `dir/opencc` 并用 `Opencc`，`reverse_lookup_returns_empty_without_database` 改为断言 `ReverseLookup("missing")==nil` + `ReverseDb` 缺失对象 lookup 空串。
- 验证：`cargo fmt --all -- --check`、`cargo clippy -p dict -p gears -p plugin-lua --all-targets --offline -- -D warnings` 通过；全量 **1237 passed / 0 failed**；golden **382 cases / 0 差异 / 13 条已登记 / 0 过期**。未提交 git。
- 边界：`ReverseLookup` 的 deployed staging 目录由 `storage::artifact_path` 的 `dir`/`dir/build` 近似；`DbAccessor` 为 query 时快照，不反映并发写；LevelDB 只读由 Lua 封装拦写（`rusty-leveldb` 无只读选项，底层仅 `create_if_missing=false`）；所有对象仍是 Lua 影子表 + native 句柄（非 C++ userdata 指针/GC 语义）；`Regex` 非上游 librime-lua 绑定，仅按本仓既有 API 对齐 boost 语义。

## D-138 W3.7：双向候选 wire 全字段 + 真惰性调用协议 + 组件生命周期（2026-12-22）

- 背景：Lua 调用链此前是「eager 收集 + 扁平候选重建」：translator/filter 一次性把协程 yield 收进 Vec，重建时只保留 `SimpleCandidate` 导致 Phrase/Sentence/Shadow/Uniquified 字段（entry/code/spans/word_lengths/type/preedit）丢失，`lua-select` 学习因 `code()` 丢失不写 userdb；filter 不传第三参 CandidateList，Lua→Rust 只有旧六字段编码；`init_component` 用 `pcall` 吞掉 init 错误，组件 Drop 不调 fini，同一模块多实例共享一个 env。
- 决定：
  1. **双向 wire**：Rust→Lua 候选 token 扩为 `entry` 10 字段（text/comment/preedit/weight/quality_len/commit_count/custom_code/remaining_code_length/matching_code_size/code ids）、Simple 加 preedit/code、Phrase/Sentence 加 code_string；Lua→Rust `__xime_encode_candidate_wire` 按同序编码候选状态并完整解码成 engine `CandidatePtr`（新增 `SentenceCandidate::restore`、Shadow/Uniquified 边界覆盖），translator/filter/processor 所有路径统一走该 wire；native 词条编码同步 10 字段。
  2. **真惰性协程**：translator 在 Lua 侧注册 pending 状态（`begin/step/release`），创建即预取首候选，之后 peek/next 才 resume；filter 使用流式 `FILTER_NEED_INPUT` 协议，先不带输入推进、脚本请求输入时才拉上游，`apply` 预取首个候选；非 Candidate yield 与 Lua error 都按 C++ `LuaTranslation::Next error(2): ...` 记录并耗尽，不再接受普通 Lua 表。
  3. **filter 三参数**：`func(translation, env, candidates)` 传入不透明 CandidateList 标记对象（用于转发嵌套 filter 的 `apply(inp, cands)`），不暴露内部内容（对齐 C++ 未注册 userdata 指针语义）。
  4. **初始化与组件 env**：`__xime_component` 按 C++ Ticket 语义解析 `klass@alias`、`*require` 与子表，`env.name_space` 取 alias 或处方名；`init_component` 记录 autoload/sub-table/init/func type 错误到 `log.error`；每个组件实例按唯一 env key 存取 env，`fini`/`tags_match`/`func` 绑定该实例。
  5. **生命周期**：四类组件 `Drop` 调用对应 `fini_component` 并输出 `Lua{Filter,Translator,Segmentor,Processor}::~... of <namespace> error(2): ...`；`LuaTranslation`/`LuaFilterTranslation` drop 触发 GC 节拍（256 取模全量 collect，其余 `collectgarbage("step",32)`）；`run_lua_memorize` 可接收真实 PhraseEntry components 构造成 CommitEntry elements。
- 验证：plugin-lua 67 passed（新增 5 条覆盖惰性、字段保留、第三参、独立 env/fini/init 日志、非 Candidate 拒绝与 CommitEntry elements）；api 177 passed（`schema_lua_translator_adds_candidates` 改用真实 Candidate）；golden **382 cases / 0 差异 / 0 登记 / 0 过期**（清空全部 13 条 W3.7 登记）；全量 workspace 测试通过；fmt/clippy 过。未提交 git。
- 边界：Context/Menu/Segment 写操作与 notifier 仍为影子表（W3.8）；Component.Processor/Segmentor/Filter/ScriptTranslator/TableTranslator 高级桥接与 sample/wanxiang 兼容归 W3.9；Lua 侧 `Translation(func,...)` 的 `__gc` 节拍未单独挂 metatable。

## D-139 W3.8：Lua 通知器直连真实 Engine Context + 状态双向同步（2026-12-22）

- 背景：W3.7 前通知器是 Session 在若干点手动 `fire_*` 的全局影子：只同步 last env、update/commit 等状态常为旧值，option/property/delete 在部分路径漏发，Lua 侧 `ctx:set_option/set_property/clear` 只改影子不回写 Engine，context 的候选菜单/选中项/options 读取不可靠；schema 装配对 processor/filter 存在重复 init。
- 决定：
  1. **快照同步**：`LuaRuntime::sync_context(&Context)` 序列化 input/caret/segments（含 status/tags/selected_index/prompt/段菜单候选）/context 菜单候选与高亮/options/properties/commit history/commit text 到 Lua；prelude 原位刷新共享 options/properties、构建静态 Menu 视图，并据此提供 `has_menu`、`get_selected_candidate`、`get_commit_text`。
  2. **直连通知链**：Session 在 schema 装配末尾为每个 runtime 连接真实 Context 的 update/select/commit/delete/option/property/unhandled_key 回调（回调先 sync_context 再 fire Lua notifier）；切换 schema 时按保存的连接 id 断开；`set_input` 内引擎 context.set_input 的中间 update 用 `AtomicBool` 暂缓，组合完成后手动同步并触发最终 update；移除重复的手动 fire。
  3. **写回队列**：Lua `set_option/set_property/clear/clear_transient/input 编辑/highlight` 与既有 select/delete/confirm/commit action 进入自定界 ContextOps wire 队列；processor 路径在 `&mut Context` 上立即应用，其他路径由 Session/facade 的 `drain_lua_writes` 在安全点应用；应用期间屏蔽该 runtime 的直连回调，避免与 Lua 本地通知重复；回调后对 shadow `ctx.input` 做差异收集为 `set_input` op。
  4. **实例 env 生命周期**：schema 为每个 Lua 组件条目生成稳定 env key，装配时 `init_component_keyed` 一次，组件工厂使用 `bound` 复用该 env（processor/filter/translator/segmentor），修复通知器注册过晚与 shadow/engine filter 重复 init。
  5. **选项/菜单/选中项与 super**：translator/filter/processor/segmentor 调用前同步完整 Context；`super()` 位为 X11 `1<<26`（延续 W3.2 修正）并加入 processor 提交验证。
- 验证：api 179 passed（新增 W3.8 通知/写回/super 两条），plugin-lua 67 passed，全 workspace 测试通过；golden **382 cases / 0 差异 / 0 登记 / 0 过期**；fmt/clippy 通过。未提交 git。
- 边界：Context 仍是影子表 + 队列回写，非 C++ userdata 指针同步重入；回调内 select/confirm 在安全点应用；W3.9 继续处理 sample/wanxiang 高级组件桥接。

## D-140 W3.9：万象兼容清单、Component 桥接与高级脚本运行面（2026-12-22）

- 背景：W3.8 后 Context 已有通知器与写队列，但高级万象脚本仍暴露缺口：`algo` 正则仅支持 Rust `regex`（lookaround 万象模式被拒）；`Segment.prompt` 因原表自带 `prompt` 键绕过 `__newindex` 无法回写；空输入影子仍伪造段；`commit_history` 无 `iter`/丢类型；`Composition:add_segment` 不回写（user_predict 预测 panel 无法翻译）；组件 init 时 property/option 写入在首次同步丢失；`Component.*` 仅有一个字典查询 stub；通知器 pcall 吞回调错误。
- 决定：
  1. **正则**：`algo` 依赖切 `fancy-regex`（支持 lookaround/反向引用），`Transformation` 用 `try_replacen`、`Erasion` 用 `is_match` Result 语义；保留 Boost `\l`/`\u` 翻译与替换 `$N` 规范化。
  2. **Segment/Context 语义修正**：`segment.prompt` 存 `_prompt` 经 `__newindex` 队列 `segment_prompt` 回真实段；`clear_non_confirmed_composition`/`refresh_non_confirmed_composition` 按状态移除未确认段并通知；`__xime_make_env("")` 保留既有测试语义而 `sync_context` 空输入不造 fallback 段；`commit_history` 同步类型，`iter()` 对齐 C++ 反向迭代协议返回 `(cursor, record)`；`engine:process_key` 队列合成键；`Composition:add_segment` 发 `add_segment` op。
  3. **写回与重组**：`apply_context_ops` 返回组合是否变化；Session `drain_lua_writes` 在组合变化时重新 `engine.compose()` 并从末段菜单同步 context 菜单（让空段 panel 的 Lua translator 候选进入菜单）；schema 装配前 `mark_attached` 并在 switch 结束 drain，确保 init 期 property/option 写入落到真实 Context（user_predict session property）。
  4. **Component/sample 桥接**：prelude 实现 `Component.Processor/Segmentor/Filter/Translator/ScriptTranslator/TableTranslator` 参数规范（3/4 参、schema 覆盖、`klass@alias`）、`Component.Translator` 字典查询/属性/回调方法、常见 processor 行为（speller/selector/editor）、filter（single_char/uniquifier/passthrough）、segmentor passthrough；`Switcher` 补 `attached_engine/user_config/is_auto_save/select_next_schema/process_key/activate/deactivate`；未知组件记录 `error creating ...` 返回 nil。
  5. **错误可见性**：通知器 `fire` 与 commit notifier `pcall` 失败记录 `Context::Notifier error(2): ...`；万象全脚本测试替换 `log.error` 捕获断言初始化零隐藏错误；坏 init/缺失模块测试验证真实错误文本。
- 验证：新增 `wanxiang_compat_test`（含专项/真实包），`component_compat_test` 2 条，api `wanxiang_compat` 8 条；`tools/wanxiang_acceptance.sh` 通过；`WANXIANG_LUA=/tmp/wx-new/lua` user_predict 学习/预测通过；synthetic golden **382 / 0 / 0 / 0**；全 workspace 测试通过；fmt/clippy 通过。未提交 git。
- 边界：Context 仍为影子表+队列回写；Component.Processor/Segmentor/Filter 仅模拟 sample 常用子集，非完整原生 gear 指针；user_predict v18.4+ 依赖包内更新版 wanxiang.lua helper；旧万象包无 user_predict 测试显式跳过。

## D-141 W4.6：查询接口与 chunk 优先队列对齐（2026-12-23）

- 背景：`Dictionary` 查询只有 `lookup(graph,start,blacklist)`/`lookup_limited`，缺 `predict_word`（脚本译者无法触达长码词条预测桶）、`initial_credibility`、`min_end_pos` 与多起点 `LookupAll`；`lookup_inner` 逐表收集后按权重整桶排序再拼接，跨扩展 pack 不共用同一优先队列，且丢失同一 accessor 内的原始顺序；`LookupWords` 把多张码表合并进一个 chunk，且把 `exact` 误写为 `matched_length == code.len()`。`UserDictionary::lookup_phrases` 也没有 `initial_credibility`/`min_end_pos` 选项。
- 决定：
  1. `storage::Table::query_with_min_end_pos` 承接 `min_end_pos`（`query` 委托 0）；`Dictionary::lookup_full` 透传 `predict_word`（`match_extra_code` 允许在 `interpreted_length` 处预测剩余长码）、`initial_credibility`（叠加到 chunk 词条权重）、`min_end_pos`（过滤终点旧桶）。
  2. 新增 `Dictionary::lookup_all`：用 `Table::query_multi` 一次多源 BFS 收集全部起点；`min_end_pos != 0` 时按 `max_span * 3` 计算 `min_start_pos` 裁剪起点；结果结构为 `BTreeMap<i32, BTreeMap<i32, Vec<DictEntry>>>`（start → end → entries），过滤空桶。
  3. 统一 `LookupChunk`（entries/cursor/order/remaining_code_len/matching_code_size/code_size），比较器按参考 `compare_head_entries`：精确在前 → 剩余码长度升序 → `credibility+weight` 降序 → 插入序。`Dictionary::lookup/lookup_all` 每个终点收集各表 chunk 进入单一队列并全部堆序输出；`LookupWords` 每个 `(匹配键, 拼写, 码表)` 一个 chunk，保持首个 chunk 原序输出、其余走堆序；黑名单/去重在取出阶段过滤（不改变首 chunk 退化语义）。
  4. `to_dict_entry_with` 接收显式 credibility；查询路径词条 `remaining_code_length` 仅由 `LookupWords` 的剩余码（`~` 注释）填写，长码预测通过 `matching_code_size < code.len()` 标记；`ScriptTranslator` 透传 `predict_word`，候选类型改用 `entry.is_predictive_match()` 判 completion。
  5. `UserDictionary::lookup_phrases_with_options` 增加 `initial_credibility`/`min_end_pos` 参数（现有 `lookup_phrases`/`lookup_encoded_phrases` 委托默认值）；`start_pos >= interpreted_length` 直接返回空；DFS 对精确/预测桶按 `min_end_pos` 过滤。
- 影响/验证：新增 `crates/dict/tests/dictionary_query_test.rs` 4 条覆盖多起点分组/min_end_pos 与单起点一致、`predict_word` 五音节长码预测桶与权重叠加/黑名单、跨 pack 单一队列（高10→中5→低1）及 `LookupWords` 首 chunk 主表先出、用户词典选项；synthetic golden **382 cases / 0 差异 / 0 登记 / 0 过期**；全 workspace 测试 **1251 passed / 0 failed / 32 ignored**；fmt/clippy 过。分支 `w4-dict-storage`；未提交 git。

## D-142 W4.1–W4.5/W4.7–W4.9：词典编译、编码、缓存、纠错、内存模型、用户库与持久化收口（2026-12-23）

- 背景：W4.6 后其余工作包仍存在多处与参考实现不等价：`DictCompiler` 递归收集 import、不处理 `%`/`vocabulary`/preset 权重、把 encoder/阈值套到显式词条、缺 staging 与 reverse DictSettings；缺 `ScriptEncoder`/短语 DFS 上限与 5% 总权重阈值；Syllabifier 缓存是假全量重算；纠错是候选枚举而非 Darts 状态搜索、v4 Prism 上限 0；Prism 共享缓存 `Box::leak` 永久泄漏、Table 查询克隆整页、长词条丢 credibility/quality_len；用户库 dirty 落盘前清除、无 WriteBatch、事务无 3 秒窗口、encoded code 带前缀、缺只读/禁用；LevelDB 元数据缺 user_id、备份/恢复混用 TableDb 与 plain 格式、恢复未保留旧库。
- 决定：
  1. **编译器/编码**：`expand_dict_files` 只展开根词表一层 `import_tables`（跳过自引用），checksum 按展开文件+自定义 `vocabulary` 词表；内部 `CompileState` 按参考流程收集行/columns/stems，权重百分比/空权重回落 preset，`preset max/min` 仅过滤 preset 词条，显式词条不被 encoder/阈值改写，空编码行与 preset 走 encoder；table/prism/reverse 写同目录临时文件后 rename；规则编码词典把 header YAML 写入 reverse.bin（`ReverseDb::build_codes_with_settings`/save settings 字段）。`algo::encoder` 新增 `ScriptEncoder`、`TableEncoder::encode_phrase`、`significant_encodings`，`max_phrase_length` 封顶 32，排除规则整串匹配；`EntryCollector` 增加 `ScriptPhraseEncoder` 并复用同一接口。
  2. **Syllabifier/纠错**：实现真正 `TryExtendSyllableGraph`（缓存图在剪枝/补全前快照；仅纯数字且无 corrector/strict/数字分隔符入缓存；旧顶点按缓存类型重入队续跑 BFS；指纹/分隔符/选项变化回退全量；新边合并 type 取小），共享剪枝/补全逻辑。`NearSearchCorrector` 改为 Darts 状态 BFS（阈值/邻键/多位置替换/最小距离），`Darts::traverse_to` 支持定长前进；Syllabifier 只接受 normal 且非纠错描述符并将纠错 credibility 固定 -4.60517；`Prism::effective_max_key_length` 处理 v4 缺字段；新增 `EditDistanceCorrector`（伤删 trie + tips、RestrictedDistance/LevenshteinDistance）。
  3. **二进制/内存**：`Prism<'a>` 持有自身镜像 `Vec<u8>`（保留 PhantomData 生命周期兼容），移除 `PRISM_BYTES`/`Box::leak`；Table 节点/长词条用 `Arc<[T]>`，accessor 克隆 Arc，`Table::load` 直接 fs::read；修复 `TableAccessor::from_long_entries` 传入累计 credibility/quality_len。C++ 交叉测试验证 Rust table/prism/reverse/pack 被参考实现加载与查询。
  4. **用户库**：`UserDbValue`/`StoredEntry` 保持读时衰减本地化（不改 stored dee/tick）；`sync_to_leveldb` 通过 `LevelDbUserDb::write_batch`（WriteBatch）原子写入并在成功后确认 dirty，失败保留；后台写线程 `drain_dirty_entries`（不移除）→成功后 `confirm_dirty_entries`（仅当前 packed 值等于已落盘值才清）；`new_transaction` 确认旧快照，3 秒窗口限制 `revert_recent_transaction`，回滚比较当前/快照重建 dirty；`load_from_leveldb` 不标脏；encoded 词条存储 code 去 `\x7fenc\x1f`、`lookup_words` 普通词在前/encoded 在后（各自按权重降序）；新增 `readonly`/`disabled` 标志门控 load/lookup/update。
  5. **持久化互操作**：`LevelDbUserDb` 增加可选 `user_id`（with_user_id，缺 `/db_name` 时写 `/user_id`；已有元数据不覆盖），Session/API 同步与恢复传 name/user_id；实现 `uniform_backup`/`uniform_restore`/`merge_restore`（UserDbMerger 衰减/max commits/dee/tick）与 plain userdb 文本 helper；`UserDictionary::export_plain_tsv`/`import_plain_tsv`；`UserDictManager::backup/restore`、C API backup/restore、`XimeApi::import_user_dict_file`/`restore_user_dict_file` 按 plain 格式处理并把恢复结果合并回 LevelDB；`user_dict_recovery` 损坏库改名为 `.userdb.old` 后重建并支持 plain 快照恢复。
- 影响/验证：新增 `compiler_w4_test.rs`（import 一层/校验和、preset+% 权重、preset 过滤范围、encoder 作用范围/排除、reverse DictSettings）、`w4_cpp_cross_test.rs`（Rust 编译 → C++ 加载/查询/纠错 → C++ 写 userdb → Rust 读取/recovery → Rust 同步 → C++ 再读）、`user_dictionary_test`/`user_db_test`/algo 测试更新；synthetic golden **382 cases / 0 差异 / 0 登记 / 0 过期**；全 workspace **1270 passed / 0 failed / 32 ignored**；fmt/clippy 通过。分支 `w4-dict-storage`；未提交 git。
- 已知边界：Table 仍保留原始文件字节+解析结构（页共享已去克隆）；LevelDB 只读在封装层拦截；跨设备 `Synchronize` 目录遍历/legacy tsv 升级仅通过 recover_uniform 路径覆盖；correction 的 mlp/几何侧已由既有插件测试覆盖。


## D-143 W5：C API/JNI/配置/部署/Levers 收口与 ABI 决策（2026-12-23）

- 背景：W4 完成后 W5 仅有基础 C API/JNI 框架，缺少会话隔离、提交队列、维护线程/部署任务、配置 ABI 严格语义、Levers 写入/词库互操作与 JNI 空实现替换；用户先落地 WIP 后需与参考实现（`Xime/app/src/main/jni/librime` + `librime_jni/rime_jni.cc`）逐项对齐。
- 决定：
  1. **会话与提交**：`XimeApi` 的 option/property/status/page_size/input 均按 `session_id` 读写并更新 `last_active`，`cleanup_stale_sessions` 回收 5 分钟不活跃会话；Session 增加累积 `commit_buffer`，所有上屏入口统一追加，`get_commit` 读完即清，C API `commit_composition` 与 raw commit 区分；修复同键 Context 提交与 ShapeProcessor sink 的追加顺序（全角数字 golden `．２` 对齐）。
  2. **Context/C API**：`get_context` 提供 preedit/光标/选区/commit preview/select_keys/select_labels/分页候选；`candidate_list_*` 跨页快照，`candidate_list_from_index` 按参考 `index-1`；`get_candidate_preview`/`simulate_key_sequence`/`change_page`/highlight/delete/state label 全量；`config_open`/`schema_open` 仅 staging→prebuilt 回退（缺失返回空配置），`user_config_open` 读写 `user.yaml` 并关闭时自动保存；标量按参考严格 `GetBool/GetInt(0x)/GetDouble`、`SetDouble` 用 `%.6f` 文本；签名按参考写 `signature/*` 与 ctime 风格时间。
  3. **维护与部署**：新增 `maintenance.rs` 异步线程、running/join/finalize 与 deploy 通知；`deploy/tasks.rs` 实现安装信息、修改检测、配置/方案编译、预构建（仅 shared）、prebuilt symlink 清理、用户词升级/同步、配置备份、垃圾移入 trash、旧日志清理；未知任务与需参数 `run_task` 返回 false；`workspace_update` 对齐调用 config_file_update/symlinking/deploy。
  4. **Levers 与词库**：`c_api_levers.rs` 按参考加载 staging/prebuilt 基配置与 custom，写 `patch/`、单选组与 `customization` 签名；`select_schemas` 更新选择列表；`set_hotkeys` 按上游 TODO 返回 false；`backup/restore/export/import` 直接走真实 LevelDB/plain 快照：export 校验 `/db_type=userdb`，import 合并已有库并按 `UserDbImporter`（正 commits 取大/dee 取大、负值作删除标记），restore 校验 `/db_type` 与 `/db_name` 后按 `UserDbMerger` 合并；backup 在 `/user_id` 不匹配时重建元数据；`UserDictionary::import_tsv` 对齐合并语义。
  5. **JNI**：替换原恒值/空实现的 ASCII 切换、维护、同步、T9 补丁、模块查询、页面大小、初始化 traits 与用户词库操作（操作前后销毁/重建会话并恢复方案以释放 LevelDB 句柄）；`nativeSetPageSize` 保存方案覆盖；`nativeCommit`/`getComposition` 按 `RimeGetCommit` 读清；`nativeGetCompositionCommitCode` 取 script text 去 prompt；宿主 JNI 冒烟改为 `user.yaml`/`t9_digit_user.userdb` 与读清语义。
  6. **ABI 决策（W5.9）**：不提供 `rime_get_api/rime_api.h` 二进制替换与 `rime_*` 符号；保留现有 `Xime*` 命名与镜像字段顺序的版本化函数表，以 C harness/`w5_api_test` 保证符号语义与调用结果一致；Android/宿主侧通过自有 JNI 使用。若未来需要 drop-in，可按该函数表新增兼容入口而不改动现有 Xime 扩展。
- 验证：`cargo test --workspace --offline --no-fail-fast` 全过（1277 passed / 0 failed / 32 ignored）；synthetic golden **382 / 0 差异 / 0 登记 / 0 过期**；`tools/c_api_smoke.sh` 通过；fmt/clippy 通过；本机无 `javac` 未执行宿主 JNI 冒烟。未提交 git。
- 边界：JNI 宿主 JVM 与 Android 交叉编译需在带 JDK/NDK 环境补跑；`Xime*` C ABI 非上游同名符号二进制替换；context/Deployer 自研架构与上游内部实现仍有结构差异，以 API 可观察行为为准。


## D-144 W6：Octagram 编码兼容、二进制互操作、生命周期与资源共享（2026-12-28）

- 背景：D-003 已决定保留参考 fork 的编码行为，但 Rust 实现此前在第二循环加了 `u <<= 7`（与参考向量不一致），扩展区/假名/西里尔/emoji/标点等非 CJK 主区 `.gram` 无法命中；`GramDb::open` 复制整文件且每会话重复加载；切方案到无 grammar/缺失模型时旧 grammar 残留，且无模型方案跳过 `Octagram`（缺省惩罚 -13.8155 而非参考 -12）；构建路径含 `expect`/`unwrap`。
- 决定：
  1. **编码**：`encoding::encode` 逐字节复刻参考 fork（CJK `[0x4000,0xA000)` 两字节分支；其余多字节字符重复写同一 7 位组，含参考既有碰撞），不默认修正该行为（D-003）；`cpp_encoding_vectors_match_reference` 覆盖 CJK/扩展区/假名/西里尔/Hangul/emoji/标点/ASCII 与空字符。
  2. **二进制互操作**：`GramDb::open` 保持 `Rime::Grammar/1.0` 布局校验；`GramDbBuilder::build/build_text` 改返回 `io::Result` 并去掉 `expect`/`unwrap`；C++ 交叉测试用 `build_grammar` 产物 → Rust 与 Rust 产物（1031 条，含 1024 条 CJK 填充）→ C++ `GramDb::Lookup` 双向验证，`tools/oracle` 增加 `probe-encode`/`probe-gram-lookup` 本地探针；`tools/oracle/build.sh` 同步构建 `build_grammar`。
  3. **Poet/生命周期**：参考注册 `grammar` 组件后每个方案的 Poet 恒持有 Grammar 实例；Rust 切方案时清空旧 `session.grammar` 与共享资源 grammar，再按新配置创建 `Octagram`（db 仅在 `grammar/language` 对应文件成功打开时有值；无语言/缺失/损坏均 db=None，`Query` 返回 `non_collocation_penalty` -12），Poet 增量缓存沿用 grammar 对象身份；`grammar_lifecycle_clears_and_falls_back` 覆盖切换/恢复/损坏降级。
  4. **资源**：`GramDb` 保存只读 `MappedFile`（不再把整文件 `to_vec` 成堆内存；Darts 单位数组仍为解析后的 `Vec<u32>`）；`GramDb::open_shared` 以（路径、长度、mtime）为键做进程内弱引用缓存，跨会话共享且最后一个引用释放后自动回收；`Octagram` 持 `Arc<GramDb>`，schema 加载走 `open_shared`。
- 验证：`cargo test --workspace --quiet` 140 个测试目标 0 failed；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings` 通过；合成 golden **382 cases / 0 差异 / 0 登记 / 0 过期**；`plugin-octagram` 6 单测 + 2 C++ 交叉测试通过。
- 边界：W6.6 可选 `build_grammar` CLI 未实现；Darts units 仍拷贝（未做零拷贝 mmap 视图）；本地 oracle 探针位于 gitignore 的 `tools/oracle`，无 oracle 环境交叉测试自动跳过；未提交 git。

## D-145 W6.6：`build_grammar` CLI 与金文件（2026-12-28）

- 背景：参考仓库的 `build_grammar` 仅支持 `build_grammar [language]` + stdin 空白分隔 `key value`，出错时缺少明确退出码与校验；W6.6 需要可用的 Rust 工具与可回归金文件。
- 决定：
  1. 在 `plugin-octagram` 增加二进制 `build_grammar`，默认行为对齐参考：位置参数语言缺省 `zh-hant`，默认输出 `<language>.gram`，输入 `key value` 对；额外支持 `-i/--input`、`-o/--output`（含 `--name=value` 形式）与 `-h/--help`。
  2. 输入契约：空白分隔成对读取，key 非空、value 必须解析为有限正 `f64`，否则在写文件前报错；退出码 0 成功、1 读取/解析/构建/写入错误、2 参数错误；空输入允许并生成可打开的空库。
  3. 编码、排序、`ln(weight) * 10000` 分值转换均由 `GramDbBuilder::build_text` 负责，不新增第二套实现；重复 key 沿用 `DartsBuilder` 稳定排序后首条生效（参考 C++ 行为在该输入下未定义，不复制）。
  4. 金文件：`crates/plugin-octagram/tests/data/build_grammar_input.txt` → `build_grammar.golden`，测试覆盖 stdin、文件输入、缺省语言、查询语义与错误路径。
- 验证：`cargo test --workspace --quiet` 142 个测试目标 0 failed；fmt/clippy 通过；`build_grammar_cli_test` 2 项通过。
- 边界：`.gram` 与 C++ `MappedFile` 产物不逐字节相同（元数据对齐/保留区不同），互操作以查询语义为准（W6.2 交叉测试）；未提交 git。

## D-146 W7.1：PinyinMap 对齐参考实现（2026-12-28）

- 背景：Rust `pinyin_map` 仅有 404 个音节且顺序与参考不同；`first_syllable_options` 按音节表遍历 + `starts_with` 导致长度/顺序/回退均与 C++ 不一致（如 `54` 漏掉单字母回退、包含长于输入的前缀音节）；`greedy_split` 自写最长前缀；`pinyin_to_digit_code` 不处理声调、不丢弃标点、无缓存，且 `right_commit_utils` 另有一份简化实现。
- 决定：
  1. `PINYIN_LIST` 与参考 `PinyinList()` 同序补齐为 413 项（缺 9 个：`chua/den/dia/fiao/kei/lo/nun/rua/tei`），用 `OnceLock<HashMap<String, Vec<&'static str>>>` 预建 `code→音节组`。
  2. `first_syllable_options` 严格移植参考：`len` 从 `min(6, digits.len())` 递减到 1，用 `digits.get(..len)` 查精确码组（非字符边界跳过），组内按表序去重、`push` 后即检查 `max_results`（从而 `max_results=0` 时精确组返回 1 项、否则为空）；不足时再按首键数字字母表回退去重。`greedy_split` 每轮取 `first_syllable_options(remaining,1)[0]` 并按 `digit_length` 推进，步长非正/非字符边界安全停止。
  3. `preedit::tone_to_ascii` 改为参考的精确 Unicode 码点表；`normalize_pinyin_comment` 保持仅保留 ASCII 字母（转小写）、空格、声调映射到 ASCII；`pinyin_to_digit_code` 先归一化，空串或含空格（无法映射）返回 `None`，成功结果缓存于 `OnceLock<Mutex<HashMap<String, String>>>`，失败不缓存。
  4. `right_commit_utils::pinyin_to_digit_code` 改为委托 `pinyin_map` 实现（参考所有模块共用 `T9PinyinMap::Instance().PinyinToDigitCode`）。
  5. 新增 oracle 批处理探针 `probe-pinyin-map` 与金文件 `tests/data/pinyin_map_golden.tsv`；交叉测试在 oracle 存在时穷举 1..4 位数字的 options/greedy 及边界，缺失则跳过。
- 验证：`cargo test --workspace --quiet` 144 个测试目标 0 failed；fmt/clippy 通过；合成 golden 382 cases 0 差异；PinyinMap 金文件 2041 例与 9583 例 C++ 实时差分通过。
- 边界：`panel_state::get_first_syllable_options` 接入完整列表留待 W7.7；`LettersForDigit` / `PinyinList` 未单独暴露公开函数；未提交 git（分支 `w7-t9`）。

## D-147 统一 Rust 工具链到 1.101.0（2026-12-28）

- 背景：本地 Rust 1.100.1、CI `stable` 1.101.0，导致新版 `clippy::manual_range_patterns` 等 lint 只在 CI 暴露（字符 OR 模式 24 处、`items_after_test_module` 1 处）。
- 决定：
  1. 仓库根新增 `rust-toolchain.toml`：`channel = "1.101.0"`、`components = ["clippy", "rustfmt"]`，本地 `cargo`/`rustc` 由 rustup 自动切换到固定版本。
  2. CI 顶层新增 `RUST_TOOLCHAIN: "1.101.0"`，全部 job 由 `dtolnay/rust-toolchain@stable` 改为 `dtolnay/rust-toolchain@master` + `toolchain: ${{ env.RUST_TOOLCHAIN }}` + `components: rustfmt, clippy`；test job 增加步骤校验 `rust-toolchain.toml` 的 `channel` 与 `RUST_TOOLCHAIN` 一致，防止漂移。
  3. 按 1.101.0 lint 修正代码：`pinyin_map.rs` / `digit_userdict_core.rs` 字符 OR 模式改为范围；`crates/storage/src/mapped_file.rs` 的 `mod tests` 移到文件末尾；`right_commit_utils` 旧重复映射已由 W7.1 删除。
- 验证：固定工具链下 `rustc 1.101.0`、`cargo clippy --version = 0.1.101`；`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet`（144 个测试目标 0 failed）全部通过；CI YAML 语法解析通过。
- 边界：升级 Rust 版本时需同步修改 `rust-toolchain.toml` 与 CI `RUST_TOOLCHAIN`（CI 校验会拦截不一致）；本地需已安装对应版本或允许 rustup 自动下载。

## D-148 W7.2：T9 消费计算对齐与真实 RIME 候选查询（2026-12-28）

- 背景：Rust `right_commit_utils` 用 `char::is_whitespace`/Unicode 空白切词与 C++ 仅 5 个 ASCII 分隔符不一致；`compute_consumed_digits_from_pinyin` 末尾用自写双字母表近似贪婪回退（如 `96636` 返回错误位数）、状态与边界不齐；真实 RIME 候选的 `end()`/`code` 与派生拼写消费从未查询，JNI 只把 host comment 交给本地计算。
- 决定：
  1. `parse_syllables` 逐字节按 `' ' | '\t' | '\'' | '\n' | '\r'` 切分，token 含 ASCII 字母才保留；`compute_consumed_digits_from_pinyin` 用字节前缀比较，多音节首音节失败返回 `NoMatch/0`，末尾回退用 `pinyin_map::first_syllable_options(segment, 1)` 首项长度（无项返回默认 `NoMatch`）。
  2. 新增 `count_digits_in_prefix` 复刻 `QueryRimeConsumedDigits` 的 `end()` 换算（`min(end, input.len())` 字节内统计 `'0'..='9'`）。
  3. API 新增 `T9RimeCandidate` 与 `t9_query_rime_candidate`：遍历当前上下文各段已准备候选，用归一化 comment 与可选 text 双条件匹配 genuine 候选，返回 `end()` 换算消费位数、`code`、文本、`is_t9_user`；`processor::right_commit` 接收 `rime_consumed_digits` 参数并优先使用，JNI 调用查询后传入（查询不到保持本地计算）。
  4. 金文件 + oracle 批处理探针 `probe-right-commit-utils` 与可选实时差分覆盖 857 例；API 回归用真实 T9 派生拼写 schema 验证无分隔/分隔/声调/同注释多文本。
- 验证：plugin-t9 全测通过；api_session_test 181 passed / 1 ignored；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：`is_t9_user` 标记已捕获，用户词整段消费策略分支随 W7.4/W7.9 落地；候选 `code` 仅取 `Candidate::code()`，W7.6 补 t9_filter Phrase 码缓存回退；未提交 git（分支 `w7-t9`）。

## D-149 W7.7：面板状态对齐参考（2026-12-28）

- 背景：Rust `panel_state` 在 `unassigned` 非空时保留旧选中态，`panel_digits` 回退层级与参考不一致，`get_first_syllable_options` 仍用首键字母占位，JNI 面板可能显示与引擎状态不同的选项。
- 决定：
  1. `get_left_panel_state` 中 `unassigned` 非空时清空 `selected_pinyin` 与 `selected_digit_length`。
  2. `panel_digits` 按参考顺序多级回退：`unassigned → selection_candidate_digits → separator_consumed_digits`。
  3. `get_first_syllable_options` 委托 `pinyin_map` 完整音节列表，输出 `pinyin|len` 项，移除旧占位实现。
- 验证：`t9_panel_state_test` 增加 4 项断言通过；全 workspace 测试 147 个测试目标 0 failed；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：JNI 视图层字段映射保持现有宿主结构；跨轮状态序列差分留在 W7.11；未提交 git（分支 `w7-t9`）。

## D-150 W7.8：DateTranslator 触发词与插入位置对齐（2026-12-28）

- 背景：中文触发词表与参考字段不一致（preedit/digit_code/short_code/delim 值错误），本地 `pinyin_to_digit_code` 将空格与 `'` 当作字符处理，日期候选在真实 Translator 合并排序时未按参考 `idx` 插入。
- 决定：
  1. 中文触发词表改为参考字段：preedit `"j t"`、digit_code `"5468426"`、short_code `"518"`、short_code_delim `"5'8"` 等。
  2. 本地 `pinyin_to_digit_code` 去除空格与 `'` 后按 ASCII 字母映射，与 T9 数字码一致。
  3. API 侧 `T9DateTranslator` 使用 `T9DateTranslation { inner: FifoTranslation, idx }`，`compare` 按 `previous.len() < idx - 1 → 1 else -1` 决定插入位置，跳过前置候选数。
- 验证：`t9_date_translator_test` 4 项通过；API `t9_date_translator_idx_controls_insert_position` 与 `t9_date_translator_inserts_date_candidates` 通过；全 workspace 测试 0 failed；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：农历别名覆盖以参考触发词表为准，未额外扩展参考之外的别名；未提交 git（分支 `w7-t9`）。

## D-151 W7.10：T9 schema 补丁核对与测试（2026-12-28）

- 背景：JNI `ensure_t9_schema_patches` 与参考 `DoEnsureT9SchemaPatches` 逐行核对时需要确认托管块、packs 修复、pack 字典创建与 `need_deploy` 返回值完全一致，且此前无自动化测试覆盖写入行为。
- 决定：
  1. 对照参考修正 schema 文件查找语义：找到（即使内容为空）即停止探查后续扩展名/目录，与 C++ `ReadFileToString` 命中即 `break` 一致。
  2. 抽出 `ensure_t9_schema_patches_in(schema_id, user_dir, shared_dir)`（JNI 入口负责读取全局目录并转发），便于隔离测试；wrapper 不再在锁获取上 expect。
  3. `crates/jni/src/lib.rs` 新增 6 项测试：非 T9 跳过、T9 组件注入与幂等、`schema_id` 字段判定及 preedit filter 默认 true、畸形 packs 修复并创建 `user_<id>.dict.yaml` 与 `table.bin` 缺失返回 true/存在返回 false、旧补丁迁移入 `# >>> xime:t9` 块、损坏导入词库块修复落盘。
- 验证：`cargo test -p xime-jni` 8 passed；全 workspace 147 个测试目标 0 failed；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：`t9_processor/t9_filter/t9_date_translator` 注册与 API 回归由 W7.10 前序及 `api_session_test` 覆盖；未提交 git（分支 `w7-t9`）。

## D-152 W7.3：处理器共享状态与完整按键状态机（2026-12-28）

- 背景：Rust `T9Processor` 每次按键把 buffer/machine/undo 在实例与全局 `Mutex<SharedT9>` 间克隆回写；缺少分隔符锁定、左选/替换、zombie RC 与待发送动作、undo 派生状态机及撤销计数。
- 决定：
  1. `T9Processor` 持有 `Arc<Mutex<SharedT9>>` 并在构造时登记为唯一活跃共享（Drop 时指针一致才清空），JNI 静态入口直接锁同一状态，不再每键克隆。
  2. 实现参考按键流程：`1` 在空 buffer 时透传/连续消费、`'` 空输入消费；分隔符记录位置并锁定左栏首段数字；左选区分普通选择与 SELECTION 无未分配时的替换选择（清分隔符、更新 history/last_choice）；`left_panel_mode` 按 `engine/translators` 是否含 `script_translator` 与 `t9/left_panel_mode` 解析；`SendToRime` 生成待发送动作（SetInput/Clear/ZombieClear）并立即 flush 到当前 Context；回退后由 undo 重建状态机并按需解锁；撤销右选计数由 undo 提供并经 `get_and_consume_undone_right_commit_count` 读取。
  3. `T9StateMachine::enter_idle/enter_input` 清空 `confirmed_pinyin_before_selection`，`remove_consumed_history_entries` 在 consumed 为空时停止。
- 验证：`t9_processor_test` 7 项（含跨轮序列）通过；API T9 测试 7 项通过；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：`ReplaceFullPinyin` 由宿主经 `set_input` 路径处理，未新增独立接口；未提交 git（分支 `w7-t9`）。

## D-153 W7.4：右选三策略完整移植（2026-12-28）

- 背景：原 `right_commit_handler.rs` 为单文件近似实现，未拆分 apstrophe/letter-buffer/digit-segment 策略分支，与参考在 SELECTION/部分消费/回退等路径存在差异风险。
- 决定：
  1. 新增 `apostrophe_strategy.rs`（branch1 选中项为末音节、canCoverAll、部分消费锁定、last syllable match）与 `letter_buffer_strategy.rs`（SELECTION 前缀消费、选区提交、额外音节校验、consumed-all/partial、shengmu fallback、无注释防御）。
  2. `DigitSegmentStrategy::handle` 按参考实现锁定数字与最大可消费量；`right_commit_handler.rs` 重写为协调器：路线分类、消费计算、策略分发、undo 同步/全提交清空、`is_t9_user_word` 全量消费；`RightCommitContext` 增加 `undo_model`。
  3. 保留原有 `handle_right_commit` 签名以兼容测试，新增 `handle_right_commit_with_user`；processor 的 `right_commit_with_user` 透传用户词标记，JNI 从候选查询结果读取。
- 验证：`t9_right_commit_handler_test` 75 项、`t9_undo_model_test` 49 项全过；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：策略中的 RIME 回调（`update_candidates`/`set_rime_input`）在 Rust 侧无需实现，保持状态结构更新；未提交 git（分支 `w7-t9`）。

## D-154 W7.5：UndoModel 按参考完整重写（2026-12-28）

- 背景：原实现缺少 `delete_min_pos`、阶段 B 位置删除、AbbrevBackspace 分支、联动撤销防连击、RC 释放回收/TailConsume 顺序等，部分逻辑为简化版。
- 决定：逐项移植参考 `T9UndoModel`：新增 `delete_min_pos`；`Backspace` 先联动撤销后简拼/全拼分流；实现 `AbbrevBackspace`、`TryUndoLinkedCommit` 防连击、`LastUnassignedDigitFullPos`/`LastSeparatorFullPos`/`FullPos`/`FullPosSeparator`、`DeleteLastActiveElement`/`DeleteLastSeparator`、`UndoOp`（RC 释放回收、release_incomplete 合并、merge_first 条件、LC 栈移除、TailConsume 剩余数字顺序）、`ResetDeletePhase`、`SetDeleteMinPosForOp`、`ToBuffer` 空段跳过与越界分隔符钳制；移除 `expect`。
- 验证：`t9_undo_model_test` 49 项全部通过；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：`cmd`/删除栈等参考历史命令模式已移除，无需迁移；未提交 git（分支 `w7-t9`）。

## D-155 W7.6：T9Filter 真实 Phrase 校验与码缓存（2026-12-28）

- 背景：提权判定仅凭单字符文本，未校验真实 Phrase 单音节码；lua 链重建候选后可能丢失 Phrase 码，影响右选调频捕获。
- 决定：
  1. 新增 `is_promotable_single`：解包 genuine 后要求 `start==0`、真实类型非 `completion`、底层为 `PhraseCandidate`、`code` 恰好 1 个音节、文本为单个 CJK 扩展 A 及以上汉字（≥U+3400）；窗口提权与显式配置提权共用。
  2. `convert_candidate` 在转换前缓存 Phrase 真实 `(text, 原始 comment, code)` 到处理器 Phrase 码缓存；每次输入更新（flush）清空；API 候选查询 `code()` 缺失时按归一化 comment 查缓存兜底。
  3. `'t9` 包装类型后缀与 `genuine()` 解包保持既有实现。
- 验证：plugin-t9 单元测试新增 `promotable_single_requires_single_syllable_han_phrase`；API `t9_filter_promotes_single_char_candidates` 等通过；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：阴影路径调用 `convert_candidate` 时若无活跃 T9Processor，缓存写入为 no-op；未提交 git（分支 `w7-t9`）。

## D-156 W7.9：T9 用户词 userdb 优先闭环（2026-12-28）

- 背景：JNI 记忆/回滚无条件写 T9 数字词典，未走 RIME userdb；右选查询的编码捕获未用于回滚。
- 决定：
  1. Session 新增 `t9_commit_captures`：`t9_query_rime_candidate` 命中带非空编码的候选时压入 `(text, code)`；`t9_memorize` 先清空捕获，按 Syllabifier+Prism 解析音节到词典原生音节串（覆盖带声调/规则派生），写 `UserDictionary` 并持久化；无法解析返回 false。
  2. `t9_forget` 优先弹出捕获，校验 text 与音节数一致后用捕获码回滚；否则解析音节回滚；无法解析返回 false。
  3. JNI `nativeT9SelectCandidate` 不再无条件写数字词典并透传 `is_t9_user`；`nativeT9Memorize/Forget` 先调用 API，返回 false 才落 `T9DigitUserDict`。
  4. 参考当前版本已移除数字词典召回翻译器，召回统一由 RIME userdb 承担；`T9DigitUserDict::lookup` 保留为外部查询接口。
- 验证：新增 `t9_memorize_prefers_rime_userdb_and_forgets`（含重启后召回与回滚）；T9 用户词测试、合成 golden 382 cases 0 差异、fmt/clippy 通过。
- 边界：`t9_real` 真实套件未运行（缺 `T9_DATA_DIR`）；未提交 git（分支 `w7-t9`）。

## D-157 W7.11：跨轮状态机与持久化测试补充（2026-12-28）

- 背景：W7 收尾需要跨轮状态机序列与用户词持久化测试，而真实 T9 数据目录不在仓库内。
- 决定：新增 `t9_processor_test::cross_round_state_sequence_stays_consistent`（输入→分词→退格→左选→面板状态→撤销）与 `t9_memorize_prefers_rime_userdb_and_forgets`（学习→落盘→新会话召回→回滚）；保留现有参考金文件与 C++ 实时交叉测试作为 T9 纯函数差分基线。
- 验证：上述测试通过；全 workspace 测试 0 failed；合成 golden 382 cases 0 差异；fmt/clippy 通过。
- 边界：`t9_real` 套件需要 `T9_DATA_DIR` 且本机仅有本地方案副本与旧 golden 不一致，未作为权威差分运行；W7.11 真实套件项保持未勾选。未提交 git（分支 `w7-t9`）。

## D-158 W7.11：真实 T9 场景实时差分与 preedit 分隔符修复（2026-12-28）

- 背景：此前认为真实 `t9_real` 套件缺 `t9_pinyin.dict.yaml` 而未运行；实际 `t9_pinyin.schema.yaml` 使用 `dictionary: pinyin_simp` 共享词典，且冻结 golden 与本机内置数据版本不同，直接跑冻结账本会产生 900+ 伪差异。
- 决定：
  1. 新增 `tools/oracle-fixtures/check_t9_live_diff.sh`：显式提供 `T9_DATA_DIR`（含 `default.yaml`、`t9_pinyin.schema.yaml`、`pinyin_simp.dict.yaml` 等）与本地 C++ oracle 时，复制数据到临时目录后调用 `tools/oracle/run-diff.sh` 对 26 个真实 T9 场景做实时 C++/Rust 差分；未设置则跳过。
  2. `dict::translator::syllabify_path` 对齐 C++ `GetPreeditString`：追加首个分隔符前检查输出末尾是否已为 `self.delimiters` 中的字符，避免 `"64'6"` 在 `'` 后再插空格（30 条 preedit 差异清零），并补回归单测。
  3. 剩余 15 条差异均属段菜单搬运 `all_candidates()` 全量预拉后懒去重提前合并深处重复文本（W7.6/W7.11 已知类别），写入 `ledgers/t9_real_live.json`；曾试验将段菜单搬运改为惰性（已备候选 + 剩余流），虽未增加真实差异但导致合成 golden 529 条差异，故按最小修改原则放弃该重构。
- 验证：`cargo test --workspace --quiet` 147 个测试目标 0 failed；合成 golden 382 cases 0 差异；真实 T9 实时差分 26 cases 0 未登记 / 15 已登记 / 0 过期；fmt/clippy 通过。
- 边界：真实差分依赖本机 C++ oracle 与同期数据目录，CI 无 oracle 时脚本跳过；冻结 `t9_real.jsonl` 与旧账本 `ledgers/t9_real.json` 保持历史快照不动。未提交 git（分支 `w7-t9`）。

## D-159 W8.1：oracle 场景基准与 M6 预算口径（2026-12-28）

- 背景：M6 需要以 oracle 场景量化 CPU、输入到首屏延迟、峰值/稳态内存、会话增长，并设定可验证的预算；`oracle-diff` 只做行为对比，无性能指标。
- 决定：
  1. 新增 `tools/oracle-bench`（workspace 成员）与 `tools/oracle-bench/run.sh`；口径为 `process_key + get_context`（宿主渲染首屏候选前所需），并按每会话/每用例首键拆出 cold、其余拆出 hot；CPU 用 `getrusage(RUSAGE_SELF)` 在按键区间增量采冷/热平均，RSS 用 macOS `mach_task_basic_info` / Linux `/proc/self/statm`+`VmHWM`；会话增长基准保持 N 个并发存活会话并记录检查点与销毁后 RSS。
  2. `budget.json` 设定 hot p95 ≤ 2ms、hot p99 ≤ 5ms、cold p95 ≤ 20ms、CPU/热键 ≤ 1ms、峰值 RSS ≤ 512MB、稳态 RSS ≤ 384MB、会话增长 ≤ 1MB/会话，适用 synthetic 与 t9_real 两套场景；实测均达标（见 PROGRESS.md）。
  3. wubi86+`lua_translator@*uuid` 的每键全量 `sync_context` 菜单同步造成热 p95 134ms / CPU 54.6ms/键；经对照实验（移除该 translator 降至 2.1ms）确认根因在 Lua 运行时，按「每次只做一个功能点」留 W8.2 优化，预算 `note` 明确该场景仅诊断不参与判定。
- 验证：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace --quiet`（0 failed）、合成 golden 382 cases 0 差异；`run.sh` 两套场景输出「达到预算」。未提交 git（分支 `w7-t9`）。

## D-160 W8.2.1：Lua sync_context 惰性菜单快照（2026-12-28）

- 背景：wubi86 每键 `sync_context` 全量序列化 `segment.menu` 并在 Lua 侧重建全部静态候选对象（单键 4206 候选 / 530KB wire，约 130ms/次，每键两次），而 `ctx.menu` 当前页仅 5 个候选。
- 决定：
  1. `LuaRuntime` 持 `runtime_id`，`sync_context` 将各菜单的 `Vec<CandidatePtr>` 按 `(runtime_id, slot)` 存入全局快照表，每次 `sync_context` 覆盖该 runtime 的整份快照（不永久累积）；传给 Lua 的脚本只含菜单规模与槽位元数据。
  2. Lua `menu_methods` 新增 `_lazy_count` 分支：`candidate_count()` 直接返回规模，`get_candidate_at(i)` 按需调用 native `__xime_lua_menu_candidate(runtime_id, slot, i)` 解码单个候选并缓存；原 `__xime_make_static_menu` 保留给 `set_engine_segments` 等旧路径。
  3. 语义等价：C++ `ctx.composition` 是活指针，Lua 侧旧菜单对象按同一 `(runtime_id, slot)` 读取最新快照；`__xime_context_lazy_menu` 在 `__xime_update_context` 中一次性消费，避免污染不经过 `sync_context` 的旧路径。
- 验证：新增 `sync_context_lazy_menu_reads_deep_candidates`；fmt/clippy/test 0 failed；合成 golden 382 cases 0 差异；真实 T9 实时差分 26 cases 0 未登记 / 15 已登记 / 0 过期；wubi86 热键 p95 134ms→2.264ms、CPU/热键 54.6ms→2.744ms；synthetic 与 t9_real 达到预算。
- 边界：wubi86 冷键首次词典翻译 35~75ms 与热键 2.3ms 属引擎侧开销，不在本项范围；W8.2 其余子项待继续。未提交 git（分支 `w7-t9`）。

## D-161 W8.2.2：有界日志（2026-12-29）

- 背景：`common::logging` 的日志文件只追加不回收，长期运行（尤其大量 INFO/ERROR）会无限增长；`luna-core` 的 `Vm::warn_log` 每次 `warn()` 都 push 到 `Vec`，生产路径从不清空，`warn_buf` 在只传 continuation 片段时也会无限累积。
- 决定：
  1. `common::logging`：单个日志文件上限 4 MiB；`LoggerState` 记录各 severity 文件当前大小，`ensure_file` 首次创建时用现有文件长度初始化；写入会使大小超过上限时以 `truncate(true)` 重写（保留同一路径与符号链接），不新增轮转文件，避免 `clean_old_log_files` 漏清理；`initialize`/`shutdown` 重置大小计数。
  2. `luna-core`：`emit_warn` 拼接缓冲最多保留 64 KiB，超出部分丢弃；`warn_log` 只保留最近 256 条（仍供测试 `warn_log_take` 使用）。
- 验证：新增 `truncates_log_file_after_size_cap`（6 MiB 写入后文件 ≤ 4 MiB+单行且保留最后消息）与 `warn_log_and_buffer_are_bounded`（2000 次 continuation 后缓冲封顶、264 条 warning 只保留最近 256 条）；fmt/clippy/test 全过；合成 golden 382 cases 0 差异；真实 T9 实时差分 26 cases 0 未登记 / 15 已登记 / 0 过期。
- 边界：仅限制单文件/单 Vm 内存增长，不改变日志格式、阈值文件与清理任务语义；W8.2 其余子项（永久缓存、重复映射/整表克隆、全局锁、冷键首次翻译）待继续。未提交 git（分支 `w7-t9`）。

## D-162 W8.2.3：消除永久缓存（2026-12-29）

- 背景：`plugin-lua` 原生注册表（正则/OpenCC/反查/UserDb/访问器/Projection/词典/菜单快照）与配置 arena 都是进程级静态表，句柄按全局自增 id 插入后不随 `LuaRuntime` 销毁移除，配置节点数组与快照只增不减；每次创建/销毁会话都让进程常驻内存累积。另 `plugin-t9` 的拼音码缓存与 C API `input_cache` 也只增不减。
- 决定：
  1. `luna-core::Vm` 增加 `host_id`（`set_host_id`/`host_id`），`LuaRuntime::new` 写入 `runtime_id`，供原生绑定识别所属运行时。
  2. `native/resources.rs` 记录每个 runtime 创建的原生句柄 id；`LuaRuntime` 实现 `Drop`，`clear_runtime(runtime_id)` 从各注册表移除对应条目、清空菜单快照并释放该 runtime 的配置 arena。删除 `LuaRuntime` 之外仍存活的 Arc 句柄不受影响（会话销毁即释放最后一个引用）。
  3. 配置 arena 从单一全局 `ConfigStore` 改为 `HashMap<runtime_id, Arc<Mutex<ConfigStore>>>`；`import_config`/`new_detached_config`/`take_schema_update`/`snapshot_config` 增加 `runtime_id` 参数，Lua 侧 config/node id 仍按运行时自增。
  4. `plugin-t9::pinyin_map` 字符码缓存上限 4096（超限清空）；C API `input_cache` 在会话销毁与批量清理时移除/清空。
- 验证：新增 `runtime_drop_releases_native_registries`（存活时条目增加、drop 后回到基线）与 `pinyin_code_cache_is_bounded`；fmt/clippy/test 0 failed；合成 golden 382/0/0/0；真实 T9 实时差分 26 cases 0 未登记 / 15 已登记 / 0 过期；`tools/oracle-bench/run.sh` 两套预算场景仍达标（synthetic 热 p95 793us、t9_real 22us，会话增长 0.134/0.619 MB 均 < 1MB 预算）。
- 边界：`dict::dictionary::{open_shared, open_shared_prism}` 的进程级字典/prism 共享缓存与 `api::settings` 的方案配置缓存仍按设计跨会话复用（分别由部署清理与文件签名失效控制），不计入本轮会话级永久泄漏；wubi 冷键首次翻译开销与 W8.2 其余子项（重复映射/整表克隆、全局锁）待继续。未提交 git（分支 `w7-t9`）。

## D-163 W8.2.4：生产 expect/unwrap 清零与全局锁收窄（2026-12-30）

- 背景：生产路径仍有 251 处 `expect/unwrap`（锁中毒、JNI 构造失败、外部镜像字节解析等会 panic/跨 FFI 崩溃）；`plugin-lua` 原生注册表持全局 `Mutex` 执行正则匹配、OpenCC 转换、反查查询、词典/用户库查询与文件 I/O，导致不同 Lua 运行时互相串行阻塞。
- 决定：
  1. 锁统一用 `unwrap_or_else(|poisoned| poisoned.into_inner())` 恢复毒锁（对齐 C++ `std::mutex` 无 poison 语义）；不再用 `expect`。外部输入/文件解析路径改为 `let ... else` 返回错误或降级默认值；JNI 层 `find_class/new_string/new_object_array/new_object` 失败返回 null/跳过（不 panic 跨 FFI）。
  2. 原生注册表的值改 `Arc<Mutex<...>>` 或 `Arc<...>`：`dictionaries`/`user_dbs`/`accessors`/`projections` 先全局锁查出句柄再释放，业务操作在句柄锁内完成；`regex`/`opencc`/`reverse_handles`/`menu` 克隆句柄后在锁外做匹配/转换/查询/编码。
  3. 保留：C API/JNI `XimeApi` 单例锁、日志写入锁、配置/字典共享缓存锁（加载在锁外，临界区为查找/clone/insert）；`luna-core` 为 vendored 上游代码与 `tools/oracle-diff` 测试工具不在清理范围。
- 验证：生产 `expect/unwrap` 0 处；fmt/clippy/test 0 failed；合成 golden 382/0/0/0；真实 T9 实时差分 26 cases 0 差异；`oracle-bench` 两套预算均达标（synthetic 热 p95 784us、t9_real 14us）。未提交 git（分支 `w7-t9`）。

## D-164 W8.2.5：重复映射与整表克隆审计（2026-12-30）

- 背景：T9 存在三份重复的拼音→数字键映射；用户词典每次选择学习开启事务时克隆整张 `entries` 表（回滚时还额外克隆两次）；标点按键每次克隆整份 schema `Config`；提交历史编码、全量候选读取、`UserConfig` 读取存在整表/整列表克隆。
- 决定：
  1. 映射收口：`pinyin_map::letter_to_digit` 提升为 `pub(crate)`，`digit_userdict_core` 与 `date_translator` 复用；日期触发词保留“跳过空格/撇号、非字母原样保留”的包装语义。
  2. 事务改增量：`Transaction` 保存 `changes: BTreeMap<String, Option<StoredEntry>>` 与起止 tick；三处写入路径先记录首次旧值；回滚仅遍历变更键恢复 entries 并同步 dirty；`new_transaction` 保持“清空上一事务即提交”的原语义。
  3. 借用替代克隆：新增 `Engine::with_context_and_config`；`Menu::all_candidates_slice` / `candidates_slice` 替代全量候选复制；提交历史编码先借用收集短语再编码；`UserConfig` 读取直接匹配借用/磁盘配置。
- 审计边界：分页复制、部署/C API 配置快照、`CorrectionConfig` 扁平结构克隆、T9 有界状态历史属于必要或可忽略复制；`dict::dictionary::{open_shared, open_shared_prism}` 的进程级共享缓存策略留待单独确认。
- 验证：新增用户词典事务回滚回归测试；fmt/clippy/test 0 failed；合成 golden 382/0/0/0；真实 T9 26 cases 0 差异；oracle-bench 两套预算达标。未提交 git（分支 `w7-t9`）。
