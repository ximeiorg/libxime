//! `charset_filter`：过滤扩展 CJK 字符，对应 C++ `gear/charset_filter.cc`。

use engine::candidate::CandidatePtr;

pub fn is_extended_cjk(ch: u32) -> bool {
    matches!(ch,
        0x3400..=0x4DBF
        | 0x20000..=0x2A6DF
        | 0x2A700..=0x2B73F
        | 0x2B740..=0x2B81F
        | 0x2B820..=0x2CEAF
        | 0x2CEB0..=0x2EBEF
        | 0x30000..=0x3134F
        | 0x31350..=0x323AF
        | 0x2EBF0..=0x2EE5F
        | 0x323B0..=0x3347F
        | 0xF900..=0xFAFF
        | 0x2F800..=0x2FA1F)
}

pub fn contains_extended_cjk(text: &str) -> bool {
    text.chars().any(|ch| is_extended_cjk(ch as u32))
}

pub fn filter_text(text: &str) -> bool {
    !contains_extended_cjk(text)
}

pub fn filter_candidates(candidates: Vec<CandidatePtr>) -> Vec<CandidatePtr> {
    candidates
        .into_iter()
        .filter(|candidate| filter_text(candidate.text()))
        .collect()
}
