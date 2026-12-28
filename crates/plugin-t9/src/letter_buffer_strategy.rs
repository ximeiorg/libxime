//! LetterBuffer 右选策略：selections 非空时的消费路径（含 SELECTION 子模式）。

use crate::buffer::{SyllableOption, T9Buffer};
use crate::pinyin_map::{first_syllable_options, pinyin_to_digit_code};
use crate::right_commit_handler::{
    RightCommitContext, T9RightCommitHandler, check_extra_syllable_commit,
};
use crate::right_commit_utils::{
    compute_consumed_digits_from_pinyin, is_all_selected_consumed,
    is_full_commit_by_jianpin_alignment, parse_syllables,
};
use crate::state_machine::T9State;
use crate::string_utils::{
    count_letters_opt, drop_prefix, filter_letters, join_pinyins, take_prefix,
};

pub struct LetterBufferStrategy;

impl LetterBufferStrategy {
    fn is_full_selection_only(
        remaining_digits: &str,
        buf: &T9Buffer,
        syllable_count: usize,
        selection_count: usize,
    ) -> bool {
        remaining_digits.is_empty()
            && !buf.unassigned().is_empty()
            && syllable_count == selection_count
    }

    fn is_extra_syllable_partial(
        remaining_digits: &str,
        buf: &T9Buffer,
        syllable_count: usize,
        selection_count: usize,
    ) -> bool {
        syllable_count > selection_count
            && !buf.unassigned().is_empty()
            && !remaining_digits.is_empty()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn handle(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        remaining_digits: &str,
        candidate_pinyin: Option<&str>,
        candidate_text_length: usize,
        prev_opt: Option<&SyllableOption>,
        prev_digits: Option<&str>,
        prev_confirmed: &str,
        prev_buf: &T9Buffer,
    ) -> bool {
        let buf = ctx.input_buffer.clone();
        let selected_pinyin = buf.selected_pinyin();
        let candidate_syllables = parse_syllables(candidate_pinyin.unwrap_or(""));
        let syllable_count = candidate_syllables.len();
        let selection_count = buf.selections.len();
        if syllable_count == 0 {
            return Self::handle_defensive_no_comment_commit(
                owner,
                ctx,
                candidate_text_length,
                prev_opt,
                prev_digits,
                prev_confirmed,
            );
        }
        let letter_count = count_letters_opt(candidate_pinyin);
        if syllable_count < selection_count
            || (syllable_count == selection_count
                && syllable_count > 0
                && letter_count < selected_pinyin.len() as i32)
        {
            if let Some(prev) = prev_opt {
                if syllable_count > 1
                    && syllable_count < selection_count
                    && selected_pinyin.ends_with(&prev.pinyin)
                {
                    return Self::handle_selection_letter_buffer_commit(
                        owner,
                        ctx,
                        candidate_pinyin,
                        candidate_text_length,
                        letter_count,
                        prev,
                        prev_digits,
                        prev_confirmed,
                        prev_buf,
                    );
                }
                let consumed_len = buf
                    .selections
                    .first()
                    .map_or(syllable_count, |selection| selection.pinyin.len())
                    as i32;
                return Self::handle_selection_prefix_consumed(
                    owner,
                    ctx,
                    &buf,
                    &selected_pinyin,
                    remaining_digits,
                    consumed_len,
                    prev,
                    prev_digits,
                    prev_confirmed,
                );
            }
            let remaining_pinyin = drop_prefix(&selected_pinyin, syllable_count as i32);
            if let Some(remaining_inner) = pinyin_to_digit_code(&remaining_pinyin) {
                let consumed_pinyin = take_prefix(&selected_pinyin, syllable_count as i32);
                ctx.state_machine
                    .remove_consumed_history_entries(&consumed_pinyin);
                ctx.input_buffer = T9Buffer::new(&remaining_inner);
                ctx.left_column_locked = false;
                return owner.restore_prev_state(ctx, None, prev_digits, "");
            }
        }
        if let Some(prev) = prev_opt
            && selected_pinyin.ends_with(&prev.pinyin)
        {
            if Self::is_full_selection_only(remaining_digits, &buf, syllable_count, selection_count)
                || Self::is_extra_syllable_partial(
                    remaining_digits,
                    &buf,
                    syllable_count,
                    selection_count,
                )
            {
                let consumed_len = selected_pinyin.len() as i32;
                return Self::handle_selection_prefix_consumed(
                    owner,
                    ctx,
                    &buf,
                    &selected_pinyin,
                    remaining_digits,
                    consumed_len,
                    prev,
                    prev_digits,
                    prev_confirmed,
                );
            }
            return Self::handle_selection_letter_buffer_commit(
                owner,
                ctx,
                candidate_pinyin,
                candidate_text_length,
                letter_count,
                prev,
                prev_digits,
                prev_confirmed,
                prev_buf,
            );
        }
        owner.clear_and_enter_idle(ctx);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_selection_prefix_consumed(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        buf: &T9Buffer,
        selected_pinyin: &str,
        remaining_digits: &str,
        consumed_pinyin_len: i32,
        prev_opt: &SyllableOption,
        prev_digits: Option<&str>,
        prev_confirmed: &str,
    ) -> bool {
        let consumed_pinyin = take_prefix(selected_pinyin, consumed_pinyin_len);
        let prev_opt_start_pos = selected_pinyin.len() as i32 - prev_opt.pinyin.len() as i32;
        if (consumed_pinyin.len() as i32) < prev_opt.pinyin.len() as i32
            && prev_opt.pinyin.starts_with(&consumed_pinyin)
            && consumed_pinyin_len > prev_opt_start_pos
        {
            let remaining_pinyin = drop_prefix(selected_pinyin, consumed_pinyin_len);
            if let Some(remaining_inner) = pinyin_to_digit_code(&remaining_pinyin) {
                ctx.input_buffer = T9Buffer::new(&remaining_inner);
                ctx.left_column_locked = false;
                ctx.transition_to_input(false);
                return false;
            }
        }
        if !remaining_digits.is_empty() {
            let mut consumed_digit_count =
                buf.digit_sequence.len() as i32 - remaining_digits.len() as i32;
            let sel_total = buf.selections_digit_length();
            if sel_total > 0 && buf.consumed_count > sel_total {
                let sel_offset = buf.consumed_count - sel_total;
                consumed_digit_count -= sel_offset;
                if consumed_digit_count < 0 {
                    consumed_digit_count = 0;
                }
            }
            let mut cumulative = 0i32;
            let mut cut_index = 0usize;
            for (index, selection) in buf.selections.iter().enumerate() {
                if cumulative < consumed_digit_count {
                    cumulative += selection.digit_length;
                    cut_index = index + 1;
                } else {
                    break;
                }
            }
            let remaining_sels = buf.selections[cut_index.min(buf.selections.len())..].to_vec();
            if !remaining_sels.is_empty() {
                let new_consumed: i32 = remaining_sels
                    .iter()
                    .map(|selection| selection.digit_length)
                    .sum();
                ctx.input_buffer = T9Buffer {
                    digit_sequence: remaining_digits.to_string(),
                    selections: remaining_sels.clone(),
                    consumed_count: new_consumed,
                    total_digits_entered: remaining_digits.len() as i32,
                    separator_positions: Vec::new(),
                };
                ctx.left_column_locked = false;
                let last_sel = remaining_sels
                    .last()
                    .cloned()
                    .unwrap_or_else(|| SyllableOption::new("", 1));
                let start = (new_consumed - last_sel.digit_length).max(0) as usize;
                let sel_digits = remaining_digits.get(start..).unwrap_or("").to_string();
                let history = ctx.state_machine.selection_history().to_vec();
                let new_history = if cut_index <= history.len() {
                    history[cut_index..].to_vec()
                } else {
                    Vec::new()
                };
                ctx.state_machine.restore_from(
                    T9State::Selection,
                    Some(last_sel),
                    Some(sel_digits),
                    "",
                    new_history,
                );
                ctx.sync_buffer_to_rime();
            } else {
                ctx.input_buffer = T9Buffer::new(remaining_digits);
                ctx.left_column_locked = false;
                ctx.transition_to_input(false);
            }
            return false;
        }
        ctx.input_buffer = owner.remove_consumed_selections(ctx, buf, &consumed_pinyin);
        ctx.left_column_locked = false;
        if ctx.input_buffer.selections.is_empty() {
            ctx.transition_to_input(false);
            return false;
        }
        owner.restore_prev_state(ctx, Some(prev_opt), prev_digits, prev_confirmed)
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_selection_letter_buffer_commit(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        candidate_pinyin: Option<&str>,
        candidate_text_length: usize,
        letter_count: i32,
        prev_opt: &SyllableOption,
        prev_digits: Option<&str>,
        prev_confirmed: &str,
        _prev_buf: &T9Buffer,
    ) -> bool {
        let buf = ctx.input_buffer.clone();
        let selected_pinyin = buf.selected_pinyin();
        let comment_syllables = parse_syllables(candidate_pinyin.unwrap_or(""));
        let has_syllable_boundaries = comment_syllables.len() > 1;
        let history = ctx.state_machine.selection_history().to_vec();
        let is_full_commit_without_boundaries = !has_syllable_boundaries
            && !history.is_empty()
            && join_pinyins(&history) == selected_pinyin
            && candidate_text_length > 0
            && candidate_text_length >= history.len();
        let is_jianpin_aligned = has_syllable_boundaries
            && candidate_text_length > 0
            && candidate_text_length >= comment_syllables.len()
            && is_full_commit_by_jianpin_alignment(&selected_pinyin, &comment_syllables);
        let non_selected_part =
            T9RightCommitHandler::non_selected_pinyin(&selected_pinyin, prev_opt);
        let is_full_commit = (has_syllable_boundaries
            && candidate_text_length > 0
            && candidate_text_length >= comment_syllables.len()
            && (non_selected_part.is_empty()
                || is_all_selected_consumed(&selected_pinyin, &comment_syllables, &history)
                || is_jianpin_aligned))
            || is_full_commit_without_boundaries;
        if is_full_commit {
            owner.clear_and_enter_idle(ctx);
            return true;
        }
        if non_selected_part.is_empty() {
            return owner.restore_prev_state(ctx, Some(prev_opt), prev_digits, prev_confirmed);
        }
        if has_syllable_boundaries && candidate_text_length > 0 {
            let last_syl = comment_syllables.last().cloned().unwrap_or_default();
            let last_initial = last_syl.chars().next().map(|c| c.to_string());
            let opt_initial = prev_opt.pinyin.chars().next().map(|c| c.to_string());
            let last_initial_code = last_initial.and_then(|initial| pinyin_to_digit_code(&initial));
            let opt_initial_code = opt_initial.and_then(|initial| pinyin_to_digit_code(&initial));
            let would_trigger_shengmu = last_initial_code.is_some()
                && opt_initial_code.is_some()
                && last_initial_code == opt_initial_code;
            if !would_trigger_shengmu || has_syllable_boundaries {
                let non_selected_syllables = comment_syllables.clone();
                if !non_selected_syllables.is_empty() {
                    let consumed_selections = non_selected_syllables.len();
                    let mut non_selected_history = history.clone();
                    non_selected_history.pop();
                    if consumed_selections >= non_selected_history.len() {
                        let commit_check = check_extra_syllable_commit(
                            &comment_syllables,
                            buf.selections.len(),
                            prev_opt,
                            !buf.unassigned().is_empty(),
                            candidate_text_length,
                        );
                        if commit_check.is_full_commit {
                            owner.clear_and_enter_idle(ctx);
                            return true;
                        }
                        ctx.input_buffer =
                            owner.remove_consumed_selections(ctx, &buf, &non_selected_part);
                        ctx.left_column_locked = false;
                        if consumed_selections > non_selected_history.len()
                            && !commit_check.last_syl_covers_prev_opt
                            && buf.unassigned().is_empty()
                        {
                            let mut unconsumed_from_prev_opt =
                                prev_opt.digit_length - commit_check.covered_prefix_len as i32;
                            if unconsumed_from_prev_opt < 0 {
                                unconsumed_from_prev_opt = 0;
                            }
                            let mut new_consumed = buf.consumed_count - unconsumed_from_prev_opt;
                            if new_consumed < 0 {
                                new_consumed = 0;
                            }
                            ctx.input_buffer = T9Buffer {
                                digit_sequence: buf.digit_sequence.clone(),
                                selections: Vec::new(),
                                consumed_count: new_consumed,
                                total_digits_entered: buf.total_digits_entered,
                                separator_positions: Vec::new(),
                            };
                            ctx.left_column_locked = false;
                            ctx.transition_to_input(false);
                            return false;
                        }
                        return owner.restore_prev_state(
                            ctx,
                            Some(prev_opt),
                            prev_digits,
                            prev_confirmed,
                        );
                    }
                    let consumed_pinyin: String = non_selected_history
                        .iter()
                        .take(consumed_selections)
                        .map(|selection| selection.pinyin.as_str())
                        .collect();
                    ctx.input_buffer =
                        owner.remove_consumed_selections(ctx, &buf, &consumed_pinyin);
                    let remaining_pinyin_str =
                        drop_prefix(&non_selected_part, consumed_pinyin.len() as i32);
                    ctx.left_column_locked = false;
                    return owner.restore_prev_state(
                        ctx,
                        Some(prev_opt),
                        prev_digits,
                        &remaining_pinyin_str,
                    );
                }
            }
        }
        let Some(non_selected_digits) = pinyin_to_digit_code(&non_selected_part) else {
            owner.clear_and_enter_idle(ctx);
            return true;
        };
        let consumed_count = Self::compute_selection_consumed_count(
            has_syllable_boundaries,
            candidate_text_length,
            &comment_syllables,
            letter_count,
            prev_opt,
            &non_selected_digits,
            candidate_pinyin,
        );
        if consumed_count >= non_selected_digits.len() as i32 {
            return Self::handle_consumed_all_non_selected(
                owner,
                ctx,
                has_syllable_boundaries,
                candidate_text_length,
                &comment_syllables,
                candidate_pinyin,
                prev_opt,
                prev_digits,
                &non_selected_part,
                consumed_count,
            );
        }
        if consumed_count > 0 {
            return Self::handle_partial_consumed_non_selected(
                owner,
                ctx,
                consumed_count,
                &non_selected_part,
                &non_selected_digits,
                prev_opt,
                prev_digits,
                prev_confirmed,
            );
        }
        owner.clear_and_enter_idle(ctx);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_selection_consumed_count(
        has_syllable_boundaries: bool,
        candidate_text_length: usize,
        comment_syllables: &[String],
        letter_count: i32,
        prev_opt: &SyllableOption,
        non_selected_digits: &str,
        candidate_pinyin: Option<&str>,
    ) -> i32 {
        if has_syllable_boundaries
            && candidate_text_length > 0
            && comment_syllables.len() > candidate_text_length
        {
            let mut consumed = 0i32;
            let limit = candidate_text_length.min(comment_syllables.len());
            for syllable in comment_syllables.iter().take(limit) {
                if let Some(code) = pinyin_to_digit_code(syllable) {
                    consumed += code.len() as i32;
                }
            }
            return consumed;
        }
        let candidate_non_selected_letters = letter_count - prev_opt.pinyin.len() as i32;
        if candidate_non_selected_letters >= 1
            && candidate_non_selected_letters <= non_selected_digits.len() as i32
        {
            if has_syllable_boundaries
                && candidate_non_selected_letters >= non_selected_digits.len() as i32
            {
                let non_selected_syllables: Vec<String> = if !comment_syllables.is_empty()
                    && comment_syllables.last() == Some(&prev_opt.pinyin)
                {
                    comment_syllables[..comment_syllables.len() - 1].to_vec()
                } else {
                    comment_syllables.to_vec()
                };
                let total_syllable_digits: i32 = non_selected_syllables
                    .iter()
                    .filter_map(|syllable| pinyin_to_digit_code(syllable))
                    .map(|code| code.len() as i32)
                    .sum();
                if total_syllable_digits > non_selected_digits.len() as i32 {
                    return compute_consumed_digits_from_pinyin(
                        non_selected_digits,
                        candidate_pinyin,
                    )
                    .consumed_digits as i32;
                }
                return candidate_non_selected_letters;
            }
            return candidate_non_selected_letters;
        }
        compute_consumed_digits_from_pinyin(non_selected_digits, candidate_pinyin).consumed_digits
            as i32
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_consumed_all_non_selected(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        has_syllable_boundaries: bool,
        candidate_text_length: usize,
        comment_syllables: &[String],
        candidate_pinyin: Option<&str>,
        prev_opt: &SyllableOption,
        prev_digits: Option<&str>,
        non_selected_part: &str,
        _consumed_count: i32,
    ) -> bool {
        let buf = ctx.input_buffer.clone();
        let selected_pinyin = buf.selected_pinyin();
        let history = ctx.state_machine.selection_history().to_vec();
        if has_syllable_boundaries
            && candidate_text_length >= comment_syllables.len()
            && comment_syllables.len() >= history.len()
        {
            let candidate_clean = filter_letters(candidate_pinyin.unwrap_or(""));
            if !candidate_clean.is_empty() {
                let candidate_digit_code = pinyin_to_digit_code(&candidate_clean);
                let full_buffer_digit_code = pinyin_to_digit_code(&selected_pinyin);
                if candidate_digit_code.is_some()
                    && full_buffer_digit_code.is_some()
                    && candidate_digit_code == full_buffer_digit_code
                {
                    owner.clear_and_enter_idle(ctx);
                    return true;
                }
                if let Some(last_syl) = comment_syllables.last() {
                    let last_syl_code = pinyin_to_digit_code(last_syl);
                    let sel_code = pinyin_to_digit_code(&prev_opt.pinyin);
                    let is_exact =
                        last_syl_code.is_some() && sel_code.is_some() && last_syl_code == sel_code;
                    let is_abbrev = prev_opt.digit_length == 1
                        && last_syl_code.is_some()
                        && sel_code.is_some()
                        && (last_syl_code.as_deref().is_some_and(|code| {
                            sel_code.as_deref().is_some_and(|sel| code.starts_with(sel))
                        }) || sel_code.as_deref().is_some_and(|sel| {
                            last_syl_code
                                .as_deref()
                                .is_some_and(|code| sel.starts_with(code))
                        }));
                    if is_exact || is_abbrev {
                        owner.clear_and_enter_idle(ctx);
                        return true;
                    }
                }
            }
        }
        if Self::try_shengmu_fallback(
            owner,
            ctx,
            has_syllable_boundaries,
            comment_syllables,
            prev_opt,
            prev_digits,
            non_selected_part,
        ) {
            return false;
        }
        ctx.input_buffer = owner.remove_consumed_selections(ctx, &buf, non_selected_part);
        ctx.left_column_locked = false;
        owner.restore_prev_state(ctx, Some(prev_opt), prev_digits, "")
    }

    fn try_shengmu_fallback(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        has_syllable_boundaries: bool,
        comment_syllables: &[String],
        prev_opt: &SyllableOption,
        prev_digits: Option<&str>,
        non_selected_part: &str,
    ) -> bool {
        if !has_syllable_boundaries || comment_syllables.is_empty() {
            return false;
        }
        let buf = ctx.input_buffer.clone();
        let Some(last_syl) = comment_syllables.last() else {
            return false;
        };
        let Some(sel_digits) = prev_digits else {
            return false;
        };
        let last_initial = last_syl.chars().next().map(|c| c.to_string());
        let opt_initial = prev_opt.pinyin.chars().next().map(|c| c.to_string());
        let initial_code = last_initial.and_then(|initial| pinyin_to_digit_code(&initial));
        let opt_initial_code = opt_initial.and_then(|initial| pinyin_to_digit_code(&initial));
        let (Some(initial_code), Some(opt_initial_code)) = (initial_code, opt_initial_code) else {
            return false;
        };
        if initial_code != opt_initial_code
            || !sel_digits.starts_with(&initial_code)
            || sel_digits.len() <= initial_code.len()
        {
            return false;
        }
        let remaining_from_selected = drop_prefix(sel_digits, initial_code.len() as i32);
        ctx.input_buffer = owner.remove_consumed_selections(ctx, &buf, non_selected_part);
        if !ctx.input_buffer.selections.is_empty() {
            let mut new_sels = ctx.input_buffer.selections.clone();
            new_sels.pop();
            ctx.input_buffer = T9Buffer {
                digit_sequence: ctx.input_buffer.digit_sequence.clone(),
                selections: new_sels,
                consumed_count: ctx.input_buffer.consumed_count,
                total_digits_entered: ctx.input_buffer.total_digits_entered,
                separator_positions: Vec::new(),
            };
        }
        ctx.input_buffer = T9Buffer::new(&remaining_from_selected);
        ctx.left_column_locked = false;
        ctx.transition_to_input(false);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn handle_partial_consumed_non_selected(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        consumed_count: i32,
        non_selected_part: &str,
        non_selected_digits: &str,
        prev_opt: &SyllableOption,
        prev_digits: Option<&str>,
        prev_confirmed: &str,
    ) -> bool {
        let remaining_pinyin_str =
            if !prev_confirmed.is_empty() && non_selected_part == prev_confirmed {
                let total_digits = pinyin_to_digit_code(prev_confirmed)
                    .map_or(prev_confirmed.len() as i32, |code| code.len() as i32);
                let remaining_digits = total_digits - consumed_count;
                if remaining_digits <= 0 {
                    String::new()
                } else {
                    let chars: Vec<char> = prev_confirmed.chars().collect();
                    let take = remaining_digits.max(0) as usize;
                    let start = chars.len().saturating_sub(take);
                    chars[start..].iter().collect()
                }
            } else {
                drop_prefix(non_selected_digits, consumed_count)
            };
        let consumed_pinyin = take_prefix(non_selected_part, consumed_count);
        let buf = ctx.input_buffer.clone();
        ctx.input_buffer = owner.remove_consumed_selections(ctx, &buf, &consumed_pinyin);
        ctx.left_column_locked = false;
        owner.restore_prev_state(ctx, Some(prev_opt), prev_digits, &remaining_pinyin_str)
    }

    fn handle_defensive_no_comment_commit(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        candidate_text_length: usize,
        prev_opt: Option<&SyllableOption>,
        prev_digits: Option<&str>,
        prev_confirmed: &str,
    ) -> bool {
        let buf = ctx.input_buffer.clone();
        let selected_pinyin = buf.selected_pinyin();
        if let Some(prev) = prev_opt
            && selected_pinyin.ends_with(&prev.pinyin)
        {
            let history = ctx.state_machine.selection_history().to_vec();
            if !history.is_empty()
                && join_pinyins(&history) == selected_pinyin
                && candidate_text_length > 0
                && candidate_text_length >= history.len()
            {
                owner.clear_and_enter_idle(ctx);
                return true;
            }
            let non_selected_part =
                T9RightCommitHandler::non_selected_pinyin(&selected_pinyin, prev);
            let selected_digits = prev_digits.unwrap_or("");
            if !non_selected_part.is_empty()
                && !selected_digits.is_empty()
                && let Some(non_selected_digits) = pinyin_to_digit_code(&non_selected_part)
            {
                let options = first_syllable_options(&non_selected_digits, 1);
                if let Some(first_syl) = options.first()
                    && first_syl.digit_length >= 1
                    && first_syl.digit_length <= non_selected_digits.len() as i32
                {
                    let consumed_pinyin = take_prefix(&non_selected_part, first_syl.digit_length);
                    ctx.input_buffer =
                        owner.remove_consumed_selections(ctx, &buf, &consumed_pinyin);
                    let remaining_after_consume = format!(
                        "{}{}",
                        drop_prefix(&non_selected_digits, first_syl.digit_length),
                        selected_digits
                    );
                    if remaining_after_consume != selected_digits {
                        ctx.input_buffer = T9Buffer::new(&remaining_after_consume);
                    }
                    ctx.left_column_locked = false;
                    return owner.restore_prev_state(ctx, Some(prev), prev_digits, prev_confirmed);
                }
            }
        }
        if let Some(digits) = pinyin_to_digit_code(&selected_pinyin) {
            let options = first_syllable_options(&digits, 1);
            let consumed_digit_count = options.first().map_or(0, |option| option.digit_length);
            if consumed_digit_count >= 1 && consumed_digit_count < digits.len() as i32 {
                let remaining = drop_prefix(&digits, consumed_digit_count);
                ctx.input_buffer = T9Buffer::new(&remaining);
                ctx.left_column_locked = false;
                return owner.restore_prev_state(ctx, prev_opt, prev_digits, prev_confirmed);
            }
        }
        owner.clear_and_enter_idle(ctx);
        true
    }
}
