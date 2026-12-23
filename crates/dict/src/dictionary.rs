//! 词典查询与编译。
//!
//! `DictCompiler` 把 `.dict.yaml` 编译为 `Table` + `Prism`；`Dictionary`
//! 从这两个镜像做 exact / predictive / syllable-graph 查询。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use algo::algebra::{Projection, Script};
use algo::encoder::{RawCode, TableEncoder};
use common::crc32::Crc32;
use config::Config;
use engine::syllable::SyllableGraph;
use storage::prism::{Prism, PrismBuilder, SpellingSpec};
use storage::table::{ShortEntry, Table, Vocabulary};

use crate::user_dictionary::DictEntry;

/// `log(1e8)`； 用它将 Table 的 log 权重还原为表层权重。
pub const LOG_WEIGHT_OFFSET: f64 = 18.420_680_743_952_367;

/// 保持一致的文件 checksum（boost `crc_32_type(0)`）。
pub fn checksum_file(path: &Path) -> std::io::Result<u32> {
    common::crc32::checksum_file(path)
}

/// Table 存储的是 `log(weight)`；权重为 0 时使用 `log(DBL_EPSILON)`，
/// 与 的 `log(entry.weight > 0 ? entry.weight : DBL_EPSILON)`
/// 完全一致。
pub fn to_log_weight(weight: f64) -> f64 {
    if weight > 0.0 {
        weight.ln()
    } else {
        f64::EPSILON.ln()
    }
}

struct CompilerSettings {
    use_preset_vocabulary: bool,
    encoder: Option<TableEncoder>,
    min_phrase_weight: f64,
    max_phrase_length: usize,
}

/// 词典正文是 TSV（含 tab），不能直接当 YAML 解析；只取 `...` 之前的头部。
fn dict_header_config(path: &Path) -> Option<Config> {
    let text = std::fs::read_to_string(path).ok()?;
    let header: Vec<&str> = text
        .lines()
        .take_while(|line| line.trim() != "...")
        .collect();
    let header = header.join("\n");
    Config::from_yaml_str(&header).ok()
}

/// 读取词典 yaml 头部的 `encoder` 规则（对应 C++ `UnityTableEncoder::Load`
/// 从 `reverse.bin` 的 dict settings 恢复规则编码器）。部署期词典 yaml 与
/// 产物同目录，缺失或无规则时返回 None。
pub fn load_encoder(dict_file: &Path) -> Option<TableEncoder> {
    let config = dict_header_config(dict_file)?;
    let mut encoder = TableEncoder::new();
    encoder.load_settings(&config).then_some(encoder)
}

fn load_compiler_settings(dict_files: &[impl AsRef<Path>]) -> CompilerSettings {
    let mut settings = CompilerSettings {
        use_preset_vocabulary: false,
        encoder: None,
        min_phrase_weight: 0.0,
        max_phrase_length: 0,
    };
    for file in dict_files {
        let Some(config) = dict_header_config(file.as_ref()) else {
            continue;
        };
        if config.get_bool("use_preset_vocabulary") == Some(true) {
            settings.use_preset_vocabulary = true;
        }
        if let Some(weight) = config.get_double("min_phrase_weight") {
            settings.min_phrase_weight = settings.min_phrase_weight.max(weight);
        }
        if let Some(length) = config.get_int("max_phrase_length")
            && length > 0
        {
            settings.max_phrase_length = settings.max_phrase_length.max(length as usize);
        }
        let mut encoder = TableEncoder::new();
        if encoder.load_settings(&config) {
            settings.encoder = Some(encoder);
        }
    }
    settings
}

/// 读取 `essay.txt` 形式的预设词表，`word<tab>weight`。
fn load_preset_words(dict_files: &[impl AsRef<Path>]) -> Vec<(String, f64)> {
    let Some(dir) = dict_files
        .first()
        .and_then(|file| file.as_ref().parent())
        .map(Path::to_path_buf)
    else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(dir.join("essay.txt")) else {
        return Vec::new();
    };
    let mut words = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut columns = line.split('\t');
        let Some(word) = columns.next() else {
            continue;
        };
        let weight = columns
            .next()
            .and_then(|value| value.trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        if !word.is_empty() {
            words.push((word.to_string(), weight));
        }
    }
    words
}

#[derive(Clone, Debug)]
struct RawEntry {
    text: String,
    code: Vec<String>,
    weight: f64,
}

pub struct DictCompiler;

impl DictCompiler {
    pub fn compile(
        dict_files: &[impl AsRef<Path>],
        table_path: &Path,
        prism_path: &Path,
    ) -> Result<(), std::io::Error> {
        Self::compile_impl(
            dict_files,
            table_path,
            Some(prism_path),
            None,
            None,
            0,
            None,
        )
    }

    /// 编译时对无 `code` 列的条目按单字表自动注音。
    pub fn compile_with_encoder(
        dict_files: &[impl AsRef<Path>],
        table_path: &Path,
        prism_path: &Path,
        char_codes: &BTreeMap<String, Vec<Vec<String>>>,
    ) -> Result<(), std::io::Error> {
        Self::compile_impl(
            dict_files,
            table_path,
            Some(prism_path),
            Some(char_codes),
            None,
            0,
            None,
        )
    }

    /// 带 schema 配置编译：`speller/algebra` 会写入 prism 的拼写映射，
    /// 保持一致。
    pub fn compile_with_schema(
        dict_files: &[impl AsRef<Path>],
        table_path: &Path,
        prism_path: &Path,
        char_codes: &BTreeMap<String, Vec<Vec<String>>>,
        schema: Option<&Config>,
    ) -> Result<(), std::io::Error> {
        Self::compile_impl(
            dict_files,
            table_path,
            Some(prism_path),
            Some(char_codes),
            schema,
            0,
            None,
        )
    }

    /// 带 schema checksum 的编译入口；用 schema 文件 CRC 判断 prism 是否过期。
    pub fn compile_with_schema_checksum(
        dict_files: &[impl AsRef<Path>],
        table_path: &Path,
        prism_path: &Path,
        char_codes: &BTreeMap<String, Vec<Vec<String>>>,
        schema: Option<&Config>,
        schema_checksum: u32,
    ) -> Result<(), std::io::Error> {
        Self::compile_impl(
            dict_files,
            table_path,
            Some(prism_path),
            Some(char_codes),
            schema,
            schema_checksum,
            None,
        )
    }

    /// 以既有音节表编译扩展包：只产出 `.table.bin`，音节 ID 跟主码表对齐。
    ///
    /// 查询时用主码表的 prism，所以扩展包不重建 prism；音节不在主表里的词条
    /// 会被丢弃（否则音节 ID 对不上，查出来是错的）。
    pub fn compile_pack(
        dict_files: &[impl AsRef<Path>],
        table_path: &Path,
        syllabary: &[String],
    ) -> Result<(), std::io::Error> {
        Self::compile_impl(dict_files, table_path, None, None, None, 0, Some(syllabary))
    }

    fn compile_impl(
        dict_files: &[impl AsRef<Path>],
        table_path: &Path,
        prism_path: Option<&Path>,
        char_codes: Option<&BTreeMap<String, Vec<Vec<String>>>>,
        schema: Option<&Config>,
        schema_checksum: u32,
        fixed_syllabary: Option<&[String]>,
    ) -> Result<(), std::io::Error> {
        let mut entries = Vec::new();
        let mut visited = BTreeSet::new();
        for file in dict_files {
            collect_dict_file(file.as_ref(), &mut entries, &mut visited, None)?;
        }
        let settings = load_compiler_settings(dict_files);
        let dict_checksum = compute_dict_file_checksum(dict_files, &settings);
        // `EntryCollector::CreateEntryImpl`：同 text+code 只保留最先出现
        // 的一条（import_tables 上面的词典优先）。
        // 只对单音节码去重；多音节重复词条保留（按权重参与候选/造句）。
        let mut seen_entries = BTreeSet::new();
        entries.retain(|entry| {
            entry.code.len() != 1 || seen_entries.insert((entry.text.clone(), entry.code.join(" ")))
        });
        if let Some(char_codes) = char_codes {
            let mut encoded_entries = Vec::with_capacity(entries.len());
            for entry in entries.drain(..) {
                if !entry.code.is_empty() {
                    encoded_entries.push(entry);
                    continue;
                }
                for code in encode_phrase(&entry.text, char_codes, 32) {
                    encoded_entries.push(RawEntry {
                        text: entry.text.clone(),
                        code,
                        weight: entry.weight,
                    });
                }
            }
            entries = encoded_entries;
        }
        // 表形码/五笔的 `encoder/rules`：对自动注音得到的多字词重新取码。
        if let Some(encoder) = &settings.encoder {
            for entry in &mut entries {
                if entry.code.len() <= 1 {
                    continue;
                }
                let mut encoded = String::new();
                if encoder.encode(&RawCode(entry.code.clone()), &mut encoded) && !encoded.is_empty()
                {
                    entry.code = vec![encoded];
                }
            }
        }
        if settings.use_preset_vocabulary {
            let mut seen: BTreeSet<String> = entries
                .iter()
                .map(|entry| format!("{}\t{}", entry.text, entry.code.join(" ")))
                .collect();
            for (word, weight) in load_preset_words(dict_files) {
                if weight < settings.min_phrase_weight {
                    continue;
                }
                if settings.max_phrase_length > 0
                    && word.chars().count() > settings.max_phrase_length
                {
                    continue;
                }
                let mut codes = entry_codes(&word, char_codes, settings.encoder.as_ref());
                for code in codes.drain(..) {
                    let key = format!("{}\t{}", word, code.join(" "));
                    if seen.insert(key) {
                        entries.push(RawEntry {
                            text: word.clone(),
                            code,
                            weight,
                        });
                    }
                }
            }
        }
        if settings.max_phrase_length > 0 || settings.min_phrase_weight > 0.0 {
            entries.retain(|entry| {
                entry.weight >= settings.min_phrase_weight
                    && (settings.max_phrase_length == 0
                        || entry.text.chars().count() <= settings.max_phrase_length)
            });
        }
        // 编码/预设词可能再次产生重复的 text+code；`Finish()` 会再查一遍。
        let mut seen_encoded = BTreeSet::new();
        entries.retain(|entry| {
            entry.code.len() != 1 || seen_encoded.insert((entry.text.clone(), entry.code.join(" ")))
        });
        // `SortCompactEntries`：`sort: original` 保持词典原始顺序。
        if dict_sort_order(dict_files) != "original" {
            entries.sort_by(|a, b| {
                b.weight
                    .partial_cmp(&a.weight)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }

        let syllabary: Vec<String> = match fixed_syllabary {
            Some(fixed) => fixed.to_vec(),
            None => {
                let mut syllables: BTreeSet<String> = BTreeSet::new();
                for entry in &entries {
                    for syllable in &entry.code {
                        syllables.insert(syllable.clone());
                    }
                }
                syllables.into_iter().filter(|s| !s.is_empty()).collect()
            }
        };
        let ids: BTreeMap<&str, i32> = syllabary
            .iter()
            .enumerate()
            .map(|(index, syllable)| (syllable.as_str(), index as i32))
            .collect();

        let mut vocabulary = Vocabulary::default();
        for entry in &entries {
            let code: Vec<i32> = entry
                .code
                .iter()
                .filter_map(|syllable| ids.get(syllable.as_str()).copied())
                .collect();
            // 固定音节表（扩展包）时，编码必须完整命中，否则整条丢弃。
            if code.is_empty() || code.len() != entry.code.len() {
                continue;
            }
            add_entry(
                &mut vocabulary,
                &code,
                &code,
                &entry.text,
                to_log_weight(entry.weight),
                0,
            );
        }
        let table = Table::build(&syllabary, &vocabulary, entries.len() as u32, dict_checksum)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        table
            .save(table_path)
            .map_err(|error| std::io::Error::other(error.to_string()))?;

        if let Some(prism_path) = prism_path {
            let prism = build_prism(&syllabary, &ids, schema, dict_checksum, schema_checksum);
            std::fs::write(prism_path, prism)?;
        }
        Ok(())
    }
}

/// 把 3 音节索引码之后的
/// `extra_code` 沿音节图继续匹配，返回 `(匹配深度, 真实 end_pos)`。
fn match_extra_code(
    extra_code: &[i32],
    depth: usize,
    graph: &SyllableGraph,
    current_pos: usize,
    predict_word: bool,
) -> Option<(usize, usize)> {
    if depth >= extra_code.len() {
        return Some((depth, current_pos));
    }
    if current_pos >= graph.interpreted_length {
        return predict_word.then_some((depth, graph.interpreted_length));
    }
    let index = graph.indices.get(&current_pos)?;
    let spellings = index.get(&extra_code[depth])?;
    let mut best: Option<(usize, usize)> = None;
    for props in spellings {
        if let Some(found) =
            match_extra_code(extra_code, depth + 1, graph, props.end_pos, predict_word)
            && best.is_none_or(|(_, end_pos)| found.1 > end_pos)
        {
            best = Some(found);
        }
    }
    best
}

/// 与编译产物中记录的 `dict_file_checksum` 相同的校验和（供部署判定是否重编）。
pub fn expected_dict_checksum(dict_files: &[impl AsRef<Path>]) -> u32 {
    let settings = load_compiler_settings(dict_files);
    compute_dict_file_checksum(dict_files, &settings)
}

/// `compute_dict_file_checksum`：主词典 + `import_tables` + 预设词表。
fn compute_dict_file_checksum(dict_files: &[impl AsRef<Path>], settings: &CompilerSettings) -> u32 {
    let mut checksum = Crc32::new(0);
    for file in dict_files {
        let path = file.as_ref();
        let _ = checksum.process_file(path);
        let Some(config) = dict_header_config(path) else {
            continue;
        };
        let Some(imports) = config.get_list("import_tables") else {
            continue;
        };
        let parent = path.parent().unwrap_or_else(|| Path::new(""));
        for item in imports.iter() {
            if let Some(name) = item.as_value().and_then(|value| value.as_str()) {
                let _ = checksum.process_file(&parent.join(format!("{name}.dict.yaml")));
            }
        }
    }
    if settings.use_preset_vocabulary
        && let Some(dir) = dict_files.first().and_then(|file| file.as_ref().parent())
    {
        let _ = checksum.process_file(&dir.join("essay.txt"));
    }
    checksum.checksum()
}

fn add_entry(
    vocabulary: &mut Vocabulary,
    full_code: &[i32],
    code: &[i32],
    text: &str,
    weight: f64,
    depth: usize,
) {
    let page = vocabulary.pages.entry(code[0]).or_default();
    if code.len() == 1 {
        page.entries.push(ShortEntry {
            text: text.to_string(),
            code: Vec::new(),
            weight,
        });
        return;
    }
    if depth < 2 {
        let next = page.next_level.get_or_insert_with(Vocabulary::default);
        add_entry(next, full_code, &code[1..], text, weight, depth + 1);
    } else {
        let tail = page.next_level.get_or_insert_with(Vocabulary::default);
        let tail_page = tail.pages.entry(-1).or_default();
        // `Table::BuildTailIndex` 按完整码切出 `[3..]` 作为 extra_code；
        // 这里必须保存完整码，而不是递归到第 3 层时的剩余码。
        tail_page.entries.push(ShortEntry {
            text: text.to_string(),
            code: full_code.to_vec(),
            weight,
        });
    }
}

/// 编译期源词条（保留完整音节序列），供 reverse.bin 等下游使用。
#[derive(Clone, Debug)]
pub struct SourceEntry {
    pub text: String,
    pub code: Vec<String>,
    pub weight: f64,
}

/// 读取主词典与 `import_tables` 的全部源词条。
pub fn collect_source_entries(
    dict_files: &[impl AsRef<Path>],
) -> Result<Vec<SourceEntry>, std::io::Error> {
    let mut raw = Vec::new();
    let mut visited = BTreeSet::new();
    for file in dict_files {
        collect_dict_file(file.as_ref(), &mut raw, &mut visited, None)?;
    }
    Ok(raw
        .into_iter()
        .map(|entry| SourceEntry {
            text: entry.text,
            code: entry.code,
            weight: entry.weight,
        })
        .collect())
}

/// 收集词典中显式声明的 stem（`stem` 列）。
pub fn collect_stems(
    dict_files: &[impl AsRef<Path>],
) -> Result<BTreeMap<String, BTreeSet<String>>, std::io::Error> {
    let mut entries = Vec::new();
    let mut visited = BTreeSet::new();
    let mut stems = BTreeMap::new();
    for file in dict_files {
        collect_dict_file(file.as_ref(), &mut entries, &mut visited, Some(&mut stems))?;
    }
    Ok(stems)
}

fn encode_phrase(
    text: &str,
    char_codes: &BTreeMap<String, Vec<Vec<String>>>,
    limit: usize,
) -> Vec<Vec<String>> {
    let mut result = Vec::new();
    let mut stack = vec![(text.to_string(), Vec::new())];
    while let Some((ch, prefix)) = stack.pop() {
        if result.len() >= limit {
            break;
        }
        let mut chars = ch.chars();
        let Some(first) = chars.next() else {
            return Vec::new();
        };
        let rest = chars.as_str().to_string();
        let Some(options) = char_codes.get(&first.to_string()) else {
            return Vec::new();
        };
        for option in options {
            let mut code = prefix.clone();
            code.extend(option.iter().cloned());
            if rest.is_empty() {
                result.push(code);
                if result.len() >= limit {
                    break;
                }
            } else {
                stack.push((rest.clone(), code));
            }
        }
    }
    result
}

/// 从含 `code` 的单字条目收集自动注音表（保留多音）。
pub fn collect_char_codes(
    dict_files: &[impl AsRef<Path>],
) -> Result<BTreeMap<String, Vec<Vec<String>>>, std::io::Error> {
    let mut entries = Vec::new();
    let mut visited = BTreeSet::new();
    for file in dict_files {
        collect_dict_file(file.as_ref(), &mut entries, &mut visited, None)?;
    }
    let mut weighted: BTreeMap<String, Vec<(Vec<String>, f64)>> = BTreeMap::new();
    for entry in entries {
        if entry.text.chars().count() == 1 && !entry.code.is_empty() {
            let options = weighted.entry(entry.text).or_default();
            if !options.iter().any(|(code, _)| code == &entry.code) {
                options.push((entry.code, entry.weight));
            }
        }
    }
    let mut codes = BTreeMap::new();
    for (text, mut options) in weighted {
        let max = options
            .iter()
            .map(|(_, weight)| *weight)
            .fold(0.0f64, f64::max);
        if max > 0.0 {
            options.retain(|(_, weight)| *weight * 20.0 >= max);
        }
        codes.insert(text, options.into_iter().map(|(code, _)| code).collect());
    }
    Ok(codes)
}

/// 读取词典头部的 `sort:` 设置；缺省为 `by_weight`。
fn dict_sort_order(dict_files: &[impl AsRef<Path>]) -> String {
    for file in dict_files {
        let Ok(text) = std::fs::read_to_string(file.as_ref()) else {
            continue;
        };
        for line in text.lines() {
            let line = line.trim();
            if line == "..." {
                break;
            }
            if let Some(value) = line.strip_prefix("sort:") {
                let value = value.split('#').next().unwrap_or("").trim();
                if !value.is_empty() {
                    return value.to_string();
                }
            }
        }
    }
    "by_weight".to_string()
}

/// 按 `DictCompiler::BuildPrism` 应用 `speller/algebra` 并生成 prism。
fn build_prism(
    syllabary: &[String],
    ids: &BTreeMap<&str, i32>,
    schema: Option<&Config>,
    dict_checksum: u32,
    schema_checksum: u32,
) -> Vec<u8> {
    let identity = || PrismBuilder::build(syllabary, dict_checksum, schema_checksum);
    let Some(schema) = schema else {
        return identity();
    };
    let Some(algebra) = schema.get_list("speller/algebra") else {
        return identity();
    };
    let mut projection = Projection::new();
    if !projection.load(algebra) {
        return identity();
    }
    let mut script = Script::new();
    for syllable in syllabary {
        if script.add_syllable(syllable) {
            // 记下音节 id：运算规则派生出的新串（如缩写 `w`）要靠它回指音节。
            if let Some(items) = script.get_mut(syllable) {
                for item in items {
                    item.syllable_id = ids.get(item.str.as_str()).copied().unwrap_or(-1);
                }
            }
        }
    }
    if !projection.apply_script(&mut script) || script.is_empty() {
        return identity();
    }
    let mut spellings: BTreeMap<String, Vec<SpellingSpec>> = BTreeMap::new();
    for (key, items) in script.iter() {
        let mut specs = Vec::with_capacity(items.len());
        for spelling in items {
            let syllable_id = if spelling.syllable_id >= 0 {
                spelling.syllable_id
            } else if let Some(&id) = ids.get(spelling.str.as_str()) {
                id
            } else {
                continue;
            };
            let mut type_code = spelling.properties.r#type as i32;
            if spelling.properties.is_correction {
                type_code |= 1 << 30;
            }
            specs.push(SpellingSpec {
                syllable_id: syllable_id as u32,
                type_code,
                credibility: spelling.properties.credibility,
                tips: spelling.properties.tips.clone(),
            });
        }
        if !specs.is_empty() {
            spellings.insert(key.clone(), specs);
        }
    }
    if spellings.is_empty() {
        return identity();
    }
    PrismBuilder::build_script(syllabary, &spellings, dict_checksum, schema_checksum)
}

fn entry_codes(
    word: &str,
    char_codes: Option<&BTreeMap<String, Vec<Vec<String>>>>,
    encoder: Option<&TableEncoder>,
) -> Vec<Vec<String>> {
    let mut codes = char_codes
        .map(|char_codes| encode_phrase(word, char_codes, 32))
        .unwrap_or_default();
    if let Some(encoder) = encoder {
        for code in &mut codes {
            if code.len() <= 1 {
                continue;
            }
            let mut encoded = String::new();
            if encoder.encode(&RawCode(code.clone()), &mut encoded) && !encoded.is_empty() {
                *code = vec![encoded];
            }
        }
    }
    codes
}

fn collect_dict_file(
    path: &Path,
    entries: &mut Vec<RawEntry>,
    visited: &mut BTreeSet<std::path::PathBuf>,
    mut stems: Option<&mut BTreeMap<String, BTreeSet<String>>>,
) -> Result<(), std::io::Error> {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if !visited.insert(canonical.clone()) {
        return Ok(());
    }
    let text = std::fs::read_to_string(&canonical)?;
    let mut in_body = false;
    let mut in_imports = false;
    let mut imports = Vec::new();
    let mut columns: Vec<String> = vec!["text".into(), "code".into(), "weight".into()];
    let mut in_columns = false;
    for line in text.lines() {
        let line = line.trim_end();
        if !in_body {
            let trimmed = line.trim();
            if trimmed == "..." {
                in_body = true;
                continue;
            }
            if trimmed.starts_with("columns:") {
                let inline = trimmed.trim_start_matches("columns:").trim();
                columns.clear();
                if inline.starts_with('[') && inline.ends_with(']') {
                    columns = inline
                        .trim_matches(|ch| ch == '[' || ch == ']')
                        .split(',')
                        .map(|item| item.trim().to_string())
                        .filter(|item| !item.is_empty())
                        .collect();
                } else {
                    in_columns = true;
                }
                continue;
            }
            if in_columns {
                if let Some(item) = trimmed.strip_prefix('-') {
                    let item = item.split('#').next().unwrap_or("").trim();
                    if !item.is_empty() {
                        columns.push(item.to_string());
                    }
                } else if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    in_columns = false;
                }
                continue;
            }
            if trimmed.starts_with("import_tables:") {
                in_imports = true;
                continue;
            }
            if in_imports {
                if let Some(item) = trimmed.strip_prefix('-') {
                    let item = item.split('#').next().unwrap_or("").trim();
                    if !item.is_empty() {
                        imports.push(item.to_string());
                    }
                } else if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    in_imports = false;
                }
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let index = |name: &str| columns.iter().position(|column| column == name);
        let Some(text_index) = index("text") else {
            continue;
        };
        let code_index = index("code");
        let Some(text) = fields.get(text_index).copied() else {
            continue;
        };
        if text.is_empty() {
            continue;
        }
        let code: Vec<String> = code_index
            .and_then(|index| fields.get(index))
            .map(|raw| raw.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default();
        let weight = index("weight")
            .and_then(|weight_index| fields.get(weight_index))
            .and_then(|value| value.parse().ok())
            .unwrap_or(0.0);
        let stem: Vec<String> = index("stem")
            .and_then(|stem_index| fields.get(stem_index))
            .map(|value| value.split_whitespace().map(str::to_string).collect())
            .unwrap_or_default();
        if let Some(stems) = stems.as_deref_mut()
            && !stem.is_empty()
        {
            stems
                .entry(text.to_string())
                .or_default()
                .extend(stem.iter().cloned());
        }
        entries.push(RawEntry {
            text: text.to_string(),
            code,
            weight,
        });
    }
    let base = canonical.parent().unwrap_or_else(|| Path::new("."));
    for import in imports {
        let mut import_path = base.join(&import);
        if import_path.extension().is_none() {
            import_path.set_extension("dict.yaml");
        }
        collect_dict_file(&import_path, entries, visited, stems.as_deref_mut())?;
    }
    Ok(())
}

pub struct Dictionary {
    /// 第一张是主码表，其后是 `translator/packs` 里的扩展包；共用同一份 prism。
    tables: Vec<Table>,
    prism: Arc<Prism<'static>>,
}

/// 进程内共享的 `.prism.bin` 字节。
///
/// 码表镜像动辄几 MB，而 `Prism<'a>` 是零拷贝视图、生命周期跟着字节走。原来每次
/// `Dictionary::open` 都把整份镜像 `Box::leak` 一份——**每个会话泄漏一份，永不回收**，
/// macOS 每个输入上下文一个会话，几个窗口就是几百 MB。
static PRISM_BYTES: OnceLock<Mutex<HashMap<PathBuf, &'static [u8]>>> = OnceLock::new();

/// 共享字典的键：主码表、prism，以及扩展包码表。
type DictionaryKey = (PathBuf, PathBuf, Vec<PathBuf>);

/// 进程内共享的字典（同一份码表只加载一次，多个会话共用）。
static DICTIONARIES: OnceLock<Mutex<HashMap<DictionaryKey, Arc<Dictionary>>>> = OnceLock::new();

/// 进程内共享的 `Prism`。
///
/// `Darts::from_bytes` 会把整个双数组**拷贝**成 `Vec<u32>`（是直接在
/// mmap 上零拷贝查的）；每个会话各建一份 Prism 就是几十 MB。这里按文件共享，
/// 与码表字典一样只解析一次。
static PRISMS: OnceLock<Mutex<HashMap<PathBuf, Arc<Prism<'static>>>>> = OnceLock::new();

/// 清空进程级共享的码表/棱柱缓存。
///
/// 部署会重写 `*.table.bin` / `*.prism.bin`（同一词典被多个方案依次按各自
/// `speller/algebra` 重编），缓存若不失效，会话会继续用第一版产物。
pub fn clear_shared_caches() {
    if let Some(cache) = PRISMS.get() {
        cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
    if let Some(cache) = PRISM_BYTES.get() {
        cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
    if let Some(cache) = DICTIONARIES.get() {
        cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }
}

/// 打开（或复用）进程级的 `Prism`。
pub fn open_shared_prism(prism_path: &Path) -> Result<Arc<Prism<'static>>, std::io::Error> {
    let cache = PRISMS.get_or_init(|| Mutex::new(HashMap::new()));
    {
        let cache = cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(prism) = cache.get(prism_path) {
            return Ok(Arc::clone(prism));
        }
    }
    let bytes = shared_prism_bytes(prism_path)?;
    let prism =
        Prism::from_bytes(bytes).map_err(|error| std::io::Error::other(error.to_string()))?;
    let prism = Arc::new(prism);
    let mut cache = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(Arc::clone(
        cache.entry(prism_path.to_path_buf()).or_insert(prism),
    ))
}

/// 读入（并缓存）码表镜像字节；同一个文件只泄漏一次。
pub fn shared_prism_bytes(prism_path: &Path) -> Result<&'static [u8], std::io::Error> {
    let cache = PRISM_BYTES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut cache = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(bytes) = cache.get(prism_path) {
        return Ok(bytes);
    }
    let bytes: &'static [u8] = Box::leak(std::fs::read(prism_path)?.into_boxed_slice());
    cache.insert(prism_path.to_path_buf(), bytes);
    Ok(bytes)
}

/// 打开一份**进程内共用**的字典。
///
/// 多个会话查同一本码表时共享同一份 `Table` + `Prism`（只读），会话自己的
/// 翻译器配置仍然各自持有；这样会话数不再线性放大内存。
pub fn open_shared(
    table_path: &Path,
    prism_path: &Path,
) -> Result<Arc<Dictionary>, std::io::Error> {
    open_shared_with_packs(table_path, prism_path, &[])
}

/// 打开一份**进程内共用**的字典（带扩展包）。
pub fn open_shared_with_packs(
    table_path: &Path,
    prism_path: &Path,
    pack_paths: &[PathBuf],
) -> Result<Arc<Dictionary>, std::io::Error> {
    let cache = DICTIONARIES.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (
        table_path.to_path_buf(),
        prism_path.to_path_buf(),
        pack_paths.to_vec(),
    );
    let started = std::time::Instant::now();
    {
        let cache = cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(dictionary) = cache.get(&key) {
            if std::env::var("XIME_DICT_TIMING").is_ok() {
                eprintln!(
                    "[TIMING] open_shared HIT {} {:?}",
                    table_path.display(),
                    started.elapsed()
                );
            }
            return Ok(Arc::clone(dictionary));
        }
    }
    if std::env::var("XIME_DICT_TIMING").is_ok() {
        eprintln!("[TIMING] open_shared MISS {}", table_path.display());
    }
    // 加载放到锁外：几十 MB 的解析不该阻塞其他会话。
    let dictionary = Arc::new(Dictionary::open_with_packs(
        table_path, prism_path, pack_paths,
    )?);
    let mut cache = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(Arc::clone(cache.entry(key).or_insert(dictionary)))
}

impl Dictionary {
    pub fn open(table_path: &Path, prism_path: &Path) -> Result<Self, std::io::Error> {
        Self::open_with_packs(table_path, prism_path, &[])
    }

    /// 打开主码表，并挂上 `pack_paths` 里的扩展包码表。
    ///
    /// 扩展包共用主码表的 prism（音节表必须与主表一致）。
    pub fn open_with_packs(
        table_path: &Path,
        prism_path: &Path,
        pack_paths: &[PathBuf],
    ) -> Result<Self, std::io::Error> {
        let primary =
            Table::load(table_path).map_err(|error| std::io::Error::other(error.to_string()))?;
        // 镜像与解析结果都进程内共用（见 open_shared_prism）。
        let prism = open_shared_prism(prism_path)?;
        let mut tables = vec![primary];
        for path in pack_paths {
            if !path.is_file() {
                continue;
            }
            match Table::load(path) {
                Ok(table) => tables.push(table),
                Err(error) => {
                    eprintln!("[dict] 扩展包加载失败 {}: {error}", path.display());
                }
            }
        }
        Ok(Self { tables, prism })
    }

    /// 主码表。
    pub fn table(&self) -> &Table {
        &self.tables[0]
    }

    /// 码表张数（主码表 + 扩展包）。
    pub fn table_count(&self) -> usize {
        self.tables.len()
    }

    pub fn loaded(&self) -> bool {
        true
    }

    /// 按音节切分查词：`wq` 这类「缩写串」不是任何单个音节的前缀，
    /// 平铺的前缀搜索找不到，必须切成 `w` + `q` 再按码查（参考实现
    /// `Syllabifier::BuildSyllableGraph` + `Dictionary::Lookup` 那条路）。
    pub fn lookup_segmented(
        &self,
        input: &str,
        delimiters: &str,
        enable_completion: bool,
        strict_spelling: bool,
    ) -> Vec<DictEntry> {
        self.lookup_segmented_limited(input, delimiters, enable_completion, strict_spelling, 0)
    }

    /// 切分查询的限量版：反查只用到前 100 条，没必要把整段音节匹配的
    /// 几千条都解出来（`khtk` 在拼音表上能命中 597 条）。
    pub fn lookup_segmented_limited(
        &self,
        input: &str,
        delimiters: &str,
        enable_completion: bool,
        strict_spelling: bool,
        limit: usize,
    ) -> Vec<DictEntry> {
        let mut syllabifier = algo::syllabifier::Syllabifier::with_options(
            delimiters,
            enable_completion,
            strict_spelling,
            None,
        );
        let mut graph = SyllableGraph::default();
        if syllabifier.build_syllable_graph(input, self.prism(), &mut graph) == 0 {
            return Vec::new();
        }
        let Some(result) = self.lookup_limited(&graph, 0, None, limit) else {
            return Vec::new();
        };
        let mut groups: Vec<_> = result.into_iter().collect();
        groups.sort_by_key(|(end, _)| std::cmp::Reverse(*end));
        let mut out = Vec::new();
        for (_, entries) in groups {
            for entry in entries {
                out.push(entry);
                if limit != 0 && out.len() >= limit {
                    return out;
                }
            }
        }
        out
    }

    pub fn prism(&self) -> &Prism<'static> {
        &self.prism
    }

    pub fn lookup_words(&self, code: &str, predictive: bool) -> Vec<DictEntry> {
        self.lookup_words_filtered(code, predictive, None)
    }

    /// 带上限的查询：补全（`enable_completion`）时一个字母前缀能展开上千条，
    /// 菜单只放得下前 100 条，多出来的既占 CPU 又被丢掉。
    pub fn lookup_words_limited(
        &self,
        code: &str,
        predictive: bool,
        limit: usize,
    ) -> Vec<DictEntry> {
        self.lookup_words_filtered_limited(code, predictive, None, limit)
    }

    pub fn lookup_words_filtered(
        &self,
        code: &str,
        predictive: bool,
        blacklist: Option<&BTreeSet<String>>,
    ) -> Vec<DictEntry> {
        self.lookup_words_filtered_limited(code, predictive, blacklist, 0)
    }

    pub fn lookup_words_filtered_limited(
        &self,
        code: &str,
        predictive: bool,
        blacklist: Option<&BTreeSet<String>>,
        limit: usize,
    ) -> Vec<DictEntry> {
        self.lookup_words_filtered_limited_inner(code, predictive, blacklist, limit, true)
    }

    /// 保留预测补全的重复词条（供反查翻译器等按 C++ `LookupWords` 原始
    /// 迭代流交给 uniquifier 折叠的组件使用）。
    pub fn lookup_words_limited_with_duplicates(
        &self,
        code: &str,
        predictive: bool,
        limit: usize,
    ) -> Vec<DictEntry> {
        self.lookup_words_filtered_limited_inner(code, predictive, None, limit, false)
    }

    fn lookup_words_filtered_limited_inner(
        &self,
        code: &str,
        predictive: bool,
        blacklist: Option<&BTreeSet<String>>,
        limit: usize,
        dedup: bool,
    ) -> Vec<DictEntry> {
        self.lookup_words_filtered_limited_counted(code, predictive, blacklist, limit, dedup)
            .1
    }

    /// C++ `Dictionary::LookupWords` + `DictEntryIterator` 的完整查询流：
    /// `limit` 是 `ExpandSearch` 上限（0 表示不限，不是结果条数截断），
    /// 保留迭代器原始重复词条，返回 `(prism 命中键数, 词条)`。
    pub fn lookup_words_iter(
        &self,
        code: &str,
        predictive: bool,
        limit: usize,
    ) -> (usize, Vec<DictEntry>) {
        let expand = if limit == 0 { usize::MAX } else { limit };
        self.lookup_words_filtered_limited_counted(code, predictive, None, expand, false)
    }

    fn lookup_words_filtered_limited_counted(
        &self,
        code: &str,
        predictive: bool,
        blacklist: Option<&BTreeSet<String>>,
        limit: usize,
        dedup: bool,
    ) -> (usize, Vec<DictEntry>) {
        let keys = if predictive {
            self.prism
                .expand_search(code.as_bytes(), if limit == 0 { 1000 } else { limit })
        } else {
            self.prism
                .get_value(code.as_bytes())
                .map(|value| vec![(code.len(), value)])
                .unwrap_or_default()
        };
        let key_count = keys.len();
        // 每个音节匹配一个 chunk，按堆序供给。
        let mut chunks: Vec<LookupChunk> = Vec::new();
        for (matched_length, spelling_id) in keys {
            let spellings = self.prism.query_spelling(spelling_id as u32);
            let syllable_ids: Vec<i32> = if spellings.is_empty() {
                vec![spelling_id]
            } else {
                spellings
                    .iter()
                    .filter(|spelling| spelling.spelling_type() <= 0)
                    .map(|spelling| spelling.syllable_id as i32)
                    .collect()
            };
            for syllable_id in syllable_ids {
                let syllable = self.table().get_syllable_by_id(syllable_id);
                let remaining_code_length = if matched_length > code.len() {
                    syllable.len().saturating_sub(code.len())
                } else {
                    0
                };
                // comment = "~" + 剩余码。
                let comment = if remaining_code_length > 0 {
                    format!("~{}", &syllable[code.len()..])
                } else {
                    String::new()
                };
                let mut entries = Vec::new();
                // 主码表在前，扩展包随后；同一个音节一次查完所有表。
                for table in &self.tables {
                    let mut accessor = table.query_words(syllable_id);
                    while accessor.entry().is_some() {
                        let mut entry = self.to_dict_entry(table, &accessor, None);
                        entry.remaining_code_length = remaining_code_length;
                        entry.comment = comment.clone();
                        if !blacklist.is_some_and(|blacklist| blacklist.contains(&entry.text)) {
                            entries.push(entry);
                        }
                        if !accessor.next() {
                            break;
                        }
                    }
                }
                if !entries.is_empty() {
                    chunks.push(LookupChunk {
                        entries,
                        cursor: 0,
                        order: chunks.len(),
                        exact: matched_length == code.len(),
                    });
                }
            }
        }
        let mut result = Vec::new();
        let mut seen = BTreeSet::new();
        // C++ `DictEntryIterator::Peek` 首次输出前不调用 `Sort`：首个 chunk
        // 按 prism 展开序原样供给，其余 chunk 才按头元素择优。
        if let Some(first) = chunks.first_mut() {
            for entry in &first.entries {
                if !dedup || seen.insert((entry.text.clone(), entry.code.clone())) {
                    result.push(entry.clone());
                }
            }
            first.cursor = first.entries.len();
        }
        while let Some(index) = best_lookup_chunk(&chunks) {
            let chunk = &mut chunks[index];
            let entry = chunk.entries[chunk.cursor].clone();
            chunk.cursor += 1;
            if !dedup || seen.insert((entry.text.clone(), entry.code.clone())) {
                result.push(entry);
            }
        }
        (key_count, result)
    }

    pub fn lookup(
        &self,
        graph: &SyllableGraph,
        start_pos: usize,
        blacklist: Option<&BTreeSet<String>>,
    ) -> Option<BTreeMap<i32, Vec<DictEntry>>> {
        self.lookup_inner(graph, start_pos, blacklist, 0)
    }
}

/// 码表查询的一个 chunk（供给粒度）。
struct LookupChunk {
    entries: Vec<DictEntry>,
    cursor: usize,
    order: usize,
    exact: bool,
}

/// 取头：耗尽最后、精确在前、剩余码升、权重降、平手按插入序。
fn best_lookup_chunk(chunks: &[LookupChunk]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, chunk) in chunks.iter().enumerate() {
        if chunk.cursor >= chunk.entries.len() {
            continue;
        }
        let Some(best_index) = best else {
            best = Some(index);
            continue;
        };
        if chunk_head_earlier(chunk, &chunks[best_index]) {
            best = Some(index);
        }
    }
    best
}

fn chunk_head_earlier(a: &LookupChunk, b: &LookupChunk) -> bool {
    let a_done = a.cursor >= a.entries.len();
    let b_done = b.cursor >= b.entries.len();
    if a_done != b_done {
        return !a_done;
    }
    if a.exact != b.exact {
        return a.exact;
    }
    let a_remaining = a.entries[a.cursor].remaining_code_length;
    let b_remaining = b.entries[b.cursor].remaining_code_length;
    if a_remaining != b_remaining {
        return a_remaining < b_remaining;
    }
    let a_weight = a.entries[a.cursor].weight;
    let b_weight = b.entries[b.cursor].weight;
    if a_weight != b_weight {
        return a_weight > b_weight;
    }
    a.order < b.order
}

impl Dictionary {
    /// 带上限的查询：反查只需要前若干条，扫满整张码表纯属浪费。
    /// `limit` 是「大致够用」的上限，按权重降序的扫描顺序截断，不影响靠前的条目。
    pub fn lookup_limited(
        &self,
        graph: &SyllableGraph,
        start_pos: usize,
        blacklist: Option<&BTreeSet<String>>,
        limit: usize,
    ) -> Option<BTreeMap<i32, Vec<DictEntry>>> {
        self.lookup_inner(graph, start_pos, blacklist, limit)
    }

    fn lookup_inner(
        &self,
        graph: &SyllableGraph,
        start_pos: usize,
        blacklist: Option<&BTreeSet<String>>,
        limit: usize,
    ) -> Option<BTreeMap<i32, Vec<DictEntry>>> {
        let mut result: BTreeMap<i32, Vec<DictEntry>> = BTreeMap::new();
        // 逐表处理：条目文本要用产出它的那张表来解（扩展包有自己的字符串表）。
        for table in &self.tables {
            let Some(per_end) = table.query(graph, start_pos) else {
                continue;
            };
            // 同一张表内按权重降序（码表桶里本来就是这么存的）；跨表保持
            // 主表在前、扩展包在后，与参考实现的 chunk 追加顺序一致。
            let mut table_entries: Vec<(i32, DictEntry)> = Vec::new();
            for (end, accessors) in per_end {
                for mut accessor in accessors {
                    loop {
                        if accessor.entry().is_none() {
                            break;
                        }
                        let extra = accessor.extra_code().map(<[i32]>::to_vec);
                        let target = match extra.as_deref() {
                            Some(extra) if !extra.is_empty() => {
                                match_extra_code(extra, 0, graph, end as usize, false).map(
                                    |(depth, matched_end)| {
                                        (matched_end, accessor.index_code().len() + depth)
                                    },
                                )
                            }
                            _ => Some((end as usize, accessor.code().len())),
                        };
                        if let Some((matched_end, matching_code_size)) = target {
                            let entry =
                                self.to_dict_entry(table, &accessor, Some(matching_code_size));
                            if blacklist.is_none_or(|blacklist| !blacklist.contains(&entry.text)) {
                                table_entries.push((matched_end as i32, entry));
                                if limit != 0 && table_entries.len() >= limit {
                                    break;
                                }
                            }
                        }
                        if !accessor.next() {
                            break;
                        }
                    }
                }
            }
            table_entries.sort_by(|a, b| {
                b.1.weight
                    .partial_cmp(&a.1.weight)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for (end, entry) in table_entries {
                result.entry(end).or_default().push(entry);
            }
        }
        if result.is_empty() {
            None
        } else {
            Some(result)
        }
    }

    /// 解码一条码表条目；`table` 必须是产出该 accessor 的那张表 ——
    /// 扩展包有自己的字符串表，用主表解会取到别的文本。
    fn to_dict_entry(
        &self,
        table: &Table,
        accessor: &storage::TableAccessor,
        matching_code_size: Option<usize>,
    ) -> DictEntry {
        let entry = accessor.entry().expect("entry");
        let code = accessor.code();
        // `DictEntryIterator::Peek`：
        //   weight = table_weight - log(1e8) + credibility
        // 这里得到的是 log 域表层权重，候选 quality 用 exp(weight)。
        let weight = f64::from(entry.weight) - LOG_WEIGHT_OFFSET + accessor.credibility();
        let remaining_code_length =
            matching_code_size.map_or(0, |matched| code.len().saturating_sub(matched));
        DictEntry {
            text: table.get_entry_text(entry),
            matching_code_size: matching_code_size.unwrap_or(code.len()),
            code,
            weight,
            quality_len: accessor.quality_len(),
            remaining_code_length,
            ..DictEntry::default()
        }
    }

    pub fn decode(&self, code: &[i32]) -> Vec<String> {
        code.iter()
            .map(|id| self.table().get_syllable_by_id(*id))
            .collect()
    }
}
