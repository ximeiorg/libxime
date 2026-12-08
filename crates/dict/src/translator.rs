//! 最小脚本翻译器：Table/Prism + Syllabifier -> 候选。
//!
//! 脚本翻译器的查询核心；尚未实现拼写提示、用户词典、
//! 多词典合并等完整行为。

use std::path::Path;
use std::sync::Arc;

use algo::syllabifier::Syllabifier;
use config::Config;
use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::segmentation::Segmentation;
use engine::syllable::SyllableGraph;
use engine::translation::{FifoTranslation, Translation};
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
}

/// 读取 `xform/pattern/replacement/` 形式的格式化规则列表。
fn parse_format_list(config: &Config, key: &str) -> Vec<(Regex, String)> {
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
fn apply_format(rules: &[(Regex, String)], text: &str) -> String {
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

    /// 读取 `translator/...` 配置，与 Script/TableTranslator 构造函数一致。
    pub fn configure(&mut self, config: &Config) {
        let get_int = |key: &str, default: i64| {
            config
                .get_int(&format!("translator/{key}"))
                .unwrap_or(default)
        };
        self.initial_quality = config
            .get_double("translator/initial_quality")
            .unwrap_or(0.0);
        self.enable_completion = config
            .get_bool("translator/enable_completion")
            .unwrap_or(true);
        self.strict_spelling = config
            .get_bool("translator/strict_spelling")
            .unwrap_or(false);
        self.max_homophones = get_int("max_homophones", 1).max(1) as usize;
        self.spelling_hints = get_int("spelling_hints", 0).max(0) as usize;
        self.always_show_comments = config
            .get_bool("translator/always_show_comments")
            .unwrap_or(false);
        self.enable_user_dict = config
            .get_bool("translator/enable_user_dict")
            .unwrap_or(true);
        if let Some(delimiters) = config.get_string("speller/delimiter") {
            self.delimiters = delimiters;
        }
        self.tags = vec!["abc".to_string()];
        if let Some(tags) = config.get_list("translator/tags") {
            let configured: Vec<String> = tags
                .iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .collect();
            if !configured.is_empty() {
                self.tags = configured;
            }
        }
        self.max_phrase_length = get_int("max_phrase_length", 0).max(0) as usize;
        self.preedit_format = parse_format_list(config, "translator/preedit_format");
        self.comment_format = parse_format_list(config, "translator/comment_format");
        self.max_homographs = config
            .get_int("table_translator/max_homographs")
            .unwrap_or(0)
            .max(0) as usize;
        self.disable_user_dict_patterns.clear();
        if let Some(patterns) = config.get_list("translator/disable_user_dict_for_patterns") {
            for item in patterns.iter() {
                if let Some(pattern) = item.as_value().and_then(|value| value.as_str())
                    && let Ok(pattern) = Regex::new(pattern)
                {
                    self.disable_user_dict_patterns.push(pattern);
                }
            }
        }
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
        // 菜单只准备 100 条（`Menu::prepare(100)`），补全展开上千条纯属白干。
        let entries = if self.enable_completion {
            self.dictionary.lookup_words_limited(&code, true, 100)
        } else {
            self.dictionary.lookup_words(&code, false)
        };
        if entries.is_empty() {
            return None;
        }
        let mut translation = FifoTranslation::new();
        for (emitted, entry) in entries.into_iter().enumerate() {
            if self.max_homographs > 0 && emitted >= self.max_homographs {
                break;
            }
            let incomplete = entry.remaining_code_length > 0;
            let entry_code = self.dictionary.decode(&entry.code).join(" ");
            let comment =
                if self.always_show_comments || self.spelling_hints > 0 || code != entry_code {
                    entry_code.clone()
                } else {
                    String::new()
                };
            let comment = apply_format(&self.comment_format, &comment);
            let preedit = apply_format(&self.preedit_format, input);
            let quality =
                entry.weight.exp() + self.initial_quality + if incomplete { -1.0 } else { 0.0 };
            let candidate = SimpleCandidate::new(
                if incomplete { "completion" } else { "table" },
                offset,
                offset + input.len(),
                entry.text,
            )
            .with_quality(quality)
            .with_code(entry_code)
            .with_preedit(preedit)
            .with_comment(comment);
            translation.append(Arc::new(candidate));
        }
        if translation.size() == 0 {
            None
        } else {
            Some(Box::new(translation))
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
        if syllabifier.build_syllable_graph(&effective_input, &self.prism, &mut graph) == 0 {
            return None;
        }
        let result = self.dictionary.lookup(&graph, 0, None)?;
        let mut groups: Vec<_> = result.into_iter().collect();
        groups.sort_by_key(|(end, _)| std::cmp::Reverse(*end));
        let mut translation = FifoTranslation::new();
        for (end, entries) in groups {
            // 不再按权重重排：顺序就是词典迭代顺序（同一音节内已按权重排好，
            // 跨码表时主表在前、扩展包在后），与参考实现一致。
            let full_code_length = end.max(1) as f64;
            for entry in entries {
                // 脚本翻译器：
                //   quality = exp(weight) + initial_quality + quality_len / full_code_length
                let quality = entry.weight.exp()
                    + self.initial_quality
                    + entry.quality_len / full_code_length;
                let code = self.dictionary.decode(&entry.code).join(" ");
                // preedit 是格式化后的输入；注释在拼写与 preedit 不同、
                // `spelling_hints` 开启或 `always_show_comments` 时显示。
                let preedit = input.to_string();
                let preedit = apply_format(&self.preedit_format, &preedit);
                let comment =
                    if self.always_show_comments || self.spelling_hints > 0 || preedit != code {
                        code.clone()
                    } else {
                        String::new()
                    };
                let comment = apply_format(&self.comment_format, &comment);
                let candidate_type = if entry.remaining_code_length > 0 {
                    "completion"
                } else {
                    "phrase"
                };
                let candidate: CandidatePtr = Arc::new(
                    SimpleCandidate::new(
                        candidate_type,
                        offset,
                        offset + end as usize,
                        entry.text.clone(),
                    )
                    .with_quality(quality)
                    .with_code(code.clone())
                    .with_preedit(preedit)
                    .with_comment(comment),
                );
                translation.append(candidate);
            }
        }
        if translation.size() == 0 {
            None
        } else {
            Some(Box::new(translation))
        }
    }
}
