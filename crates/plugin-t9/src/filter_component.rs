//! `t9_filter` 的候选包装：把数字 preedit 转成拼音，其余字段透传。

use std::any::Any;
use std::sync::Arc;

use engine::candidate::{Candidate, CandidatePtr};

pub struct T9PreeditCandidate {
    inner: CandidatePtr,
    preedit: String,
}

impl T9PreeditCandidate {
    pub fn new(inner: CandidatePtr, preedit: impl Into<String>) -> Self {
        Self {
            inner,
            preedit: preedit.into(),
        }
    }
}

impl Candidate for T9PreeditCandidate {
    fn candidate_type(&self) -> &str {
        self.inner.candidate_type()
    }

    fn start(&self) -> usize {
        self.inner.start()
    }

    fn end(&self) -> usize {
        self.inner.end()
    }

    fn quality(&self) -> f64 {
        self.inner.quality()
    }

    fn text(&self) -> &str {
        self.inner.text()
    }

    fn comment(&self) -> String {
        self.inner.comment()
    }

    fn preedit(&self) -> String {
        self.preedit.clone()
    }

    fn code(&self) -> Option<&str> {
        self.inner.code()
    }

    fn genuine(&self) -> Option<CandidatePtr> {
        Some(Arc::clone(&self.inner))
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// 按 `t9/isDisplayOriginalPreedit` 转换一个候选；无需转换时原样返回。
pub fn convert_candidate(candidate: CandidatePtr, display_original: bool) -> CandidatePtr {
    if display_original {
        return candidate;
    }
    let converted = crate::preedit::convert_candidate_preedit(
        &candidate.preedit(),
        &candidate.comment(),
        candidate.text(),
    );
    if converted == candidate.preedit() {
        candidate
    } else {
        Arc::new(T9PreeditCandidate::new(candidate, converted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine::candidate::SimpleCandidate;

    fn candidate() -> CandidatePtr {
        Arc::new(
            SimpleCandidate::new("phrase", 0, 2, "你")
                .with_preedit("54")
                .with_comment("ni"),
        )
    }

    #[test]
    fn converts_digit_preedit_to_pinyin() {
        let converted = convert_candidate(candidate(), false);
        assert_eq!(converted.preedit(), "ni");
        assert_eq!(converted.text(), "你");
        assert!(converted.genuine().is_some());
    }

    #[test]
    fn display_original_keeps_digit_preedit() {
        let converted = convert_candidate(candidate(), true);
        assert_eq!(converted.preedit(), "54");
    }
}
