//! 部署：把 YAML 方案编译成引擎产物，并按方案装配引擎。
//!
//! `switch_schema` 篇幅最长（装配 translators/filters），单独放在 `schema.rs`。

mod schema;
mod tasks;

use super::XimeApi;
use crate::config_patch::patched_preset;
use crate::*;

/// 编译产物格式版本。
///
/// 改动码表/棱柱的编译逻辑（词条取舍、权重、排序、编码展开）时**必须**加一，
/// 否则老用户的 `build/` 产物会一直被当成有效，候选和参考实现对不上。
pub const COMPILE_FORMAT: u32 = 5;

/// 记录 [`COMPILE_FORMAT`] 的文件名（放在 `build/` 下）。
pub const COMPILE_FORMAT_FILE: &str = ".libxime-format";

/// 现有产物是不是当前格式编出来的。
pub fn compile_format_matches(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("build").join(COMPILE_FORMAT_FILE))
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
        == Some(COMPILE_FORMAT)
}

/// 部署产物路径：`build/` 子目录优先（rime 的布局），退回数据目录本身。
pub(crate) fn artifact_path(dir: &Path, file: &str) -> std::path::PathBuf {
    storage::artifact_path(dir, file)
}

/// 读一份码表的音节表；扩展包要按它编译，音节 ID 才对得上主表 prism。
pub(crate) fn table_syllabary(table_path: &Path) -> Result<Vec<String>, std::io::Error> {
    let table = storage::Table::load(table_path)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    Ok((0..table.num_syllables())
        .map(|id| table.get_syllable_by_id(id as i32))
        .collect())
}

pub(crate) fn is_up_to_date(source: &Path, artifact: &Path) -> bool {
    let (Ok(source), Ok(artifact)) = (source.metadata(), artifact.metadata()) else {
        return false;
    };
    let (Ok(source), Ok(artifact)) = (source.modified(), artifact.modified()) else {
        return false;
    };
    artifact >= source
}

/// 产物是否与当前词典/方案校验和一致。
///
/// 只比 mtime 是不够的：同一词典被多个方案（不同 `speller/algebra`）复用时，
/// 先后编译的棱柱内容不同，后一个方案必须按 schema checksum 重编。
fn artifacts_up_to_date(
    table_path: &Path,
    prism_path: &Path,
    dict_checksum: u32,
    schema_checksum: u32,
) -> bool {
    let Ok(table) = storage::Table::load(table_path) else {
        return false;
    };
    if table.dict_file_checksum() != dict_checksum {
        return false;
    }
    let Ok(bytes) = std::fs::read(prism_path) else {
        return false;
    };
    let Ok(prism) = storage::prism::Prism::from_bytes(&bytes) else {
        return false;
    };
    prism.dict_file_checksum() == dict_checksum && prism.schema_file_checksum() == schema_checksum
}

pub(crate) fn apply_context_ops(
    context: &mut engine::context::Context,
    ops: Vec<(String, String, String)>,
) -> bool {
    let mut composition_changed = false;
    for (kind, arg1, arg2) in ops {
        match kind.as_str() {
            "option" => context.set_option(&arg1, arg2 == "1"),
            "property" => context.set_property(&arg1, &arg2),
            "clear_transient" => context.clear_transient_options(),
            "clear" => {
                context.clear();
                composition_changed = true;
            }
            "set_input" => {
                context.set_input(arg1);
                if let Ok(caret) = arg2.parse::<usize>() {
                    context.set_caret_pos(caret);
                }
                composition_changed = true;
            }
            "push_input" => {
                context.push_input(&arg1);
                composition_changed = true;
            }
            "pop_input" => {
                context.pop_input(arg1.parse::<usize>().unwrap_or(1));
                composition_changed = true;
            }
            "delete_input" => {
                context.delete_input(arg1.parse::<usize>().unwrap_or(1));
                composition_changed = true;
            }
            "highlight" => {
                context.highlight(arg1.parse::<usize>().unwrap_or(0));
            }
            "refresh_non_confirmed" => {
                context.refresh_non_confirmed_composition();
                composition_changed = true;
            }
            "process_key" => {
                let keycode = arg1.parse::<u32>().unwrap_or(0);
                let modifier = arg2.parse::<i32>().unwrap_or(0);
                context
                    .push_synthetic_key(engine::key_event::KeyEvent::new(keycode, modifier), None);
            }
            "segment_prompt" => {
                let (start, end) = arg1
                    .split_once(':')
                    .and_then(|(start, end)| Some((start.parse().ok()?, end.parse().ok()?)))
                    .unwrap_or((usize::MAX, usize::MAX));
                let segments = context.composition_mut().segments_mut();
                let position = segments
                    .iter()
                    .rposition(|segment| segment.start == start && segment.end == end)
                    .or_else(|| segments.len().checked_sub(1));
                if let Some(index) = position
                    && let Some(segment) = segments.get_mut(index)
                {
                    segment.prompt = arg2;
                }
            }
            "add_segment" => {
                let (start, end) = arg1
                    .split_once(':')
                    .and_then(|(start, end)| Some((start.parse().ok()?, end.parse().ok()?)))
                    .unwrap_or((0, 0));
                let current_start = context
                    .composition()
                    .segments()
                    .last()
                    .map_or(0, |segment| segment.end);
                if start == current_start {
                    let segments = context.composition_mut().segments_mut();
                    if let Some(last) = segments.last_mut()
                        && last.end == end
                    {
                        for tag in arg2.split(',').filter(|tag| !tag.is_empty()) {
                            last.tags.insert(tag.to_string());
                        }
                    } else {
                        let mut segment = engine::segmentation::Segment::new(start, end);
                        for tag in arg2.split(',').filter(|tag| !tag.is_empty()) {
                            segment.tags.insert(tag.to_string());
                        }
                        segments.push(segment);
                        composition_changed = true;
                    }
                }
            }
            _ => {}
        }
    }
    composition_changed
}

pub(crate) struct LuaPipelineProcessor {
    pub(crate) processor: plugin_lua::LuaProcessor,
}

impl engine::processor::Processor for LuaPipelineProcessor {
    fn process_key(
        &mut self,
        key: &engine::key_event::KeyEvent,
        context: &mut engine::context::Context,
        _config: &config::Config,
    ) -> engine::processor::ProcessResult {
        use engine::processor::ProcessResult;
        let input = context.input().to_string();
        self.processor.sync_context(context);
        let mut candidates = Vec::new();
        if let Some(menu) = context.menu_mut() {
            for index in 0..menu.candidate_count() {
                if let Some(candidate) = menu.get_candidate_at(index) {
                    candidates.push(candidate);
                }
            }
        }
        let selected = context.highlighted_index();
        let (status, new_input, commit) =
            self.processor
                .process(key.keycode(), key.modifier(), &input, &candidates, selected);
        let context_ops = self.processor.take_context_ops();
        let actions = self.processor.take_actions();
        let suppressed = !context_ops.is_empty() || !actions.is_empty();
        if suppressed {
            self.processor.suppress_notifiers(true);
        }
        apply_context_ops(context, context_ops);
        for (kind, value) in actions {
            match kind.as_str() {
                "select" => {
                    let index = value.parse::<usize>().unwrap_or(0);
                    context.select_menu_candidate(index);
                }
                "confirm" => {
                    context.select_menu_candidate(0);
                }
                "delete" => {
                    let index = value.parse::<usize>().unwrap_or(0);
                    if let Some(menu) = context.menu_mut() {
                        menu.remove_candidate(index);
                    }
                }
                "commit" if !input.is_empty() => {
                    context.request_commit(input.clone(), "raw");
                }
                "commit" => {}
                _ => {}
            }
        }
        if suppressed {
            self.processor.suppress_notifiers(false);
        }
        match status {
            0 => ProcessResult::Rejected,
            1 => {
                if let Some(text) = commit {
                    if let Some(new_input) = new_input {
                        context.request_commit_with_input(text, "phrase", new_input);
                    } else {
                        context.request_commit(text, "phrase");
                    }
                } else if let Some(new_input) = new_input {
                    context.set_input(&new_input);
                }
                ProcessResult::Accepted
            }
            _ => ProcessResult::Noop,
        }
    }
}

pub(crate) fn standard_engine() -> Engine {
    use std::sync::Arc;
    let mut engine = Engine::create();
    engine.register_processor(
        "ascii_composer",
        Arc::new(|| {
            Box::new(gears::AsciiComposer::default()) as Box<dyn engine::processor::Processor>
        }),
    );
    engine.register_processor(
        "speller",
        Arc::new(|| Box::new(gears::Speller) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "selector",
        Arc::new(|| Box::new(gears::Selector) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "navigator",
        Arc::new(|| Box::new(gears::Navigator::default()) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "punctuator",
        Arc::new(|| Box::new(gears::Punctuator) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "express_editor",
        Arc::new(|| {
            Box::new(gears::ExpressEditor::default()) as Box<dyn engine::processor::Processor>
        }),
    );
    for alias in ["fluid_editor", "fluency_editor"] {
        engine.register_processor(
            alias,
            Arc::new(|| {
                Box::new(gears::ExpressEditor::fluid()) as Box<dyn engine::processor::Processor>
            }),
        );
    }
    engine.register_processor(
        "recognizer",
        Arc::new(|| Box::new(gears::Recognizer) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "key_binder",
        Arc::new(|| Box::new(gears::KeyBinder::default()) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "shape",
        Arc::new(|| {
            Box::new(gears::shape::ShapeProcessor) as Box<dyn engine::processor::Processor>
        }),
    );
    engine.apply_schema();
    engine
}

impl XimeApi {
    /// 最小部署：扫描 userDataDir 下的 `*.schema.yaml`，写出 manifest 与部署标记。
    pub fn deploy(&self, user_data_dir: impl AsRef<Path>) -> std::io::Result<usize> {
        let dir = user_data_dir.as_ref();
        crate::settings::clear_config_caches();
        std::fs::create_dir_all(dir)?;
        let build_dir = dir.join("build");
        std::fs::create_dir_all(&build_dir)?;

        // 编译产物格式版本不一致时先清掉旧产物：引擎升级改了编译逻辑后，
        // 旧的 `*.table.bin` 用 mtime 判断「还在有效期内」，会一直不重建，
        // 表现为「某些编码的候选和参考实现不一致」。
        let format_file = build_dir.join(COMPILE_FORMAT_FILE);
        let current = std::fs::read_to_string(&format_file)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok());
        if current != Some(COMPILE_FORMAT) {
            if let Ok(entries) = std::fs::read_dir(&build_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.ends_with(".table.bin")
                        || name.ends_with(".prism.bin")
                        || name.ends_with(".reverse.bin")
                    {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
            let _ = std::fs::write(&format_file, format!("{COMPILE_FORMAT}\n"));
        }
        if let Some(default_yaml) = patched_preset(dir, "default") {
            std::fs::write(build_dir.join("default.yaml"), default_yaml)?;
        }
        let mut schemas = Vec::new();
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        let mut found: Vec<(String, std::path::PathBuf)> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if let Some(id) = name.strip_suffix(".schema.yaml") {
                    found.push((id.to_string(), entry.path()));
                }
            }
        }
        // 与参考实现一致：按 `default.yaml` 的 `schema_list` 顺序编译。
        // 共用同一词典的不同方案（`speller/algebra` 不同）会依次覆盖棱柱，
        // 最终产物必须是 schema_list 中最后那个方案编出来的。
        let schema_order: Vec<String> =
            match config::Config::load_from_file(build_dir.join("default.yaml")) {
                Ok(config) => config
                    .get_list("schema_list")
                    .map(|list| {
                        list.iter()
                            .filter_map(|item| {
                                item.as_map()
                                    .and_then(|map| map.get("schema"))
                                    .and_then(|value| value.as_value())
                                    .map(config::ConfigValue::to_string_value)
                                    .filter(|value| !value.is_empty())
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                Err(_) => Vec::new(),
            };
        found.sort_by(|(a, _), (b, _)| {
            let rank = |id: &str| {
                schema_order
                    .iter()
                    .position(|known| known == id)
                    .unwrap_or(usize::MAX)
            };
            rank(a).cmp(&rank(b)).then_with(|| a.cmp(b))
        });
        for (id, path) in found {
            schemas.push(id.clone());
            if let Ok(config) = Self::load_schema_config(&path) {
                for section in ["engine/filters", "engine/translators"] {
                    if let Some(list) = config.get_list(section) {
                        for item in list.iter() {
                            if let Some(name) = item.as_value().and_then(|value| value.as_str())
                                && name.contains("lua_")
                            {
                                warnings.push(format!("{id}: {section}: {name}"));
                            }
                        }
                    }
                }
            }
            let build_schema = build_dir.join(format!("{id}.schema.yaml"));
            if let Ok(config) = Self::load_schema_config(&path)
                && let Ok(text) = config.to_yaml_string()
            {
                let _ = std::fs::write(&build_schema, text);
            }
            if let Err(error) = self.deploy_schema_with_checksum(path.as_path(), dir, &build_schema)
            {
                errors.push(format!("{id}: {error}"));
            }
        }
        schemas.sort();
        // deploy 把编译产物放在 build/；同步复制一份，保持目录布局兼容。
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if [
                    ".table.bin",
                    ".prism.bin",
                    ".reverse.bin",
                    ".gram",
                    ".predict.db",
                ]
                .iter()
                .any(|suffix| name.ends_with(suffix))
                {
                    let _ = std::fs::copy(entry.path(), build_dir.join(name));
                }
            }
        }
        std::fs::write(dir.join("xime_deploy_manifest.txt"), schemas.join("\n"))?;
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if let Some(id) = name.strip_suffix(".table.bin")
                    && let Ok(table) = storage::table::Table::load(entry.path())
                    && table.num_entries() == 0
                {
                    warnings.push(format!("{id}: table 为空，自动注音可能缺少单字表"));
                }
            }
        }
        if !errors.is_empty() {
            std::fs::write(dir.join("xime_deploy_errors.txt"), errors.join("\n"))?;
        }
        if !warnings.is_empty() {
            std::fs::write(dir.join("xime_deploy_warnings.txt"), warnings.join("\n"))?;
        }
        // 产物已全部重写，清掉部署期间可能残留的共享缓存。
        dict::dictionary::clear_shared_caches();
        Ok(schemas.len())
    }

    /// 编译 schema 声明的词典：读取 `translator/dictionary`，在 data_dir 中查找
    /// `<name>.dict.yaml` 并生成 table/prism。返回是否编译。
    pub fn deploy_schema(
        &self,
        schema_path: impl AsRef<Path>,
        data_dir: impl AsRef<Path>,
    ) -> std::io::Result<bool> {
        let schema_path = schema_path.as_ref();
        self.deploy_schema_with_checksum(schema_path, data_dir.as_ref(), schema_path)
    }

    /// `checksum_source` 是 `DictCompiler::Compile(schema_file)` 实际读取的
    /// 文件；deploy 时用 `build/<id>.schema.yaml`，单独调用时用源 schema。
    pub(crate) fn deploy_schema_with_checksum(
        &self,
        schema_path: &Path,
        data_dir: &Path,
        checksum_source: &Path,
    ) -> std::io::Result<bool> {
        crate::settings::clear_config_caches();
        let config = Self::load_schema_config(schema_path)?;
        let mut dictionaries = Vec::new();
        if let Some(dictionary) = config.get_string("translator/dictionary") {
            dictionaries.push(dictionary);
        }
        if let Some(dependencies) = config.get_list("schema/dependencies") {
            for item in dependencies.iter() {
                if let Some(name) = item.as_value().and_then(|value| value.as_str())
                    && !dictionaries.iter().any(|existing| existing == name)
                {
                    dictionaries.push(name.to_string());
                }
            }
        }
        let shared_dir = self.shared_data_path();
        let source_dir = schema_path.parent().unwrap_or(data_dir);
        let find_resource = |file_name: &str| {
            [data_dir, shared_dir.as_path(), source_dir]
                .into_iter()
                .map(|dir| dir.join(file_name))
                .find(|path| path.is_file())
        };
        let dict_paths: Vec<std::path::PathBuf> = dictionaries
            .iter()
            .filter_map(|name| find_resource(&format!("{name}.dict.yaml")))
            .collect();
        let char_codes = collect_char_codes(&dict_paths)?;
        let user_dir = self
            .data_dir
            .clone()
            .unwrap_or_else(|| data_dir.to_path_buf());
        let vocabulary_dirs = vec![user_dir, shared_dir.clone()];
        let mut compiled = false;
        for dictionary in dictionaries {
            let dict_yaml = find_resource(&format!("{dictionary}.dict.yaml"));
            // 已编译产物可能在 `build/` 里，先看现成的再决定是否重编。
            let built_table = artifact_path(data_dir, &format!("{dictionary}.table.bin"));
            let built_prism = artifact_path(data_dir, &format!("{dictionary}.prism.bin"));
            let table = data_dir.join(format!("{dictionary}.table.bin"));
            let prism = data_dir.join(format!("{dictionary}.prism.bin"));
            let Some(dict_yaml) = dict_yaml else {
                if built_table.is_file() && built_prism.is_file() {
                    compiled = true;
                    continue;
                }
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("missing dictionary: {dictionary}.dict.yaml"),
                ));
            };
            // 依赖词典（`schema/dependencies`，例如五笔方案依赖拼音）必须用它
            // **自己的** schema 来编棱柱：棱柱的拼写规则来自 `speller/algebra`，
            // 用宿主方案的规则编出来，`wq`→`完全`（拼音首字母缩写）这类匹配就没了。
            // 参考实现的棱柱按词典名落地，谁编都只按该词典对应的方案。
            let own_schema = find_resource(&format!("{dictionary}.schema.yaml"))
                .unwrap_or_else(|| data_dir.join(format!("{dictionary}.schema.yaml")));
            let dict_config = if own_schema.is_file() && own_schema != schema_path {
                Self::load_schema_config(&own_schema).unwrap_or_else(|_| config.clone())
            } else {
                config.clone()
            };
            let dict_checksum_source = if own_schema.is_file() && own_schema != schema_path {
                own_schema.as_path()
            } else {
                checksum_source
            };
            let dict_checksum = dict::dictionary::expected_dict_checksum_in(
                std::slice::from_ref(&dict_yaml),
                &vocabulary_dirs,
            );
            let schema_checksum =
                dict::dictionary::checksum_file(dict_checksum_source).unwrap_or(0);
            // 按 checksum 判断是否需要重编。
            // 之前只比 mtime，共用同一词典的后续方案会被误判为「已最新」而
            // 跳过重编，棱柱里带着上一个方案的拼写规则（如缺少缩写拼写）。
            let default_custom = data_dir.join("default.custom.yaml");
            if artifacts_up_to_date(&built_table, &built_prism, dict_checksum, schema_checksum)
                && (!default_custom.is_file() || is_up_to_date(&default_custom, &built_prism))
            {
                compiled = true;
                continue;
            }
            DictCompiler::compile_with_schema_checksum_in(
                &[dict_yaml.as_path()],
                &table,
                &prism,
                &char_codes,
                Some(&dict_config),
                schema_checksum,
                &vocabulary_dirs,
            )?;
            compiled = true;
            // 逆查表构建走 `Dictionary::open`，会读取进程级共享棱柱缓存；
            // 先清一次，避免拿到上一个方案的旧棱柱。
            dict::dictionary::clear_shared_caches();
            let _ = self.compile_reverse_dictionary(&dictionary, data_dir);
        }
        // 词典扩展包：沿用主码表的音节表，只产出 `<pack>.table.bin`。
        if let Some(primary) = config.get_string("translator/dictionary") {
            let pack_names: Vec<String> = config
                .get_list("translator/packs")
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                        .collect()
                })
                .unwrap_or_default();
            if !pack_names.is_empty() {
                let primary_table = artifact_path(data_dir, &format!("{primary}.table.bin"));
                match table_syllabary(&primary_table) {
                    Ok(syllabary) => {
                        for pack in pack_names {
                            let pack_yaml = data_dir.join(format!("{pack}.dict.yaml"));
                            let pack_table = data_dir.join(format!("{pack}.table.bin"));
                            if !pack_yaml.is_file() || is_up_to_date(&pack_yaml, &pack_table) {
                                continue;
                            }
                            if let Err(error) = DictCompiler::compile_pack(
                                &[pack_yaml.as_path()],
                                &pack_table,
                                &syllabary,
                            ) {
                                eprintln!("[deploy] {pack}: 扩展包编译失败 {error}");
                            } else {
                                compiled = true;
                            }
                        }
                    }
                    Err(error) => eprintln!("[deploy] 扩展包跳过：{error}"),
                }
            }
        }
        Ok(compiled)
    }

    /// 由已编译 table/prism 生成 `<name>.reverse.bin`。
    pub fn compile_reverse_dictionary(
        &self,
        name: &str,
        data_dir: impl AsRef<Path>,
    ) -> std::io::Result<bool> {
        let data_dir = data_dir.as_ref();
        let table_path = artifact_path(data_dir, &format!("{name}.table.bin"));
        let prism_path = artifact_path(data_dir, &format!("{name}.prism.bin"));
        if !table_path.is_file() || !prism_path.is_file() {
            return Ok(false);
        }
        let reverse_path = data_dir.join(format!("{name}.reverse.bin"));
        if is_up_to_date(&table_path, &reverse_path) {
            return Ok(true);
        }
        let dictionary = dict::dictionary::Dictionary::open(&table_path, &prism_path)?;
        let syllabary: Vec<String> = (0..dictionary.table().num_syllables())
            .map(|id| dictionary.table().get_syllable_by_id(id as i32))
            .collect();
        let dict_yaml = data_dir.join(format!("{name}.dict.yaml"));
        let id_by_syllable: BTreeMap<&str, i32> = syllabary
            .iter()
            .enumerate()
            .map(|(index, syllable)| (syllable.as_str(), index as i32))
            .collect();
        let mut entries = Vec::new();
        if dict_yaml.is_file() {
            for entry in dict::dictionary::collect_source_entries(&[&dict_yaml])? {
                let code: Vec<i32> = entry
                    .code
                    .iter()
                    .filter_map(|syllable| id_by_syllable.get(syllable.as_str()).copied())
                    .collect();
                if !code.is_empty() && code.len() == entry.code.len() {
                    entries.push(storage::reverse::ReverseCodeEntry::new(
                        entry.text,
                        code,
                        entry.weight,
                    ));
                }
            }
        }
        if entries.is_empty() {
            // 没有源词典时退回单音节表查询（预编译词典场景）。
            for id in 0..dictionary.table().num_syllables() {
                let mut accessor = dictionary.table().query_words(id as i32);
                while let Some(entry) = accessor.entry() {
                    let text = dictionary.table().get_entry_text(entry);
                    entries.push(storage::reverse::ReverseCodeEntry::new(
                        text,
                        vec![id as i32],
                        0.0,
                    ));
                    if !accessor.next() {
                        break;
                    }
                }
            }
        }
        let stems: BTreeMap<String, BTreeSet<String>> = if dict_yaml.is_file() {
            dict::dictionary::collect_stems(&[&dict_yaml])?
        } else {
            BTreeMap::new()
        };
        let dict_checksum = dictionary.table().dict_file_checksum();
        let reverse =
            storage::reverse::ReverseDb::build_codes(&syllabary, &entries, &stems, dict_checksum)
                .map_err(|error| std::io::Error::other(error.to_string()))?;
        reverse
            .save(data_dir.join(format!("{name}.reverse.bin")))
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        Ok(true)
    }
}
