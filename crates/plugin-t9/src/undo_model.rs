//! T9 段模型回退（两阶段状态机），对齐参考 `t9_undo_model.cc`。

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
    delete_min_pos: i32,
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
        self.reset_delete_phase();
    }

    pub fn left_choice(&mut self, option: SyllableOption) {
        let n = option.digit_length.max(0) as usize;
        let count = n.min(self.tail_digits.len());
        let digits = self.tail_digits.drain(..count).collect::<String>();
        self.segments.push(T9Segment {
            option,
            digits,
            phase: SegmentPhase::Selected,
            has_lc: true,
            has_rc: false,
        });
        self.ops.push(T9SegmentOp::lc(self.segments.len() - 1));
        self.reset_delete_phase();
    }

    pub fn right_commit(&mut self, segment_index: usize) {
        self.right_commit_multi(&[segment_index as i32]);
    }

    pub fn right_commit_multi(&mut self, indices: &[i32]) {
        for &index in indices {
            if index < 0 || index as usize >= self.segments.len() {
                continue;
            }
            let segment = &mut self.segments[index as usize];
            segment.phase = SegmentPhase::Committed;
            segment.has_rc = true;
        }
        let mut op = T9SegmentOp::rc(indices.to_vec());
        op.rc_digit_seq_len = self.to_buffer().digit_sequence.len() as i32;
        self.ops.push(op);
        self.reset_delete_phase();
    }

    pub fn consume_tail(&mut self, n: i32, linked_rc: bool) {
        if n <= 0 || n as usize > self.tail_digits.len() {
            return;
        }
        let mut op = T9SegmentOp::tail(n, self.tail_digits.clone());
        op.linked_rc = linked_rc;
        self.tail_digits.drain(..n as usize);
        op.rc_digit_seq_len = self.to_buffer().digit_sequence.len() as i32;
        self.ops.push(op);
        self.reset_delete_phase();
    }

    pub fn separator_pressed(&mut self, pos: i32) {
        self.separator_positions.push(pos);
        self.ops.push(T9SegmentOp::separator(pos));
        self.reset_delete_phase();
    }

    fn find_segment_index(&self, option: &SyllableOption, skip: usize) -> Option<usize> {
        let mut count = 0usize;
        for (index, segment) in self.segments.iter().enumerate() {
            if segment.phase == SegmentPhase::Selected
                && segment.option.pinyin == option.pinyin
                && segment.option.digit_length == option.digit_length
            {
                if count == skip {
                    return Some(index);
                }
                count += 1;
            }
        }
        None
    }

    pub fn sync_right_commit(&mut self, prev_buf: &T9Buffer, new_buf: &T9Buffer) {
        let mut matched = vec![false; new_buf.selections.len()];
        let mut indices = Vec::new();
        let mut removed_seq: std::collections::HashMap<(String, i32), usize> =
            std::collections::HashMap::new();
        for selection in &prev_buf.selections {
            let mut present = false;
            for (j, candidate) in new_buf.selections.iter().enumerate() {
                if !matched[j]
                    && candidate.pinyin == selection.pinyin
                    && candidate.digit_length == selection.digit_length
                {
                    matched[j] = true;
                    present = true;
                    break;
                }
            }
            if !present {
                let key = (selection.pinyin.clone(), selection.digit_length);
                let skip = *removed_seq.get(&key).unwrap_or(&0);
                *removed_seq.entry(key).or_insert(0) += 1;
                if let Some(index) = self.find_segment_index(selection, skip) {
                    indices.push(index as i32);
                }
            }
        }
        let old_un = prev_buf.unassigned().len();
        let new_un = new_buf.unassigned().len();
        let tail_consumed = old_un.saturating_sub(new_un);
        let released_total = new_un.saturating_sub(old_un);
        if !indices.is_empty() {
            self.right_commit_multi(&indices);
        }
        if released_total > 0 && !indices.is_empty() {
            let mut released = released_total;
            for &idx in indices.iter().rev() {
                if released == 0 {
                    break;
                }
                let Some(segment) = self.segments.get_mut(idx as usize) else {
                    continue;
                };
                let cut = released.min(segment.digits.len());
                if cut == 0 {
                    continue;
                }
                released -= cut;
                let rel = segment.digits.split_off(segment.digits.len() - cut);
                self.tail_digits = format!("{rel}{}", self.tail_digits);
            }
            if let Some(op) = self.ops.last_mut() {
                op.released_seg = *indices.last().unwrap_or(&-1);
                op.released_count = released_total as i32;
            }
        }
        if tail_consumed > 0 {
            self.consume_tail(tail_consumed as i32, !indices.is_empty());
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
        self.segments.clear();
        self.tail_digits.clear();
        self.total_digits_entered = 0;
        self.ops.clear();
        self.separator_positions.clear();
        self.delete_mode = false;
        self.delete_min_pos = -1;
        self.last_backspace_undid_commit = false;
        self.commit_captures.clear();
        self.undone_commit_count = 0;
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
        self.segments
            .iter()
            .any(|segment| segment.phase == SegmentPhase::Unassigned && !segment.digits.is_empty())
            || !self.tail_digits.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.tail_digits.is_empty()
            && self.separator_positions.is_empty()
            && self.segments.iter().all(|segment| !segment.is_active())
    }

    pub fn to_buffer(&self) -> T9Buffer {
        let mut digit_seq = String::new();
        for segment in &self.segments {
            digit_seq.push_str(&segment.digits);
        }
        digit_seq.push_str(&self.tail_digits);
        let mut consumed = 0i32;
        let mut selections = Vec::new();
        for segment in &self.segments {
            if segment.digits.is_empty() {
                continue;
            }
            if segment.phase == SegmentPhase::Unassigned {
                break;
            }
            consumed += segment.digits.len() as i32;
            if segment.phase == SegmentPhase::Selected {
                selections.push(segment.option.clone());
            }
        }
        let mut separator_positions = self.separator_positions.clone();
        let len = digit_seq.len() as i32;
        for position in &mut separator_positions {
            if *position > len {
                *position = len;
            }
        }
        T9Buffer {
            digit_sequence: digit_seq,
            selections,
            consumed_count: consumed,
            total_digits_entered: self.total_digits_entered,
            separator_positions,
        }
    }

    fn is_first_non_empty_segment(&self, idx: usize) -> bool {
        self.segments[..idx]
            .iter()
            .all(|segment| segment.digits.is_empty())
    }

    fn last_unassigned_digit_full_pos(&self) -> i32 {
        for (index, segment) in self.segments.iter().enumerate().rev() {
            if segment.phase == SegmentPhase::Unassigned && !segment.digits.is_empty() {
                let dpos = self.segment_digit_start(index) + segment.digits.len() as i32 - 1;
                return self.full_pos(dpos);
            }
        }
        if !self.tail_digits.is_empty() {
            return self.full_pos(self.total_digit_length() - 1);
        }
        -1
    }

    fn last_separator_full_pos(&self) -> i32 {
        match self.separator_positions.last() {
            Some(&pos) => self.full_pos_separator(pos),
            None => -1,
        }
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
                if op.segment_index < 0 || op.segment_index as usize >= self.segments.len() {
                    return false;
                }
                let segment = &mut self.segments[op.segment_index as usize];
                segment.phase = SegmentPhase::Unassigned;
                segment.has_lc = false;
                true
            }
            OpKind::Rc => {
                if op.released_count > 0
                    && op.released_seg >= 0
                    && (op.released_seg as usize) < self.segments.len()
                {
                    let released_seg = op.released_seg as usize;
                    for _ in 0..op.released_count {
                        let digit = if !self.tail_digits.is_empty() {
                            Some(self.tail_digits.remove(0))
                        } else {
                            let mut found = None;
                            for s in released_seg + 1..self.segments.len() {
                                if !self.segments[s].digits.is_empty() {
                                    found = Some(self.segments[s].digits.remove(0));
                                    break;
                                }
                            }
                            found
                        };
                        let Some(digit) = digit else {
                            break;
                        };
                        self.segments[released_seg].digits.push(digit);
                    }
                }
                let release_incomplete = op.released_count > 0
                    && op.released_seg >= 0
                    && (op.released_seg as usize) < self.segments.len()
                    && self.segments[op.released_seg as usize].digits.len() as i32
                        != self.segments[op.released_seg as usize].option.digit_length;
                let mut merge_first = op.commit_indices.len() == 1
                    && self.tail_digits.is_empty()
                    && op.commit_indices[0] >= 0
                    && (op.commit_indices[0] as usize) < self.segments.len()
                    && self.is_first_non_empty_segment(op.commit_indices[0] as usize)
                    && self.segments[op.commit_indices[0] as usize]
                        .option
                        .digit_length
                        >= 2;
                if merge_first {
                    for (i, segment) in self.segments.iter().enumerate() {
                        if i as i32 != op.commit_indices[0] && segment.is_active() {
                            merge_first = false;
                            break;
                        }
                    }
                }
                for &raw_index in &op.commit_indices {
                    if raw_index < 0 || raw_index as usize >= self.segments.len() {
                        continue;
                    }
                    let index = raw_index as usize;
                    let merge_lc =
                        merge_first || (release_incomplete && raw_index == op.released_seg);
                    let has_lc = self.segments[index].has_lc;
                    if merge_lc && has_lc {
                        if let Some(position) = self.ops.iter().rposition(|candidate| {
                            candidate.kind == OpKind::Lc && candidate.segment_index == raw_index
                        }) {
                            self.ops.remove(position);
                        }
                        self.segments[index].phase = SegmentPhase::Unassigned;
                        self.segments[index].has_lc = false;
                    } else if has_lc || self.segments[index].phase == SegmentPhase::Committed {
                        self.segments[index].phase = SegmentPhase::Selected;
                    }
                    self.segments[index].has_rc = false;
                }
                self.undone_commit_count += 1;
                true
            }
            OpKind::TailConsume => {
                let consumed_len = (op.tail_consumed.max(0) as usize).min(op.prev_tail.len());
                let consumed = &op.prev_tail[..consumed_len];
                let remaining = &op.prev_tail[consumed_len..];
                let mut seg_digits = String::new();
                for segment in &mut self.segments {
                    if segment.phase == SegmentPhase::Unassigned && !segment.digits.is_empty() {
                        seg_digits.push_str(&segment.digits);
                        segment.digits.clear();
                    }
                }
                let restored =
                    if remaining.len() >= seg_digits.len() && remaining.ends_with(&seg_digits) {
                        format!("{consumed}{seg_digits}")
                    } else {
                        format!("{seg_digits}{consumed}")
                    };
                self.tail_digits = format!("{restored}{}", self.tail_digits);
                self.undone_commit_count += 1;
                true
            }
            OpKind::Separator => {
                if let Some(position) = self
                    .separator_positions
                    .iter()
                    .rposition(|position| *position == op.pos)
                {
                    self.separator_positions.remove(position);
                    return true;
                }
                false
            }
        }
    }

    fn delete_last_active_digit(&mut self) -> bool {
        for segment in self.segments.iter_mut().rev() {
            if !segment.digits.is_empty() && segment.phase == SegmentPhase::Unassigned {
                segment.digits.pop();
                return true;
            }
        }
        if !self.tail_digits.is_empty() {
            self.tail_digits.pop();
            return true;
        }
        false
    }

    fn delete_last_separator(&mut self) -> bool {
        let Some(sp) = self.separator_positions.pop() else {
            return false;
        };
        if let Some(position) = self
            .ops
            .iter()
            .rposition(|op| op.kind == OpKind::Separator && op.pos == sp)
        {
            self.ops.remove(position);
        }
        true
    }

    fn delete_last_active_element(&mut self) -> bool {
        let mut best_full = self.delete_min_pos;
        let mut best_type = -1i32;
        let mut best_seg = -1i32;
        for (index, segment) in self.segments.iter().enumerate().rev() {
            if segment.phase == SegmentPhase::Unassigned && !segment.digits.is_empty() {
                let dpos = self.segment_digit_start(index) + segment.digits.len() as i32 - 1;
                let fp = self.full_pos(dpos);
                if fp >= best_full {
                    best_full = fp;
                    best_type = 0;
                    best_seg = index as i32;
                }
                break;
            }
        }
        if !self.tail_digits.is_empty() {
            let dpos = self.total_digit_length() - 1;
            let fp = self.full_pos(dpos);
            if fp >= best_full {
                best_full = fp;
                best_type = 2;
            }
        }
        if let Some(&sp) = self.separator_positions.last() {
            let fp = self.full_pos_separator(sp);
            if fp >= best_full {
                best_type = 1;
            }
        }
        match best_type {
            0 => {
                if let Some(segment) = self.segments.get_mut(best_seg as usize) {
                    segment.digits.pop();
                    return true;
                }
                false
            }
            1 => self.delete_last_separator(),
            2 => {
                self.tail_digits.pop();
                true
            }
            _ => false,
        }
    }

    fn reset_delete_phase(&mut self) {
        self.delete_mode = false;
        self.delete_min_pos = -1;
        self.last_backspace_undid_commit = false;
    }

    fn set_delete_min_pos_for_op(&mut self, op: &T9SegmentOp) {
        let mut min_idx = -1i32;
        if op.kind == OpKind::Lc {
            min_idx = op.segment_index;
        } else if op.kind == OpKind::Rc {
            for &idx in &op.commit_indices {
                if min_idx < 0 || idx < min_idx {
                    min_idx = idx;
                }
            }
        }
        if min_idx >= 0 {
            self.delete_min_pos = self.full_pos(self.segment_digit_start(min_idx as usize));
        }
    }

    fn segment_digit_start(&self, idx: usize) -> i32 {
        self.segments
            .iter()
            .take(idx)
            .map(|segment| segment.digits.len() as i32)
            .sum()
    }

    fn total_digit_length(&self) -> i32 {
        self.segments
            .iter()
            .map(|segment| segment.digits.len() as i32)
            .sum::<i32>()
            + self.tail_digits.len() as i32
    }

    fn full_pos(&self, digit_pos: i32) -> i32 {
        let count = self
            .separator_positions
            .iter()
            .filter(|&&sp| sp <= digit_pos)
            .count() as i32;
        digit_pos + count
    }

    fn full_pos_separator(&self, sep_pos: i32) -> i32 {
        let count = self
            .separator_positions
            .iter()
            .filter(|&&sp| sp < sep_pos)
            .count() as i32;
        sep_pos + count
    }

    fn is_abbrev_mode(&self) -> bool {
        if !self.separator_positions.is_empty() {
            return true;
        }
        self.segments
            .iter()
            .all(|segment| segment.option.digit_length <= 1)
    }

    fn try_undo_linked_commit(&mut self) -> bool {
        if self.ops.len() < 2 {
            return false;
        }
        let top = self.ops[self.ops.len() - 1].clone();
        if top.kind != OpKind::TailConsume || !top.linked_rc {
            return false;
        }
        let below = self.ops[self.ops.len() - 2].clone();
        if below.kind != OpKind::Rc {
            return false;
        }
        if self.last_backspace_undid_commit && self.last_unassigned_digit_full_pos() >= 0 {
            return false;
        }
        self.ops.pop();
        self.ops.pop();
        self.last_backspace_undid_commit = true;
        self.undo_op(&top);
        self.undo_op(&below);
        true
    }

    fn abbrev_backspace(&mut self) -> bool {
        let stack_has_commit = self
            .ops
            .last()
            .is_some_and(|op| matches!(op.kind, OpKind::Rc | OpKind::TailConsume));
        if stack_has_commit && self.last_backspace_undid_commit {
            let digit_fp = self.last_unassigned_digit_full_pos();
            let sep_fp = self.last_separator_full_pos();
            if digit_fp >= 0 && digit_fp >= sep_fp {
                return self.delete_last_active_digit();
            }
        }
        if stack_has_commit {
            let op = self.ops[self.ops.len() - 1].clone();
            if op.kind == OpKind::Rc && self.needs_defer(&op) {
                for index in (0..self.ops.len() - 1).rev() {
                    let candidate = self.ops[index].clone();
                    if !(candidate.kind == OpKind::Rc && self.needs_defer(&candidate)) {
                        self.ops.remove(index);
                        return self.undo_op(&candidate);
                    }
                }
                return false;
            }
            self.ops.pop();
            self.last_backspace_undid_commit = true;
            return self.undo_op(&op);
        }
        let digit_fp = self.last_unassigned_digit_full_pos();
        let sep_fp = self.last_separator_full_pos();
        if digit_fp >= 0 && digit_fp >= sep_fp {
            return self.delete_last_active_digit();
        }
        if sep_fp >= 0 {
            for index in (0..self.segments.len()).rev() {
                let segment = &self.segments[index];
                if segment.phase == SegmentPhase::Selected
                    && !segment.digits.is_empty()
                    && let Some(position) = self
                        .ops
                        .iter()
                        .rposition(|op| op.kind == OpKind::Lc && op.segment_index == index as i32)
                {
                    let op = self.ops.remove(position);
                    return self.undo_op(&op);
                }
            }
            return self.delete_last_separator();
        }
        if let Some(op) = self.ops.last().cloned()
            && op.kind == OpKind::Lc
        {
            self.ops.pop();
            return self.undo_op(&op);
        }
        false
    }

    pub fn backspace(&mut self) -> bool {
        if self.try_undo_linked_commit() {
            return true;
        }
        if self.is_abbrev_mode() {
            return self.abbrev_backspace();
        }
        if self.delete_mode {
            if self.delete_last_active_element() {
                return true;
            }
            self.delete_mode = false;
        }
        if self.ops.is_empty()
            || self
                .ops
                .last()
                .is_some_and(|op| op.kind == OpKind::Separator)
        {
            return self.delete_last_active_element();
        }
        let op = self.ops[self.ops.len() - 1].clone();
        if op.kind == OpKind::Rc && self.needs_defer(&op) {
            for index in (0..self.ops.len() - 1).rev() {
                let candidate = self.ops[index].clone();
                if !(candidate.kind == OpKind::Rc && self.needs_defer(&candidate)) {
                    self.ops.remove(index);
                    self.delete_mode = true;
                    self.set_delete_min_pos_for_op(&candidate);
                    return self.undo_op(&candidate);
                }
            }
            return false;
        }
        self.ops.pop();
        if matches!(op.kind, OpKind::Rc | OpKind::TailConsume) {
            self.last_backspace_undid_commit = true;
        }
        self.delete_mode = true;
        self.set_delete_min_pos_for_op(&op);
        self.undo_op(&op)
    }
}
