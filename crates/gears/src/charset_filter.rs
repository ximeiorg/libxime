//! `charset_filter` 的 Session 影子路径入口（组件在引擎侧）。

use engine::candidate::CandidatePtr;

pub use engine::charset_filter::{contains_extended_cjk, filter_text, is_extended_cjk};

pub fn filter_candidates(candidates: Vec<CandidatePtr>) -> Vec<CandidatePtr> {
    candidates
        .into_iter()
        .filter(|candidate| filter_text(candidate.text()))
        .collect()
}
