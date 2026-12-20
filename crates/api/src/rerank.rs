//! `ContextualTranslation` 影子路径近似（C++ `gear/contextual_translation.cc`）：
//! 组类型按 (end, type) 分组、组内以原权重 + grammar 评分重排，非组类型直通。

use engine::candidate::{CandidatePtr, PhraseCandidate};

/// 参与上下文加权的候选类型（C++ Replenish 的分组门）。
fn is_contextual_type(candidate_type: &str) -> bool {
    matches!(
        candidate_type,
        "phrase" | "user_phrase" | "table" | "user_table" | "completion"
    )
}

/// 排序权重：Phrase 用词条 weight，其余退化为 quality（同引擎路径）。
fn weight_of(candidate: &CandidatePtr) -> f64 {
    candidate
        .as_any()
        .downcast_ref::<PhraseCandidate>()
        .map(|phrase| phrase.weight())
        .unwrap_or_else(|| candidate.quality())
}

/// C++ `Evaluate`：原权重 + grammar 评分；`is_rear` 以输入长度为终点。
/// Phrase 就地写入新权重（同 C++ 改 `entry_->weight`），供下游读取；
/// 非 Phrase 组类型（影子路径可能出现）保留原候选，评分只在排序键生效。
fn evaluate(
    candidate: &CandidatePtr,
    grammar: &dyn engine::poet::Grammar,
    preceding: &str,
    input_len: usize,
) -> (f64, CandidatePtr) {
    let is_rear = candidate.end() == input_len;
    let query = grammar.query(preceding, candidate.text(), is_rear);
    let Some(phrase) = candidate.as_any().downcast_ref::<PhraseCandidate>() else {
        return (weight_of(candidate) + query, candidate.clone());
    };
    let mut phrase = phrase.clone();
    phrase.set_weight(phrase.weight() + query);
    (phrase.weight(), std::sync::Arc::new(phrase))
}

/// 按 C++ Replenish/AppendToCache 的口径重排影子候选流。
pub fn rerank_contextual(
    candidates: Vec<engine::candidate::CandidatePtr>,
    grammar: &dyn engine::poet::Grammar,
    preceding: &str,
    input_len: usize,
) -> Vec<engine::candidate::CandidatePtr> {
    let mut result: Vec<engine::candidate::CandidatePtr> = Vec::new();
    let mut group: Vec<(f64, engine::candidate::CandidatePtr)> = Vec::new();
    let mut group_key: Option<(usize, String)> = None;
    let flush = |group: &mut Vec<(f64, engine::candidate::CandidatePtr)>,
                 result: &mut Vec<engine::candidate::CandidatePtr>| {
        if group.is_empty() {
            return;
        }
        group.sort_by(|left, right| {
            right
                .0
                .partial_cmp(&left.0)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        result.extend(group.iter().map(|(_, candidate)| candidate.clone()));
    };
    for candidate in candidates {
        if !is_contextual_type(candidate.candidate_type()) {
            // 非组类型：排空上一组后直通（同 C++ 直接入 cache）。
            flush(&mut group, &mut result);
            group_key = None;
            result.push(candidate);
            continue;
        }
        let key = (candidate.end(), candidate.candidate_type().to_string());
        if group_key.as_ref().is_some_and(|current| *current != key) {
            flush(&mut group, &mut result);
        }
        group_key = Some(key);
        group.push(evaluate(&candidate, grammar, preceding, input_len));
    }
    flush(&mut group, &mut result);
    result
}
