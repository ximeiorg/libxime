//! Translator/echo_translator 的最小实现，对应 `src/rime/translator.h` 与
//! `src/rime/gear/echo_translator.cc`。

use crate::candidate::{CandidatePtr, SimpleCandidate};
use crate::segmentation::Segmentation;
use crate::translation::{FifoTranslation, Translation};

pub trait Translator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>>;
}

/// 把每个输入段原样作为候选。
#[derive(Default)]
pub struct EchoTranslator;

impl Translator for EchoTranslator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        let mut translation = FifoTranslation::new();
        for segment in segmentation.segments() {
            let text = input
                .get(segment.start..segment.end)
                .unwrap_or("")
                .to_string();
            let candidate: CandidatePtr = std::sync::Arc::new(SimpleCandidate::new(
                "echo",
                segment.start,
                segment.end,
                text,
            ));
            translation.append(candidate);
        }
        if translation.size() == 0 {
            None
        } else {
            Some(Box::new(translation))
        }
    }
}
