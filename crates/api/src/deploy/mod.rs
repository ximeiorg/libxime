//! 部署：把 YAML 方案编译成引擎产物，并按方案装配引擎。
//!
//! `switch_schema` 篇幅最长（装配 translators/filters），单独放在 `schema.rs`。

mod schema;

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
        let mut candidates = Vec::new();
        let mut types = Vec::new();
        if let Some(menu) = context.menu_mut() {
            for index in 0..menu.candidate_count() {
                if let Some(candidate) = menu.get_candidate_at(index) {
                    candidates.push(candidate.text().to_string());
                    types.push(candidate.candidate_type().to_string());
                }
            }
        }
        let (status, new_input, commit) = self.processor.process(
            key.keycode(),
            key.modifier(),
            &input,
            &candidates,
            &types,
            0,
        );
        for (kind, value) in self.processor.take_actions() {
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
        Arc::new(|| Box::new(gears::Navigator) as Box<dyn engine::processor::Processor>),
    );
    engine.register_processor(
        "punctuator",
        Arc::new(|| {
            Box::new(gears::Punctuator::default()) as Box<dyn engine::processor::Processor>
        }),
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
        Arc::new(|| Box::new(gears::KeyBinder) as Box<dyn engine::processor::Processor>),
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
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if let Some(id) = name.strip_suffix(".schema.yaml") {
                    schemas.push(id.to_string());
                    if let Ok(config) = Self::load_schema_config(&entry.path()) {
                        for section in ["engine/filters", "engine/translators"] {
                            if let Some(list) = config.get_list(section) {
                                for item in list.iter() {
                                    if let Some(name) =
                                        item.as_value().and_then(|value| value.as_str())
                                        && name.contains("lua_")
                                    {
                                        warnings.push(format!("{id}: {section}: {name}"));
                                    }
                                }
                            }
                        }
                    }
                    let build_schema = build_dir.join(format!("{id}.schema.yaml"));
                    if let Ok(config) = Self::load_schema_config(&entry.path())
                        && let Ok(text) = config.to_yaml_string()
                    {
                        let _ = std::fs::write(&build_schema, text);
                    }
                    if let Err(error) =
                        self.deploy_schema_with_checksum(entry.path().as_path(), dir, &build_schema)
                    {
                        errors.push(format!("{id}: {error}"));
                    }
                }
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
        std::fs::write(dir.join(".xime_deployed"), b"deployed")?;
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
        let dict_paths: Vec<std::path::PathBuf> = dictionaries
            .iter()
            .map(|name| data_dir.join(format!("{name}.dict.yaml")))
            .filter(|path| path.is_file())
            .collect();
        let char_codes = collect_char_codes(&dict_paths)?;
        let mut compiled = false;
        for dictionary in dictionaries {
            let dict_yaml = data_dir.join(format!("{dictionary}.dict.yaml"));
            // 已编译产物可能在 `build/` 里，先看现成的再决定是否重编。
            let built_table = artifact_path(data_dir, &format!("{dictionary}.table.bin"));
            let built_prism = artifact_path(data_dir, &format!("{dictionary}.prism.bin"));
            let table = data_dir.join(format!("{dictionary}.table.bin"));
            let prism = data_dir.join(format!("{dictionary}.prism.bin"));
            if !dict_yaml.is_file() {
                if built_table.is_file() && built_prism.is_file() {
                    compiled = true;
                    continue;
                }
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("missing dictionary: {dictionary}.dict.yaml"),
                ));
            }
            // prism 还依赖 schema 的 `speller/algebra`，schema 更新后必须重建。
            let default_custom = data_dir.join("default.custom.yaml");
            if is_up_to_date(&dict_yaml, &built_table)
                && is_up_to_date(&dict_yaml, &built_prism)
                && is_up_to_date(schema_path, &built_prism)
                && (!default_custom.is_file() || is_up_to_date(&default_custom, &built_prism))
            {
                compiled = true;
                continue;
            }
            // 依赖词典（`schema/dependencies`，例如五笔方案依赖拼音）必须用它
            // **自己的** schema 来编棱柱：棱柱的拼写规则来自 `speller/algebra`，
            // 用宿主方案的规则编出来，`wq`→`完全`（拼音首字母缩写）这类匹配就没了。
            // 参考实现的棱柱按词典名落地，谁编都只按该词典对应的方案。
            let own_schema = data_dir.join(format!("{dictionary}.schema.yaml"));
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
            let schema_checksum =
                dict::dictionary::checksum_file(dict_checksum_source).unwrap_or(0);
            DictCompiler::compile_with_schema_checksum(
                &[dict_yaml],
                &table,
                &prism,
                &char_codes,
                Some(&dict_config),
                schema_checksum,
            )?;
            compiled = true;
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
