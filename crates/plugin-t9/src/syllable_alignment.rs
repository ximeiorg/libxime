//! 音节与 T9Buffer 对齐，对应 `librime-t9/src/t9_syllable_alignment.{h,cc}`。

use crate::buffer::T9Buffer;
use crate::right_commit_utils::{parse_syllables, pinyin_to_digit_code};

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum MatchType {
    #[default]
    None,
    Full,
    Prefix,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct AlignmentResult {
    pub selections_consumed: usize,
    pub digits_consumed: usize,
    pub unassigned_consumed: usize,
    pub covers_all_selections: bool,
    pub covers_unassigned: bool,
    pub last_match_type: MatchType,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyllableAlignment {
    pub syllables: Vec<String>,
    pub syllable_codes: Vec<String>,
    pub total_digit_length: usize,
}

impl SyllableAlignment {
    pub fn from_candidate_pinyin(candidate_pinyin: Option<&str>) -> Self {
        let Some(candidate_pinyin) = candidate_pinyin.filter(|value| !value.is_empty()) else {
            return Self::default();
        };
        let syllables = parse_syllables(candidate_pinyin);
        let syllable_codes: Vec<String> = syllables
            .iter()
            .map(|syllable| pinyin_to_digit_code(syllable).unwrap_or_default())
            .collect();
        let total_digit_length = syllable_codes.iter().map(String::len).sum();
        Self {
            syllables,
            syllable_codes,
            total_digit_length,
        }
    }

    pub fn empty(&self) -> bool {
        self.syllables.is_empty()
    }

    pub fn syllable_count(&self) -> usize {
        self.syllables.len()
    }

    pub fn align_with_buffer(&self, buffer: &T9Buffer) -> AlignmentResult {
        let mut result = AlignmentResult::default();
        if self.syllables.is_empty() {
            return result;
        }

        let mut syllable_index = 0usize;
        for selection in &buffer.selections {
            if syllable_index >= self.syllable_count() {
                break;
            }
            let syllable_code = &self.syllable_codes[syllable_index];
            if syllable_code.is_empty() {
                break;
            }
            let Some(selection_code) = pinyin_to_digit_code(&selection.pinyin) else {
                break;
            };
            if selection_code.is_empty() {
                break;
            }
            let match_type = if *syllable_code == selection_code {
                MatchType::Full
            } else if (syllable_code.len() < selection_code.len()
                && selection_code.starts_with(syllable_code))
                || (selection_code.len() < syllable_code.len()
                    && syllable_code.starts_with(&selection_code))
            {
                MatchType::Prefix
            } else {
                MatchType::None
            };
            if match_type == MatchType::None {
                break;
            }
            result.selections_consumed += 1;
            result.digits_consumed += selection.digit_length.max(0) as usize;
            result.last_match_type = match_type;
            syllable_index += 1;
        }
        result.covers_all_selections = result.selections_consumed == buffer.selections.len();

        let mut remaining = buffer.unassigned().to_string();
        let unassigned_len = remaining.len();
        let mut phase2_ran = false;
        while syllable_index < self.syllable_count() {
            phase2_ran = true;
            if remaining.is_empty() {
                break;
            }
            let syllable_code = &self.syllable_codes[syllable_index];
            if syllable_code.is_empty() {
                break;
            }
            if remaining.starts_with(syllable_code) {
                result.digits_consumed += syllable_code.len();
                remaining = remaining[syllable_code.len()..].to_string();
                result.last_match_type = MatchType::Full;
                syllable_index += 1;
                continue;
            }
            let max_len = syllable_code.len().min(remaining.len());
            let mut max_prefix = 0usize;
            for length in 1..=max_len {
                if remaining[..length] == syllable_code[..length] {
                    max_prefix = length;
                }
            }
            if max_prefix == 0 {
                break;
            }
            let is_last = syllable_index == self.syllable_count() - 1;
            let consume = if syllable_code.len() > remaining.len() {
                1
            } else if max_prefix == remaining.len() || !is_last {
                max_prefix
            } else {
                1
            };
            result.digits_consumed += consume;
            remaining = remaining[consume..].to_string();
            result.last_match_type = MatchType::Prefix;
            syllable_index += 1;
        }
        result.unassigned_consumed = unassigned_len - remaining.len();

        if !result.covers_all_selections {
            result.covers_unassigned = false;
        } else if !phase2_ran {
            result.covers_unassigned = remaining.is_empty();
        } else {
            result.covers_unassigned =
                remaining.is_empty() && syllable_index == self.syllable_count();
        }
        result
    }
}
