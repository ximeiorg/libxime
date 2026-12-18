//! 分词段与分词结果。

use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::candidate::{CandidatePtr, phrase_spans};
use crate::menu::Menu;
use crate::spans::Spans;

/// 段状态，顺序保持一致。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum SegmentStatus {
    #[default]
    Void = 0,
    Guess = 1,
    Selected = 2,
    Confirmed = 3,
}

/// 一个输入段。
pub struct Segment {
    pub status: SegmentStatus,
    pub start: usize,
    pub end: usize,
    pub length: usize,
    pub tags: BTreeSet<String>,
    pub menu: Option<RefCell<Menu>>,
    pub selected_index: usize,
    pub prompt: String,
    /// 段的音节切分点（同 lua `SegmentReg::spans`：选中候选的 Phrase spans
    /// 加上段起止）。选择/高亮变化时用 [`Segment::refresh_spans`] 刷新。
    pub spans: Spans,
}

impl Default for Segment {
    fn default() -> Self {
        Self {
            status: SegmentStatus::Void,
            start: 0,
            end: 0,
            length: 0,
            tags: BTreeSet::new(),
            menu: None,
            selected_index: 0,
            prompt: String::new(),
            spans: Spans::new(),
        }
    }
}

impl Segment {
    pub fn new(start: usize, end: usize) -> Self {
        Self {
            start,
            end,
            length: end.saturating_sub(start),
            ..Self::default()
        }
    }

    pub fn clear(&mut self) {
        self.status = SegmentStatus::Void;
        self.tags.clear();
        self.menu = None;
        self.selected_index = 0;
        self.prompt.clear();
        self.spans.clear();
    }

    /// 依据当前选中候选重算段的音节 spans（同 lua `SegmentReg::spans`：
    /// 真实 Phrase/Sentence 候选取自身 spans，再并入段起止边界）。
    pub fn refresh_spans(&mut self) {
        let mut spans = Spans::new();
        if let Some(candidate) = self.get_selected_candidate()
            && let Some(candidate_spans) = phrase_spans(Some(&candidate))
        {
            spans.add_spans(&candidate_spans);
        }
        spans.add_span(self.start, self.end);
        self.spans = spans;
    }

    /// 段的有效音节 spans：有真实 Phrase 候选时取候选 spans，否则回落到
    /// 缓存的 `spans` 字段，再并入段起止边界。
    pub fn effective_spans(&self) -> Spans {
        let mut spans = Spans::new();
        if let Some(candidate) = self.get_selected_candidate()
            && let Some(candidate_spans) = phrase_spans(Some(&candidate))
        {
            spans.add_spans(&candidate_spans);
        }
        if spans.is_empty() {
            spans.add_spans(&self.spans);
        }
        spans.add_span(self.start, self.end);
        spans
    }

    /// 选中候选只匹配了段的一部分时，把段截断并打上 `partial`。
    pub fn close(&mut self) {
        if let Some(candidate) = self.get_selected_candidate()
            && candidate.end() < self.end
        {
            self.end = candidate.end();
            self.tags.insert("partial".to_string());
        }
    }

    /// 光标回到段尾时恢复候选与选择；否则清空状态。
    pub fn reopen(&mut self, caret_pos: usize) -> bool {
        if self.status < SegmentStatus::Selected {
            return false;
        }
        let original_end_pos = self.start + self.length;
        if original_end_pos == caret_pos {
            if self.end < original_end_pos {
                self.end = original_end_pos;
                self.tags.remove("partial");
            }
            self.status = SegmentStatus::Guess;
        } else {
            self.status = SegmentStatus::Void;
        }
        true
    }

    pub fn has_tag(&self, tag: &str) -> bool {
        self.tags.contains(tag)
    }

    pub fn has_any_tag_in(&self, tags: &[&str]) -> bool {
        tags.iter().any(|tag| self.has_tag(tag))
    }

    pub fn get_candidate_at(&self, index: usize) -> Option<CandidatePtr> {
        self.menu
            .as_ref()
            .and_then(|menu| menu.borrow_mut().get_candidate_at(index))
    }

    pub fn get_selected_candidate(&self) -> Option<CandidatePtr> {
        self.get_candidate_at(self.selected_index)
    }
}

/// 分词结果。
#[derive(Default)]
pub struct Segmentation {
    segments: Vec<Segment>,
    input: String,
}

impl Segmentation {
    /// C++ `Composition::GetTextBefore`：取 `pos` 之前最近一个已选候选的文本。
    pub fn get_text_before(&self, pos: usize) -> String {
        for segment in self.segments().iter().rev() {
            if segment.end <= pos
                && let Some(candidate) = segment.get_selected_candidate()
            {
                return candidate.text().to_string();
            }
        }
        String::new()
    }
    pub fn new() -> Self {
        Self::default()
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    pub fn segments_mut(&mut self) -> &mut Vec<Segment> {
        &mut self.segments
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn len(&self) -> usize {
        self.segments.len()
    }

    pub fn size(&self) -> usize {
        self.len()
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// 保留与新输入相同前缀的已确认段，其余丢弃。
    pub fn reset(&mut self, new_input: &str) {
        let old = self.input.as_bytes();
        let new = new_input.as_bytes();
        let mut diff_pos = 0;
        while diff_pos < old.len() && diff_pos < new.len() && old[diff_pos] == new[diff_pos] {
            diff_pos += 1;
        }
        let mut disposed = 0;
        while self
            .segments
            .last()
            .is_some_and(|segment| segment.end > diff_pos)
        {
            self.segments.pop();
            disposed += 1;
        }
        if disposed > 0 {
            self.forward();
        }
        self.input = new_input.to_string();
    }

    pub fn reset_count(&mut self, num_segments: usize) {
        if num_segments < self.segments.len() {
            self.segments.truncate(num_segments);
        }
    }

    pub fn add_segment(&mut self, segment: Segment) -> bool {
        let start = self.get_current_start_position();
        if segment.start != start {
            return false;
        }
        if self.segments.is_empty() {
            self.segments.push(segment);
            return true;
        }
        let last = self.segments.last_mut().expect("non-empty");
        if last.end > segment.end {
            // keep longer
        } else if last.end < segment.end {
            *last = segment;
        } else {
            last.tags.extend(segment.tags);
        }
        true
    }

    /// 结束一轮，追加一个空的尾段。
    pub fn forward(&mut self) -> bool {
        let Some(last) = self.segments.last() else {
            return false;
        };
        if last.start == last.end {
            return false;
        }
        let end = last.end;
        self.segments.push(Segment::new(end, end));
        true
    }

    pub fn trim(&mut self) -> bool {
        if self
            .segments
            .last()
            .is_some_and(|segment| segment.start == segment.end)
        {
            self.segments.pop();
            return true;
        }
        false
    }

    pub fn has_finished_segmentation(&self) -> bool {
        self.segments.last().map_or(0, |s| s.end) >= self.input.len()
    }

    pub fn back(&self) -> Option<&Segment> {
        self.segments.last()
    }

    pub fn back_mut(&mut self) -> Option<&mut Segment> {
        self.segments.last_mut()
    }

    pub fn pop_back(&mut self) -> Option<Segment> {
        self.segments.pop()
    }

    pub fn get_current_start_position(&self) -> usize {
        self.segments.last().map_or(0, |s| s.start)
    }

    pub fn get_current_end_position(&self) -> usize {
        self.segments.last().map_or(0, |s| s.end)
    }

    pub fn get_current_segment_length(&self) -> usize {
        self.segments
            .last()
            .map_or(0, |s| s.end.saturating_sub(s.start))
    }

    pub fn get_confirmed_position(&self) -> usize {
        self.segments
            .iter()
            .filter(|s| s.status >= SegmentStatus::Selected)
            .map(|s| s.end)
            .max()
            .unwrap_or(0)
    }
}
