use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use engine::candidate::CandidatePtr;
use engine::filter::Filter;
use engine::translation::{FifoTranslation, Translation};

use crate::convert::*;
use crate::runtime::LuaRuntime;

fn next_env_key(module: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("{module}#{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// A `lua_filter@*module` component.
pub struct LuaFilter {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
    env_key: String,
    tags: Vec<String>,
    tags_match: bool,
    /// 段菜单装配门控时快照的当前段（组装时同步进 runtime，
    /// 协程立即被消费也能看到本轮段标签）。
    segment_snapshot: std::cell::RefCell<Option<(usize, usize, Vec<String>)>>,
}

impl LuaFilter {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        let env_key = next_env_key(&module);
        let tags_match = if let Ok(runtime) = runtime.lock() {
            runtime.init_component_keyed(&module, &env_key);
            runtime.has_tags_match_keyed(&module, &env_key)
        } else {
            false
        };
        Self {
            runtime,
            module,
            env_key,
            tags: Vec::new(),
            tags_match,
            segment_snapshot: std::cell::RefCell::new(None),
        }
    }

    /// 使用已预先 `init_component_keyed` 的 env（schema 装配路径）。
    pub fn bound(
        runtime: Arc<std::sync::Mutex<LuaRuntime>>,
        module: impl Into<String>,
        env_key: impl Into<String>,
    ) -> Self {
        let module = module.into();
        let env_key = env_key.into();
        let tags_match = if let Ok(runtime) = runtime.lock() {
            runtime.has_tags_match_keyed(&module, &env_key)
        } else {
            false
        };
        Self {
            runtime,
            module,
            env_key,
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
            if let Ok(runtime) = self.runtime.lock() {
                return runtime
                    .tags_match_engine_segments_keyed(&self.module, &self.env_key, segments)
                    .unwrap_or(false);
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
        let mut original: Vec<CandidatePtr> = Vec::new();
        while let Some(candidate) = translation.peek() {
            original.push(candidate.clone());
            if !translation.next() {
                break;
            }
        }
        let blobs: Vec<String> = original.iter().map(encode_candidate_blob).collect();
        let output = match self.runtime.lock() {
            Ok(runtime) => {
                runtime.run_filter_blobs_keyed(&self.module, &self.env_key, &blobs, input_text)
            }
            Err(_) => return Box::new(fifo_from(original)),
        };
        match output {
            Ok(candidates) => Box::new(fifo_from(candidates)),
            Err(error) => {
                if let Ok(runtime) = self.runtime.lock() {
                    eprintln!(
                        "LuaTranslation::Next error(2): {}",
                        runtime.error_text(&error)
                    );
                }
                // LuaFilter 出错时保留原 translation，不能把候选清空。
                Box::new(fifo_from(original))
            }
        }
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
            Ok(runtime) => {
                match runtime.filter_begin_keyed(&self.module, &self.env_key, input_text) {
                    Ok(id) => id,
                    Err(error) => {
                        eprintln!(
                            "LuaTranslation::Next error(2): {}",
                            runtime.error_text(&error)
                        );
                        return source;
                    }
                }
            }
            Err(_) => return source,
        };
        let mut result = LuaFilterTranslation {
            runtime: self.runtime.clone(),
            module: self.module.clone(),
            env_key: self.env_key.clone(),
            input_text: input_text.to_string(),
            id,
            source: Some(source),
            buffer: VecDeque::new(),
            finished: false,
            error_logged: false,
            stalled_inputs: 0,
            eager_batch: 1,
        };
        // C++ `LuaFilter::Apply` 返回 `New<LuaTranslation>`，其构造先 `Next()`
        // 预取首个候选；后续候选仍按菜单需求逐次推进。
        result.fill(1);
        Box::new(result)
    }
}

/// 把 Lua 过滤协程包装成候选流。
struct LuaFilterTranslation {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
    env_key: String,
    /// 组装时的整串输入：协程被 clear 清掉后据此重挂。
    input_text: String,
    id: i64,
    source: Option<Box<dyn Translation>>,
    buffer: VecDeque<CandidatePtr>,
    finished: bool,
    error_logged: bool,
    /// 连续“只吃输入不出候选”的数量：过滤器在全量收集（如排序/整表改写）
    /// 时据此增大向上游批量拉取的尺寸，避免每个候选一次 Lua 往返。
    stalled_inputs: usize,
    eager_batch: usize,
}

impl LuaFilterTranslation {
    fn pull_source(&mut self, max: usize) -> (Vec<CandidatePtr>, bool) {
        let mut chunk = Vec::new();
        if let Some(source) = self.source.as_mut() {
            // 批量向上游要：上游也是惰性过滤器时，这一次请求只跨一次解释器。
            source.pull(&mut chunk, max.min(4096));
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
                && let Ok(id) =
                    runtime.filter_begin_keyed(&self.module, &self.env_key, &self.input_text)
            {
                self.id = id;
            }
            // 先不带输入推进：脚本不消费上游时不能提前拉取源流。
            let mut step = match self.runtime.lock() {
                Ok(runtime) => runtime.filter_step(self.id, need, &[], false),
                Err(_) => {
                    self.finished = true;
                    break;
                }
            };
            let mut inputs = 0usize;
            let mut eof = false;
            let mut partial = Vec::new();
            if step.needs_input && step.error.is_none() && !step.done {
                // `FILTER_NEED_INPUT` 之前脚本可能已经 yield 了若干候选，不能丢。
                partial = std::mem::take(&mut step.output);
                let remaining = need.saturating_sub(partial.len()).max(1);
                let batch = remaining.max(self.eager_batch);
                let (chunk, source_eof) = self.pull_source(batch);
                inputs = chunk.len();
                eof = source_eof;
                step = match self.runtime.lock() {
                    Ok(runtime) => runtime.filter_step(self.id, remaining, &chunk, eof),
                    Err(_) => {
                        self.finished = true;
                        break;
                    }
                };
                if inputs > 0 && step.output.is_empty() && !step.done {
                    self.stalled_inputs = self.stalled_inputs.saturating_add(inputs);
                    if self.stalled_inputs >= 4 {
                        self.eager_batch = (self.eager_batch.saturating_mul(8)).min(4096);
                    }
                } else if !step.output.is_empty() || inputs == 0 {
                    self.eager_batch = 1;
                    self.stalled_inputs = 0;
                }
            }
            let out = partial.len() + step.output.len();
            for candidate in partial {
                self.buffer.push_back(candidate);
            }
            for candidate in step.output {
                self.buffer.push_back(candidate);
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
                    eprintln!("LuaTranslation::Next error(2): {error}");
                    self.error_logged = true;
                }
                self.finished = true;
                break;
            }
            if step.done {
                self.finished = true;
                break;
            }
            if out == 0 && !step.needs_input && inputs == 0 {
                // 没有进展且不等待上游时避免空转。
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
            runtime.gc_tick();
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

impl Drop for LuaFilter {
    fn drop(&mut self) {
        if let Ok(runtime) = self.runtime.lock()
            && let Some(error) = runtime.fini_component_keyed(&self.module, &self.env_key)
        {
            eprintln!(
                "LuaFilter::~LuaFilter of {} error(2): {error}",
                self.module.trim_start_matches('*')
            );
        }
    }
}

impl Filter for LuaFilter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        self.apply_lazy_with_segments(translation, "", &[])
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
            runtime.sync_context(context);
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
                        .tags_match_engine_segments_keyed(
                            &self.module,
                            &self.env_key,
                            std::slice::from_ref(segment),
                        )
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
