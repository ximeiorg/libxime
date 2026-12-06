//! 反查 translator/filter，对应 C++ `gear/reverse_lookup_{translator,filter}.cc`。

use std::path::Path;
use std::sync::Arc;

use config::Config;
use dict::dictionary::Dictionary;
use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::translation::{FifoTranslation, Translation};
use storage::reverse::ReverseDb;

pub struct ReverseLookup {
    dictionary: Dictionary,
    reverse: ReverseDb,
    prefix: String,
    suffix: String,
    tips: String,
    enable_completion: bool,
    tags: Vec<String>,
    comment_format: Vec<(regex::Regex, String)>,
}

impl ReverseLookup {
    /// 该反查翻译器挂在哪些 segment tag 上。
    ///
    /// 对应 C++ `ReverseLookupTranslator::Query` 的第一句
    /// `if (!segment.HasTag(tag_)) return nullptr;`——没有触发标签（例如用户
    /// 没打进 `` ` `` 前缀）时它根本不应该产出候选。
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    /// 读取 `reverse_lookup/*` 配置；缺省回退 `translator/dictionary`。
    pub fn from_config(config: &Config, data_dir: &Path) -> Option<Self> {
        let dictionary_name = config
            .get_string("reverse_lookup/dictionary")
            .or_else(|| config.get_string("translator/dictionary"))?;
        let target = config
            .get_string("reverse_lookup/target")
            .unwrap_or_else(|| "translator".to_string());
        let target_name = config
            .get_string(&format!("{target}/dictionary"))
            .or_else(|| config.get_string("translator/dictionary"))
            .unwrap_or_else(|| dictionary_name.clone());
        let table = data_dir.join(format!("{dictionary_name}.table.bin"));
        let prism = data_dir.join(format!("{dictionary_name}.prism.bin"));
        let dictionary = Dictionary::open(&table, &prism).ok()?;
        let reverse = ReverseDb::load(data_dir.join(format!("{target_name}.reverse.bin"))).ok()?;
        Some(Self {
            dictionary,
            reverse,
            prefix: config
                .get_string("reverse_lookup/prefix")
                .unwrap_or_default(),
            suffix: config
                .get_string("reverse_lookup/suffix")
                .unwrap_or_default(),
            tips: config.get_string("reverse_lookup/tips").unwrap_or_default(),
            enable_completion: config
                .get_bool("reverse_lookup/enable_completion")
                .unwrap_or(true),
            tags: config
                .get_list("reverse_lookup/tags")
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                        .collect()
                })
                .or_else(|| config.get_string("reverse_lookup/tag").map(|tag| vec![tag]))
                .unwrap_or_default(),
            comment_format: parse_xform_list(config, "reverse_lookup/comment_format"),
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
        let code = input
            .strip_prefix(&self.prefix)
            .unwrap_or(input)
            .strip_suffix(&self.suffix)
            .unwrap_or(input);
        let mut out: Vec<CandidatePtr> = Vec::new();
        for entry in self
            .dictionary
            .lookup_words(code, self.enable_completion)
            .into_iter()
            .take(100)
        {
            let comment = self
                .reverse
                .lookup(&entry.text)
                .filter(|code| !code.is_empty())
                .unwrap_or_default();
            let mut candidate =
                SimpleCandidate::new("reverse_lookup", start, end, entry.text.clone());
            let comment = self.format_comment(comment);
            if !comment.is_empty() {
                candidate = candidate.with_comment(comment);
            }
            out.push(Arc::new(candidate) as CandidatePtr);
        }
        out
    }
}

/// 反查注释 filter：给已有候选补上反查编码。
pub struct ReverseLookupFilter {
    reverse: ReverseDb,
    tags: Vec<String>,
    comment_format: Vec<(regex::Regex, String)>,
}

impl ReverseLookupFilter {
    pub fn from_config(config: &Config, data_dir: &Path) -> Option<Self> {
        let target = config
            .get_string("reverse_lookup_filter/target")
            .or_else(|| config.get_string("reverse_lookup/target"))
            .unwrap_or_else(|| "translator".to_string());
        let target_name = config
            .get_string(&format!("{target}/dictionary"))
            .or_else(|| config.get_string("translator/dictionary"))?;
        let reverse = ReverseDb::load(data_dir.join(format!("{target_name}.reverse.bin"))).ok()?;
        let tags = config
            .get_list("reverse_lookup_filter/tags")
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            reverse,
            tags,
            comment_format: parse_xform_list(config, "reverse_lookup_filter/comment_format"),
        })
    }

    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    pub fn apply(&self, candidates: Vec<CandidatePtr>) -> Vec<CandidatePtr> {
        candidates
            .into_iter()
            .map(|candidate| {
                let Some(code) = self.reverse.lookup(candidate.text()) else {
                    return candidate;
                };
                if code.is_empty() {
                    return candidate;
                }
                let mut code = code;
                for (pattern, replacement) in &self.comment_format {
                    code = pattern
                        .replace_all(&code, replacement.as_str())
                        .into_owned();
                }
                let mut annotated = SimpleCandidate::new(
                    candidate.candidate_type(),
                    candidate.start(),
                    candidate.end(),
                    candidate.text(),
                )
                .with_comment(code)
                .with_quality(candidate.quality());
                if let Some(candidate_code) = candidate.code() {
                    annotated = annotated.with_code(candidate_code);
                }
                Arc::new(annotated) as CandidatePtr
            })
            .collect()
    }
}

fn parse_xform_list(config: &Config, key: &str) -> Vec<(regex::Regex, String)> {
    config
        .get_list(key)
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .filter_map(|rule| {
                    let body = rule.strip_prefix("xform/")?.trim_end_matches('/');
                    let (pattern, replacement) = body.split_once('/')?;
                    regex::Regex::new(pattern)
                        .ok()
                        .map(|pattern| (pattern, replacement.to_string()))
                })
                .collect()
        })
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
