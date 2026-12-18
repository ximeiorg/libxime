use std::collections::VecDeque;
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
    /// 段菜单装配门控时快照的当前段（组装时同步进 runtime，
    /// 协程立即被消费也能看到本轮段标签）。
    segment_snapshot: std::cell::RefCell<Option<(usize, usize, Vec<String>)>>,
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
            segment_snapshot: std::cell::RefCell::new(None),
        }
    }

    /// 组件模块名。
    pub fn module_name(&self) -> &str {
        &self.module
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

    /// 惰性版本：上游候选按需拉取，Lua 协程只在菜单需要候选时推进。
    pub fn apply_lazy_with_segments(
        &mut self,
        source: Box<dyn Translation>,
        input_text: &str,
        segments: &[engine::segmentation::Segment],
    ) -> Box<dyn Translation> {
        if !self.matches_segments(segments) {
            return source;
        }
        let id = match self.runtime.lock() {
            Ok(runtime) => match runtime.filter_begin(&self.module, input_text) {
                Ok(id) => id,
                Err(error) => {
                    eprintln!(
                        "lua filter {} BEGIN_ERR: {}",
                        self.module,
                        runtime.error_text(&error)
                    );
                    return source;
                }
            },
            Err(_) => return source,
        };
        Box::new(LuaFilterTranslation {
            runtime: self.runtime.clone(),
            module: self.module.clone(),
            input_text: input_text.to_string(),
            id,
            source: Some(source),
            buffer: VecDeque::new(),
            finished: false,
            error_logged: false,
        })
    }
}

fn to_candidate(item: LuaCandidate) -> CandidatePtr {
    Arc::new(
        SimpleCandidate::new(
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
        .with_quality(item.quality),
    )
}

/// 把 Lua 过滤协程包装成候选流。
struct LuaFilterTranslation {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
    /// 组装时的整串输入：协程被 clear 清掉后据此重挂。
    input_text: String,
    id: i64,
    source: Option<Box<dyn Translation>>,
    buffer: VecDeque<CandidatePtr>,
    finished: bool,
    error_logged: bool,
}

impl LuaFilterTranslation {
    fn pull_source(&mut self, max: usize) -> (Vec<LuaCandidate>, bool) {
        let mut chunk = Vec::new();
        if let Some(source) = self.source.as_mut() {
            // 批量向上游要：上游也是惰性过滤器时，这一次请求只跨一次解释器。
            let mut candidates = Vec::new();
            source.pull(&mut candidates, max.min(4096));
            chunk.reserve(candidates.len());
            for candidate in candidates {
                chunk.push(LuaCandidate {
                    text: candidate.text().to_string(),
                    comment: candidate.comment(),
                    kind: candidate.candidate_type().to_string(),
                    start: candidate.start() as i64,
                    end: candidate.end() as i64,
                    quality: candidate.quality(),
                });
            }
        }
        let eof = match self.source.as_ref() {
            Some(source) => source.exhausted(),
            None => true,
        };
        (chunk, eof)
    }

    fn fill(&mut self, want: usize) {
        while self.buffer.len() < want && !self.finished {
            let trace = std::env::var_os("XIME_LUA_TRACE").is_some();
            let need = want - self.buffer.len();
            let started = std::time::Instant::now();
            // set_input 开头的 clear 可能把组装期建的协程一并清掉（按键
            // 路径先 compose 后 set_input）；消费时发现缺失就重挂。
            let stale = match self.runtime.lock() {
                Ok(runtime) => !runtime.filter_exists(self.id),
                Err(_) => false,
            };
            if stale
                && let Ok(runtime) = self.runtime.lock()
                && let Ok(id) = runtime.filter_begin(&self.module, &self.input_text)
            {
                self.id = id;
            }
            let (chunk, eof) = self.pull_source(need);
            let inputs = chunk.len();
            let step = match self.runtime.lock() {
                Ok(runtime) => runtime.filter_step(self.id, need, &chunk, eof),
                Err(_) => {
                    self.finished = true;
                    break;
                }
            };
            let out = step.output.len();
            for item in step.output {
                self.buffer.push_back(to_candidate(item));
            }
            if trace {
                eprintln!(
                    "[fill] {} need={} inputs={} out={} eof={} took={}us",
                    self.module,
                    need,
                    inputs,
                    out,
                    eof,
                    started.elapsed().as_micros()
                );
            }
            if let Some(error) = step.error {
                if !self.error_logged {
                    eprintln!("lua filter {} error: {}", self.module, error);
                    self.error_logged = true;
                }
                // 出错时保留上游剩余候选，不能把候选清空。
                let (rest, _) = self.pull_source(usize::MAX);
                for item in rest {
                    self.buffer.push_back(to_candidate(item));
                }
                self.finished = true;
                break;
            }
            if step.done {
                self.finished = true;
                break;
            }
        }
    }
}

impl Translation for LuaFilterTranslation {
    fn next(&mut self) -> bool {
        if self.buffer.is_empty() {
            self.fill(1);
        }
        self.buffer.pop_front().is_some()
    }

    fn pull(&mut self, out: &mut Vec<CandidatePtr>, count: usize) {
        if self.buffer.len() < count {
            self.fill(count);
        }
        let take = count.min(self.buffer.len());
        out.extend(self.buffer.drain(..take));
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.buffer.is_empty() {
            self.fill(1);
        }
        self.buffer.front().cloned()
    }

    fn exhausted(&self) -> bool {
        self.buffer.is_empty() && self.finished
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        if exhausted {
            self.finished = true;
        }
    }
}

impl Drop for LuaFilterTranslation {
    fn drop(&mut self) {
        if let Ok(runtime) = self.runtime.try_lock() {
            runtime.filter_release(self.id);
        }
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

    fn apply_with_input(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
        input: &str,
    ) -> Box<dyn Translation> {
        // 引擎链装配：段门控已在 `applies_to_segment` 完成（同参考实现的
        // `AppliesToSegment` + `Apply` 分工），这里直接懒包装。
        self.apply_lazy_with_segments(translation, input, &[])
    }

    fn apply_with_context(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
        input: &str,
        context: &engine::context::Context,
    ) -> Box<dyn Translation> {
        // 装配时同步 runtime 分段：引擎翻译期间建的协程可能立即被消费
        // （菜单预取），协程读到的段标签必须是本轮分段的（同参考实现的
        // 实时 context）。段菜单装配用门控快照（此时 context 组合可能
        // 还未写回新分段）；整串兜底路径用 context。
        if let Ok(runtime) = self.runtime.lock() {
            let segments: Vec<(usize, usize, Vec<String>)> = self
                .segment_snapshot
                .borrow_mut()
                .take()
                .map(|entry| vec![entry])
                .unwrap_or_else(|| {
                    context
                        .composition()
                        .segments()
                        .iter()
                        .map(|segment| {
                            (
                                segment.start,
                                segment.end,
                                segment.tags.iter().cloned().collect(),
                            )
                        })
                        .collect()
                });
            runtime.set_engine_segments(&segments);
            runtime.update_context(input);
        }
        self.apply_lazy_with_segments(translation, input, &[])
    }

    fn applies_to_segment(&self, segment: &engine::segmentation::Segment) -> bool {
        let entry = (
            segment.start,
            segment.end,
            segment.tags.iter().cloned().collect::<Vec<_>>(),
        );
        let matched = if self.tags_match {
            self.runtime
                .lock()
                .map(|runtime| {
                    runtime
                        .tags_match(&self.module, std::slice::from_ref(&entry))
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        } else if self.tags.is_empty() {
            true
        } else {
            segment.has_any_tag_in(&self.tags.iter().map(String::as_str).collect::<Vec<_>>())
        };
        if matched {
            *self.segment_snapshot.borrow_mut() = Some(entry);
        }
        matched
    }
}
