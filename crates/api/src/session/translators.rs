//! W1.7：引擎组件链适配翻译器。
//!
//! 方案列表、开关、日期快捷码、纠错都作为 `engine/translators` 下声明的
//! Translator 组件；此前由 `Session::set_input` 手工拼装，现迁到引擎链，
//! 这里只是薄适配壳。

use std::sync::{Arc, Mutex};

use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::context::Context;
use engine::segmentation::Segmentation;
use engine::translation::{FifoTranslation, Translation};
use engine::translator::Translator;

use crate::*;

/// 输入为空时列出方案列表，当前方案带 `✓`。
pub struct SchemaListTranslator {
    schema_list: Vec<(String, String)>,
    current: Arc<Mutex<String>>,
}

impl SchemaListTranslator {
    pub fn new(schema_list: Vec<(String, String)>, current: Arc<Mutex<String>>) -> Self {
        Self {
            schema_list,
            current,
        }
    }
}

impl Translator for SchemaListTranslator {
    fn translate(
        &mut self,
        _input: &str,
        _segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        None
    }

    fn translate_in(
        &mut self,
        input: &str,
        _segmentation: &Segmentation,
        _context: &Context,
    ) -> Option<Box<dyn Translation>> {
        if !input.is_empty() || self.schema_list.is_empty() {
            return None;
        }
        let current = self.current.lock().map(|id| id.clone()).unwrap_or_default();
        let mut translation = FifoTranslation::new();
        for (id, name) in &self.schema_list {
            translation.append(std::sync::Arc::new(
                SimpleCandidate::new("schema", 0, 0, name.clone())
                    .with_code(id.clone())
                    .with_comment(if *id == current { "✓" } else { "" }),
            ));
        }
        if translation.size() == 0 {
            None
        } else {
            Some(Box::new(translation))
        }
    }
}

/// 按 `switches[]` 配置的当前选项值生成切换候选。
pub struct SwitchTranslator {
    config: config::Config,
}

impl SwitchTranslator {
    pub fn new(config: config::Config) -> Self {
        Self { config }
    }
}

impl Translator for SwitchTranslator {
    fn translate(
        &mut self,
        _input: &str,
        _segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        None
    }

    fn translate_in(
        &mut self,
        _input: &str,
        _segmentation: &Segmentation,
        context: &Context,
    ) -> Option<Box<dyn Translation>> {
        let list = self.config.get_list("switches")?;
        let mut translation = FifoTranslation::new();
        for item in list.iter() {
            let Some(map) = item.as_map() else {
                continue;
            };
            let Some(name) = map.get_value("name").map(|value| value.to_string_value()) else {
                let options = map.get("options").and_then(config::ConfigItem::as_list);
                if let Some(options) = options {
                    for option in options.iter() {
                        let Some(option) = option.as_value().map(|value| value.to_string_value())
                        else {
                            continue;
                        };
                        let enabled = context.get_option(&option);
                        translation.append(std::sync::Arc::new(
                            SimpleCandidate::new("switch", 0, 0, option.clone())
                                .with_code(option)
                                .with_comment(if enabled { "✓" } else { "" }),
                        ));
                    }
                }
                continue;
            };
            let states = map
                .get("states")
                .and_then(config::ConfigItem::as_list)
                .map(|states| {
                    states
                        .iter()
                        .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let current = context.get_option(&name);
            let index = usize::from(current).min(states.len().saturating_sub(1));
            let text = states.get(index).cloned().unwrap_or_else(|| name.clone());
            let next = states.get(1 - index).cloned().unwrap_or_default();
            translation.append(std::sync::Arc::new(
                SimpleCandidate::new("switch", 0, 0, text)
                    .with_code(name)
                    .with_comment(if next.is_empty() {
                        String::new()
                    } else {
                        format!("→ {next}")
                    }),
            ));
        }
        if translation.size() == 0 {
            None
        } else {
            Some(Box::new(translation))
        }
    }
}

/// 日期快捷码候选。
pub struct T9DateTranslator {
    config: plugin_t9::date_translator::DateTranslatorConfig,
}

impl T9DateTranslator {
    pub fn new(config: plugin_t9::date_translator::DateTranslatorConfig) -> Self {
        Self { config }
    }
}

/// 按 `t9/date_translator/idx` 控制插入位置（参考 `T9DateTranslation::Compare`）。
struct T9DateTranslation {
    inner: FifoTranslation,
    idx: usize,
}

impl T9DateTranslation {
    fn new(idx: usize) -> Self {
        Self {
            inner: FifoTranslation::new(),
            idx,
        }
    }

    fn append(&mut self, candidate: CandidatePtr) {
        self.inner.append(candidate);
    }
}

impl Translation for T9DateTranslation {
    fn next(&mut self) -> bool {
        self.inner.next()
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        self.inner.peek()
    }

    fn exhausted(&self) -> bool {
        self.inner.exhausted()
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.inner.set_exhausted(exhausted);
    }

    fn compare(&mut self, _other: Option<&mut dyn Translation>, previous: &[CandidatePtr]) -> i32 {
        if self.exhausted() {
            return 1;
        }
        if previous.len() < self.idx.saturating_sub(1) {
            return 1;
        }
        -1
    }
}

impl Translator for T9DateTranslator {
    fn translate(
        &mut self,
        input: &str,
        _segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        let candidates = plugin_t9::date_translator::query_now(&self.config, input)?;
        let mut translation = T9DateTranslation::new(self.config.idx);
        for candidate in candidates {
            translation.append(std::sync::Arc::new(
                SimpleCandidate::new(candidate.kind, 0, input.len(), candidate.text)
                    .with_preedit(candidate.preedit),
            ));
        }
        if translation.inner.size() == 0 {
            None
        } else {
            Some(Box::new(translation))
        }
    }
}

/// 适配壳：纠错本体由 Session 持有（宿主侧供 taps 与通道参数），引擎链
/// 实例经 `Arc<Mutex<..>>` 借用翻译。
pub struct CorrectionAdapter {
    inner: Arc<Mutex<CorrectionTranslator>>,
}

impl CorrectionAdapter {
    pub fn new(inner: Arc<Mutex<CorrectionTranslator>>) -> Self {
        Self { inner }
    }
}

impl Translator for CorrectionAdapter {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        let Ok(mut correction) = self.inner.lock() else {
            return None;
        };
        correction.translate(input, segmentation)
    }
}

/// 引擎组件链只传段文本与完整 segmentation，按文本反查当前段（整串兜底
/// 路径无命中段，调用方用整串）。
fn current_segment<'a>(
    input: &str,
    segmentation: &'a Segmentation,
) -> Option<&'a engine::segmentation::Segment> {
    if segmentation.is_empty() || input.len() != segmentation.input().len() {
        return None;
    }
    segmentation
        .segments()
        .iter()
        .find(|segment| input.get(segment.start..segment.end) == Some(input))
}

/// 段文本原样作 `raw` 候选、quality -100（最低
/// 优先）。`EchoTranslation` 的 UniqueTranslation 语义（有其他候选即压制）
/// 由 Session 分类侧处理。
pub struct EchoAdapter;

impl Translator for EchoAdapter {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        if input.is_empty() {
            return None;
        }
        let (start, end) = current_segment(input, segmentation)
            .map_or((0, input.chars().count()), |segment| {
                (segment.start, segment.end)
            });
        let mut translation = FifoTranslation::new();
        translation.append(std::sync::Arc::new(
            SimpleCandidate::new("raw", start, end, input.to_string()).with_quality(-100.0),
        ));
        Some(Box::new(translation))
    }
}

/// 段 tag 门控 + `history/input` 输入匹配，
/// 提交历史倒序回填（跳过 `thru`），至 `history/size` 上限。
pub struct HistoryAdapter {
    config: HistoryTranslatorConfig,
}

impl HistoryAdapter {
    pub fn new(config: HistoryTranslatorConfig) -> Self {
        Self { config }
    }
}

impl Translator for HistoryAdapter {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        self.translate_in(input, segmentation, &Context::default())
    }

    fn translate_in(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
        context: &Context,
    ) -> Option<Box<dyn Translation>> {
        let segment = current_segment(input, segmentation);
        if segment.is_some_and(|segment| !segment.has_tag(&self.config.tag)) {
            return None;
        }
        if self.config.input.is_empty() || self.config.input != input {
            return None;
        }
        let history = context.commit_history();
        if history.is_empty() {
            return None;
        }
        let (start, end) = segment.map_or((0, input.chars().count()), |segment| {
            (segment.start, segment.end)
        });
        let mut translation = FifoTranslation::new();
        for record in history.iter().rev() {
            if record.commit_type == "thru" {
                continue;
            }
            translation.append(std::sync::Arc::new(
                SimpleCandidate::new(&record.commit_type, start, end, record.text.clone())
                    .with_quality(self.config.quality),
            ));
            if translation.size() >= self.config.size {
                break;
            }
        }
        if translation.size() == 0 {
            None
        } else {
            Some(Box::new(translation))
        }
    }
}
