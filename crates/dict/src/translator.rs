//! 最小脚本翻译器：Table/Prism + Syllabifier -> 候选。
//!
//! 脚本翻译器的查询核心；尚未实现拼写提示、用户词典、
//! 多词典合并等完整行为。

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use algo::syllabifier::Syllabifier;
use config::Config;
use engine::candidate::{CandidatePtr, GraphSyllabifier, PhraseCandidate, PhraseEntry};
use engine::segmentation::Segmentation;
use engine::syllable::SyllableGraph;
use engine::translation::{DistinctTranslation, FifoTranslation, Translation};
use engine::translator::Translator;
use regex::Regex;
use storage::prism::Prism;

use crate::dictionary::Dictionary;

/// 同时承载 `script_translator` 与 `table_translator` 两种查询语义：
/// `table_mode` 时走编码精确/前缀补全，否则走音节图查询。
pub struct ScriptTranslator {
    /// 与其它会话共用同一份码表（见 `dictionary::open_shared`）。
    dictionary: Arc<Dictionary>,
    prism: Arc<Prism<'static>>,
    initial_quality: f64,
    enable_completion: bool,
    strict_spelling: bool,
    delimiters: String,
    max_homophones: usize,
    spelling_hints: usize,
    always_show_comments: bool,
    enable_user_dict: bool,
    disable_user_dict_patterns: Vec<Regex>,
    tags: Vec<String>,
    table_mode: bool,
    max_phrase_length: usize,
    max_homographs: usize,
    preedit_format: Vec<(Regex, String)>,
    comment_format: Vec<(Regex, String)>,
    /// C++ `TranslatorOptions::blacklist_`（来自 `{namespace}/dictionary_exclude`）。
    blacklist: HashSet<String>,
    /// C++ `TranslatorOptions::contextual_suggestions_`。
    contextual_suggestions: bool,
    /// C++ `TranslatorOptions::max_sentences_`（clamp 到 1..=100）。
    max_sentences: i64,
    /// C++ `TranslatorOptions::sentence_cutoff_threshold_`。
    sentence_cutoff_threshold: f64,
    /// 创建实例的 namespace（无 `@` 时为 `translator`），仅用于自省/测试。
    name_space: String,
}

/// 读取 `xform/pattern/replacement/` 形式的格式化规则列表。
pub fn parse_format_list(config: &Config, key: &str) -> Vec<(Regex, String)> {
    config
        .get_list(key)
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .filter_map(|rule| {
                    let body = rule.strip_prefix("xform/")?.trim_end_matches('/');
                    let (pattern, replacement) = body.split_once('/')?;
                    Regex::new(pattern)
                        .ok()
                        .map(|pattern| (pattern, replacement.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// 依次套用格式化规则。
pub fn apply_format(rules: &[(Regex, String)], text: &str) -> String {
    let mut text = text.to_string();
    for (pattern, replacement) in rules {
        text = pattern
            .replace_all(&text, replacement.as_str())
            .into_owned();
    }
    text
}

impl ScriptTranslator {
    pub fn open(table_path: &Path, prism_path: &Path) -> Result<Self, std::io::Error> {
        Self::open_with_packs(table_path, prism_path, &[])
    }

    /// 打开主码表并挂上 `translator/packs` 里的扩展包。
    pub fn open_with_packs(
        table_path: &Path,
        prism_path: &Path,
        pack_paths: &[std::path::PathBuf],
    ) -> Result<Self, std::io::Error> {
        // 码表与镜像都走进程级缓存：多会话共享，不再每会话重复加载/泄漏一份。
        let dictionary =
            crate::dictionary::open_shared_with_packs(table_path, prism_path, pack_paths)?;
        let prism = crate::dictionary::open_shared_prism(prism_path)?;
        Ok(Self {
            dictionary,
            prism,
            initial_quality: 0.0,
            enable_completion: true,
            strict_spelling: false,
            delimiters: " ".to_string(),
            max_homophones: 1,
            spelling_hints: 0,
            always_show_comments: false,
            enable_user_dict: true,
            disable_user_dict_patterns: Vec::new(),
            tags: vec!["abc".to_string()],
            table_mode: false,
            max_phrase_length: 0,
            max_homographs: 0,
            preedit_format: Vec::new(),
            comment_format: Vec::new(),
            blacklist: HashSet::new(),
            contextual_suggestions: false,
            max_sentences: 1,
            sentence_cutoff_threshold: 0.1,
            name_space: "translator".to_string(),
        })
    }

    /// 以 `table_translator` 语义打开：编码精确查询 + 可选前缀补全。
    pub fn open_table(table_path: &Path, prism_path: &Path) -> Result<Self, std::io::Error> {
        Self::open_table_with_packs(table_path, prism_path, &[])
    }

    pub fn open_table_with_packs(
        table_path: &Path,
        prism_path: &Path,
        pack_paths: &[std::path::PathBuf],
    ) -> Result<Self, std::io::Error> {
        let mut translator = Self::open_with_packs(table_path, prism_path, pack_paths)?;
        translator.table_mode = true;
        Ok(translator)
    }

    pub fn is_table(&self) -> bool {
        self.table_mode
    }

    /// 读取默认 `translator/...` 配置（无 `@` 的 prescription，namespace 为
    /// `translator`）。与 Script/TableTranslator 构造函数一致。
    pub fn configure(&mut self, config: &Config) {
        self.configure_with_namespace(config, "translator");
    }

    /// 按 C++ `TranslatorOptions(Ticket)` 口径读取 `{namespace}/...` 配置。
    ///
    /// 无 `@` 的 prescription 由 C++ `Ticket` 映射到组件类型 `translator`，
    /// 因此本方法与 [`Self::configure`] 行为一致；`translator@foo` 则读
    /// `foo/*`，实现每个实例独立配置。
    pub fn configure_with_namespace(&mut self, config: &Config, namespace: &str) {
        self.name_space = namespace.to_string();
        let key = |field: &str| format!("{namespace}/{field}");
        let get_int = |field: &str, default: i64| config.get_int(&key(field)).unwrap_or(default);
        self.initial_quality = config.get_double(&key("initial_quality")).unwrap_or(0.0);
        self.enable_completion = config.get_bool(&key("enable_completion")).unwrap_or(true);
        self.strict_spelling = config.get_bool(&key("strict_spelling")).unwrap_or(false);
        self.max_homophones = get_int("max_homophones", 1).max(1) as usize;
        self.spelling_hints = get_int("spelling_hints", 0).max(0) as usize;
        self.always_show_comments = config
            .get_bool(&key("always_show_comments"))
            .unwrap_or(false);
        self.enable_user_dict = config.get_bool(&key("enable_user_dict")).unwrap_or(true);
        // C++ TranslatorOptions：先读 `{ns}/delimiter`，回退 `speller/delimiter`。
        if let Some(delimiters) = config
            .get_string(&key("delimiter"))
            .or_else(|| config.get_string("speller/delimiter"))
        {
            self.delimiters = delimiters;
        }
        // C++ TranslatorOptions：有 `tag` 则替换首个并理解 `tags` 为附加；
        // 否则清空默认 tags 再由 `tags` 完整覆盖；仍为空则回落 `abc`。
        let mut tags: Vec<String> = Vec::new();
        if let Some(tag) = config.get_string(&key("tag")) {
            tags.push(tag);
        }
        if let Some(list) = config.get_list(&key("tags")) {
            for item in list.iter() {
                if let Some(value) = item.as_value().and_then(|value| value.as_str()) {
                    tags.push(value.to_string());
                }
            }
        }
        self.tags = if tags.is_empty() {
            vec!["abc".to_string()]
        } else {
            tags
        };
        self.max_phrase_length = get_int("max_phrase_length", 0).max(0) as usize;
        self.preedit_format = parse_format_list(config, &key("preedit_format"));
        self.comment_format = parse_format_list(config, &key("comment_format"));
        let homographs_key = if namespace == "translator" {
            "table_translator/max_homographs".to_string()
        } else {
            format!("{namespace}/max_homographs")
        };
        self.max_homographs = config.get_int(&homographs_key).unwrap_or(0).max(0) as usize;
        self.disable_user_dict_patterns.clear();
        if let Some(patterns) = config.get_list(&key("disable_user_dict_for_patterns")) {
            for item in patterns.iter() {
                if let Some(pattern) = item.as_value().and_then(|value| value.as_str())
                    && let Ok(pattern) = Regex::new(pattern)
                {
                    self.disable_user_dict_patterns.push(pattern);
                }
            }
        }
        // TranslatorCommons 全字段。
        self.contextual_suggestions = config
            .get_bool(&key("contextual_suggestions"))
            .unwrap_or(false);
        self.max_sentences = config
            .get_int(&key("max_sentences"))
            .unwrap_or(1)
            .clamp(1, 100);
        self.sentence_cutoff_threshold = config
            .get_double(&key("sentence_cutoff_threshold"))
            .unwrap_or(0.1);
        self.blacklist.clear();
        if let Some(list) = config.get_list(&key("dictionary_exclude")) {
            for item in list.iter() {
                if let Some(word) = item.as_value().and_then(|value| value.as_str()) {
                    self.blacklist.insert(word.to_string());
                }
            }
        }
    }

    /// 创建实例的 namespace（无 `@` 时为 `translator`）。
    pub fn name_space(&self) -> &str {
        &self.name_space
    }

    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    pub fn blacklist(&self) -> &HashSet<String> {
        &self.blacklist
    }

    pub fn contextual_suggestions(&self) -> bool {
        self.contextual_suggestions
    }

    pub fn max_sentences(&self) -> i64 {
        self.max_sentences
    }

    pub fn sentence_cutoff_threshold(&self) -> f64 {
        self.sentence_cutoff_threshold
    }

    pub fn user_dict_disabled_for(&self, input: &str) -> bool {
        self.disable_user_dict_patterns
            .iter()
            .any(|pattern| pattern.is_match(input))
    }

    pub fn enable_user_dict(&self) -> bool {
        self.enable_user_dict
    }

    pub fn max_homophones(&self) -> usize {
        self.max_homophones
    }

    /// 取当前段文本与偏移；无命中 tag 的段返回 None。
    fn effective_input(&self, input: &str, segmentation: &Segmentation) -> Option<(String, usize)> {
        if segmentation.is_empty() || input.len() != segmentation.input().len() {
            return Some((input.to_string(), 0));
        }
        let segment = segmentation.segments().iter().find(|segment| {
            segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
        })?;
        match input.get(segment.start..segment.end.min(input.len())) {
            Some(text) => Some((text.to_string(), segment.start)),
            None => Some((input.to_string(), 0)),
        }
    }

    /// ：编码精确查询 + 前缀补全，候选类型 table/completion。
    fn translate_table(&mut self, input: &str, offset: usize) -> Option<Box<dyn Translation>> {
        let code = input
            .trim_end_matches(|ch| self.delimiters.contains(ch))
            .to_string();
        if code.is_empty() {
            return None;
        }
        Some(Box::new(DistinctTranslation::new(Box::new(
            TableEntryTranslation {
                dictionary: Arc::clone(&self.dictionary),
                code,
                predictive: self.enable_completion,
                offset,
                end: offset + input.len(),
                preedit: apply_format(&self.preedit_format, input),
                limit: 10,
                done: false,
                emitted: 0,
                max_homographs: self.max_homographs,
                initial_quality: self.initial_quality,
                comment_format: self.comment_format.clone(),
                blacklist: self.blacklist.clone(),
                cache: std::collections::VecDeque::new(),
            },
        ))))
    }
}

/// 码表翻译流：同 C++ `LazyTableTranslation` 的懒展开——expand_search
/// 首轮 limit 10，耗尽后 ×10 再查一轮；避免一次性全量展开把同文本
/// 从多条 key 路径重复取出。
struct TableEntryTranslation {
    dictionary: Arc<Dictionary>,
    code: String,
    predictive: bool,
    offset: usize,
    end: usize,
    preedit: String,
    limit: usize,
    done: bool,
    emitted: usize,
    max_homographs: usize,
    initial_quality: f64,
    comment_format: Vec<(Regex, String)>,
    blacklist: HashSet<String>,
    cache: std::collections::VecDeque<CandidatePtr>,
}

impl TableEntryTranslation {
    /// 缓存取空且未收尾时拉下一批（同 `FetchMoreTableEntries`）。
    fn fetch(&mut self) {
        if self.done || !self.cache.is_empty() {
            return;
        }
        let entries = if self.predictive {
            self.dictionary
                .lookup_words_limited(&self.code, true, self.limit)
        } else {
            self.dictionary.lookup_words(&self.code, false)
        };
        if self.predictive {
            if entries.len() < self.limit {
                self.done = true;
            } else {
                self.limit *= 10;
            }
        } else {
            self.done = true;
        }
        // 同 C++ `more.Skip(previous_entry_count)`：扩限重查从头返回，
        // 跳过已供给的前缀，避免同文本重复进菜单。
        let mut skip = self.emitted;
        for entry in entries {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            if self.max_homographs > 0 && self.emitted >= self.max_homographs {
                break;
            }
            // C++ `LookupWords(..., blacklist)`：被排除的词不进入候选。
            if self.blacklist.contains(&entry.text) {
                continue;
            }
            self.emitted += 1;
            let incomplete = entry.remaining_code_length > 0;
            let entry_code = self.dictionary.decode(&entry.code).join(" ");
            // 同 C++ `TableTranslation::Peek`：comment 取 entry 合成注释
            // （"~" + 剩余码），不是解码码。
            let comment = apply_format(&self.comment_format, &entry.comment);
            let quality =
                entry.weight.exp() + self.initial_quality + if incomplete { -1.0 } else { 0.0 };
            let phrase_entry = PhraseEntry::from(&entry);
            let mut candidate = PhraseCandidate::new(
                if incomplete { "completion" } else { "table" },
                self.offset,
                self.end,
                phrase_entry,
            )
            .with_quality(quality)
            .with_code_string(entry_code)
            .with_preedit(self.preedit.clone());
            candidate.set_comment(comment);
            self.cache.push_back(Arc::new(candidate));
        }
    }
}

impl Translation for TableEntryTranslation {
    fn next(&mut self) -> bool {
        self.cache.pop_front();
        self.fetch();
        !self.exhausted()
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        self.fetch();
        self.cache.front().cloned()
    }

    fn exhausted(&self) -> bool {
        self.cache.is_empty() && self.done
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        if exhausted {
            self.done = true;
        }
    }
}

impl Translator for ScriptTranslator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        let (effective_input, offset) = self.effective_input(input, segmentation)?;
        if self.table_mode {
            return self.translate_table(&effective_input, offset);
        }
        let input = effective_input.as_str();
        if !segmentation.is_empty()
            && !segmentation.segments().iter().any(|segment| {
                segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
            })
        {
            return None;
        }
        let mut syllabifier = Syllabifier::with_options(
            &self.delimiters,
            self.enable_completion,
            self.strict_spelling,
            None,
        );
        let mut graph = SyllableGraph::default();
        let built = syllabifier.build_syllable_graph(&effective_input, &self.prism, &mut graph);
        if built == 0 {
            return None;
        }
        let graph = std::sync::Arc::new(graph);
        let result = self.dictionary.lookup(&graph, 0, None)?;
        let mut groups: Vec<_> = result.into_iter().collect();
        groups.sort_by_key(|(end, _)| std::cmp::Reverse(*end));
        // preedit 注释：同 C++ `ScriptSyllabifier::GetPreeditString`，按候选
        // 自身的 code 路径反推音节边界（逐音节走图）。
        let delimiter = self.delimiters.chars().next().unwrap_or(' ');
        // C++ `full_code_length = end_of_input_ - start_`：段字符数。
        let full_code_length = input.chars().count().max(1) as f64;
        let phrase_syllabifier: std::sync::Arc<dyn engine::candidate::PhraseSyllabifier> =
            std::sync::Arc::new(GraphSyllabifier::new(std::sync::Arc::clone(&graph), offset));
        let mut translation = FifoTranslation::new();
        for (end, entries) in groups {
            // 不再按权重重排：顺序就是词典迭代顺序（同一音节内已按权重排好，
            // 跨码表时主表在前、扩展包在后），与参考实现一致。
            for entry in entries {
                // C++ `Lookup(..., &blacklist)`：dictionary_exclude 的词被排除。
                if self.blacklist.contains(&entry.text) {
                    continue;
                }
                // 脚本翻译器：
                //   quality = exp(weight) + initial_quality + quality_len / full_code_length
                let quality = entry.weight.exp()
                    + self.initial_quality
                    + entry.quality_len / full_code_length;
                let decoded = self.dictionary.decode(&entry.code);
                let code = decoded.join(" ");
                // preedit：沿候选 code 路径走图，音节切片用分隔符连接（同 C++
                // `GetPreeditString`）；comment：仅 `spelling_hints`/`always_show_comments`
                // 开启时给原始拼写（默认 hints=0 时为空）。
                let mut preedit_raw = String::new();
                let complete = syllabify_path(
                    &graph,
                    &entry.code,
                    end.max(0) as usize,
                    input,
                    delimiter,
                    &mut preedit_raw,
                );
                let preedit = if complete {
                    apply_format(&self.preedit_format, &preedit_raw)
                } else {
                    String::new()
                };
                let comment = if decoded.len() <= self.spelling_hints {
                    let spelling = code.clone();
                    if !spelling.is_empty() && (self.always_show_comments || spelling != preedit) {
                        spelling
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                let comment = apply_format(&self.comment_format, &comment);
                let candidate_type = if entry.remaining_code_length > 0 {
                    "completion"
                } else {
                    "phrase"
                };
                let phrase_entry = PhraseEntry::from(&entry);
                let candidate: CandidatePtr = Arc::new(
                    PhraseCandidate::new(
                        candidate_type,
                        offset,
                        offset + end as usize,
                        phrase_entry,
                    )
                    .with_quality(quality)
                    .with_code_string(code.clone())
                    .with_preedit(preedit)
                    .with_comment(comment)
                    .with_syllabifier(std::sync::Arc::clone(&phrase_syllabifier)),
                );
                translation.append(candidate);
            }
        }
        if translation.size() == 0 {
            None
        } else {
            Some(Box::new(DistinctTranslation::new(Box::new(translation))))
        }
    }
}

/// 沿候选 code 路径走图拼 preedit（同 C++ `syllabify_dfs`：code 驱动、
/// 终点倒序优先长拼写、带回溯），返回是否抵达 `target` 终点。
fn syllabify_path(
    graph: &SyllableGraph,
    code: &[i32],
    target: usize,
    input: &str,
    delimiter: char,
    out: &mut String,
) -> bool {
    struct Path<'a> {
        graph: &'a SyllableGraph,
        code: &'a [i32],
        target: usize,
        input: &'a str,
        delimiter: char,
    }
    fn dfs(path: &Path, depth: usize, pos: usize, out: &mut String) -> bool {
        if depth == path.code.len() {
            return pos == path.target;
        }
        let Some(ends) = path.graph.edges.get(&pos) else {
            return false;
        };
        for (&next, map) in ends.iter().rev() {
            if next > path.target || !map.contains_key(&path.code[depth]) {
                continue;
            }
            let mark = out.len();
            if !out.is_empty() {
                out.push(path.delimiter);
            }
            out.push_str(&path.input[pos..next]);
            if dfs(path, depth + 1, next, out) {
                return true;
            }
            out.truncate(mark);
        }
        false
    }
    let path = Path {
        graph,
        code,
        target,
        input,
        delimiter,
    };
    dfs(&path, 0, 0, out)
}
