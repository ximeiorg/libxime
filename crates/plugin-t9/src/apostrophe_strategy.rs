//! Apostrophe 右选策略：selections 与 unassigned 均非空时的消费路径。

use crate::buffer::{SyllableOption, T9Buffer};
use crate::pinyin_map::pinyin_to_digit_code;
use crate::right_commit_handler::{RightCommitContext, T9RightCommitHandler};
use crate::right_commit_utils::should_full_commit_in_selection;
use crate::string_utils::{count_letters_opt, drop_prefix, take_prefix};
use crate::syllable_alignment::SyllableAlignment;

pub struct ApostropheStrategy;

impl ApostropheStrategy {
    #[allow(clippy::too_many_arguments)]
    pub fn handle(
        &self,
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        remaining_digits: &str,
        alignment: &SyllableAlignment,
        candidate_pinyin: Option<&str>,
        prev_opt: Option<&SyllableOption>,
        prev_digits: Option<&str>,
        prev_confirmed_pinyin: &str,
    ) -> bool {
        let buf = ctx.input_buffer.clone();
        let confirmed_pinyin = buf.selected_pinyin();
        if let Some(prev_opt) = prev_opt
            && T9RightCommitHandler::is_letter_buffer_selection(&confirmed_pinyin, Some(prev_opt))
        {
            return self.handle_branch1(
                owner,
                ctx,
                &buf,
                remaining_digits,
                alignment,
                candidate_pinyin,
                prev_opt,
                prev_digits,
                prev_confirmed_pinyin,
            );
        }
        let required_syllables = buf.selections.len() + usize::from(!buf.unassigned().is_empty());
        let can_cover_all = alignment.syllables.len() >= required_syllables;
        if remaining_digits.is_empty() && !can_cover_all {
            ctx.input_buffer = owner.remove_consumed_selections(ctx, &buf, &buf.selected_pinyin());
            ctx.left_column_locked = false;
            return owner.restore_prev_state(ctx, prev_opt, prev_digits, prev_confirmed_pinyin);
        }
        if remaining_digits.is_empty() {
            ctx.transition_to_idle();
            return true;
        }
        if can_cover_all {
            return Self::handle_can_cover_all(owner, ctx, &buf, remaining_digits, alignment);
        }
        self.handle_partial_consume(owner, ctx, &buf, remaining_digits, alignment)
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_branch1(
        &self,
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        buf: &T9Buffer,
        remaining_digits: &str,
        alignment: &SyllableAlignment,
        candidate_pinyin: Option<&str>,
        prev_opt: &SyllableOption,
        prev_digits: Option<&str>,
        prev_confirmed_pinyin: &str,
    ) -> bool {
        let selected_pinyin = prev_opt.pinyin.clone();
        let confirmed_pinyin = buf.selected_pinyin();
        let non_selected_pinyin =
            T9RightCommitHandler::non_selected_pinyin(&confirmed_pinyin, prev_opt);
        let candidate_letter_count = count_letters_opt(candidate_pinyin);
        let consumed_from_non_selected =
            candidate_letter_count.min(non_selected_pinyin.len() as i32);
        let unconsumed_pinyin = drop_prefix(&non_selected_pinyin, consumed_from_non_selected);
        let required_syllables = buf.selections.len() + usize::from(!buf.unassigned().is_empty());
        let can_cover_all = alignment.syllables.len() >= required_syllables;
        if can_cover_all
            && should_full_commit_in_selection(
                consumed_from_non_selected,
                non_selected_pinyin.len() as i32,
                remaining_digits,
                candidate_pinyin,
                &selected_pinyin,
            )
        {
            owner.clear_and_enter_idle(ctx);
            return true;
        }
        let consumed_non_selected = take_prefix(&non_selected_pinyin, consumed_from_non_selected);
        ctx.input_buffer = owner.remove_consumed_selections(ctx, buf, &consumed_non_selected);
        ctx.left_column_locked = false;
        if try_last_syllable_match(ctx, alignment, prev_opt, prev_digits, &unconsumed_pinyin) {
            return false;
        }
        owner.restore_prev_state(ctx, Some(prev_opt), prev_digits, prev_confirmed_pinyin)
    }

    fn handle_can_cover_all(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        buf: &T9Buffer,
        remaining_digits: &str,
        alignment: &SyllableAlignment,
    ) -> bool {
        let unassigned = buf.unassigned();
        let mut unassigned_covered = false;
        if !alignment.empty() && !unassigned.is_empty() {
            let index = buf.selections.len();
            if let Some(code) = alignment.syllable_codes.get(index)
                && !code.is_empty()
                && code == unassigned
            {
                unassigned_covered = true;
            }
        }
        if unassigned_covered {
            owner.clear_and_enter_idle(ctx);
            return true;
        }
        ctx.input_buffer = buf.with_remaining_digits(remaining_digits, buf);
        ctx.left_column_locked = false;
        ctx.transition_to_input(false);
        ctx.input_buffer.is_empty()
    }

    fn handle_partial_consume(
        &self,
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        buf: &T9Buffer,
        remaining_digits: &str,
        alignment: &SyllableAlignment,
    ) -> bool {
        let comment_syllables = &alignment.syllables;
        let consumed_sel_count = comment_syllables.len();
        if consumed_sel_count > 0
            && !buf.selections.is_empty()
            && is_syllable_initial_match(comment_syllables, &buf.selections, consumed_sel_count)
        {
            apply_partial_consume_and_lock(owner, ctx, buf, &buf.selections, consumed_sel_count);
            return ctx.input_buffer.is_empty();
        }
        ctx.input_buffer = buf.with_remaining_digits(remaining_digits, buf);
        ctx.left_column_locked = false;
        ctx.transition_to_input(false);
        ctx.input_buffer.is_empty()
    }
}

fn try_last_syllable_match(
    ctx: &mut RightCommitContext,
    alignment: &SyllableAlignment,
    prev_opt: &SyllableOption,
    prev_digits: Option<&str>,
    unconsumed_pinyin: &str,
) -> bool {
    if unconsumed_pinyin.is_empty() || alignment.empty() {
        return false;
    }
    let Some(last_syl_code) = alignment.syllable_codes.last() else {
        return false;
    };
    let Some(sel_code) = pinyin_to_digit_code(&prev_opt.pinyin) else {
        return false;
    };
    let sel_digits = prev_digits.unwrap_or("");
    let is_shengmu_match = prev_opt.digit_length == 1
        && !last_syl_code.is_empty()
        && last_syl_code.starts_with(&sel_code)
        && sel_digits.starts_with(&sel_code);
    let is_full_pinyin_match =
        prev_opt.digit_length > 1 && !last_syl_code.is_empty() && *last_syl_code == sel_code;
    if !is_shengmu_match && !is_full_pinyin_match {
        return false;
    }
    let mut new_sels = ctx.input_buffer.selections.clone();
    new_sels.pop();
    ctx.input_buffer = T9Buffer {
        digit_sequence: ctx.input_buffer.digit_sequence.clone(),
        selections: new_sels,
        consumed_count: ctx.input_buffer.consumed_count,
        total_digits_entered: ctx.input_buffer.total_digits_entered,
        separator_positions: Vec::new(),
    };
    ctx.transition_to_input(false);
    true
}

fn is_syllable_initial_match(
    comment_syllables: &[String],
    selections: &[SyllableOption],
    consumed_sel_count: usize,
) -> bool {
    if consumed_sel_count == 0 || consumed_sel_count >= selections.len() {
        return false;
    }
    for index in 0..consumed_sel_count {
        let syllable = &comment_syllables[index];
        let pinyin = &selections[index].pinyin;
        if syllable.is_empty() || pinyin.is_empty() {
            return false;
        }
        if syllable.chars().next() != pinyin.chars().next() {
            return false;
        }
    }
    true
}

fn apply_partial_consume_and_lock(
    owner: &T9RightCommitHandler,
    ctx: &mut RightCommitContext,
    buf: &T9Buffer,
    selections: &[SyllableOption],
    consumed_sel_count: usize,
) {
    let consumed_pinyin: String = selections
        .iter()
        .take(consumed_sel_count)
        .map(|selection| selection.pinyin.as_str())
        .collect();
    ctx.input_buffer = owner.remove_consumed_selections(ctx, buf, &consumed_pinyin);
    if !ctx.input_buffer.selections.is_empty() {
        let remaining_sel_total_len: i32 = ctx
            .input_buffer
            .selections
            .iter()
            .map(|selection| selection.digit_length)
            .sum();
        let start = ctx.input_buffer.consumed_count - remaining_sel_total_len;
        let end = start + remaining_sel_total_len;
        if start >= 0 && end <= ctx.input_buffer.digit_sequence.len() as i32 {
            ctx.separator_consumed_digits =
                Some(ctx.input_buffer.digit_sequence[start as usize..end as usize].to_string());
            ctx.left_column_locked = true;
        } else {
            ctx.left_column_locked = false;
        }
    } else {
        ctx.left_column_locked = false;
    }
    ctx.transition_to_input(false);
}
