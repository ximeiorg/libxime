//! 简化候选过滤器，对应 `src/rime/gear/simplifier.{h,cc}` 的 Convert 部分。
//!
//! OpenCC 具体转换通过 `Converter` trait 注入；当前测试覆盖 FakeOpencc
//! 路径，真实 OpenCC 词典后续接入。

use engine::candidate::{CandidatePtr, ShadowCandidate};

pub trait Converter {
    fn convert_word(&mut self, text: &str) -> Option<Vec<String>>;
    fn convert_text(&mut self, text: &str) -> Option<String>;
}

pub struct Simplifier<C> {
    converter: C,
}

impl<C: Converter> Simplifier<C> {
    pub fn new(converter: C) -> Self {
        Self { converter }
    }

    pub fn convert(&mut self, candidate: &CandidatePtr, result: &mut Vec<CandidatePtr>) -> bool {
        let text = candidate.text().to_string();
        if let Some(forms) = self.converter.convert_word(&text) {
            for form in forms {
                if form == text {
                    result.push(candidate.clone());
                } else {
                    let shadow =
                        ShadowCandidate::new(candidate.clone(), "simplified").with_text(form);
                    result.push(std::sync::Arc::new(shadow));
                }
            }
            return true;
        }
        if let Some(simplified) = self.converter.convert_text(&text) {
            let shadow =
                ShadowCandidate::new(candidate.clone(), "simplified").with_text(simplified);
            result.push(std::sync::Arc::new(shadow));
            return true;
        }
        false
    }
}
