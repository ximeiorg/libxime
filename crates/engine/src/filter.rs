//! Filter 接口。

use crate::candidate::CandidatePtr;
use crate::context::Context;
use crate::segmentation::Segment;
use crate::translation::Translation;

pub trait Filter: Send {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation>;

    /// 是否作用于给定段（默认 true）。
    fn applies_to_segment(&self, _segment: &Segment) -> bool {
        true
    }

    /// 带当前输入串的装配（如全数字门控）；默认忽略输入。
    fn apply_with_input(
        &mut self,
        translation: Box<dyn Translation>,
        candidates: &mut Vec<CandidatePtr>,
        input: &str,
    ) -> Box<dyn Translation> {
        let _ = input;
        self.apply(translation, candidates)
    }

    /// 带上下文的装配（如 charset 要读 `extended_charset` 选项）；
    /// 默认忽略上下文。
    fn apply_with_context(
        &mut self,
        translation: Box<dyn Translation>,
        candidates: &mut Vec<CandidatePtr>,
        input: &str,
        context: &Context,
    ) -> Box<dyn Translation> {
        let _ = context;
        self.apply_with_input(translation, candidates, input)
    }
}

/// 透传过滤器：用于组件装配失败时的占位。
pub struct NoopFilter;

impl Filter for NoopFilter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        translation
    }
}

/// 懒去重挂上翻译流。
pub struct UniquifierFilter;

impl Filter for UniquifierFilter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        Box::new(crate::translation::UniquifiedTranslation::new(translation))
    }
}

/// `single_char_filter`：把开头连续的 table/user_table 候选里的单字提到最前，
/// 其余按原序跟随（首个非表类候选起整段留在原位）。
pub struct SingleCharFilter;

impl Filter for SingleCharFilter {
    fn apply(
        &mut self,
        mut translation: Box<dyn Translation>,
        candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        let mut pulled: Vec<CandidatePtr> = Vec::new();
        while let Some(candidate) = translation.peek() {
            pulled.push(candidate);
            translation.next();
        }
        let mut top = Vec::new();
        let mut bottom = Vec::new();
        let mut rest = Vec::new();
        let mut in_table_run = true;
        for candidate in pulled {
            let genuine = crate::candidate::get_genuine_candidate(Some(&candidate));
            let table_candidate = genuine.as_ref().is_some_and(|genuine| {
                genuine
                    .as_any()
                    .downcast_ref::<crate::candidate::PhraseCandidate>()
                    .is_some()
                    && matches!(genuine.candidate_type(), "table" | "user_table")
            });
            if in_table_run && table_candidate {
                if candidate.text().chars().count() == 1 {
                    top.push(candidate);
                } else {
                    bottom.push(candidate);
                }
            } else {
                in_table_run = false;
                rest.push(candidate);
            }
        }
        top.extend(bottom);
        top.extend(rest);
        let mut fifo = crate::translation::FifoTranslation::new();
        for candidate in top {
            fifo.append(candidate);
        }
        let _ = candidates;
        Box::new(fifo)
    }
}
