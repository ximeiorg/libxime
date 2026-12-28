//! `t9_filter` 的候选包装：把数字 preedit 转成拼音，其余字段透传。

use std::any::Any;
use std::sync::Arc;

use engine::candidate::{Candidate, CandidatePtr};

pub struct T9PreeditCandidate {
    inner: CandidatePtr,
    preedit: String,
    /// 构造时拼上 `'t9` 后缀（`item->type() + "'t9"`）。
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

/// 候选是否为可提权的首音节单字（对齐参考 `IsPromotableSingle`）：
/// 真实候选为单音节 Phrase、文本为单个汉字（CJK 扩展 A 及以后）、非 completion。
pub fn is_promotable_single(candidate: &CandidatePtr) -> bool {
    let Some(genuine) = engine::candidate::get_genuine_candidate(Some(candidate)) else {
        return false;
    };
    if genuine.start() != 0 {
        return false;
    }
    if genuine.candidate_type() == "completion" {
        return false;
    }
    if genuine
        .as_any()
        .downcast_ref::<engine::candidate::PhraseCandidate>()
        .is_none()
    {
        return false;
    }
    let Some(code) = genuine.code() else {
        return false;
    };
    if code.split_whitespace().count() != 1 {
        return false;
    }
    let mut chars = genuine.text().chars();
    matches!(
        (chars.next(), chars.next()),
        (Some(ch), None) if (ch as u32) >= 0x3400
    )
}

/// 首音节单字提权（三相）：
/// 头部流式供给 `promote_after` 个候选后，从最后一个头部候选起物化后缀窗口
/// （上限 100），窗口内单字提升到窗口头部（至多 `promote_max` 个，0 = 不限），
/// 其余按原序供给。窗口首项与头部末项重叠，重复项由下游 uniquifier 原地
/// 合并（`uniquified` 候选）。
pub fn promote_single_chars_window(
    mut candidates: Vec<CandidatePtr>,
    promote_after: usize,
    promote_max: usize,
) -> Vec<CandidatePtr> {
    if promote_after == 0 || candidates.len() < promote_after {
        return candidates;
    }
    const SCAN_CAP: usize = 100;
    let window_start = promote_after - 1;
    let window_end = (window_start + SCAN_CAP).min(candidates.len());
    // 只提首音节（start==0）、
    // 单字 Phrase；后缀里 start>0 的词条不参与，避免误造重复候选。
    let flags: Vec<bool> = candidates[window_start..window_end]
        .iter()
        .map(is_promotable_single)
        .collect();
    let order = crate::filter::build_single_char_promotion_order(&flags, 0, promote_max);
    let mut out: Vec<CandidatePtr> = candidates[..promote_after].to_vec();
    out.extend(
        order
            .into_iter()
            .map(|index| candidates[window_start + index].clone()),
    );
    out.extend(candidates[window_end..].iter().cloned());
    candidates = out;
    candidates
}

/// 按 `t9/isDisplayOriginalPreedit` 转换一个候选；无需转换时原样返回。
/// 引擎级 `t9_filter`（engine/filters 链）：逐候选转换 preedit + 单字提权，
/// 产出 FifoTranslation 供菜单惰性拉取。
pub struct T9EngineFilter {
    display_original: bool,
    promote_after: usize,
    promote_max: usize,
    /// 链上有 uniquifier 时，提权窗口重叠产生的重复单字主动合并为
    /// `uniquified`（同影子路径的首页槽位语义）。
    uniquify: bool,
}

impl T9EngineFilter {
    pub fn new(
        display_original: bool,
        promote_after: usize,
        promote_max: usize,
        uniquify: bool,
    ) -> Self {
        Self {
            display_original,
            promote_after,
            promote_max,
            uniquify,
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
        // 单字提权仅对全数字输入启用（含分词键/撇号时首音节已收敛）。
        let all_digits = !input.is_empty() && input.bytes().all(|byte| byte.is_ascii_digit());
        let promote_after = if all_digits { self.promote_after } else { 0 };
        pulled = promote_single_chars_window(pulled, promote_after, self.promote_max);
        if self.uniquify && all_digits {
            pulled = engine::candidate::uniquify_candidates(pulled);
        }
        let mut fifo = engine::translation::FifoTranslation::new();
        for candidate in pulled {
            fifo.append(candidate);
        }
        Box::new(fifo)
    }
}

pub fn convert_candidate(candidate: CandidatePtr, display_original: bool) -> CandidatePtr {
    cache_phrase_code(&candidate);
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

fn cache_phrase_code(candidate: &CandidatePtr) {
    let Some(genuine) = engine::candidate::get_genuine_candidate(Some(candidate)) else {
        return;
    };
    if genuine
        .as_any()
        .downcast_ref::<engine::candidate::PhraseCandidate>()
        .is_none()
    {
        return;
    }
    let Some(code) = genuine.code() else {
        return;
    };
    if code.is_empty() {
        return;
    }
    crate::processor::cache_phrase_code(genuine.text(), &genuine.comment(), code);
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

    fn phrase_candidate(text: &str, code: &str, candidate_type: &str) -> CandidatePtr {
        Arc::new(
            engine::candidate::PhraseCandidate::new(
                candidate_type,
                0,
                2,
                engine::candidate::PhraseEntry {
                    text: text.to_string(),
                    ..Default::default()
                },
            )
            .with_code_string(code),
        )
    }

    #[test]
    fn promotable_single_requires_single_syllable_han_phrase() {
        assert!(is_promotable_single(&phrase_candidate(
            "你", "ni", "phrase"
        )));
        let multi_syllable = phrase_candidate("你好", "ni hao", "phrase");
        assert!(!is_promotable_single(&multi_syllable));
        let completion = phrase_candidate("你", "ni", "completion");
        assert!(!is_promotable_single(&completion));
        let latin = phrase_candidate("a", "a", "phrase");
        assert!(!is_promotable_single(&latin));
        let simple: CandidatePtr = Arc::new(SimpleCandidate::new("phrase", 0, 2, "你"));
        assert!(!is_promotable_single(&simple));
    }
}
