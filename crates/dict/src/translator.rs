//! 最小脚本翻译器：Table/Prism + Syllabifier -> 候选。
//!
//! 脚本翻译器的查询核心；尚未实现拼写提示、用户词典、
//! 多词典合并等完整行为。

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::Path;
use std::sync::{Arc, Mutex};

use algo::algebra::Projection;
use algo::syllabifier::Syllabifier;
use config::Config;
use engine::candidate::{
    CandidatePtr, GraphSyllabifier, PhraseCandidate, PhraseEntry, SentenceCandidate,
    SentenceSyllabifier, StaticSpansSyllabifier,
};
use engine::charset_filter::{CharsetFilterTranslation, filter_text};
use engine::context::Context;
use engine::contextual::ContextualTranslation;
use engine::poet::{CompareStyle, Grammar, Poet, WordGraph};
use engine::segmentation::Segmentation;
use engine::spans::Spans;
use engine::syllable::{SpellingType, SyllableGraph};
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

    pub fn clear_grammar(&self) {
        *self.grammar.lock().unwrap_or_else(|e| e.into_inner()) = None;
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
    canonicalizer: Option<Projection>,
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
    /// 黑名单（来自 `{namespace}/dictionary_exclude`）。
    blacklist: HashSet<String>,
    /// 上下文建议开关（`{namespace}/contextual_suggestions`）。
    contextual_suggestions: bool,
    /// 句候选上限（clamp 到 1..=100）。
    max_sentences: i64,
    /// 句长截断阈值。
    sentence_cutoff_threshold: f64,
    /// W1.7：用户词典/语法共享资源（部署期工厂注入）。
    resources: Option<Arc<SharedResources>>,
    /// 学习词长上限（0 不限；`ScriptTranslator::max_word_length`）。
    max_word_length: i32,
    /// 核心词长分段上限（0 关闭；`ScriptTranslator::core_word_length`）。
    core_word_length: i32,
    /// 无主翻译命中时是否回退造句。
    enable_sentence: bool,
    /// 主翻译为补全词时，句候选插到补全前而不是替换。
    sentence_over_completion: bool,
    /// 主翻译/造句按 charset 过滤扩展 CJK（C++ `enable_charset_filter`）。
    enable_charset_filter: bool,
    /// 允许近邻纠错音节边（C++ `enable_correction`）。
    enable_correction: bool,
    /// 启用规则编码器派生词查询（`enable_encoder`）。
    enable_encoder: bool,
    /// 本轮翻译的 `extended_charset` 选项快照（`translate_in` 刷新）。
    extended_charset: bool,
    /// 句首 grammar 上下文（`contextual_suggestions` 时取 preceding）。
    preceding_text: String,
    /// 词级补全开关（默认随 enable_completion）。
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
                    let body = rule.strip_prefix("xform/")?.strip_suffix('/')?;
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
            canonicalizer: None,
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
            max_word_length: 0,
            core_word_length: 0,
            enable_sentence: true,
            sentence_over_completion: false,
            enable_charset_filter: false,
            enable_correction: false,
            enable_encoder: false,
            extended_charset: false,
            preceding_text: String::new(),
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

    /// 按 `{namespace}/...` 配置读取翻译选项。
    ///
    /// 无 `@` 的 prescription 落在组件类型 `translator` 下，因此本方法与
    /// [`Self::configure`] 行为一致；`translator@foo` 则读 `foo/*`，实现
    /// 每个实例独立配置。
    pub fn configure_with_namespace(&mut self, config: &Config, namespace: &str) {
        self.name_space = namespace.to_string();
        let key = |field: &str| format!("{namespace}/{field}");
        let get_int = |field: &str, default: i64| config.get_int(&key(field)).unwrap_or(default);
        self.initial_quality = config.get_double(&key("initial_quality")).unwrap_or(0.0);
        self.max_word_length = get_int("max_word_length", 0) as i32;
        self.core_word_length = get_int("core_word_length", 0) as i32;
        self.enable_completion = config.get_bool(&key("enable_completion")).unwrap_or(true);
        self.strict_spelling = config.get_bool(&key("strict_spelling")).unwrap_or(false);
        self.enable_correction = config.get_bool(&key("enable_correction")).unwrap_or(false);
        self.enable_encoder = config.get_bool(&key("enable_encoder")).unwrap_or(false);
        self.canonicalizer = None;
        if let Some(rules) = config.get_list(&key("canonicalize")) {
            let mut projection = Projection::new();
            if projection.load(rules) {
                self.canonicalizer = Some(projection);
            }
        }
        self.max_homophones = get_int("max_homophones", 1).max(1) as usize;
        self.spelling_hints = get_int("spelling_hints", 0).max(0) as usize;
        self.always_show_comments = config
            .get_bool(&key("always_show_comments"))
            .unwrap_or(false);
        self.enable_user_dict = config.get_bool(&key("enable_user_dict")).unwrap_or(true);
        // 分隔符：先读 `{ns}/delimiter`，回退 `speller/delimiter`。
        if let Some(delimiters) = config
            .get_string(&key("delimiter"))
            .or_else(|| config.get_string("speller/delimiter"))
        {
            self.delimiters = delimiters;
        }
        // 有 `tag` 则替换首个并理解 `tags` 为附加；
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
        self.sentence_over_completion = config
            .get_bool(&key("sentence_over_completion"))
            .unwrap_or(false);
        self.enable_charset_filter = config
            .get_bool(&key("enable_charset_filter"))
            .unwrap_or(false);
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
    ///
    /// 系统词条候选（同一音节内按权重、跨码表主表在前，与参考实现一致）。
    fn translate_script_phrases(
        &self,
        input: &str,
        graph: &Arc<SyllableGraph>,
        offset: usize,
        full_code_length: usize,
        predict_word: bool,
    ) -> Vec<CandidatePtr> {
        let Some(result) = self
            .dictionary
            .lookup_full(graph, 0, None, predict_word, 0.0, 0)
        else {
            return Vec::new();
        };
        let mut groups: Vec<_> = result.into_iter().collect();
        groups.sort_by_key(|(end, _)| std::cmp::Reverse(*end));
        // preedit 注释：按候选自身的 code 路径反推音节边界（逐音节走图）。
        let delimiter = self.delimiters.chars().next().unwrap_or(' ');
        // 段字符数（C++ `end_of_input_ - start_`，按完整上下文输入长度计）。
        let full_code_length = full_code_length.max(1) as f64;
        let phrase_syllabifier: Arc<dyn engine::candidate::PhraseSyllabifier> =
            Arc::new(GraphSyllabifier::new(Arc::clone(graph), offset));
        let mut candidates = Vec::new();
        let mut correction_count = 0usize;
        for (end, entries) in groups {
            for entry in entries {
                // dictionary_exclude 的词被排除。
                if self.blacklist.contains(&entry.text) {
                    continue;
                }
                if self.enable_correction
                    && is_correction_path(graph, &entry.code, end.max(0) as usize)
                {
                    correction_count += 1;
                    if correction_count > 4 {
                        continue;
                    }
                }
                // 脚本翻译器：
                //   quality = exp(weight) + initial_quality + quality_len / full_code_length
                let quality = entry.weight.exp()
                    + self.initial_quality
                    + entry.quality_len / full_code_length;
                let decoded = self.dictionary.decode(&entry.code);
                let code = decoded.join(" ");
                // preedit：沿候选 code 路径走图，音节切片用分隔符连接；
                // comment：仅 `spelling_hints`/`always_show_comments` 开启时
                // 给原始拼写（默认 hints=0 时为空）。
                let mut preedit_raw = String::new();
                let complete = syllabify_path(
                    graph,
                    &entry.code,
                    end.max(0) as usize,
                    input,
                    &self.delimiters,
                    &mut preedit_raw,
                );
                let preedit = if complete {
                    apply_format(&self.preedit_format, &preedit_raw)
                } else {
                    String::new()
                };
                let comment = if decoded.len() <= self.spelling_hints {
                    let spelling = decoded.join(&delimiter.to_string());
                    if !spelling.is_empty() && (self.always_show_comments || spelling != preedit) {
                        spelling
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                };
                let comment = apply_format(&self.comment_format, &comment);
                let candidate_type = if entry.is_predictive_match() {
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

    pub fn max_word_length(&self) -> i32 {
        self.max_word_length
    }

    pub fn core_word_length(&self) -> i32 {
        if self.max_word_length > 0 {
            self.core_word_length.min(self.max_word_length)
        } else {
            self.core_word_length
        }
    }

    /// 取当前段文本与偏移；无命中 tag 的段返回 None。
    fn effective_input(&self, input: &str, segmentation: &Segmentation) -> Option<(String, usize)> {
        if segmentation.is_empty() {
            return Some((input.to_string(), 0));
        }
        if input.len() != segmentation.input().len() {
            if segmentation.input().is_empty() {
                return Some((input.to_string(), 0));
            }
            let tags: Vec<&str> = self.tags.iter().map(String::as_str).collect();
            let segment = segmentation.segments().iter().find(|segment| {
                segment.status < engine::segmentation::SegmentStatus::Guess
                    && segment.has_any_tag_in(&tags)
                    && segmentation.input().get(segment.start..segment.end) == Some(input)
            })?;
            return Some((input.to_string(), segment.start));
        }
        let segment = segmentation.segments().iter().find(|segment| {
            segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
        })?;
        match input.get(segment.start..segment.end.min(input.len())) {
            Some(text) => Some((text.to_string(), segment.start)),
            None => Some((input.to_string(), 0)),
        }
    }

    /// 编码精确查询 + 前缀补全（候选类型 table/completion）；无候选时回退
    /// 造句（带前缀词条）、`sentence_over_completion` 时句候选插队，
    /// 空翻译不产出。
    fn translate_table(&mut self, input: &str, offset: usize) -> Option<Box<dyn Translation>> {
        let code = input
            .trim_end_matches(|ch| self.delimiters.contains(ch))
            .to_string();
        // 用户词典并入主翻译流，随 `enable_user_dict` 与 pattern 门控。
        let user_dict = if self.enable_user_dict && !self.user_dict_disabled_for(input) {
            self.resources
                .as_ref()
                .and_then(|resources| resources.user_dict())
        } else {
            None
        };
        let mut translation: Option<Box<dyn Translation>> = if code.is_empty() {
            None
        } else {
            Some(Box::new(TableEntryTranslation {
                dictionary: Arc::clone(&self.dictionary),
                user_dict,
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
                user_cache: std::collections::VecDeque::new(),
                user_constructed: false,
                user_done: false,
            }))
        };
        // C++ Query：主翻译包 charset 懒过滤，过滤后穷尽即丢弃
        // （句回退/插队之前）。
        let filter_by_charset = self.enable_charset_filter && !self.extended_charset;
        if filter_by_charset && let Some(source) = translation.take() {
            translation = Some(Box::new(CharsetFilterTranslation::new(source)));
        }
        if translation.as_ref().is_some_and(|link| link.exhausted()) {
            translation = None;
        }
        // `enable_sentence` 且主翻译为空时回退造句（带前缀词条）；
        // `sentence_over_completion` 且首候选是 completion 时句候选插到最前。
        if self.enable_sentence {
            let head = translation.as_mut().and_then(|link| link.peek());
            if head.is_none() {
                let stream = self.make_table_sentence(input, offset, true, filter_by_charset);
                if !stream.is_empty() {
                    translation = Some(Box::new(fifo_translation(stream)));
                }
            } else if self.sentence_over_completion
                && head.is_some_and(|candidate| candidate.candidate_type() == "completion")
            {
                let mut stream = self.make_table_sentence(input, offset, false, filter_by_charset);
                if let Some(sentence) = stream.drain(..).next()
                    && let Some(tail) = translation.take()
                {
                    translation = Some(Box::new(SentenceOverTranslation {
                        head: vec![sentence],
                        tail,
                    }));
                }
            }
        }
        // 收尾：空翻译不产出。
        let mut translation = translation?;
        translation.peek()?;
        Some(Box::new(DistinctTranslation::new(translation)))
    }

    /// Poet 造句；`include_prefix` 时
    /// 附带比输入短的前缀词条（同 `SentenceTranslation`：码长降序、同长
    /// 用户词优先）。Poet 不出句时前缀也不带出。
    fn make_table_sentence(
        &self,
        input: &str,
        offset: usize,
        include_prefix: bool,
        filter_charset: bool,
    ) -> Vec<CandidatePtr> {
        // 词图走 `prism CommonPrefixSearch`：只有输入内的完整匹配，没有
        // 补全边——图因此不带 completion 选项。
        let mut syllabifier =
            Syllabifier::with_options(&self.delimiters, false, self.strict_spelling, None);
        let mut graph = SyllableGraph::default();
        if syllabifier.build_syllable_graph(input, &self.prism, &mut graph) == 0 {
            return Vec::new();
        }
        retain_normal_spelling_edges(&mut graph);
        let graph = Arc::new(graph);
        let grammar = self
            .resources
            .as_ref()
            .and_then(|resources| resources.grammar());
        let user_dict = if self.enable_user_dict && !self.user_dict_disabled_for(input) {
            self.resources
                .as_ref()
                .and_then(|resources| resources.user_dict())
        } else {
            None
        };
        let word_graph = table_word_graph(
            &self.dictionary,
            input,
            &graph,
            self.max_homographs.max(1),
            filter_charset,
            &self.blacklist,
            user_dict.as_ref(),
            &self.delimiters,
            self.enable_encoder,
        );
        let poet = Poet::new();
        let Some(mut sentence) = poet
            .make_sentence_with_context_and_compare(
                &word_graph,
                graph.interpreted_length,
                &self.preceding_text,
                grammar.as_ref().map(|grammar| &**grammar as &dyn Grammar),
                true,
                CompareStyle::LeftAssociate,
            )
            .and_then(|sentence| {
                let code = sentence_code_string(&self.dictionary, &sentence);
                sentence_candidate_from_poet(
                    &sentence,
                    input,
                    &graph,
                    &self.preedit_format,
                    &self.delimiters,
                    code,
                    0,
                    false,
                    &[],
                )
            })
        else {
            return Vec::new();
        };
        // 同 `SentenceTranslation::PrepareSentence`：段偏移、`☯` 注释、
        // 按词长切音节的 syllabifier。
        sentence.offset(offset);
        sentence.set_comment(UNITY_SYMBOL);
        sentence.set_syllabifier(Arc::new(SentenceSyllabifier));
        let mut out = vec![Arc::new(sentence) as CandidatePtr];
        if include_prefix {
            out.extend(self.prefix_entry_candidates(input, offset, filter_charset));
        }
        out
    }

    /// 前缀词条：编码是输入的前缀，按码长降序、
    /// 同长用户词先于码表词（`PreferUserPhrase`）；质量取 `Phrase` 默认 0，
    /// preedit 是格式化后的输入前缀。
    fn prefix_entry_candidates(
        &self,
        input: &str,
        offset: usize,
        filter_charset: bool,
    ) -> Vec<CandidatePtr> {
        let user_dict = self
            .resources
            .as_ref()
            .and_then(|resources| resources.user_dict());
        let mut table_buckets: BTreeMap<usize, Vec<crate::user_dictionary::DictEntry>> =
            BTreeMap::new();
        let mut user_buckets: BTreeMap<usize, Vec<crate::user_dictionary::DictEntry>> =
            BTreeMap::new();
        for length in 1..=input.len() {
            let Some(key) = input.get(..length) else {
                continue;
            };
            let consumed = consume_trailing_delimiters(length, input, &self.delimiters);
            if consumed == 0 {
                continue;
            }
            let entries: Vec<_> = self
                .dictionary
                .lookup_words(key, false)
                .into_iter()
                .filter(|entry| !self.blacklist.contains(&entry.text))
                .filter(|entry| !filter_charset || filter_text(&entry.text))
                .collect();
            if !entries.is_empty() {
                table_buckets.entry(consumed).or_default().extend(entries);
            }
            if let Some(user_dict) = &user_dict {
                let entries: Vec<_> = user_dict
                    .lookup_words(key, false)
                    .into_iter()
                    .filter(|entry| !filter_charset || filter_text(&entry.text))
                    .collect();
                if !entries.is_empty() {
                    user_buckets.entry(consumed).or_default().extend(entries);
                }
            }
        }
        let mut out = Vec::new();
        loop {
            let user_len = user_buckets.keys().next_back().copied().unwrap_or(0);
            let table_len = table_buckets.keys().next_back().copied().unwrap_or(0);
            if user_len == 0 && table_len == 0 {
                break;
            }
            let (buckets, key, is_user) = if user_len > 0 && user_len >= table_len {
                (&mut user_buckets, user_len, true)
            } else {
                (&mut table_buckets, table_len, false)
            };
            let Some(mut entries) = buckets.remove(&key) else {
                break;
            };
            let Some(entry) = entries.first().cloned() else {
                break;
            };
            entries.remove(0);
            if !entries.is_empty() {
                buckets.insert(key, entries);
            }
            let Some(prefix) = input.get(..key) else {
                break;
            };
            let candidate = PhraseCandidate::new(
                if is_user { "user_table" } else { "table" },
                offset,
                offset + key,
                PhraseEntry::from(&entry),
            )
            .with_preedit(apply_format(&self.preedit_format, prefix));
            out.push(Arc::new(candidate) as CandidatePtr);
        }
        out
    }
}

/// 码表翻译流：懒展开——expand_search 首轮 limit 10，耗尽后 ×10 再查一轮；
/// 避免一次性全量展开把同文本从多条 key 路径重复取出。
struct TableEntryTranslation {
    dictionary: Arc<Dictionary>,
    /// 用户词典侧；`enable_user_dict` + pattern 门控后注入。
    user_dict: Option<UserDictionary>,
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
    user_cache: std::collections::VecDeque<CandidatePtr>,
    /// 用户缓存队首是否为 encoder 派生词（C++ `is_constructed`）。
    user_constructed: bool,
    user_done: bool,
}

impl TableEntryTranslation {
    /// 缓存取空且未收尾时拉下一批。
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
        // 扩限重查从头返回，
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
            // 被排除的词不进入候选。
            if self.blacklist.contains(&entry.text) {
                continue;
            }
            self.emitted += 1;
            let incomplete = entry.remaining_code_length > 0;
            let entry_code = self.dictionary.decode(&entry.code).join(" ");
            // comment 取 entry 合成注释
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

    /// 用户词查询：精确 + 前缀扩展一次取齐（Rust 用户词典查询无
    /// limit/resume key，扩展上限只是性能优化）。
    fn fetch_user(&mut self) {
        if self.user_done || !self.user_cache.is_empty() {
            return;
        }
        self.user_done = true;
        let Some(user_dict) = &self.user_dict else {
            return;
        };
        // C++ `LazyTableTranslation::FetchUserPhrases` 先取精确条目（含
        // encoder 派生词，注释为 `☯`），命中才短路预测查询；派生词不参与
        // 预测补全。`lookup_words(code, false)` 扫普通 + 派生精确前缀，
        // `lookup_words(code, true)` 只扫普通补全。
        let entries = {
            let exact = user_dict.lookup_words(&self.code, false);
            if exact.is_empty() {
                user_dict.lookup_words(&self.code, true)
            } else {
                exact
            }
        };
        for (index, entry) in entries.into_iter().enumerate() {
            let incomplete = entry.remaining_code_length > 0;
            if index == 0 {
                self.user_constructed = entry.constructed;
            }
            // 用户词条不走主词典 code ids（`entry.code` 为空），编码取
            // userdb 存储串（C++ `Phrase` 的 `code()` 对用户词同样返回
            // 音节串），否则提交学习侧拿不到编码。
            let entry_code = if entry.code.is_empty() {
                entry.custom_code.clone()
            } else {
                self.dictionary.decode(&entry.code).join(" ")
            };
            let comment = apply_format(&self.comment_format, &entry.comment);
            // 用户分支：质量 +0.5。
            let quality = entry.weight.exp()
                + self.initial_quality
                + if incomplete { -1.0 } else { 0.0 }
                + 0.5;
            let phrase_entry = PhraseEntry::from(&entry);
            let mut candidate = PhraseCandidate::new(
                if incomplete {
                    "completion"
                } else {
                    "user_table"
                },
                self.offset,
                self.end,
                phrase_entry,
            )
            .with_quality(quality)
            .with_code_string(entry_code)
            .with_preedit(self.preedit.clone());
            candidate.set_comment(comment);
            self.user_cache.push_back(Arc::new(candidate));
        }
    }

    /// 码表精确且用户词未完成时码表优先，否则用户词优先；无 encoder，
    /// 构造恒为假。
    fn prefer_user(&self) -> bool {
        let Some(user) = self.user_cache.front() else {
            return false;
        };
        let Some(table) = self.cache.front() else {
            return true;
        };
        // C++ `PreferUserPhrase`：码表精确且（用户补全或构造词）时码表优先。
        !(table.candidate_type() == "table"
            && (user.candidate_type() == "completion" || self.user_constructed))
    }
}

impl Translation for TableEntryTranslation {
    fn next(&mut self) -> bool {
        self.fetch();
        self.fetch_user();
        // 推进当前偏好的一侧。
        if self.prefer_user() {
            self.user_cache.pop_front();
            self.user_constructed = false;
        } else {
            self.cache.pop_front();
            self.fetch();
        }
        !self.exhausted()
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        self.fetch();
        self.fetch_user();
        // 按 `PreferUserPhrase` 取偏好侧头部。
        let user = self.user_cache.front().cloned();
        let table = self.cache.front().cloned();
        match (user, table) {
            (Some(user), Some(_)) if self.prefer_user() => Some(user),
            (Some(user), None) => Some(user),
            (_, table) => table,
        }
    }

    fn exhausted(&self) -> bool {
        self.cache.is_empty() && self.user_cache.is_empty() && self.done && self.user_done
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        if exhausted {
            self.done = true;
            self.user_done = true;
        }
    }
}

/// 码表句候选的注释。
const UNITY_SYMBOL: &str = " \u{262f} ";

/// 惰性合并：头部是先备好的句候选，尾部是码表翻译流。
struct SentenceOverTranslation {
    head: Vec<CandidatePtr>,
    tail: Box<dyn Translation>,
}

impl Translation for SentenceOverTranslation {
    fn next(&mut self) -> bool {
        if !self.head.is_empty() {
            self.head.remove(0);
            return true;
        }
        self.tail.next()
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if !self.head.is_empty() {
            return self.head.first().cloned();
        }
        self.tail.peek()
    }

    fn exhausted(&self) -> bool {
        self.head.is_empty() && self.tail.exhausted()
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        if exhausted {
            self.head.clear();
            self.tail.set_exhausted(true);
        }
    }
}

fn fifo_translation(candidates: Vec<CandidatePtr>) -> FifoTranslation {
    let mut translation = FifoTranslation::new();
    for candidate in candidates {
        translation.append(candidate);
    }
    translation
}

/// 从 `pos` 起跳过尾部定界符。
fn consume_trailing_delimiters(mut pos: usize, input: &str, delimiters: &str) -> usize {
    while let Some(rest) = input.get(pos..) {
        let Some(ch) = rest.chars().next() else {
            break;
        };
        if !delimiters.contains(ch) {
            break;
        }
        pos += ch.len_utf8();
    }
    pos
}

/// 词图只保留普通拼写边：每个匹配还要经精确匹配 + 普通拼写过滤，
/// 缩写/简拼边不进图。
pub fn retain_normal_spelling_edges(graph: &mut SyllableGraph) {
    graph.edges.values_mut().for_each(|ends| {
        ends.retain(|_, spellings| {
            spellings
                .values()
                .any(|props| props.spelling_type <= SpellingType::NormalSpelling)
        });
    });
    graph.edges.retain(|_, ends| !ends.is_empty());
    // 码表查询走 indices，同口径过滤。
    graph.indices.values_mut().for_each(|index| {
        index.retain(|_, spellings| {
            spellings.retain(|props| props.spelling_type <= SpellingType::NormalSpelling);
            !spellings.is_empty()
        });
    });
}

impl ScriptTranslator {
    /// C++ `ScriptTranslator::Query` 把 `end_of_input_` 取为
    /// `engine_->context()->input().length()`（完整上下文输入长度），
    /// 而非当前活动段/截断到 caret 的输入。quality 分母、整串词预测判定
    /// 都以此为基准。
    fn translate_with_end_of_input(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
        end_of_input: Option<usize>,
    ) -> Option<Box<dyn Translation>> {
        let (effective_input, offset) = self.effective_input(input, segmentation)?;
        if self.table_mode {
            return self.translate_table(&effective_input, offset);
        }
        let input = effective_input.as_str();
        let end_of_input = end_of_input.unwrap_or(offset + input.len());
        let full_code_length = end_of_input.saturating_sub(offset).max(1);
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
            self.canonicalizer.as_mut(),
        );
        if self.enable_correction {
            syllabifier.enable_correction(algo::corrector::NearSearchCorrector::new());
        }
        let mut graph = SyllableGraph::default();
        let consumed = syllabifier.build_syllable_graph(input, &self.prism, &mut graph);
        if consumed == 0 {
            return None;
        }
        let graph = std::sync::Arc::new(graph);
        // 整串补全预测：判定 `start_ + consumed == end_of_input_`。
        let predict_word = self.enable_word_completion && offset + consumed == end_of_input;
        // 系统词条候选。
        let system =
            self.translate_script_phrases(input, &graph, offset, full_code_length, predict_word);
        // 用户词典音节图查询：`predict_word` 整串补全预测取深度 4。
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
                && candidate.start() == offset
                && candidate.end() == offset + consumed
        });
        let has_reliable_user_phrase =
            user_matches.iter().next_back().is_some_and(|(&end, list)| {
                end == consumed && list.first().is_some_and(|entry| !entry.predictive)
            });
        // 无严格匹配词且至少两个音节时造句；语法缺省时 Poet 照造句（只是
        // 无上下文加权）。仅注入了共享资源的实例造句：
        // 引擎组件链都有，Session 影子翻译器（lookup API/引擎兜底）无资源、
        // 保持纯词流。
        let mut sentences: Vec<CandidatePtr> = Vec::new();
        // 脚本翻译器恒造句；`enable_sentence` 仅码表翻译器读取。
        if self.resources.is_some()
            && graph.edges.len() >= 2
            && !has_reliable_phrase
            && !has_reliable_user_phrase
        {
            let grammar = self.resources.as_ref().and_then(|r| r.grammar());
            let grammar = grammar.as_ref().map(|g| &**g as &dyn Grammar);
            if self.max_sentences > 1 {
                for sentence in make_sentence_candidates(
                    &self.dictionary,
                    input,
                    &graph,
                    grammar,
                    self.max_homophones,
                    &self.preedit_format,
                    &self.delimiters,
                    false,
                    self.max_sentences as usize,
                    self.sentence_cutoff_threshold,
                    &self.preceding_text,
                    Some(&self.blacklist),
                    self.spelling_hints,
                    self.always_show_comments,
                    &self.comment_format,
                ) {
                    let mut sentence = sentence;
                    // C++ `ScriptTranslation`：句候选 `sentence->Offset(start_)`。
                    sentence.offset(offset);
                    sentences.push(Arc::new(sentence));
                }
            } else if let Some(sentence) = make_sentence_candidate_with_context(
                &self.dictionary,
                input,
                &graph,
                grammar,
                self.max_homophones,
                &self.preedit_format,
                &self.delimiters,
                false,
                &self.preceding_text,
                CompareStyle::Weight,
                Some(&self.blacklist),
                self.spelling_hints,
                self.always_show_comments,
                &self.comment_format,
            ) {
                // 句候选 quality 保持默认 0：`Extend` 只累加 entry weight，
                // 不设 quality。
                let mut sentence = sentence;
                sentence.offset(offset);
                sentences.push(Arc::new(sentence));
            }
        }
        let delimiter = self.delimiters.chars().next().unwrap_or(' ');
        let merged = merge_script_candidates(
            system,
            user_matches,
            sentences,
            full_code_length,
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

impl Translator for ScriptTranslator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        self.translate_with_end_of_input(input, segmentation, None)
    }

    /// C++ `ContextualWeighted`：`contextual_suggestions` 开启且有语法时，
    /// 把翻译包进上下文重排；preceding 为空（C++ `GetPrecedingText`）不包。
    fn translate_in(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
        context: &Context,
    ) -> Option<Box<dyn Translation>> {
        self.extended_charset = context.get_option("extended_charset");
        let preceding = if self.contextual_suggestions {
            let tags: Vec<&str> = self.tags.iter().map(String::as_str).collect();
            // 当前正在翻译的段（尚未翻译的第一个匹配段）；已确认/已选前缀
            // 段不参与 `GetPrecedingText(segment.start)`，否则多段组合里会
            // 错误取到首段或整串。
            let segment = segmentation
                .segments()
                .iter()
                .find(|segment| {
                    segment.status < engine::segmentation::SegmentStatus::Guess
                        && segment.has_any_tag_in(&tags)
                })
                .or_else(|| {
                    segmentation
                        .segments()
                        .iter()
                        .find(|segment| segment.has_any_tag_in(&tags))
                });
            match segment {
                Some(segment) if segment.start > 0 => {
                    // `Engine::compose` 在翻译期间把组合暂时移出 context，
                    // 因此从本次传入的工作 `segmentation` 取已确认前缀文本。
                    Some(segmentation.get_text_before(segment.start))
                }
                Some(_) => Some(
                    context
                        .commit_history()
                        .last()
                        .map(|record| record.text.clone())
                        .unwrap_or_default(),
                ),
                None => None,
            }
        } else {
            Some(String::new())
        };
        self.preceding_text = preceding.clone().unwrap_or_default();
        let translation =
            self.translate_with_end_of_input(input, segmentation, Some(context.input().len()));
        self.preceding_text.clear();
        let translation = translation?;
        if !self.contextual_suggestions {
            return Some(translation);
        }
        let Some(grammar) = self
            .resources
            .as_ref()
            .and_then(|resources| resources.grammar())
        else {
            return Some(translation);
        };
        let preceding = preceding?;
        if preceding.is_empty() {
            return Some(translation);
        }
        // C++ `ContextualWeighted` 收到的是 `Query` 的段输入切片
        // （`segments->input().substr(segment.start, len)`），`is_rear`
        // 以它为准，不能用整串 segmentation input。
        Some(Box::new(ContextualTranslation::new(
            translation,
            input.to_string(),
            preceding,
            grammar,
        )))
    }
}

/// 沿候选 code 路径走图拼 preedit（code 驱动、
/// 终点倒序优先长拼写、带回溯），返回是否抵达 `target` 终点。
fn syllabify_path(
    graph: &SyllableGraph,
    code: &[i32],
    target: usize,
    input: &str,
    delimiters: &str,
    out: &mut String,
) -> bool {
    struct Path<'a> {
        graph: &'a SyllableGraph,
        code: &'a [i32],
        target: usize,
        input: &'a str,
        delimiters: &'a str,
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
            if !out.is_empty()
                && !path
                    .delimiters
                    .contains(out.chars().last().unwrap_or_default())
            {
                out.push(path.delimiters.chars().next().unwrap_or(' '));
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
        delimiters,
    };
    dfs(&path, 0, 0, out)
}

/// 判断候选编码路径上是否含近邻纠错音节边（C++ `ScriptSyllabifier::IsCorrection`）。
fn is_correction_path(graph: &SyllableGraph, code: &[i32], target: usize) -> bool {
    fn dfs(
        graph: &SyllableGraph,
        code: &[i32],
        depth: usize,
        pos: usize,
        target: usize,
    ) -> Option<bool> {
        if depth == code.len() {
            return (pos == target).then_some(false);
        }
        let edges = graph.edges.get(&pos)?;
        for (&end, spellings) in edges.iter().rev() {
            let end_pos = end;
            if end_pos > target {
                continue;
            }
            let Some(props) = spellings.get(&code[depth]) else {
                continue;
            };
            if let Some(found) = dfs(graph, code, depth + 1, end_pos, target) {
                return Some(props.is_correction || found);
            }
        }
        None
    }
    dfs(graph, code, 0, 0, target).unwrap_or(false)
}

/// 沿图路径切音节切片，音节间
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

/// 音节图 + 词典词条构造 Poet 使用的 WordGraph。
#[allow(clippy::too_many_arguments)]
fn table_word_graph(
    dictionary: &Dictionary,
    input: &str,
    graph: &Arc<SyllableGraph>,
    max_homographs: usize,
    filter_charset: bool,
    blacklist: &HashSet<String>,
    user_dict: Option<&UserDictionary>,
    delimiters: &str,
    encode_phrases: bool,
) -> WordGraph {
    let mut word_graph = WordGraph::new();
    let limit = max_homographs.max(1);
    if let Some(user_dict) = user_dict {
        for &start in graph.vertices.keys() {
            let matches = user_dict.lookup_phrases(graph, input, start, 0, 0, delimiters);
            for (end, entries) in matches {
                if end <= start {
                    continue;
                }
                let bucket = word_graph
                    .entry(start as i32)
                    .or_default()
                    .entry(end as i32)
                    .or_default();
                for entry in entries
                    .into_iter()
                    .filter(|entry| !(filter_charset && !filter_text(&entry.text)))
                    .take(limit.saturating_sub(bucket.len()))
                {
                    bucket.push(PhraseEntry {
                        text: entry.text.clone(),
                        code: entry.code_ids.clone(),
                        custom_code: entry.code.trim_end().to_string(),
                        weight: entry.weight,
                        quality_len: entry.quality_len,
                        ..Default::default()
                    });
                }
            }
        }
        if encode_phrases {
            for &start in graph.vertices.keys() {
                let matches =
                    user_dict.lookup_encoded_phrases(graph, input, start, 0, 0, delimiters);
                for (end, entries) in matches {
                    if end <= start {
                        continue;
                    }
                    if word_graph
                        .get(&(start as i32))
                        .and_then(|buckets| buckets.get(&(end as i32)))
                        .is_some_and(|bucket| !bucket.is_empty())
                    {
                        continue;
                    }
                    let bucket = word_graph
                        .entry(start as i32)
                        .or_default()
                        .entry(end as i32)
                        .or_default();
                    for entry in entries
                        .into_iter()
                        .filter(|entry| !(filter_charset && !filter_text(&entry.text)))
                        .take(limit.saturating_sub(bucket.len()))
                    {
                        bucket.push(PhraseEntry {
                            text: entry.text.clone(),
                            code: entry.code_ids.clone(),
                            custom_code: entry.code.trim_end().to_string(),
                            weight: entry.weight,
                            quality_len: entry.quality_len,
                            ..Default::default()
                        });
                    }
                }
            }
        }
    }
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
            let bucket = word_graph
                .entry(start as i32)
                .or_default()
                .entry(end)
                .or_default();
            let remain = limit.saturating_sub(bucket.len());
            if remain == 0 {
                continue;
            }
            for entry in entries
                .into_iter()
                .filter(|entry| {
                    !blacklist.contains(&entry.text)
                        && !(filter_charset && !filter_text(&entry.text))
                })
                .take(remain)
            {
                bucket.push(PhraseEntry::from(&entry));
            }
        }
    }
    word_graph
}

fn poet_word_graph(
    dictionary: &Dictionary,
    input: &str,
    graph: &Arc<SyllableGraph>,
    max_homophones: usize,
    filter_charset: bool,
    blacklist: Option<&HashSet<String>>,
) -> WordGraph {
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
            for entry in entries
                .into_iter()
                .filter(|entry| {
                    !blacklist.is_some_and(|blacklist| blacklist.contains(&entry.text))
                        && !(filter_charset && !filter_text(&entry.text))
                })
                .take(max_homophones)
            {
                let phrase_entry = PhraseEntry::from(&entry);
                target.push(phrase_entry);
            }
        }
    }
    word_graph
}

#[allow(clippy::too_many_arguments)]
fn sentence_candidate_from_poet(
    sentence: &engine::poet::Sentence,
    input: &str,
    graph: &Arc<SyllableGraph>,
    preedit_rules: &[(Regex, String)],
    delimiters: &str,
    code_string: String,
    spelling_hints: usize,
    always_show_comments: bool,
    comment_format: &[(Regex, String)],
) -> Option<SentenceCandidate> {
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
    let preedit_text = preedit.clone();
    candidate.set_preedit(preedit);
    let tokens: Vec<&str> = code_string.split_whitespace().collect();
    let delimiter = delimiters.chars().next().unwrap_or(' ').to_string();
    let spelling = tokens.join(&delimiter);
    let comment = if !tokens.is_empty()
        && tokens.len() <= spelling_hints
        && (always_show_comments || spelling != preedit_text)
    {
        apply_format(comment_format, &spelling)
    } else {
        String::new()
    };
    candidate.set_comment(comment);
    candidate.set_code_string(code_string);
    candidate.set_syllabifier(Arc::new(GraphSyllabifier::new(Arc::clone(graph), 0)));
    Some(candidate)
}

fn sentence_code_string(dictionary: &Dictionary, sentence: &engine::poet::Sentence) -> String {
    let mut syllables = Vec::new();
    for component in &sentence.components {
        syllables.extend(dictionary.decode(&component.code));
    }
    syllables.join(" ")
}

/// 音节图 + 词典词条构造 WordGraph，
/// Poet 造句；单词或空文本不出候选。
#[allow(clippy::too_many_arguments)]
pub fn make_sentence_candidate(
    dictionary: &Dictionary,
    input: &str,
    graph: &Arc<SyllableGraph>,
    grammar: Option<&dyn Grammar>,
    max_homophones: usize,
    preedit_rules: &[(Regex, String)],
    delimiters: &str,
    filter_charset: bool,
) -> Option<SentenceCandidate> {
    make_sentence_candidate_with_context(
        dictionary,
        input,
        graph,
        grammar,
        max_homophones,
        preedit_rules,
        delimiters,
        filter_charset,
        "",
        CompareStyle::Weight,
        None,
        0,
        false,
        &[],
    )
}

/// 带 grammar preceding 上下文的单句造句。
#[allow(clippy::too_many_arguments)]
pub fn make_sentence_candidate_with_context(
    dictionary: &Dictionary,
    input: &str,
    graph: &Arc<SyllableGraph>,
    grammar: Option<&dyn Grammar>,
    max_homophones: usize,
    preedit_rules: &[(Regex, String)],
    delimiters: &str,
    filter_charset: bool,
    preceding_text: &str,
    compare: CompareStyle,
    blacklist: Option<&HashSet<String>>,
    spelling_hints: usize,
    always_show_comments: bool,
    comment_format: &[(Regex, String)],
) -> Option<SentenceCandidate> {
    if input.len() < 2 {
        return None;
    }
    let word_graph = poet_word_graph(
        dictionary,
        input,
        graph,
        max_homophones,
        filter_charset,
        blacklist,
    );
    let poet = Poet::new();
    // 与参考实现一致：造句时排除「一条词覆盖整句」；目标长度取音节图已
    // 解释长度（C++ `interpreted_length`），未解释完的残余不参与造句。
    let sentence = poet.make_sentence_with_context_and_compare(
        &word_graph,
        graph.interpreted_length,
        preceding_text,
        grammar,
        true,
        compare,
    )?;
    let code = sentence_code_string(dictionary, &sentence);
    sentence_candidate_from_poet(
        &sentence,
        input,
        graph,
        preedit_rules,
        delimiters,
        code,
        spelling_hints,
        always_show_comments,
        comment_format,
    )
}

/// 多句候选（`max_sentences > 1`）：Beam 搜索取 top-k，按
/// `sentence_cutoff_threshold` 逐条截断。
#[allow(clippy::too_many_arguments)]
pub fn make_sentence_candidates(
    dictionary: &Dictionary,
    input: &str,
    graph: &Arc<SyllableGraph>,
    grammar: Option<&dyn Grammar>,
    max_homophones: usize,
    preedit_rules: &[(Regex, String)],
    delimiters: &str,
    filter_charset: bool,
    max_sentences: usize,
    cutoff_threshold: f64,
    preceding_text: &str,
    blacklist: Option<&HashSet<String>>,
    spelling_hints: usize,
    always_show_comments: bool,
    comment_format: &[(Regex, String)],
) -> Vec<SentenceCandidate> {
    if input.len() < 2 || max_sentences == 0 {
        return Vec::new();
    }
    let word_graph = poet_word_graph(
        dictionary,
        input,
        graph,
        max_homophones,
        filter_charset,
        blacklist,
    );
    let poet = Poet::new();
    poet.make_sentences_with_grammar(
        &word_graph,
        graph.interpreted_length,
        preceding_text,
        max_sentences,
        cutoff_threshold,
        grammar,
    )
    .iter()
    .filter_map(|sentence| {
        let code = sentence_code_string(dictionary, sentence);
        sentence_candidate_from_poet(
            sentence,
            input,
            graph,
            preedit_rules,
            delimiters,
            code,
            spelling_hints,
            always_show_comments,
            comment_format,
        )
    })
    .collect()
}

/// 并集近似：系统词按终点分组、用户词按终点倒序、句候选置顶，按「长者
/// 优先、同长用户词优先（严格匹配例外）」交错合并。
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
                    // 仅当系统为严格匹配、用户词不是时才让系统先出，
                    // 其余情况用户词优先。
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

#[cfg(test)]
mod tests {
    use super::*;
    use engine::syllable::SpellingProperties;

    #[test]
    fn syllabify_path_keeps_existing_separator_without_extra_space() {
        let mut graph = SyllableGraph::default();
        graph
            .edges
            .entry(0)
            .or_default()
            .entry(3)
            .or_default()
            .insert(1, SpellingProperties::default());
        graph
            .edges
            .entry(3)
            .or_default()
            .entry(4)
            .or_default()
            .insert(2, SpellingProperties::default());
        let mut out = String::new();
        assert!(syllabify_path(&graph, &[1, 2], 4, "64'6", " '", &mut out));
        assert_eq!(out, "64'6");
    }
}
