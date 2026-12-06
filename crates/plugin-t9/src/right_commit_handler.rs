//! 右选处理器（起步）：digitSegment 路由。
//!
//! 完整三层策略仍在移植；当前覆盖无 selections、仅 unassigned 的路径。

use crate::buffer::T9Buffer;
use crate::pinyin_map::first_syllable_options;
use crate::state_machine::{T9State, T9StateMachine};
use crate::syllable_alignment::SyllableAlignment;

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
            left_column_locked: false,
            separator_consumed_digits: None,
            last_choice_consumed_digits: None,
            manual_delimiter: '\'',
        }
    }
}

#[derive(Default)]
pub struct T9RightCommitHandler;

impl T9RightCommitHandler {
    pub fn new() -> Self {
        Self
    }

    pub fn classify_route(
        buffer: &T9Buffer,
        _selected: Option<&crate::buffer::SyllableOption>,
        is_selection: bool,
    ) -> RouteType {
        if buffer.selections.is_empty() && !buffer.unassigned().is_empty() {
            RouteType::DigitSegment
        } else if buffer.unassigned().is_empty() && !buffer.selections.is_empty() {
            RouteType::LetterBufferInput
        } else if !buffer.selections.is_empty() && !buffer.unassigned().is_empty() {
            if is_selection {
                RouteType::LetterBufferSelection
            } else {
                RouteType::Apostrophe
            }
        } else {
            RouteType::DigitSegment
        }
    }

    pub fn handle_right_commit(
        &mut self,
        context: &mut RightCommitContext,
        candidate_pinyin: Option<&str>,
        _candidate_text_length: usize,
        rime_consumed_digits: i32,
    ) -> bool {
        if context.input_buffer.is_empty() {
            context.state_machine.enter_idle();
            return true;
        }
        let route = Self::classify_route(
            &context.input_buffer,
            context.state_machine.selected_option(),
            context.state_machine.is_selection(),
        );
        match route {
            RouteType::DigitSegment => {
                self.handle_digit_segment(context, candidate_pinyin, rime_consumed_digits)
            }
            RouteType::LetterBufferInput | RouteType::LetterBufferSelection => {
                if route == RouteType::LetterBufferSelection
                    && !context.input_buffer.unassigned().is_empty()
                    && let Some(candidate) = candidate_pinyin
                {
                    let syllables = crate::right_commit_utils::parse_syllables(candidate);
                    if syllables.len() > context.input_buffer.selections.len() {
                        return self.handle_apostrophe(context, candidate_pinyin);
                    }
                }
                let syllables = candidate_pinyin
                    .map(crate::right_commit_utils::parse_syllables)
                    .unwrap_or_default();
                let total_selection_digits: usize = context
                    .input_buffer
                    .selections
                    .iter()
                    .map(|selection| selection.digit_length.max(0) as usize)
                    .sum();
                let selection_offset = (context.input_buffer.consumed_count.max(0) as usize)
                    .saturating_sub(total_selection_digits)
                    .min(context.input_buffer.digit_sequence.len());
                let selection_end = (selection_offset + total_selection_digits)
                    .min(context.input_buffer.digit_sequence.len());
                let selection_digits =
                    &context.input_buffer.digit_sequence[selection_offset..selection_end];
                let consumed_all = candidate_pinyin.is_some_and(|candidate| {
                    crate::right_commit_utils::compute_consumed_digits_from_pinyin(
                        selection_digits,
                        Some(candidate),
                    )
                    .consumed_digits
                        >= total_selection_digits
                });
                let selected_pinyin: String = context
                    .input_buffer
                    .selections
                    .iter()
                    .map(|selection| selection.pinyin.as_str())
                    .collect();
                if syllables.len() > context.input_buffer.selections.len()
                    && let Some(previous) = context.input_buffer.selections.last()
                {
                    let check = check_extra_syllable_commit(
                        &syllables,
                        context.input_buffer.selections.len(),
                        previous,
                        !context.input_buffer.unassigned().is_empty(),
                        _candidate_text_length,
                    );
                    if check.is_full_commit {
                        context.input_buffer = T9Buffer::default();
                        context.state_machine.enter_idle();
                        return true;
                    }
                }
                let aligned = !syllables.is_empty()
                    && syllables.len() != context.input_buffer.selections.len()
                    && crate::right_commit_utils::is_full_commit_by_jianpin_alignment(
                        &selected_pinyin,
                        &syllables,
                    );
                if aligned {
                    context.input_buffer = T9Buffer::default();
                    context.state_machine.enter_idle();
                    return true;
                }
                if let Some(selected) = context.state_machine.selected_option().cloned()
                    && !syllables.is_empty()
                {
                    let candidate_text = syllables.join("");
                    if candidate_text.len() < selected.pinyin.len()
                        && selected.pinyin.starts_with(&candidate_text)
                    {
                        let suffix = &selected.pinyin[candidate_text.len()..];
                        if let Some(remaining) =
                            crate::right_commit_utils::pinyin_to_digit_code(suffix)
                        {
                            let mut remaining_selections = context.input_buffer.selections.clone();
                            if remaining_selections.len() > 1 {
                                remaining_selections.remove(0);
                            }
                            context.input_buffer = T9Buffer::new(&remaining);
                            context.input_buffer.selections = remaining_selections.clone();
                            context.input_buffer.consumed_count = remaining_selections
                                .iter()
                                .map(|selection| selection.digit_length.max(0))
                                .sum();
                            if remaining_selections.len() > 1
                                && let Some(last) = remaining_selections.last().cloned()
                            {
                                context.input_buffer.digit_sequence = remaining.clone();
                                context.input_buffer.selections = remaining_selections.clone();
                                context.input_buffer.consumed_count = remaining_selections
                                    .iter()
                                    .map(|selection| selection.digit_length.max(0))
                                    .sum();
                                context.state_machine.restore_from(
                                    T9State::Selection,
                                    Some(last),
                                    Some(remaining.clone()),
                                    "",
                                    remaining_selections,
                                );
                            } else {
                                context.input_buffer.selections.clear();
                                context.input_buffer.consumed_count = 0;
                                context.state_machine.enter_input();
                            }
                            return false;
                        }
                    }
                }
                let last_selection_exact = context
                    .input_buffer
                    .selections
                    .last()
                    .zip(syllables.last())
                    .is_some_and(|(selection, syllable)| {
                        selection.digit_length <= 1 || selection.pinyin == *syllable
                    });
                let selection_initial_aligned = context.input_buffer.selections.len() > 1
                    && context.input_buffer.unassigned().is_empty()
                    && syllables.len() == context.input_buffer.selections.len()
                    && _candidate_text_length >= syllables.len()
                    && last_selection_exact
                    && context
                        .input_buffer
                        .selections
                        .iter()
                        .zip(&syllables)
                        .all(|(selection, syllable)| syllable.starts_with(&selection.pinyin));
                if selection_initial_aligned {
                    context.input_buffer = T9Buffer::default();
                    context.state_machine.enter_idle();
                    return true;
                }
                let history_clean = context.state_machine.selection_history().len()
                    == context.input_buffer.selections.len();
                let covers_all = candidate_pinyin.is_none()
                    && context
                        .input_buffer
                        .selections
                        .iter()
                        .all(|selection| selection.digit_length == 1)
                    || (!syllables.is_empty()
                        && consumed_all
                        && syllables.len() == context.input_buffer.selections.len()
                        && selected_pinyin == syllables.join("")
                        && history_clean
                        && _candidate_text_length >= syllables.len());
                if covers_all {
                    context.input_buffer = T9Buffer::default();
                    context.state_machine.enter_idle();
                    return true;
                }
                if !syllables.is_empty()
                    && syllables.len() < context.input_buffer.selections.len()
                    && context
                        .input_buffer
                        .selections
                        .iter()
                        .zip(&syllables)
                        .all(|(selection, syllable)| syllable.starts_with(&selection.pinyin))
                {
                    let remaining: Vec<_> = context
                        .input_buffer
                        .selections
                        .iter()
                        .skip(syllables.len())
                        .cloned()
                        .collect();
                    let mut digits: String = remaining
                        .iter()
                        .filter_map(|selection| {
                            crate::right_commit_utils::pinyin_to_digit_code(&selection.pinyin)
                        })
                        .collect();
                    digits.push_str(context.input_buffer.unassigned());
                    context.input_buffer = T9Buffer::new(&digits);
                    context.input_buffer.consumed_count = remaining
                        .iter()
                        .map(|selection| selection.digit_length.max(0))
                        .sum();
                    context.input_buffer.selections = remaining.clone();
                    if let Some(last) = remaining.last().cloned() {
                        context.state_machine.restore_from(
                            T9State::Selection,
                            Some(last),
                            Some(digits),
                            "",
                            remaining,
                        );
                    } else {
                        context.state_machine.enter_input();
                    }
                    return false;
                }
                if !syllables.is_empty()
                    && _candidate_text_length >= syllables.len()
                    && !context.input_buffer.selections.is_empty()
                {
                    let mut consumed =
                        crate::right_commit_utils::compute_consumed_digits_from_pinyin(
                            selection_digits,
                            candidate_pinyin,
                        )
                        .consumed_digits;
                    if let (Some(selection), Some(syllable)) =
                        (context.input_buffer.selections.last(), syllables.last())
                        && selection.pinyin.len() > 1
                        && syllable.len() > selection.pinyin.len()
                        && syllable.starts_with(&selection.pinyin)
                    {
                        consumed = consumed.saturating_sub(1);
                    }
                    if consumed > 0 && consumed < total_selection_digits {
                        let original_digits = context.input_buffer.digit_sequence.clone();
                        let mut cumulative = 0usize;
                        context.input_buffer.selections.retain(|selection| {
                            let start = cumulative;
                            cumulative += selection.digit_length.max(0) as usize;
                            start >= consumed
                        });
                        if context.input_buffer.selections.is_empty() {
                            context.input_buffer.digit_sequence = original_digits;
                            context.input_buffer.consumed_count = consumed as i32;
                            context.state_machine.enter_input();
                        } else {
                            context.input_buffer.digit_sequence = context
                                .input_buffer
                                .selections
                                .iter()
                                .filter_map(|selection| {
                                    crate::right_commit_utils::pinyin_to_digit_code(
                                        &selection.pinyin,
                                    )
                                })
                                .collect();
                            context.input_buffer.consumed_count = context
                                .input_buffer
                                .selections
                                .iter()
                                .map(|selection| selection.digit_length.max(0))
                                .sum();
                        }
                        return false;
                    }
                    if consumed == total_selection_digits
                        && syllables.len() == context.input_buffer.selections.len()
                        && selected_pinyin != syllables.join("")
                    {
                        context.input_buffer.selections.clear();
                        context.input_buffer.digit_sequence =
                            context.input_buffer.digit_sequence[consumed..].to_string();
                        context.input_buffer.consumed_count = 0;
                        context.state_machine.enter_input();
                        return false;
                    }
                }
                if !syllables.is_empty()
                    && _candidate_text_length < syllables.len()
                    && !context.input_buffer.selections.is_empty()
                {
                    let last = context.input_buffer.selections.last().cloned();
                    if let Some(last) = last {
                        context.input_buffer.selections = vec![last];
                        context.input_buffer.consumed_count =
                            context.input_buffer.selections[0].digit_length;
                    }
                }
                false
            }
            RouteType::Apostrophe => self.handle_apostrophe(context, candidate_pinyin),
        }
    }

    fn handle_apostrophe(
        &mut self,
        context: &mut RightCommitContext,
        candidate_pinyin: Option<&str>,
    ) -> bool {
        let Some(candidate) = candidate_pinyin else {
            return false;
        };
        let syllables = crate::right_commit_utils::parse_syllables(candidate);
        if syllables.len() < context.input_buffer.selections.len() {
            let remaining: Vec<_> = context
                .input_buffer
                .selections
                .iter()
                .skip(syllables.len())
                .cloned()
                .collect();
            let selection_digits: String = remaining
                .iter()
                .filter_map(|selection| {
                    crate::right_commit_utils::pinyin_to_digit_code(&selection.pinyin)
                })
                .collect();
            let unassigned = context.input_buffer.unassigned().to_string();
            let mut digits = selection_digits.clone();
            digits.push_str(&unassigned);
            context.input_buffer = T9Buffer::new(&digits);
            context.input_buffer.consumed_count = remaining
                .iter()
                .map(|selection| selection.digit_length.max(0))
                .sum();
            context.input_buffer.selections = remaining;
            context.left_column_locked = true;
            context.separator_consumed_digits = Some(selection_digits);
            context.state_machine.enter_input();
            return false;
        }
        let unassigned = context.input_buffer.unassigned().to_string();
        let unassigned_len = unassigned.len();
        let covered = context.input_buffer.selections.len().min(syllables.len());
        let mut consumed_from_unassigned = 0usize;
        let mut remaining_digits = unassigned.as_str();
        let remaining_syllables = &syllables[covered..];
        for (index, syllable) in remaining_syllables.iter().enumerate() {
            let Some(code) = crate::right_commit_utils::pinyin_to_digit_code(syllable) else {
                break;
            };
            if remaining_digits.starts_with(&code) {
                consumed_from_unassigned += code.len();
                remaining_digits = &remaining_digits[code.len()..];
                continue;
            }
            let max_len = code.len().min(remaining_digits.len());
            let common =
                if code.len() > remaining_digits.len() || index + 1 == remaining_syllables.len() {
                    1
                } else {
                    (1..=max_len)
                        .rev()
                        .find(|length| remaining_digits[..*length] == code[..*length])
                        .unwrap_or(0)
                };
            if common == 0 {
                break;
            }
            consumed_from_unassigned += common;
            remaining_digits = &remaining_digits[common..];
        }
        let aligned = syllables.len() != context.input_buffer.selections.len()
            && crate::right_commit_utils::is_full_commit_by_jianpin_alignment(
                &context
                    .input_buffer
                    .selections
                    .iter()
                    .map(|selection| selection.pinyin.as_str())
                    .collect::<String>(),
                &syllables,
            );
        if aligned || consumed_from_unassigned >= unassigned_len {
            context.input_buffer = T9Buffer::default();
            context.state_machine.enter_idle();
            return true;
        }
        if consumed_from_unassigned > 0 && !remaining_digits.is_empty() {
            context.input_buffer = T9Buffer::new(remaining_digits);
            context.state_machine.enter_input();
            return false;
        }
        if let Some(selected) = context.state_machine.selected_option().cloned() {
            let candidate_pinyin_text = syllables.join("");
            if candidate_pinyin_text.len() < selected.pinyin.len()
                && selected.pinyin.starts_with(&candidate_pinyin_text)
            {
                let suffix = &selected.pinyin[candidate_pinyin_text.len()..];
                if let Some(remaining) = crate::right_commit_utils::pinyin_to_digit_code(suffix) {
                    context.input_buffer = T9Buffer::new(&remaining);
                    context.input_buffer.selections.clear();
                    context.state_machine.enter_input();
                    return false;
                }
            }
        }
        false
    }

    fn handle_digit_segment(
        &mut self,
        context: &mut RightCommitContext,
        candidate_pinyin: Option<&str>,
        rime_consumed_digits: i32,
    ) -> bool {
        let unassigned_len = context.input_buffer.unassigned().len();
        if unassigned_len == 0 {
            return false;
        }
        if !context.input_buffer.separator_positions.is_empty()
            && let Some(candidate) = candidate_pinyin
        {
            let syllables = crate::right_commit_utils::parse_syllables(candidate);
            let mut segments = Vec::new();
            let mut start = 0usize;
            for &position in &context.input_buffer.separator_positions {
                let position = position.max(0) as usize;
                if position > start && position <= context.input_buffer.digit_sequence.len() {
                    segments.push(&context.input_buffer.digit_sequence[start..position]);
                    start = position;
                }
            }
            if start < context.input_buffer.digit_sequence.len() {
                segments.push(&context.input_buffer.digit_sequence[start..]);
            }
            if segments.len() == syllables.len() {
                let mut consumed = 0usize;
                for (syllable, segment) in syllables.iter().zip(segments) {
                    let Some(code) = crate::right_commit_utils::pinyin_to_digit_code(syllable)
                    else {
                        break;
                    };
                    let match_len = code.len().min(segment.len());
                    let common = (1..=match_len)
                        .rev()
                        .find(|length| segment.starts_with(&code[..*length]))
                        .unwrap_or(0);
                    if common == 0 {
                        break;
                    }
                    consumed += common;
                }
                if consumed >= unassigned_len {
                    context.input_buffer = T9Buffer::default();
                    context.state_machine.enter_idle();
                    return true;
                }
                if consumed > 0 {
                    context.input_buffer.consumed_count += consumed as i32;
                    context.state_machine.enter_input();
                    return false;
                }
            }
        }
        let consumed = if rime_consumed_digits >= 0 {
            (rime_consumed_digits as usize).min(unassigned_len)
        } else if let Some(candidate_pinyin) = candidate_pinyin {
            let alignment = SyllableAlignment::from_candidate_pinyin(Some(candidate_pinyin));
            alignment
                .align_with_buffer(&context.input_buffer)
                .unassigned_consumed
        } else {
            first_syllable_options(context.input_buffer.unassigned(), 1)
                .first()
                .map_or(0, |option| option.digit_length.max(0) as usize)
        };
        if consumed == 0 {
            return false;
        }
        if consumed >= unassigned_len {
            context.input_buffer = T9Buffer::default();
            context.state_machine.enter_idle();
            return true;
        }
        context.input_buffer.consumed_count += consumed as i32;
        context.state_machine.enter_input();
        false
    }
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
    prev_selected_option: &crate::buffer::SyllableOption,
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
