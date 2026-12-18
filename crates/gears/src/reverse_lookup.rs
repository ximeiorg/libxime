//! 反查 translator/filter。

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
        let target_name = config
            .get_string(&format!("{target}/dictionary"))
            .or_else(|| config.get_string("translator/dictionary"))
            .unwrap_or_else(|| dictionary_name.clone());
        let table = storage::artifact_path(data_dir, &format!("{dictionary_name}.table.bin"));
        let prism = storage::artifact_path(data_dir, &format!("{dictionary_name}.prism.bin"));
        let dictionary = Dictionary::open(&table, &prism).ok()?;
        let reverse_path = storage::artifact_path(data_dir, &format!("{target_name}.reverse.bin"));
        let reverse = ReverseDb::load(reverse_path).ok()?;
        Some(Self {
            dictionary,
            reverse,
            prefix: config.get_string(&key("prefix")).unwrap_or_default(),
            suffix: config.get_string(&key("suffix")).unwrap_or_default(),
            tips: config.get_string(&key("tips")).unwrap_or_default(),
            enable_completion: config.get_bool(&key("enable_completion")).unwrap_or(true),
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
        let code = input
            .strip_prefix(&self.prefix)
            .unwrap_or(input)
            .strip_suffix(&self.suffix)
            .unwrap_or(input);
        let mut out: Vec<CandidatePtr> = Vec::new();
        // 平铺前缀搜索 + 按音节切分两条路都要走：`wq`（wan quan 的首字母缩写）
        // 不是任何单个音节的前缀，前缀搜索命中不了；而 `fggg` 这种四音节缩写
        // 只有切分那条路能查到。参考实现的棱柱里两者都能命中，这里合并去重。
        // 反查最多取 100 条，查询阶段就按这个上限收手：`khtk` 在拼音表上
        // 能切出 597 条，全解出来再丢掉 80% 是白花几百微秒。
        const LIMIT: usize = 100;
        let mut entries = self
            .dictionary
            .lookup_words_limited(code, self.enable_completion, LIMIT);
        if self.enable_completion {
            // 去重只用来合并两条来路，顺序仍按原样保留，用 HashSet 足够。
            let mut seen: std::collections::HashSet<String> =
                entries.iter().map(|entry| entry.text.clone()).collect();
            for entry in self.dictionary.lookup_segmented_limited(
                code,
                "",
                self.enable_completion,
                false,
                LIMIT,
            ) {
                if seen.insert(entry.text.clone()) {
                    entries.push(entry);
                }
            }
        }
        for entry in entries.into_iter().take(LIMIT) {
            let comment = self
                .reverse
                .lookup(&entry.text)
                .filter(|code| !code.is_empty())
                .unwrap_or_default();
            // 同 C++ `ReverseLookupTranslation::Peek`：preedit 是原输入，
            // 不是候选文本（`const string& preedit(input)`）。
            let mut candidate =
                SimpleCandidate::new("reverse_lookup", start, end, entry.text.clone())
                    .with_preedit(input.to_string());
            let comment = self.format_comment(comment);
            if !comment.is_empty() {
                candidate = candidate.with_comment(comment);
            }
            out.push(Arc::new(candidate) as CandidatePtr);
        }
        out
    }
}

/// 反查翻译器：按 C++ `ReverseLookupTranslator` 语义，作为引擎级
/// Translator 参与逐段翻译（不再由 Session 手工插入候选）。
///
/// 同 C++：段没有触发标签时直接不产出翻译；命中时按 prefix/suffix 剥离后
/// 查词典，候选类型为 `reverse_lookup`。
pub struct ReverseLookupTranslator {
    lookup: ReverseLookup,
}

impl ReverseLookupTranslator {
    pub fn new(lookup: ReverseLookup) -> Self {
        Self { lookup }
    }

    /// 该翻译器挂在哪些 segment tag 上（同 `ReverseLookup::tags`）。
    pub fn tags(&self) -> &[String] {
        self.lookup.tags()
    }
}

impl engine::translator::Translator for ReverseLookupTranslator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &engine::segmentation::Segmentation,
    ) -> Option<Box<dyn engine::translation::Translation>> {
        let segments = segmentation.segments();
        // 同 C++ `ReverseLookupTranslator::Query`：段无触发标签不产出候选。
        if !self.lookup.matches(segments) {
            return None;
        }
        let start = segments.first().map_or(0, |segment| segment.start);
        let end = segments.last().map_or(input.len(), |segment| segment.end);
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
        let get_bool = |key: &str| {
            config
                .get_bool(&format!("{name_space}/{key}"))
                .or_else(|| config.get_bool(&format!("reverse_lookup_filter/{key}")))
        };
        let target = config
            .get_string("reverse_lookup_filter/target")
            .or_else(|| config.get_string("reverse_lookup/target"))
            .unwrap_or_else(|| "translator".to_string());
        let target_name = config
            .get_string(&format!("{target}/dictionary"))
            .or_else(|| config.get_string("translator/dictionary"))?;
        let reverse = ReverseDb::load(data_dir.join(format!("{target_name}.reverse.bin"))).ok()?;
        let tags = config
            .get_list(&format!("{name_space}/tags"))
            .or_else(|| config.get_list("reverse_lookup_filter/tags"))
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                    .collect()
            })
            .unwrap_or_default();
        let comment_format = config
            .get_list(&format!("{name_space}/comment_format"))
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
            .map(|candidate| {
                let existing = candidate.comment();
                // 已有注释且没要求覆盖/追加时保持原样。
                if !existing.is_empty() && !(self.overwrite_comment || self.append_comment) {
                    return candidate;
                }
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
                if code.is_empty() {
                    return candidate;
                }
                let comment = if self.overwrite_comment || existing.is_empty() {
                    code
                } else {
                    format!("{existing} {code}")
                };
                let mut annotated = SimpleCandidate::new(
                    candidate.candidate_type(),
                    candidate.start(),
                    candidate.end(),
                    candidate.text(),
                )
                .with_comment(comment)
                .with_quality(candidate.quality());
                if let Some(candidate_code) = candidate.code() {
                    annotated = annotated.with_code(candidate_code);
                }
                Arc::new(annotated) as CandidatePtr
            })
            .collect()
    }
}

/// 解析 `xform/pattern/replacement/` 形式的规则项。
fn parse_xform_items(list: &config::ConfigList) -> Vec<(regex::Regex, String)> {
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
