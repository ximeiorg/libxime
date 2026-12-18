//! 最小脚本翻译器：Table/Prism + Syllabifier -> 候选。
//!
//! 脚本翻译器的查询核心；尚未实现拼写提示、用户词典、
//! 多词典合并等完整行为。

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use algo::syllabifier::Syllabifier;
use config::Config;
use engine::candidate::{
    CandidatePtr, GraphSyllabifier, PhraseCandidate, PhraseEntry, SentenceCandidate,
    StaticSpansSyllabifier,
};
use engine::poet::{Grammar, Poet, WordGraph};
use engine::segmentation::Segmentation;
use engine::spans::Spans;
use engine::syllable::SyllableGraph;
use engine::translation::{DistinctTranslation, FifoTranslation, Translation};
use engine::translator::Translator;
use regex::Regex;
use storage::prism::Prism;

use crate::dictionary::Dictionary;
use crate::user_dictionary::{UserDictionary, UserPhraseMatch};

/// W1.7：引擎脚本翻译器与 Session 的共享资源——用户词典（`clone` 共享同一
/// 份 userdb 内存状态）与语法（造句用）；部署期创建、attach 回写、翻译器
/// 工厂捕获。
#[derive(Default)]
pub struct SharedResources {
    user_dict: Mutex<Option<UserDictionary>>,
    grammar: Mutex<Option<Arc<dyn Grammar + Send + Sync>>>,
}

impl SharedResources {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_user_dict(&self, user_dict: &UserDictionary) {
        *self.user_dict.lock().unwrap_or_else(|e| e.into_inner()) = Some(user_dict.clone());
    }

    pub fn set_grammar(&self, grammar: Arc<dyn Grammar + Send + Sync>) {
        *self.grammar.lock().unwrap_or_else(|e| e.into_inner()) = Some(grammar);
    }

    pub fn user_dict(&self) -> Option<UserDictionary> {
        self.user_dict
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn grammar(&self) -> Option<Arc<dyn Grammar + Send + Sync>> {
        self.grammar
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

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
    /// W1.7：用户词典/语法共享资源（部署期工厂注入）。
    resources: Option<Arc<SharedResources>>,
    /// C++ `TranslatorCommons::enable_sentence_`。
    enable_sentence: bool,
    /// C++ `TranslatorOptions::enable_word_completion_`（默认随 enable_completion）。
    enable_word_completion: bool,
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
            resources: None,
            enable_sentence: true,
            enable_word_completion: true,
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
        self.enable_sentence = config.get_bool(&key("enable_sentence")).unwrap_or(true);
        self.enable_word_completion = config
            .get_bool(&key("enable_word_completion"))
            .unwrap_or(self.enable_completion);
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

    /// 部署期工厂注入共享资源（用户词典/语法）。
    pub fn set_resources(&mut self, resources: Arc<SharedResources>) {
        self.resources = Some(resources);
    }
    /// C++ `dict->Lookup(syllable_graph, 0, &blacklist, predict_word)`：
    /// 系统词条候选（同一音节内按权重、跨码表主表在前，与参考实现一致）。
    fn translate_script_phrases(
        &self,
        input: &str,
        graph: &Arc<SyllableGraph>,
        offset: usize,
    ) -> Vec<CandidatePtr> {
        let Some(result) = self.dictionary.lookup(graph, 0, None) else {
            return Vec::new();
        };
        let mut groups: Vec<_> = result.into_iter().collect();
        groups.sort_by_key(|(end, _)| std::cmp::Reverse(*end));
        // preedit 注释：同 C++ `ScriptSyllabifier::GetPreeditString`，按候选
        // 自身的 code 路径反推音节边界（逐音节走图）。
        let delimiter = self.delimiters.chars().next().unwrap_or(' ');
        // C++ `full_code_length = end_of_input_ - start_`：段字符数。
        let full_code_length = input.chars().count().max(1) as f64;
        let phrase_syllabifier: Arc<dyn engine::candidate::PhraseSyllabifier> =
            Arc::new(GraphSyllabifier::new(Arc::clone(graph), offset));
        let mut candidates = Vec::new();
        for (end, entries) in groups {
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
                    graph,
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
                    .with_syllabifier(Arc::clone(&phrase_syllabifier)),
                );
                candidates.push(candidate);
            }
        }
        candidates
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
        let consumed = syllabifier.build_syllable_graph(input, &self.prism, &mut graph);
        if consumed == 0 {
            return None;
        }
        let graph = std::sync::Arc::new(graph);
        // C++ `ScriptTranslation::Evaluate`：系统词条候选。
        let system = self.translate_script_phrases(input, &graph, offset);
        // 用户词典音节图查询：`predict_word` 整串补全预测取深度 4。
        let predict_word = self.enable_word_completion && consumed == input.len();
        let predict_from_depth = if predict_word { 4 } else { 0 };
        let user_matches: BTreeMap<usize, Vec<UserPhraseMatch>> = if self.enable_user_dict
            && !self.user_dict_disabled_for(input)
            && let Some(user_dict) = self
                .resources
                .as_ref()
                .and_then(|resources| resources.user_dict())
        {
            user_dict.lookup_phrases(&graph, input, 0, 0, predict_from_depth, &self.delimiters)
        } else {
            BTreeMap::new()
        };
        let has_reliable_phrase = system.iter().any(|candidate| {
            candidate.candidate_type() == "phrase"
                && candidate.start() == 0
                && candidate.end() == offset + input.len()
        });
        let has_reliable_user_phrase =
            user_matches.iter().next_back().is_some_and(|(&end, list)| {
                end == consumed && list.first().is_some_and(|entry| !entry.predictive)
            });
        // C++ `Evaluate`：无严格匹配词且至少两个音节时造句；语法缺省时
        // Poet 照造句（只是无上下文加权）。仅注入了共享资源的实例造句：
        // 引擎组件链都有，Session 影子翻译器（lookup API/引擎兜底）无资源、
        // 保持纯词流。
        let mut sentences: Vec<CandidatePtr> = Vec::new();
        if self.resources.is_some()
            && self.enable_sentence
            && graph.edges.len() >= 2
            && !has_reliable_phrase
            && !has_reliable_user_phrase
        {
            let grammar = self.resources.as_ref().and_then(|r| r.grammar());
            if let Some(sentence) = make_sentence_candidate(
                &self.dictionary,
                input,
                &graph,
                grammar.as_ref().map(|g| &**g as &dyn Grammar),
                self.max_homophones,
                &self.preedit_format,
                &self.delimiters,
            ) {
                // C++ `Sentence` 的 quality_ 保持默认 0：`Extend` 只累加
                // entry weight，不设 quality。
                sentences.push(Arc::new(sentence));
            }
        }
        let delimiter = self.delimiters.chars().next().unwrap_or(' ');
        let merged = merge_script_candidates(
            system,
            user_matches,
            sentences,
            input.len(),
            self.initial_quality,
            &self.preedit_format,
            &self.comment_format,
            self.spelling_hints,
            self.always_show_comments,
            delimiter,
        );
        if merged.is_empty() {
            return None;
        }
        let mut translation = FifoTranslation::new();
        for candidate in merged {
            translation.append(candidate);
        }
        Some(Box::new(DistinctTranslation::new(Box::new(translation))))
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

/// 同 C++ `ScriptSyllabifier::GetPreeditString`：沿图路径切音节切片，音节间
/// 补分隔符，再过 preedit_format 规则。
pub fn sentence_preedit(
    input: &str,
    graph: &SyllableGraph,
    lengths: &[usize],
    rules: &[(Regex, String)],
    delimiters: &str,
) -> String {
    let delimiter = delimiters.chars().next().unwrap_or(' ');
    let mut out = String::new();
    let mut pos = 0usize;
    for &len in lengths {
        let span_end = (pos + len).min(input.len());
        while pos < span_end {
            let Some(edges) = graph.edges.get(&pos) else {
                break;
            };
            let Some((next, _)) = edges.iter().rev().find(|&(end, _)| *end <= span_end) else {
                break;
            };
            if !out.is_empty()
                && !out
                    .chars()
                    .last()
                    .is_some_and(|last| delimiters.contains(last))
            {
                out.push(delimiter);
            }
            out.push_str(&input[pos..*next]);
            pos = *next;
        }
        pos = span_end;
    }
    apply_format(rules, &out)
}

/// C++ `ScriptTranslation::MakeSentence`：音节图 + 词典词条构造 WordGraph，
/// Poet 造句；单词或空文本不出候选。
pub fn make_sentence_candidate(
    dictionary: &Dictionary,
    input: &str,
    graph: &Arc<SyllableGraph>,
    grammar: Option<&dyn Grammar>,
    max_homophones: usize,
    preedit_rules: &[(Regex, String)],
    delimiters: &str,
) -> Option<SentenceCandidate> {
    if input.len() < 2 {
        return None;
    }
    let mut word_graph = WordGraph::new();
    for start in 0..input.len() {
        if !graph.vertices.contains_key(&start) {
            continue;
        }
        let Some(buckets) = dictionary.lookup(graph, start, None) else {
            continue;
        };
        for (end, entries) in buckets {
            if end <= start as i32 {
                continue;
            }
            let target = word_graph
                .entry(start as i32)
                .or_default()
                .entry(end)
                .or_default();
            for entry in entries.into_iter().take(max_homophones) {
                let phrase_entry = PhraseEntry::from(&entry);
                target.push(phrase_entry);
            }
        }
    }
    let poet = Poet::new();
    // 与参考实现一致：造句时排除「一条词覆盖整句」。
    let sentence = poet.make_sentence_with_options(&word_graph, input.len(), grammar, true)?;
    if sentence.word_lengths.len() <= 1 || sentence.text.is_empty() {
        return None;
    }
    let preedit = sentence_preedit(
        input,
        graph,
        &sentence.word_lengths,
        preedit_rules,
        delimiters,
    );
    let mut candidate = SentenceCandidate::new();
    let mut end = 0usize;
    for (component, length) in sentence.components.iter().zip(&sentence.word_lengths) {
        end += *length;
        candidate.extend(component.clone(), end, sentence.weight);
    }
    candidate.set_quality(0.0);
    candidate.set_preedit(preedit);
    candidate.set_syllabifier(Arc::new(GraphSyllabifier::new(Arc::clone(graph), 0)));
    Some(candidate)
}

/// C++ `ScriptTranslation::PrepareCandidate` 的并集近似：系统词按终点分组、
/// 用户词按终点倒序、句候选置顶，按「长者优先、同长用户词优先（严格匹配
/// 例外）」交错合并。
#[allow(clippy::too_many_arguments)]
pub fn merge_script_candidates(
    system: Vec<CandidatePtr>,
    user_matches: BTreeMap<usize, Vec<UserPhraseMatch>>,
    sentences: Vec<CandidatePtr>,
    input_len: usize,
    initial_quality: f64,
    preedit_format: &[(Regex, String)],
    comment_format: &[(Regex, String)],
    spelling_hints: usize,
    always_show_comments: bool,
    delimiter: char,
) -> Vec<CandidatePtr> {
    struct SysGroup {
        key: usize,
        entries: Vec<CandidatePtr>,
        cursor: usize,
    }
    struct UserGroup {
        key: usize,
        entries: Vec<UserPhraseMatch>,
        cursor: usize,
    }
    let base = system.first().map_or(0, |candidate| candidate.start());
    let mut sys_groups: Vec<SysGroup> = Vec::new();
    for candidate in system {
        let key = candidate.end().saturating_sub(base);
        match sys_groups.last_mut() {
            Some(group) if group.key == key => group.entries.push(candidate),
            _ => sys_groups.push(SysGroup {
                key,
                entries: vec![candidate],
                cursor: 0,
            }),
        }
    }
    let mut user_groups: Vec<UserGroup> = user_matches
        .into_iter()
        .rev()
        .filter(|(_, list)| !list.is_empty())
        .map(|(key, entries)| UserGroup {
            key,
            entries,
            cursor: 0,
        })
        .collect();
    let full_code_length = input_len.max(1) as f64;
    let mut out = Vec::new();
    let mut emitted = 0usize;
    let mut sentence_iter = sentences.into_iter();
    let mut sys_idx = 0usize;
    let mut user_idx = 0usize;
    loop {
        if let Some(sentence) = sentence_iter.next() {
            out.push(sentence);
            emitted += 1;
            continue;
        }
        while sys_idx < sys_groups.len()
            && sys_groups[sys_idx].cursor >= sys_groups[sys_idx].entries.len()
        {
            sys_idx += 1;
        }
        while user_idx < user_groups.len()
            && user_groups[user_idx].cursor >= user_groups[user_idx].entries.len()
        {
            user_idx += 1;
        }
        let sys_len = sys_groups.get(sys_idx).map_or(0, |group| group.key);
        let user_len = user_groups.get(user_idx).map_or(0, |group| group.key);
        if user_len == 0 && sys_len == 0 {
            break;
        }
        let choose_user = if user_len > 0 {
            if user_len > sys_len {
                true
            } else if user_len == sys_len {
                if emitted >= 1 {
                    true
                } else {
                    let user_exact = user_groups.get(user_idx).is_some_and(|group| {
                        group.key == input_len
                            && group
                                .entries
                                .get(group.cursor)
                                .is_some_and(|entry| !entry.predictive)
                    });
                    let sys_exact = sys_groups.get(sys_idx).is_some_and(|group| {
                        group.key == input_len
                            && group
                                .entries
                                .get(group.cursor)
                                .is_some_and(|candidate| candidate.candidate_type() != "completion")
                    });
                    // C++ `prefer_user_phrase(bool, bool)`：仅当系统为严格匹配、
                    // 用户词不是时才让系统先出，其余情况用户词优先。
                    user_exact || !sys_exact
                }
            } else {
                false
            }
        } else {
            false
        };
        if choose_user {
            let group = &mut user_groups[user_idx];
            let entry = &group.entries[group.cursor];
            let quality =
                entry.weight.exp() + initial_quality + entry.quality_len / full_code_length;
            let preedit = apply_format(preedit_format, &entry.preedit_raw);
            let tokens: Vec<&str> = entry.code.split_whitespace().collect();
            let spelling = tokens.join(&delimiter.to_string());
            let comment = if tokens.len() <= spelling_hints
                && !spelling.is_empty()
                && (always_show_comments || spelling != preedit)
            {
                apply_format(comment_format, &spelling)
            } else {
                String::new()
            };
            let phrase_entry = PhraseEntry {
                text: entry.text.clone(),
                code: entry.code_ids.clone(),
                custom_code: entry.code.trim_end().to_string(),
                weight: entry.weight,
                quality_len: entry.quality_len,
                matching_code_size: if entry.predictive {
                    entry.code_ids.len()
                } else {
                    0
                },
                ..Default::default()
            };
            let mut candidate = PhraseCandidate::new(
                if entry.predictive {
                    "completion"
                } else {
                    "user_phrase"
                },
                base,
                base + entry.end_pos,
                phrase_entry,
            )
            .with_quality(quality)
            .with_code_string(entry.code.clone())
            .with_preedit(preedit);
            candidate.set_comment(comment);
            if !entry.vertices.is_empty() {
                candidate.set_syllabifier(Arc::new(StaticSpansSyllabifier::new(
                    Spans::from_vertices(entry.vertices.clone()),
                )));
            }
            let candidate: CandidatePtr = Arc::new(candidate);
            out.push(candidate);
            group.cursor += 1;
        } else {
            let group = &mut sys_groups[sys_idx];
            out.push(group.entries[group.cursor].clone());
            group.cursor += 1;
        }
        emitted += 1;
    }
    out
}
