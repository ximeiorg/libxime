//! 引擎生命周期与门面 API。

use crate::deploy::standard_engine;
use crate::*;

#[derive(Default)]
pub struct XimeApi {
    pub(super) next_session_id: u64,
    pub(super) sessions: BTreeMap<u64, Session>,
    pub(super) user_dicts: BTreeMap<String, UserDictionary>,
    /// 已经装好（码表音节表 + `.userdb` 全量）的用户词典名。
    ///
    /// 用户词典常驻，打开一次即复用，切换方案时不再全量重读。
    pub(super) loaded_user_dicts: BTreeSet<String>,
    pub(super) user_config: BTreeMap<String, ConfigValue>,
    pub(super) options: BTreeMap<String, bool>,
    pub(super) data_dir: Option<std::path::PathBuf>,
    pub(super) correction_freq_path: Option<std::path::PathBuf>,
    pub(super) correction_channel_path: Option<std::path::PathBuf>,
    /// 部署器身份（C++ `traits.distribution_*` → `Deployer`）。
    pub(super) identity: DistributionIdentity,
}

/// 宿主/部署器身份，注入 lua `rime_api.get_distribution_*`/`get_user_id`。
#[derive(Default, Clone)]
pub struct DistributionIdentity {
    pub distribution_name: String,
    pub distribution_code_name: String,
    pub distribution_version: String,
    pub user_id: String,
}

impl XimeApi {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn create_session(&mut self) -> u64 {
        self.next_session_id += 1;
        let id = self.next_session_id;
        let user_id = self.identity.user_id.clone();
        let mut session = Session {
            engine: standard_engine(),
            schema_id: String::new(),
            schema_name: String::new(),
            last_committed: None,
            pending_commit_suffix: String::new(),
            commit_serial: 0,
            page_size: 5,
            page_no: 0,
            translators: Vec::new(),
            dictionaries: Vec::new(),
            simplifiers: Vec::new(),
            reverse: None,
            user_dict: None,
            user_dict_enabled: true,
            user_db_path: None,
            user_db: None,
            user_db_tabledb: false,
            user_id,
            lua_filters: Vec::new(),
            lua_runtimes: Vec::new(),
            lua_notifier_ids: Vec::new(),
            lua_update_suppressed: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            correction: None,
            correction_taps: Vec::new(),
            predictor: None,
            grammar: None,
            resources: std::sync::Arc::new(dict::translator::SharedResources::new()),
            last_commit_type: None,
            prediction_iteration: 0,
            syllable_spans: Vec::new(),
            learned_entries: Vec::new(),
            learn_queue: Vec::new(),
            chord_enabled: false,
            ascii_switch_enabled: false,
            table_translator: false,
            table_encoder: None,
            t9_date: None,
            t9_filter: false,
            t9_display_original_preedit: false,
            reverse_lookup_filter: None,
            charset_filter: false,
            single_char_filter: false,
            uniquifier: false,
            switch_translator: false,
            schema_list_translator: false,
            schema_list: Vec::new(),
            schema_list_current: std::sync::Arc::new(std::sync::Mutex::new(String::new())),
            enable_encoder: false,
            encode_commit_history: false,
            max_encode_phrase_length: 0,
            switcher: Default::default(),
            user_config: Default::default(),
            switcher_schema_entries: Vec::new(),
            pending_switch_schema: None,
        };
        if let Some(dir) = self.data_dir.clone() {
            session.bind_switcher_data_dir(&dir);
            session.restore_saved_options();
        }
        self.sessions.insert(id, session);
        // session options 默认全关；`set_option` 只作用于已存在的 session。
        id
    }

    pub fn destroy_session(&mut self, session_id: u64) -> bool {
        let Some(session) = self.sessions.remove(&session_id) else {
            return false;
        };
        for runtime in &session.lua_runtimes {
            if let Ok(runtime) = runtime.lock() {
                runtime.fini_all_components();
            }
        }
        true
    }

    pub fn session(&mut self, session_id: u64) -> Option<&mut Session> {
        self.sessions.get_mut(&session_id)
    }

    pub fn set_correction_model_paths(
        &mut self,
        freq: Option<std::path::PathBuf>,
        channel: Option<std::path::PathBuf>,
    ) {
        self.correction_freq_path = freq;
        self.correction_channel_path = channel;
    }

    pub fn set_correction_enabled(&mut self, session_id: u64, enabled: bool) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.set_correction_enabled(enabled);
            true
        })
    }

    pub fn set_correction_channel_params(
        &mut self,
        session_id: u64,
        sigma_x: f32,
        sigma_y: f32,
    ) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.set_correction_channel_params(sigma_x, sigma_y);
            true
        })
    }

    pub fn set_correction_taps(&mut self, session_id: u64, taps: Vec<TapInfo>) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.set_correction_taps(taps);
            true
        })
    }

    pub fn set_input(&mut self, session_id: u64, input: &str) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        session.set_input(input);
        session.drain_lua_writes();
        true
    }

    pub fn clear_composition(&mut self, session_id: u64) {
        if let Some(session) = self.session(session_id) {
            session.abort_composition();
        }
    }

    pub fn caret_pos(&mut self, session_id: u64) -> Option<usize> {
        self.session(session_id)
            .map(|session| session.engine.context().caret_pos())
    }

    pub fn set_caret_pos(&mut self, session_id: u64, caret_pos: usize) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        session.engine.context_mut().set_caret_pos(caret_pos);
        true
    }

    pub fn highlight_candidate(&mut self, session_id: u64, index: usize) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        let changed = session.engine.context_mut().highlight(index);
        session.drain_lua_writes();
        changed
    }

    /// 返回开关当前状态的显示文案。
    pub fn state_label(&mut self, session_id: u64, option: &str, state: i32) -> Option<String> {
        let session = self.session(session_id)?;
        let list = session
            .engine
            .schema()
            .config()
            .get_list("switches")?
            .clone();
        for item in list.iter() {
            let Some(map) = item.as_map() else {
                continue;
            };
            let matches = map
                .get_value("name")
                .is_some_and(|value| value.to_string_value() == option)
                || map
                    .get("options")
                    .and_then(config::ConfigItem::as_list)
                    .is_some_and(|options| {
                        options.iter().any(|value| {
                            value
                                .as_value()
                                .is_some_and(|value| value.to_string_value() == option)
                        })
                    });
            if !matches {
                continue;
            }
            let states = map.get("states").and_then(config::ConfigItem::as_list)?;
            return states
                .iter()
                .nth(state.max(0) as usize)
                .and_then(|item| item.as_value())
                .map(|value| value.to_string_value())
                .or_else(|| Some(option.to_string()));
        }
        Some(option.to_string())
    }

    pub fn process_key(&mut self, session_id: u64, keycode: u32, modifier: i32) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        let accepted = session.process_key(keycode, modifier);
        session.drain_lua_writes();
        // Switcher 选中方案：`SchemaSelection::Apply` → 门面执行完整切方案。
        if let Some(target) = session.pending_switch_schema.take() {
            self.switch_schema(session_id, &target);
            return true;
        }
        // `key_binder` 的 `select:` 只会登记请求，切方案要在这里做（需要 &mut self）。
        let Some(target) = session.engine.context_mut().take_pending_schema_select() else {
            return accepted;
        };
        let target = if target == ".next" {
            let current = session
                .engine
                .schema()
                .config()
                .get_string("schema/schema_id")
                .unwrap_or_default();
            let list = &session.schema_list;
            let index = list.iter().position(|(id, _)| *id == current).unwrap_or(0);
            let next = list
                .get((index + 1) % list.len().max(1))
                .map(|(id, _)| id.clone());
            match next {
                Some(id) => id,
                None => return accepted,
            }
        } else {
            target
        };
        self.switch_schema(session_id, &target);
        true
    }

    /// 当前输入串。
    pub fn get_input(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id)
            .map(|session| session.engine.context().input().to_string())
    }

    pub fn add_candidate(&mut self, session_id: u64, text: &str) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.add_candidate(text);
            true
        })
    }

    pub fn add_candidate_with_comment(
        &mut self,
        session_id: u64,
        text: &str,
        comment: &str,
    ) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.add_candidate_with_comment(text, comment);
            true
        })
    }

    pub fn page_candidate_pairs(&mut self, session_id: u64) -> Vec<(String, String)> {
        self.session(session_id)
            .map(Session::page_candidate_pairs)
            .unwrap_or_default()
    }

    pub fn segmentation(&mut self, session_id: u64) -> Option<Vec<(usize, usize, Vec<String>)>> {
        self.session(session_id)
            .map(|session| session.segmentation())
    }

    pub fn candidate_types(&mut self, session_id: u64) -> Option<Vec<String>> {
        self.session(session_id).map(Session::candidate_types)
    }

    pub fn commit_history(&mut self, session_id: u64) -> Option<Vec<String>> {
        self.session(session_id).map(|session| {
            session
                .commit_history()
                .iter()
                .map(|record| record.text.clone())
                .collect()
        })
    }

    pub fn grammar_query(
        &mut self,
        session_id: u64,
        context: &str,
        word: &str,
        is_rear: bool,
    ) -> Option<f64> {
        self.session(session_id)
            .and_then(|session| session.grammar.as_ref())
            .map(|grammar| grammar.query(context, word, is_rear))
    }

    pub fn page_size(&mut self, session_id: u64) -> Option<usize> {
        self.session(session_id).map(|session| session.page_size())
    }

    pub fn page_no(&mut self, session_id: u64) -> Option<usize> {
        self.session(session_id).map(|session| session.page_no())
    }

    pub fn page_candidates(&mut self, session_id: u64) -> Vec<String> {
        self.session(session_id)
            .map(Session::page_candidates)
            .unwrap_or_default()
    }

    pub fn delete_candidate_on_page(&mut self, session_id: u64, index: usize) -> bool {
        self.session(session_id).is_some_and(|session| {
            let removed = session.delete_candidate_on_page(index);
            session.drain_lua_writes();
            removed
        })
    }

    pub fn delete_candidate(&mut self, session_id: u64, index: usize) -> bool {
        self.session(session_id).is_some_and(|session| {
            let removed = session.delete_candidate(index);
            session.drain_lua_writes();
            removed
        })
    }

    pub fn select_candidate_on_page(&mut self, session_id: u64, index: usize) -> bool {
        self.session(session_id).is_some_and(|session| {
            let selected = session.select_candidate_on_page(index);
            session.drain_lua_writes();
            selected
        })
    }

    pub fn select_candidate(&mut self, session_id: u64, index: usize) -> bool {
        let schema = self.session(session_id).and_then(|session| {
            let candidate = session
                .engine
                .context_mut()
                .menu_mut()
                .and_then(|menu| menu.get_candidate_at(index))?;
            (candidate.candidate_type() == "schema")
                .then(|| candidate.code().map(str::to_string))
                .flatten()
        });
        if let Some(schema_id) = schema {
            return self.switch_schema(session_id, &schema_id);
        }
        self.session(session_id).is_some_and(|session| {
            let selected = session.select_candidate(index);
            session.drain_lua_writes();
            selected
        })
    }

    pub fn page_down(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.page_down())
    }

    pub fn page_up(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.page_up())
    }

    pub fn has_next_page(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.has_next_page())
    }

    pub fn has_prev_page(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.has_prev_page())
    }

    pub fn set_page_size(&mut self, session_id: u64, page_size: usize) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.set_page_size(page_size);
            true
        })
    }

    pub fn set_data_dir(&mut self, dir: impl Into<std::path::PathBuf>) {
        let dir = dir.into();
        self.data_dir = Some(dir.clone());
        for session in self.sessions.values_mut() {
            session.bind_switcher_data_dir(&dir);
        }
    }

    /// 设置部署器身份（对齐 C++ `rime_start` 的 traits → `Deployer`）。
    /// 未设置时取 `Deployer` 构造默认（distribution_* 空、user_id 空）。
    pub fn set_distribution_identity(&mut self, identity: DistributionIdentity) {
        self.identity = identity;
    }

    pub fn lookup(&mut self, session_id: u64, input: &str) -> Vec<String> {
        self.session(session_id)
            .map(|session| session.lookup(input))
            .unwrap_or_default()
    }

    pub fn lookup_text(&mut self, session_id: u64, text: &str) -> Option<String> {
        self.session(session_id)
            .and_then(|session| session.lookup_text(text))
    }

    pub fn commit_text_typed(&mut self, session_id: u64, text: &str, commit_type: &str) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        session.commit_text_typed(text, commit_type);
        session.drain_lua_writes();
        true
    }

    pub fn commit_text(&mut self, session_id: u64, text: &str) -> bool {
        self.session(session_id).is_some_and(|session| {
            session.commit_text(text);
            session.drain_lua_writes();
            true
        })
    }

    pub fn commit(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id).and_then(|session| {
            let committed = session.commit();
            session.drain_lua_writes();
            committed
        })
    }

    /// 当前输入串（不重建候选菜单）。
    ///
    /// 不重建候选，只取输入串；按键路径上频繁调用。
    pub fn input(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id)
            .map(|session| session.engine.context().input().to_string())
    }

    /// 最近一次上屏文本（不重建候选菜单）。
    pub fn committed_text(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id).and_then(|session| {
            let mut text = session.last_committed.clone();
            if !session.pending_commit_suffix.is_empty() {
                text.get_or_insert_with(String::new)
                    .push_str(&session.pending_commit_suffix);
            }
            text
        })
    }

    /// 读会话 commit 缓冲，读即清。
    pub fn get_commit(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id).and_then(|session| {
            let base = session.last_committed.take();
            let suffix = std::mem::take(&mut session.pending_commit_suffix);
            match base {
                Some(mut text) => {
                    text.push_str(&suffix);
                    Some(text)
                }
                None if suffix.is_empty() => None,
                None => Some(suffix),
            }
        })
    }

    /// 上屏序号：每次上屏递增，调用方用它判断是否出现了新的上屏。
    pub fn commit_serial(&mut self, session_id: u64) -> Option<u64> {
        self.session(session_id)
            .map(|session| session.commit_serial)
    }

    pub fn get_context(&mut self, session_id: u64) -> Option<XimeContext> {
        self.session(session_id).map(Session::get_context)
    }

    pub fn get_status(&self, session_id: u64) -> Option<XimeStatus> {
        self.sessions.get(&session_id).map(Session::get_status)
    }
}
