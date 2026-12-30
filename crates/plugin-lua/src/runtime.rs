use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use dict::dictionary::Dictionary;
use engine::candidate::CandidatePtr;
use luna_core::runtime::value::Value;
use luna_core::version::LuaVersion;
use luna_core::vm::{LuaError, SendVm, Vm};

use crate::components::SegmentationResult;
use crate::convert::*;
use crate::native::dict::*;
use crate::native::menu::menu_snapshots;
use crate::native::schema::*;
use crate::native::{component_module, install_native_libraries};

/// `rime_api` 的 Lua 侧垫片，放在 `.lua` 里便于查看与格式化。
pub(crate) const PRELUDE: &str = include_str!("prelude.lua");

/// `rime_api` 与 `log` 全局（早于 prelude；见 `globals.lua` 头注）。
pub(crate) const GLOBALS: &str = include_str!("globals.lua");

/// 流式过滤器一次推进的结果。
#[derive(Default)]
pub(crate) struct FilterStep {
    pub output: Vec<CandidatePtr>,
    /// 协程正在向上游请求下一批候选。
    pub needs_input: bool,
    /// 协程已经结束。
    pub done: bool,
    pub error: Option<String>,
}

/// 惰性翻译器启动/推进结果。
pub(crate) struct TranslatorStart {
    pub id: i64,
    pub candidate: Option<CandidatePtr>,
    pub error: Option<(i64, String)>,
    pub done: bool,
}

pub(crate) struct TranslatorStep {
    pub candidate: Option<CandidatePtr>,
    pub error: Option<(i64, String)>,
    pub done: bool,
}

pub struct LuaRuntime {
    vm: SendVm,
    runtime_id: u64,
    dictionary_id: Arc<AtomicU64>,
    /// 当前 `env.engine.schema.config` 在 Rust 配置 arena 中的 id（W3.4）。
    schema_config_id: AtomicU64,
    /// 应用 Lua 侧排队的 Context 写操作时临时屏蔽 engine 通知回调，
    /// 避免与 Lua 侧同步发的本地通知重复。
    suppress_notifiers: std::sync::atomic::AtomicBool,
}

impl Drop for LuaRuntime {
    fn drop(&mut self) {
        crate::native::resources::clear_runtime(self.runtime_id);
    }
}

impl LuaRuntime {
    pub fn new() -> Self {
        static NEXT_RUNTIME_ID: AtomicU64 = AtomicU64::new(1);
        let runtime_id = NEXT_RUNTIME_ID.fetch_add(1, Ordering::Relaxed);
        let mut vm = Vm::new_minimal(LuaVersion::Lua54);
        vm.open_base();
        vm.open_coroutine();
        vm.open_math();
        vm.open_string();
        vm.open_table();
        vm.open_utf8();
        vm.open_os_io();
        vm.open_package();
        install_native_libraries(&mut vm);
        vm.set_host_id(runtime_id);
        let runtime = Self {
            vm: SendVm::from_vm(vm),
            runtime_id,
            dictionary_id: Arc::new(AtomicU64::new(0)),
            schema_config_id: AtomicU64::new(0),
            suppress_notifiers: std::sync::atomic::AtomicBool::new(false),
        };
        // `rime_api` 与 `log`：C++ 侧在 `lua_init` 的 `types_init` 阶段建表，
        // 早于 package.path 与 `rime.lua`。目录值经 `configure_search_paths`
        // 更新（初值空串；`Deployer` 默认值见各函数注释）。
        if let Err(error) = runtime.eval(GLOBALS) {
            eprintln!("lua globals error: {}", runtime.error_text(&error));
        }
        if let Err(error) = runtime.eval(PRELUDE) {
            eprintln!("lua prelude error: {}", runtime.error_text(&error));
        }
        runtime
    }

    pub fn set_dictionary(
        &self,
        dictionary: Arc<Dictionary>,
        user: Option<dict::user_dictionary::UserDictionary>,
    ) {
        self.set_dictionary_named(dictionary, "", user, "");
    }

    /// 注入会话会话字典与名称（`Dictionary.name` / `UserDictionary.name`
    /// 与 `Memory` 的 namespace 归属由此决定；W3.5）。
    pub fn set_dictionary_named(
        &self,
        dictionary: Arc<Dictionary>,
        dict_name: impl Into<String>,
        user: Option<dict::user_dictionary::UserDictionary>,
        user_name: impl Into<String>,
    ) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        dictionaries()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(
                id,
                Arc::new(Mutex::new(DictionaryState {
                    dict: dictionary,
                    dict_name: dict_name.into(),
                    user,
                    user_name: user_name.into(),
                    named: HashMap::new(),
                })),
            );
        let runtime_id = self.runtime_id;
        crate::native::resources::record(runtime_id, |resources| resources.dictionary(id));
        self.dictionary_id.store(id, Ordering::Relaxed);
        let _ = self.eval(&format!("__xime_memory_id = {id}"));
    }

    pub fn set_engine_segments(&self, segments: &[(usize, usize, Vec<String>)]) {
        let list = segments
            .iter()
            .map(|(start, end, tags)| {
                let tags = tags
                    .iter()
                    .map(|tag| lua_string(tag))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("{{start={start},_end={end},tags=Set({{{tags}}})}}")
            })
            .collect::<Vec<_>>()
            .join(",");
        let _ = self.eval(&format!("__xime_engine_segments = {{{list}}}"));
    }

    pub fn set_engine_spans(&self, spans: &[(usize, usize)]) {
        let list = spans
            .iter()
            .map(|(start, end)| format!("{{start={start},_end={end}}}"))
            .collect::<Vec<_>>()
            .join(",");
        let _ = self.eval(&format!("__xime_engine_spans = {{{list}}}"));
    }

    /// 把当前组合（全部段含 status/tags 与输入）同步给 Lua 影子 context。
    ///
    /// C++ 的 `ctx.composition` 是活指针，Lua 组件随时看到真状态；Rust
    /// 影子在每次 Lua 组件调用前刷新，避免拿到上一轮的分段（W3.3）。
    pub fn set_engine_composition(&self, segmentation: &engine::segmentation::Segmentation) {
        let list = segmentation
            .segments()
            .iter()
            .map(|segment| {
                let tags = segment
                    .tags
                    .iter()
                    .map(|tag| lua_string(tag))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{{start={},_end={},status=\"{}\",tags=Set({{{}}})}}",
                    segment.start,
                    segment.end,
                    segment_status_name(segment.status),
                    tags
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let _ = self.eval(&format!("__xime_engine_segments = {{{list}}}"));
        let _ = self.eval(&format!(
            "__xime_composition_input = {}",
            lua_string(segmentation.input())
        ));
    }

    /// 把最新输入同步进已建 Lua env 的 context（同 `__xime_update_context`）。
    ///
    /// 通知（update/select/delete 等）之前必须先同步，否则 Lua 侧看到的
    /// `ctx.input` 与组合仍是上一轮的状态。
    pub fn update_context(&self, input: &str) {
        let _ = self.eval(&format!("__xime_context_input = {}", lua_string(input)));
        let script = format!("return __xime_update_last_context({})", lua_string(input));
        let _ = self.eval(&script);
    }

    /// 标记该 runtime 已接入真实 Engine Context 通知器（Lua 侧写操作改走
    /// 回写队列，不再本地假通知）。
    pub fn mark_attached(&self) {
        let _ = self.eval("__xime_attached = true");
    }

    pub fn suppress_notifiers(&self, suppressed: bool) {
        self.suppress_notifiers
            .store(suppressed, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn notifiers_suppressed(&self) -> bool {
        self.suppress_notifiers
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// 从真实 `.Context` 生成完整 Lua 影子状态并刷新所有组件 env。
    pub fn sync_context(&self, context: &engine::context::Context) {
        let collect_ptrs = |menu: &engine::menu::Menu| -> Vec<CandidatePtr> {
            (0..menu.candidate_count())
                .filter_map(|index| menu.candidate_at(index))
                .collect()
        };
        let menu_ptrs = context
            .menu()
            .map(collect_ptrs)
            .or_else(|| {
                context
                    .composition()
                    .segments()
                    .last()
                    .and_then(|segment| segment.menu.as_ref())
                    .and_then(|cell| cell.try_borrow().ok())
                    .map(|menu| collect_ptrs(&menu))
            })
            .unwrap_or_default();
        let menu_candidates = menu_ptrs
            .iter()
            .map(|candidate| {
                (
                    encode_candidate_blob(candidate),
                    candidate.text().to_string(),
                    candidate.candidate_type().to_string(),
                )
            })
            .collect::<Vec<_>>();
        let menu_present = context.menu().is_some()
            || context
                .composition()
                .segments()
                .last()
                .is_some_and(|segment| segment.menu.is_some());
        let join_strings = |items: Vec<String>| {
            items
                .iter()
                .map(|item| lua_string(item))
                .collect::<Vec<_>>()
                .join(",")
        };
        let menu_blobs = join_strings(
            menu_candidates
                .iter()
                .map(|(blob, _, _)| blob.clone())
                .collect(),
        );
        let menu_texts = join_strings(
            menu_candidates
                .iter()
                .map(|(_, text, _)| text.clone())
                .collect(),
        );
        let menu_types = join_strings(
            menu_candidates
                .iter()
                .map(|(_, _, kind)| kind.clone())
                .collect(),
        );
        let last_segment_index = context.composition().segments().len().saturating_sub(1);
        let mut slots: HashMap<u64, Vec<CandidatePtr>> = HashMap::new();
        slots.insert(0, menu_ptrs.clone());
        let mut segment_literals = Vec::new();
        for (index, segment) in context.composition().segments().iter().enumerate() {
            let tags = join_strings(segment.tags.iter().cloned().collect());
            let segment_menu = segment
                .menu
                .as_ref()
                .and_then(|cell| cell.try_borrow().ok())
                .map(|menu| collect_ptrs(&menu));
            let fallback_menu = index == last_segment_index
                && menu_present
                && !menu_ptrs.is_empty()
                && segment_menu.as_ref().is_none_or(Vec::is_empty);
            let items = if fallback_menu {
                Some(menu_ptrs.clone())
            } else {
                segment_menu.filter(|items| !items.is_empty())
            };
            let (has_menu, lazy_slot, lazy_count, selected_index) = match items {
                Some(items) => {
                    let slot = (index + 1) as u64;
                    let count = items.len();
                    slots.insert(slot, items);
                    let selected = if fallback_menu {
                        context.highlighted_index()
                    } else {
                        segment.selected_index
                    };
                    (true, slot, count, selected)
                }
                None => (false, 0, 0, segment.selected_index),
            };
            let segment_spans = segment
                .spans
                .vertices()
                .iter()
                .map(|vertex| vertex.to_string())
                .collect::<Vec<_>>()
                .join(",");
            segment_literals.push(format!(
                "{{start={},_end={},status=\"{}\",tags=Set({{{}}}),selected_index={},prompt={},spans={{{}}},has_menu={},_lazy_menu={},_lazy_runtime={},_lazy_slot={},_lazy_count={}}}",
                segment.start,
                segment.end,
                segment_status_name(segment.status),
                tags,
                selected_index,
                lua_string(&segment.prompt),
                segment_spans,
                if has_menu { "true" } else { "false" },
                if has_menu { "true" } else { "false" },
                self.runtime_id,
                lazy_slot,
                lazy_count
            ));
        }
        let segments = format!("{{{}}}", segment_literals.join(","));
        if let Ok(mut guard) = menu_snapshots().lock() {
            guard.insert(self.runtime_id, slots);
        }
        let options = join_strings(context.option_names().iter().cloned().collect());
        let properties = context
            .properties()
            .iter()
            .map(|(key, value)| format!("{{{},{}}}", lua_string(key), lua_string(value)))
            .collect::<Vec<_>>()
            .join(",");
        let history = join_strings(
            context
                .commit_history()
                .iter()
                .map(|record| record.text.clone())
                .collect(),
        );
        let history_types = join_strings(
            context
                .commit_history()
                .iter()
                .map(|record| record.commit_type.clone())
                .collect(),
        );
        let highlighted = context.highlighted_index();
        let input = context.input().to_string();
        let caret = context.caret_pos();
        let commit_text = engine::composition::commit_text(context.composition());
        let script = format!(
            "__xime_context_input = {}; __xime_context_caret_pos = {caret}; \
             __xime_composition_commit_text = {}; \
             __xime_engine_segments = {segments}; \
             __xime_context_menu_present = {present}; \
             __xime_context_lazy_menu = {present}; \
             __xime_context_lazy_runtime = {rid}; \
             __xime_context_lazy_count = {menu_count}; \
             __xime_context_menu_blobs = {{{menu_blobs}}}; \
             __xime_context_candidate_blobs = {{{menu_blobs}}}; \
             __xime_context_candidates = {{{menu_texts}}}; \
             __xime_context_candidate_types = {{{menu_types}}}; \
             __xime_context_highlighted_index = {highlighted}; \
             __xime_selected_index = {highlighted}; \
             __xime_options_list = {{{options}}}; \
             __xime_property_entries = {{{properties}}}; \
             __xime_commit_history = {{{history}}}; \
             __xime_commit_history_types = {{{history_types}}}; \
             return __xime_update_last_context({})",
            lua_string(&input),
            lua_string(&commit_text),
            lua_string(&input),
            present = if menu_present { "true" } else { "false" },
            rid = self.runtime_id,
            menu_count = menu_ptrs.len()
        );
        let _ = self.eval(&script);
    }

    /// 取出并清空 Lua Context 写操作回写队列。
    pub fn take_context_ops(&self) -> Vec<(String, String, String)> {
        let Ok(encoded) = self.eval_text("return __xime_drain_ctx_ops()") else {
            return Vec::new();
        };
        let mut ops = Vec::new();
        let bytes = encoded.as_bytes();
        let mut pos = 0usize;
        let mut token = || -> Option<String> {
            let colon = bytes[pos..].iter().position(|b| *b == b':')? + pos;
            let length: usize = encoded.get(pos..colon)?.parse().ok()?;
            let start = colon + 1;
            let end = start.checked_add(length)?;
            if end > bytes.len() {
                return None;
            }
            let value = String::from_utf8_lossy(&bytes[start..end]).to_string();
            pos = end;
            Some(value)
        };
        let Some(count) = token().and_then(|value| value.parse::<usize>().ok()) else {
            return ops;
        };
        for _ in 0..count {
            let Some(kind) = token() else { break };
            let Some(arg1) = token() else { break };
            let Some(arg2) = token() else { break };
            ops.push((kind, arg1, arg2));
        }
        ops
    }

    pub fn set_data_dir(&self, dir: impl Into<std::path::PathBuf>) {
        let id = self.dictionary_id.load(Ordering::Relaxed);
        if id != 0 {
            data_dirs()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(id, dir.into());
        }
    }

    /// 注入部署器身份（C++ `traits.distribution_*` → `Deployer` 字段 →
    /// lua `rime_api.get_distribution_*`/`get_user_id`）。`user_id` 为空
    /// 时保持 `Deployer` 构造默认 "unknown"。
    /// 注入当前部署器 `sync_dir`（`rime_api.get_sync_dir()` 返回值）。
    pub fn set_sync_dir(&self, dir: &str) {
        let _ = self.eval(&format!("__xime_sync_dir = {}", lua_string(dir)));
    }

    pub fn set_rime_api_identity(&self, name: &str, code: &str, version: &str, user_id: &str) {
        let user_id = if user_id.is_empty() {
            "unknown"
        } else {
            user_id
        };
        let script = format!(
            "__xime_dist_name = {}\n__xime_dist_code = {}\n__xime_dist_ver = {}\n__xime_user_id = {}",
            lua_string(name),
            lua_string(code),
            lua_string(version),
            lua_string(user_id),
        );
        let _ = self.eval(&script);
    }

    pub fn set_reverse_db(&self, name: &str, db: storage::reverse::ReverseDb) {
        let id = self.dictionary_id.load(Ordering::Relaxed);
        if id != 0 {
            reverses()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .entry(id)
                .or_default()
                .insert(name.to_string(), Arc::new(db));
        }
    }

    pub fn error_text(&self, error: &LuaError) -> String {
        self.vm.with_vm(|vm| vm.error_text(error))
    }

    pub fn eval(&self, source: &str) -> Result<Vec<Value>, LuaError> {
        self.vm.eval(source)
    }

    /// 通知 Lua 侧订阅者。
    pub fn notify_unhandled_key(&self, keycode: u32, modifier: i32) {
        let _ = self.eval(&format!(
            "return __xime_fire_unhandled_key({keycode}, {modifier})"
        ));
    }

    /// Run a script and return its first result as UTF-8 text.
    pub fn eval_text(&self, source: &str) -> Result<String, LuaError> {
        let values = self.vm.eval(source)?;
        Ok(values.first().and_then(value_text).unwrap_or_default())
    }

    pub fn set_global<V: luna_core::vm::IntoValue>(
        &self,
        name: &str,
        value: V,
    ) -> Result<(), LuaError> {
        self.vm.set_global(name, value)
    }

    /// Add a directory to `package.path` (`<dir>/?.lua`).
    pub fn add_package_path(&self, dir: &str) {
        let escaped = lua_string(dir);
        let script = format!("package.path = {escaped} .. \"/?.lua;\" .. package.path");
        let _ = self.eval(&script);
    }

    /// Add the user/shared `lua/` search paths and execute `rime.lua` if present.
    pub fn configure_search_paths(&self, user_dir: &std::path::Path, shared_dir: &std::path::Path) {
        let user = lua_string(&user_dir.to_string_lossy());
        let shared = lua_string(&shared_dir.to_string_lossy());
        let _ = self.eval(&format!("__xime_user_dir = {user}"));
        let _ = self.eval(&format!("__xime_shared_dir = {shared}"));
        // C++ `modules.cc` 的 `lua_init`：package.path 前缀 = user/shared 的
        // `lua/` 目录各两种形式（`?.lua` 与 `?/init.lua`），再接原有 path；
        // user 优先于 shared。
        let _ = self.eval(&format!(
            "package.path = {user} .. \"/lua/?.lua;\" \
             .. {user} .. \"/lua/?/init.lua;\" \
             .. {shared} .. \"/lua/?.lua;\" \
             .. {shared} .. \"/lua/?/init.lua;\" \
             .. package.path"
        ));
        // C++ `rime.lua` 加载：user 优先，user 不存在才退 shared；脚本
        // 错误记录（LOG(ERROR)）但不中止。
        for dir in [user_dir, shared_dir] {
            let rime = dir.join("rime.lua");
            if rime.is_file() {
                match std::fs::read_to_string(&rime) {
                    Ok(source) => {
                        if let Err(error) = self.eval(&source) {
                            eprintln!("rime.lua error: {}", self.error_text(&error));
                        }
                    }
                    Err(error) => eprintln!("rime.lua read error: {error}"),
                }
                break;
            }
        }
    }

    pub fn fire_select(&self) {
        let _ = self.eval("return __xime_fire_select()");
    }

    /// 取出并清空 Lua `ctx:select/delete/confirm/commit` 排队的动作。
    pub fn take_actions(&self) -> Vec<(String, String)> {
        let Ok(encoded) = self.eval_text("return __xime_drain_actions()") else {
            return Vec::new();
        };
        encoded
            .split(';')
            .filter(|item| !item.is_empty())
            .filter_map(|item| {
                let (kind, value) = item.split_once('|')?;
                Some((kind.to_string(), value.to_string()))
            })
            .collect()
    }

    pub fn fire_update(&self) {
        let _ = self.eval("return __xime_fire_update()");
    }

    pub fn fire_option(&self, option: &str) {
        let _ = self.eval(&format!(
            "return __xime_fire_option({})",
            lua_string(option)
        ));
    }

    /// 属性变更通知。
    pub fn fire_property(&self, name: &str) {
        let _ = self.eval(&format!(
            "return __xime_fire_property({})",
            lua_string(name)
        ));
    }

    /// 删除候选通知。
    pub fn fire_delete(&self) {
        let _ = self.eval("return __xime_fire_delete()");
    }

    /// Run a `lua_filter` module: call `func(translation, env)` in a
    /// coroutine, collecting every `yield(candidate)`.
    /// Publish the current schema config to Lua (`env.engine.schema.config`).
    pub fn set_schema_config(&self, config: &config::Config) {
        // W3.4：`env.engine.schema.config` 改为 Rust arena 中的 Config 对象，
        // 与 C++ `schema->config()` 共享同一份可写配置（写回引擎见
        // `take_schema_config_update`）。
        let id = crate::native::config::import_config(self.runtime_id, config, true);
        self.schema_config_id.store(id, Ordering::Relaxed);
        let _ = self.eval(&format!("__xime_set_config({id})"));
        // Phrase/Sentence 的 language()->name()：引擎侧按方案字典名提供
        // （与 C++ Phrase 持有的 Language 同名，探针实证 test 方案为 "test"）。
        if let Some(language) = config
            .get_string("translator/dictionary")
            .filter(|name| !name.is_empty())
        {
            let _ = self.eval(&format!("__xime_language_name = {}", lua_string(&language)));
        }
    }

    /// 取出 Lua 对 `env.engine.schema.config` 的写入快照（自上次取出后
    /// 有修改才返回 Some），供 Session 回写引擎 schema 配置。
    pub fn take_schema_config_update(&self) -> Option<config::Config> {
        let id = self.schema_config_id.load(Ordering::Relaxed);
        if id == 0 {
            return None;
        }
        crate::native::config::take_schema_update(self.runtime_id, id)
    }

    /// 当前 `env.engine.schema.config` 的快照（测试用）。
    pub fn schema_config_snapshot(&self) -> Option<config::Config> {
        let id = self.schema_config_id.load(Ordering::Relaxed);
        if id == 0 {
            return None;
        }
        crate::native::config::snapshot_config(self.runtime_id, id)
    }

    pub fn set_commit_history(&self, history: &[String]) {
        let list = history
            .iter()
            .map(|text| lua_string(text))
            .collect::<Vec<_>>()
            .join(",");
        let _ = self.eval(&format!("__xime_commit_history = {{{list}}}"));
    }

    /// Invoke every `Memory:memorize()` callback registered by this runtime.
    pub fn run_memorize(&self, text: &str) {
        self.run_memorize_entries(text, &[]);
    }

    /// 带真实 CommitEntry elements 的 memorize 回调。
    pub fn run_memorize_entries(&self, text: &str, entry_blobs: &[String]) {
        let list = entry_blobs
            .iter()
            .map(|blob| lua_string(blob))
            .collect::<Vec<_>>()
            .join(",");
        let script = format!(
            "return __xime_run_memorize({}, {{{}}})",
            lua_string(text),
            list
        );
        let _ = self.eval_text(&script);
    }

    /// 用真实 PhraseEntry components 构造 CommitEntry elements。
    pub fn run_memorize_with_entries(
        &self,
        text: &str,
        entries: &[engine::candidate::PhraseEntry],
    ) {
        let blobs = entries.iter().map(encode_entry_blob).collect::<Vec<_>>();
        self.run_memorize_entries(text, &blobs);
    }

    pub fn fire_commit(&self, text: &str) {
        let script = format!("return __xime_fire_commit({})", lua_string(text));
        let _ = self.eval_text(&script);
    }

    /// 释放单个组件的 Lua env：调用 `component.fini(env)`，返回错误文本。
    pub(crate) fn fini_component_keyed(&self, module: &str, env_key: &str) -> Option<String> {
        let module = component_module(module);
        let script = format!(
            "return __xime_fini_component({}, {})",
            lua_string(module),
            lua_string(env_key)
        );
        match self.eval_text(&script) {
            Ok(text) if text.is_empty() => None,
            Ok(text) => Some(text),
            Err(error) => Some(self.error_text(&error)),
        }
    }

    /// 释放所有已初始化组件：调用 Lua `component.fini(env)`，清空 env 表。
    pub fn fini_all_components(&self) {
        if let Err(error) = self.eval("return __xime_fini_all()") {
            eprintln!("lua fini error: {}", self.error_text(&error));
        }
    }

    /// Load a component module and call its optional `init(env)`.
    pub fn init_component(&self, module: &str) {
        self.init_component_keyed(module, component_module(module));
    }

    pub fn init_component_keyed(&self, module: &str, env_key: &str) {
        let module = component_module(module);
        let script = format!(
            "return __xime_init_component({}, {})",
            lua_string(module),
            lua_string(env_key)
        );
        if let Err(error) = self.eval_text(&script) {
            eprintln!("lua init {} error: {}", module, self.error_text(&error));
        }
    }

    /// Run a `lua_segmentor` module; returns the accepted flag and segments.
    pub fn run_segmentor(&self, module: &str, input: &str) -> Option<SegmentationResult> {
        self.run_segmentor_keyed(module, component_module(module), input)
    }

    pub(crate) fn run_segmentor_keyed(
        &self,
        module: &str,
        env_key: &str,
        input: &str,
    ) -> Option<SegmentationResult> {
        let module = component_module(module);
        let script = format!(
            "return __xime_run_segmentor({}, {}, {})",
            lua_string(module),
            lua_string(input),
            lua_string(env_key)
        );
        let encoded = match self.eval_text(&script) {
            Ok(text) => text,
            Err(error) => {
                eprintln!(
                    "LuaSegmentor::Proceed of {} error(2): {}",
                    module,
                    self.error_text(&error)
                );
                return None;
            }
        };
        let (flag, segments) = encoded.split_once('|').unwrap_or((&encoded, ""));
        let mut parsed = Vec::new();
        for segment in segments.split(';').filter(|segment| !segment.is_empty()) {
            let parts: Vec<&str> = segment.split(':').collect();
            if parts.len() != 3 {
                continue;
            }
            let start = parts[0].parse().unwrap_or(0);
            let end = parts[1].parse().unwrap_or(0);
            let tags = parts[2]
                .split(',')
                .filter(|tag| !tag.is_empty())
                .map(ToString::to_string)
                .collect();
            parsed.push((start, end, tags));
        }
        Some((flag == "true", parsed))
    }

    /// Run a `lua_processor` module; 1 = accepted, 0 = rejected, 2 = noop.
    pub fn run_processor(
        &self,
        module: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
    ) -> (i32, Option<String>) {
        let (status, value, _) =
            self.run_processor_with_context(module, keycode, modifier, input, &[], 0);
        (status, value)
    }

    pub fn run_processor_with_context(
        &self,
        module: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[String],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        self.run_processor_with_types(module, keycode, modifier, input, candidates, &[], selected)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn run_processor_with_types(
        &self,
        module: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[String],
        types: &[String],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        let blobs: Vec<String> = Vec::new();
        self.run_processor_setup(
            module,
            component_module(module),
            keycode,
            modifier,
            input,
            candidates,
            types,
            &blobs,
            selected,
        )
    }

    /// 处理器上下文菜单的完整候选版本：传 wire 串，Lua 侧解出真实
    /// Phrase/Sentence/Candidate 视图（`ctx.menu` / `ctx:get_candidate`）。
    #[allow(clippy::too_many_arguments)]
    pub fn run_processor_with_candidates(
        &self,
        module: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[CandidatePtr],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        self.run_processor_with_candidates_keyed(
            module,
            component_module(module),
            keycode,
            modifier,
            input,
            candidates,
            selected,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_processor_with_candidates_keyed(
        &self,
        module: &str,
        env_key: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[CandidatePtr],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        let texts = candidates
            .iter()
            .map(|candidate| candidate.text().to_string())
            .collect::<Vec<_>>();
        let types = candidates
            .iter()
            .map(|candidate| candidate.candidate_type().to_string())
            .collect::<Vec<_>>();
        let blobs = candidates
            .iter()
            .map(encode_candidate_blob)
            .collect::<Vec<_>>();
        self.run_processor_setup(
            module, env_key, keycode, modifier, input, &texts, &types, &blobs, selected,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn run_processor_setup(
        &self,
        module: &str,
        env_key: &str,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[String],
        types: &[String],
        blobs: &[String],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        let module = component_module(module);
        let list = candidates
            .iter()
            .map(|text| lua_string(text))
            .collect::<Vec<_>>()
            .join(",");
        let type_list = types
            .iter()
            .map(|kind| lua_string(kind))
            .collect::<Vec<_>>()
            .join(",");
        let blob_list = blobs
            .iter()
            .map(|blob| lua_string(blob))
            .collect::<Vec<_>>()
            .join(",");
        let setup = format!(
            "__xime_context_candidates = {{{list}}}; __xime_context_candidate_types = {{{type_list}}}; __xime_context_candidate_blobs = {{{blob_list}}}; __xime_selected_index = {selected}; ",
        );
        let script = format!(
            "{setup}return __xime_run_processor({}, {}, {}, {}, {})",
            lua_string(module),
            keycode,
            modifier,
            lua_string(input),
            lua_string(env_key)
        );
        let text = match self.eval_text(&script) {
            Ok(text) => text,
            Err(error) => {
                eprintln!(
                    "LuaProcessor::ProcessKeyEvent of {} error(2): {}",
                    module,
                    self.error_text(&error)
                );
                return (2, None, None);
            }
        };
        let mut parts = text.splitn(3, '|');
        let status = parts.next().unwrap_or("2").parse().unwrap_or(2);
        let value = parts.next().unwrap_or("");
        let commit = parts.next().unwrap_or("");
        (
            status,
            (!value.is_empty()).then(|| value.to_string()),
            (!commit.is_empty()).then(|| commit.to_string()),
        )
    }

    /// Run a `lua_translator` module: call `func(input, segment, env)` and
    /// collect every yielded candidate.
    pub fn run_translator(&self, module: &str, input: &str) -> Option<Vec<LuaCandidate>> {
        self.run_translator_with_input(module, input, input)
    }

    /// `input` 是段对应的输入片段（C++ `Translator::Query` 的入参），
    /// `full_input` 是整串输入（`ctx.input` 的真值，C++ 里从活 context 读）。
    pub fn run_translator_with_input(
        &self,
        module: &str,
        input: &str,
        full_input: &str,
    ) -> Option<Vec<LuaCandidate>> {
        self.run_translator_with_input_keyed(module, component_module(module), input, full_input)
    }

    pub(crate) fn run_translator_with_input_keyed(
        &self,
        module: &str,
        env_key: &str,
        input: &str,
        full_input: &str,
    ) -> Option<Vec<LuaCandidate>> {
        let start = self.translator_begin_keyed(module, env_key, input, full_input);
        if let Some((status, message)) = &start.error
            && !message.is_empty()
        {
            eprintln!("LuaTranslation::Next error({status}): {message}");
        }
        let id = start.id;
        if start.error.is_some() {
            if id > 0 {
                self.translator_release(id);
            }
            return None;
        }
        let mut candidates = Vec::new();
        if let Some(candidate) = start.candidate {
            candidates.push(candidate);
        }
        let mut done = start.done;
        while !done {
            let step = self.translator_step(id);
            if let Some((status, message)) = &step.error
                && !message.is_empty()
            {
                eprintln!("LuaTranslation::Next error({status}): {message}");
            }
            if step.error.is_some() {
                if id > 0 {
                    self.translator_release(id);
                }
                return None;
            }
            if let Some(candidate) = step.candidate {
                candidates.push(candidate);
            }
            done = step.done;
        }
        if id > 0 {
            self.translator_release(id);
        }
        let flat = candidates
            .into_iter()
            .map(|candidate| LuaCandidate {
                text: candidate.text().to_string(),
                comment: candidate.comment(),
                kind: candidate.candidate_type().to_string(),
                start: candidate.start() as i64,
                end: candidate.end() as i64,
                quality: candidate.quality(),
            })
            .collect();
        Some(flat)
    }

    /// 创建惰性翻译协程并预取首个候选（对齐 C++ `LuaTranslator::Query`）。
    pub(crate) fn translator_begin_keyed(
        &self,
        module: &str,
        env_key: &str,
        input: &str,
        full_input: &str,
    ) -> TranslatorStart {
        let module = component_module(module);
        let function = self.vm.get_global("__xime_translator_begin");
        if matches!(function, Value::Nil) {
            return TranslatorStart {
                id: 0,
                candidate: None,
                error: Some((2, "missing __xime_translator_begin".to_string())),
                done: true,
            };
        }
        let args = [
            Value::Str(self.vm.intern_str(module)),
            Value::Str(self.vm.intern_str(input)),
            Value::Str(self.vm.intern_str(full_input)),
            Value::Str(self.vm.intern_str(env_key)),
        ];
        let values = match self.vm.call_value(function, &args) {
            Ok(values) => values,
            Err(error) => {
                return TranslatorStart {
                    id: 0,
                    candidate: None,
                    error: Some((2, self.error_text(&error))),
                    done: true,
                };
            }
        };
        let id = values
            .first()
            .and_then(value_text)
            .unwrap_or_default()
            .trim()
            .parse::<i64>()
            .unwrap_or(0);
        let status = values.get(1).and_then(value_text).unwrap_or_default();
        let blob = values.get(2).and_then(value_text).unwrap_or_default();
        let err = values.get(3).and_then(value_text).unwrap_or_default();
        let (candidate, error, done) = match status.as_str() {
            "C" => match decode_candidate_blob(&blob) {
                Some(candidate) => (Some(candidate), None, false),
                None => (None, Some((2, "invalid candidate wire".to_string())), true),
            },
            "D" => (None, None, true),
            "X" | "E" => (None, Some((2, err)), true),
            _ => (None, Some((2, err)), true),
        };
        TranslatorStart {
            id,
            candidate,
            error,
            done,
        }
    }

    pub(crate) fn translator_step(&self, id: i64) -> TranslatorStep {
        let function = self.vm.get_global("__xime_translator_step");
        if matches!(function, Value::Nil) {
            return TranslatorStep {
                candidate: None,
                error: Some((2, "missing __xime_translator_step".to_string())),
                done: true,
            };
        }
        let args = [Value::Int(id)];
        let values = match self.vm.call_value(function, &args) {
            Ok(values) => values,
            Err(error) => {
                return TranslatorStep {
                    candidate: None,
                    error: Some((2, self.error_text(&error))),
                    done: true,
                };
            }
        };
        let status = values.first().and_then(value_text).unwrap_or_default();
        let blob = values.get(1).and_then(value_text).unwrap_or_default();
        let err = values.get(2).and_then(value_text).unwrap_or_default();
        match status.as_str() {
            "C" => match decode_candidate_blob(&blob) {
                Some(candidate) => TranslatorStep {
                    candidate: Some(candidate),
                    error: None,
                    done: false,
                },
                None => TranslatorStep {
                    candidate: None,
                    error: Some((2, "invalid candidate wire".to_string())),
                    done: true,
                },
            },
            "D" => TranslatorStep {
                candidate: None,
                error: None,
                done: true,
            },
            _ => TranslatorStep {
                candidate: None,
                error: Some((2, err)),
                done: true,
            },
        }
    }

    pub(crate) fn translator_release(&self, id: i64) {
        if id > 0 {
            let _ = self.eval_text(&format!("return __xime_translator_release({id})"));
        }
    }

    pub(crate) fn gc_tick(&self) {
        let _ = self.eval_text("return __xime_gc_tick()");
    }

    pub fn run_filter(
        &self,
        module: &str,
        input: &[LuaCandidate],
        input_text: &str,
    ) -> Result<Vec<LuaCandidate>, LuaError> {
        let blobs = input
            .iter()
            .map(encode_lua_candidate_blob)
            .collect::<Vec<_>>();
        let candidates = self.run_filter_blobs(module, &blobs, input_text)?;
        Ok(candidates
            .into_iter()
            .map(|candidate| LuaCandidate {
                text: candidate.text().to_string(),
                comment: candidate.comment(),
                kind: candidate.candidate_type().to_string(),
                start: candidate.start() as i64,
                end: candidate.end() as i64,
                quality: candidate.quality(),
            })
            .collect())
    }

    /// 用 wire 编码的候选驱动 Lua 过滤器（非流式路径）。
    pub(crate) fn run_filter_blobs(
        &self,
        module: &str,
        blobs: &[String],
        input_text: &str,
    ) -> Result<Vec<CandidatePtr>, LuaError> {
        self.run_filter_blobs_keyed(module, component_module(module), blobs, input_text)
    }

    pub(crate) fn run_filter_blobs_keyed(
        &self,
        module: &str,
        env_key: &str,
        blobs: &[String],
        input_text: &str,
    ) -> Result<Vec<CandidatePtr>, LuaError> {
        let module = component_module(module);
        let list = blobs
            .iter()
            .map(|blob| lua_string(blob))
            .collect::<Vec<_>>()
            .join(",");
        let script = format!(
            "return __xime_run_filter({}, {{{}}}, {}, {})",
            lua_string(module),
            list,
            lua_string(input_text),
            lua_string(env_key)
        );
        let encoded = self.eval_text(&script)?;
        Ok(decode_candidate_stream(&encoded))
    }

    /// 开始一次流式过滤；返回 Lua 侧挂起协程的 id。
    pub(crate) fn filter_begin_keyed(
        &self,
        module: &str,
        env_key: &str,
        input_text: &str,
    ) -> Result<i64, LuaError> {
        let module = component_module(module);
        let function = self.vm.get_global("__xime_filter_begin");
        if matches!(function, Value::Nil) {
            return Err(LuaError::nil());
        }
        let args = [
            Value::Str(self.vm.intern_str(module)),
            Value::Str(self.vm.intern_str(input_text)),
            Value::Str(self.vm.intern_str(env_key)),
        ];
        let values = self.vm.call_value(function, &args)?;
        let id = values.first().and_then(value_text).unwrap_or_default();
        id.trim().parse::<i64>().map_err(|_| LuaError::nil())
    }

    /// 推进一次流式过滤：喂入 `chunk`，最多取出 `want` 个候选。
    pub(crate) fn filter_step(
        &self,
        id: i64,
        want: usize,
        chunk: &[CandidatePtr],
        eof: bool,
    ) -> FilterStep {
        let function = self.vm.get_global("__xime_filter_step");
        if matches!(function, Value::Nil) {
            return FilterStep {
                error: Some("missing __xime_filter_step".to_string()),
                ..FilterStep::default()
            };
        }
        let trace = std::env::var_os("XIME_LUA_TRACE").is_some();
        let t_start = std::time::Instant::now();
        let mut args = Vec::with_capacity(3 + chunk.len());
        args.push(Value::Int(id));
        args.push(Value::Int(want as i64));
        args.push(Value::Bool(eof));
        for candidate in chunk {
            let blob = encode_candidate_blob(candidate);
            args.push(Value::Str(self.vm.intern_str(&blob)));
        }
        let t_args = t_start.elapsed();
        let values = match self.vm.call_value(function, &args) {
            Ok(values) => values,
            Err(error) => {
                return FilterStep {
                    error: Some(self.error_text(&error)),
                    ..FilterStep::default()
                };
            }
        };
        let t_call = t_start.elapsed();
        let text = |index: usize| values.get(index).and_then(value_text).unwrap_or_default();
        let output = decode_candidate_stream(&text(0));
        if trace {
            eprintln!(
                "[step] want={} in={} out={} args={}us call={}us total={}us",
                want,
                chunk.len(),
                output.len(),
                t_args.as_micros(),
                (t_call - t_args).as_micros(),
                t_start.elapsed().as_micros()
            );
        }
        let status = text(1);
        match status.as_str() {
            "D" => FilterStep {
                output,
                done: true,
                ..FilterStep::default()
            },
            "I" => FilterStep {
                output,
                needs_input: true,
                ..FilterStep::default()
            },
            "" | "C" => FilterStep {
                output,
                ..FilterStep::default()
            },
            _ => FilterStep {
                output,
                error: Some(status[1..].to_string()),
                ..FilterStep::default()
            },
        }
    }

    /// 挂起的过滤协程是否还在（set_input 开头的 clear 可能把上一轮
    /// 组装期建的协程一并清掉，消费侧据此重挂）。
    pub(crate) fn filter_exists(&self, id: i64) -> bool {
        self.eval_text(&format!(
            "return __xime_pending_filters[{id}] ~= nil and 1 or 0"
        ))
        .map(|text| text.trim() == "1")
        .unwrap_or(true)
    }

    pub fn filter_release(&self, id: i64) {
        let _ = self.eval_text(&format!("return __xime_filter_release({id})"));
    }

    pub fn clear_pending_filters(&self) {
        let _ = self.eval_text("return __xime_filter_clear()");
    }

    /// 组件是否定义了 Lua `tags_match`。
    pub fn has_tags_match(&self, module: &str) -> bool {
        self.has_tags_match_keyed(module, component_module(module))
    }

    pub(crate) fn has_tags_match_keyed(&self, module: &str, env_key: &str) -> bool {
        let module = component_module(module);
        self.eval_text(&format!(
            "return __xime_has_tags_match({}, {})",
            lua_string(module),
            lua_string(env_key)
        ))
        .map(|value| value == "1")
        .unwrap_or(false)
    }

    /// 对每个 segment 调用 Lua `tags_match`；`None` 表示组件没有该函数。
    pub fn tags_match(
        &self,
        module: &str,
        segments: &[(usize, usize, Vec<String>)],
    ) -> Option<bool> {
        let module = component_module(module);
        let segments = segments
            .iter()
            .map(|(start, end, tags)| {
                let tags = tags
                    .iter()
                    .map(|tag| format!("[{}]=true", lua_string(tag)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{{start={start},_end={end},status=\"kGuess\",selected_index=0,tags=Set({{{tags}}})}}"
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let result = match self.eval_text(&format!(
            "return __xime_tags_match({}, {{{segments}}})",
            lua_string(module)
        )) {
            Ok(text) => text,
            Err(error) => {
                eprintln!(
                    "LuaFilter::AppliesToSegment of {} error(2): {}",
                    module,
                    self.error_text(&error)
                );
                return Some(false);
            }
        };
        match result.as_str() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        }
    }

    /// 用真实引擎段对象调用 `tags_match`（保留 status/tags）。
    pub(crate) fn tags_match_engine_segments_keyed(
        &self,
        module: &str,
        env_key: &str,
        segments: &[engine::segmentation::Segment],
    ) -> Option<bool> {
        let module = component_module(module);
        let segments = segments
            .iter()
            .map(|segment| {
                let tags = segment
                    .tags
                    .iter()
                    .map(|tag| format!("[{}]=true", lua_string(tag)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!(
                    "{{start={},_end={},status=\"{}\",selected_index={},tags=Set({{{}}})}}",
                    segment.start,
                    segment.end,
                    segment_status_name(segment.status),
                    segment.selected_index,
                    tags
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let result = match self.eval_text(&format!(
            "return __xime_tags_match({}, {{{}}}, {})",
            lua_string(module),
            segments,
            lua_string(env_key)
        )) {
            Ok(text) => text,
            Err(error) => {
                eprintln!(
                    "LuaFilter::AppliesToSegment of {} error(2): {}",
                    module,
                    self.error_text(&error)
                );
                return Some(false);
            }
        };
        match result.as_str() {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        }
    }
}

impl Default for LuaRuntime {
    fn default() -> Self {
        Self::new()
    }
}

/// engine 段状态 → C++ `SegmentReg::get_status` 的字符串名。
fn segment_status_name(status: engine::segmentation::SegmentStatus) -> &'static str {
    use engine::segmentation::SegmentStatus;
    match status {
        SegmentStatus::Void => "kVoid",
        SegmentStatus::Guess => "kGuess",
        SegmentStatus::Selected => "kSelected",
        SegmentStatus::Confirmed => "kConfirmed",
    }
}
