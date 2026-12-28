use crate::buffer::{SyllableOption, T9Buffer};
use crate::right_commit_handler::{RightCommitContext, T9RightCommitHandler};
use crate::right_commit_utils::compute_consumed_digits_from_pinyin;
use crate::state_machine::T9State;
use crate::string_utils::drop_prefix;
use crate::syllable_alignment::SyllableAlignment;

pub struct DigitSegmentStrategy;

impl DigitSegmentStrategy {
    pub fn handle(
        owner: &T9RightCommitHandler,
        ctx: &mut RightCommitContext,
        remaining_digits: &str,
        prev_opt: Option<&SyllableOption>,
        prev_digits: Option<&str>,
        prev_confirmed: &str,
    ) -> bool {
        let buf = ctx.input_buffer.clone();
        let segment = buf.unassigned().to_string();
        let mut consumed_count = segment.len() as i32 - remaining_digits.len() as i32;
        if consumed_count < 0 {
            consumed_count = 0;
        }
        let mut locked_digits = 0i32;
        if prev_opt.is_some() && !buf.selections.is_empty() {
            locked_digits = prev_digits.map_or(segment.len() as i32, |digits| digits.len() as i32);
        }
        let max_consumable = segment.len() as i32 - locked_digits;
        if max_consumable <= 0 {
            if consumed_count > 0 {
                owner.clear_and_enter_idle(ctx);
                return true;
            }
            ctx.left_column_locked = false;
            let history = ctx.state_machine.selection_history().to_vec();
            ctx.state_machine.restore_from(
                if prev_opt.is_some() {
                    T9State::Selection
                } else {
                    T9State::Input
                },
                prev_opt.cloned(),
                prev_digits.map(ToString::to_string),
                "",
                history,
            );
            return false;
        }
        if consumed_count > max_consumable {
            consumed_count = max_consumable;
        }
        let remaining = drop_prefix(&segment, consumed_count);
        if remaining.is_empty() {
            ctx.input_buffer = T9Buffer::default();
        } else {
            ctx.input_buffer = T9Buffer {
                digit_sequence: buf.digit_sequence.clone(),
                selections: Vec::new(),
                consumed_count: buf.consumed_count + consumed_count,
                total_digits_entered: buf.total_digits_entered,
                separator_positions: Vec::new(),
            };
        }
        ctx.left_column_locked = false;
        if ctx.input_buffer.is_empty() {
            ctx.transition_to_idle();
            return true;
        }
        owner.restore_prev_state(ctx, prev_opt, prev_digits, prev_confirmed)
    }
}

/// 计算 DigitSegment 路径应消费的数字位数。
pub fn compute_consumed_count(
    buffer: &T9Buffer,
    candidate_pinyin: Option<&str>,
    rime_consumed_digits: i32,
) -> i32 {
    let segment = buffer.unassigned();
    if segment.is_empty() {
        return 0;
    }
    if rime_consumed_digits > 0 {
        return rime_consumed_digits.min(segment.len() as i32);
    }
    let alignment = SyllableAlignment::from_candidate_pinyin(candidate_pinyin);
    let mut consumed = alignment.align_with_buffer(buffer).digits_consumed;
    if consumed > 0
        && consumed < segment.len()
        && buffer.has_separator()
        && alignment.syllable_count() == buffer.separator_positions.len() + 1
    {
        let mut segments = Vec::new();
        let mut start = 0usize;
        for position in &buffer.separator_positions {
            let position = (*position).max(0) as usize;
            if position >= start && position <= segment.len() {
                segments.push(&segment[start..position]);
                start = position;
            }
        }
        segments.push(&segment[start..]);
        let mut total = 0usize;
        let mut all_match = true;
        for (index, syllable) in alignment.syllables.iter().enumerate() {
            let Some(part) = segments.get(index) else {
                all_match = false;
                break;
            };
            let count = compute_consumed_digits_from_pinyin(part, Some(syllable)).consumed_digits;
            if count == 0 {
                all_match = false;
                break;
            }
            total += count;
        }
        if all_match && total == segment.len() {
            consumed = segment.len();
        }
    }
    consumed as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rime_consumed_has_priority() {
        let buffer = T9Buffer::new("96636");
        assert_eq!(compute_consumed_count(&buffer, Some("yongdong"), 5), 5);
        assert_eq!(compute_consumed_count(&buffer, Some("yongdong"), 99), 5);
    }

    #[test]
    fn pinyin_alignment_consumes_prefix() {
        let buffer = T9Buffer::new("54482");
        assert_eq!(compute_consumed_count(&buffer, Some("ji"), 0), 2);
    }

    #[test]
    fn separator_segments_can_match_fully() {
        let mut buffer = T9Buffer::new("543");
        buffer.separator_positions = vec![1];
        assert_eq!(compute_consumed_count(&buffer, Some("jia ge"), 0), 3);
    }
}
