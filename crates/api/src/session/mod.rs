//! 会话：一次输入过程的全部状态。

mod commit;
mod input;
mod translate;

use crate::userdb::UserDbWriter;
use crate::*;

pub struct Session {
    pub(super) engine: Engine,
    pub(super) schema_id: String,
    pub(super) schema_name: String,
    pub(super) last_committed: Option<String>,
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
    pub(super) option_state: BTreeMap<String, bool>,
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
    pub(super) lua_translators: Vec<plugin_lua::LuaTranslator>,
    pub(super) lua_filters: Vec<plugin_lua::LuaFilter>,
    pub(super) lua_runtimes: Vec<std::sync::Arc<std::sync::Mutex<plugin_lua::LuaRuntime>>>,
    pub(super) correction: Option<CorrectionTranslator>,
    pub(super) correction_taps: Vec<TapInfo>,
    pub(super) predictor: Option<PredictEngine>,
    pub(super) grammar: Option<Octagram>,
    pub(super) commit_history: Vec<CommitRecord>,
    pub(super) last_commit_type: Option<String>,
    pub(super) prediction_iteration: i32,
    pub(super) syllable_spans: Vec<(usize, usize)>,
    pub(super) learned_entries: Vec<dict::user_dictionary::DictEntry>,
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
    /// 反查翻译器；`reverse_lookup_translator@ns` 可以有多个实例。
    pub(super) reverse_lookups: Vec<gears::reverse_lookup::ReverseLookup>,
    pub(super) reverse_lookup_filter: Option<gears::reverse_lookup::ReverseLookupFilter>,
    pub(super) charset_filter: bool,
    pub(super) single_char_filter: bool,
    /// `engine/filters` 声明 `uniquifier` 时合并同文本候选。
    pub(super) uniquifier: bool,
    pub(super) history_translator: Option<HistoryTranslatorConfig>,
    pub(super) echo_translator: bool,
    pub(super) switch_translator: bool,
    pub(super) schema_list_translator: bool,
    pub(super) schema_list: Vec<(String, String)>,
    pub(super) enable_encoder: bool,
    pub(super) encode_commit_history: bool,
    pub(super) max_encode_phrase_length: usize,
}

impl Session {
    pub fn get_context(&mut self) -> XimeContext {
        let has_menu = self.engine.context().has_menu();
        let composition = self.engine.context().input().to_string();
        let mut candidates = Vec::new();
        let mut candidate_comments = Vec::new();
        let mut candidate_preedits = Vec::new();
        if let Some(menu) = self.engine.context_mut().menu_mut() {
            let count = menu.candidate_count();
            for index in 0..count {
                if let Some(candidate) = menu.get_candidate_at(index) {
                    candidates.push(candidate.text().to_string());
                    candidate_comments.push(candidate.comment());
                    candidate_preedits.push(candidate.preedit());
                }
            }
        }
        XimeContext {
            candidates,
            candidate_comments,
            candidate_preedits,
            composition,
            preedit: self.preedit_text(),
            committed_text: self.last_committed.clone().unwrap_or_default(),
            has_menu,
            caret_pos: self.engine.context().caret_pos(),
            highlighted_candidate: self.engine.context().highlighted_index(),
        }
    }

    /// 提交当前输入并清空组合。
    pub fn set_page_size(&mut self, page_size: usize) {
        self.page_size = page_size.max(1);
        self.page_no = 0;
    }

    pub fn page_down(&mut self) -> bool {
        if self.has_next_page() {
            self.page_no += 1;
            true
        } else {
            false
        }
    }

    pub fn page_up(&mut self) -> bool {
        if self.page_no > 0 {
            self.page_no -= 1;
            true
        } else {
            false
        }
    }

    pub fn has_next_page(&self) -> bool {
        let count = self
            .engine
            .context()
            .menu()
            .map_or(0, engine::menu::Menu::candidate_count);
        (self.page_no + 1) * self.page_size < count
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
        XimeStatus {
            is_composing: !self.engine.context().input().is_empty(),
            schema_id: self.schema_id.clone(),
            schema_name: self.schema_name.clone(),
        }
    }
}
