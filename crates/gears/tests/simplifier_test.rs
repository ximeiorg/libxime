//! 移植自上游同名测试 的 FakeOpencc 用例。

use std::sync::Arc;

use engine::candidate::{CandidatePtr, SimpleCandidate};
use gears::simplifier::{Converter, Simplifier};

#[derive(Default)]
struct FakeOpencc {
    word_forms: Vec<String>,
    text_result: Option<String>,
}

impl Converter for FakeOpencc {
    fn convert_word(&mut self, _text: &str) -> Option<Vec<String>> {
        if self.word_forms.is_empty() {
            None
        } else {
            Some(self.word_forms.clone())
        }
    }

    fn convert_text(&mut self, _text: &str) -> Option<String> {
        self.text_result.clone()
    }
}

fn candidate(text: &str) -> CandidatePtr {
    Arc::new(SimpleCandidate::new("word", 0, 1, text))
}

#[test]
fn convert_word_pushes_converted_form() {
    let mut simplifier = Simplifier::new(FakeOpencc {
        word_forms: vec!["里".into()],
        text_result: None,
    });
    let mut result = Vec::new();
    assert!(simplifier.convert(&candidate("裡"), &mut result));
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].candidate_type(), "simplified");
    assert_eq!(result[0].text(), "里");
}

#[test]
fn convert_word_unchanged_form_pushes_original_candidate() {
    let mut simplifier = Simplifier::new(FakeOpencc {
        word_forms: vec!["裡".into(), "里".into()],
        text_result: None,
    });
    let mut result = Vec::new();
    assert!(simplifier.convert(&candidate("裡"), &mut result));
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].candidate_type(), "word");
    assert_eq!(result[0].text(), "裡");
    assert_eq!(result[1].candidate_type(), "simplified");
    assert_eq!(result[1].text(), "里");
}

#[test]
fn convert_word_fails_falls_back_to_convert_text() {
    let mut simplifier = Simplifier::new(FakeOpencc {
        word_forms: Vec::new(),
        text_result: Some("里".into()),
    });
    let mut result = Vec::new();
    assert!(simplifier.convert(&candidate("裡"), &mut result));
    assert_eq!(result.len(), 1);
    assert_eq!(result[0].candidate_type(), "simplified");
    assert_eq!(result[0].text(), "里");
}

#[test]
fn all_conversions_fail_returns_false() {
    let mut simplifier = Simplifier::new(FakeOpencc::default());
    let mut result = Vec::new();
    assert!(!simplifier.convert(&candidate("裡"), &mut result));
    assert!(result.is_empty());
}

#[test]
fn simplifier_accepts_real_opencc_converter() {
    use gears::opencc::Opencc;
    use gears::simplifier::Simplifier;
    use std::sync::Arc;

    let mut simplifier = Simplifier::new(
        Opencc::from_builtin(ferrous_opencc::config::BuiltinConfig::S2t).expect("s2t"),
    );
    let candidate: engine::candidate::CandidatePtr =
        Arc::new(engine::candidate::SimpleCandidate::new("test", 0, 1, "里"));
    let mut result = Vec::new();
    assert!(simplifier.convert(&candidate, &mut result));
    assert!(result.iter().any(|item| item.text() == "裏"));
}

#[test]
fn tips_all_puts_original_in_comment() {
    use fancy_regex::Regex;
    use gears::simplifier::{SimplifierConfig, TipsLevel};
    let mut simplifier = Simplifier::new(FakeOpencc {
        word_forms: vec!["里".into()],
        text_result: None,
    })
    .with_config(SimplifierConfig {
        tips: TipsLevel::All,
        comment_format: vec![(Regex::new("^(.+)$").unwrap(), "[$1]".to_string())],
        inherit_comment: true,
        ..SimplifierConfig::default()
    });
    let mut result = Vec::new();
    assert!(simplifier.convert(&candidate("裡"), &mut result));
    assert_eq!(result[0].text(), "里");
    assert_eq!(result[0].comment(), "[裡]");
}

#[test]
fn tips_without_format_wraps_in_quotes() {
    use gears::simplifier::{SimplifierConfig, TipsLevel};
    let mut simplifier = Simplifier::new(FakeOpencc {
        word_forms: vec!["里".into()],
        text_result: None,
    })
    .with_config(SimplifierConfig {
        tips: TipsLevel::All,
        inherit_comment: true,
        ..SimplifierConfig::default()
    });
    let mut result = Vec::new();
    assert!(simplifier.convert(&candidate("裡"), &mut result));
    assert_eq!(result[0].text(), "里");
    assert_eq!(result[0].comment(), "「裡」");
}

#[test]
fn show_in_comment_keeps_original_text() {
    use gears::simplifier::{SimplifierConfig, TipsLevel};
    let mut simplifier = Simplifier::new(FakeOpencc {
        word_forms: vec!["里".into()],
        text_result: None,
    })
    .with_config(SimplifierConfig {
        tips: TipsLevel::All,
        show_in_comment: true,
        inherit_comment: true,
        ..SimplifierConfig::default()
    });
    let mut result = Vec::new();
    assert!(simplifier.convert(&candidate("裡"), &mut result));
    assert_eq!(result[0].text(), "裡");
    assert_eq!(result[0].comment(), "里");
}

#[test]
fn excluded_types_skip_conversion() {
    use gears::simplifier::SimplifierConfig;
    let mut simplifier = Simplifier::new(FakeOpencc {
        word_forms: vec!["里".into()],
        text_result: None,
    })
    .with_config(SimplifierConfig {
        excluded_types: vec!["word".to_string()],
        inherit_comment: true,
        ..SimplifierConfig::default()
    });
    let mut result = Vec::new();
    assert!(!simplifier.convert(&candidate("裡"), &mut result));
    assert!(result.is_empty());
}
