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
