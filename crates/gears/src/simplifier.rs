//! 简化候选过滤器。
//!
//! OpenCC 具体转换通过 `Converter` trait 注入；当前测试覆盖 FakeOpencc
//! 路径，真实 OpenCC 词典后续接入。

use engine::candidate::{CandidatePtr, ShadowCandidate};
use fancy_regex::Regex;

/// 转换提示等级。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TipsLevel {
    #[default]
    None,
    /// 只给单字加提示。
    Char,
    /// 所有候选都加提示。
    All,
}

impl TipsLevel {
    pub fn parse(value: &str) -> Self {
        match value {
            "all" => Self::All,
            "char" => Self::Char,
            _ => Self::None,
        }
    }
}

/// `simplifier` 的配置项。
#[derive(Clone, Debug, Default)]
pub struct SimplifierConfig {
    pub option_name: String,
    pub tips: TipsLevel,
    pub show_in_comment: bool,
    pub comment_format: Vec<(Regex, String)>,
    pub excluded_types: Vec<String>,
    pub inherit_comment: bool,
    pub random: bool,
}

impl SimplifierConfig {
    /// 从方案配置读取 `{option}/*`。
    pub fn from_schema(config: &config::Config, option: &str) -> Self {
        // `tip` 是 `tips` 的等价别名；缺省 option_name 取 `simplification`。
        let tips_value = config
            .get_string(&format!("{option}/tips"))
            .or_else(|| config.get_string(&format!("{option}/tip")))
            .unwrap_or_default();
        let mut result = Self {
            option_name: config
                .get_string(&format!("{option}/option_name"))
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| "simplification".to_string()),
            tips: TipsLevel::parse(&tips_value),
            show_in_comment: config
                .get_bool(&format!("{option}/show_in_comment"))
                .unwrap_or(false),
            inherit_comment: config
                .get_bool(&format!("{option}/inherit_comment"))
                .unwrap_or(true),
            random: config
                .get_bool(&format!("{option}/random"))
                .unwrap_or(false),
            ..Self::default()
        };
        if let Some(list) = config.get_list(&format!("{option}/excluded_types")) {
            result.excluded_types = list
                .iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .collect();
        }
        if let Some(list) = config.get_list(&format!("{option}/comment_format")) {
            for item in list.iter() {
                let Some(rule) = item.as_value().map(|value| value.to_string_value()) else {
                    continue;
                };
                let Some(body) = rule
                    .strip_prefix("xform/")
                    .and_then(|body| body.strip_suffix('/'))
                else {
                    continue;
                };
                let Some((pattern, replacement)) = body.split_once('/') else {
                    continue;
                };
                if let Ok(pattern) = Regex::new(pattern) {
                    result
                        .comment_format
                        .push((pattern, replacement.to_string()));
                }
            }
        }
        result
    }
}

pub trait Converter {
    fn convert_word(&mut self, text: &str) -> Option<Vec<String>>;
    fn convert_text(&mut self, text: &str) -> Option<String>;
    /// C++ `Opencc::RandomConvertText`：随机选一个转换形式；缺省退化为文本转换。
    fn random_convert(&mut self, text: &str) -> Option<String> {
        self.convert_text(text)
    }
}

pub struct Simplifier<C> {
    converter: C,
    config: SimplifierConfig,
}

impl<C: Converter> Simplifier<C> {
    pub fn new(converter: C) -> Self {
        Self {
            converter,
            config: SimplifierConfig {
                inherit_comment: true,
                ..SimplifierConfig::default()
            },
        }
    }

    pub fn with_config(mut self, config: SimplifierConfig) -> Self {
        self.config = config;
        self
    }

    pub fn option_name(&self) -> &str {
        &self.config.option_name
    }

    fn show_tips(&self, text: &str) -> Option<String> {
        let length = text.chars().count();
        let show = match self.config.tips {
            TipsLevel::None => false,
            TipsLevel::Char => length == 1,
            TipsLevel::All => true,
        };
        show.then(|| text.to_string())
    }

    fn format(&self, text: &str) -> String {
        let mut text = text.to_string();
        for (pattern, replacement) in &self.config.comment_format {
            text = pattern
                .replace_all(&text, replacement.as_str())
                .into_owned();
        }
        text
    }

    /// 生成转换后的候选：`show_in_comment` 时保留原文、把译文放进注释。
    fn push_back(&self, original: &CandidatePtr, result: &mut Vec<CandidatePtr>, converted: &str) {
        let source = original.text().to_string();
        let (text, comment) = if self.config.show_in_comment {
            let comment = self
                .show_tips(converted)
                .map_or_else(String::new, |_| self.format(converted));
            (source.clone(), comment)
        } else {
            let comment = self.show_tips(&source).map_or_else(String::new, |tips| {
                let formatted = self.format(&tips);
                if formatted == tips {
                    format!("〔{tips}〕")
                } else {
                    formatted
                }
            });
            (converted.to_string(), comment)
        };
        let shadow = ShadowCandidate::new(original.clone(), "simplified")
            .with_text(text)
            .with_comment(comment)
            .inherit_comment(self.config.inherit_comment);
        result.push(std::sync::Arc::new(shadow));
    }

    pub fn convert(&mut self, candidate: &CandidatePtr, result: &mut Vec<CandidatePtr>) -> bool {
        if self
            .config
            .excluded_types
            .iter()
            .any(|kind| kind == candidate.candidate_type())
        {
            return false;
        }
        let text = candidate.text().to_string();
        if self.config.random {
            if let Some(converted) = self.converter.random_convert(&text) {
                self.push_back(candidate, result, &converted);
                return true;
            }
            return false;
        }
        if let Some(forms) = self.converter.convert_word(&text) {
            for form in forms {
                if form == text {
                    result.push(candidate.clone());
                } else {
                    self.push_back(candidate, result, &form);
                }
            }
            return true;
        }
        if let Some(converted) = self.converter.convert_text(&text) {
            self.push_back(candidate, result, &converted);
            return true;
        }
        false
    }
}

/// 引擎级 `simplifier` 过滤器：按 `{namespace}/option_name` 门控，
/// 逐候选懒转换（对应 C++ `Simplifier::Apply` + `SimplifiedTranslation`）。
pub struct SimplifierEngineFilter {
    simplifier: std::sync::Arc<std::sync::Mutex<Simplifier<crate::opencc::Opencc>>>,
    option_name: String,
    tags: Vec<String>,
}

impl SimplifierEngineFilter {
    pub fn new(simplifier: Simplifier<crate::opencc::Opencc>, tags: Vec<String>) -> Self {
        let option_name = simplifier.option_name().to_string();
        Self {
            simplifier: std::sync::Arc::new(std::sync::Mutex::new(simplifier)),
            option_name,
            tags,
        }
    }
}

impl engine::filter::Filter for SimplifierEngineFilter {
    fn apply(
        &mut self,
        translation: Box<dyn engine::translation::Translation>,
        _candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn engine::translation::Translation> {
        translation
    }

    fn apply_with_context(
        &mut self,
        translation: Box<dyn engine::translation::Translation>,
        _candidates: &mut Vec<CandidatePtr>,
        _input: &str,
        context: &engine::context::Context,
    ) -> Box<dyn engine::translation::Translation> {
        if !context.get_option(&self.option_name) {
            return translation;
        }
        Box::new(SimplifiedTranslation {
            source: translation,
            simplifier: std::sync::Arc::clone(&self.simplifier),
            cache: std::collections::VecDeque::new(),
            exhausted: false,
        })
    }

    fn applies_to_segment(&self, segment: &engine::segmentation::Segment) -> bool {
        self.tags.is_empty()
            || segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
    }
}

struct SimplifiedTranslation {
    source: Box<dyn engine::translation::Translation>,
    simplifier: std::sync::Arc<std::sync::Mutex<Simplifier<crate::opencc::Opencc>>>,
    cache: std::collections::VecDeque<CandidatePtr>,
    exhausted: bool,
}

impl SimplifiedTranslation {
    fn replenish(&mut self) -> bool {
        if self.source.exhausted() {
            return false;
        }
        let next = self.source.peek();
        self.source.next();
        let Some(candidate) = next else {
            return false;
        };
        let mut forms = Vec::new();
        let converted = match self.simplifier.lock() {
            Ok(mut simplifier) => simplifier.convert(&candidate, &mut forms),
            Err(poisoned) => poisoned.into_inner().convert(&candidate, &mut forms),
        };
        if !converted {
            forms.push(candidate);
        }
        self.cache.extend(forms);
        !self.cache.is_empty()
    }

    fn fill(&mut self) -> bool {
        while self.cache.is_empty() {
            if !self.replenish() {
                self.exhausted = true;
                return false;
            }
        }
        true
    }
}

impl engine::translation::Translation for SimplifiedTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        if !self.fill() {
            return false;
        }
        self.cache.pop_front();
        if self.cache.is_empty() && self.source.exhausted() {
            self.exhausted = true;
        }
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            return None;
        }
        if !self.fill() {
            return None;
        }
        self.cache.front().cloned()
    }

    fn exhausted(&self) -> bool {
        self.exhausted || (self.cache.is_empty() && self.source.exhausted())
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
        if exhausted {
            self.source.set_exhausted(true);
        }
    }
}
