//! T9 段模型回退（起步），对应 `librime-t9/src/t9_undo_model.{h,cc}`。
//!
//! 当前覆盖数字/左选/右选/派生 buffer 与基础 Backspace；完整场景栈仍在移植。

use crate::buffer::{SyllableOption, T9Buffer};

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum SegmentPhase {
    #[default]
    Unassigned,
    Selected,
    Committed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct T9Segment {
    pub option: SyllableOption,
    pub digits: String,
    pub phase: SegmentPhase,
    pub has_lc: bool,
    pub has_rc: bool,
}

impl T9Segment {
    pub fn is_active(&self) -> bool {
        self.phase != SegmentPhase::Unassigned || !self.digits.is_empty()
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum OpKind {
    Lc,
    Rc,
    TailConsume,
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct T9SegmentOp {
    pub kind: OpKind,
    pub segment_index: i32,
    pub commit_indices: Vec<i32>,
    pub rc_digit_seq_len: i32,
    pub tail_consumed: i32,
    pub prev_tail: String,
    pub linked_rc: bool,
    pub released_seg: i32,
    pub released_count: i32,
    pub pos: i32,
}

impl T9SegmentOp {
    fn lc(index: usize) -> Self {
        Self {
            kind: OpKind::Lc,
            segment_index: index as i32,
            commit_indices: Vec::new(),
            rc_digit_seq_len: -1,
            tail_consumed: 0,
            prev_tail: String::new(),
            linked_rc: false,
            released_seg: -1,
            released_count: 0,
            pos: -1,
        }
    }
    fn rc(indices: Vec<i32>) -> Self {
        Self {
            kind: OpKind::Rc,
            segment_index: -1,
            commit_indices: indices,
            rc_digit_seq_len: -1,
            tail_consumed: 0,
            prev_tail: String::new(),
            linked_rc: false,
            released_seg: -1,
            released_count: 0,
            pos: -1,
        }
    }
    fn tail(n: i32, prev: String) -> Self {
        Self {
            kind: OpKind::TailConsume,
            segment_index: -1,
            commit_indices: Vec::new(),
            rc_digit_seq_len: -1,
            tail_consumed: n,
            prev_tail: prev,
            linked_rc: false,
            released_seg: -1,
            released_count: 0,
            pos: -1,
        }
    }
    fn separator(pos: i32) -> Self {
        Self {
            kind: OpKind::Separator,
            segment_index: -1,
            commit_indices: Vec::new(),
            rc_digit_seq_len: -1,
            tail_consumed: 0,
            prev_tail: String::new(),
            linked_rc: false,
            released_seg: -1,
            released_count: 0,
            pos,
        }
    }
}

#[derive(Default, Clone)]
pub struct T9UndoModel {
    segments: Vec<T9Segment>,
    tail_digits: String,
    total_digits_entered: i32,
    ops: Vec<T9SegmentOp>,
    separator_positions: Vec<i32>,
    commit_captures: Vec<(String, Vec<i32>)>,
    undone_commit_count: i32,
    last_backspace_undid_commit: bool,
    delete_mode: bool,
}

impl T9UndoModel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn segments(&self) -> &[T9Segment] {
        &self.segments
    }

    pub fn tail_digits(&self) -> &str {
        &self.tail_digits
    }

    pub fn total_digits_entered(&self) -> i32 {
        self.total_digits_entered
    }

    pub fn separator_positions(&self) -> &[i32] {
        &self.separator_positions
    }

    pub fn digit_pressed(&mut self, digit: char) {
        self.tail_digits.push(digit);
        self.total_digits_entered += 1;
        self.delete_mode = false;
    }

    pub fn left_choice(&mut self, option: SyllableOption) {
        self.delete_mode = false;
        let count = (option.digit_length.max(0) as usize).min(self.tail_digits.len());
        let digits = self.tail_digits.drain(..count).collect::<String>();
        self.segments.push(T9Segment {
            option,
            digits,
            phase: SegmentPhase::Selected,
            has_lc: true,
            has_rc: false,
        });
        self.ops.push(T9SegmentOp::lc(self.segments.len() - 1));
    }

    pub fn right_commit(&mut self, segment_index: usize) {
        self.right_commit_multi(&[segment_index as i32]);
    }

    pub fn right_commit_multi(&mut self, indices: &[i32]) {
        for &index in indices {
            if let Some(segment) = self.segments.get_mut(index as usize) {
                segment.phase = SegmentPhase::Committed;
                segment.has_rc = true;
            }
        }
        let mut op = T9SegmentOp::rc(indices.to_vec());
        op.rc_digit_seq_len = self.to_buffer().digit_sequence.len() as i32;
        self.ops.push(op);
    }

    pub fn consume_tail(&mut self, n: i32, linked_rc: bool) {
        if n <= 0 || n as usize > self.tail_digits.len() {
            return;
        }
        let mut op = T9SegmentOp::tail(n, self.tail_digits.clone());
        op.linked_rc = linked_rc;
        self.tail_digits.drain(..n as usize);
        self.ops.push(op);
    }

    pub fn separator_pressed(&mut self, pos: i32) {
        self.separator_positions.push(pos);
        self.ops.push(T9SegmentOp::separator(pos));
    }

    fn find_segment_index(&self, option: &SyllableOption, skip: usize) -> Option<usize> {
        self.segments
            .iter()
            .enumerate()
            .filter(|(_, segment)| {
                segment.option.pinyin == option.pinyin
                    && segment.option.digit_length == option.digit_length
            })
            .filter(|(_, segment)| segment.phase == SegmentPhase::Selected)
            .map(|(index, _)| index)
            .nth(skip)
    }

    pub fn sync_right_commit(&mut self, prev_buf: &T9Buffer, new_buf: &T9Buffer) {
        let mut matched = vec![false; new_buf.selections.len()];
        let mut indices = Vec::new();
        for selection in &prev_buf.selections {
            let mut found = false;
            for (index, candidate) in new_buf.selections.iter().enumerate() {
                if !matched[index]
                    && candidate.pinyin == selection.pinyin
                    && candidate.digit_length == selection.digit_length
                {
                    matched[index] = true;
                    found = true;
                    break;
                }
            }
            if !found {
                let skip = indices
                    .iter()
                    .filter(|&&index: &&i32| {
                        self.segments.get(index as usize).is_some_and(|segment| {
                            segment.option.pinyin == selection.pinyin
                                && segment.option.digit_length == selection.digit_length
                        })
                    })
                    .count();
                if let Some(index) = self.find_segment_index(selection, skip) {
                    indices.push(index as i32);
                }
            }
        }
        let old_unassigned = prev_buf.unassigned().len();
        let new_unassigned = new_buf.unassigned().len();
        if !indices.is_empty() {
            self.right_commit_multi(&indices);
        }
        let released = new_unassigned.saturating_sub(old_unassigned);
        if released > 0 && !indices.is_empty() {
            // 简化：从最后一个提交段截短，数字回到 tail。
            let index = *indices.last().expect("last");
            if let Some(segment) = self.segments.get_mut(index as usize) {
                let cut = released.min(segment.digits.len());
                let released_digits = segment.digits.split_off(segment.digits.len() - cut);
                self.tail_digits = format!("{released_digits}{}", self.tail_digits);
                if let Some(op) = self.ops.last_mut() {
                    op.released_seg = index;
                    op.released_count = released as i32;
                }
            }
        }
        let consumed = old_unassigned.saturating_sub(new_unassigned);
        if consumed > 0 {
            self.consume_tail(consumed as i32, !indices.is_empty());
            if let Some(op) = self.ops.last_mut() {
                op.linked_rc = !indices.is_empty();
            }
        }
    }

    pub fn replace_last_selection(&mut self, option: SyllableOption) {
        for segment in self.segments.iter_mut().rev() {
            if segment.phase == SegmentPhase::Selected {
                segment.option = option;
                return;
            }
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn push_commit_capture(&mut self, text: &str, code: Vec<i32>) {
        self.commit_captures.push((text.to_string(), code));
    }

    pub fn commit_captures(&self) -> &[(String, Vec<i32>)] {
        &self.commit_captures
    }

    pub fn pop_last_commit_capture(&mut self) -> Option<(String, Vec<i32>)> {
        self.commit_captures.pop()
    }

    pub fn has_pending_commit(&self) -> bool {
        self.ops
            .iter()
            .any(|op| matches!(op.kind, OpKind::Rc | OpKind::TailConsume))
    }

    pub fn consume_undone_commit_count(&mut self) -> i32 {
        let value = self.undone_commit_count;
        self.undone_commit_count = 0;
        value
    }

    pub fn has_selected_segment(&self) -> bool {
        self.segments
            .iter()
            .any(|segment| segment.phase == SegmentPhase::Selected)
    }

    pub fn has_selectable_digits(&self) -> bool {
        !self.tail_digits.is_empty()
            || self.segments.iter().any(|segment| {
                segment.phase == SegmentPhase::Unassigned && !segment.digits.is_empty()
            })
    }

    pub fn is_empty(&self) -> bool {
        self.tail_digits.is_empty()
            && self.separator_positions.is_empty()
            && self.segments.iter().all(|segment| !segment.is_active())
    }

    pub fn to_buffer(&self) -> T9Buffer {
        let mut digits = String::new();
        let mut consumed = 0i32;
        let mut selections = Vec::new();
        for segment in &self.segments {
            digits.push_str(&segment.digits);
            match segment.phase {
                SegmentPhase::Selected => {
                    consumed += segment.digits.len() as i32;
                    selections.push(segment.option.clone());
                }
                SegmentPhase::Committed => {
                    consumed += segment.digits.len() as i32;
                }
                SegmentPhase::Unassigned => {}
            }
        }
        digits.push_str(&self.tail_digits);
        T9Buffer {
            digit_sequence: digits,
            selections,
            consumed_count: consumed,
            total_digits_entered: self.total_digits_entered,
            separator_positions: self.separator_positions.clone(),
        }
    }

    fn is_first_non_empty_segment(&self, index: usize) -> bool {
        self.segments[..index]
            .iter()
            .all(|segment| segment.digits.is_empty())
    }

    fn needs_defer(&self, op: &T9SegmentOp) -> bool {
        if self.ops.len() < 2 || !self.last_backspace_undid_commit {
            return false;
        }
        if !self.separator_positions.is_empty() {
            return false;
        }
        for (index, segment) in self.segments.iter().enumerate().rev() {
            if segment.phase == SegmentPhase::Selected && !segment.digits.is_empty() {
                if op.commit_indices.contains(&(index as i32)) {
                    return false;
                }
                return true;
            }
        }
        false
    }

    fn undo_op(&mut self, op: &T9SegmentOp) -> bool {
        match op.kind {
            OpKind::Lc => {
                if let Some(segment) = self.segments.get_mut(op.segment_index as usize) {
                    if segment.phase == SegmentPhase::Unassigned && !segment.has_lc {
                        return false;
                    }
                    segment.phase = SegmentPhase::Unassigned;
                    segment.has_lc = false;
                    return true;
                }
                false
            }
            OpKind::Rc => {
                let mut recovered = 0usize;
                if op.released_count > 0
                    && op.released_seg >= 0
                    && (op.released_seg as usize) < self.segments.len()
                {
                    for _ in 0..op.released_count {
                        let digit = if !self.tail_digits.is_empty() {
                            Some(self.tail_digits.remove(0))
                        } else {
                            self.segments
                                .iter_mut()
                                .skip(op.released_seg as usize + 1)
                                .find(|segment| !segment.digits.is_empty())
                                .map(|segment| segment.digits.remove(0))
                        };
                        let Some(digit) = digit else {
                            break;
                        };
                        self.segments[op.released_seg as usize].digits.push(digit);
                        recovered += 1;
                    }
                }
                let release_incomplete = op.released_count > 0
                    && op.released_seg >= 0
                    && (op.released_seg as usize) < self.segments.len()
                    && self.segments[op.released_seg as usize].digits.len()
                        != self.segments[op.released_seg as usize]
                            .option
                            .digit_length
                            .max(0) as usize;
                let _ = recovered;
                if release_incomplete
                    && let Some(position) = self.ops.iter().rposition(|candidate| {
                        candidate.kind == OpKind::Lc && candidate.segment_index == op.released_seg
                    })
                {
                    self.ops.remove(position);
                }
                let mut merge_first = op.commit_indices.len() == 1
                    && self.tail_digits.is_empty()
                    && self.is_first_non_empty_segment(op.commit_indices[0] as usize)
                    && self.segments[op.commit_indices[0] as usize]
                        .option
                        .digit_length
                        >= 2;
                if merge_first {
                    for (index, segment) in self.segments.iter().enumerate() {
                        if index as i32 != op.commit_indices[0] && segment.is_active() {
                            merge_first = false;
                            break;
                        }
                    }
                }
                for &index in &op.commit_indices {
                    if let Some(segment) = self.segments.get_mut(index as usize) {
                        if (release_incomplete && index == op.released_seg) || merge_first {
                            segment.phase = SegmentPhase::Unassigned;
                            segment.has_lc = false;
                            segment.has_rc = false;
                        } else {
                            segment.phase = SegmentPhase::Selected;
                            segment.has_rc = false;
                        }
                    }
                }
                self.undone_commit_count += 1;
                true
            }
            OpKind::TailConsume => {
                let count = (op.tail_consumed.max(0) as usize).min(op.prev_tail.len());
                self.tail_digits = format!("{}{}", &op.prev_tail[..count], self.tail_digits);
                self.undone_commit_count += 1;
                true
            }
            OpKind::Separator => {
                if let Some(position) = self.separator_positions.iter().position(|p| *p == op.pos) {
                    self.separator_positions.remove(position);
                    return true;
                }
                false
            }
        }
    }

    fn delete_last_active_element(&mut self) -> bool {
        if self.tail_digits.pop().is_some() {
            return true;
        }
        if !self.has_selected_segment() && self.separator_positions.pop().is_some() {
            return true;
        }
        for segment in self.segments.iter_mut().rev() {
            if segment.phase == SegmentPhase::Unassigned && segment.digits.pop().is_some() {
                return true;
            }
        }
        false
    }

    fn is_abbrev_mode(&self) -> bool {
        !self.separator_positions.is_empty()
            || (!self.segments.is_empty()
                && self
                    .segments
                    .iter()
                    .all(|segment| segment.option.digit_length <= 1))
    }

    fn has_unassigned_digits(&self) -> bool {
        !self.tail_digits.is_empty()
            || self.segments.iter().any(|segment| {
                segment.phase == SegmentPhase::Unassigned && !segment.digits.is_empty()
            })
    }

    fn try_undo_linked_commit(&mut self) -> bool {
        if self.ops.len() < 2 {
            return false;
        }
        let Some(top) = self.ops.last().cloned() else {
            return false;
        };
        if top.kind != OpKind::TailConsume || !top.linked_rc {
            return false;
        }
        let below = self.ops[self.ops.len() - 2].clone();
        if below.kind != OpKind::Rc {
            return false;
        }
        self.ops.pop();
        let mut residual = String::new();
        for segment in self.segments.iter_mut() {
            if segment.phase == SegmentPhase::Unassigned && !segment.digits.is_empty() {
                residual.push_str(&segment.digits);
                segment.digits.clear();
            }
        }
        self.tail_digits.push_str(&residual);
        self.undo_op(&top);
        self.ops.pop();
        self.undo_op(&below);
        self.last_backspace_undid_commit = true;
        self.delete_mode = true;
        true
    }

    pub fn backspace(&mut self) -> bool {
        let commit_with_separator = !self.separator_positions.is_empty()
            && self
                .ops
                .last()
                .is_some_and(|op| matches!(op.kind, OpKind::Rc | OpKind::TailConsume));
        if self.delete_mode && !commit_with_separator {
            if self.delete_last_active_element() {
                return true;
            }
            self.delete_mode = false;
        }
        if self.try_undo_linked_commit() {
            return true;
        }
        if self.is_abbrev_mode()
            && self
                .ops
                .last()
                .is_none_or(|op| !matches!(op.kind, OpKind::Rc | OpKind::TailConsume))
            && self.has_unassigned_digits()
        {
            return self.delete_last_active_element();
        }
        if self.ops.is_empty() {
            return self.delete_last_active_element();
        }
        if let Some(op) = self.ops.last().cloned()
            && op.kind == OpKind::Rc
            && self.needs_defer(&op)
        {
            for index in (0..self.ops.len() - 1).rev() {
                let candidate = self.ops[index].clone();
                if !(candidate.kind == OpKind::Rc && self.needs_defer(&candidate)) {
                    self.ops.remove(index);
                    self.last_backspace_undid_commit = true;
                    self.delete_mode = true;
                    return self.undo_op(&candidate);
                }
            }
            return false;
        }
        let op = self.ops.pop().expect("op");
        if matches!(op.kind, OpKind::Rc | OpKind::TailConsume) {
            self.last_backspace_undid_commit = true;
        }
        self.delete_mode = true;
        self.undo_op(&op)
    }
}
