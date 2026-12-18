//! `charset_filter`：过滤扩展 CJK 字符的组件与懒过滤翻译。

use crate::candidate::CandidatePtr;
use crate::context::Context;
use crate::filter::Filter;
use crate::segmentation::Segment;
use crate::translation::Translation;

/// CJK 扩展区/兼容区判定（基本区 A–J 扩展、兼容表意文字及补充）。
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

/// 文本是否通过过滤（不含扩展 CJK）。
pub fn filter_text(text: &str) -> bool {
    !contains_extended_cjk(text)
}

/// 懒过滤翻译：跳过文本含扩展 CJK 的候选。
pub struct CharsetFilterTranslation {
    source: Box<dyn Translation>,
    cache: Option<CandidatePtr>,
    located: bool,
    exhausted: bool,
}

impl CharsetFilterTranslation {
    pub fn new(source: Box<dyn Translation>) -> Self {
        let exhausted = source.exhausted();
        Self {
            source,
            cache: None,
            located: false,
            exhausted,
        }
    }

    /// 推进源流到首个通过过滤的候选。
    fn locate(&mut self) {
        while !self.source.exhausted() {
            match self.source.peek() {
                Some(candidate) if filter_text(candidate.text()) => {
                    self.cache = Some(candidate);
                    self.located = true;
                    return;
                }
                Some(_) => {
                    self.source.next();
                }
                None => break,
            }
        }
        self.cache = None;
        self.located = false;
        self.exhausted = true;
    }
}

impl Translation for CharsetFilterTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        if !self.source.next() {
            self.exhausted = true;
            return false;
        }
        self.locate();
        if self.located {
            return true;
        }
        self.exhausted = true;
        false
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            return None;
        }
        if !self.located {
            self.locate();
        }
        self.cache.clone()
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
        if exhausted {
            self.source.set_exhausted(true);
        }
    }
}

/// `charset_filter` / `cjk_minifier` 组件：默认命名空间（空或 `filter`）
/// 且未开 `extended_charset` 选项时过滤扩展 CJK；带 `@实例名` 的其它命名
/// 空间不做过滤（基础组件不支持命名空间参数）。
pub struct CharsetEngineFilter {
    name_space: String,
    tags: Vec<String>,
}

impl CharsetEngineFilter {
    pub fn new(name_space: impl Into<String>, tags: Vec<String>) -> Self {
        Self {
            name_space: name_space.into(),
            tags,
        }
    }
}

impl Filter for CharsetEngineFilter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        let _ = candidates;
        translation
    }

    fn applies_to_segment(&self, segment: &Segment) -> bool {
        if self.tags.is_empty() {
            return true;
        }
        let tags: Vec<&str> = self.tags.iter().map(String::as_str).collect();
        segment.has_any_tag_in(&tags)
    }

    fn apply_with_context(
        &mut self,
        translation: Box<dyn Translation>,
        candidates: &mut Vec<CandidatePtr>,
        input: &str,
        context: &Context,
    ) -> Box<dyn Translation> {
        let default_ns = self.name_space.is_empty() || self.name_space == "filter";
        if default_ns && !context.get_option("extended_charset") {
            return Box::new(CharsetFilterTranslation::new(translation));
        }
        let _ = (candidates, input);
        translation
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate::SimpleCandidate;
    use crate::translation::FifoTranslation;

    fn fifo(texts: &[&str]) -> Box<dyn Translation> {
        let mut fifo = FifoTranslation::new();
        for text in texts {
            fifo.append(std::sync::Arc::new(SimpleCandidate::new(
                "phrase",
                0,
                text.len(),
                *text,
            )));
        }
        Box::new(fifo)
    }

    fn drain(translation: &mut Box<dyn Translation>) -> Vec<String> {
        let mut out = Vec::new();
        while let Some(candidate) = translation.peek() {
            out.push(candidate.text().to_string());
            translation.next();
        }
        out
    }

    #[test]
    fn translation_skips_extended_cjk() {
        let mut translation: Box<dyn Translation> =
            Box::new(CharsetFilterTranslation::new(fifo(&[
                "你", "㐀", "好", "𰀀x",
            ])));
        assert_eq!(drain(&mut translation), vec!["你", "好"]);
    }

    #[test]
    fn translation_all_filtered_exhausts() {
        let mut translation: Box<dyn Translation> =
            Box::new(CharsetFilterTranslation::new(fifo(&["㐀", "㑏"])));
        assert!(translation.peek().is_none());
        assert!(translation.exhausted());
    }

    #[test]
    fn component_filters_with_default_namespace() {
        let mut filter = CharsetEngineFilter::new("filter", Vec::new());
        let context = Context::default();
        let mut translation =
            filter.apply_with_context(fifo(&["你", "㐀", "好"]), &mut Vec::new(), "", &context);
        assert_eq!(drain(&mut translation), vec!["你", "好"]);
    }

    #[test]
    fn component_passes_through_with_extended_charset_option() {
        let mut filter = CharsetEngineFilter::new("filter", Vec::new());
        let mut context = Context::default();
        context.set_option("extended_charset", true);
        let mut translation =
            filter.apply_with_context(fifo(&["你", "㐀"]), &mut Vec::new(), "", &context);
        assert_eq!(drain(&mut translation), vec!["你", "㐀"]);
    }

    #[test]
    fn component_passes_through_with_namespaced_instance() {
        let mut filter = CharsetEngineFilter::new("rev", Vec::new());
        let context = Context::default();
        let mut fifo = FifoTranslation::new();
        fifo.append(std::sync::Arc::new(SimpleCandidate::new(
            "phrase", 0, 3, "㐀",
        )));
        let translation = filter.apply_with_context(
            Box::new(fifo) as Box<dyn Translation>,
            &mut Vec::new(),
            "",
            &context,
        );
        assert!(!translation.exhausted());
    }
}
