//! Translator/echo_translator 的最小实现

use crate::candidate::{CandidatePtr, SimpleCandidate};
use crate::context::Context;
use crate::segmentation::Segmentation;
use crate::translation::{FifoTranslation, Translation};

pub trait Translator: Send {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>>;

    /// 带上下文的翻译入口。
    ///
    /// 需要读方案开关的翻译器（标点要按 `full_shape` 换全/半角表）覆盖这个
    /// 方法；默认忽略上下文，行为与 [`Translator::translate`] 相同。
    fn translate_in(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
        _context: &Context,
    ) -> Option<Box<dyn Translation>> {
        self.translate(input, segmentation)
    }

    /// 翻译器在本段设置的提示文本（如反查前缀 `tips`），由引擎写回 segment。
    fn take_prompt(&mut self) -> Option<String> {
        None
    }
}

/// 不产出任何候选的占位翻译器（装配失败时使用，避免伪造 echo 候选）。
#[derive(Default)]
pub struct EmptyTranslator;

impl Translator for EmptyTranslator {
    fn translate(
        &mut self,
        _input: &str,
        _segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        None
    }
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
