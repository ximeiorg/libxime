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
}

impl SimplifierConfig {
    /// 从方案配置读取 `{option}/*`。
    pub fn from_schema(config: &config::Config, option: &str) -> Self {
        let mut result = Self {
            option_name: option.to_string(),
            tips: TipsLevel::parse(
                &config
                    .get_string(&format!("{option}/tips"))
                    .unwrap_or_default(),
            ),
            show_in_comment: config
                .get_bool(&format!("{option}/show_in_comment"))
                .unwrap_or(false),
            inherit_comment: config
                .get_bool(&format!("{option}/inherit_comment"))
                .unwrap_or(true),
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
                let Some(body) = rule.strip_prefix("xform/") else {
                    continue;
                };
                let Some((pattern, replacement)) = body.trim_end_matches('/').split_once('/')
                else {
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
                    format!("「{tips}」")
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
