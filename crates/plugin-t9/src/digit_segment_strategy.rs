//! 对应 `librime-t9/src/t9_digit_segment_strategy.cc` 的消费位数计算。

use crate::buffer::T9Buffer;
use crate::right_commit_utils::compute_consumed_digits_from_pinyin;
use crate::syllable_alignment::SyllableAlignment;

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
