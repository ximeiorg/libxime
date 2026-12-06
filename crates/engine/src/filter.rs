//! Filter 接口，对应 `src/rime/filter.h`。

use crate::candidate::CandidatePtr;
use crate::translation::Translation;

pub trait Filter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation>;
}
