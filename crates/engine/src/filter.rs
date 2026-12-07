//! Filter 接口。

use crate::candidate::CandidatePtr;
use crate::translation::Translation;

pub trait Filter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation>;
}
