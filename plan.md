# libxime 行为对齐 librime 移植计划

> 基线日期：2026-12-16  
> Rust 基线：`dc95c6c`  
> 参考实现：`Xime/app/src/main/jni` 下的 `librime`（`11418168`）、`librime-lua`（`ec52e48`）、`librime-octagram`（`dfcc151`）和 `librime-t9`。

## 1. 目标

让 `libxime` 对相同输入、相同初始状态、相同方案和数据，产生与参考实现一致的可观察行为：

- 按键消费/透传、组合区、预编辑、分段与选中状态一致；
- 候选文本、类型、来源、注释、预编辑、权重和顺序一致；
- 确认、部分上屏、回滚、撤销、历史、预测和学习行为一致；
- Lua 脚本看到的对象、事件和可修改状态一致；
- 词典编译产物、用户词库、备份同步数据可互读，写入可互用；
- C API/JNI 的生命周期、提交队列、配置和部署行为一致；
- Octagram 和 T9 不只是“能出结果”，而是各分支和状态转移一致。

优先级：**行为正确性 > 数据兼容性 > API 兼容性 > 性能优化**。性能目标在功能基线稳定后单独设定，但不能接受无界缓存、永久泄漏或明显退化的交互延迟。

## 2. 现状基线

状态：`✅` 接近完整；`⚠️` 有实现但简化或语义不同；`❌` 缺失或只是占位。

| 领域 | 状态 | 主要问题 | 工作包 |
|---|---|---|---|
| Engine / Context / Session | ⚠️ | Session 绕过核心管线；缺真实分段确认、部分上屏、重开选择和通知生命周期 | W1 |
| Gears / Translator / Poet | ⚠️ | 多数组件只有简化版；缺完整 ScriptTranslator、TableTranslator、BeamSearch、多句和实例配置 | W2 |
| Lua 插件 | ⚠️ | 自写 Lua table 仿真对象；KeyEvent、通知器、Config、Memory/UserDb 等大量缺失或静默失效 | W3 |
| 词典 / 算法 / 存储 | ⚠️ | 主路径可用；编译产物、纠错、Prism/Table 排序权重、用户词事务与恢复不等价 | W4 |
| API / JNI / 配置 / 部署 | ⚠️ | 维护线程、提交队列、会话隔离、配置 ABI、levers patch、部署迁移大量缺失 | W5 |
| Octagram | ⚠️ | 查询和打分主体存在；编码兼容、BeamSearch、上下文、切方案清理、构建工具不完整 | W6 |
| T9 | ⚠️ | Buffer/日期/对齐/部分用户词算法有；主处理器、右选、撤销、调频、过滤和补丁不完整 | W7 |

已经接近完整、应保持不回退的部分：基础 Config/YAML、KeyTable、拼写代数主体、BFS Syllabifier、abc/ascii/fallback/affix segmentor、charset_filter、uniquifier、基础 Table/Prism 读取、Octagram 查分核心、T9 Buffer/对齐/日期格式化主体。

`docs/schema-coverage.md` 中部分结论已经过时或过于乐观。每个工作包完成时同步更新实际覆盖情况，不把“配置名被读取”等同于“行为完整”。

## 3. 执行原则

1. **先有 oracle，再改行为。** 以 C++ 参考实现为差分基准；每个缺陷先补能复现差异的用例，再修复。
2. **以核心状态机为单一事实来源。** `Session` 只做宿主适配，不再维护与 `Engine/Context/Composition` 平行的候选、选择、历史和提交状态。
3. **小步、可单独合并的垂直切片。** 不同时重写 Engine、Lua 和 T9；每个切片都可编译、可测试、可回滚。
4. **默认兼容参考格式和行为。** 包括历史二进制布局与已有模型；修正上游 bug 只能作为显式新版本/新选项，不能静默破坏兼容。
5. **不能静默降级。** Lua 初始化、dyn 编译、回调异常必须记录并在测试中失败；不能长期靠 `pcall` 吞错。
6. **生产代码不得新增 `unwrap()` / `expect()`。** 优先返回明确错误；已有 panic 风险在对应工作包中清除。
7. **测试数量不是完成证据。** 验收以参考实现差分、真实方案回放、互操作和错误场景为准。
8. **每项完成即更新本计划。** 开工前同步上游，完成一个可验证闭环后提交推送。

## 4. 工作包

### W0. 差分测试与参考 Oracle（P0，最先做）

- [x] W0.1 在可控的 Linux/WSL 环境构建参考 `librime` 及 Lua、Octagram、T9 插件，提供固定版本 oracle；不依赖 Android 真机。（实际落点：macOS host 构建，`tools/oracle/`，jni/librime 829c13a5 1.18.0 + 全插件 + Boost 1.89，见 DECISIONS D-007）
- [x] W0.2 定义可机读 trace：输入序列、方案、选项、初始用户数据、每一步 preedit、composition、segments/tags/status/cursor/highlight、候选全字段、提交事件、通知、写入文件差异。（JSONL trace.jsonl；字段覆盖 input/preedit/segments{count,items}/menu{count,candidates}/options/notifications/commit_history/status；`rime_snapshot` 在 oracle 退出后逐用例采集 `*.userdb` 写文件快照并接入 `files` 字段比较）
- [x] W0.3 实现差分执行器，输入同一份 schema/词典/按键序列分别驱动两端；浮点权重先按约定容差比较，顺序和类型必须精确。（`tools/oracle-diff/` + `tools/oracle/run-diff.sh`；严格 `--ledger`，退出码 0/1/2）
- [x] W0.4 建立分层 fixture：合成最小 schema、五笔方案、万象基础/常用/高级特性、每个 gear 单独覆盖、带/不带 `.gram`、T9 全部状态序列。（`tools/oracle-fixtures/`：`synthetic` 93 例覆盖合成 Script/Table/Affix/Predict/Correction/Lua 最小用例、grammar 有/缺失 `.gram`、T9 最小状态序列，以及 `baidu`/`baidusileba` 句候选、选择与用户词学习链、W1.8 的空闲 Backspace/CapsLock/方案切换/`ascii_composer/bindings` 链路、increment 5 的 charset/single_char/reverse_lookup_filter/contextual/table-charset；`wubi` 10 例、`t9_real` 26 例、`wanxiang` 13 例 base/common/advanced；因日期类输出随天漂移不入 golden）

> **当前差分状态**（全部用同版本 C++ oracle 实跑，0 条未解释差异；已知差异逐条入账，不等于已修复）：
> - seed 7 cases：2 条已知（W2.4 wubi table/uniquified 类型）+ 0 未登记。
> - synthetic 93 cases：133 条已知（W1.4/W1.1 改动后 9 条 T9 过期登记消解，W2.2 用户词/句候选 52 条已清零，W1.8 新增 17 例后重生成 golden 与账本，W1.7 increment 1 消解 6 条过期 + 新增 7 条 W4.4；increment 5 新增 13 例：charset/single_char/contextual/table-charset 全部 0 差，仅 reverse_lookup_filter 3 例产生 18 条 W2.2 差异；increment 6 移除选项镜像后读取真实 `prediction` 选项激活 predictor，暴露并登记 10 条 W2.7 predictor 生命周期差异、消解 4 条旧 W2.7 登记）；wubi 10 cases：87 条已知（公开 rime-wubi 2.2.2 golden）；t9_real 26 cases：642 条已知；wanxiang 13 cases：543 条已知。
> - 已消解的历史项保留在账本之外：options/`_auto_commit`、通知触发集合、script_translator 引擎注册、句候选 quality/preedit 主路径、final_commit 读即清等。
> - 本轮新增登记集中在真实 Script/Table 补全与 preedit、Predict 链、Lua 协程/状态同步、纠错通道、grammar BeamSearch、T9 状态机与万象 Lua 高级特性；每项见 `tools/oracle-fixtures/ledgers/*.json` 的 work_item/reason。当前账本计数反映含其他未提交改动的工作区，修复后过期条目会使差分失败，需同步删除。
- [x] W0.5 CI 分层：每个 PR 跑快速差分；定时任务跑完整真实词典；保留大模型/真实用户数据为按需套件，避免测试依赖机器私有状态。（`ci.yml` 新增 `diff-quick`：生成合成夹具，用跟踪的 C++ oracle golden trace 跑 Rust 部署与比较，不编译参考实现；`diff-real-scheduled`：每日/手动下载公开 rime-wubi 2.2.2 跑真实词典 golden；`tools/oracle-fixtures/check_optional.sh` 仅在显式提供 `WUBI_DIR`/`T9_DATA_DIR`/`WANXIANG_DIR` 时跑对应套件，否则明确 skip）
- [x] W0.6 修复现有测试可移植性：Windows 上 `api_session_test` 的 Unix symlink 测试不能编译；补齐可跨平台运行的集成测试入口。（`crates/api/tests/common/mod.rs` 统一 `link_dir`：Unix symlink、非 Unix 递归复制，三处测试迁入；顺带修复 affix phony 后缀误用上下文候选导致 `nie【结束】` 的 preedit 问题，`affix_segmentor_shows_tips_and_closing_tips` 通过）
- [x] W0.7 建立“已知差异账本”，每条包含复现输入、Rust/C++ 输出、关联工作项；P0 完成标准是对应套件无未解释差异。（`tools/oracle/known-diffs.json` seed 2 条；各分层套件 `tools/oracle-fixtures/ledgers/*.json` 共 1600 条（含 seed）；`update_ledger.py` 生成，严格匹配输入/输出/用例/step/字段，未登记或过期均失败；全部套件本地实跑 0 未解释差异）

**验收：** 一条命令得到逐步骤差异报告；至少覆盖 `baidu/baidusileba` 等句候选、部分确认、用户词学习和每个插件的最小用例。

### W1. Engine / Context / Session 核心状态机（P0）

- [x] W1.1 补齐统一数据模型：Phrase/Sentence/Shadow/Unified 候选及 genuine 解包；Segment 的 guess/selected/confirmed/partial、tags、prompt、spans、真实起止；Context 的 input/caret/highlight/options/properties/历史；统一 UTF-8 字节位置语义。
  - [x] 2026-12-17：Context 增加 `properties`/property 通知、`composition_epoch`、UTF-8 字节位 caret/输入操作，以及 C++ `Select`/`DeleteCandidate`/`ConfirmCurrentSelection`/`BeginEditing`/`ReopenPreviousSegment|Selection`/`ClearPreviousSegment`/`ClearNonConfirmedComposition`/`AbortComposition`/`Clear`；Simple/Shadow/Uniquified 候选与 genuine 协议解包保持对齐
  - [x] 2026-12-17：补齐 `Spans` 类型与 `PhraseEntry`/`PhraseCandidate`/`SentenceCandidate`（结构化 entry、components、word_lengths、`GraphSyllabifier`/`SentenceSyllabifier`/静态 spans、`PhraseSyllabifier` 惰性 spans）；`Segment.spans` 字段与 `refresh_spans`/`effective_spans`；`Context::spans` 按 lua `CompositionReg::spans` 口径汇总段候选与边界；脚本/码表/用户词/句候选全部迁到结构化候选，Poet 输出组件词条；Navigator/Editor 按音节跳转改走 `Spans`；学习链路仍沿用 `Candidate::code` 字符串（W2/W3.3 再切 entry）
- [x] W1.2 移植原生组合生命周期：`Compose → CalculateSegmentation → TranslateSegments`，保留同前缀已确认段，按段惰性翻译。（2026-12-17：Engine 提供 `compose`/`calculate_segmentation`/`translate_segments`/`sync_composition`；Context 记录 `update_serial`，处理器修改输入/清空/高亮后按键收尾自动 Compose；`Context::set_option` 按 `OnOptionUpdate` 清未确认段并由 `sync_composition` 重组；`Context::has_menu` 同 C++ 认段菜单非空；新增 `composition_lifecycle_test` 5 条覆盖同前缀段保留、按段不重译、caret 后多译一段、选项刷新）
- [x] W1.3 实现真实选择语义：`Select → OnSelect → Close/Forward`、部分上屏、自动上屏、重开旧选择/旧段、Backspace 回退、取消恢复。
  - [x] 2026-12-17：Engine 原生 `select`/`confirm_current_selection`/`OnSelect`（`Segment::Close`、Confirm/Forward、`_auto_commit`、部分选择截断与余段重组、`reopen_previous_selection`）与 `commit_composition`（按段写 `CommitHistory`、`committed_text`、commit→update→select 通知顺序）；新增 `selection_lifecycle_test` 6 条
  - [x] 2026-12-17：Session 候选选择改走 Engine 原生流程：API `select_candidate`/按键选择（Selector/ExpressEditor 经 `pending_select_index`）调用 `Engine::select`（按键路径 `select_covering_input`），提交与后续管线复用原生 commit；`Context` 将菜单候选装入段菜单时对零长注入候选按整串输入归一。补 3 条引擎级回归：`backspace_rolls_back_confirmed_selection_to_guess`、`backspace_after_partial_selection_pops_input_and_recomposes`、`cancel_composition_clears_and_allows_fresh_input`（`selection_lifecycle_test` 9 条全过）
  - [x] 2026-12-18：Editor/Speller/Navigator 接入原生语义：`RevertLastEdit`/`BackToPreviousInput` 调 `ReopenPreviousSelection/Segment`，`BackToPreviousSyllable` 按选中 Phrase spans 回删并重开段，`DeleteCandidate` 走 `DeleteCurrentSelection` 发 delete 通知，`CancelComposition` 走 `ClearPreviousSegment || Clear`，`ToggleSelection` 重开旧段/走确认选择（新增 `Context::request_confirm_selection` 由 Engine 收尾执行原生 `OnSelect`）；Speller/Navigator 移动或编辑输入前调用 `BeginEditing`。新增 5 条回归测试（`editor_escape_clears_previous_segment`、`editor_toggle_selection_reopens_trailing_empty_segment`、`editor_delete_candidate_emits_delete_notification`、`pending_confirm_selection_triggers_native_on_select`、`speller_marks_selected_segment_before_editing`）
- [x] W1.4 补齐翻译流类型：`CacheTranslation`、`DistinctTranslation`、`PrefetchTranslation`；修正 `MergedTranslation` 的实时已发候选比较；Menu 按需 `Prepare` 和页面/高亮语义对齐。（2026-12-17：实现并移植 `Cache/Distinct/PrefetchTranslation` 测试；`MergedTranslation` 与 `Menu::candidates` 共享实时已供候选列表；`Menu` 的 Prepare/CreatePage/GetCandidateAt 按需拉取；码表/脚本翻译器外包 `DistinctTranslation`）
- [x] W1.5 Filter 作为持久组件按 tag/segment 延迟挂入，不再每次输入新建并全量 apply。（2026-12-18：主体已在基线——`Engine::filter_instances` 按方案创建一次、按键不重建，`translate_segments` 逐未翻译段按 `condition_matches` + `applies_to_segment` 懒挂入；LuaFilter 的 tag/tags_match 门控在 session 侧 `apply_lazy_with_segments` 带真实 segments 生效，engine 链只放无需 tag 门控的 uniquifier/t9。补齐 `filter_lifecycle_test` 2 条固化「工厂只建一次且跨输入复用」「仅匹配 tag 的段挂 filter」语义；全量 1003 passed、clippy 干净）
- [x] W1.6 统一通知生命周期：Context update/option/property/select/commit/delete；未处理键进入 `CommitHistory`；按段真实类型上屏并触发学习；预测、历史、Lua 通知都基于同一事件源。
  - [x] 2026-12-16/17：未处理键进入 `CommitHistory`（无修饰 BackSpace/Return 清空、可打印 ASCII 记 `thru`，同步 Lua）；raw commit 只发 commit+update，候选确认/选择才发 select（合成账本 3 条清零，新增 2 条回归测试）
  - [x] 2026-12-17：Context property 存储/通知、`clear_composition` 走 `AbortComposition`（补 abort 通知）；oracle-diff 采集并比较 `properties`
  - [x] 2026-12-18：补齐 property/delete 通知链路——C API `set_property`/`get_property` 原先是全局空壳（不进 Context、不发通知），改为写会话 `Context` 并发 property 通知；API 层 `delete_candidate` 原先绕过 `Context::DeleteCandidate`（不发 delete 通知），改为删除成功后发 delete 通知；Lua 侧补 `__xime_fire_property`/`__xime_fire_delete` 与 `runtime.fire_property`/`fire_delete`，宿主在选项/属性/删除/上下文更新时同步 Lua（C++ `Context` 七类 notifier 全覆盖，abort 按 librime 口径不暴露给 Lua）；通知前用 `__xime_update_context` 同步 Lua ctx，避免 Lua 看到上一轮输入。新增 `api/tests/notification_lifecycle_test.rs` 3 条 + `plugin-lua` 2 条；合成差分 54 cases 0 差异
  - [x] 2026-12-18：按段真实类型上屏（`commit_type` 取候选真实类型）与学习触发、预测/历史同源事件已具备（预测与历史均在 commit 路径触发，Lua commit 历史由 `sync_commit_history` 同步）
  - [x] 2026-12-18：Session 侧影子管线与 Engine 通知的统一随 W1.7 increment 1–6 迁移完成（translators/filters 入引擎组件链，提交历史/选项以 Context 为唯一来源，挂起提交统一结算）
- [x] W1.7 将 Session 收缩为宿主协议适配层：只负责 IPC/TSF/UI 状态、预算时间与宿主动作，不再手动重排候选、模拟分段或维护影子提交。
  - [x] 2026-12-17：候选选择已改走 Engine 原生选择/提交链路（部分候选仍由 Session 续接余下输入重组）；保留学习/Lua/预测/提交历史语义
  - [x] 2026-12-18：反查翻译器迁入引擎组件链（`reverse_lookup_translator` 作为 Translator 逐段翻译，按 tag 门控产出候选，Session 不再手工插入）
  - [x] 2026-12-18（increment 1）：schema_list/switch/lua_translator@*/correction/t9_date 五类迁入引擎组件链——部署期 `register_translator` 注册适配壳（新 `session/translators.rs`），correction 本体由 Session 持 `Arc<Mutex<..>>` 经适配壳借用（宿主侧供 taps/通道参数）；`set_input` 删除手工拼装块，改为搬运引擎链接并分类（`genuine_type` 剥 `'t9` 后缀，phrase/completion 入脚本合并组，其余按链序入 collected；末段段菜单优先、整串兜底菜单回退）；合成差分 74 cases 0 未解释（账本 142 条 / 0 过期），全量 1019 passed（D-012）
  - [x] 2026-12-18（increment 2）：echo_translator/history_translator 迁入引擎组件链——`EchoAdapter`（段文本原样 `raw` 候选、quality -100）与 `HistoryAdapter`（tag 门控 + `history/input` 匹配、提交历史倒序回填、`history/size` 上限、`history/tag` 默认 `abc`、`@ns` 命名空间读 `{ns}/*`）；提交历史归 Context 所有（C++ 口径）：`push_commit_history` 同步推 Context，原生选择路径 `commit_composition` 已推则不双推；分类侧 `code()` 规则——只有带 code 的结构化候选进脚本合并组，echo 按 UniqueTranslation 语义在其他候选存在时压制（D-013）
  - [x] 2026-12-18（increment 3）：系统词/用户词/句候选交错与造句迁入引擎脚本翻译器——`ScriptTranslation::Evaluate` 口径：音节图系统词 + 用户词典查询（`predict_word` 深度 4）+ reliable 判据 + Poet 造句 + `merge_script_candidates` 交错 + `DistinctTranslation` 去重；新 `SharedResources`（user_dict `shared_clone` 共享内存状态 + `Arc<dyn Grammar>`）经工厂注入；`make_sentence_candidate`/`sentence_preedit`/`merge_script_candidates` 移入 dict crate；Session 脚本分支只剩去重 + opencc + 交错插回；分类规则扩为「带 code 结构化候选 + user_phrase/sentence → 脚本合并组」（D-014）
  - [x] 2026-12-18（increment 4）：码表造句簇迁入 `translate_table`——主翻译 `TableEntryTranslation`（用户侧并入主翻译流 + `prefer_user` 偏好推进）→ `enable_sentence` 空翻译回退造句（`make_table_sentence` + `prefix_entry_candidates` 双桶交错）→ `sentence_over_completion` 句插队（`SentenceOverTranslation`）→ 空翻译弃掉 + `DistinctTranslation` 收尾；Session 用户兜底/raw_sentence/prefix_entries 只在影子路径恢复（`engine_links` 门控）；**词图普通拼写过滤** `retain_normal_spelling_edges`（C++ `MakeSentence` 每匹配走 `LookupWords` 精确 + 普通拼写过滤，缩写/简拼边不进图；Rust 同步过滤 edges 与 indices）；`user_dictionary` comment 合成（`~` + 剩余码）；`dict/tests/table_sentence_test.rs` 4 条；夹具 `minimal_table_over`/`minimal_table_off` + 6 例，golden 重生成（80 cases / 142 已登记 / 0 过期），全量 1023 passed（D-015）
  - [x] 2026-12-18（increment 5）：filters 迁引擎组件——Filter trait `apply_with_context` 穿透；`charset_filter`（`CharsetFilterTranslation` 懒过滤 + `CharsetEngineFilter` 组件）、`single_char_filter`、t9 单字提权、`reverse_lookup_filter`（裸名 namespace）、`lua_filter`（协程延迟启动 + 快照同步 + self-heal 重挂）迁为引擎组件，Session 影子 filter 全部 `shadow_path` 门控；`contextual_suggestions` 经 `ContextualTranslation`（engine 侧 32 批重排 + grammar query）在 `translate_in` 注入；**句候选目标长度** `make_sentence_candidate` 由 `input.len()` 改为音节图 `interpreted_length`（修复 “shiji” 的「是界」句候选丢失）；**码表 Query charset wrap**：`translate_in` 记录 `extended_charset`，`translate_table` 主翻译包 `CharsetFilterTranslation` 并丢弃已穷尽流，`make_table_sentence`/`prefix_entry_candidates`/`make_sentence_candidate` 透传 `filter_charset` 词条级过滤；夹具 `minimal_table_charset` + 13 例，golden 重生成（93 cases / 127 已登记 / 0 过期），全量 1028 passed（D-016）
  - [x] 2026-12-18（increment 6）：影子提交与 `option_state` 镜像收口——删除 Session `option_state` 缓存（simplifier/prediction 直接读 `Context::get_option`，legacy simplifier 写 Context 选项）；删除 `Session.commit_history` 影子 Vec（`Session::commit_history`/`encode_commit_history`/`sync_commit_history` 读 `Context::commit_history`，`api::CommitRecord` 复用 engine 类型）；挂起提交抽出 `discard_pending_commit`/`settle_pending_commit` 供 `process_key`/`drain_synthetic_keys` 共用，`Context::has_pending_commit` 决定先冲刷合成键 fallback 缓冲；修 `complete_full_selection` 对 `OnSelect` 已自动 `commit_composition` 的重复写历史；新增 `w1_7_increment6_test` 2 条；账本 133 条 / 0 过期 / 0 未解释（含新暴露 10 条 W2.7 predictor 差异），golden 不变；全量 1030 passed（D-017）
- [x] W1.8 保留并回归已有修复：空闲 Backspace 透传、ASCII 模式切换、方案切换异步化、句候选顺序与精确词抑制。
  - [x] 2026-12-18：先用 C++ oracle 实跑 13 个 probe 场景取得权威基准（空闲 BackSpace、方案切换、CapsLock/Shift 切换），再逐项对齐 Rust 侧：
    - **空闲 Backspace 透传**：C++ `Editor::ProcessKeyEvent` 只在 `ctx->IsComposing()` 时处理键绑定，空闲 BackSpace 不被编辑器消费，落到 `unhandled_key` → `Memory::OnUnhandledKey`。Rust 侧各 action 内部守卫已产生同样观察结果，差分无差异，补 `w1_8_regression_test` 固化。
    - **ASCII 模式切换**：`AsciiComposer::ProcessKeyEvent` 第 3 步只在 `caps_lock_switch_style_ != Noop`（即配了 `ascii_composer/switch_key`）时处理 CapsLock；Rust 侧原有的「未配置 switch_key 时直接翻转 ascii_mode」分支与 C++ 不符（且条件里多带了 `good_old_caps_lock`），已删除；`ProcessCapsLock` 的新模式按 C++ 取 `!key_event.caps()`（宿主送的是切换前的 CapsLock 状态）而非简单翻转，并补 `toggle_with_caps_` 语义；`SwitchAsciiMode` 的「不在输入中」判据改用 `!ctx->IsComposing()`，第 6/7/8/9 步的组合判据一并对齐。
    - **方案切换异步化**：`Engine::ApplySchema` 先 `context_->Clear()`（清输入与组合）再 `ClearTransientOptions()`（只清 `_` 前缀）；Rust 侧原先只 `clear_options()`（全清）且不清输入组合，已改为 `clear()` + `clear_transient_options()`，并同步会话侧影子状态（页码、音节跨度、预测链）。
    - **option 通知语义**：`Context::set_option` 在 C++ 里不做值比较、每次写入都发通知；Rust 侧原先「值变化才通知」导致切方案后 `option:ascii_mode`/`option:ascii_punct` 缺失，已改为无条件通知（`Engine::OnOptionUpdate` 的未确认段刷新同样无条件）。
  - [x] 2026-12-18：回归与差分用例——新增 `crates/api/tests/w1_8_regression_test.rs` 7 条（空闲 BackSpace 透传、CapsLock 切换/未配置/good_old_caps_lock、切方案清空输入与组合、切方案保留普通选项并清临时选项、切方案后新方案生效）；`api_session_test` 的 `caps_lock_switch_key_switches_ascii_mode_and_commits_ascii` 按 C++ 口径重写；合成夹具新增 `caps`/`caps_old`/`minimal_select` 三个方案与 11 条差分用例（`idle-backspace*`、`capslock-no-switch-key`、`caps-clear*`、`caps-old*`、`shift-no-switch-key`、`select-schema*`），golden 与账本重新生成（68 cases / 141 条已登记 / 0 过期）。
  - [x] 2026-12-18：`ascii_composer/bindings` 消费方——`AsciiComposer::ensure_loaded` 读 `ascii_composer/bindings`（`commit_raw_input` / `commit_raw_input_with_space` 入 `BTreeMap<KeyEvent, RawInputAction>`，`noop` 解除绑定，同 C++ `Keymap::Bind(nullptr)` erase 分支）；`ProcessKeyEvent` 在 ResetModifierState 之后、Ctrl/Alt/Super 放行之前精确查表，动作命中且 `raw_keys` 非空（或组合中）才消费，`raw_keys` 空时退回整串输入，WithSpace 追加空格后 `commit_and_reset`。差分同时暴露 **C++ `Engine::CommitText` 静默口径**（`CommitAndReset`/`CommitCode` 样式/inline-ascii 已修改分支/CapsLock 大写直出都走它：直接落历史 + sink，不经 `Context::Commit`、不发 commit 通知），新增 `Context::request_commit_silent` + Session `commit_engine_raw` 通道迁移四处站点。回归 +3 条；合成夹具加 `bind`/`bind_noop` 方案与 6 例，golden 与账本重生成（74 cases / 141 条已登记 / 0 过期）。

**验收：** 合成用例和五笔/拼音用例逐按键状态一致；部分确认/回选/取消/重开/预测/学习形成闭环；移除 Session 侧重复管线后无行为回退。

**依赖：** W0。

### W2. Gears、Translator 与 Poet（P0，可与 W4 并行）

- [ ] W2.1 移植 `TranslatorOptions/TranslatorCommons`：每个 `translator@namespace` 独立配置、tags、delimiter、整串正则、blacklist、contextual/max_sentences/cutoff 等；按 `engine/translators` 真正装配全部实例，而非只根据主 dictionary 和固定名称特判。
  - [x] 2026-12-17：按 C++ `Ticket(klass@namespace)` 建装配模型——`Engine` 新增 `register_translator_ticket`（按 klass 注册、创建时传 namespace），完整名工厂保留以零回退；`translator_options` 按 `{ns}` 读取 delimiter（回退 speller/delimiter）、tag/tags、blacklist（dictionary_exclude，脚本与码表查询均过滤）、contextual_suggestions、max_sentences（clamp 1..100）、sentence_cutoff_threshold、整串正则 disable_user_dict_for_patterns；注册侧 `script_translator@ns`/`table_translator@ns` 按 namespace 读 dictionary/prism/packs；新增 engine 装配 3 例 + dict 配置隔离 3 例；合成 golden 54 cases 零差异
  - [ ] 剩余：max_sentences/cutoff 的 Poet 造句应用、`enable_*` 全量开关、`core_word_length/max_word_length` 学习衰减、纠错接入、T9 增量（与 W2.2/W2.3 合并）
- [ ] W2.2 完整 `ScriptTranslator`：系统词/用户词进入同一查询，`user_phrase`、拼写提示/preedit/comment、quality 全码长度积分、补全排序和限制、黑名单、`enable_*` 开关、`core_word_length/max_word_length` 的提交学习与衰减、纠错接入、T9 增量、可靠整句判定。
  - [x] 2026-12-17：系统词/用户词进入同一查询（`UserDictionary::lookup_phrases` 音节图 DFS + `ScriptTranslation::PrepareCandidate` 交错）；`user_phrase`/`completion` 类型、quality 全码长度积分、preedit/comment、`DistinctTranslation` 去重、可靠整句判定；合成账本 W2.2 52 条清零
  - [ ] 剩余：补全限制/黑名单、`enable_*` 全量开关、`core_word_length/max_word_length` 学习衰减、纠错接入、T9 增量
- [ ] W2.3 完整 `Poet`：无 grammar 的 DP 与参考一致；有 grammar 的 BeamSearch（宽度、末词分桶、LeftAssociateCompare 破平局）；首词 preceding_text、后续前两词 context；`max_sentences`/cutoff；缓存失效包含 grammar 与句尾状态。
- [ ] W2.4 完整 `TableTranslator` 与码表语义：系统/用户词按码长与权重交错、`table/user_table`、unity/encoder 标记、注释与 preedit、惰性扩容、独立配置。
  - [x] 2026-12-17：回退造句按 C++ `TableTranslator::Query` 收敛（`enable_sentence` 仅在主翻译器无候选时生成句候选并带前缀词条，`sentence_over_completion` 才插队）；`Session` 仅统计码表候选，脚本回退路径不受影响；新增回归测试，合成账本 W2.4 37 条清零
- [ ] W2.5 Processor 对齐：`ascii_composer`（继承/确认语义）、`recognizer/matcher`（confirmed position、分段回退）、`key_binder`（`send_sequence`、条件、索引、单选组）、`speller`（自动/手动上屏规则）、`punctuator`（数字分隔、配对、形状与提示）、`selector/navigator`（配置化按键、音节/spans）、`express_editor` 全部动作、`fluid_editor`。
  - 进展（2026-12-17）：默认链口径按 C++ `InitializeComponents` 收紧（DECISIONS D-010），affix 空链 golden 对齐（103 条清零）；`PunctTranslator` 对齐 `CreatePunctCandidate`（全/半角 comment、单键 preedit、段文本取键），段菜单改克隆保留修复多段 preedit，合成账本 punct 13 条清零。剩余见 PROGRESS 账本簇。
  - [x] 2026-12-17：按 C++ `InitializeComponents` 收紧默认链（显式 `engine` 段缺失组件即空链，标准链仅用于无 schema 会话），`minimal_affix` 空链 golden 对齐，合成账本 affix 103 条清零；口径见 DECISIONS D-010
- [ ] W2.6 Filter 对齐：`simplifier/opencc` 真实词级多形式与随机转换；`contextual_translation` 仅对指定类型按原权重+grammar+真实句尾；`reverse_lookup_filter` 多实例/tag/原地注释；`single_char_filter` 解包 genuine；`memory` 完整提交学习；`unity_table_encoder`；`cjk_minifier`。
- [ ] W2.7 补齐特殊 Translator：`reverse_lookup_*` 完整元数据、`echo` 原生惰性语义、`history` tag/排序、`schema_list` 活跃列表与时间排序、`switch` 单选/折叠/持久化。
- [ ] W2.8 OpenCC 词库多译、异体字与配置（`tips/comment_format/show_in_comment/excluded_types` 等）按参考实现核对。

**验收：** 每个组件至少一组独立参考差分；五笔/拼音及万象常用/高级配置候选文本、类型、顺序、注释一致；带真实 `.gram` 时造句一致。

**依赖：** W0、W1（流与通知），W4（查询权重/用户词），W6（真实 grammar）。

### W3. librime-lua 兼容层（P0；决定万象真实上限）

#### W3.0 架构决策门

- [ ] 比较两条路线并形成决策记录：
  1. 嵌入与上游一致的 PUC Lua 5.4 C 运行时及 FFI userdata（推荐用于完全行为对齐，也可获得 C 扩展、时区、GC、debug 语义）；
  2. 保留 `luna-core`，逐项证明可补齐且不依赖 C 模块/本地时区。
- [ ] 在投入大面积补 API 前冻结决定，禁止两套 Lua 兼容层长期并存。

#### 兼容实现

- [ ] W3.1 修正基础全局对象：真实版本/路径/时间、本机时区、日志、`rime_api.regex_match/search/replace`、`require` 搜索路径、`librime.lua` 加载顺序。
- [ ] W3.2 完成真实 `KeyEvent`/`KeySequence`：repr、release、modifier/super/caps、按键解析与消费语义。
- [ ] W3.3 建立真实 userdata 对象：`Engine/Context/Composition/Segmentation/Segment/Spans/Candidate/Translation/Menu/Phrase/Sentence/CommitEntry`，全部方法、属性、返回值、继承/多态和可变性对齐。
- [ ] W3.4 完整 `Config*/ConfigValue/List/Map/Item`：只读、写入、构造、类型判断、列表操作、`/@n` 路径、加载保存及回写引擎。
- [ ] W3.5 完整 Dictionary/UserDictionary/Iterator/Memory：真实查询迭代器、decode、namespace、schema/language 归属、memorize/update_candidate、CommitEntry get/update、丢弃/提交动作。
- [ ] W3.6 完整 Reverse/OpenCC/Regex/UserDb/TableDb/DbAccessor：真实路径和数据库、只读/禁用/开关、reset/jump、转换函数和错误语义。
- [ ] W3.7 重做调用协议：translator/filter 真惰性协程、filter 三参数 CandidateList、真实 Segment/tags/status、候选全字段保留、错误记录不吞错、Drop/fini/GC 生命周期。
- [ ] W3.8 接通通知器：option/property/update/select/commit/delete 与真实 Engine 状态双向同步；修正 `super` 位、上下文选项读取、候选菜单和选中项。
- [ ] W3.9 建立万象兼容清单：每个 `wanxiang.*` 脚本显示真实初始化错误；覆盖 key_binder 自定义键、super_sequence 排序、auto_phrase 自动造词、user_predict 学习与预测、super_lookup 辅助码、charset_filter 配置读取、super_tips/prompt、日期时区等。

**验收：** 上游 `librime-lua/sample/lua` 能按参考运行；万象加载日志无被吞掉的初始化/回调错误；高级脚本的候选/通知/写入与 C++ 参考一致；关闭 pcall 掩码后差分套件仍通过。

**依赖：** W0、W1；部分查询依赖 W4。

### W4. 词典、算法、存储与用户词典（P0/P1）

- [ ] W4.1 对齐 `DictCompiler`：依据词典/schema/反查校验和决定重建、临时 staging、不无故覆盖；`import_tables` 直接/递归语义、校验和范围、权重 `%`、`vocabulary/preset` 发现与权重、只对正确词条应用 encoder/阈值；生成 `reverse.bin` 与 DictSettings。
  - [x] 2026-12-17：部署按 dict/schema checksum 判定重建（同 `DictCompiler::Compile`）、按 `default.yaml` `schema_list` 顺序编译并清共享 prism/字典缓存
  - [ ] 剩余：临时 staging、`import_tables` 语义、权重 `%`、`vocabulary/preset`、encoder/阈值范围、DictSettings
- [ ] W4.2 对齐 Encoder：`ScriptEncoder`、短语递归取码与 32 次上限、相对总权重 5% 阈值、排除规则整串匹配、Unity/规则编码词典路径。
- [ ] W4.3 对齐拼写代数与 Syllabifier：lookaround/反向引用方案的可预期行为；取消 Rust 独有 `reorder` 或按参考禁用；实现真正 `TryExtendSyllableGraph`/缓存与有效性检查。
- [ ] W4.4 对齐纠错：Darts 状态容错搜索、阈值/邻键/描述符、多位置替换、调用侧过滤；Prism v4 读取不得令纠错上限为 0；EditDistanceCorrector 保持参考的本树状态。
- [ ] W4.5 对齐二进制与内存模型：默认 Prism/Table 格式与参考读写兼容；Darts 真正兼容或行为等价且可校验；Table 保留 long-entry credibility/quality_len；避免查询克隆整表/整页；共享映射可失效、可释放，不永久泄漏。
- [ ] W4.6 对齐查询：多 pack 的单一优先队列（精确→剩余码→credibility+weight）；`lookup_words` 排序/限制；`LookupAll`、多起点、`min_end_pos` 供 T9 增量。
- [ ] W4.7 重建用户词典语义：仅正提交推进 tick、读时衰减但不污染持久态；真实 WriteBatch/事务窗口与失败回滚；dirty 在实际落盘成功后清除；`DfsLookup`、encoded 用户词可查询、补全顺序和限制、只读/禁用。
  - [x] 2026-12-17：音节图 `DfsLookup` 用户词查询（`lookup_phrases`，精确/预测 depth ≥ 4、组内权重排序并旋转精确条目到组首）；差分执行器跨用例清用户词典缓存
  - [ ] 剩余：正提交 tick 与读时衰减、WriteBatch/事务回滚、dirty 落盘清除、encoded 用户词、补全限制、只读/禁用、`UserDbValue::pack` 浮点格式
- [ ] W4.8 持久化互操作：LevelDB 元数据（真实版本/user_id、不每次覆盖）、真实 Repair/损坏隔离重建、TextDb 三列与 metadata、Uniform export/import、备份恢复、设备合并、legacy 升级、UserDictManager。
- [ ] W4.9 补充 C++ 产物交叉测试：Rust 编译 → C++ 加载/查询/写用户库 → Rust 再读取；覆盖 pack、百分比、preset、纠错、sync/recovery。

**验收：** 新编译产物双向可读且候选权重/顺序在容差内；用户词写入、衰减、回滚、恢复、合并和 encoded 查询差分通过；默认不再写私有不兼容格式。

**依赖：** W0；W4.5/W4.6 是 W2、W7 的前置。

### W5. C API / JNI / 配置 / 部署 / Levers（P1）

- [ ] W5.1 修正会话状态隔离：option/property/status/page_size/input 均绑定指定 session 并实时读取。
- [ ] W5.2 重建提交队列：按键/选择产生真实提交事件，`get_commit` 读取即清，JNI `committed_text` 不重复旧值；`commit_composition`、raw commit 语义区分。
- [ ] W5.3 对齐上下文 API：preedit、composition、commit_text_preview、候选 preview、select_keys/labels、模拟按键完整 KeySequence。
- [ ] W5.4 真实维护生命周期：异步 maintenance 线程/状态、join、finalize；部署任务不再恒 true；迁移/清理/symlink/legacy userdb/log 清理任务名与参考一致。
- [ ] W5.5 配置 ABI：config/schema/user_config 的搜索回退、对象类型、路径和迭代器键语义、严格标量转换、签名格式；与 C++ 互通。
- [ ] W5.6 Levers：读取 staging/prebuilt 基配置与 custom；写入 `patch/`、单选组和签名；`select_schemas`、hotkeys 等行为按参考或明确返回未实现。
- [ ] W5.7 部署与数据管理：预构建、副本/校验、词典同步、用户词合并和备份恢复采用兼容格式；清理只移旧垃圾不删除有效数据。
- [ ] W5.8 JNI：补缺失导出；替换 ASCII/维护/同步/T9 补丁/模块查询等恒值或空实现；页面大小/目录/初始化按参考；Android 交叉编译与宿主 JNI 冒烟。
- [ ] W5.9 单独决策二进制 ABI 目标：若要直接替换 `rime_get_api/rime_api.h`，保留现有 `Xime*` 为扩展并提供严格兼容入口；若不要求 ABI，至少保证符号语义与调用结果一致。

**验收：** C harness 对两端调用相同 API 序列结果一致；JNI 导出对比无缺失；多会话、维护、配置签名与 levers 写入能被参考读取。

**依赖：** W1、W4；JNI 部分依赖 W7 补丁接口。

### W6. Octagram 与语法造句（P1）

- [ ] W6.1 先冻结编码兼容策略：做 C++/Rust 编码向量对照；默认必须复现参考 fork 的实际行为以保证现有 `.gram` 命中。若要修正多字节漏移位，只能新增显式格式版本/迁移工具，不能默认破坏兼容。
- [ ] W6.2 二进制互操作：Rust 读取真实 C++ `.gram` 查询一致；Rust 构建器产物由 C++ 读取并命中；覆盖 CJK、扩展区、假名、西里尔、emoji、标点，记录已知最大规模；革除构建路径 `expect` panic。
- [ ] W6.3 接入真实 Poet：按 W2.3 实现 grammar BeamSearch、正确 preceding/context、多句；用真实 `.gram` 而非假 Grammar 证明能改变并改善候选。
- [ ] W6.4 生命周期：切方案清除/替换 grammar；grammar 身份进入增量缓存键；无模型、空库、打开失败时降级行为与参考一致。
- [ ] W6.5 资源：模式只读映射/按语言共享可释放；避免整文件多次复制和每会话重复加载。
- [ ] W6.6 工具：如要求完整插件能力，补 `build_grammar` CLI（stdin/文件、编码、排序、输出、错误码）和金文件；训练/频估计算法不属于参考插件范围，单列后续。

**验收：** C++ 生成的模型查询与造句一致；Rust 生成的模型能互读；切换有/无 grammar 方案无旧模型污染；真实大模型内存无无界增长。

**依赖：** W0、W2.3；W1 生命周期。

### W7. T9 完整行为（P1；规模大，W0 后建立独立子计划）

#### 基础模型与输入

- [ ] W7.1 `PinyinMap`：补全 413 音节（含缺失 9 个）、完整声调归一、从长到短的 FirstSyllableOptions、缓存与错误边界；长度/顺序差分。
- [ ] W7.2 消费计算：从真实 RIME 候选 `end()`/code/派生拼写、声调与分隔符计算数字消费；支持用户词整段消费；与 `T9RightCommitUtils` 对齐。
- [ ] W7.3 状态机/Buffer/Processor：完整按键、锁定、左选替换、分隔符、待发送动作、zombie RC/外部清空、从 undo/段阶段重建状态；移除不必要全局克隆与串行化。

#### 右选、撤销与过滤

- [ ] W7.4 拆分并移植三种右选策略：apostrophe、letter-buffer、digit-segment 的全部分支、回退、部分/全提交收尾、清 undo/分隔符及异常防御。
- [ ] W7.5 UndoModel：`delete_min_pos`、全拼/简拼阶段、TailConsume、删除位置比较、联动撤销防连击、删除操作栈同步；替换生产路径 `expect`。
- [ ] W7.6 T9Filter：默认值与 script translator 判定、全数字前置条件、真实 Phrase 单音节单汉字/非 completion 校验、惰性 100 项窗口、`'t9` 包装/genuine/码缓存。
  - [x] 本轮：默认 `promote_after=5`（有 script_translator）+ 数字门控 + 窗口首项/头部末项重叠提权，重复单字由 uniquifier 合并成 `uniquified`（消解合成账本 W7.3 51 条 cand4 差异）；共用 `promote_single_chars_window` 供影子管线与引擎 filter；新增 API 回归 `t9_default_promotion_marks_duplicate_single_as_uniquified`。剩余 W7.3 5 条为 nav-left/delete 状态机差异。
- [ ] W7.7 面板状态：unassigned 非空清零、selection digits/separator 多级回退、候选选中与 JNI 视图一致。

#### 翻译、学习与接线

- [ ] W7.8 DateTranslator：完整 keyword/全拼数字码/简拼/声调分隔/中文触发/农历别名；真实 Translator 合并排序；去掉错误 `jt` 或改为参考规则。
- [ ] W7.9 用户词闭环：候选捕获编码→Memory 优先 RIME userdb、不可解析才落 T9 数字库；Forget 回滚；数字库 lookup 真正参与召回/调频；正确事务、声调/规则编码/Prism 兜底。
- [ ] W7.10 组件注册：`t9_processor/t9_filter/t9_date_translator` 真实注册，按参考生成并维护 schema 补丁；JNI `nativeEnsureT9SchemaPatches` 不再假成功。
- [ ] W7.11 将 C++ T9 全部场景迁移为参考差分（不仅镜像单测），补跨轮状态机序列与用户词持久化测试。

**验收：** 左选/右选/替换、输入/选择/撤销全组合序列与参考一致；数字用户词学习可被下一轮召回并跨重启持久化；所有 T9 schema 自动补丁可用；JNI 面板和操作不再空转。

**依赖：** W0、W1；候选生成依赖 W2，用户库依赖 W4。

## 5. 里程碑

### M0：测量与决策基线

- W0 最小 oracle、trace 格式、快速差分 CI 完成；
- W0.6 跨平台测试入口修好；
- W3.0 与 W6.1 两项架构决策有记录；
- 记录当前 Rust/C++ 已知差异账本。

### M1：核心状态机可替换

- W1 完成部分确认、上屏、回滚、通知、真实 lazy translation/menu；
- Session 不再维护第二套候选/选择/提交逻辑；
- 简单方案及五笔/拼音基础回放零差异。

### M2：词典与持久化互操作

- W4.1–W4.9 完成；Rust/C++ 编译产物和用户库交叉读写通过；
- ScriptTranslator 查询权重与排序可依赖 W4 的稳定输出。

### M3：核心翻译与高级方案行为

- W2 的 ScriptTranslator、Poet、TableTranslator、主要 processors/filters 完成；
- W6 的真实 Octagram 接入通过（至少无模型路径先通过，有模型随后）。
- 万象基础/常用候选与参考一致，已有自动回归。

### M4：Lua 高级能力

- W3 完成；上游样例与万象高级脚本真实生效；
- 去除静默吞错后套件通过，通知/学习/排序/提示链路一致。

### M5：宿主接口与 T9

- W5 完成；C API/JNI/maintenance/部署/levers 一致；
- W7 完成，T9 全状态序列、学习闭环与自动补丁通过。

### M6：性能、资源与发布验收

- [ ] W8.1 以 oracle 场景做 CPU、输入到首屏延迟、峰值/稳态内存、会话增长基准；设定并达到预算。
- [ ] W8.2 消除永久缓存、无界日志、重复映射/整表克隆和不必要全局锁。
- [ ] W8.3 长稳/压力：大量用户词、多会话、方案反复切换、损坏数据库、大 grammar、连续 T9 撤销。
- [ ] W8.4 更新 README、schema-coverage 等文档，只将已通过差分和真实回放的项标为完成。
- [ ] W8.5 发布候选在 Windows 实机回归基本输入、已有修复与主要方案，再按正常部署流程安装。

## 6. 依赖关系与建议推进顺序

```text
W0 差分基础设施 ──┬──> W1 Engine 状态机 ──┬──> W2 Gears/Translator/Poet ──> W6 Octagram
                  │                       ├──> W3 Lua 兼容层
                  │                       └──> W5 API/JNI/配置/部署
                  ├──> W4 词典/存储/用户库 ──> W2、W7 的查询与学习
                  └──> W7 T9（在 W0 后即可独立补纯函数/状态，最终接 W1/W2/W4）
```

建议先做第一轮可交付切片：

1. W0 oracle + 把本计划中的已知差异变成失败测试/账本。
2. W3.0 Lua 运行时决策、W6.1 Octagram 编码决策、W4 Prism/Table 兼容格式决策——这三项会决定后续返工量。
3. W1.1–W1.3 状态模型和真实选择/确认，同时从 Session 迁出已有句候选顺序逻辑。
4. W4 中低风险高价值修复先行：Prism v4 纠错上限、encoded 用户词、tick 语义、compact/查询排序。
5. W3 Lua 先做 KeyEvent/上下文通知/候选富字段，让万象高级功能可被真实测试，而不是继续堆黑盒兼容。
6. W2 的 ScriptTranslator/Poet 与 W6 同步推进，避免语法模型两次返工。
7. W7 T9 在 oracle 下拆成输入/右选撤销/过滤/学习四段，逐段合入。

## 7. 验收矩阵

| 层级 | 检查内容 | 要求 |
|---|---|---|
| 单元 | 状态转移不变量、纯函数、边界 | 快速、跨平台；新增行为必须有回归用例 |
| 状态差分 | 每一步 input/segments/status/tags/caret/options/highlight | 与参考精确一致 |
| 候选差分 | 文本、来源、注释、preedit、顺序、权重 | 元数据/顺序精确，浮点按约定容差 |
| 事件差分 | commit/select/delete/update/option 通知与参数 | 次数、顺序、对象状态一致 |
| 数据互操作 | table/prism/reverse/userdb/.gram/配置/备份 | 双向可读、写入可被另一端继续使用 |
| API/JNI | 生命周期、多会话、错误码、符号覆盖 | 语义一致；ABI 若列为目标则二进制替换可运行 |
| 真实方案 | 五笔、拼音、万象常用与高级模块 | 无脚本初始化/回调静默失效；输出与参考一致或有明确批准的差异 |
| 性能资源 | 首屏延迟、CPU、RSS、会话/连续切换增长 | 无泄漏/无界缓存，达到 M6 预算 |

所有已知差异必须显式登记，不能通过删除断言、放宽顺序比较或永久关闭测试来“通过”。真实私有数据/大型模型可放按需套件，但公开最小复现要留在快速套件。

## 8. 风险与决策记录

| 风险/决策 | 处理 |
|---|---|
| Lua 自研兼容层持续补洞仍不等价 | W3.0 尽早决策；行为对齐优先考虑真实 PUC Lua/C ABI |
| 一次重写 Engine 导致主路径大回退 | W1 按模型→选择→流→通知切片；差分与功能开关并行验证 |
| 修正“明显 bug”造成与现有 C++ 模型不兼容 | Octagram 编码、Prism/Darts 格式默认兼容参考；新格式单独版本化 |
| 万象高级脚本表面可用、实际 pcall 吞错 | 初始化/回调错误计入测试失败；建立每个模块的冒烟检查 |
| 用户数据丢失或衰减错误 | 用户库修复先补互操作/恢复/回滚测试，再切默认持久化路径 |
| T9 范围过大拖慢核心 | 核心 W0–W4/M1–M3 优先；T9 建独立详细任务和里程碑，按可验证子路径交付 |
| 性能优化掩盖语义差异 | 先行为差分通过，再 W8 基准优化；不以缓存改变结果 |
| 文档/测试造成“已完成”假象 | 以 W0 oracle 与真实方案回放作为完成证据，完成时同步更新覆盖表 |

重大架构选择（Lua 运行时、Octagram 编码、Prism/Table 文件兼容、是否提供 `rime_get_api` 二进制 ABI）应留下简短决策记录，写清选项、依据、影响范围及回滚方式。

## 9. 总完成定义

- [ ] P0 差分套件对参考实现无未解释差异。
- [ ] C++ 词典/prism/反查/用户库/grammar/配置与 Rust 可双向互操作。
- [ ] 万象等真实复杂方案加载无静默失败，常用与高级功能达到参考行为。
- [ ] T9 完整输入、选择、撤销、过滤、学习、持久化和自动补丁通过全场景差分。
- [ ] C API/JNI 生命周期、维护、部署、配置和提交语义一致；JNI 无缺失/假成功导出。
- [ ] `cargo fmt --all -- --check`、严格 clippy、跨平台测试、差分套件和长稳基准全部通过。
- [ ] 文档与真实覆盖一致；不把“有函数/有单测/能出候选”冒充完整移植。
