//! 反查 translator/filter。

use std::path::Path;
use std::sync::Arc;

use algo::syllabifier::Syllabifier;
use config::Config;
use dict::dictionary::Dictionary;
use engine::candidate::{
    CandidatePtr, PhraseCandidate, SentenceCandidate, ShadowCandidate, SimpleCandidate,
    UniquifiedCandidate, get_genuine_candidate,
};
use engine::syllable::SyllableGraph;
use engine::translation::{FifoTranslation, Translation};
use storage::reverse::ReverseDb;

pub struct ReverseLookup {
    dictionary: Dictionary,
    reverse: Option<ReverseDb>,
    prefix: String,
    suffix: String,
    tips: String,
    enable_completion: bool,
    delimiters: String,
    strict_spelling: bool,
    tags: Vec<String>,
    comment_format: Vec<(regex::Regex, String)>,
}

impl ReverseLookup {
    /// 该反查翻译器挂在哪些 segment tag 上。
    ///
    /// 的第一句
    /// `if (!segment.HasTag(tag_)) return nullptr;`——没有触发标签（例如用户
    /// 没打进 `` ` `` 前缀）时它根本不应该产出候选。
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// 读取默认命名空间 `reverse_lookup/*` 的配置。
    pub fn from_config(config: &Config, data_dir: &Path) -> Option<Self> {
        Self::from_config_with_namespace(config, data_dir, "reverse_lookup")
    }

    /// 按组件实例名读取配置。
    ///
    /// 方案里写成 `reverse_lookup_translator@wanxiang_reverse` 时，配置在
    /// `wanxiang_reverse/*` 下，而不是默认的 `reverse_lookup/*`。
    pub fn from_config_with_namespace(
        config: &Config,
        data_dir: &Path,
        namespace: &str,
    ) -> Option<Self> {
        let key = |name: &str| format!("{namespace}/{name}");
        let dictionary_name = config
            .get_string(&key("dictionary"))
            .or_else(|| config.get_string("translator/dictionary"))?;
        let target = config
            .get_string(&key("target"))
            .unwrap_or_else(|| "translator".to_string());
        let target_name = config.get_string(&format!("{target}/dictionary"));
        let table = storage::artifact_path(data_dir, &format!("{dictionary_name}.table.bin"));
        let prism = storage::artifact_path(data_dir, &format!("{dictionary_name}.prism.bin"));
        let dictionary = Dictionary::open(&table, &prism).ok()?;
        let reverse = target_name.and_then(|target_name| {
            let reverse_path =
                storage::artifact_path(data_dir, &format!("{target_name}.reverse.bin"));
            ReverseDb::load(reverse_path).ok()
        });
        Some(Self {
            dictionary,
            reverse,
            prefix: config.get_string(&key("prefix")).unwrap_or_default(),
            suffix: config.get_string(&key("suffix")).unwrap_or_default(),
            tips: config.get_string(&key("tips")).unwrap_or_default(),
            // 参考实现：选项默认 true，但反查构造在未显式配置时置 false。
            enable_completion: config.get_bool(&key("enable_completion")).unwrap_or(false),
            delimiters: config
                .get_string(&key("delimiter"))
                .or_else(|| config.get_string("speller/delimiter"))
                .unwrap_or_default(),
            strict_spelling: config.get_bool(&key("strict_spelling")).unwrap_or(false),
            tags: config
                .get_list(&key("tags"))
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                        .collect()
                })
                .or_else(|| config.get_string(&key("tag")).map(|tag| vec![tag]))
                .unwrap_or_default(),
            comment_format: parse_xform_list(config, &key("comment_format")),
        })
    }

    pub fn tips(&self) -> &str {
        &self.tips
    }

    pub fn matches(&self, segments: &[engine::segmentation::Segment]) -> bool {
        self.tags.is_empty()
            || segments.is_empty()
            || segments.iter().any(|segment| {
                segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
            })
    }

    fn format_comment(&self, comment: String) -> String {
        let mut comment = comment;
        for (pattern, replacement) in &self.comment_format {
            comment = pattern
                .replace_all(&comment, replacement.as_str())
                .into_owned();
        }
        comment
    }

    /// 把输入编码反查为候选；`input` 可带 prefix/suffix。
    pub fn translate(&self, input: &str, start: usize, end: usize) -> Vec<CandidatePtr> {
        let mut code = input;
        if !self.prefix.is_empty()
            && let Some(stripped) = code.strip_prefix(&self.prefix)
        {
            code = stripped;
        }
        if !self.suffix.is_empty()
            && let Some(stripped) = code.strip_suffix(&self.suffix)
        {
            code = stripped;
        }
        let mut out: Vec<CandidatePtr> = Vec::new();
        const LIMIT: usize = 100;
        let entries = if self.enable_completion {
            // 显式开启补全时走码表预测补全查询（最多 100 条）。
            self.dictionary
                .lookup_words_limited_with_duplicates(code, true, LIMIT)
        } else {
            // 默认路径：音节图切分，只取完整消费整段编码的最高终点桶。
            let mut syllabifier =
                Syllabifier::with_options(&self.delimiters, true, self.strict_spelling, None);
            let mut graph = SyllableGraph::default();
            let consumed =
                syllabifier.build_syllable_graph(code, self.dictionary.prism(), &mut graph);
            if consumed == 0 || consumed != code.len() {
                Vec::new()
            } else if let Some(collector) = self.dictionary.lookup(&graph, 0, None) {
                match collector.into_iter().next_back() {
                    Some((end, entries)) if end as usize == consumed => entries,
                    _ => Vec::new(),
                }
            } else {
                Vec::new()
            }
        };
        for entry in entries.into_iter().take(LIMIT) {
            let (comment, formatted) = match self
                .reverse
                .as_ref()
                .and_then(|reverse| reverse.lookup(&entry.text))
                .filter(|code| !code.is_empty())
            {
                Some(code) => (code, true),
                None => (entry.comment.clone(), false),
            };
            // preedit 是原输入，
            // 不是候选文本（`const string& preedit(input)`）。
            let mut candidate =
                SimpleCandidate::new("reverse_lookup", start, end, entry.text.clone())
                    .with_preedit(input.to_string());
            let comment = if formatted {
                self.format_comment(comment)
            } else {
                comment
            };
            if !comment.is_empty() {
                candidate = candidate.with_comment(comment);
            }
            out.push(Arc::new(candidate) as CandidatePtr);
        }
        out
    }
}

/// 反查翻译器：作为引擎级 Translator 参与逐段翻译（不再由 Session 手工
/// 插入候选）。
///
/// 段没有触发标签时直接不产出翻译；命中时按 prefix/suffix 剥离后
/// 查词典，候选类型为 `reverse_lookup`。
pub struct ReverseLookupTranslator {
    lookup: ReverseLookup,
    pending_prompt: Option<String>,
}

impl ReverseLookupTranslator {
    pub fn new(lookup: ReverseLookup) -> Self {
        Self {
            lookup,
            pending_prompt: None,
        }
    }

    /// 该翻译器挂在哪些 segment tag 上（同 `ReverseLookup::tags`）。
    pub fn tags(&self) -> &[String] {
        self.lookup.tags()
    }
}

impl engine::translator::Translator for ReverseLookupTranslator {
    fn take_prompt(&mut self) -> Option<String> {
        self.pending_prompt.take()
    }

    fn translate(
        &mut self,
        input: &str,
        segmentation: &engine::segmentation::Segmentation,
    ) -> Option<Box<dyn engine::translation::Translation>> {
        let segments = segmentation.segments();
        self.pending_prompt = None;
        // 引擎逐段调用翻译器：只对当前（输入切片与 input 一致且带触发标签的）
        // 段产出候选，避免把反查候选挂到前缀标点等别的段上。
        let tags: Vec<&str> = self.lookup.tags().iter().map(String::as_str).collect();
        let whole = segmentation.input();
        let target = segments.iter().find(|segment| {
            segment.has_any_tag_in(&tags)
                && whole
                    .get(segment.start..segment.end)
                    .is_some_and(|text| text == input)
        });
        let target = match target {
            Some(segment) => Some(segment),
            None if segments.is_empty() || segments.len() == 1 => segments.first(),
            None => None,
        };
        let Some(target) = target else {
            return None;
        };
        if !self.lookup.matches(std::slice::from_ref(target)) {
            return None;
        }
        if !self.lookup.prefix.is_empty() && input.starts_with(&self.lookup.prefix) {
            self.pending_prompt = Some(self.lookup.tips.clone());
        }
        let start = target.start;
        let end = target.end;
        let candidates = self.lookup.translate(input, start, end);
        if candidates.is_empty() {
            return None;
        }
        let mut translation = FifoTranslation::new();
        for candidate in candidates {
            translation.append(candidate);
        }
        Some(Box::new(translation))
    }
}

/// 反查注释 filter：给已有候选补上反查编码。
pub struct ReverseLookupFilter {
    reverse: ReverseDb,
    tags: Vec<String>,
    comment_format: Vec<(regex::Regex, String)>,
    overwrite_comment: bool,
    append_comment: bool,
}

impl ReverseLookupFilter {
    /// `name_space` 是组件实例名（`reverse_lookup_filter@rev` 里的 `rev`），
    /// 配置优先从这里读，其次回退到 `reverse_lookup_filter`。
    pub fn from_config(config: &Config, data_dir: &Path, name_space: &str) -> Option<Self> {
        let namespace = if matches!(name_space, "reverse_lookup_filter" | "filter") {
            "reverse_lookup"
        } else {
            name_space
        };
        let get_bool = |key: &str| {
            config
                .get_bool(&format!("{namespace}/{key}"))
                .or_else(|| config.get_bool(&format!("{name_space}/{key}")))
                .or_else(|| config.get_bool(&format!("reverse_lookup_filter/{key}")))
        };
        // C++ 反查滤镜以组件命名空间读取 `{ns}/dictionary`；兼容旧的
        // `target/dictionary` 配置作为回退。
        let target_name = config
            .get_string(&format!("{namespace}/dictionary"))
            .or_else(|| config.get_string(&format!("{name_space}/dictionary")))
            .or_else(|| {
                let target = config
                    .get_string("reverse_lookup_filter/target")
                    .or_else(|| config.get_string("reverse_lookup/target"))
                    .unwrap_or_else(|| "translator".to_string());
                config
                    .get_string(&format!("{target}/dictionary"))
                    .or_else(|| config.get_string("translator/dictionary"))
            })?;
        let reverse = ReverseDb::load(data_dir.join(format!("{target_name}.reverse.bin"))).ok()?;
        let tags = config
            .get_list(&format!("{namespace}/tags"))
            .or_else(|| config.get_list(&format!("{name_space}/tags")))
            .or_else(|| config.get_list("reverse_lookup_filter/tags"))
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                    .collect()
            })
            .unwrap_or_default();
        let comment_format = config
            .get_list(&format!("{namespace}/comment_format"))
            .or_else(|| config.get_list(&format!("{name_space}/comment_format")))
            .or_else(|| config.get_list("reverse_lookup_filter/comment_format"))
            .map(parse_xform_items)
            .unwrap_or_else(|| parse_xform_list(config, "reverse_lookup_filter/comment_format"));
        Some(Self {
            reverse,
            tags,
            comment_format,
            overwrite_comment: get_bool("overwrite_comment").unwrap_or(false),
            // 文档写作 `apply_comment`，参考实现里叫 `append_comment`，两个都认。
            append_comment: get_bool("append_comment")
                .or_else(|| get_bool("apply_comment"))
                .unwrap_or(false),
        })
    }

    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    pub fn apply(&self, candidates: Vec<CandidatePtr>) -> Vec<CandidatePtr> {
        candidates
            .into_iter()
            .map(|candidate| self.process(&candidate))
            .collect()
    }

    /// 给单个候选补反查注释：解包到真实 Phrase/Sentence 后克隆并改注释，
    /// 再重建外层 Shadow/Uniquified 包装（外层注释/文本/类型保持不变）；
    /// 非 Phrase 候选不改。已有注释且没要求覆盖/追加时保持原样。
    pub fn process(&self, candidate: &CandidatePtr) -> CandidatePtr {
        let existing = candidate.comment();
        if !existing.is_empty() && !(self.overwrite_comment || self.append_comment) {
            return std::sync::Arc::clone(candidate);
        }
        let Some(genuine) = get_genuine_candidate(Some(candidate)) else {
            return std::sync::Arc::clone(candidate);
        };
        let Some(code) = self.reverse.lookup(genuine.text()) else {
            return std::sync::Arc::clone(candidate);
        };
        if code.is_empty() {
            return std::sync::Arc::clone(candidate);
        }
        let mut code = code;
        for (pattern, replacement) in &self.comment_format {
            code = pattern
                .replace_all(&code, replacement.as_str())
                .into_owned();
        }
        if code.is_empty() {
            return std::sync::Arc::clone(candidate);
        }
        let comment = if self.overwrite_comment || existing.is_empty() {
            code
        } else {
            format!("{existing} {code}")
        };
        if let Some(phrase) = genuine.as_any().downcast_ref::<PhraseCandidate>() {
            let mut annotated = (*phrase).clone();
            annotated.set_comment(comment);
            return replace_genuine(candidate, Arc::new(annotated));
        }
        if let Some(sentence) = genuine.as_any().downcast_ref::<SentenceCandidate>() {
            let mut annotated = (*sentence).clone();
            annotated.set_comment(comment);
            return replace_genuine(candidate, Arc::new(annotated));
        }
        std::sync::Arc::clone(candidate)
    }
}

/// 把解包后的真实候选替换回原包装链（Shadow/Uniquified 逐层重建）。
fn replace_genuine(candidate: &CandidatePtr, leaf: CandidatePtr) -> CandidatePtr {
    if let Some(unique) = candidate.as_any().downcast_ref::<UniquifiedCandidate>() {
        let Some(first) = unique.items().first() else {
            return Arc::clone(candidate);
        };
        let replaced = replace_genuine(first, leaf);
        return Arc::new(unique.with_replaced_item(0, replaced));
    }
    if let Some(shadow) = candidate.as_any().downcast_ref::<ShadowCandidate>() {
        let replaced = replace_genuine(shadow.item(), leaf);
        return Arc::new(shadow.with_item(replaced));
    }
    leaf
}

/// 反查注释引擎组件：懒翻译逐候选补注释（同影子路径的
/// `ReverseLookupFilter::apply`），按 `reverse_lookup_filter/tags` 门控段。
pub struct ReverseLookupEngineFilter {
    inner: Option<Arc<ReverseLookupFilter>>,
}

impl ReverseLookupEngineFilter {
    pub fn new(inner: Option<Arc<ReverseLookupFilter>>) -> Self {
        Self { inner }
    }
}

impl engine::filter::Filter for ReverseLookupEngineFilter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        self.apply_inner(translation)
    }

    fn apply_with_input(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
        _input: &str,
    ) -> Box<dyn Translation> {
        self.apply_inner(translation)
    }

    fn applies_to_segment(&self, segment: &engine::segmentation::Segment) -> bool {
        let Some(filter) = &self.inner else {
            return true;
        };
        if filter.tags().is_empty() {
            return true;
        }
        let tags: Vec<&str> = filter.tags().iter().map(String::as_str).collect();
        segment.has_any_tag_in(&tags)
    }
}

impl ReverseLookupEngineFilter {
    fn apply_inner(&mut self, translation: Box<dyn Translation>) -> Box<dyn Translation> {
        let Some(filter) = &self.inner else {
            return translation;
        };
        Box::new(ReverseLookupFilterTranslation {
            source: translation,
            filter: Arc::clone(filter),
        })
    }
}

/// 懒注释翻译：Peek 时给当前候选补反查注释，其余字段透传。
struct ReverseLookupFilterTranslation {
    source: Box<dyn Translation>,
    filter: Arc<ReverseLookupFilter>,
}

impl Translation for ReverseLookupFilterTranslation {
    fn next(&mut self) -> bool {
        self.source.next()
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        self.source
            .peek()
            .map(|candidate| self.filter.process(&candidate))
    }

    fn exhausted(&self) -> bool {
        self.source.exhausted()
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.source.set_exhausted(exhausted);
    }
}

/// 解析 `xform/pattern/replacement/` 形式的规则项。
fn parse_xform_items(list: &config::ConfigList) -> Vec<(regex::Regex, String)> {
    list.iter()
        .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
        .filter_map(|rule| {
            let body = rule.strip_prefix("xform/")?.strip_suffix('/')?;
            let (pattern, replacement) = body.split_once('/')?;
            regex::Regex::new(pattern)
                .ok()
                .map(|pattern| (pattern, replacement.to_string()))
        })
        .collect()
}

fn parse_xform_list(config: &Config, key: &str) -> Vec<(regex::Regex, String)> {
    config
        .get_list(key)
        .map(parse_xform_items)
        .unwrap_or_default()
}

/// 把反查结果包装成 translation。
pub fn reverse_translation(candidates: Vec<CandidatePtr>) -> Option<Box<dyn Translation>> {
    if candidates.is_empty() {
        return None;
    }
    let mut translation = FifoTranslation::new();
    for candidate in candidates {
        translation.append(candidate);
    }
    Some(Box::new(translation))
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::candidate::{
        PhraseEntry, SentenceCandidate, ShadowCandidate, UniquifiedCandidate, get_genuine_candidate,
    };
    use std::collections::{BTreeMap, BTreeSet};
    use storage::reverse::ReverseEntry;

    fn filter() -> ReverseLookupFilter {
        let reverse = ReverseDb::build(
            &["ni".to_string()],
            &[ReverseEntry::new("你", 0, 1.0)],
            &BTreeMap::<String, BTreeSet<String>>::new(),
            0,
        )
        .expect("reverse db");
        ReverseLookupFilter {
            reverse,
            tags: Vec::new(),
            comment_format: Vec::new(),
            overwrite_comment: false,
            append_comment: false,
        }
    }

    fn phrase() -> CandidatePtr {
        Arc::new(PhraseCandidate::new(
            "phrase",
            0,
            1,
            PhraseEntry {
                text: "你".to_string(),
                weight: 1.0,
                ..Default::default()
            },
        ))
    }

    #[test]
    fn reverse_filter_preserves_shadow_wrapper_and_inner_comment() {
        let shadow: CandidatePtr = Arc::new(ShadowCandidate::new(phrase(), "simplified"));
        let annotated = filter().process(&shadow);
        assert_eq!(annotated.candidate_type(), "simplified");
        assert_eq!(annotated.comment(), "ni");
        assert!(
            annotated
                .as_any()
                .downcast_ref::<ShadowCandidate>()
                .is_some()
        );
        let inner = get_genuine_candidate(Some(&annotated)).expect("genuine");
        assert_eq!(inner.comment(), "ni");
        assert!(inner.as_any().downcast_ref::<PhraseCandidate>().is_some());
    }

    #[test]
    fn reverse_filter_preserves_uniquified_and_sentence_structure() {
        let unique: CandidatePtr = Arc::new(UniquifiedCandidate::new(phrase(), "uniquified"));
        let annotated = filter().process(&unique);
        assert_eq!(annotated.candidate_type(), "uniquified");
        assert_eq!(annotated.comment(), "ni");
        let inner = get_genuine_candidate(Some(&annotated)).expect("genuine");
        assert_eq!(inner.comment(), "ni");

        let mut sentence = SentenceCandidate::new();
        sentence.extend(
            PhraseEntry {
                text: "你".to_string(),
                ..Default::default()
            },
            1,
            0.0,
        );
        let candidate: CandidatePtr = Arc::new(sentence);
        let annotated = filter().process(&candidate);
        assert_eq!(annotated.candidate_type(), "sentence");
        assert_eq!(annotated.comment(), "ni");
        assert!(
            annotated
                .as_any()
                .downcast_ref::<SentenceCandidate>()
                .is_some()
        );
    }

    #[test]
    fn reverse_filter_leaves_non_phrase_candidates_untouched() {
        let raw: CandidatePtr = Arc::new(SimpleCandidate::new("raw", 0, 1, "你"));
        let annotated = filter().process(&raw);
        assert_eq!(annotated.candidate_type(), "raw");
        assert_eq!(annotated.comment(), "");
    }
}
