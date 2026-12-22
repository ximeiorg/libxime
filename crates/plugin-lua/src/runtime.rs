use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use dict::dictionary::Dictionary;
use engine::candidate::CandidatePtr;
use luna_core::runtime::value::Value;
use luna_core::version::LuaVersion;
use luna_core::vm::{LuaError, SendVm, Vm};

use crate::components::SegmentationResult;
use crate::convert::*;
use crate::native::dict::*;
use crate::native::schema::*;
use crate::native::{component_module, install_native_libraries};

/// `rime_api` 的 Lua 侧垫片，放在 `.lua` 里便于查看与格式化。
pub(crate) const PRELUDE: &str = include_str!("prelude.lua");

/// `rime_api` 与 `log` 全局（早于 prelude；见 `globals.lua` 头注）。
pub(crate) const GLOBALS: &str = include_str!("globals.lua");

/// 流式过滤器一次推进的结果。
#[derive(Default)]
pub(crate) struct FilterStep {
    pub output: Vec<LuaCandidate>,
    /// 协程已经结束。
    pub done: bool,
    pub error: Option<String>,
}

pub struct LuaRuntime {
    vm: SendVm,
    dictionary_id: Arc<AtomicU64>,
    /// 当前 `env.engine.schema.config` 在 Rust 配置 arena 中的 id（W3.4）。
    schema_config_id: AtomicU64,
}

impl LuaRuntime {
    pub fn new() -> Self {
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
        let runtime = Self {
            vm: SendVm::from_vm(vm),
            dictionary_id: Arc::new(AtomicU64::new(0)),
            schema_config_id: AtomicU64::new(0),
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
        dictionaries().lock().expect("dictionary registry").insert(
            id,
            DictionaryState {
                dict: dictionary,
                dict_name: dict_name.into(),
                user,
                user_name: user_name.into(),
                named: HashMap::new(),
            },
        );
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
        let script = format!("return __xime_update_last_context({})", lua_string(input));
        let _ = self.eval(&script);
    }

    pub fn set_data_dir(&self, dir: impl Into<std::path::PathBuf>) {
        let id = self.dictionary_id.load(Ordering::Relaxed);
        if id != 0 {
            data_dirs()
                .lock()
                .expect("data dirs")
                .insert(id, dir.into());
        }
    }

    /// 注入部署器身份（C++ `traits.distribution_*` → `Deployer` 字段 →
    /// lua `rime_api.get_distribution_*`/`get_user_id`）。`user_id` 为空
    /// 时保持 `Deployer` 构造默认 "unknown"。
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
                .expect("reverse registry")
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
        let id = crate::native::config::import_config(config, true);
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
        crate::native::config::take_schema_update(id)
    }

    /// 当前 `env.engine.schema.config` 的快照（测试用）。
    pub fn schema_config_snapshot(&self) -> Option<config::Config> {
        let id = self.schema_config_id.load(Ordering::Relaxed);
        if id == 0 {
            return None;
        }
        crate::native::config::snapshot_config(id)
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
        let script = format!("return __xime_run_memorize({})", lua_string(text));
        let _ = self.eval_text(&script);
    }

    pub fn fire_commit(&self, text: &str) {
        let script = format!("return __xime_fire_commit({})", lua_string(text));
        let _ = self.eval_text(&script);
    }

    /// 释放所有已初始化组件：调用 Lua `component.fini(env)`，清空 env 表。
    pub fn fini_all_components(&self) {
        if let Err(error) = self.eval("return __xime_fini_all()") {
            eprintln!("lua fini error: {}", self.error_text(&error));
        }
    }

    /// Load a component module and call its optional `init(env)`.
    pub fn init_component(&self, module: &str) {
        let module = component_module(module);
        let script = format!("return __xime_init_component({})", lua_string(module));
        if let Err(error) = self.eval_text(&script) {
            eprintln!("lua init {} error: {}", module, self.error_text(&error));
        }
    }

    /// Run a `lua_segmentor` module; returns the accepted flag and segments.
    pub fn run_segmentor(&self, module: &str, input: &str) -> Option<SegmentationResult> {
        let module = component_module(module);
        let script = format!(
            "return __xime_run_segmentor({}, {})",
            lua_string(module),
            lua_string(input)
        );
        let encoded = self.eval_text(&script).ok()?;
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
            module, keycode, modifier, input, candidates, types, &blobs, selected,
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
            module, keycode, modifier, input, &texts, &types, &blobs, selected,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn run_processor_setup(
        &self,
        module: &str,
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
            "{setup}return __xime_run_processor({}, {}, {}, {})",
            lua_string(module),
            keycode,
            modifier,
            lua_string(input)
        );
        let text = match self.eval_text(&script) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("lua processor error: {}", self.error_text(&error));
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
        let module = component_module(module);
        // 直接调用，不每次拼 Lua 源码再编译。
        let function = self.vm.get_global("__xime_run_translator");
        if matches!(function, Value::Nil) {
            return None;
        }
        let args = [
            Value::Str(self.vm.intern_str(module)),
            Value::Str(self.vm.intern_str(input)),
            Value::Str(self.vm.intern_str(full_input)),
        ];
        let values = match self.vm.call_value(function, &args) {
            Ok(values) => values,
            Err(error) => {
                eprintln!("lua translator error: {}", self.error_text(&error));
                return None;
            }
        };
        let encoded = values.first().and_then(value_text).unwrap_or_default();
        Some(decode_candidates(&encoded))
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
        self.run_filter_blobs(module, &blobs, input_text)
    }

    /// 用 wire 编码的候选驱动 Lua 过滤器（非流式路径）。
    pub(crate) fn run_filter_blobs(
        &self,
        module: &str,
        blobs: &[String],
        input_text: &str,
    ) -> Result<Vec<LuaCandidate>, LuaError> {
        let module = component_module(module);
        let list = blobs
            .iter()
            .map(|blob| lua_string(blob))
            .collect::<Vec<_>>()
            .join(",");
        let script = format!(
            "return __xime_run_filter({}, {{{}}}, {})",
            lua_string(module),
            list,
            lua_string(input_text)
        );
        let encoded = self.eval_text(&script)?;
        Ok(decode_candidates(&encoded))
    }

    /// 开始一次流式过滤；返回 Lua 侧挂起协程的 id。
    pub(crate) fn filter_begin(&self, module: &str, input_text: &str) -> Result<i64, LuaError> {
        let module = component_module(module);
        let function = self.vm.get_global("__xime_filter_begin");
        if matches!(function, Value::Nil) {
            return Err(LuaError::nil());
        }
        let args = [
            Value::Str(self.vm.intern_str(module)),
            Value::Str(self.vm.intern_str(input_text)),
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
        let output = decode_candidates(&text(0));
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
            "" | "C" | "I" => FilterStep {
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
        let module = component_module(module);
        self.eval_text(&format!(
            "return __xime_has_tags_match({})",
            lua_string(module)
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
                format!("{{start={start},_end={end},tags=Set({{{tags}}})}}")
            })
            .collect::<Vec<_>>()
            .join(",");
        let result = self
            .eval_text(&format!(
                "return __xime_tags_match({}, {{{segments}}})",
                lua_string(module)
            ))
            .ok()?;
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
