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

    /// 同 C++ `Filter::AppliesToSegment`（默认 true）。
    fn applies_to_segment(&self, _segment: &Segment) -> bool {
        true
    }

    /// 带当前输入串的装配（同 C++ `T9Filter::Apply` 的全数字门控）；默认忽略输入。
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

/// 同 C++ `Uniquifier::Apply`：懒去重挂上翻译流。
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
