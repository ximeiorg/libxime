//! 会话：一次输入过程的全部状态。

mod commit;
mod input;
mod switcher;
mod translate;
pub(crate) mod translators;

use crate::userdb::UserDbWriter;
use crate::*;
use engine::context::Context;

pub struct Session {
    pub(super) engine: Engine,
    pub(super) schema_id: String,
    pub(super) schema_name: String,
    pub(super) last_committed: Option<String>,
    /// 累积提交缓冲（参考 `Session::commit_text_`）：`get_commit` 读取后清空。
    pub(super) commit_buffer: String,
    pub(super) last_active: std::cell::Cell<std::time::Instant>,
    /// 后处理器直接 sink 的追加提交文本（C++ `ShapeProcessor` → `session.OnCommit`），
    /// 随 `get_commit` 读走并拼在 `last_committed` 之后。
    pub(super) pending_commit_suffix: String,
    /// 每次上屏递增；调用方靠它区分「新的一次上屏」和「还没变的上屏结果」。
    pub(super) commit_serial: u64,
    pub(super) page_size: usize,
    pub(super) page_no: usize,
    pub(super) translators: Vec<dict::translator::ScriptTranslator>,
    pub(super) dictionaries: Vec<std::sync::Arc<Dictionary>>,
    pub(super) simplifiers: Vec<(
        String,
        Vec<String>,
        gears::simplifier::Simplifier<gears::opencc::Opencc>,
    )>,
    pub(super) reverse: Option<storage::reverse::ReverseDb>,
    pub(super) user_dict: Option<dict::user_dictionary::UserDictionary>,
    pub(super) user_dict_enabled: bool,
    pub(super) user_db_path: Option<std::path::PathBuf>,
    /// 常开的 LevelDB 句柄 + 写线程投递队列。
    ///
    /// 参考实现是「库一直开着、上屏时写」。但这里的 LevelDB 是单线程实现，
    /// 合并（compaction）跑在写路径里，十万条的用户库一次写就可能阻塞几百毫秒。
    /// 所以写入仍然落到同一个库，只是改由写线程执行，按键不等 I/O。
    pub(super) user_db: Option<UserDbWriter>,
    /// 用户词典用文本后端（`db_class: tabledb`）而不是 LevelDB。
    pub(super) user_db_tabledb: bool,
    /// 部署器身份 user_id，写入 userdb 元数据 `/user_id`。
    pub(super) user_id: String,
    pub(super) lua_filters: Vec<plugin_lua::LuaFilter>,
    pub(super) lua_runtimes: Vec<std::sync::Arc<std::sync::Mutex<plugin_lua::LuaRuntime>>>,
    /// 已接入 Engine Context 的 Lua 通知回调 `(kind, connection_id)`。
    pub(super) lua_notifier_ids: Vec<(u8, u64)>,
    /// `Session::set_input` 内部 `engine.set_input` 触发 update 时暂缓直连
    /// Lua update 回调，统一在组合完成后由 `run_lua_update` 发一次。
    pub(super) lua_update_suppressed: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub(super) correction: Option<std::sync::Arc<std::sync::Mutex<CorrectionTranslator>>>,
    pub(super) correction_taps: Vec<TapInfo>,
    pub(super) predictor: Option<PredictEngine>,
    pub(super) grammar: Option<std::sync::Arc<Octagram>>,
    /// W1.7：引擎脚本翻译器共享资源（用户词典/语法）。
    pub(super) resources: std::sync::Arc<dict::translator::SharedResources>,
    pub(super) last_commit_type: Option<String>,
    pub(super) prediction_iteration: i32,
    pub(super) syllable_spans: Vec<(usize, usize)>,
    pub(super) learned_entries: Vec<dict::user_dictionary::DictEntry>,
    /// C++ `ScriptTranslator::queue_`：已识别 guess 段的学习队列，跨提交保留，
    /// 直到出现未识别段或 Confirmed 段才 flush（`ConcatenatePhrases`）。
    pub(super) learn_queue: Vec<commit::LearningEntry>,
    pub(super) chord_enabled: bool,
    /// schema 配置了 `ascii_composer/switch_key` 时，释放键需要透传给 Engine。
    pub(super) ascii_switch_enabled: bool,
    /// `engine/translators` 声明 `table_translator` 时，词典按编码语义查询。
    pub(super) table_translator: bool,
    /// `engine/translators` 声明 `t9_date_translator` 时的日期快捷码配置。
    pub(super) t9_date: Option<plugin_t9::date_translator::DateTranslatorConfig>,
    /// `engine/filters` 声明 `t9_filter` 时转换候选 preedit。
    pub(super) t9_filter: bool,
    pub(super) t9_display_original_preedit: bool,
    /// T9 右选候选捕获的 (text, 编码) 栈，供 Forget 回滚。
    pub(super) t9_commit_captures: Vec<(String, String)>,
    pub(super) reverse_lookup_filter: Option<gears::reverse_lookup::ReverseLookupFilter>,
    pub(super) charset_filter: bool,
    pub(super) single_char_filter: bool,
    /// `engine/filters` 声明 `uniquifier` 时合并同文本候选。
    pub(super) uniquifier: bool,
    pub(super) switch_translator: bool,
    pub(super) schema_list_translator: bool,
    pub(super) schema_list: Vec<(String, String)>,
    /// `schema_list_translator` 组件读当前方案 id 的共享槽（切方案时回写）。
    pub(super) schema_list_current: std::sync::Arc<std::sync::Mutex<String>>,
    pub(super) enable_encoder: bool,
    pub(super) encode_commit_history: bool,
    pub(super) max_encode_phrase_length: usize,
    /// C++ `UnityTableEncoder`：从词典 yaml 头部的 `encoder` 规则载入，
    /// 仅 `translator/enable_encoder` 时启用，编码派生用户词。
    pub(super) table_encoder: Option<algo::TableEncoder>,
    /// W2.7-S：Switcher（方案选单）本体与 `user.yaml` 持久化。
    pub(super) switcher: switcher::Switcher,
    pub(super) user_config: crate::user_config::UserConfig,
    /// `default.yaml` 的 `schema_list` 条目（id, 显示名，已过 `case` 门控）。
    pub(super) switcher_schema_entries: Vec<(String, String)>,
    /// Switcher 选中方案后由门面收尾执行的切换请求（对齐 C++
    /// `SchemaSelection::Apply` → `Engine::ApplySchema`）。
    pub(super) pending_switch_schema: Option<String>,
}

impl Session {
    /// 引擎深访入口（差分执行器等 trace 采集用）。
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    /// C++ `Session::context()`：`engine_->active_engine()->context()`。
    /// Switcher 激活期间上下文切到 Switcher 自己的 Context。
    pub fn active_context(&self) -> &Context {
        if self.switcher.active {
            &self.switcher.context
        } else {
            self.engine.context()
        }
    }

    pub fn active_context_mut(&mut self) -> &mut Context {
        if self.switcher.active {
            &mut self.switcher.context
        } else {
            self.engine.context_mut()
        }
    }

    pub fn get_context(&mut self) -> XimeContext {
        if self.switcher.active {
            return self.switcher_view_context();
        }
        let has_menu = self.engine.context().has_menu();
        let composition = self.engine.context().input().to_string();
        let mut candidates = Vec::new();
        let mut candidate_comments = Vec::new();
        let mut candidate_preedits = Vec::new();
        let page_start = self.page_no.saturating_mul(self.page_size);
        if let Some(menu) = self.engine.context_mut().menu_mut() {
            // 按当前页取候选：翻页键（Page_Up/Page_Down、方案里把 `-`/`=`/方向键
            // 绑到翻页的 key_binder）只改 page_no，界面拿到的必须是这一页。
            if let Some(page) = menu.create_page(self.page_size, self.page_no) {
                for candidate in &page.candidates {
                    candidates.push(candidate.text().to_string());
                    candidate_comments.push(candidate.comment());
                    candidate_preedits.push(candidate.preedit());
                }
            }
        }
        // 参考实现报的是页内高亮（`selected_index % page_size`）。
        let highlighted = self
            .engine
            .context()
            .highlighted_index()
            .saturating_sub(page_start)
            .min(candidates.len().saturating_sub(1));
        XimeContext {
            candidates,
            candidate_comments,
            candidate_preedits,
            composition,
            preedit: self.preedit_text(),
            committed_text: self.last_committed.clone().unwrap_or_default(),
            has_menu,
            caret_pos: self.engine.context().caret_pos(),
            highlighted_candidate: highlighted,
        }
    }

    /// 中断当前组合并发出 abort 通知。
    pub fn abort_composition(&mut self) {
        self.page_no = 0;
        for runtime in &self.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.clear_pending_filters();
            }
        }
        if let Some(predictor) = &mut self.predictor {
            predictor.clear();
        }
        self.engine.context_mut().clear_menu();
        self.engine.context_mut().abort_composition();
        self.syllable_spans.clear();
        self.engine.context_mut().set_syllable_spans(Vec::new());
    }

    /// 提交当前输入并清空组合。
    pub fn set_page_size(&mut self, page_size: usize) {
        self.page_size = page_size.max(1);
        self.page_no = 0;
    }

    /// C++ `Selector::NextPage`：按末段 `selected_index + page_size` 求新页高亮，
    /// 末页时按 `menu/page_down_cycle` 回卷页首（不回卷则消费按键但不打标签），
    /// 翻页成功在末段打 `paging` 标签（即使高亮未变，如回卷/越界钳位）。
    /// 无组合段（API 注入候选/无输入）时沿用 `page_no` 驱动的翻页。
    pub fn page_down(&mut self) -> bool {
        let page_size = self.page_size.max(1);
        let selected = self
            .engine
            .context()
            .composition()
            .segments()
            .last()
            .map(|segment| segment.selected_index);
        let Some(selected) = selected else {
            if self.has_next_page() {
                self.page_no += 1;
                let target = self.engine.context().highlighted_index() + page_size;
                self.engine.context_mut().highlight(target);
                return true;
            }
            return false;
        };
        if self.engine.context().menu().is_none() {
            return false;
        }
        let index = selected + page_size;
        let page_start = (index / page_size) * page_size;
        let candidate_count = self
            .engine
            .context_mut()
            .menu_mut()
            .map(|menu| menu.prepare(page_start + page_size))
            .unwrap_or(0);
        let target = if candidate_count <= page_start {
            let page_down_cycle = self
                .engine
                .schema()
                .config()
                .get_bool("menu/page_down_cycle")
                .unwrap_or(false);
            if page_down_cycle {
                0
            } else {
                // no-op；仍消费按键（不写 paging 标签，也不发 update）。
                return true;
            }
        } else if index >= candidate_count {
            candidate_count - 1
        } else {
            index
        };
        self.engine.context_mut().highlight(target);
        if let Some(segment) = self
            .engine
            .context_mut()
            .composition_mut()
            .segments_mut()
            .last_mut()
        {
            segment.tags.insert("paging".to_string());
        }
        self.page_no = target / page_size;
        true
    }

    /// C++ `Selector::PreviousPage`：`selected_index < page_size` 回到 0，否则减
    /// 一页；无论是否移动都在末段打 `paging` 标签。
    pub fn page_up(&mut self) -> bool {
        let page_size = self.page_size.max(1);
        let selected = self
            .engine
            .context()
            .composition()
            .segments()
            .last()
            .map(|segment| segment.selected_index);
        let Some(selected) = selected else {
            if self.page_no > 0 {
                self.page_no -= 1;
                let target = self
                    .engine
                    .context()
                    .highlighted_index()
                    .saturating_sub(page_size);
                self.engine.context_mut().highlight(target);
                return true;
            }
            return false;
        };
        let target = selected.saturating_sub(page_size);
        self.engine.context_mut().highlight(target);
        if let Some(segment) = self
            .engine
            .context_mut()
            .composition_mut()
            .segments_mut()
            .last_mut()
        {
            segment.tags.insert("paging".to_string());
        }
        self.page_no = target / page_size;
        true
    }

    pub fn has_next_page(&mut self) -> bool {
        // 菜单是惰性的，候选条数只反映已取出的部分。这里顺手把**下一页整页**
        // 备好：翻页时高亮要跟着挪到下一页的同一相对位置，目标下标必须已经可取。
        let end_of_current = (self.page_no + 1) * self.page_size;
        let next_page_end = (self.page_no + 2) * self.page_size;
        self.engine
            .context_mut()
            .menu_mut()
            .is_some_and(|menu| menu.prepare(next_page_end) > end_of_current)
    }

    pub fn has_prev_page(&self) -> bool {
        self.page_no > 0
    }

    pub fn candidate_types(&mut self) -> Vec<String> {
        let mut types = Vec::new();
        if let Some(menu) = self.engine.context_mut().menu_mut() {
            let count = menu.candidate_count();
            for index in 0..count {
                if let Some(candidate) = menu.get_candidate_at(index) {
                    types.push(candidate.candidate_type().to_string());
                }
            }
        }
        types
    }

    pub fn page_candidate_pairs(&mut self) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        if let Some(page) = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.create_page(self.page_size, self.page_no))
        {
            pairs.extend(
                page.candidates
                    .iter()
                    .map(|candidate| (candidate.text().to_string(), candidate.comment())),
            );
        }
        pairs
    }

    pub fn page_size(&self) -> usize {
        self.page_size
    }

    pub fn page_no(&self) -> usize {
        self.page_no
    }

    pub fn page_candidates(&mut self) -> Vec<String> {
        let mut texts = Vec::new();
        if let Some(page) = self
            .engine
            .context_mut()
            .menu_mut()
            .and_then(|menu| menu.create_page(self.page_size, self.page_no))
        {
            texts.extend(
                page.candidates
                    .iter()
                    .map(|candidate| candidate.text().to_string()),
            );
        }
        texts
    }

    pub fn get_status(&self) -> XimeStatus {
        if self.switcher.active {
            // Switcher 的 Schema 即默认 Schema（`.default`）。
            return XimeStatus {
                is_composing: true,
                schema_id: ".default".to_string(),
                schema_name: ".default".to_string(),
            };
        }
        XimeStatus {
            is_composing: self.engine.context().is_composing(),
            schema_id: self.schema_id.clone(),
            schema_name: self.schema_name.clone(),
        }
    }

    /// 当前预编辑串、光标与选区的字节位置。
    pub fn preedit_info(&self) -> engine::composition::Preedit {
        self.active_context().get_preedit()
    }

    /// 当前组合的提交预览（`Context::GetCommitText`）。
    pub fn commit_text_preview(&self) -> String {
        self.active_context().get_commit_text()
    }

    /// 当前候选预览（选中前/选中/选中后）。
    pub fn candidate_preview(&self) -> engine::composition::CandidatePreview {
        self.active_context().get_candidate_preview()
    }

    /// 匹配当前菜单的真实候选，按候选 `end()` 前缀中的数字个数换算消费位数。
    pub fn t9_query_rime_candidate(
        &mut self,
        candidate_pinyin: &str,
        candidate_text: &str,
    ) -> Option<T9RimeCandidate> {
        if candidate_pinyin.is_empty() {
            return None;
        }
        let expected_comment = plugin_t9::preedit::normalize_pinyin_comment(candidate_pinyin);
        let match_text = !candidate_text.is_empty();
        let inspect = |candidate: &engine::candidate::CandidatePtr,
                       rime_input: &str|
         -> Option<T9RimeCandidate> {
            let genuine = engine::candidate::get_genuine_candidate(Some(candidate))?;
            if plugin_t9::preedit::normalize_pinyin_comment(&genuine.comment()) != expected_comment
            {
                return None;
            }
            if match_text && genuine.text() != candidate_text {
                return None;
            }
            let code = genuine.code().map(str::to_string).or_else(|| {
                plugin_t9::processor::find_phrase_code(genuine.text(), &expected_comment)
            });
            Some(T9RimeCandidate {
                consumed_digits: plugin_t9::right_commit_utils::count_digits_in_prefix(
                    rime_input,
                    genuine.end(),
                ),
                code,
                text: genuine.text().to_string(),
                is_t9_user: genuine.genuine_type() == "t9_user",
            })
        };
        let found = {
            let context = self.active_context_mut();
            let rime_input = context.input().to_string();
            let mut found = None;
            // 当前菜单（context 菜单）才是完整候选流；段菜单只保留已预备前缀。
            if let Some(menu) = context.menu_mut() {
                let mut index = 0;
                while let Some(candidate) = menu.get_candidate_at(index) {
                    if let Some(hit) = inspect(&candidate, &rime_input) {
                        found = Some(hit);
                        break;
                    }
                    index += 1;
                }
            }
            if found.is_none() {
                for segment in context.composition().segments() {
                    let Some(menu) = &segment.menu else {
                        continue;
                    };
                    let Ok(menu) = menu.try_borrow() else {
                        continue;
                    };
                    for index in 0..menu.candidate_count() {
                        let Some(candidate) = menu.candidate_at(index) else {
                            continue;
                        };
                        if let Some(hit) = inspect(&candidate, &rime_input) {
                            found = Some(hit);
                            break;
                        }
                    }
                    if found.is_some() {
                        break;
                    }
                }
            }
            found
        };
        if let Some(candidate) = &found
            && let Some(code) = &candidate.code
            && !code.is_empty()
        {
            self.t9_commit_captures
                .push((candidate.text.clone(), code.clone()));
        }
        found
    }

    fn resolve_t9_syllable(&self, syllable: &str) -> Option<String> {
        for dictionary in &self.dictionaries {
            let prism = dictionary.prism();
            let mut syllabifier = algo::Syllabifier::new(" '");
            let mut graph = engine::syllable::SyllableGraph::default();
            if syllabifier.build_syllable_graph(syllable, prism, &mut graph) == 0 {
                continue;
            }
            if let Some(ids) = graph
                .edges
                .get(&0)
                .and_then(|ends| ends.get(&syllable.len()))
                && let Some((&id, _)) = ids.iter().next()
            {
                let decoded = dictionary.decode(&[id]);
                if let Some(text) = decoded.first()
                    && !text.is_empty()
                {
                    return Some(text.clone());
                }
            }
        }
        None
    }

    fn resolve_t9_code(&self, pinyin: &str) -> Option<String> {
        let syllables = plugin_t9::right_commit_utils::parse_syllables(pinyin);
        if syllables.is_empty() {
            return None;
        }
        let mut labels = Vec::with_capacity(syllables.len());
        for syllable in syllables {
            labels.push(self.resolve_t9_syllable(&syllable)?);
        }
        Some(labels.join(" "))
    }

    fn write_t9_user_entry(&mut self, text: &str, code: &str, commits: i32) -> bool {
        if text.is_empty() || code.is_empty() {
            return false;
        }
        let Some(user_dict) = self.user_dict.as_mut() else {
            return false;
        };
        if user_dict.readonly() || user_dict.disabled() {
            return false;
        }
        let entry = dict::user_dictionary::DictEntry {
            text: text.to_string(),
            custom_code: code.to_string(),
            ..dict::user_dictionary::DictEntry::default()
        };
        let updated = user_dict.update_entry(&entry, commits);
        if updated {
            self.persist_user_dict();
        }
        updated
    }

    /// T9 用户词记忆：可解析为音节码时优先写 RIME userdb（返回 true）；
    /// 不可解析（无词典/非拼音）返回 false，由调用方落 T9 数字词库。
    pub fn t9_memorize(&mut self, text: &str, pinyin: &str) -> bool {
        self.t9_commit_captures.clear();
        let Some(code) = self.resolve_t9_code(pinyin) else {
            return false;
        };
        let _ = self.write_t9_user_entry(text, &code, 1);
        true
    }

    /// T9 用户词回滚：优先消费右选捕获的真实编码，再回退拼音解析；
    /// 返回写入/回滚是否真正成功（参考 `WriteDictEntry` 失败返回 false）。
    pub fn t9_forget(&mut self, text: &str, pinyin: &str) -> bool {
        if let Some((captured_text, captured_code)) = self.t9_commit_captures.pop() {
            let syllables = plugin_t9::right_commit_utils::parse_syllables(pinyin);
            if captured_text == text
                && !syllables.is_empty()
                && captured_code.split_whitespace().count() == syllables.len()
            {
                return self.write_t9_user_entry(text, &captured_code, -1);
            }
        }
        let Some(code) = self.resolve_t9_code(pinyin) else {
            return false;
        };
        self.write_t9_user_entry(text, &code, -1)
    }

    /// 消费 T9Processor 的待发送动作并同步到当前会话（对应 C++ `FlushRimeInput`）。
    pub fn t9_flush_rime_input(&mut self) -> bool {
        match plugin_t9::processor::take_pending_flush() {
            None => false,
            Some(plugin_t9::processor::PendingFlush::SetInput(input)) => {
                self.set_input(&input);
                true
            }
            Some(plugin_t9::processor::PendingFlush::Clear) => {
                self.set_input("");
                true
            }
            Some(plugin_t9::processor::PendingFlush::ZombieClear) => {
                self.engine.context_mut().clear_non_confirmed_composition();
                self.set_input("");
                true
            }
        }
    }

    pub fn has_menu(&self) -> bool {
        if self.switcher.active {
            return !self.switcher.context.composition().is_empty();
        }
        if let Some(segment) = self.engine.context().composition().back()
            && let Some(cell) = segment.menu.as_ref()
        {
            return !cell.borrow().empty();
        }
        self.engine
            .context()
            .menu()
            .is_some_and(|menu| !menu.empty())
    }

    /// 当前候选页快照（`RimeGetContext` 口径：读末段段菜单或 context 镜像）。
    pub fn menu_snapshot(&mut self) -> XimeMenuSnapshot {
        let mut snapshot = XimeMenuSnapshot::default();
        if self.switcher.active {
            let page_size = self.switcher.settings.page_size.max(1);
            let selected = self
                .switcher
                .context
                .composition()
                .back()
                .map(|segment| segment.selected_index)
                .unwrap_or_else(|| self.switcher.context.highlighted_index());
            let page_no = selected / page_size;
            let page = self
                .switcher
                .context
                .composition()
                .back()
                .and_then(|segment| segment.menu.as_ref())
                .map(|cell| cell.borrow_mut().create_page(page_size, page_no))
                .unwrap_or_else(|| {
                    self.switcher
                        .context
                        .menu_mut()
                        .and_then(|menu| menu.create_page(page_size, page_no))
                });
            snapshot.page_size = page_size;
            snapshot.page_no = page_no;
            snapshot.highlighted = selected % page_size;
            snapshot.has_menu = self.has_menu();
            if let Some(page) = page {
                snapshot.is_last_page = page.is_last_page;
                snapshot.candidates = page
                    .candidates
                    .iter()
                    .map(|c| (c.text().to_string(), c.comment()))
                    .collect();
            } else {
                snapshot.is_last_page = true;
            }
            return snapshot;
        }
        let page_size = self.page_size.max(1);
        let segment_menu = self.engine.context().composition().back().map(|segment| {
            (
                segment.selected_index,
                segment.menu.as_ref().map(|cell| !cell.borrow().empty()),
            )
        });
        if let Some((selected, Some(true))) = segment_menu {
            let page_no = selected / page_size;
            let page = self
                .engine
                .context()
                .composition()
                .back()
                .and_then(|segment| segment.menu.as_ref())
                .and_then(|cell| cell.borrow_mut().create_page(page_size, page_no));
            snapshot.page_size = page_size;
            snapshot.page_no = page_no;
            snapshot.highlighted = selected % page_size;
            snapshot.has_menu = true;
            if let Some(page) = page {
                snapshot.is_last_page = page.is_last_page;
                snapshot.candidates = page
                    .candidates
                    .iter()
                    .map(|c| (c.text().to_string(), c.comment()))
                    .collect();
            } else {
                snapshot.is_last_page = true;
            }
        } else if self.engine.context().menu().is_some() {
            let page_no = self.page_no;
            let selected = self.engine.context().highlighted_index();
            let page = self
                .engine
                .context_mut()
                .menu_mut()
                .and_then(|menu| menu.create_page(page_size, page_no));
            snapshot.page_size = page_size;
            snapshot.page_no = page_no;
            snapshot.highlighted = selected % page_size;
            snapshot.has_menu = true;
            if let Some(page) = page {
                snapshot.is_last_page = page.is_last_page;
                snapshot.candidates = page
                    .candidates
                    .iter()
                    .map(|c| (c.text().to_string(), c.comment()))
                    .collect();
            } else {
                snapshot.is_last_page = true;
            }
        } else {
            snapshot.page_size = page_size;
            snapshot.page_no = self.page_no;
            snapshot.is_last_page = true;
            snapshot.has_menu = false;
        }
        if snapshot.has_menu {
            let config = self.engine.schema().config();
            snapshot.select_keys = config
                .get_string("menu/alternative_select_keys")
                .filter(|keys| !keys.is_empty());
            snapshot.select_labels =
                config
                    .get_list("menu/alternative_select_labels")
                    .map(|list| {
                        list.iter()
                            .filter_map(|item| {
                                item.as_value().map(config::ConfigValue::to_string_value)
                            })
                            .collect::<Vec<_>>()
                    });
        }
        snapshot
    }

    /// 整条候选菜单（`RimeCandidateListIterator` 口径，跨页）。
    pub fn all_menu_candidates(&mut self) -> Option<Vec<(String, String)>> {
        if self.switcher.active {
            let items: Vec<(String, String)> = {
                let Some(cell) = self
                    .switcher
                    .context
                    .composition()
                    .back()
                    .and_then(|segment| segment.menu.as_ref())
                else {
                    return self
                        .switcher
                        .context
                        .menu_mut()?
                        .all_candidates_slice()
                        .iter()
                        .map(|c| (c.text().to_string(), c.comment()))
                        .collect::<Vec<_>>()
                        .into();
                };
                let mut menu = cell.borrow_mut();
                menu.all_candidates_slice()
                    .iter()
                    .map(|c| (c.text().to_string(), c.comment()))
                    .collect()
            };
            if !items.is_empty() {
                return Some(items);
            }
            let items: Vec<(String, String)> = self
                .switcher
                .context
                .menu_mut()?
                .all_candidates_slice()
                .iter()
                .map(|c| (c.text().to_string(), c.comment()))
                .collect();
            return (!items.is_empty()).then_some(items);
        }
        if let Some(cell) = self
            .engine
            .context()
            .composition()
            .back()
            .and_then(|segment| segment.menu.as_ref())
        {
            let mut menu = cell.borrow_mut();
            let items: Vec<(String, String)> = menu
                .all_candidates_slice()
                .iter()
                .map(|c| (c.text().to_string(), c.comment()))
                .collect();
            if !items.is_empty() {
                return Some(items);
            }
        }
        let items: Vec<(String, String)> = self
            .engine
            .context_mut()
            .menu_mut()?
            .all_candidates_slice()
            .iter()
            .map(|c| (c.text().to_string(), c.comment()))
            .collect();
        (!items.is_empty()).then_some(items)
    }
}
