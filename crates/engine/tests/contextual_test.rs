//! `ContextualTranslation`（C++ `gear/contextual_translation.cc`）单测。

use std::sync::Arc;

use engine::candidate::{CandidatePtr, PhraseCandidate, PhraseEntry};
use engine::contextual::ContextualTranslation;
use engine::poet::Grammar;
use engine::translation::{FifoTranslation, Translation};

struct ZeroGrammar;

impl Grammar for ZeroGrammar {
    fn query(&self, _context: &str, _word: &str, _is_rear: bool) -> f64 {
        0.0
    }
}

fn phrase(text: &str, end: usize, weight: f64) -> CandidatePtr {
    Arc::new(PhraseCandidate::new(
        "phrase",
        0,
        end,
        PhraseEntry {
            text: text.to_string(),
            weight,
            ..Default::default()
        },
    ))
}

fn drain(translation: &mut ContextualTranslation) -> Vec<String> {
    let mut texts = Vec::new();
    while !translation.exhausted() {
        if let Some(candidate) = translation.peek() {
            texts.push(candidate.text().to_string());
        }
        translation.next();
    }
    texts
}

/// C++ Replenish 的 32 上限是「未消费部分 ≤32」的逐批补充，
/// 不是整条翻译流的总量截断；组内排序也只发生在批内。
#[test]
fn contextual_refills_beyond_search_limit() {
    let mut source = FifoTranslation::new();
    for index in 0..40 {
        source.append(phrase(&format!("词{index}"), 1, f64::from(index)));
    }
    let mut translation = ContextualTranslation::new(
        Box::new(source),
        "a".to_string(),
        "上文".to_string(),
        Arc::new(ZeroGrammar),
    );
    let texts = drain(&mut translation);
    assert_eq!(texts.len(), 40);
    // 第一批 32 条降序，补充批（词32..39）再降序。
    let mut expected: Vec<String> = (0..32).rev().map(|i| format!("词{i}")).collect();
    expected.extend((32..40).rev().map(|i| format!("词{i}")));
    assert_eq!(texts, expected);
}

/// 组类型按 (end, type) 分组排序，非组类型（sentence）直通原位。
#[test]
fn contextual_groups_by_end_and_type() {
    let mut source = FifoTranslation::new();
    source.append(phrase("甲", 2, 1.0));
    source.append(phrase("乙", 2, 5.0));
    source.append(Arc::new(engine::candidate::SimpleCandidate::new(
        "sentence", 0, 2, "句",
    )));
    source.append(phrase("丙", 2, 3.0));
    source.append(phrase("丁", 5, 2.0));
    let mut translation = ContextualTranslation::new(
        Box::new(source),
        "abcde".to_string(),
        "上文".to_string(),
        Arc::new(ZeroGrammar),
    );
    // 第一组 (2, phrase) 乙(5)/甲(1)；句直通；丙与丁换 end 排空入缓存。
    assert_eq!(drain(&mut translation), ["乙", "甲", "句", "丙", "丁"]);
}
