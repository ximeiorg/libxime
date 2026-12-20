//! 上下文建议重排（C++ `gear/contextual_translation.cc`）。
//!
//! 翻译器带 `contextual_suggestions` 开关且 preceding 非空时，由
//! `translate_in` 包在 Distinct 之外：按 (end, type) 分组拉取候选，
//! 组内用 grammar 加权（`weight + query(preceding, text, is_rear)`）后
//! 按权重降序供给，非组类型直通。

use std::sync::Arc;

use crate::candidate::{CandidatePtr, PhraseCandidate};
use crate::poet::Grammar;
use crate::translation::Translation;

/// Replenish 单批候选上限（C++ kContextualSearchLimit）。
const CONTEXTUAL_SEARCH_LIMIT: usize = 32;

/// 参与上下文加权的候选类型（C++ Replenish 的分组门）。
fn is_contextual_type(candidate_type: &str) -> bool {
    matches!(
        candidate_type,
        "phrase" | "user_phrase" | "table" | "user_table" | "completion"
    )
}

/// 排序权重：Phrase 用词条 weight，其余退化为 quality。
fn weight_of(candidate: &CandidatePtr) -> f64 {
    candidate
        .as_any()
        .downcast_ref::<PhraseCandidate>()
        .map(|phrase| phrase.weight())
        .unwrap_or_else(|| candidate.quality())
}

pub struct ContextualTranslation {
    source: Box<dyn Translation>,
    /// 全量输入串；`is_rear` 以它的长度为终点（C++ `input_.length()`）。
    input: String,
    preceding: String,
    grammar: Arc<dyn Grammar + Send + Sync>,
    cache: Vec<CandidatePtr>,
    cache_pos: usize,
}

impl ContextualTranslation {
    pub fn new(
        source: Box<dyn Translation>,
        input: String,
        preceding: String,
        grammar: Arc<dyn Grammar + Send + Sync>,
    ) -> Self {
        Self {
            source,
            input,
            preceding,
            grammar,
            cache: Vec::new(),
            cache_pos: 0,
        }
    }

    /// 拉一批（缓存未消费部分 ≤32，同 C++ `cache_.size()` 随 pop 递减）：
    /// 组类型按 (end, type) 分组求值，换组时先排空上一组；非组类型直通缓存。
    fn replenish(&mut self) {
        let mut queue: Vec<CandidatePtr> = Vec::new();
        let mut end_pos = 0;
        let mut last_type = String::new();
        while !self.source.exhausted()
            && self.cache.len().saturating_sub(self.cache_pos) + queue.len()
                < CONTEXTUAL_SEARCH_LIMIT
        {
            let Some(candidate) = self.source.peek() else {
                break;
            };
            if is_contextual_type(candidate.candidate_type()) {
                if end_pos != candidate.end() || last_type != candidate.candidate_type() {
                    end_pos = candidate.end();
                    last_type = candidate.candidate_type().to_string();
                    append_to_cache(&mut queue, &mut self.cache);
                }
                queue.push(self.evaluate(&candidate));
            } else {
                append_to_cache(&mut queue, &mut self.cache);
                self.cache.push(candidate);
            }
            if !self.source.next() {
                break;
            }
        }
        append_to_cache(&mut queue, &mut self.cache);
    }

    /// C++ Evaluate：`weight + grammar.query(preceding, text, is_rear)`。
    fn evaluate(&self, candidate: &CandidatePtr) -> CandidatePtr {
        let Some(phrase) = candidate.as_any().downcast_ref::<PhraseCandidate>() else {
            return candidate.clone();
        };
        let is_rear = candidate.end() == self.input.len();
        let weight = phrase.weight()
            + self
                .grammar
                .query(&self.preceding, candidate.text(), is_rear);
        let mut phrase = phrase.clone();
        phrase.set_weight(weight);
        Arc::new(phrase)
    }
}

/// C++ AppendToCache：组内按 weight 降序排入缓存。
fn append_to_cache(queue: &mut Vec<CandidatePtr>, cache: &mut Vec<CandidatePtr>) {
    if queue.is_empty() {
        return;
    }
    queue.sort_by(|left, right| {
        weight_of(right)
            .partial_cmp(&weight_of(left))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    cache.append(queue);
}

impl Translation for ContextualTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted() {
            return false;
        }
        self.cache_pos += 1;
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.cache_pos >= self.cache.len() && !self.source.exhausted() {
            self.replenish();
        }
        self.cache.get(self.cache_pos).cloned()
    }

    fn exhausted(&self) -> bool {
        self.source.exhausted() && self.cache_pos >= self.cache.len()
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.source.set_exhausted(exhausted);
    }
}
