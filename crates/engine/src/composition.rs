//! 组合/预编辑。

use std::ops::{Deref, DerefMut};

use crate::segmentation::{SegmentStatus, Segmentation};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preedit {
    pub text: String,
    pub caret_pos: usize,
    pub sel_start: usize,
    pub sel_end: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CandidatePreview {
    pub text_before_selection: String,
    pub selected_text: String,
    pub text_after_selection: String,
}

#[derive(Default)]
pub struct Composition {
    segmentation: Segmentation,
}

impl Deref for Composition {
    type Target = Segmentation;

    fn deref(&self) -> &Self::Target {
        &self.segmentation
    }
}

impl DerefMut for Composition {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.segmentation
    }
}

impl Composition {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_finished_composition(&self) -> bool {
        if self.is_empty() {
            return false;
        }
        let mut k = self.len() - 1;
        if k > 0 && self.segments()[k].start == self.segments()[k].end {
            k -= 1;
        }
        self.segments()[k].status >= SegmentStatus::Selected
    }

    pub fn get_preedit(&self, full_input: &str, caret_pos: usize, caret: &str) -> Preedit {
        const NPOS: usize = usize::MAX;
        let mut preedit = Preedit {
            caret_pos: NPOS,
            ..Preedit::default()
        };
        let input = self.input();
        let mut start;
        let mut end = 0usize;

        for i in 0..self.len() {
            start = end;
            if caret_pos == start {
                preedit.caret_pos = preedit.text.len();
            }
            let candidate = self.segments()[i].get_selected_candidate();
            if i + 1 < self.len() {
                if let Some(candidate) = candidate {
                    end = candidate.end();
                    preedit.text.push_str(candidate.text());
                } else {
                    end = self.segments()[i].end;
                    if !self.segments()[i].has_tag("phony") {
                        preedit.text.push_str(slice(input, start, end));
                    }
                }
            } else {
                preedit.sel_start = preedit.text.len();
                preedit.sel_end = NPOS;
                if let Some(candidate) = candidate {
                    let candidate_preedit = candidate.preedit();
                    if !candidate_preedit.is_empty() {
                        end = candidate.end();
                        if let Some(tab) = candidate_preedit.find('\t') {
                            preedit.text.push_str(&candidate_preedit[..tab]);
                            if caret_pos == end && end == full_input.len() {
                                preedit.sel_end = preedit.sel_start + tab;
                                preedit.caret_pos = preedit.sel_end;
                                preedit.text.push_str(&candidate_preedit[tab + 1..]);
                            }
                        } else {
                            preedit.text.push_str(&candidate_preedit);
                        }
                    } else {
                        end = self.segments()[i].end;
                        preedit.text.push_str(slice(input, start, end));
                    }
                } else {
                    end = self.segments()[i].end;
                    preedit.text.push_str(slice(input, start, end));
                }
                if preedit.sel_end == NPOS {
                    preedit.sel_end = preedit.text.len();
                }
            }
        }

        if end < input.len() {
            preedit.text.push_str(slice(input, end, input.len()));
            end = input.len();
        }
        if preedit.caret_pos == NPOS {
            preedit.caret_pos = preedit.text.len();
        }
        if end < full_input.len() {
            preedit
                .text
                .push_str(slice(full_input, end, full_input.len()));
        }

        let prompt = format!("{caret}{}", self.get_prompt());
        if !prompt.is_empty() {
            preedit.text.insert_str(preedit.caret_pos, &prompt);
            if preedit.caret_pos < preedit.sel_start {
                preedit.sel_start += prompt.len();
            }
            if preedit.caret_pos < preedit.sel_end {
                preedit.sel_end += prompt.len();
            }
        }
        preedit
    }

    pub fn get_prompt(&self) -> String {
        self.segments()
            .last()
            .map_or_else(String::new, |s| s.prompt.clone())
    }

    pub fn get_commit_text(&self) -> String {
        commit_text(&self.segmentation)
    }

    pub fn get_script_text(&self, keep_selection: bool) -> String {
        script_text(&self.segmentation, keep_selection)
    }

    pub fn get_debug_text(&self) -> String {
        let mut result = String::new();
        for (i, segment) in self.segments().iter().enumerate() {
            if i > 0 {
                result.push('|');
            }
            if !segment.tags.is_empty() {
                result.push('{');
                result.push_str(&segment.tags.iter().cloned().collect::<Vec<_>>().join(","));
                result.push('}');
            }
            result.push_str(slice(self.input(), segment.start, segment.end));
            if let Some(candidate) = segment.get_selected_candidate() {
                result.push_str("=>");
                result.push_str(candidate.text());
            }
        }
        result
    }

    pub fn get_candidate_preview(&self, full_input: &str) -> CandidatePreview {
        let source = if full_input.is_empty() {
            self.input()
        } else {
            full_input
        };
        let mut preview = CandidatePreview::default();
        if self.is_empty() {
            preview.selected_text = source.to_string();
            return preview;
        }
        let mut active = self.len() - 1;
        while active > 0 && self.segments()[active].start >= self.segments()[active].end {
            active -= 1;
        }
        let mut before = String::new();
        for segment in &self.segments()[..active] {
            if let Some(candidate) = segment.get_selected_candidate() {
                before.push_str(candidate.text());
            } else {
                before.push_str(slice(self.input(), segment.start, segment.end));
            }
        }
        preview.text_before_selection = before;

        let current = &self.segments()[active];
        let mut candidate_end_pos = current.end;
        let mut segment_text = String::new();
        if let Some(candidate) = current.get_selected_candidate()
            && !candidate.text().is_empty()
        {
            segment_text.push_str(candidate.text());
            candidate_end_pos = candidate.end();
        }
        if segment_text.is_empty() {
            segment_text.push_str(slice(self.input(), current.start, current.end));
        }
        preview.selected_text = segment_text;
        if source.len() > candidate_end_pos {
            preview.text_after_selection =
                slice(source, candidate_end_pos, source.len()).to_string();
        }
        preview
    }
}

pub fn script_text(segmentation: &Segmentation, keep_selection: bool) -> String {
    let mut result = String::new();
    let mut end = 0usize;
    for segment in segmentation.segments() {
        let candidate = segment.get_selected_candidate();
        let start = end;
        end = candidate.as_ref().map_or(segment.end, |c| c.end());
        if keep_selection
            && let Some(candidate) = &candidate
            && !candidate.text().is_empty()
            && segment.status >= SegmentStatus::Selected
        {
            result.push_str(candidate.text());
        } else if let Some(candidate) = &candidate
            && !candidate.preedit().is_empty()
        {
            result.push_str(&candidate.preedit().replace('\t', ""));
        } else if !segment.has_tag("phony") {
            result.push_str(slice(segmentation.input(), start, end));
        }
    }
    if segmentation.input().len() > end {
        result.push_str(slice(segmentation.input(), end, segmentation.input().len()));
    }
    result
}

/// 组合的提交文本。
pub fn commit_text(segmentation: &Segmentation) -> String {
    let mut result = String::new();
    let mut end = 0usize;
    for segment in segmentation.segments() {
        if let Some(candidate) = segment.get_selected_candidate() {
            end = candidate.end();
            result.push_str(candidate.text());
        } else {
            end = segment.end;
            if !segment.has_tag("phony") {
                result.push_str(slice(segmentation.input(), segment.start, segment.end));
            }
        }
    }
    if segmentation.input().len() > end {
        result.push_str(slice(segmentation.input(), end, segmentation.input().len()));
    }
    result
}

/// 按字节切片；非法边界返回空串。
fn slice(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end).unwrap_or("")
}

/// C++ `ShapeFormatter::Format`：全角形态转换（空格→U+3000、可打印 ASCII→
/// 全角对应字符，其余原样）。调用方按 `full_shape` 选项决定是否应用。
pub fn format_full_shape(text: &str) -> String {
    let bytes = text.as_bytes();
    if bytes.iter().all(|&byte| !(0x20..=0x7e).contains(&byte)) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == ' ' {
            out.push('\u{3000}');
        } else if ('!'..='~').contains(&ch) {
            let wide = 0xFF01 + (ch as u32 - 0x21);
            out.push(char::from_u32(wide).unwrap_or(ch));
        } else {
            out.push(ch);
        }
    }
    out
}
