use std::sync::Arc;

use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::filter::Filter;
use engine::translation::{FifoTranslation, Translation};

use crate::convert::*;
use crate::runtime::LuaRuntime;

/// A `lua_filter@*module` component.
pub struct LuaFilter {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
    tags: Vec<String>,
    tags_match: bool,
}

impl LuaFilter {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        let tags_match = if let Ok(runtime) = runtime.lock() {
            runtime.init_component(&module);
            runtime.has_tags_match(&module)
        } else {
            false
        };
        Self {
            runtime,
            module,
            tags: Vec::new(),
            tags_match,
        }
    }

    /// 为空表示匹配所有段。
    pub fn with_tags(mut self, tags: Vec<String>) -> Self {
        self.tags = tags;
        self
    }

    fn matches_segments(&self, segments: &[engine::segmentation::Segment]) -> bool {
        if segments.is_empty() {
            return true;
        }
        if self.tags_match {
            let segments: Vec<(usize, usize, Vec<String>)> = segments
                .iter()
                .map(|segment| {
                    (
                        segment.start,
                        segment.end,
                        segment.tags.iter().cloned().collect(),
                    )
                })
                .collect();
            if let Ok(runtime) = self.runtime.lock() {
                return runtime.tags_match(&self.module, &segments).unwrap_or(false);
            }
            return false;
        }
        if self.tags.is_empty() {
            return true;
        }
        segments.iter().any(|segment| {
            segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
        })
    }
}

impl LuaFilter {
    pub fn apply_with_input(
        &mut self,
        translation: Box<dyn Translation>,
        input_text: &str,
    ) -> Box<dyn Translation> {
        self.apply_with_segments(translation, input_text, &[])
    }

    pub fn apply_with_segments(
        &mut self,
        mut translation: Box<dyn Translation>,
        input_text: &str,
        segments: &[engine::segmentation::Segment],
    ) -> Box<dyn Translation> {
        if !self.matches_segments(segments) {
            return translation;
        }
        let mut input = Vec::new();
        let mut original: Vec<CandidatePtr> = Vec::new();
        while let Some(candidate) = translation.peek() {
            original.push(candidate.clone());
            let mut item = LuaCandidate {
                text: candidate.text().to_string(),
                comment: candidate.comment(),
                kind: candidate.candidate_type().to_string(),
                start: candidate.start() as i64,
                end: candidate.end() as i64,
                quality: candidate.quality(),
            };
            if item.kind.is_empty() {
                item.kind = "Simple".to_string();
            }
            input.push(item);
            if !translation.next() {
                break;
            }
        }
        let output = match self.runtime.lock() {
            Ok(runtime) => runtime.run_filter(&self.module, &input, input_text),
            Err(_) => return Box::new(fifo_from(original)),
        };
        if let Err(error) = &output
            && let Ok(runtime) = self.runtime.lock()
        {
            eprintln!(
                "lua filter {} error: {}",
                self.module,
                runtime.error_text(error)
            );
        }
        if output.is_err() {
            // LuaFilter 出错时保留原 translation，不能把候选清空。
            return Box::new(fifo_from(original));
        }
        let mut result = FifoTranslation::new();
        if let Ok(output) = output {
            for item in output {
                let candidate = SimpleCandidate::new(
                    if item.kind.is_empty() {
                        "Simple"
                    } else {
                        &item.kind
                    },
                    item.start.max(0) as usize,
                    item.end.max(0) as usize,
                    item.text,
                )
                .with_comment(item.comment)
                .with_quality(item.quality);
                result.append(Arc::new(candidate));
            }
        }
        Box::new(result)
    }
}

pub(crate) fn fifo_from(candidates: Vec<CandidatePtr>) -> FifoTranslation {
    let mut result = FifoTranslation::new();
    for candidate in candidates {
        result.append(candidate);
    }
    result
}

impl Filter for LuaFilter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        self.apply_with_input(translation, "")
    }
}
