//! `t9_filter` 的候选包装：把数字 preedit 转成拼音，其余字段透传。

use std::any::Any;
use std::sync::Arc;

use engine::candidate::{Candidate, CandidatePtr};

pub struct T9PreeditCandidate {
    inner: CandidatePtr,
    preedit: String,
    /// 同 C++：构造时拼上 `'t9` 后缀（`item->type() + "'t9"`）。
    candidate_type: String,
}

impl T9PreeditCandidate {
    pub fn new(inner: CandidatePtr, preedit: impl Into<String>) -> Self {
        let candidate_type = format!("{}'t9", inner.candidate_type());
        Self {
            inner,
            preedit: preedit.into(),
            candidate_type,
        }
    }
}

impl Candidate for T9PreeditCandidate {
    fn candidate_type(&self) -> &str {
        &self.candidate_type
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
/// 引擎级 `t9_filter`：同 C++ `T9Translation`（engine/filters 链）——
/// 逐候选转换 preedit + 单字提权，产出 FifoTranslation 供菜单惰性拉取。
pub struct T9EngineFilter {
    display_original: bool,
    promote_after: usize,
    promote_max: usize,
}

impl T9EngineFilter {
    pub fn new(display_original: bool, promote_after: usize, promote_max: usize) -> Self {
        Self {
            display_original,
            promote_after,
            promote_max,
        }
    }
}

impl engine::filter::Filter for T9EngineFilter {
    fn apply(
        &mut self,
        translation: Box<dyn engine::translation::Translation>,
        candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn engine::translation::Translation> {
        self.apply_with_input(translation, candidates, "")
    }

    fn apply_with_input(
        &mut self,
        mut translation: Box<dyn engine::translation::Translation>,
        _candidates: &mut Vec<CandidatePtr>,
        input: &str,
    ) -> Box<dyn engine::translation::Translation> {
        let mut pulled: Vec<CandidatePtr> = Vec::new();
        while let Some(candidate) = translation.peek() {
            pulled.push(candidate);
            translation.next();
        }
        if !self.display_original {
            for candidate in pulled.iter_mut() {
                *candidate = convert_candidate(candidate.clone(), false);
            }
        }
        // 同 C++ `T9Filter::Apply`：单字提权仅对全数字输入启用。
        let all_digits = !input.is_empty() && input.chars().all(|c| c.is_ascii_digit());
        let promote_after = if all_digits { self.promote_after } else { 0 };
        if promote_after > 0 && pulled.len() >= promote_after {
            // 同 C++ `T9Translation` 三相：头部流式供给 promote_after 个候选后，
            // 从最后一个头部候选起物化后缀窗口（上限 100），窗口内单字提升到
            // 窗口头部（至多 promote_max 个，0 = 不限），其余按原序供给。
            // 窗口首项与头部末项重叠，重复项由下游 uniquifier 原地合并
            // （同 C++ 菜单槽位的 `uniquified` 候选）。
            const SCAN_CAP: usize = 100;
            let window_start = promote_after - 1;
            let window_end = (window_start + SCAN_CAP).min(pulled.len());
            let flags: Vec<bool> = pulled[window_start..window_end]
                .iter()
                .map(|candidate| candidate.text().chars().count() == 1)
                .collect();
            let order =
                crate::filter::build_single_char_promotion_order(&flags, 0, self.promote_max);
            let mut out: Vec<CandidatePtr> = pulled[..promote_after].to_vec();
            out.extend(
                order
                    .into_iter()
                    .map(|index| pulled[window_start + index].clone()),
            );
            out.extend(pulled[window_end..].iter().cloned());
            pulled = out;
        }
        let mut fifo = engine::translation::FifoTranslation::new();
        for candidate in pulled {
            fifo.append(candidate);
        }
        Box::new(fifo)
    }
}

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
