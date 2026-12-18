//! Filter 接口。

use crate::candidate::CandidatePtr;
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
