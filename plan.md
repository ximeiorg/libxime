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
  - [x] 2026-12-18：`max_sentences`/`sentence_cutoff_threshold` 接入 Poet——新增 `Poet::make_sentences_with_grammar`（按末尾词合并的 beam 搜索、宽度 `count*3`、同文本 hash 去重、权重降序、相对差阈值逐条加速截断；首词 grammar 上下文取 preceding，后续取最近两词）；`ScriptTranslator` 增 `preceding_text` 并由 `translate_in` 按 `contextual_suggestions` 快照（段前文本或提交历史末条）；`max_sentences > 1` 走 `make_sentence_candidates` 输出多条句候选（置于合并流最前），`== 1` 保留原 DP 单句路径；夹具新增 `minimal_multi_sentence`（grammar + max_sentences 4 + cutoff 0.5）与 `multi-sentence-baidusileba`/`multi-sentence-nihaoshijie` 2 例，全量 95 cases 0 未解释（账本 133 条不变），golden 追加 2 例；新增 `poet_test` 2 条（权重排序+cutoff、grammar 上下文 preceding/最近两词）；全量 1032 passed
  - [x] 2026-12-18：`max_word_length` / `core_word_length` 配置与首段学习门控——`ScriptTranslator` 增字段并解析 `{ns}/max_word_length`、`{ns}/core_word_length`（默认 0），公开 getter；`Session::learn_selected_entry` 对带 code 的词条按空格分词数计算音节长度，`max_word_length > 0` 且超限时跳过用户词写入（对齐 C++ `SaveCommitEntry` 对超限单元素词条不 Memorize 的行为）；新增 `minimal_max_word_length`（script_translator + `max_word_length: 1`）与 `learn-max-word-length-skips-long` 用例（提交 `㓎哈` code `ha ha` 两音节，oracle/Rust files 快照均为空），全量 **115 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 115 行；`core_word_length` 仅配置解析，分段拼接/衰减细化留待后续
  - [x] 2026-12-18：`core_word_length()` 口径与单候选夹具——getter 对齐 C++ `ScriptTranslator::core_word_length()`：`max_word_length>0` 时返回 `min(core_word_length, max_word_length)`，否则原值；新增 `minimal_core_word_length`（script_translator + `core_word_length: 4`）与 `learn-core-word-duplicate-save`（n,i,space：单候选「你」仅学习一次 `c=1 d=1 t=1`；核对 C++ `ConcatenatePhrases` 单元素队列 `j` 自增退出后无重复 Save）用例 oracle/Rust files 0 差；全量 **133 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 133 行（多段 queue 拼接的 core 截断/重复保存语义仍待实现）
  - [x] 2026-12-18：`enable_user_dict: false` 差分覆盖——新增 `minimal_user_dict_off`（script_translator + `enable_user_dict: false`；替换模板中原 `enable_user_dict: true` 避免 YAML 重复键）与 3 例：`user-dict-off-learn-skipped`（n,i,space：系统词「你」仍可上屏，files `{}` 不学习）、`user-dict-on-seed-for-off`（先学 㓎哈写入 test.userdb）与 `user-dict-off-hides-learned`（同一用户库下 `minimal_user_dict_off` 输入 haha 不出现 user_phrase，仅系统 phrase，files 保持仅种子条目）；oracle/Rust 全字段 0 差，确认 Deploy 对 translator 组件 enable_user_dict 的学习门控与用户词查询屏蔽已对齐，无需改代码；全量 **136 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 136 行
  - [ ] 剩余：`enable_*` 全量开关、`core_word_length` 分段拼接与 `UpdateElements`/学习衰减细化、纠错接入、T9 增量（与 W2.2/W2.3 合并）
- [ ] W2.2 完整 `ScriptTranslator`：系统词/用户词进入同一查询，`user_phrase`、拼写提示/preedit/comment、quality 全码长度积分、补全排序和限制、黑名单、`enable_*` 开关、`core_word_length/max_word_length` 的提交学习与衰减、纠错接入、T9 增量、可靠整句判定。
  - [x] 2026-12-17：系统词/用户词进入同一查询（`UserDictionary::lookup_phrases` 音节图 DFS + `ScriptTranslation::PrepareCandidate` 交错）；`user_phrase`/`completion` 类型、quality 全码长度积分、preedit/comment、`DistinctTranslation` 去重、可靠整句判定；合成账本 W2.2 52 条清零
  - [x] 2026-12-18：`enable_*` 开关核对——脚本翻译器 `ScriptTranslator` 恒造句，不再读取仅码表使用的 `enable_sentence`（C++ `ScriptTranslation::Evaluate` 无此门控）；新增 `minimal_script_sentence_off` 方案（script_translator + `enable_sentence: false`）与 `script-sentence-ignores-enable-sentence` 用例（`baid` 仍产出句候选「百度」），全量 101 cases 0 未解释 / 127 条已登记 / 0 过期，golden 101 行
  - [x] 2026-12-18：`enable_completion: false` 差分覆盖——新增 `minimal_script_no_completion`（script_translator + `enable_completion: false`）与 3 例：`script-no-completion-prefix`（b：系统 phrase 仍出把/百度/吧/北京/百，确认脚本系统候选不受该开关影响）、`script-no-completion-full`（ba：把/吧）、`script-no-completion-hides-user-predictive`（接前序用户库种子 㓎哈，reset_user false，hah：仅系统 phrase 㓎哈、无 user_phrase；对齐 C++ `Evaluate` 中 `predictive = enable_completion` 仅控制用户词预测深度）；oracle/Rust 全字段 0 差，无需改代码；全量 **139 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 139 行
  - [x] 2026-12-18：脚本拼写归一化 `{ns}/canonicalize`——`ScriptTranslator` 增 `canonicalizer: Option<Projection>`，`configure_with_namespace` 按 `{ns}/canonicalize` ConfigList 用 `Projection::load` 载入（失败/缺失为 None）；脚本音节图构造传 `self.canonicalizer.as_mut()`（Table/其它 Syllabifier 仍 None），同 C++ `ScriptSyllabifier` 把输入切片先投影再查 prism；新增 `minimal_canonicalize` 方案（`canonicalize: ["derive/^nii$/ni/"]`）与 `script-canonicalize-ni` 用例（输入 `nii` 命中「你」end3/preedit `nii`），全量 103 cases 0 未解释 / 85 条已登记 / 0 过期，golden 103 行
  - [x] 2026-12-18：`spelling_hints` 原始拼写连接符——系统词条 comment 的 spelling 由 `decoded.join(" ")` 改为按 `{ns}/delimiter` 首字符连接（同 C++ `ScriptTranslator::Spell` 使用 `delimiters_.at(0)`，随后套 `comment_format`）；`candidate.code()` 的 code_string 仍保留空格分隔口径；新增 `minimal_spelling_delimiter`（script_translator + `delimiter: "'"` + `spelling_hints: 3` + `always_show_comments: true`）与 `script-spelling-hints-delimiter` 用例（输入 `haha` 候选 㓎哈 comment `ha'ha`、中间步 preedit `ha'h`），全量 104 cases 0 未解释 / 85 条已登记 / 0 过期，golden 104 行
  - [x] 2026-12-18：句候选词图黑名单——`poet_word_graph`/`make_sentence_candidate_with_context`/`make_sentence_candidates` 透传 `blacklist: Option<&HashSet<String>>`，词典桶内先过滤 `dictionary_exclude` 词条与 charset 再做 `max_homophones` 截取（`dictionary.lookup` 传 None 时仍在此过滤）；Script/Table 造句调用传 `&self.blacklist`，影子/公共单句入口保持 None；新增 `exclude.dict.yaml`（甲乙=jiayi、丙=bing）、`minimal_script_exclude`（dictionary_exclude ["甲乙"]）与 `script-sentence-excludes-blacklisted` 用例（输入 `jiayibing` 无可造句路径，候选为空；未过滤会误出「甲乙丙」句候选），全量 105 cases 0 未解释 / 57 条已登记 / 0 过期，golden 105 行
  - [x] 2026-12-18：`spelling_hints` 用户词条注释/排序差分覆盖——新增相邻用例 `spelling-hints-learn-user-phrase`（reset_user true，`minimal_spelling_delimiter` 下 `haha` 空格学习 `ha ha \t㓎哈`）与 `spelling-hints-user-phrase-comment`（reset_user false，再输 `hah`/`haha`：用户词候选第 2 步即出现 `user_phrase`、comment `ha'ha` 按 delimiter 首字符连接、quality 含用户权重加成，与系统 phrase 排序一致）；oracle/Rust 全字段 0 差，无需改代码；全量 126 cases（含 W2.6 叠加覆盖）/ 0 未解释 / 57 条已登记 / 0 过期，golden 126 行
  - [x] 2026-12-18：句候选 `spelling_hints` 原始拼写 comment——`sentence_candidate_from_poet` 增 `spelling_hints/always_show_comments/comment_format` 参数与 `#[allow(clippy::too_many_arguments)]`；用该句 `code_string` 音节 token 按 delimiter 首字符连接得 spelling，当 `tokens.len() <= spelling_hints && !tokens.is_empty() && (always_show_comments || spelling != preedit)` 时设置 `comment = apply_format(comment_format, spelling)`（对齐 C++ `ScriptTranslation::Peek` 对 Sentence 调 `GetOriginalSpelling` → `Spell(code)` 的 comment 逻辑）；Python/Table造句调用传 `0,false,&[]`（Table 译文另行 `☯`），Script 单句/多句传 translator 配置；新增相邻用例 `learn-phrase-component-before-sentence`（先学习用户词 㓎哈）与 `sentence-spelling-comment-user-phrase`（hahani：sentence「㓎哈你」comment `ha'ha'ni`、preedit `ha'ha'n`/`ha'ha'ni`）全字段 0 差；同时消解 18 条 W7.6 T9 sentence comment/preedit 旧 ledger 登记（账本 **57 → 39 条**）；全量 **131 cases / 0 未解释 / 39 条已登记 / 0 过期**，golden 131 行（另发现句子提交 C++ `Memorize→UpdateElements` 会对已有多码组件 `UpdateEntry(e,0)` 并新增 c=0 组件，Rust 尚未实现，留待后续）
  - [x] 2026-12-18：句子提交 `UpdateElements` 组件学习 + 用户库 double 输出精度——`Session::select_candidate`/`select_candidate_from_key` 从 genuine `SentenceCandidate.components()` 快照组件并透传 `complete_full_selection`/`finish_selected_candidate`/`learn_selected_entry`；`learn_selected_entry` 在用户词开启且非 prediction 时，若 `components.len()>1 && any(code.len()>1)` 按顺序对每个组件 `user_dict.update_entry(entry, 0)`（含 custom_code 复用；新建组件 c=0），随后再按 `max_word_length` 门控决定整词 `update_entry(...,1)`（对齐 C++ `Memorize` 先 `UpdateElements` 再 `UpdateEntry(1)`；`SaveCommitEntry` 超限走 `UpdateElements` 不保存整词）；`UserDbValue::pack` 的 `dee` 改用 `format_cpp_double` 近似 C++ ostream 默认 `%.6g`（6 位有效数字、定/科学切换、去尾零，例 1.095012479→`1.09501`、0.995012479→`0.995012`）；新增 `learn-sentence-updates-components`（接在两句测试后提交 sentence「㓎哈你」：㓎哈 `c=1 d=1.09501 t=2`、整句 `ha ha ni \t㓎哈你 c=1 d=1 t=4`、新组件 `ni \t你 c=0 d=0.1 t=3`）与 oracle 全字段/files 0 差；消解 W4.7 `min-learn-commit-again-case-files` 浮点格式旧账本条目（账本 **39 → 38 条**；剩余 W4.7 1 条为 idle BackSpace 回滚后 c=-1 条目保留差异）；全量 **132 cases / 0 未解释 / 38 条已登记 / 0 过期**，golden 132 行
  - [x] 2026-12-18：句候选提交学习——`SentenceCandidate` 增 `code_string` 并实现 `Candidate::code()`（`set_code_string`），`sentence_candidate_from_poet` 将各组件词条 code id 经 `Dictionary::decode` 拼成空格分隔音节串写入（同 C++ `Sentence` 的 `entry.code` 完整音节序列）；`Session::learn_selected_entry` 不再跳过 `candidate_type == "sentence"`，提交句候选时按完整编码学习用户词；夹具/差分 102 cases 0 未解释，消解 4 条 files 旧登记（`min-baidu-space`、`grammar-baidu-select`、`t9-643-space`、`t9-6464-space`），账本 89 → 85 条，golden 不变
  - [ ] 剩余：补全限制/黑名单、`enable_*` 全量开关、`core_word_length/max_word_length` 学习衰减、纠错接入、T9 增量
- [x] W2.3 完整 `Poet`：无 grammar 的 DP 与参考一致；有 grammar 的 BeamSearch（宽度、末词分桶、LeftAssociateCompare 破平局）；首词 preceding_text、后续前两词 context；`max_sentences`/cutoff；缓存失效包含 grammar 与句尾状态。
  - [x] 2026-12-18：单句 grammar 路径改走 `Poet::make_sentence_with_context` 的 BeamSearch（`State=hash_map<last_word, Line>`，每层 `find_top_candidates<7>` 按权重取前 7，`BestLineToUpdate(last_word)` 仅权重严格更大才替换，末尾取权重最大）；grammar context 首词 preceding_text、后续最近两词；`ScriptTranslator`/Table `make_table_sentence` 单句调用带 `preceding_text`；无 grammar 保留 DP；全量 95 cases 0 未解释（含真实 `.gram` 的 grammar/contextual 套件）、golden 不变；新增 `poet_test::single_beam_sentence_uses_preceding_and_last_two_word_context`
  - [x] 2026-12-18：`CompareStyle::{Weight, LeftAssociate}` 接入 Poet DP/BeamSearch 的候选替换、top7 排序与终态取优；码表 `make_table_sentence` 使用 `LeftAssociate`（等权时词数少优先、同词数词长序列字典序大优先），脚本保持 `Weight`；新增 `compare.dict.yaml`、`minimal_table_compare`/`minimal_script_compare` 方案与 `table-compare-tie-abc`/`script-compare-tie-abc` 2 例（oracle 分别输出 甲乙 与 丙丁，Rust 0 差），全量 97 cases 0 未解释 / 133 条已登记，golden 97 行；新增 2 条 `poet_test` 覆盖同权词长与词数平局
  - [x] 2026-12-18：增量 grammar 路径——新增 `Poet::make_sentence_incremental_with_context_and_grammar`（带 preceding）；grammar 为 `Some` 时按当前 grammar 对象/preceding/句尾长度重新求值全长 BeamSearch（不沿用 DP 缓存，避免 grammar 或句尾状态陈旧），`make_sentence_incremental_with_grammar` 委派该入口；无 grammar 保留原 DP 增量缓存；新增 `poet_test::incremental_grammar_matches_full_and_tracks_preceding_and_grammar_object`（前缀→扩展、换 grammar 对象/前文文本均与全长结果一致）；全量 102 cases 0 未解释 / 85 条已登记 / 0 过期，golden 不变
  - [x] 2026-12-18：增量 BeamSearch lattice 复用——`Poet` 新增 `beam_incremental_{graph,total,states,preceding,grammar}` 缓存（`BeamStates = BTreeMap<usize,BTreeMap<last_word,BeamLine>>`）；抽出 `beam_top`/`expand_beam_edge`/`extract_best_beam_line` 共用；缓存有效条件为 `total > old_total`、旧图仍为新图子集（旧桶全部保留且条目相同）、preceding 与 grammar 对象身份一致且有边指向旧终点；复用时先清空旧终点并仅以 `is_rear=false` 重算所有 `→old_total` 入边，再展开 `end >= old_total+1` 新桶（`is_rear = end==total`、排除整句单词边），最后取最优；任何条件失效回退全量重建缓存；新增 `poet_test::incremental_grammar_lattice_reuse_matches_full_across_growth`（多组随机图逐长度增长与 fresh Poet 全长结果一致）；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 104 cases / 0 未解释 / 85 条已登记 / 0 过期，golden 不变
  - [x] 2026-12-18：增量入口支持 `CompareStyle`——`Poet` 增 `beam_incremental_compare` 缓存键（变化时重建），新增公开 `make_sentence_incremental_with_context_and_compare(graph,total,preceding,grammar,compare)`；grammar 为 Some 时将 compare 透传到 BeamSearch 的 top7/替换/终态/缓存复用各环节（`Weight` 与 `LeftAssociate` 均可用，Table 码表增量可走 LeftAssociate）；grammar 为 None 且非 `Weight` 时回退全长 DP（Weight 仍走原 DP 增量缓存）；`poet_test::incremental_grammar_lattice_reuse_matches_full_across_growth` 扩展为两种 CompareStyle 均与 fresh Poet 全长结果一致；全量 1043 passed / 0 failed / 17 ignored，fmt/clippy 通过；合成差分 104 cases / 0 未解释 / 85 条已登记 / 0 过期，golden 不变
- [ ] W2.4 完整 `TableTranslator` 与码表语义：系统/用户词按码长与权重交错、`table/user_table`、unity/encoder 标记、注释与 preedit、惰性扩容、独立配置。
  - [x] 2026-12-17：回退造句按 C++ `TableTranslator::Query` 收敛（`enable_sentence` 仅在主翻译器无候选时生成句候选并带前缀词条，`sentence_over_completion` 才插队）；`Session` 仅统计码表候选，脚本回退路径不受影响；新增回归测试，合成账本 W2.4 37 条清零
  - [x] 2026-12-18：码表 Poet 接入 `LeftAssociateCompare` 平局（`CompareStyle::LeftAssociate`）：等权时词数少优先、同词数比较词长序列；`minimal_table_compare` + `table-compare-tie-abc` 差分 0 差，对照脚本 `minimal_script_compare` + `script-compare-tie-abc` 仍按权重保留先插入切分
  - [x] 2026-12-18：码表 `max_homographs` 普通查询差分覆盖——新增 `minimal_table_homographs`（table_translator + translator/max_homographs: 2）与 `table-homographs-shi`（s→completion 死/是/世/十/世界，sh→completion 是/世/十/世界，shi→table 是/世/十 + completion 世界）用例；oracle/Rust 全字段 0 差，确认普通码表查询不按 max_homographs 截断同码词（该参数影响造句词图 collect_entries 的同音收集上限）；无业务代码修改；全量 **151 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 151 行
- [ ] W2.5 Processor 对齐：`ascii_composer`（继承/确认语义）、`recognizer/matcher`（confirmed position、分段回退）、`key_binder`（`send_sequence`、条件、索引、单选组）、`speller`（自动/手动上屏规则）、`punctuator`（数字分隔、配对、形状与提示）、`selector/navigator`（配置化按键、音节/spans）、`express_editor` 全部动作、`fluid_editor`。
  - 进展（2026-12-17）：默认链口径按 C++ `InitializeComponents` 收紧（DECISIONS D-010），affix 空链 golden 对齐（103 条清零）；`PunctTranslator` 对齐 `CreatePunctCandidate`（全/半角 comment、单键 preedit、段文本取键），段菜单改克隆保留修复多段 preedit，合成账本 punct 13 条清零。剩余见 PROGRESS 账本簇。
  - [x] 2026-12-17：按 C++ `InitializeComponents` 收紧默认链（显式 `engine` 段缺失组件即空链，标准链仅用于无 schema 会话），`minimal_affix` 空链 golden 对齐，合成账本 affix 103 条清零；口径见 DECISIONS D-010
  - [x] 2026-12-18：组合区 preedit 回退对齐 `Composition::GetPreedit`——高亮候选无 preedit（history/echo/correction/lua 等）时显示原段输入而非候选文本，并支持 `\t` 占位（仅 caret 位于输入末尾时显示其后提示）；新增 `api/tests/w2_history_preedit_test.rs` 1 条；消解 6 条旧账本差异（`lua-translate-0/1-preedit`、`lua-select-0/1-preedit`、`correction-typo-1-preedit`、`correction-typo-space-1-preedit`），账本 133 → 127 条；多翻译器（script+history）合并顺序问题随后由 W2.7 修复并收编
  - [x] 2026-12-18：`key_binder` 条件与翻页状态——`binding_condition_matches` 对齐 C++ `KeyBindingConditions`：`composing` 用 `Context::is_composing()`（组合占位段也算）、`has_menu` 要求 `Context::has_menu()` 且 `!ascii_mode`、`predicting` 看末段 `prediction` tag、`paging` 看末段 `paging` tag；`Session::page_down/page_up` 实际翻页后在末段插入 `paging` tag；`Context::highlight` 同步更新末段 `selected_index`（对齐 C++ `Context::Highlight`）；新增 `minimal_predict_binder`（predicting/composing 绑 `send`）、`minimal_has_menu_ascii_binder`、`minimal_paging_binder` 方案与 5 例（`predict-binder-predicting`、`predict-binder-composing`、`binder-has-menu-ascii`、`binder-paging-before`、`binder-paging-after`）全部 0 差，全量 114 cases / 0 未解释 / 57 条已登记 / 0 过期，golden 114 行
  - [x] 2026-12-18：`speller` `auto_clear: auto` / `auto_select` 最长码——`Session::maybe_auto_select` 在无候选时对 `auto_clear == "auto"` 不再要求配置 `max_code_length`，直接 `set_input("")` 清空（同 C++ `Speller::AutoClear` 的 `kClearAuto` 条件：无菜单即 Clear，发两次 update、input/preedit 清空、not composing）；新增 `auto.dict.yaml`（单条 你=ni）、`minimal_speller_auto`（table_translator + auto_select true + max_code_length2）与 `minimal_auto_clear_auto`（仅 speller/selector/express_editor）及 `speller-auto-select-max-code`/`speller-auto-clear-no-candidate` 2 例全部 0 差，全量 **117 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 117 行
  - [x] 2026-12-18：`speller` `auto_clear: max_length` 前置清理——`Speller::process_key` 写入输入前对齐 C++ `ProcessKeyEvent`：`auto_clear` 为 `max_length`/`manual` 且当前无菜单时，满足 `manual` 或 `max_code_length<=0` 或 `input.len()>=max_code_length` 即 `context.clear()`（发出第一次 update），随后再 `push_input`（第二次 update）；`Session::maybe_auto_select` 无候选分支只保留 `auto_clear=="auto"` 的后置清理；新增 `minimal_auto_clear_max_length`（speller `auto_clear: max_length` + `max_code_length: 2`，仅 speller/selector/express_editor）与 `speller-auto-clear-max-length`（z,z,z：前两键保留 zz，第三键清除旧输入再写入 z）用例，修复前 6 条差异、修复后 0 差；API `speller_auto_clears_at_max_length_without_candidates` 断言更新为 max_length 语义（两键后 `zz`，第三键后 `z`）；全量 **118 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 118 行
  - [x] 2026-12-18：`speller` `auto_select_pattern` 整串匹配——`Session::maybe_auto_select` 对候选 code 按 C++ `input.substr(cand->start(), cand->end())`（第二参为长度 end，字节切片）截取，并用 `Regex::find` 要求匹配范围覆盖整串（等价 `boost::regex_match`），不再用 `is_match` 允许子串匹配；新增 `minimal_speller_auto_pattern`（table_translator + auto 词典 + `auto_select: true` + `auto_select_pattern: "n"`）与 `speller-auto-select-pattern-full-match`（n,i：`ni` 不匹配 `"n"` 整串，保持输入不自动上屏）用例，全量 **119 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 119 行
  - [x] 2026-12-18：`speller` `auto_clear: manual` 差分覆盖——新增 `minimal_auto_clear_manual`（仅 speller/selector/express_editor，`auto_clear: manual`）与 `speller-auto-clear-manual`（z,z：每次前置清理空/旧输入再写 z，两次 update，保持输入 z、composing true）；复用上一轮 `Speller::process_key` 的 manual/max_length 前置清理分支即 0 差（无需再改代码），全量 **120 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 120 行
  - [x] 2026-12-18：`speller` `AutoSelectAtMaxCodeLength`（`auto_select=false`）——`Session::process_key` 在引擎处理下一首字母键前检查 C++ 语义：`speller/max_code_length > 0`、按键为有效首字母（非 release/ctrl/alt/super，空格尊重 `use_space`/Shift，属于 alphabet/delimiter 且属于 initials）、Context 菜单当前高亮候选 `end == input.len` 且 `end-start >= max_code_length`、genuine 为 `SimpleCandidate` 或 `table`/`user_table` `PhraseCandidate` 且候选起点后输入不含 delimiters 时，先 `select_candidate(index)` 确认上屏（学习/历史/通知同原生选择），随后当前键继续引擎管线写入新输入；新增 `minimal_speller_max_length_no_auto`（table_translator + auto 词典 + `max_code_length: 2`，auto_select 默认 false）与 `speller-max-code-confirms-before-next`（n,i,h：第三键先提交「你」并学习 auto.userdb，随后输入 h、通知 `commit,update,select,update`）用例，修复前 8 条字段差异，修复后 0 差；全量 **121 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 121 行
  - [x] 2026-12-18：`speller` `AutoSelectPreviousMatch` 直接复用前次匹配——`Session::process_key` 在按键前（`speller/auto_select: true` 且有菜单时）快照 Context 菜单高亮候选；按键后若新输入无候选且 `after.len() > previous.end()`，取 `converted = after[..previous.end()]`，要求候选 contiguous/整串可自动上屏（`SimpleCandidate` 或 `table/user_table` PhraseCandidate）且候选起点后无 delimiter，则按 C++ 顺序发 `select`→`update`，以 `finish_selected_candidate` 提交/学习前候选并推入历史、再按 C++ `Commit()` 追加 `raw ""` 历史记录并发 `commit`→`update`，最后把余串 `after[previous.end()..]` `set_input` 重组（额外 update）；新增 `auto_multi.dict.yaml`（你=ni 20、泥=ni 10）、`minimal_speller_auto_prev` 与 `speller-auto-select-previous-match`（n,i,h：第三键提交「你」并学习 auto_multi.userdb、余串 h 继续组合、历史 `table 你 + raw ""`、通知 `update,select,update,commit,update,update`）；修复前 8 条字段差异+files 差异，修复后 0 差；全量 **122 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 122 行（`FindEarlierMatch` 递归缩短 converted 的多余余串分支仍未移植）
  - [x] 2026-12-18：`speller` `AutoSelectPreviousMatch` 的 `FindEarlierMatch` 直接缩短路径——直接复用前次候选失败（如 completion 类型不可自动上屏）且新输入无菜单时，从 `previous.end()-1` 向 `previous.start()+1` 逐字符缩短前缀 `after[..end]`，每步 `set_input(prefix)` 重建菜单；遇无菜单停止，若高亮候选整串覆盖 `end`、可自动上屏且 prefix 候选后无 delimiter，则 `engine.commit_composition()` 提交（仅写提交历史、不触发 Session 学习，对齐 C++ 在处理器内直接 `Commit()`），记录 `last_committed/last_commit_type`、`set_input(rest=after[end..])` 重组余串并补齐 C++ 的 update 序列后返回；未命中恢复 `set_input(after)`；`auto_multi.dict.yaml` 增加 `你哈\tniha\t5`（输入 nih 仅 completion 候选），新增 `speller-auto-select-earlier-match`（n,i,h,z：z 时缩短到 ni 命中 table「你」，提交历史 table 你、files 空、余串 hz、通知 `update,update,commit,update,update,update,update`），修复前 7 条字段差异，修复后 0 差；全量 **123 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 123 行（`FindEarlierMatch` 提交后继续 `FindEarlierMatch` 递归拆分的分支仍未移植）
  - [x] 2026-12-18：`speller` `use_space` 与 delimiter 校验——`Speller::process_key` 删除对空格的豁免，统一按 `alphabet.contains(ch) || delimiters.contains(ch)` 校验（对齐 C++ `belongs_to(ch, alphabet_) && !belongs_to(ch, delimiters_)` 返回 Noop；`use_space` 仅解除空格提前 Noop，不意味着空格无需属于 delimiter）；新增 `minimal_speller_use_space`（speller `delimiter: "'"` 不含空格 + `use_space: true`）与 `speller-use-space-not-delimiter`（n,i,space：空格不被 speller 消费，交由编辑器确认「你」，通知 `commit,update,select`）用例，修复前 10 条字段差异+files，修复后 0 差；`key_pipeline_test::speller_use_space_appends_space` 配置补 `speller/delimiter: " '"`（空格在 delimiter 中才 Accepted）；全量 **140 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 140 行
  - [x] 2026-12-18：`Punctuator` `use_space` 与 map `commit` 通知时序——`Punctuator::process_key` 读 `punctuator/use_space`：组合中空格仅在 `!use_space` 时作选词 Noop；`use_space: true` 且有标点定义时，空输入按 map `commit` 推送键输入后交由 Session `request_commit` 提交（`commit_text_typed` 清空输入发 update，得到 `update,commit,update`）；非空输入存在词典段时只 `push_input(空格)` 保留组合与候选（对齐 C++ Punctuator 先 PushInput 再视最后段是否 punct 决定 AutoCommit）；新增 `minimal_punct_space`（`punctuator.use_space: true` + half_shape `" ": {commit: "　"}`）与 `punct-space-alone`（space：提交全角空格 `　`、历史 punct、通知 `update,commit,update`）、`punct-space-composing`（n,space：保持输入 `n `、预编辑 `n `、组合中仍 3 候选、通知 update、files 空）2 例，修复前 11 条字段差异，修复后 0 差；全量 **144 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 144 行
  - [x] 2026-12-18：`Punctuator` 配对符号通知/select——`Context` 增 `request_commit_selected`（设置 `pending_commit_select`）；`Punctuator` 的 `pair` 开/闭两分支先 `push_input(key_text)` 再 `request_commit_selected`，不再在处理器内提前清输入/菜单（由 Session `commit_text_typed` 清空并补 select），通知顺序 `update(push)→commit→update(clear)→select` 对齐 C++ `PairPunct` 确认选中；新增 `minimal_punct_pair_quote`（speller delimiter 仅空格 + punctuator half_shape `"'": { pair: [‘, ’] }`）与 `punct-pair-quote-once`（'→‘）、`punct-pair-quote-twice`（','→‘ 然后 ’）2 例，修复前 3 条 notifications 差异，修复后全字段 0 差；全量 **146 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 146 行
  - [x] 2026-12-18：`Punctuator` 唯一值标点（`ConfigValue`）通知/select——`commit_immediately` 对 `ConfigItem::Value` 分支同样先 `push_input(键)`，用 `request_commit_selected(prefix+符号,"punct")`（distinct from map commit 的 request_commit 不 select），不在处理器内提前清输入/菜单；通知 `update(push)→commit→update(clear)→select` 对齐 C++ `ConfirmUniquePunct→ConfirmCurrentSelection`；新增 `minimal_punct_value`（half_shape `".": "。"`）与 `punct-unique-value-period`（`.`：提交「。」、历史 punct、通知 update,commit,update,select）用例，修复前 1 条 notifications 差异，修复后 0 差；全量 **147 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 147 行
  - [x] 2026-12-18：`Punctuator` 交替标点静默切换——`Context` 增 `highlight_silent(index)`（clamp+同步末段 selected_index，不发 update）；`Punctuator` 同键重复切换列表候选分支改用 `highlight_silent`，对齐 C++ `AlternatePunct` 只改 `segment.selected_index` 无通知；新增 `min-punct-period-twice`（`minimal` 的 `.` 两次：`.` preedit 。 → `．`，step1 无通知，菜单仍两候选 selected_index=1）用例，修复前 1 条 notifications 差异，修复后 0 差
  - [x] 2026-12-18：混合段（词典段 + 标点段）空格整串提交——移除 `Punctuator` 对 composing 空格直接 `request_commit` 的旁路（C++ `!use_space && space && IsComposing` 一律 Noop 交编辑器确认）；`Session::select_candidate_from_key` 在组合段数 >1 时走 `engine.select(index)` 确认末段候选并由 `commit_composition` 输出全串历史（如前段 `phrase 你` + 末段 `punct 。`），对前段 genuine 候选逐段调用 `learn_selected_entry`（学习 你、punct 不学），同步 `last_committed`/`last_commit_type`/`commit_serial`、Lua 历史、编码历史与预测刷新；新增 `min-punct-period-space`（n,i,.,space：commit `你。`、历史 phrase 你 + punct 。、files 学习 ni 你、通知 commit,update,select）用例，修复前 5 条字段差异+files，修复后 0 差；全量 **149 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 149 行
  - [x] 2026-12-18：`Punctuator` 数字分隔符（`digit_separator_action: commit` 路径）——读 `punctuator/digit_separators`（默认 `.:`）与 `punctuator/digit_separator_action`；当提交历史末条为 `thru`/`raw` 且以 ASCII 数字结尾、组合为空、当前符号为分隔符且有 punct 定义时，`push_input(分隔符)` 后 `request_commit(分隔符,"punct")` 直出（对应 C++ `ConvertDigitSeparator` PushInput→punct_number 翻译→`digit_separator_commit` `Commit()`）；新增 `minimal_digit_separator` 与 `punct-digit-separator-commit`（`1` 未处理记 thru，`.` 提交 punct `.` 通知 `update,commit,update`，`2` 未处理记 thru）用例，修复前 13 条字段差异，修复后 0 差；全量 **150 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 150 行（默认非 commit 的 `Forward()`/`punct_number` segment/tag + 下一数字键合并提交路径仍未实现）
  - [x] 2026-12-18：`key_binder` `send` / `send_sequence` 差分覆盖——新增 `minimal_binder_sequence`（bindings F1 send_sequence:"ni"、F2 send:"a"）与 `binder-send-sequence-ni`（F1→输入 ni、preedit ni、两次 update、菜单 你 phrase）、`binder-send-single-a`（F2→输入 a、菜单 爱 phrase、一次 update）用例；oracle/Rust 全字段 0 差，确认合成键顺序回放、输入构建/通知次数已对齐，无需改代码；全量 **153 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 153 行
  - [x] 2026-12-18：`Speller` `expecting_an_initial` 当前段起点条件——`Speller::process_key` 对齐 C++ `expecting_an_initial`：`caret==0 || caret==composition().get_current_start_position()` 即视为期待首字母（不再只看前一个字符是否 finals 或非 alphabet），修正确认段/空段后按非首字母被误收问题；新增 `key_pipeline_test::speller_expects_initial_at_current_segment_start`（alphabet zb/initials z，input zb、空末段 [2,2]、caret2：b 拒绝保持 zb，z 接受）；全量 **1048 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **153 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 不变，`check_golden.sh` rc=0
  - [x] 2026-12-18：`Punctuator` 数字分隔符非 commit（默认 Forward）完整路径——`PunctSegmentorWithConfig` 读 `digit_separators`（默认 `.:`），start=0 且分隔符处于数字后时给段打 `punct_number`；`PunctTranslator` 增 `punct_number` 分支（输出原分隔符 SimpleCandidate type punct）并修正按当前段 input 匹配 tag（避免多段翻译时后续 raw 段误用前段 punct_number 坐标）；Punctuator 默认 action 在数字后遇到分隔符时 push_input + `request_digit_separator_forward`，Session set_input 后对 composition `forward()` 并清 context menu（得到 `[punct_number guess, empty void]`、menu0、input/preedit `.`、仅 update）；下一数字/空格键在 comp[0] punct_number 覆盖整串时 `abort_composition`（update+abort）→ `push_input(input+ch)`（update）→ `request_commit_composition`，Session 新增 pending commit-composition 处理：`engine.commit_composition()` 提交全串 `.2`、历史 `punct "."` + `raw "2"`、同步 Session last_committed/type/serial/Lua/encode/refresh（通知 update,abort,update,commit,update）；新增 `punct-digit-separator-forward`（minimal 默认配置 `1 . 2`）用例，修复前 step1/2 共 8 条差异（含 commit `.2`/history），修复后全字段 0 差；全量 **154 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 154 行
  - [x] 2026-12-18：`Punctuator` 数字分隔符再解释为普通标点（`ReconvertDigitSeparatorAsPunct`）——输入恰为数字分隔符且 comp[0] 为 `punct_number`（默认非 commit 状态）时，再按同键把该段 tag 从 `punct_number` 改为 `punct`、status=Void 并 `reopen_previous_segment()`（trim 尾部空 void 段并发 update），不追加输入；Engine sync 重组后得到单段 punct [0,1]、menu 两候选 。/．、preedit 。；新增 `punct-digit-separator-reconvert`（minimal `1 . .`）用例，修复前 9 条字段差异（input `..`、menu/punct_number 等），修复后全字段 0 差；全量 **155 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 155 行
  - [x] 2026-12-18：`Recognizer` `use_space` 开关——`Recognizer::process_key` 读 `recognizer/use_space`（默认 false），仅 `code>0x20 && code<0x7f` 或 `use_space && space` 才参与模式匹配（对齐 C++ `ProcessKeyEvent`；此前 Rust 将 0x20 空格无条件纳入，导致带尾部空格 pattern 抢先消费空格而非交编辑器确认）；新增 `minimal_recognizer_space`（recognizer patterns `space_pair: "^n $"`、未开 use_space）与 `recognizer-space-ignored-without-use-space`（n,space：space 不被识别器消费，ExpressEditor 确认「你」，学习 test.userdb，通知 commit,update,select）用例，修复前 10 条字段差异+files，修复后 0 差；全量 **156 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 156 行
  - [x] 2026-12-18：`Selector` 小键盘数字选词——`Selector::process_key` 改按 keycode 判定候选下标：ASCII `0x31..0x39/0x30` 与 X11 小键盘 `KP_1..KP_9/KP_0`（`0xffb1..0xffb9/0xffb0`）均映射到 1..9/0（同 C++ `Selector::ProcessKeyEvent` `XK_KP_0..9` 分支）；alternative_select_keys 仍按字符匹配；新增 `select-keypad-digit`（minimal b, KP_2：选第 2 候选「百度」提交，历史 phrase 百度、通知 commit,update,select）用例，修复前 KP_2 未消费（无提交），修复后全字段 0 差；全量 **157 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 157 行
  - [x] 2026-12-18：`Navigator` 小键盘导航与光标移动通知——`Navigator::process_key` 支持 `KP_Home(0xff95)`/`KP_End(0xff9c)` 与 Home/End 同行为，`KP_Left/KP_Up(0xff96/0xff97)` 光标左移一字符、`KP_Right/KP_Down(0xff98/0xff99)` 右移一字符；Home/End 与 keypad 左右移动后 `notify_update()`（对齐 C++ `set_caret_pos` update），左右移动前 `clear_menu()` 让 Session 按新 caret 前缀重同步 segment 菜单；新增 `navigator-keypad-home`（n,i,KP_Home：caret0、通知 update）、`navigator-keypad-left`（n,i,KP_Left：caret1、Engine 重组 active 前缀 n、segments[0].end1、menu 3 候选 你/你好/诺 preedit n quality 同 n）2 例，修复前共 7 条字段差异，修复后 0 差；全量 **159 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 159 行
  - [x] 2026-12-18：`Selector` alternative_select_keys 排他 + `ExpressEditor` 字符 DirectCommit——`Selector` 当 `menu/alternative_select_keys` 非空且非 ctrl 时只按该串字符定位下标，不再回退 ASCII/小键盘数字（对齐 C++ if/else if）；`ExpressEditor::process_key` 补字符处理器：非 fluid 且可打印 0x21..0x7e（无 ctrl/alt/super）且正在组合时 `request_commit_composition()` 返回 **Rejected**（对齐 C++ `Editor::DirectCommit` ctx->Commit()+kRejected），fluid 则 push_input+begin_editing Accepted；`Context::has_pending_commit_composition` 使 Engine 暂缓 `notify_unhandled_key`，Session 在处理 pending commit composition 后若 accepted=false 再发 unhandled_key 通知并调用 on_unhandled_key（写入 thru 记录）后返回 false；新增 `minimal_select_alt`（`menu.alternative_select_keys: "asdf"`）与 `select-alternative-keys-disable-digits`（b,2：2 不选第2候选，编辑器 DirectCommit 提交 phrase 把，随后 unhandled_key:2 记 thru 2，通知 commit,update,unhandled_key:2，files 空）用例，修复前 5 条差异+files，修复后全字段 0 差；全量 **160 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 160 行
  - [x] 2026-12-18：`ExpressEditor`/`FluidEditor` `editor/char_handler` 配置——`ExpressEditor` 增 `char_handler: EditorCharHandler::{DirectCommit,AddToInput,Noop}`（fluid 默认 AddToInput，express 默认 DirectCommit），`ensure_loaded` 读 `editor/char_handler`（direct_commit/add_to_input/noop，非法保留默认），未绑定可打印字符按处理器分派；新增 `minimal_editor_char_noop`（`editor/char_handler: noop`）与 `editor-char-handler-noop-keeps-composition`（minimal b,`;`：`;` 未绑定不被编辑器提交，保持组合 b/预编辑 b/菜单4 候选，unhandled_key:semicolon 仅记录 thru `;`、files 空）用例，修复前会按 DirectCommit 提交 把，修复后全字段 0 差；全量 **161 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 161 行
  - [x] 2026-12-18：`Recognizer` `GetMatch` 起点/confirmed 约束——`Recognizer::process_key` 改为对 `input+ch` 从 `composition().get_confirmed_position()` 起的 active input 做 `Regex::find`，要求匹配终点等于 active input 末尾且匹配起点（加 confirmed offset）等于 `composition().get_current_end_position()` 或任一既有 segment.start（对齐 C++ `RecognizerPatterns::GetMatch` regex_search 后检查 end==input.length 与 start==j / segment start）；新增 `minimal_recognizer_tail`（pattern `late_match: "i;"`）与 `recognizer-rejects-mid-token-match`（n,i,`;`：`i;` 起点位于当前段中间不在 allowed starts，识别器不消费 `;`，Editor DirectCommit 提交 phrase 你、unhandled_key:semicolon 记 thru `;`，通知 commit,update,unhandled_key:semicolon）用例；修复前旧全串 find 会接受 `;`，修复后全字段 0 差；全量 **162 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 162 行
- [ ] W2.6 Filter 对齐：`simplifier/opencc` 真实词级多形式与随机转换；`contextual_translation` 仅对指定类型按原权重+grammar+真实句尾；`reverse_lookup_filter` 多实例/tag/原地注释；`single_char_filter` 解包 genuine；`memory` 完整提交学习；`unity_table_encoder`；`cjk_minifier`。
  - [x] 2026-12-18：`single_char_filter`（引擎组件 `engine::filter::SingleCharFilter` 与影子/合并侧 `gears::single_char_filter::reorder`）改用 `get_genuine_candidate` 解包 Shadow/Uniquified 并确认内层为 `PhraseCandidate` 且类型 `table`/`user_table`；单字判定改取外层显示文本长度（同 C++ `cand->text()`），连续表类运行在首个非表候选处停止；更新既有测试夹具为 `PhraseCandidate`，新增 Shadow 解包与显示文本长度回归 2 条；全量 97 cases 0 未解释 / golden 不变
  - [x] 2026-12-18：`reverse_lookup_filter` 原地注释对齐——`ReverseLookupFilter::process` 改用 `get_genuine_candidate` 递归解包 Shadow/Uniquified，仅对真实 `PhraseCandidate`/`SentenceCandidate` 克隆改注释并重建外层包装（保留外层类型/文本/注释继承/其余成员；非 Phrase 的 SimpleCandidate 不再被重建）；`ShadowCandidate::with_item`/`UniquifiedCandidate::with_replaced_item` 提供无副作用重建，`SentenceCandidate` 补 `Clone`；新增模块内 3 条单测（Shadow 内层注释、Uniquified/Sentence 结构保留、非 Phrase 不改）；全量 97 cases 0 未解释 / golden 不变
  - [x] 2026-12-18：`reverse_lookup_filter@rev` 多实例命名空间配置——`from_config` 归一 bare 为 `reverse_lookup`，`{ns}/dictionary` 优先（`@rev` 读 `rev/dictionary`，另兼容 `name_space/dictionary` 与旧 `target/dictionary` 回退），bool/tags/comment_format 均按 `{ns}` → `name_space` → `reverse_lookup_filter` 回退（同 C++ Ticket 命名空间）；新增 `minimal_reverse_filter_ns`（script_translator + `reverse_lookup_filter@rev` + `rev/dictionary: compare`）与 `reverse-filter-namespace-dictionary` 用例（`你` 不被 test 反查表误注释 `ni`），全量 102 cases 0 未解释 / 89 条已登记 / 0 过期，golden 102 行
  - [x] 2026-12-18：`reverse_lookup_filter` 多实例叠加差分覆盖——新增 `minimal_reverse_filter_multi`（两个实例 `@a`/`@b` 依次挂在 uniquifier 前；`a` 用 `comment_format: [xform/^ni$/a/]` 设置注释，`b` 用 `append_comment: true` + `comment_format: [xform/^ni$/b/]` 追加）与 `reverse-filter-instances-append`（n,i：完整候选「你」comment `a b`，补全「你好」`nihao nihao`、诺 `no no` 按系统 comment 追加）；oracle/Rust 全字段 0 差，确认组件链顺序、实例命名空间 comment_format 与 append 语义已对齐，无需改代码；全量 126 cases / 0 未解释 / 57 条已登记 / 0 过期，golden 126 行
  - [x] 2026-12-18：`cjk_minifier` 别名差分覆盖——新增 `minimal_cjk_minifier`（standard script_translator 链 filters 中 `cjk_minifier` 替换 `charset_filter` 位置）与 `cjk-minifier-ha`（h,a）、`cjk-minifier-ha2`（h,a,h,a）用例：过滤含扩展 CJK 的「㓎/㓎哈」，候选仅好/哈（comment 与 charset_filter 规则一致）；oracle/Rust 全字段 0 差，确认 Deploy 将 cjk_minifier 作为 CharsetFilter 别名、默认命名空间生效，无需改代码；全量 **142 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 142 行
  - [x] 2026-12-18：`fluid_editor` `AddToInput` 已选段+raw 尾段——`ExpressEditor::fluid` 未绑定可打印字符 push_input+begin_editing Accepted（char_handler 默认 AddToInput）；Session::set_input 检测实际 Engine composition 末段 tag `raw` 且前段含选中 abc 候选时清空 context menu 并跳过 engine_links 搬运（C++ 末段 raw 无候选、context 菜单空、preedit 显示已选文本+raw 字符），避免旧整串候选菜单/preedit `把b;`；新增 `minimal_fluid`（express_editor→fluid_editor）与 `fluid-editor-adds-unbound-char`（b,`;`：input `b;`、segments abc[0,1]+raw[1,2] 均 guess、context menu0、preedit `把;`、通知 update）用例，修复前 menu.count/preedit 2 条差异，修复后全字段 0 差；全量 **163 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 163 行
  - [x] 2026-12-18：`fluid_editor` 空格 Confirm（auto_commit=false 选中不提交）——`ExpressEditor::run_action(Confirm)` 在 fluid 且 context 有菜单时清 context 菜单并 `request_confirm_selection()`（交 Engine.confirm_current_selection 按 `_auto_commit=false` 走 OnSelect→mark Confirmed+forward 空尾段+notify_select，不提交/不学习），express 保持原 select 提交路径；新增 `fluid-editor-space-confirm`（minimal_fluid b,space：input b、preedit 把、commit空、segments abc confirmed + void [1,1]、通知仅 select、files 空）用例，修复前 9 条字段差异+files，修复后全字段 0 差；全量 **164 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 164 行
  - [x] 2026-12-18：ScriptTranslator `effective_input` 多段片段绝对偏移——Engine::translate_segments 传入当前段输入切片且 segmentation.input() 为整串时，旧逻辑因 `input.len()!=segmentation.input().len()` 直接 offset=0，导致已确认段后新的脚本段候选 start/end 相对0、preedit 重复当前码；`effective_input` 对非空 segmentation.input() 且长度不同的切片查找 status<Guess 且匹配 translator tags 的当前段并返回其绝对 `segment.start`（保留旧测试 Segmentation::new 空 input 或找不到时 offset0 回退）；`translate_script_phrases` 用 offset 生成 PhraseCandidate start/end 与 GraphSyllabifier origin；新增 `fluid-editor-second-segment`（minimal_fluid b,space,n,i：第二段候选绝对 start1/end2 或 end3、preedit `把n`/`把ni`）用例，修复前 10 条字段差异（候选坐标相对0、preedit `把nn`/`把nii`），修复后全字段 0 差；全量 **165 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 165 行
  - [x] 2026-12-18：`fluid_editor` Return `CommitComposition` 整串提交与 confirmed 候选学习——`ExpressEditor::run_action(CommitComposition)` 当 fluid+context 有菜单且当前段已有已选候选时 `request_confirm_selection()+request_commit_composition()`：Engine 先 ConfirmCurrentSelection→OnSelect（第二段确认并发 select），Session pending commit composition 再 `engine.commit_composition()` 提交整串「把你」（历史 phrase 把/phrase 你/raw ""、通知 select,commit,update）；Session 在提交前捕获 status>=Confirmed 且带 code 的已选候选按序 `learn_selected_entry`（D-075 DirectCommit Guess 段不学习、digit punct 无 code 不学习均保持），并据候选类型设置 last_commit_type；阴影路径无段候选时保留旧菜单选择提交（修复 API 测试 fluid Return 提交 你）；新增 `fluid-editor-enter-commit`（minimal_fluid b,space,n,i,Return：commit 把你、files ba 把 c1 t1 + ni 你 c1 t2）用例，修复前 10 条字段差异+files，修复后全字段 0 差；全量 **166 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 166 行
  - [x] 2026-12-18：多段 confirmed 提交与 `core_word_length: 2` 差分覆盖——新增 `minimal_fluid_core`（fluid_editor + script_translator 的 `translator/core_word_length: 2`）与 `fluid-core-word-multi-confirmed`（b,space,n,i,Return：首段把 confirmed、第二段你确认后整串提交；oracle/Rust 均 commit 把你、history phrase 把+phrase 你+raw ""、通知 select,commit,update、files 分别为 `ba \t把 c=1 d=1 t=1` 与 `ni \t你 c=1 d=1 t=2`，无额外合并词条）用例；确认该路径按已确认段分别学习整词且与 core_word_length 配置输出一致，全字段 0 差，无需业务代码修改（D-081 的 pending composition 学习实现覆盖）；全量 **167 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 167 行
  - [x] 2026-12-18：`fluid_editor` Ctrl+Return `CommitRawInput` 清除未确认段并提交已确认段——`ExpressEditor::run_action(CommitRawInput)` 与 CommitScriptText 拆开：非空组合时 `clear_non_confirmed_composition()`（移除末段 guess 像「你」，保留 confirmed「把」并 forward 空尾段）+`request_commit_composition()`，Session pending commit 提交 Engine.commit_composition 得到 commit `把ni`（已确认把+尾 raw `ni`）、history phrase 把/raw ""/raw "ni"、通知 commit,update、仅学习 confirmed 把（files ba 把 c=1 d=1 t=1）；新增 `fluid-editor-ctrl-return-raw`（b,space,n,i,Control+Return）用例，修复前 commit bni/history 单 raw/无学习，修复后全字段 0 差；同时新增 `fluid-editor-backspace-after-confirm`（b,space,BackSpace：confirmed 把退回 guess b、菜单4候选、通知 update）覆盖用例 0 差；全量 **169 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 169 行
  - [x] 2026-12-18：`fluid_editor` Shift+Return `CommitScriptText`（脚本文本上屏，不走提交历史/学习）——`composition.rs` 抽自由函数 `script_text(segmentation, keep_selection)`（Composition::get_script_text 委托）；`ExpressEditor::run_action(CommitScriptText)` 改 `context.request_script_commit()`；`Context` 增 pending_script_commit 存取；Session 按键后取 `script_text(composition, true)`（confirmed 把 文本 + guess 你 preedit `ni` → `把ni`）写入 last_committed，随后 `context.clear()` 仅发 update，不推 commit 历史、不写 files；新增 `fluid-editor-shift-return-script`（minimal_fluid b,space,n,i,Shift+Return：commit 字段 把ni、history 空、通知仅 update、files 空）用例，修复前 commit bni/history 单 raw/通知 commit+update，修复后全字段 0 差；全量 **170 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 170 行
  - [x] 2026-12-18：`Editor` Ctrl+Shift+Return `CommitComment` 空注释仍消费按键——`ExpressEditor::run_action(CommitComment)` 对齐 C++ `Editor::CommitComment`：有选中候选但 comment 为空时不产生提交/修改，仍返回 Accepted（不再 Noop 落入 unhandled_key）；新增 `fluid-editor-commit-comment`（minimal_fluid b,space,n,i,Control+Shift+Return：最终 input bni、preedit 把ni、菜单候选 你 phrase comment空、commit/history 空、通知 **[]**）用例，修复前多 unhandled_key:Shift+Control+Return，修复后全字段 0 差；全量 **171 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 171 行
  - [x] 2026-12-18：`Editor` Escape `CancelComposition` 清除未确认段保留 confirmed 前缀——`ExpressEditor::CancelComposition` 调 `clear_previous_segment` 回退到末未确认段起点（bni→b）保留 confirmed 把并留下 [1,1] 空 guess 段，通知 update；Session::set_input 的「已选前缀 + 尾 raw」清 context 菜单/跳过旧候选搬运判定扩展至空尾段（末段 raw 或 start==end），得到 input b、preedit 把、context menu0、segments [abc [0,1] confirmed, empty [1,1] guess]；新增 `fluid-editor-escape-after-confirm`（minimal_fluid b,space,n,i,Escape）用例，修复前 preedit 把b/menu5，修复后全字段 0 差；全量 **172 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 172 行
  - [x] 2026-12-18：`Editor` Ctrl+BackSpace `BackToPreviousSyllable` 先按新输入重组再 reopen 上一段——`ExpressEditor::runAction(BackToPreviousSyllable)` 在 pop_input_by_syllable/PopInput 成功后先对 context.composition 做 `reset(current_input)`（等效 C++ PopInput 同步 update→Engine Compose 弹出未确认尾段并 forward 空段），再 `reopen_previous_segment()`（trim 空尾段并把 confirmed 把 reopen 为 guess 并再发 update）；修复 fluid [confirmed 把,guess 你] bni 按 Ctrl+BackSpace 后 Rust 停留 confirmed+空段/单 update，对齐 C++ 最终单段 abc [0,1] guess、menu5 候选、preedit b、通知 `update,update`；新增 `fluid-editor-ctrl-backspace-syllable`（minimal_fluid b,space,n,i,Control+BackSpace）用例，修复前 5 条字段差异，修复后全字段 0 差；全量 **173 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 173 行
  - [x] 2026-12-18：`Editor` Ctrl+Delete `DeleteCandidate`（XK_DELETE keycode 修正 + 撤词不立即移除当前候选）——`XK_DELETE` 常量由错误 `0xff9f`(KP_Delete) 改为 `0xffff`(X11 Delete，对齐 key_table/C++ editor bindings)；`EditorAction::DeleteCandidate` 改为 `context.request_delete_candidate()` 由 Session 统一收尾：高亮候选存在时先 notify_update 再按候选 code 对用户库 `update_entry(-1)`（不适用于 prediction/sentence，persist）并 notify_delete/run_lua_delete，但**不移除当前菜单候选**（C++ 仅记忆撤词，显示列表保持）；新增 `fluid-editor-control-delete-candidate`（minimal_fluid b,Control+Delete：菜单仍5候选、通知 update,delete、files ba 把 c=-1 d=0 t=1）用例，修复前 unhandled_key 且无 c=-1，修复中错误移除菜单后对齐为保留；单测 `editor_delete_candidate_emits_delete_notification` 更新为 `editor_delete_candidate_requests_session_delete`（keycode 0xffff、pending 标记）；全量 **174 cases / 0 未解释 / 37 条已登记 / 0 过期**，golden 174 行
  - [x] 2026-12-18：`Editor` Delete `DeleteChar` 无字符可删仍消费按键并顺带清零 T9 通知登记——`ExpressEditor::run_action(DeleteChar)` 调 `context.delete_input(1)` 后恒返回 Accepted（对齐 C++ `Editor::DeleteChar` 调 DeleteInput 后 return true）；输入 b 光标在末尾按 Delete 无通知不发 unhandled_key，修复 del 通知 `unhandled_key:Delete`；新增 `fluid-editor-delete-at-end`（minimal_fluid b,Delete：input b、preedit b、菜单5、通知 []）用例，修复后全字段 0 差；同时原 W7.9 `t9-delete-2-notifications` 过期登记已删除（37→36，W7.9 余1条 t9-nav-left notifications）；全量 **175 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 175 行
  - [x] 2026-12-18：ScriptTranslator `enable_correction` 近邻纠错接入（D-091 已落地，取代 D-090 探测回退）——`ScriptTranslator` 增 `enable_correction` 配置读 `{namespace}/enable_correction` 默认 false；`translate` 中启用时对 Syllabifier `enable_correction(NearSearchCorrector)`；`algo::corrector::NearSearchCorrector::search` 仅对长度>=2 前缀做键盘邻键替换，避免单字符缩写 n 经邻键 b/m 误扩成 ba 等错误候选；新增 `minimal_script_correction`（`translator/enable_correction: true`）与 `script-correction-near-neighbor-o`（n,o：n 仍正常3候选 你/你好/诺，no 得正常 诺(no)+纠错 你(ni) quality 1.0000000100000006、preedit no）用例，修复前 n 错产 5 候选4条差异，修复后全字段 0 差；全量 **176 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 176 行
  - [x] 2026-12-18：ScriptTranslator 近邻纠错多位置组合（`NearSearchCorrector` 递归枚举）——`algo/src/corrector.rs` 将单字符替换枚举改为 `collect_variants` 递归：对每个长度>=2 前缀，在最多5处位置独立选择原字符或键盘邻键替换（同 C++ ToleranceSearch threshold=5 的累计 distance 语义），保留原样完整匹配与相邻转置；修复输入 bo 仅单处替换得 诺(no) 而漏掉两处替换 ni→你 的问题；新增 `script-correction-first-letter-neighbor`（minimal_script_correction bo：C++/Rust 菜单均为 你(query ni quality 1.0000000100000006, preedit bo) + 诺(corrected quality 1.0000000080000002, preedit bo)，2候选）用例，修复前 menu.count/text 2条差异，修复后全字段 0 差；全量 **177 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 177 行
  - [x] 2026-12-18：近邻纠错多位置组合单测固化——`algo/tests/corrector_test.rs` 新增 `case_near_multi_position_substitute`（prism ni/no，输入 bo：edge[0][2] 同时含 is_correction 的 ni 与 no），锁定 D-092 多位置邻键替换不漏两处组合；无业务代码改动；全量 **1051 passed / 0 failed / 17 ignored**（新增1条），fmt/clippy 通过；合成差分 **177 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 177 行 `cmp=0`
  - [x] 2026-12-18：`Recognizer` `use_space: true` 消费空格差分覆盖——新增 `minimal_recognizer_space_on`（recognizer `use_space: true` + patterns `space_pair: "^n $"`）与 `recognizer-space-consumed-with-use-space`（n,space：空格被识别器接受 PushInput，input/preedit `n `、单段 tags `[abc, space_pair]` guess、菜单仍 你/你好/诺、通知 update）用例；oracle/Rust 全字段 0 差，确认 D-071 门控后启用分支与 pattern tag 注入已对齐，无需业务代码修改；全量 **178 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 178 行
  - [x] 2026-12-18：`Navigator` 小键盘右移/下移到末尾回绕到开头——`Navigator::process_key` `KP_Right/KP_Down(0xff98/0xff99)` 分支在右侧无字符且 caret>0 时 `begin_editing` + caret 置0 + `notify_update()`（对齐 C++ `RightByChar: MoveRight || GoHome`，不额外清菜单，Engine 以 caret0 重组保留现有候选）；新增 `navigator-keypad-right-wraps`（minimal n,i,KP_Right：in ni、caret0、preedit ni、菜单 你 phrase、通知 update）用例，修复前 caret2/无 update（2条差异），修复后全字段 0 差；全量 **179 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 179 行
  - [x] 2026-12-18：`Navigator` 小键盘左移/上移到开头回绕到末尾——`Navigator::process_key` `KP_Left/KP_Up(0xff96/0xff97)` 分支在 caret==0 且输入非空时 `begin_editing` + caret 置 input.len() + `notify_update()`（对齐 C++ `LeftByChar: MoveLeft || GoToEnd`，不清菜单保持原候选显示）；新增 `navigator-keypad-left-wraps`（minimal n,i,KP_Home,KP_Left：KP_Home 后 caret0，KP_Left 回绕 caret2、preedit ni、菜单 你 phrase、通知 update）用例，修复前 caret0/通知空（2条差异），修复后全字段 0 差；全量 **180 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 180 行
  - [x] 2026-12-18：`ExpressEditor` Home + Delete 中间删字符差分覆盖——新增 `editor-home-delete-char`（minimal n,i,Home,Delete：Home 后 input ni/preedit ni/caret0/菜单 你/通知 update；Delete 删首字符后 input i/preedit i/caret0/无菜单/通知 update）用例，oracle/Rust 全字段 0 差，确认 XK_DELETE 修正后正常 DeleteChar 绑定与 caret 重组/通知口径已对齐，无需业务代码修改；全量 **181 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 181 行
  - [x] 2026-12-18：`Navigator` Ctrl+Left/Ctrl+Right 按音节移动后通知更新——`Navigator::process_key` ctrl 分支（向左 `previous_syllable_start`、向右 `next_syllable_end`）在 `set_caret_pos(target)` 后补 `notify_update()`（ExpressEditor 对应 ctrl 分支亦同步补 notify），对齐 C++ LeftBySyllable/RightBySyllable BeginMove+SetCaretPos 的 update 通知；新增 `editor-control-left-syllable`（minimal n,i,h,a,o,Control+Left：caret0、preedit nihao、单段 [0,5] guess、菜单 你好/你、通知 update）用例，修复前通知为空（1条差异），修复后全字段 0 差；全量 **182 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 182 行
  - [x] 2026-12-18：`Editor` CommitComment 非空注释直接 sink+Clear（不写提交历史/不 notify commit）——`Context` 增 `pending_sink_text` 与 request/take；`ExpressEditor::run_action(CommitComment)` 有非空 comment 时 `context.request_sink_text(comment)`（不再 request_commit raw/手动清输入）；Session 取到 sink text 后写 last_committed=comment、last_commit_type raw，`context.clear()` 仅发 update，不推 commit 历史/不学习，返回 accepted；新增 `minimal_fluid_hints`（fluid_editor + translator spelling_hints:1 + always_show_comments:true）与 `fluid-editor-commit-comment-text`（b,space,n,i,Control+Shift+Return：选中 你 comment ni → commit字段 ni、history空、通知仅 update、files空）用例，修复前 history.len1 与通知 update+commit（2条差异），修复后全字段 0 差；全量 **183 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 183 行
  - [x] 2026-12-18：`Navigator` Ctrl+Left/Ctrl+Right 无位移不发 update——修正 D-098 的过度通知：`Navigator::process_key` ctrl 分支仅当 `target != caret` 才 `begin_editing+set_caret_pos+notify_update()`；caret 已在末尾按 Ctrl+Right（nihao，caret5）保持 caret5、preedit nihao、菜单 你好/你、通知 **[]**；新增 `editor-control-right-syllable`（minimal n,i,h,a,o,Control+Right）用例，修复前多 update（1条差异），修复后全字段 0 差；原有 Control+Left 移动用例仍通知 update；全量 **184 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 184 行
  - [x] 2026-12-18：`Navigator` Ctrl+Left 已在开头无位移不发 update 差分覆盖——新增 `editor-control-left-at-start`（minimal n,i,KP_Home,Control+Left：KP_Home 后 caret0，Ctrl+Left 不动、input/preedit ni、菜单 你 phrase、通知 []）用例，oracle/Rust 全字段 0 差，确认 D-100 target==caret 保护同样适用于左边界，无需业务代码修改；全量 **185 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 185 行
  - [x] 2026-12-18：`Navigator` Ctrl+Right 从开头实际移动音节并发 update 差分覆盖——新增 `editor-control-right-syllable-step`（minimal n,i,h,a,o,KP_Home,Control+Right：KP_Home caret0，Ctrl+Right 后 caret5、input/preedit nihao、菜单 你好/你、通知 update）用例，oracle/Rust 全字段 0 差，确认 D-100 的 target!=caret 实际移动分支通知正确，无需业务代码修改；全量 **186 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 186 行
  - [x] 2026-12-18：NearSearchCorrector 完整键盘邻键表——`algo/src/corrector.rs` `keyboard_neighbors` 按 C++ `keyboard_map` 补齐数字 `1..0`、`- = [ ] \ ; ' , . /` 全部邻键映射（原仅 a-z 字母），与 C++ NearSearch 键盘容差布局一致；新增 `corrector_test::case_near_digit_keyboard_neighbor`（prism `1i`,`2i`，输入 `1i`：edge[0][2] 含 is_correction 的 `2i`）；全量测试 **1052 passed / 0 failed / 17 ignored**，fmt/clippy 通过；合成差分 **186 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 186 行 `cmp=0`
  - [x] 2026-12-18：`fluid_editor` `editor/char_handler: direct_commit` 覆盖流体默认 AddToInput——新增 `minimal_fluid_direct_char`（fluid_editor + editor.char_handler direct_commit）与 `fluid-editor-direct-char-override`（b,`;`：`;` 走 DirectCommit 提交 phrase 把（history phrase 把+thru `;`）、随后 unhandled_key:semicolon、通知 commit,update,unhandled_key:semicolon、files空）用例；oracle/Rust 全字段 0 差，确认 D-076 配置解析对 fluid 默认 AddToInput 的覆盖生效，无需业务代码修改；全量 **187 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 187 行
  - [x] 2026-12-18：`Editor` ToggleSelection 在 fluid 下确认当前选中候选但不自动提交——`ExpressEditor::run_action(ToggleSelection)` 当 fluid + context 菜单有候选 + 当前段已有 selected candidate 时清 context 菜单并 `request_confirm_selection()`（走 Engine ConfirmCurrentSelection→OnSelect，一段末 auto_commit=false 标 Confirmed+forward 空尾段+notify_select，不提交/不学习），express 或无段候选阴影路径保持原 select_menu_candidate；新增 `minimal_fluid_toggle_f5`（fluid_editor + editor.bindings F5: toggle_selection）与 `fluid-editor-toggle-selection-f5`（b,F5：input b、preedit 把、commit空、history空、segments abc confirmed+void [1,1]、菜单空、通知仅 select、files空）用例，修复前错误提交 把/files 学习/通知 commit,update,select（9条字段+files差异），修复后全字段 0 差；全量 **188 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 188 行
  - [x] 2026-12-18：`ExpressEditor` F5 `toggle_selection` 自动提交对照覆盖——新增 `minimal_express_toggle_f5`（express_editor + editor.bindings F5: toggle_selection）与 `express-editor-toggle-selection-f5`（b,F5：Express 选中 把 并 auto_commit=true 提交；commit 把、history phrase 把、通知 commit,update,select、files ba 把 c=1 d=1 t=1）用例；oracle/Rust 全字段 0 差，与 D-105 fluid 不提交/files空形成对照，无需业务代码修改；全量 **189 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 189 行
  - [x] 2026-12-18：`ExpressEditor` F5 `commit_raw_input` 差分覆盖——新增 `minimal_express_raw_f5`（editor.bindings F5: commit_raw_input）与 `express-editor-commit-raw-f5`（b,F5：最终 input/preedit 空、commit `b`、history 单 raw `b`、菜单空、通知 commit,update、files空）用例；oracle/Rust 全字段 0 差，确认 D-083 拆分的 CommitRawInput 在 express 单段 guess 组合下提交结果/清理/通知与 C++ 一致，无需业务代码修改；全量 **190 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 190 行
  - [x] 2026-12-18：`ExpressEditor` F5 `commit_script_text` 对照覆盖——新增 `minimal_express_script_f5`（editor.bindings F5: commit_script_text）与 `express-editor-commit-script-f5`（b,F5：guess 段 preedit 文本 b 经 sink 上屏；commit字段 `b`、input/preedit空、history空、通知仅 update、files空）用例；oracle/Rust 全字段 0 差，确认 D-084 抽取的 script_text/clear 语义对 express 同样生效，无需业务代码修改；全量 **191 cases / 0 未解释 / 36 条已登记 / 0 过期**，golden 191 行
- [ ] W2.7 补齐特殊 Translator：`reverse_lookup_*` 完整元数据、`echo` 原生惰性语义、`history` tag/排序、`schema_list` 活跃列表与时间排序、`switch` 单选/折叠/持久化。
  - [x] 2026-12-18：引擎菜单搬运保持 `MergedTranslation`/filter 链最终顺序——`Menu::all_candidates` 先 `prepare_all` 应用原始流与 uniquifier 合并补丁再克隆；Session 引擎路径不再把已备候选与原链接拆开按 script/other 重排，按菜单顺序直接进入 collected（脚本候选仍按原规则做 simplifier 转换，echo `raw` 仍延后去留）；`has_reliable_phrase` 区分影子/引擎路径；新增 `minimal_history`（script+history）与 `minimal_echo`（script+echo）方案及 `history-translator-recall`、`echo-translator-raw`、`echo-translator-suppressed` 3 例，全量 100 cases 0 未解释 / 127 条已登记 / 0 过期，golden 100 行；剩余：`reverse_lookup_*` 完整元数据、schema_list 活跃列表/时间排序、switch 单选折叠持久化
  - [x] 2026-12-18：`reverse_lookup_translator` 查询口径——`enable_completion` 未显式配置时默认 false（同 C++ 构造覆盖），默认走 `Syllabifier(delimiters, completion=true, strict_spelling)` 音节图 + `Dictionary::lookup` 且仅取 `rbegin` 最高终点桶（要求 `end == consumed`，整段未消费即无候选）；显式 `enable_completion: true` 时直接走 `lookup_words_limited(code, predictive=true, 100)`，不再叠加切分词流；读取 `{ns}/delimiter`（回退 speller/delimiter）、`strict_spelling`；Session `shadow_path` 仅在方案未声明 `engine/translators` 时回退影子翻译器（显式声明后引擎链无候选即空）；消解全部 36 条 reverse-ni* 旧 W2.2 登记与 2 条 correction-typo 首步 menu.count 旧登记（账本 127 → 89 条），全量 101 cases 0 未解释 / 89 条已登记 / 0 过期，golden 101 行不变；剩余：reverse_lookup_* 更完整元数据/多实例差分、schema_list/switch
  - [x] 2026-12-18：Predictor 生命周期（无 `predict_translator` 方案）——`Session::refresh_prediction` 在 predictor 命中且有候选但 schema 未声明 `predict_translator`/`predict_translator@*` 时，改为向 Context 组合末尾追加 `prediction`/`placeholder` 段（`SegmentStatus::Guess`、空 Menu）并发一次 `update`（对齐 C++ Predictor `CreatePredictSegment` + update notifier），不再直接向 context 菜单塞候选；`process_key` 对 prediction 占位段：Backspace/Escape 调 `clear_prediction` + `context.clear()`（仅 update、不触发 unhandled/revert）、空格手动发 commit+clear、追加 `raw ""` 历史记录并刷新；数字键 1–9 在空预测段消耗无通知；`Session::get_status.is_composing` 改用 `Context::is_composing()`（含占位段）；`Engine::select_covering_input_deferred` 允许 Session 在预测刷新后再发 `notify_select`（顺序 commit→update→predict update→select）；无 `predict_translator` 时全部 predict-* 用例与 C++ oracle 一致，消解 28 条旧 W2.7 登记（账本 85 → 57 条），全量 104 cases 0 未解释 / 57 条已登记 / 0 过期，golden 不变；API 测试 schema 补声明 `predict_translator` 走既有候选路径
  - [x] 2026-12-18：`predict_translator` 真实候选路径——`refresh_prediction` 检测 schema 声明 `predict_translator`/`predict_translator@*` 时同样创建 `prediction/placeholder` 占位段（Guess），并把按 grammar 排序后的 prediction 候选同时放入段菜单（`segment.menu=RefCell<Menu>`，start=end=input bytes）与 context 菜单，发一次 update（通知顺序 commit→update→predict update→select）；`process_key` prediction 占位段 Backspace/Escape 对真实候选段同样消费清除（accepted、仅 update、无 unhandled/学习回滚）；新增 `minimal_predict_translator`（predictor processor + script/predict translators）与 `predict-translator-after-commit`/`predict-translator-backspace` 2 例（case options `prediction: true`），与 oracle 全字段 0 差（含 step2 通知序列与 BackSpace files 快照）；全量 **107 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 107 行；API `backspace_clears_prediction_candidates` 断言按 C++ Predictor accepted 更新
  - [x] 2026-12-18：预测候选真实选择路径——`process_key` 的 prediction 占位段分支仅当占位段菜单为空时拦截空格（raw "" commit）/数字键；占位段菜单有候选（`predict_translator` 方案）时空格与数字 1–9 交还引擎正常管线，按 Context 菜单选中 prediction 候选并提交（commit_history 追加 `{"type":"prediction","text":"世界"}`、通知 `commit,update,select`、不学习 prediction 词条）；新增 `predict-translator-space-select`（space 确认）与 `predict-translator-digit-select`（数字 1 选择）2 例，全量 **109 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 109 行
  - [x] 2026-12-18：`reverse_lookup_translator` prefix/suffix 剥离与 `tips` prompt——`ReverseLookup::translate` 改为先按 `{ns}/prefix` 匹配剥离，再在剥离后的 code 上按 `{ns}/suffix` 剥离（修复旧链式 `strip_suffix(...).unwrap_or(input)` 在前缀命中但后缀不匹配时回退原串的 bug）；`Translator` trait 增 `take_prompt()` 默认 None，`Engine::translate_segments` 在每段 translate 后把非空 prompt 写回 `segment.prompt`；`ReverseLookupTranslator` 增 `pending_prompt`，当 `{ns}/prefix` 非空且该段输入以其开头时返回 `{ns}/tips`（对齐 C++ `ReverseLookupTranslator::Query` 在 `start>0` 时 `segment.prompt = tips_`）；新增 `minimal_reverse_meta`（`prefix: "r"` + `tips: "反查提示"`、无 suffix）与 `reverse-prefix-tips-prompt`（r,n,i：每步 prompt `反查提示`，rn 出现「你/你好/诺」reverse_lookup 候选 comment ni/nihao/no preedit rn，rni 命中「你」start0 end3）用例，oracle/Rust 全字段 0 差；全量 **127 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 127 行
  - [x] 2026-12-18：`reverse_lookup_translator` target 精确解析与 entry comment 回退——`ReverseLookup::from_config_with_namespace` 的 `reverse` 改 `Option<ReverseDb>`：`{ns}/target` 默认 `translator`，严格读取 `{target}/dictionary`（缺失时不再错误回退 `translator/dictionary`），仅有目标词典才加载 reverse.bin；`translate` 当 reverse 存在且查到非空 tips 时套 `comment_format`，否则回退 `DictEntry.comment`（不套 formatter），对齐 C++ `ReverseLookupTranslation::Peek` 的 `!tips.empty() ? tips : entry->comment`；新增 `minimal_reverse_completion_comment`（reverse_lookup `dictionary: auto` + `target: compare` + `enable_completion: true`，compare 无 `compare/dictionary` 故反向库缺失）与 `reverse-completion-entry-comment`（n：候选「你」comment `~i`（补全 entry.comment）、type reverse_lookup、preedit n、start0 end1）用例，修复前 5 条字段差异（comment ni→~i 等），修复后 0 差；全量 **128 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 128 行
  - [x] 2026-12-18：`reverse_lookup_translator` 预测补全保留重复词条——`Dictionary` 拆出 `lookup_words_filtered_limited_inner(..., dedup: bool)`，新增 `lookup_words_limited_with_duplicates`（保留 C++ `LookupWords(predictive=true)` 原始迭代流中的重复词条，不写 `seen`），常规 `lookup_words_limited` 仍去重不影响 script/table；`ReverseLookup::translate` enable_completion 分支改调该方法，重复词条交引擎 `UniquifiedTranslation` 折叠为 `uniquified` 外层候选，对齐 C++ 输出类型/顺序；`minimal_reverse_completion_comment` 改回 `dictionary: test`，新增 `reverse-completion-entry-comment`（n：uniquified 你/你好、诺单条、comment ~i/~ihao/~o）与 `reverse-completion-entry-comment-h`（h：哈、㓎、好全部 uniquified、comment ~a/~ao）2 例均 0 差；全量 **129 cases / 0 未解释 / 57 条已登记 / 0 过期**，golden 129 行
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
  - [x] 2026-12-18：`UserDbValue::pack` 浮点格式——`format_cpp_double` 近似 C++ ostream 默认 `%.6g`，修为 `c=1 d=1.09501 t=2` 等 files 精确输出，消解 `min-learn-commit-again-case-files` 旧登记（见 D-052）
  - [x] 2026-12-18：Memory 事务回滚（未处理 BackSpace 撤销最近提交）——`Session::learn_selected_entry` 在写入前 `commit_pending_transaction()` + `new_transaction()` 建内存快照并记录 touched（组件+整词）到 `learned_entries`；`on_unhandled_key` BackSpace 改调用 `revert_user_dict_transaction`（`UserDictionary::revert_recent_transaction` 恢复 entries/tick），通过新增 `raw_key/packed_entry` 对比恢复后内存生成 `UserDbOp::Delete/Update` 投递写线程（tabledb 走全量导出），使先前异步落盘的 learned 条目被撤销；非 BackSpace 未处理键 `commit_pending_transaction` 结束窗口；`UserDbWriter` 队列改 `UserDbOp::{Update,Delete}` 按序执行；消解 `idle-backspace-after-space-case-files` 旧登记（files 恢复 `{}`），账本 **38 → 37 条**且 W4.7 清零；全量 132 cases / 0 未解释 / 37 条已登记 / 0 过期，golden 不变（`cmp=0`）
  - [ ] 剩余：正提交 tick 与读时衰减、真实 WriteBatch/事务 3 秒窗口/失败回滚、dirty 落盘成功后清除、encoded 用户词、补全限制、只读/禁用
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
