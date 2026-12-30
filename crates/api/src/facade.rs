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
    pub(crate) shared_data_dir: Option<std::path::PathBuf>,
    pub(crate) prebuilt_data_dir: Option<std::path::PathBuf>,
    pub(crate) staging_dir: Option<std::path::PathBuf>,
    pub(crate) sync_dir: Option<std::path::PathBuf>,
    pub(crate) app_name: String,
    pub(crate) backup_config_files: bool,
    pub(crate) deploy_user_id: String,
    pub(super) schema_page_sizes: BTreeMap<String, usize>,
}

/// `RimeTraits` 中与部署器相关的字段。
#[derive(Default, Clone)]
pub struct TraitsConfig {
    pub shared_data_dir: Option<String>,
    pub user_data_dir: Option<String>,
    pub distribution_name: Option<String>,
    pub distribution_code_name: Option<String>,
    pub distribution_version: Option<String>,
    pub app_name: Option<String>,
    pub prebuilt_data_dir: Option<String>,
    pub staging_dir: Option<String>,
}

pub(crate) struct DeployerState {
    pub shared_data_dir: Option<std::path::PathBuf>,
    pub prebuilt_data_dir: Option<std::path::PathBuf>,
    pub staging_dir: Option<std::path::PathBuf>,
    pub sync_dir: Option<std::path::PathBuf>,
    pub app_name: String,
    pub backup_config_files: bool,
    pub deploy_user_id: String,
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
        Self {
            deploy_user_id: "unknown".to_string(),
            backup_config_files: true,
            ..Self::default()
        }
    }

    /// 服务/维护状态：维护期间禁用会话（`Service::disabled`）。
    pub fn is_disabled(&self) -> bool {
        crate::maintenance::is_running()
    }

    pub fn start_maintenance(&mut self, full_check: bool) -> bool {
        crate::maintenance::start_maintenance(self, full_check)
    }

    pub fn start_sync_user_data(&mut self) -> bool {
        self.cleanup_all_sessions();
        crate::maintenance::start_sync(self)
    }

    pub fn is_maintenance_mode() -> bool {
        crate::maintenance::is_running()
    }

    pub fn join_maintenance_thread() {
        crate::maintenance::join();
    }

    pub fn finalize_service(&mut self) {
        crate::maintenance::join();
        self.cleanup_all_sessions();
    }

    /// 覆盖指定方案的每页候选数（JNI `setPageSize`：写入 schema 配置缓存并刷新当前会话）。
    pub fn set_schema_page_size(&mut self, schema_id: &str, page_size: usize) -> bool {
        if schema_id.is_empty() || page_size == 0 {
            return false;
        }
        self.schema_page_sizes
            .insert(schema_id.to_string(), page_size);
        // 同 C++ `setPageSize`：写回共享 schema ConfigData，后续 schema_open /
        // Schema 构造都读到覆盖值。
        let key = format!("schema:{schema_id}");
        let mut config = crate::settings::shared_config_get(&key)
            .or_else(|| self.load_deployed_schema_config(schema_id))
            .or_else(|| {
                let dir = self.data_dir.as_ref()?;
                let path = dir.join(format!("{schema_id}.schema.yaml"));
                let path = if path.is_file() {
                    path
                } else {
                    let built = dir.join("build").join(format!("{schema_id}.schema.yaml"));
                    built.is_file().then_some(built)?
                };
                Self::load_schema_config_cached(&path).ok()
            });
        if let Some(config) = config.as_mut() {
            config.set_int("menu/page_size", page_size as i64);
            crate::settings::shared_config_put(&key, config);
        }
        let target = self
            .sessions
            .iter()
            .find(|(_, session)| session.schema_id == schema_id)
            .map(|(id, _)| *id);
        if let Some(id) = target
            && let Some(session) = self.sessions.get_mut(&id)
        {
            session.set_page_size(page_size);
            session
                .engine
                .schema_mut()
                .config_mut()
                .set_int("menu/page_size", page_size as i64);
        }
        true
    }

    /// 当前会话组合的脚本文本（`Composition::GetScriptText(false)`，去掉 tab 后提示）。
    pub fn composition_script_text(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id).map(|session| {
            if !session.active_context().is_composing() {
                return String::new();
            }
            let text = session
                .active_context()
                .composition()
                .get_script_text(false);
            text.split('\t').next().unwrap_or("").to_string()
        })
    }

    /// 当前会话是否启用了 `t9_processor`。
    pub fn t9_active(&mut self, session_id: u64) -> bool {
        self.session(session_id).is_some_and(|session| {
            session
                .engine
                .schema()
                .config()
                .get_list("engine/processors")
                .is_some_and(|list| {
                    list.iter().any(|item| {
                        item.as_value()
                            .and_then(|value| value.as_str())
                            .is_some_and(|name| name == "t9_processor")
                    })
                })
        })
    }

    /// T9 右边候选消费查询：匹配当前菜单真实候选并按 `end()` 换算数字消费位数。
    pub fn t9_query_rime_candidate(
        &mut self,
        session_id: u64,
        candidate_pinyin: &str,
        candidate_text: &str,
    ) -> Option<T9RimeCandidate> {
        self.session(session_id)
            .and_then(|session| session.t9_query_rime_candidate(candidate_pinyin, candidate_text))
    }

    /// T9 用户词记忆/回滚：返回 false 表示不可解析，调用方回退数字词库。
    pub fn t9_memorize(&mut self, session_id: u64, text: &str, pinyin: &str) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.t9_memorize(text, pinyin))
    }

    pub fn t9_forget(&mut self, session_id: u64, text: &str, pinyin: &str) -> bool {
        self.session(session_id)
            .is_some_and(|session| session.t9_forget(text, pinyin))
    }

    /// 执行 T9Processor 累积的待发送引擎动作（对应 JNI `nativeT9FlushRimeInput`）。
    pub fn t9_flush_rime_input(&mut self, session_id: u64) -> bool {
        self.session(session_id)
            .is_some_and(Session::t9_flush_rime_input)
    }

    /// T9Processor 是否存在活跃实例。
    pub fn t9_processor_active(&self) -> bool {
        plugin_t9::processor::processor_active()
    }

    /// `RimeGetSchemaList` 口径：读取 default 配置的 `schema_list`。
    pub fn schema_list_entries(&mut self) -> Vec<(String, String)> {
        let config = self.load_default_config();
        let Some(list) = config.get_list("schema_list") else {
            return Vec::new();
        };
        let mut entries = Vec::new();
        for item in list.iter() {
            let Some(schema_id) = item
                .as_map()
                .and_then(|map| map.get_value("schema"))
                .map(config::ConfigValue::to_string_value)
            else {
                continue;
            };
            let name = self
                .load_deployed_schema_config(&schema_id)
                .and_then(|config| config.get_string("schema/name"))
                .unwrap_or_else(|| schema_id.clone());
            entries.push((schema_id, name));
        }
        entries
    }

    pub(crate) fn load_default_config(&self) -> config::Config {
        let (staging, prebuilt) = (self.staging_data_path(), self.prebuilt_data_path());
        let staged = staging.join("default.yaml");
        if staged.is_file()
            && let Ok(config) = config::Config::load_from_file(&staged)
        {
            return config;
        }
        let prebuilt = prebuilt.join("default.yaml");
        if prebuilt.is_file()
            && let Ok(config) = config::Config::load_from_file(&prebuilt)
        {
            return config;
        }
        config::Config::new()
    }

    pub fn load_deployed_schema_config(&self, schema_id: &str) -> Option<config::Config> {
        if let Some(config) = crate::settings::shared_config_get(&format!("schema:{schema_id}")) {
            return Some(config);
        }
        let (staging, prebuilt) = (self.staging_data_path(), self.prebuilt_data_path());
        let name = format!("{schema_id}.schema.yaml");
        let staged = staging.join(&name);
        if staged.is_file()
            && let Ok(config) = config::Config::load_from_file(&staged)
        {
            return Some(config);
        }
        let prebuilt = prebuilt.join(&name);
        if prebuilt.is_file()
            && let Ok(config) = config::Config::load_from_file(&prebuilt)
        {
            return Some(config);
        }
        None
    }

    pub(crate) fn restore_deployer_state(&mut self, state: DeployerState) {
        self.shared_data_dir = state.shared_data_dir;
        self.prebuilt_data_dir = state.prebuilt_data_dir;
        self.staging_dir = state.staging_dir;
        self.sync_dir = state.sync_dir;
        self.app_name = state.app_name;
        self.backup_config_files = state.backup_config_files;
        self.deploy_user_id = state.deploy_user_id;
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
            commit_buffer: String::new(),
            last_active: std::cell::Cell::new(std::time::Instant::now()),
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
            t9_commit_captures: Vec::new(),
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
        let session = self.sessions.get_mut(&session_id)?;
        session.last_active.set(std::time::Instant::now());
        Some(session)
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

    /// 返回开关当前状态的显示文案（`Switches::GetStateLabel`）。
    pub fn state_label(&mut self, session_id: u64, option: &str, state: i32) -> Option<String> {
        self.state_label_abbreviated(session_id, option, state, false)
    }

    pub fn state_label_abbreviated(
        &mut self,
        session_id: u64,
        option: &str,
        state: i32,
        abbreviated: bool,
    ) -> Option<String> {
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
            let states = map.get("states").and_then(config::ConfigItem::as_list);
            let state_label = |index: usize| -> Option<String> {
                let states = states?;
                if states.size() <= index {
                    return None;
                }
                if abbreviated
                    && let Some(abbrev) = map.get("abbrev").and_then(config::ConfigItem::as_list)
                    && abbrev.size() > index
                {
                    return abbrev
                        .get_value_at(index)
                        .map(config::ConfigValue::to_string_value);
                }
                let value = states.get_value_at(index)?.to_string_value();
                if abbreviated {
                    value.chars().next().map(|ch| ch.to_string())
                } else {
                    Some(value)
                }
            };
            if let Some(name) = map.get_value("name")
                && name.to_string_value() == option
            {
                if state < 0 {
                    return None;
                }
                return state_label(state as usize);
            }
            if let Some(options) = map.get("options").and_then(config::ConfigItem::as_list)
                && let Some(index) = options.iter().position(|item| {
                    item.as_value()
                        .is_some_and(|value| value.to_string_value() == option)
                })
            {
                if state == 0 {
                    return None;
                }
                return state_label(index);
            }
        }
        None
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

    /// 按 `RimeTraits` 配置部署器路径与身份（`SetupDeployer` 语义）。
    pub fn configure_traits(&mut self, traits: &TraitsConfig) {
        if let Some(user) = traits.user_data_dir.as_deref().filter(|v| !v.is_empty()) {
            self.set_data_dir(user);
        }
        self.shared_data_dir = traits
            .shared_data_dir
            .clone()
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from);
        self.prebuilt_data_dir = traits
            .prebuilt_data_dir
            .clone()
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from);
        self.staging_dir = traits
            .staging_dir
            .clone()
            .filter(|v| !v.is_empty())
            .map(std::path::PathBuf::from);
        if let Some(app_name) = traits.app_name.clone() {
            self.app_name = app_name;
        }
        self.identity.distribution_name = traits.distribution_name.clone().unwrap_or_default();
        self.identity.distribution_code_name =
            traits.distribution_code_name.clone().unwrap_or_default();
        self.identity.distribution_version =
            traits.distribution_version.clone().unwrap_or_default();
    }

    pub fn user_data_path(&self) -> Option<&Path> {
        self.data_dir.as_deref()
    }

    pub fn shared_data_path(&self) -> std::path::PathBuf {
        self.shared_data_dir
            .clone()
            .or_else(|| self.data_dir.clone())
            .unwrap_or_else(|| std::path::PathBuf::from("."))
    }

    pub fn prebuilt_data_path(&self) -> std::path::PathBuf {
        self.prebuilt_data_dir
            .clone()
            .unwrap_or_else(|| self.shared_data_path().join("build"))
    }

    pub fn staging_data_path(&self) -> std::path::PathBuf {
        self.staging_dir.clone().unwrap_or_else(|| {
            self.data_dir
                .clone()
                .unwrap_or_else(|| std::path::PathBuf::from("."))
                .join("build")
        })
    }

    /// 部署器 `sync_dir` 原始值（未配置时参考默认 `"sync"`）。
    pub fn deployer_sync_dir(&self) -> String {
        self.sync_dir
            .as_ref()
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_else(|| "sync".to_string())
    }

    pub fn sync_data_path(&self) -> std::path::PathBuf {
        match &self.sync_dir {
            Some(dir) if dir.is_absolute() => dir.clone(),
            Some(dir) => self
                .user_data_path()
                .map(|user| user.join(dir))
                .unwrap_or_else(|| dir.clone()),
            None => self
                .user_data_path()
                .map(|user| user.join("sync"))
                .unwrap_or_else(|| std::path::PathBuf::from("sync")),
        }
    }

    pub fn deployer_user_id(&self) -> &str {
        if self.deploy_user_id.is_empty() {
            "unknown"
        } else {
            &self.deploy_user_id
        }
    }

    pub fn user_data_sync_path(&self) -> std::path::PathBuf {
        self.sync_data_path().join(self.deployer_user_id())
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

    /// 读会话 commit 缓冲（累积提交文本），读即清。
    pub fn get_commit(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id)
            .and_then(|session| session.take_commit_buffer())
    }

    pub fn has_commit(&mut self, session_id: u64) -> bool {
        self.sessions
            .get(&session_id)
            .is_some_and(|session| !session.commit_buffer.is_empty())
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
        let session = self.sessions.get(&session_id)?;
        session.last_active.set(std::time::Instant::now());
        Some(session.get_status())
    }

    pub fn menu_snapshot(&mut self, session_id: u64) -> Option<XimeMenuSnapshot> {
        self.session(session_id).map(Session::menu_snapshot)
    }

    pub fn has_menu(&mut self, session_id: u64) -> Option<bool> {
        self.session(session_id).map(|session| session.has_menu())
    }

    pub fn preedit_info(&mut self, session_id: u64) -> Option<engine::composition::Preedit> {
        self.session(session_id)
            .map(|session| session.preedit_info())
    }

    pub fn commit_text_preview(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id)
            .map(|session| session.commit_text_preview())
    }

    pub fn candidate_preview(
        &mut self,
        session_id: u64,
    ) -> Option<engine::composition::CandidatePreview> {
        self.session(session_id)
            .map(|session| session.candidate_preview())
    }

    pub fn all_menu_candidates(&mut self, session_id: u64) -> Option<Vec<(String, String)>> {
        self.session(session_id)
            .and_then(|session| session.all_menu_candidates())
    }

    pub fn schema_select_keys(&mut self, session_id: u64) -> Option<String> {
        let session = self.session(session_id)?;
        session
            .engine
            .schema()
            .config()
            .get_string("menu/alternative_select_keys")
            .filter(|keys| !keys.is_empty())
    }

    pub fn schema_select_labels(&mut self, session_id: u64) -> Option<Vec<String>> {
        let session = self.session(session_id)?;
        session
            .engine
            .schema()
            .config()
            .get_list("menu/alternative_select_labels")
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_value().map(config::ConfigValue::to_string_value))
                    .collect()
            })
    }
}
