//! 右选处理器：按三种策略（apostrophe / digitSegment / letterBuffer）分流。

use crate::apostrophe_strategy::ApostropheStrategy;
use crate::buffer::{SyllableOption, T9Buffer};
use crate::digit_segment_strategy::{DigitSegmentStrategy, compute_consumed_count};
use crate::letter_buffer_strategy::LetterBufferStrategy;
use crate::pinyin_map::{first_syllable_options, pinyin_to_digit_code};
use crate::right_commit_utils::{compute_consumed_digits_from_pinyin, parse_syllables};
use crate::state_machine::{T9State, T9StateMachine};
use crate::string_utils::{count_letters_opt, drop_prefix, take_prefix};
use crate::syllable_alignment::SyllableAlignment;
use crate::undo_model::T9UndoModel;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RouteType {
    DigitSegment,
    Apostrophe,
    LetterBufferSelection,
    LetterBufferInput,
}

pub struct RightCommitContext {
    pub input_buffer: T9Buffer,
    pub state_machine: T9StateMachine,
    pub undo_model: T9UndoModel,
    pub left_column_locked: bool,
    pub separator_consumed_digits: Option<String>,
    pub last_choice_consumed_digits: Option<String>,
    pub manual_delimiter: char,
}

impl Default for RightCommitContext {
    fn default() -> Self {
        Self {
            input_buffer: T9Buffer::default(),
            state_machine: T9StateMachine::new(),
            undo_model: T9UndoModel::new(),
            left_column_locked: false,
            separator_consumed_digits: None,
            last_choice_consumed_digits: None,
            manual_delimiter: '\'',
        }
    }
}

impl RightCommitContext {
    pub fn transition_to_idle(&mut self) {
        self.input_buffer = T9Buffer::default();
        self.left_column_locked = false;
        self.state_machine.enter_idle();
    }

    pub fn transition_to_input(&mut self, keep_history: bool) {
        if !keep_history {
            self.state_machine.clear_selection_history();
        }
        if self.input_buffer.is_empty() {
            self.state_machine.enter_idle();
        } else {
            self.state_machine.enter_input();
        }
    }

    pub fn transition_to_selection(
        &mut self,
        option: Option<&SyllableOption>,
        digits: Option<&str>,
        confirmed_pinyin: &str,
    ) {
        if let Some(option) = option {
            let history = self.state_machine.selection_history().to_vec();
            self.state_machine.restore_from(
                T9State::Selection,
                Some(option.clone()),
                Some(digits.unwrap_or_default().to_string()),
                confirmed_pinyin,
                history,
            );
        } else {
            self.state_machine.enter_input();
        }
    }

    pub fn sync_buffer_to_rime(&self) {}
}

#[derive(Default)]
pub struct T9RightCommitHandler;

impl T9RightCommitHandler {
    pub fn new() -> Self {
        Self
    }

    pub fn is_letter_buffer_selection(
        selected_pinyin: &str,
        prev_opt: Option<&SyllableOption>,
    ) -> bool {
        prev_opt.is_some_and(|option| {
            selected_pinyin.ends_with(&option.pinyin) && selected_pinyin.len() > option.pinyin.len()
        })
    }

    pub fn non_selected_pinyin(selected_pinyin: &str, prev_opt: &SyllableOption) -> String {
        crate::string_utils::drop_last(selected_pinyin, prev_opt.pinyin.len() as i32)
    }

    pub fn classify_route(buffer: &T9Buffer, prev_opt: Option<&SyllableOption>) -> RouteType {
        let has_selections = !buffer.selections.is_empty();
        let has_unassigned = !buffer.unassigned().is_empty();
        if !has_selections && has_unassigned {
            return RouteType::DigitSegment;
        }
        if has_selections && has_unassigned {
            if Self::is_letter_buffer_selection(&buffer.selected_pinyin(), prev_opt) {
                return RouteType::LetterBufferSelection;
            }
            return RouteType::Apostrophe;
        }
        RouteType::LetterBufferInput
    }

    pub fn clear_and_enter_idle(&self, ctx: &mut RightCommitContext) {
        ctx.transition_to_idle();
    }

    pub fn restore_prev_state(
        &self,
        ctx: &mut RightCommitContext,
        prev_opt: Option<&SyllableOption>,
        prev_digits: Option<&str>,
        prev_confirmed_pinyin: &str,
    ) -> bool {
        ctx.transition_to_selection(prev_opt, prev_digits, prev_confirmed_pinyin);
        false
    }

    pub fn remove_consumed_selections(
        &self,
        ctx: &mut RightCommitContext,
        buf: &T9Buffer,
        consumed_pinyin: &str,
    ) -> T9Buffer {
        if consumed_pinyin.is_empty() {
            return buf.clone();
        }
        let mut remaining = consumed_pinyin;
        let mut cut_index = 0usize;
        for (index, selection) in buf.selections.iter().enumerate() {
            if remaining.is_empty() {
                break;
            }
            if remaining.starts_with(&selection.pinyin) {
                remaining = &remaining[selection.pinyin.len()..];
                cut_index = index + 1;
            } else {
                break;
            }
        }
        ctx.state_machine
            .remove_consumed_history_entries(consumed_pinyin);
        T9Buffer {
            digit_sequence: buf.digit_sequence.clone(),
            selections: buf.selections[cut_index..].to_vec(),
            consumed_count: buf.consumed_count,
            total_digits_entered: buf.total_digits_entered,
            separator_positions: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_right_commit_consumption(
        buf: &T9Buffer,
        alignment: &SyllableAlignment,
        candidate_pinyin: Option<&str>,
        route: RouteType,
        rime_consumed_digits: i32,
        is_t9_user_word: bool,
    ) -> (String, String) {
        let has_selections = !buf.selections.is_empty();
        let unassigned = buf.unassigned();
        let selected_pinyin = buf.selected_pinyin();
        let observation = alignment.align_with_buffer(buf);
        if has_selections && !unassigned.is_empty() && route != RouteType::LetterBufferSelection {
            let syllables = &alignment.syllables;
            let sel_count = buf.selections.len();
            if syllables.len() > sel_count {
                let consumed_from_unassigned = if is_t9_user_word {
                    unassigned.len()
                } else {
                    observation.unassigned_consumed
                };
                if consumed_from_unassigned > 0 {
                    let count = consumed_from_unassigned.min(unassigned.len());
                    return (
                        take_prefix(unassigned, count as i32),
                        drop_prefix(unassigned, count as i32),
                    );
                }
                let candidate_letter_count = count_letters_opt(candidate_pinyin);
                let consumed_after = candidate_letter_count - selected_pinyin.len() as i32;
                if consumed_after > 0 {
                    return (
                        take_prefix(unassigned, consumed_after),
                        drop_prefix(unassigned, consumed_after),
                    );
                }
                return (String::new(), unassigned.to_string());
            }
            let total_consumed =
                compute_consumed_digits_from_pinyin(&buf.digit_sequence, candidate_pinyin)
                    .consumed_digits;
            if total_consumed > 0 {
                let consumed_from_unassigned = total_consumed as i32 - buf.consumed_count;
                if consumed_from_unassigned > 0
                    && syllables.len() == 1
                    && let Some(syllable) = syllables.first()
                {
                    let code = pinyin_to_digit_code(syllable);
                    let is_partial = code
                        .as_deref()
                        .is_some_and(|code| total_consumed < code.len());
                    if is_partial || sel_count == 1 {
                        return (String::new(), unassigned.to_string());
                    }
                }
                if consumed_from_unassigned > 0
                    && consumed_from_unassigned as usize <= unassigned.len()
                {
                    return (
                        take_prefix(unassigned, consumed_from_unassigned),
                        drop_prefix(unassigned, consumed_from_unassigned),
                    );
                }
                return (String::new(), unassigned.to_string());
            }
            let candidate_letter_count = count_letters_opt(candidate_pinyin);
            let consumed_after = candidate_letter_count - selected_pinyin.len() as i32;
            if consumed_after > 0 {
                return (
                    take_prefix(unassigned, consumed_after),
                    drop_prefix(unassigned, consumed_after),
                );
            }
            return (String::new(), unassigned.to_string());
        }
        if !has_selections && !unassigned.is_empty() {
            let segment = unassigned;
            let mut consumed_count =
                compute_consumed_count(buf, candidate_pinyin, rime_consumed_digits);
            if consumed_count > segment.len() as i32 {
                consumed_count = segment.len() as i32;
            }
            return (
                take_prefix(segment, consumed_count),
                drop_prefix(segment, consumed_count),
            );
        }
        let candidate_letter_count = count_letters_opt(candidate_pinyin);
        let is_partial_selection_coverage =
            candidate_letter_count > 0 && candidate_letter_count < selected_pinyin.len() as i32;
        if is_partial_selection_coverage {
            let sel_total_digit_length = buf.selections_digit_length();
            if sel_total_digit_length > 0 && !buf.selections.is_empty() {
                let sel_offset = buf.consumed_count - sel_total_digit_length;
                if sel_offset >= 0 && sel_offset < buf.digit_sequence.len() as i32 {
                    let start = sel_offset as usize;
                    let end = start + sel_total_digit_length as usize;
                    if let Some(sel_digits) = buf.digit_sequence.get(start..end) {
                        let mut consumed_from_sel =
                            compute_consumed_digits_from_pinyin(sel_digits, candidate_pinyin)
                                .consumed_digits;
                        consumed_from_sel = cap_to_first_selection_digit_length(
                            consumed_from_sel,
                            buf,
                            alignment.syllable_count(),
                        );
                        if consumed_from_sel > 0 && consumed_from_sel < sel_digits.len() {
                            let total = sel_offset as usize + consumed_from_sel;
                            return (
                                buf.digit_sequence[..total].to_string(),
                                buf.digit_sequence[total..].to_string(),
                            );
                        }
                    }
                }
            }
            let mut consumed_digit_count =
                compute_consumed_digits_from_pinyin(&buf.digit_sequence, candidate_pinyin)
                    .consumed_digits;
            consumed_digit_count = cap_to_first_selection_digit_length(
                consumed_digit_count,
                buf,
                alignment.syllable_count(),
            );
            if consumed_digit_count > 0 && consumed_digit_count < buf.digit_sequence.len() {
                return (
                    buf.digit_sequence[..consumed_digit_count].to_string(),
                    buf.digit_sequence[consumed_digit_count..].to_string(),
                );
            }
            let consumed_dig =
                pinyin_to_digit_code(&take_prefix(&selected_pinyin, candidate_letter_count))
                    .unwrap_or_default();
            let remaining_dig =
                pinyin_to_digit_code(&drop_prefix(&selected_pinyin, candidate_letter_count))
                    .unwrap_or_default();
            return (consumed_dig, remaining_dig);
        }
        if candidate_letter_count >= selected_pinyin.len() as i32 {
            if !unassigned.is_empty() {
                let syllables = &alignment.syllables;
                let selection_count = buf.selections.len();
                if syllables.len() > selection_count {
                    let consumed_from_unassigned = observation.unassigned_consumed;
                    if consumed_from_unassigned > 0 {
                        let total_consumed = buf.consumed_count as usize + consumed_from_unassigned;
                        return (
                            buf.digit_sequence[..total_consumed].to_string(),
                            buf.digit_sequence[total_consumed..].to_string(),
                        );
                    }
                }
            }
            return (String::new(), String::new());
        }
        if let Some(digits) = pinyin_to_digit_code(&selected_pinyin) {
            let options = first_syllable_options(&digits, 1);
            let consumed_digit_count = options.first().map_or(0, |option| option.digit_length);
            if consumed_digit_count >= 1 && consumed_digit_count < digits.len() as i32 {
                return (
                    take_prefix(&digits, consumed_digit_count),
                    drop_prefix(&digits, consumed_digit_count),
                );
            }
        }
        (String::new(), String::new())
    }

    pub fn handle_right_commit(
        &mut self,
        ctx: &mut RightCommitContext,
        candidate_pinyin: Option<&str>,
        candidate_text_length: usize,
        rime_consumed_digits: i32,
    ) -> bool {
        self.handle_right_commit_with_user(
            ctx,
            candidate_pinyin,
            candidate_text_length,
            rime_consumed_digits,
            false,
        )
    }

    pub fn handle_right_commit_with_user(
        &mut self,
        ctx: &mut RightCommitContext,
        candidate_pinyin: Option<&str>,
        candidate_text_length: usize,
        rime_consumed_digits: i32,
        is_t9_user_word: bool,
    ) -> bool {
        if ctx.input_buffer.is_empty() {
            return true;
        }
        if candidate_pinyin.is_none_or(|value| value.is_empty()) {
            let history = ctx.state_machine.selection_history();
            let all_abbrev =
                !history.is_empty() && history.iter().all(|option| option.digit_length == 1);
            if all_abbrev {
                self.clear_and_enter_idle(ctx);
                return true;
            }
        }
        let buf = ctx.input_buffer.clone();
        let prev_opt = ctx.state_machine.selected_option().cloned();
        let route = Self::classify_route(&buf, prev_opt.as_ref());
        let alignment = SyllableAlignment::from_candidate_pinyin(candidate_pinyin);
        let (_, remaining_digits) = Self::compute_right_commit_consumption(
            &buf,
            &alignment,
            candidate_pinyin,
            route,
            rime_consumed_digits,
            is_t9_user_word,
        );
        let prev_buf = buf.clone();
        let prev_digits = ctx
            .state_machine
            .selection_candidate_digits()
            .map(ToString::to_string);
        let prev_conf = ctx
            .state_machine
            .confirmed_pinyin_before_selection()
            .to_string();
        let saved_history = ctx.state_machine.selection_history().to_vec();
        ctx.state_machine
            .restore_from(T9State::Input, None, None, "", saved_history);
        ctx.separator_consumed_digits = None;
        ctx.last_choice_consumed_digits = None;
        let is_full_commit = match route {
            RouteType::LetterBufferSelection => LetterBufferStrategy::handle(
                self,
                ctx,
                &remaining_digits,
                candidate_pinyin,
                candidate_text_length,
                prev_opt.as_ref(),
                prev_digits.as_deref(),
                &prev_conf,
                &prev_buf,
            ),
            RouteType::Apostrophe => ApostropheStrategy.handle(
                self,
                ctx,
                &remaining_digits,
                &alignment,
                candidate_pinyin,
                prev_opt.as_ref(),
                prev_digits.as_deref(),
                &prev_conf,
            ),
            RouteType::DigitSegment => DigitSegmentStrategy::handle(
                self,
                ctx,
                &remaining_digits,
                prev_opt.as_ref(),
                prev_digits.as_deref(),
                &prev_conf,
            ),
            RouteType::LetterBufferInput => LetterBufferStrategy::handle(
                self,
                ctx,
                &remaining_digits,
                candidate_pinyin,
                candidate_text_length,
                prev_opt.as_ref(),
                prev_digits.as_deref(),
                &prev_conf,
                &prev_buf,
            ),
        };
        ctx.undo_model
            .sync_right_commit(&prev_buf, &ctx.input_buffer);
        if is_full_commit {
            ctx.undo_model.clear();
        }
        is_full_commit
    }
}

pub fn cap_to_first_selection_digit_length(
    consumed: usize,
    buf: &T9Buffer,
    syllable_count: usize,
) -> usize {
    if !buf.selections.is_empty() && buf.selections.len() > 1 && syllable_count <= 1 {
        let first = buf.selections[0].digit_length.max(0) as usize;
        if consumed > first {
            return first;
        }
    }
    consumed
}

pub fn compute_consumed_count_for_strategy(
    buf: &T9Buffer,
    candidate_pinyin: Option<&str>,
    rime_consumed_digits: i32,
) -> i32 {
    compute_consumed_count(buf, candidate_pinyin, rime_consumed_digits)
}

pub fn parse_candidate_syllables(candidate_pinyin: Option<&str>) -> Vec<String> {
    parse_syllables(candidate_pinyin.unwrap_or(""))
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtraSyllableCommitCheck {
    pub last_syl_covers_prev_opt: bool,
    pub covered_prefix_len: usize,
    pub is_full_commit: bool,
}

pub fn check_extra_syllable_commit(
    comment_syllables: &[String],
    selection_count: usize,
    prev_selected_option: &SyllableOption,
    has_unassigned: bool,
    candidate_text_length: usize,
) -> ExtraSyllableCommitCheck {
    let mut check = ExtraSyllableCommitCheck::default();
    if comment_syllables.is_empty() {
        return check;
    }
    let cover_index = selection_count
        .min(comment_syllables.len())
        .saturating_sub(1);
    let covering = &comment_syllables[cover_index];
    check.last_syl_covers_prev_opt = covering == &prev_selected_option.pinyin
        || (prev_selected_option.pinyin.len() == 1
            && covering.starts_with(&prev_selected_option.pinyin));
    let mut overlap = 0usize;
    let max_overlap = covering.len().min(prev_selected_option.pinyin.len());
    while overlap < max_overlap
        && covering.as_bytes()[overlap] == prev_selected_option.pinyin.as_bytes()[overlap]
    {
        overlap += 1;
    }
    if !check.last_syl_covers_prev_opt
        && covering.len() > prev_selected_option.pinyin.len()
        && covering.starts_with(&prev_selected_option.pinyin)
    {
        overlap = 1;
    }
    check.covered_prefix_len = overlap;
    let extra_consumption_valid = has_unassigned || check.last_syl_covers_prev_opt;
    let non_selected_history = selection_count.saturating_sub(1);
    check.is_full_commit = ((comment_syllables.len() > non_selected_history
        && extra_consumption_valid)
        || (comment_syllables
            .last()
            .is_some_and(|last| last == &prev_selected_option.pinyin)
            && !has_unassigned))
        && candidate_text_length >= comment_syllables.len();
    check
}
