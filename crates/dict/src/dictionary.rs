//! 词典查询与编译。
//!
//! `DictCompiler` 把 `.dict.yaml` 编译为 `Table` + `Prism`；`Dictionary`
//! 从这两个镜像做 exact / predictive / syllable-graph 查询。

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use algo::algebra::{Projection, Script};
use algo::encoder::{ScriptEncoder, TableEncoder, significant_encodings};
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

#[derive(Clone)]
enum CompilerEncoder {
    Script,
    Table(TableEncoder),
}

#[derive(Clone)]
struct CompilerSettings {
    use_preset_vocabulary: bool,
    vocabulary: String,
    encoder: CompilerEncoder,
    min_phrase_weight: f64,
    max_phrase_length: usize,
    sort_order: String,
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
    let mut use_preset_vocabulary = false;
    let mut vocabulary = "essay".to_string();
    let mut encoder = CompilerEncoder::Script;
    let mut min_phrase_weight = 0.0f64;
    let mut max_phrase_length = 0usize;
    for file in dict_files {
        let Some(config) = dict_header_config(file.as_ref()) else {
            continue;
        };
        let has_vocabulary = config.get_value("vocabulary").is_some();
        if config.get_bool("use_preset_vocabulary") == Some(true) || has_vocabulary {
            use_preset_vocabulary = true;
        }
        if let Some(value) = config.get_string("vocabulary")
            && !value.is_empty()
        {
            vocabulary = value;
        }
        if let Some(weight) = config.get_double("min_phrase_weight") {
            min_phrase_weight = min_phrase_weight.max(weight);
        }
        if let Some(length) = config.get_int("max_phrase_length")
            && length > 0
        {
            max_phrase_length = max_phrase_length.max(length as usize);
        }
        if config.get_list("encoder/rules").is_some() {
            let mut table = TableEncoder::new();
            table.load_settings(&config);
            encoder = CompilerEncoder::Table(table);
        }
    }
    CompilerSettings {
        use_preset_vocabulary,
        vocabulary,
        encoder,
        min_phrase_weight,
        max_phrase_length,
        sort_order: dict_sort_order(dict_files),
    }
}

fn preset_vocabulary_path(
    dict_files: &[impl AsRef<Path>],
    vocabulary: &str,
    search_dirs: &[PathBuf],
) -> Option<PathBuf> {
    let name = format!("{vocabulary}.txt");
    // 参考 `PresetVocabulary::DictFilePath`：user → shared 资源解析器优先。
    for dir in search_dirs {
        let candidate = dir.join(&name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    for file in dict_files {
        let Some(parent) = file.as_ref().parent() else {
            continue;
        };
        let candidate = parent.join(&name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// 读取预设词表，返回 `word -> (weight, 原始权重串)`。
fn load_preset_words(path: Option<&Path>) -> BTreeMap<String, (f64, String)> {
    let mut words = BTreeMap::new();
    let Some(path) = path else {
        return words;
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return words;
    };
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let mut columns = line.split('\t');
        let Some(word) = columns.next() else {
            continue;
        };
        if word.is_empty() {
            continue;
        }
        let weight_str = columns.next().unwrap_or("0").to_string();
        let Ok(weight) = weight_str.trim().parse::<f64>() else {
            continue;
        };
        words.insert(word.to_string(), (weight, weight_str));
    }
    words
}

#[derive(Clone, Debug, Default)]
struct RawDictRow {
    text: String,
    code: String,
    weight: String,
    stem: String,
}

fn parse_dict_file(path: &Path) -> Result<Vec<RawDictRow>, std::io::Error> {
    let text = std::fs::read_to_string(path)?;
    let mut in_body = false;
    let mut columns: Vec<String> = vec!["text".into(), "code".into(), "weight".into()];
    let mut in_columns = false;
    let mut rows = Vec::new();
    let mut enable_comment = true;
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
            continue;
        }
        if line.is_empty() {
            continue;
        }
        if enable_comment && line.starts_with('#') {
            if line == "# no comment" {
                enable_comment = false;
            }
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let index = |name: &str| columns.iter().position(|column| column == name);
        let Some(text_index) = index("text") else {
            continue;
        };
        if fields.len() <= text_index {
            continue;
        }
        let text = fields[text_index];
        if text.is_empty() {
            continue;
        }
        rows.push(RawDictRow {
            text: text.to_string(),
            code: index("code")
                .and_then(|index| fields.get(index))
                .copied()
                .unwrap_or("")
                .to_string(),
            weight: index("weight")
                .and_then(|index| fields.get(index))
                .copied()
                .unwrap_or("")
                .to_string(),
            stem: index("stem")
                .and_then(|index| fields.get(index))
                .copied()
                .unwrap_or("")
                .to_string(),
        });
    }
    Ok(rows)
}

/// 展开根词典与其 `import_tables`（只展开一层，跳过自引用）。
fn expand_dict_files(dict_files: &[impl AsRef<Path>]) -> Result<Vec<PathBuf>, std::io::Error> {
    let mut result = Vec::new();
    let mut visited = BTreeSet::new();
    let mut push_file = |path: PathBuf, result: &mut Vec<PathBuf>| {
        let canonical = path.canonicalize().unwrap_or_else(|_| path.clone());
        if visited.insert(canonical) {
            result.push(path);
        }
    };
    for file in dict_files {
        let root = file.as_ref().to_path_buf();
        push_file(root.clone(), &mut result);
        let Some(config) = dict_header_config(&root) else {
            continue;
        };
        let dict_name = config.get_string("name").unwrap_or_default();
        let Some(imports) = config.get_list("import_tables") else {
            continue;
        };
        let parent = root.parent().unwrap_or_else(|| Path::new(""));
        for item in imports.iter() {
            let Some(name) = item.as_value().and_then(|value| value.as_str()) else {
                continue;
            };
            if name == dict_name {
                continue;
            }
            let mut import_path = parent.join(name);
            if import_path.extension().is_none() {
                import_path.set_extension("dict.yaml");
            }
            if !import_path.is_file() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!(
                        "import_tables source '{}' does not exist",
                        import_path.display()
                    ),
                ));
            }
            push_file(import_path, &mut result);
        }
    }
    Ok(result)
}

#[derive(Clone, Debug)]
struct RawEntry {
    text: String,
    code: Vec<String>,
    weight: f64,
}

#[derive(Clone, Debug, Default)]
struct WordEncodings {
    first: Option<(String, f64)>,
    alternatives: Vec<(String, f64)>,
}

struct CompileState {
    settings: CompilerSettings,
    fixed_syllabary: Option<BTreeSet<String>>,
    syllabary: BTreeSet<String>,
    entries: Vec<RawEntry>,
    encode_queue: VecDeque<(String, String)>,
    preset: Option<BTreeMap<String, (f64, String)>>,
    collected_texts: BTreeSet<String>,
    stems: BTreeMap<String, BTreeSet<String>>,
    words: BTreeMap<String, WordEncodings>,
    fallback_codes: BTreeMap<String, Vec<Vec<String>>>,
    words_built: bool,
}

impl CompileState {
    fn new(
        settings: CompilerSettings,
        fixed_syllabary: Option<&[String]>,
        char_codes: Option<&BTreeMap<String, Vec<Vec<String>>>>,
    ) -> Self {
        let has_preset = settings.use_preset_vocabulary;
        Self {
            settings,
            fixed_syllabary: fixed_syllabary.map(|syllables| syllables.iter().cloned().collect()),
            syllabary: BTreeSet::new(),
            entries: Vec::new(),
            encode_queue: VecDeque::new(),
            preset: has_preset.then(BTreeMap::new),
            collected_texts: BTreeSet::new(),
            stems: BTreeMap::new(),
            words: BTreeMap::new(),
            fallback_codes: char_codes.cloned().unwrap_or_default(),
            words_built: false,
        }
    }

    fn set_preset(&mut self, preset: BTreeMap<String, (f64, String)>) {
        if self.settings.use_preset_vocabulary {
            self.preset = Some(preset);
        }
    }

    fn resolve_weight(&self, text: &str, weight_str: &str) -> f64 {
        let scaled = weight_str.ends_with('%');
        let mut weight = 0.0;
        if (weight_str.is_empty() || scaled)
            && let Some(preset) = &self.preset
            && let Some((preset_weight, _)) = preset.get(text)
        {
            weight = *preset_weight;
        }
        if scaled {
            let percentage =
                parse_leading_f64(&weight_str[..weight_str.len() - 1]).unwrap_or(100.0);
            weight *= percentage / 100.0;
        } else if !weight_str.is_empty() {
            weight = parse_leading_f64(weight_str).unwrap_or(0.0);
        }
        weight
    }

    fn add_word_encoding(&mut self, text: &str, code: String, weight: f64) -> bool {
        let word = self.words.entry(text.to_string()).or_default();
        if let Some((first_code, _)) = &word.first {
            if first_code == &code || word.alternatives.iter().any(|(c, _)| c == &code) {
                return false;
            }
            word.alternatives.push((code, weight));
            true
        } else {
            word.first = Some((code, weight));
            true
        }
    }

    fn ensure_words(&mut self) {
        if self.words_built {
            return;
        }
        self.words_built = true;
        let singles: Vec<(String, String, f64)> = self
            .entries
            .iter()
            .filter(|entry| entry.code.len() == 1)
            .map(|entry| (entry.text.clone(), entry.code[0].clone(), entry.weight))
            .collect();
        for (text, code, weight) in singles {
            self.add_word_encoding(&text, code, weight);
        }
    }

    fn translate_word(&mut self, word: &str) -> Vec<String> {
        if let Some(stems) = self.stems.get(word) {
            return stems.iter().cloned().collect();
        }
        self.ensure_words();
        if let Some(encodings) = self.words.get(word) {
            let mut list = Vec::new();
            if let Some((code, weight)) = &encodings.first {
                list.push((code.clone(), *weight));
            }
            list.extend(encodings.alternatives.iter().cloned());
            return significant_encodings(&list);
        }
        if let Some(fallback) = self.fallback_codes.get(word) {
            return fallback.iter().map(|tokens| tokens.join(" ")).collect();
        }
        Vec::new()
    }

    fn create_entry(&mut self, text: &str, code_tokens: Vec<String>, weight_str: &str) -> bool {
        let code_tokens: Vec<String> = code_tokens
            .iter()
            .flat_map(|token| token.split_whitespace().map(str::to_string))
            .collect();
        if code_tokens.is_empty() {
            return false;
        }
        let weight = self.resolve_weight(text, weight_str);
        if let Some(fixed) = &self.fixed_syllabary {
            if code_tokens.iter().any(|syllable| !fixed.contains(syllable)) {
                return false;
            }
        } else {
            for syllable in &code_tokens {
                self.syllabary.insert(syllable.clone());
            }
        }
        if self.words_built && code_tokens.len() == 1 {
            let code = code_tokens[0].clone();
            if !self.add_word_encoding(text, code, weight) {
                return false;
            }
        }
        self.entries.push(RawEntry {
            text: text.to_string(),
            code: code_tokens,
            weight,
        });
        true
    }

    fn deduplicate_entries(&mut self) {
        let mut seen = BTreeSet::new();
        let mut kept = Vec::with_capacity(self.entries.len());
        for entry in self.entries.drain(..) {
            if entry.code.len() == 1 && !seen.insert((entry.text.clone(), entry.code.join(" "))) {
                continue;
            }
            kept.push(entry);
        }
        self.entries = kept;
    }

    fn collect_rows(&mut self, rows: Vec<RawDictRow>) {
        for row in rows {
            if self.preset.is_some() {
                self.collected_texts.insert(row.text.clone());
            }
            if !row.stem.is_empty() && !row.code.is_empty() {
                self.stems
                    .entry(row.text.clone())
                    .or_default()
                    .insert(row.stem);
            }
            if row.code.is_empty() {
                self.encode_queue.push_back((row.text, row.weight));
            } else {
                let tokens: Vec<String> = row.code.split_whitespace().map(str::to_string).collect();
                self.create_entry(&row.text, tokens, &row.weight);
            }
        }
    }

    fn encode_phrase(&mut self, phrase: &str, weight_str: &str) -> bool {
        let encoder = self.settings.encoder.clone();
        let codes: Vec<Vec<String>> = match encoder {
            CompilerEncoder::Script => {
                let script = ScriptEncoder::new();
                script.encode_phrase(phrase, |word| self.translate_word(word))
            }
            CompilerEncoder::Table(table) => table
                .encode_phrase(phrase, |word| self.translate_word(word))
                .into_iter()
                .map(|encoded| vec![encoded])
                .collect(),
        };
        let mut any = false;
        for code in codes {
            if self.create_entry(phrase, code, weight_str) {
                any = true;
            }
        }
        any
    }

    fn finish(&mut self) {
        self.deduplicate_entries();
        while let Some((phrase, weight_str)) = self.encode_queue.pop_front() {
            self.encode_phrase(&phrase, &weight_str);
        }
        if let Some(preset) = self.preset.clone() {
            for (phrase, (weight, weight_str)) in preset {
                if self.settings.max_phrase_length > 0
                    && phrase.chars().count() > self.settings.max_phrase_length
                {
                    continue;
                }
                if self.settings.min_phrase_weight > 0.0 && weight < self.settings.min_phrase_weight
                {
                    continue;
                }
                if self.collected_texts.contains(&phrase) {
                    continue;
                }
                self.encode_phrase(&phrase, &weight_str);
            }
        }
        self.deduplicate_entries();
    }
}

fn parse_leading_f64(value: &str) -> Option<f64> {
    let trimmed = value.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    let mut end = trimmed.len();
    while end > 0 {
        if let Ok(parsed) = trimmed[..end].parse::<f64>() {
            return Some(parsed);
        }
        end -= 1;
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
    }
    None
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
            &[],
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
            &[],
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
            &[],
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
        Self::compile_with_schema_checksum_in(
            dict_files,
            table_path,
            prism_path,
            char_codes,
            schema,
            schema_checksum,
            &[],
        )
    }

    /// 带资源搜索目录（user → shared）的编译入口；预设词表按该顺序解析。
    pub fn compile_with_schema_checksum_in(
        dict_files: &[impl AsRef<Path>],
        table_path: &Path,
        prism_path: &Path,
        char_codes: &BTreeMap<String, Vec<Vec<String>>>,
        schema: Option<&Config>,
        schema_checksum: u32,
        vocabulary_dirs: &[PathBuf],
    ) -> Result<(), std::io::Error> {
        Self::compile_impl(
            dict_files,
            table_path,
            Some(prism_path),
            Some(char_codes),
            schema,
            schema_checksum,
            None,
            vocabulary_dirs,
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
        Self::compile_impl(
            dict_files,
            table_path,
            None,
            None,
            None,
            0,
            Some(syllabary),
            &[],
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_impl(
        dict_files: &[impl AsRef<Path>],
        table_path: &Path,
        prism_path: Option<&Path>,
        char_codes: Option<&BTreeMap<String, Vec<Vec<String>>>>,
        schema: Option<&Config>,
        schema_checksum: u32,
        fixed_syllabary: Option<&[String]>,
        vocabulary_dirs: &[PathBuf],
    ) -> Result<(), std::io::Error> {
        let files = expand_dict_files(dict_files)?;
        let settings = load_compiler_settings(dict_files);
        let dict_checksum = compute_checksum_for_files(&files, &settings, vocabulary_dirs);

        let mut state = CompileState::new(settings.clone(), fixed_syllabary, char_codes);
        if settings.use_preset_vocabulary {
            let preset_path = preset_vocabulary_path(&files, &settings.vocabulary, vocabulary_dirs);
            state.set_preset(load_preset_words(preset_path.as_deref()));
        }
        for file in &files {
            let rows = parse_dict_file(file)?;
            state.collect_rows(rows);
        }
        state.finish();
        let mut entries = state.entries;

        // `SortCompactEntries`：`sort: original` 保持词典原始顺序。
        if settings.sort_order != "original" {
            entries.sort_by(|a, b| {
                b.weight
                    .partial_cmp(&a.weight)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }

        let syllabary: Vec<String> = match fixed_syllabary {
            Some(fixed) => fixed.to_vec(),
            None => state
                .syllabary
                .into_iter()
                .filter(|syllable| !syllable.is_empty())
                .collect(),
        };
        let ids: BTreeMap<&str, i32> = syllabary
            .iter()
            .enumerate()
            .map(|(index, syllable)| (syllable.as_str(), index as i32))
            .collect();

        let mut vocabulary = Vocabulary::default();
        let mut valid_entries = 0usize;
        let mut reverse_entries = Vec::new();
        for entry in &entries {
            let code: Vec<i32> = entry
                .code
                .iter()
                .filter_map(|syllable| ids.get(syllable.as_str()).copied())
                .collect();
            if code.is_empty() || code.len() != entry.code.len() {
                continue;
            }
            valid_entries += 1;
            add_entry(
                &mut vocabulary,
                &code,
                &code,
                &entry.text,
                to_log_weight(entry.weight),
                0,
            );
            if prism_path.is_some() {
                reverse_entries.push(storage::reverse::ReverseCodeEntry::new(
                    entry.text.clone(),
                    code,
                    entry.weight,
                ));
            }
        }
        let table = Table::build(&syllabary, &vocabulary, valid_entries as u32, dict_checksum)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        write_atomic(table_path, table.bytes())?;

        if let Some(prism_path) = prism_path {
            let prism = build_prism(&syllabary, &ids, schema, dict_checksum, schema_checksum);
            write_atomic(prism_path, &prism)?;
            if let Some(reverse_path) = reverse_path_for(table_path) {
                let dict_settings = match settings.encoder {
                    CompilerEncoder::Table(_) => dict_files
                        .first()
                        .and_then(|file| dict_header_config(file.as_ref()))
                        .and_then(|config| config.to_yaml_string().ok()),
                    CompilerEncoder::Script => None,
                };
                let reverse = storage::reverse::ReverseDb::build_codes_with_settings(
                    &syllabary,
                    &reverse_entries,
                    &state.stems,
                    dict_checksum,
                    dict_settings.as_deref(),
                )
                .map_err(|error| std::io::Error::other(error.to_string()))?;
                let tmp = temp_path(&reverse_path);
                reverse
                    .save(&tmp)
                    .map_err(|error| std::io::Error::other(error.to_string()))?;
                std::fs::rename(&tmp, &reverse_path)?;
            }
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
    expected_dict_checksum_in(dict_files, &[])
}

/// 与 `compile_with_schema_checksum_in` 相同资源搜索目录的校验和。
pub fn expected_dict_checksum_in(
    dict_files: &[impl AsRef<Path>],
    vocabulary_dirs: &[PathBuf],
) -> u32 {
    let settings = load_compiler_settings(dict_files);
    compute_dict_file_checksum(dict_files, &settings, vocabulary_dirs)
}

fn compute_dict_file_checksum(
    dict_files: &[impl AsRef<Path>],
    settings: &CompilerSettings,
    vocabulary_dirs: &[PathBuf],
) -> u32 {
    let files = expand_dict_files(dict_files).unwrap_or_else(|_| {
        dict_files
            .iter()
            .map(|file| file.as_ref().to_path_buf())
            .collect()
    });
    compute_checksum_for_files(&files, settings, vocabulary_dirs)
}

/// 主词典 + 直接 `import_tables` + 预设词表，按出现顺序累加 CRC。
fn compute_checksum_for_files(
    files: &[PathBuf],
    settings: &CompilerSettings,
    vocabulary_dirs: &[PathBuf],
) -> u32 {
    let mut checksum = Crc32::new(0);
    for file in files {
        let _ = checksum.process_file(file);
    }
    if settings.use_preset_vocabulary
        && let Some(path) = preset_vocabulary_path(files, &settings.vocabulary, vocabulary_dirs)
    {
        let _ = checksum.process_file(&path);
    }
    checksum.checksum()
}

fn temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "artifact".to_string());
    path.with_file_name(format!(".{name}.tmp-{}", std::process::id()))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    let tmp = temp_path(path);
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

fn reverse_path_for(table_path: &Path) -> Option<PathBuf> {
    let name = table_path.file_name()?.to_str()?;
    let base = name.strip_suffix(".table.bin")?;
    Some(table_path.with_file_name(format!("{base}.reverse.bin")))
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
    for file in expand_dict_files(dict_files)? {
        for row in parse_dict_file(&file)? {
            let code: Vec<String> = row.code.split_whitespace().map(str::to_string).collect();
            let weight = parse_leading_f64(&row.weight).unwrap_or(0.0);
            raw.push(SourceEntry {
                text: row.text,
                code,
                weight,
            });
        }
    }
    Ok(raw)
}

/// 收集词典中显式声明的 stem（`stem` 列）。
pub fn collect_stems(
    dict_files: &[impl AsRef<Path>],
) -> Result<BTreeMap<String, BTreeSet<String>>, std::io::Error> {
    let mut stems: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for file in expand_dict_files(dict_files)? {
        for row in parse_dict_file(&file)? {
            if !row.stem.is_empty() && !row.code.is_empty() {
                stems.entry(row.text).or_default().insert(row.stem);
            }
        }
    }
    Ok(stems)
}

/// 从含 `code` 的单字条目收集自动注音表（保留多音）。
pub fn collect_char_codes(
    dict_files: &[impl AsRef<Path>],
) -> Result<BTreeMap<String, Vec<Vec<String>>>, std::io::Error> {
    let mut weighted: BTreeMap<String, Vec<(Vec<String>, f64)>> = BTreeMap::new();
    for file in expand_dict_files(dict_files)? {
        for row in parse_dict_file(&file)? {
            if row.text.chars().count() != 1 || row.code.is_empty() {
                continue;
            }
            let code: Vec<String> = row.code.split_whitespace().map(str::to_string).collect();
            if code.is_empty() {
                continue;
            }
            let weight = parse_leading_f64(&row.weight).unwrap_or(0.0);
            let options = weighted.entry(row.text).or_default();
            if !options.iter().any(|(existing, _)| existing == &code) {
                options.push((code, weight));
            }
        }
    }
    let mut codes = BTreeMap::new();
    for (text, options) in weighted {
        let encodings: Vec<(String, f64)> = options
            .into_iter()
            .map(|(code, weight)| (code.join(" "), weight))
            .collect();
        let chosen = significant_encodings(&encodings);
        let list: Vec<Vec<String>> = chosen
            .into_iter()
            .map(|code| code.split_whitespace().map(str::to_string).collect())
            .collect();
        codes.insert(text, list);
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

pub struct Dictionary {
    /// 第一张是主码表，其后是 `translator/packs` 里的扩展包；共用同一份 prism。
    tables: Vec<Table>,
    prism: Arc<Prism<'static>>,
}

/// 共享字典的键：主码表、prism，以及扩展包码表。
type DictionaryKey = (PathBuf, PathBuf, Vec<PathBuf>);

/// 进程内共享的字典（同一份码表只加载一次，多个会话共用）。
static DICTIONARIES: OnceLock<Mutex<HashMap<DictionaryKey, Arc<Dictionary>>>> = OnceLock::new();

/// 进程内共享的 `Prism`。
///
/// `Darts::from_bytes` 会把整个双数组拷贝成 `Vec<u32>`；这里按文件共享，
/// 与码表字典一样只解析一次。`Prism` 自己持有镜像字节，缓存清空后
/// 随最后一个引用释放，不再永久泄漏。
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
    let data = std::fs::read(prism_path)?;
    let prism =
        Prism::from_owned(data).map_err(|error| std::io::Error::other(error.to_string()))?;
    let prism = Arc::new(prism);
    let mut cache = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(Arc::clone(
        cache.entry(prism_path.to_path_buf()).or_insert(prism),
    ))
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
        // 每个 (匹配键, 拼写, 码表) 一个 chunk，跨 pack 共用同一优先队列。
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
                // 参考实现按字节截断（`syllable.substr(code_length)`）：即便
                // 截断点落在 UTF-8 多字节字符内部，剩余码仍非空（completion）。
                let remaining_bytes: &[u8] =
                    if matched_length > code.len() && syllable.len() > code.len() {
                        &syllable.as_bytes()[code.len()..]
                    } else {
                        &[]
                    };
                let remaining_code_length = remaining_bytes.len();
                let comment = if remaining_code_length > 0 {
                    format!("~{}", String::from_utf8_lossy(remaining_bytes))
                } else {
                    String::new()
                };
                for table in &self.tables {
                    let mut accessor = table.query_words(syllable_id);
                    let mut entries = Vec::new();
                    while accessor.entry().is_some() {
                        let mut entry = self.to_dict_entry(table, &accessor, None);
                        entry.remaining_code_length = remaining_code_length;
                        entry.comment = comment.clone();
                        entries.push(entry);
                        if !accessor.next() {
                            break;
                        }
                    }
                    if !entries.is_empty() {
                        let order = chunks.len();
                        // `Chunk(t, a, r)` 的 code/matching_code_size 都取
                        // index_code（单个音节），因此恒为 exact。
                        chunks.push(LookupChunk {
                            entries,
                            cursor: 0,
                            order,
                            remaining_code_len: remaining_code_length,
                            matching_code_size: 1,
                            code_size: 1,
                        });
                    }
                }
            }
        }
        let result = drain_first_then_heap(chunks, blacklist, dedup);
        (key_count, result)
    }

    pub fn lookup(
        &self,
        graph: &SyllableGraph,
        start_pos: usize,
        blacklist: Option<&BTreeSet<String>>,
    ) -> Option<BTreeMap<i32, Vec<DictEntry>>> {
        self.lookup_full(graph, start_pos, blacklist, false, 0.0, 0)
    }

    /// 完整查询入口：`predict_word` 允许长码词条按预测方式匹配，
    /// `initial_credibility` 叠加到所有词条权重，`min_end_pos` 只收终点
    /// 不小于该值的桶（0 为不限）。
    pub fn lookup_full(
        &self,
        graph: &SyllableGraph,
        start_pos: usize,
        blacklist: Option<&BTreeSet<String>>,
        predict_word: bool,
        initial_credibility: f64,
        min_end_pos: usize,
    ) -> Option<BTreeMap<i32, Vec<DictEntry>>> {
        self.lookup_inner(
            graph,
            start_pos,
            blacklist,
            0,
            predict_word,
            initial_credibility,
            min_end_pos,
        )
    }

    /// 多起点查询：一次表 BFS 覆盖全部起点，结果按起点分组；
    /// `min_end_pos` 非 0 时按索引码最大层数裁剪可产出新桶的起点。
    pub fn lookup_all(
        &self,
        graph: &SyllableGraph,
        start_positions: &[usize],
        blacklist: Option<&BTreeSet<String>>,
        predict_word: bool,
        min_end_pos: usize,
    ) -> BTreeMap<i32, BTreeMap<i32, Vec<DictEntry>>> {
        const INDEX_CODE_MAX_LENGTH: usize = 3;
        let mut result: BTreeMap<i32, BTreeMap<i32, Vec<LookupChunk>>> = BTreeMap::new();
        if start_positions.is_empty() {
            return BTreeMap::new();
        }
        let mut min_start_pos = 0usize;
        let mut starts = start_positions.to_vec();
        if min_end_pos != 0 {
            let max_span = graph
                .edges
                .iter()
                .flat_map(|(&start, ends)| {
                    ends.keys()
                        .filter(move |&&end| end > start)
                        .map(move |&end| end - start)
                })
                .max()
                .unwrap_or(0);
            let reach = max_span * INDEX_CODE_MAX_LENGTH;
            min_start_pos = min_end_pos.saturating_sub(reach);
            if min_start_pos != 0 {
                starts.retain(|&start| start >= min_start_pos);
            }
        }
        if starts.is_empty() {
            return BTreeMap::new();
        }
        for table in &self.tables {
            let mut per_start: BTreeMap<i32, storage::table::TableQueryResult> = BTreeMap::new();
            if !table.query_multi(graph, &starts, &mut per_start, min_end_pos, min_start_pos) {
                continue;
            }
            for (start, per_end) in per_start {
                let collector = result.entry(start).or_default();
                self.collect_chunks_from_table(
                    table,
                    &per_end,
                    graph,
                    predict_word,
                    0.0,
                    min_end_pos,
                    collector,
                );
            }
        }
        let mut output = BTreeMap::new();
        for (start, per_end) in result {
            let mut buckets = BTreeMap::new();
            for (end, chunks) in per_end {
                let entries = drain_collector_chunks(chunks, blacklist);
                if !entries.is_empty() {
                    buckets.insert(end, entries);
                }
            }
            if !buckets.is_empty() {
                output.insert(start, buckets);
            }
        }
        output
    }
}

/// 码表查询的一个 chunk（供给粒度）。
struct LookupChunk {
    entries: Vec<DictEntry>,
    cursor: usize,
    order: usize,
    remaining_code_len: usize,
    matching_code_size: usize,
    code_size: usize,
}

impl LookupChunk {
    fn head(&self) -> Option<&DictEntry> {
        self.entries.get(self.cursor)
    }

    fn is_exact_match(&self) -> bool {
        self.matching_code_size == self.code_size
    }
}

/// 取头：精确在前、剩余码短优先、credibility+权重降序、平手按插入序。
fn chunk_head_earlier(a: &LookupChunk, b: &LookupChunk) -> bool {
    match (a.head(), b.head()) {
        (None, Some(_)) => false,
        (Some(_), None) => true,
        (None, None) => a.order < b.order,
        (Some(a_entry), Some(b_entry)) => {
            if a.is_exact_match() != b.is_exact_match() {
                return a.is_exact_match();
            }
            if a.remaining_code_len != b.remaining_code_len {
                return a.remaining_code_len < b.remaining_code_len;
            }
            if a_entry.weight != b_entry.weight {
                return a_entry.weight > b_entry.weight;
            }
            a.order < b.order
        }
    }
}

fn best_lookup_chunk(chunks: &[LookupChunk]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, chunk) in chunks.iter().enumerate() {
        if chunk.head().is_none() {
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

fn emit_chunk_entry(
    entry: DictEntry,
    blacklist: Option<&BTreeSet<String>>,
    dedup: bool,
    seen: &mut BTreeSet<(String, Vec<i32>)>,
    result: &mut Vec<DictEntry>,
) {
    if blacklist.is_some_and(|blacklist| blacklist.contains(&entry.text)) {
        return;
    }
    if dedup && !seen.insert((entry.text.clone(), entry.code.clone())) {
        return;
    }
    result.push(entry);
}

/// 与参考实现 `DictEntryIterator` 一致：所有 chunk 处于堆序。
fn drain_collector_chunks(
    mut chunks: Vec<LookupChunk>,
    blacklist: Option<&BTreeSet<String>>,
) -> Vec<DictEntry> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    while let Some(index) = best_lookup_chunk(&chunks) {
        let entry = chunks[index].entries[chunks[index].cursor].clone();
        chunks[index].cursor += 1;
        emit_chunk_entry(entry, blacklist, false, &mut seen, &mut result);
    }
    result
}

/// 参考 `DictEntryIterator::FindNextEntry`：首个 chunk 只先消费头一条
/// （`is_heap == false` 的首轮 Peek），随后推进 cursor 并对包含首 chunk
/// 在内的全部 chunk 做堆序（`Sort`），再按头比较依次弹出。
fn drain_first_then_heap(
    mut chunks: Vec<LookupChunk>,
    blacklist: Option<&BTreeSet<String>>,
    dedup: bool,
) -> Vec<DictEntry> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    if let Some(first) = chunks.first_mut()
        && let Some(entry) = first.entries.first().cloned()
    {
        first.cursor = 1;
        emit_chunk_entry(entry, blacklist, dedup, &mut seen, &mut result);
    }
    while let Some(index) = best_lookup_chunk(&chunks) {
        let entry = chunks[index].entries[chunks[index].cursor].clone();
        chunks[index].cursor += 1;
        emit_chunk_entry(entry, blacklist, dedup, &mut seen, &mut result);
    }
    result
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
        self.lookup_inner(graph, start_pos, blacklist, limit, false, 0.0, 0)
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_chunks_from_table(
        &self,
        table: &Table,
        per_end: &storage::table::TableQueryResult,
        graph: &SyllableGraph,
        predict_word: bool,
        initial_credibility: f64,
        min_end_pos: usize,
        collector: &mut BTreeMap<i32, Vec<LookupChunk>>,
    ) {
        for (&end_pos, accessors) in per_end {
            for accessor in accessors {
                let credibility = initial_credibility + accessor.credibility();
                if accessor.extra_code().is_some() {
                    let mut accessor = accessor.clone();
                    while accessor.entry().is_some() {
                        let Some(extra) = accessor.extra_code().map(|code| code.to_vec()) else {
                            break;
                        };
                        let code = accessor.code();
                        let index_code_len = accessor.index_code().len();
                        if let Some((depth, matched_end)) =
                            match_extra_code(&extra, 0, graph, end_pos as usize, predict_word)
                            && (min_end_pos == 0 || matched_end >= min_end_pos)
                        {
                            let matching_code_size = index_code_len + depth;
                            let entry = self.to_dict_entry_with(
                                table,
                                &accessor,
                                Some(matching_code_size),
                                credibility,
                            );
                            let bucket = collector.entry(matched_end as i32).or_default();
                            let order = bucket.len();
                            bucket.push(LookupChunk {
                                entries: vec![entry],
                                cursor: 0,
                                order,
                                remaining_code_len: 0,
                                matching_code_size,
                                code_size: code.len(),
                            });
                        }
                        if !accessor.next() {
                            break;
                        }
                    }
                } else {
                    let code = accessor.code();
                    let index_code_len = accessor.index_code().len();
                    let mut accessor = accessor.clone();
                    let mut entries = Vec::new();
                    while accessor.entry().is_some() {
                        entries.push(self.to_dict_entry_with(
                            table,
                            &accessor,
                            Some(index_code_len),
                            credibility,
                        ));
                        if !accessor.next() {
                            break;
                        }
                    }
                    if !entries.is_empty() {
                        let bucket = collector.entry(end_pos).or_default();
                        let order = bucket.len();
                        bucket.push(LookupChunk {
                            entries,
                            cursor: 0,
                            order,
                            remaining_code_len: 0,
                            matching_code_size: index_code_len,
                            code_size: code.len(),
                        });
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn lookup_inner(
        &self,
        graph: &SyllableGraph,
        start_pos: usize,
        blacklist: Option<&BTreeSet<String>>,
        limit: usize,
        predict_word: bool,
        initial_credibility: f64,
        min_end_pos: usize,
    ) -> Option<BTreeMap<i32, Vec<DictEntry>>> {
        let mut collectors: BTreeMap<i32, Vec<LookupChunk>> = BTreeMap::new();
        // 条目文本要用产出它的那张表来解（扩展包有自己的字符串表）；
        // 各表 chunk 进入同一个 end_pos 收集器，由单一优先队列排序。
        for table in &self.tables {
            let Some(per_end) = table.query_with_min_end_pos(graph, start_pos, min_end_pos) else {
                continue;
            };
            self.collect_chunks_from_table(
                table,
                &per_end,
                graph,
                predict_word,
                initial_credibility,
                min_end_pos,
                &mut collectors,
            );
        }
        let mut result = BTreeMap::new();
        for (end, chunks) in collectors {
            let mut entries = drain_collector_chunks(chunks, blacklist);
            if limit != 0 {
                entries.truncate(limit);
            }
            if !entries.is_empty() {
                result.insert(end, entries);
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
        self.to_dict_entry_with(table, accessor, matching_code_size, accessor.credibility())
    }

    fn to_dict_entry_with(
        &self,
        table: &Table,
        accessor: &storage::TableAccessor,
        matching_code_size: Option<usize>,
        credibility: f64,
    ) -> DictEntry {
        let Some(entry) = accessor.entry() else {
            return DictEntry::default();
        };
        let code = accessor.code();
        // `DictEntryIterator::Peek`：
        //   weight = table_weight - log(1e8) + credibility
        // 这里得到的是 log 域表层权重，候选 quality 用 exp(weight)。
        let weight = f64::from(entry.weight) - LOG_WEIGHT_OFFSET + credibility;
        let matching_code_size = matching_code_size
            .map(|matched| matched.min(code.len()))
            .unwrap_or(code.len());
        DictEntry {
            text: table.get_entry_text(entry),
            matching_code_size,
            code,
            weight,
            quality_len: accessor.quality_len(),
            ..DictEntry::default()
        }
    }

    pub fn decode(&self, code: &[i32]) -> Vec<String> {
        code.iter()
            .map(|id| self.table().get_syllable_by_id(*id))
            .collect()
    }
}
