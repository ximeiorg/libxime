//! 右选三层消费纯函数，对应 `librime-t9/src/t9_right_commit_utils.{h,cc}`。

use crate::buffer::SyllableOption;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum ConsumedResultStatus {
    FullMatch,
    PartialMatch,
    #[default]
    NoMatch,
}

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct ConsumedResult {
    pub consumed_digits: usize,
    pub status: ConsumedResultStatus,
}

pub fn parse_syllables(comment: &str) -> Vec<String> {
    comment
        .split(|c: char| c.is_whitespace() || c == '\'')
        .filter(|token| token.chars().any(|c| c.is_ascii_alphabetic()))
        .map(|token| token.to_string())
        .collect()
}

pub fn pinyin_to_digit_code(pinyin: &str) -> Option<String> {
    if pinyin.is_empty() {
        return None;
    }
    let mut result = String::new();
    for ch in pinyin.chars() {
        let digit = match ch.to_ascii_lowercase() {
            'a' | 'b' | 'c' => '2',
            'd' | 'e' | 'f' => '3',
            'g' | 'h' | 'i' => '4',
            'j' | 'k' | 'l' => '5',
            'm' | 'n' | 'o' => '6',
            'p' | 'q' | 'r' | 's' => '7',
            't' | 'u' | 'v' => '8',
            'w' | 'x' | 'y' | 'z' => '9',
            _ => return None,
        };
        result.push(digit);
    }
    Some(result)
}

fn first_syllable_length(segment: &str) -> usize {
    // 与 T9PinyinMap::FirstSyllableOptions 的常见最长匹配对齐：
    // 双字母声母/常见韵母优先，其次单字母声母。
    const TWO_LETTER: &[&str] = &[
        "zh", "ch", "sh", "ba", "bo", "bi", "bu", "ca", "ce", "ci", "cu", "da", "de", "di", "du",
        "fa", "fo", "fu", "ga", "ge", "gu", "ha", "he", "hu", "ji", "ju", "ka", "ke", "ku", "la",
        "le", "li", "lu", "ma", "me", "mi", "mu", "na", "ne", "ni", "nu", "pa", "pi", "pu", "qi",
        "qu", "re", "ri", "ru", "sa", "se", "si", "su", "ta", "te", "ti", "tu", "wa", "wo", "wu",
        "xi", "xu", "ya", "ye", "yi", "yu", "za", "ze", "zi", "zu",
    ];
    if segment.len() >= 2 {
        let prefix = &segment[..2];
        for pinyin in TWO_LETTER {
            if pinyin_to_digit_code(pinyin).as_deref() == Some(prefix) {
                return 2;
            }
        }
    }
    1
}

pub fn compute_consumed_digits_from_pinyin(
    segment: &str,
    candidate_pinyin: Option<&str>,
) -> ConsumedResult {
    if segment.is_empty() {
        return ConsumedResult::default();
    }
    if let Some(candidate) = candidate_pinyin.filter(|value| !value.is_empty()) {
        let syllables = parse_syllables(candidate);
        if !syllables.is_empty() {
            let mut consumed = 0usize;
            let mut remaining = segment;
            let mut status = ConsumedResultStatus::FullMatch;
            for syllable in &syllables {
                let Some(code) = pinyin_to_digit_code(syllable) else {
                    break;
                };
                if remaining.len() >= code.len() && remaining.starts_with(&code) {
                    consumed += code.len();
                    remaining = &remaining[code.len()..];
                } else {
                    let max_len = code.len().min(remaining.len());
                    let mut match_len = 0;
                    for length in 1..=max_len {
                        if remaining[..length] == code[..length] {
                            match_len = length;
                        }
                    }
                    if match_len > 0 {
                        consumed += match_len;
                        remaining = &remaining[match_len..];
                        status = ConsumedResultStatus::PartialMatch;
                    } else {
                        break;
                    }
                }
            }
            if consumed > 0 {
                return ConsumedResult {
                    consumed_digits: consumed,
                    status,
                };
            }
            if syllables.len() > 1 {
                return ConsumedResult::default();
            }
        }
        let letter_count = candidate
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .count();
        if letter_count > 0 && letter_count <= segment.len() {
            return ConsumedResult {
                consumed_digits: letter_count,
                status: ConsumedResultStatus::PartialMatch,
            };
        }
    }
    ConsumedResult {
        consumed_digits: first_syllable_length(segment),
        status: ConsumedResultStatus::PartialMatch,
    }
}

pub fn is_full_commit_by_jianpin_alignment(
    selected_pinyin: &str,
    comment_syllables: &[String],
) -> bool {
    if comment_syllables.is_empty() {
        return false;
    }
    let Some(buffer_digits) = pinyin_to_digit_code(selected_pinyin) else {
        return false;
    };
    if comment_syllables.len() != buffer_digits.len() {
        return false;
    }
    comment_syllables
        .iter()
        .enumerate()
        .all(|(index, syllable)| {
            pinyin_to_digit_code(syllable)
                .is_some_and(|code| code.as_bytes().first() == buffer_digits.as_bytes().get(index))
        })
}

pub fn is_all_selected_consumed(
    input_buffer: &str,
    comment_syllables: &[String],
    selection_history: &[SyllableOption],
) -> bool {
    if selection_history.is_empty() {
        return false;
    }
    let joined: String = selection_history
        .iter()
        .map(|sel| sel.pinyin.as_str())
        .collect();
    if joined != input_buffer {
        return false;
    }
    if comment_syllables.len() != selection_history.len() {
        return false;
    }
    comment_syllables
        .iter()
        .zip(selection_history)
        .all(|(syllable, selection)| {
            pinyin_to_digit_code(syllable) == pinyin_to_digit_code(&selection.pinyin)
        })
}

pub fn should_full_commit_in_selection(
    consumed_from_non_selected: i32,
    non_selected_pinyin_length: i32,
    remaining_after_commit: &str,
    candidate_pinyin: Option<&str>,
    selected_pinyin: &str,
) -> bool {
    if consumed_from_non_selected < non_selected_pinyin_length || !remaining_after_commit.is_empty()
    {
        return false;
    }
    let Some(candidate) = candidate_pinyin else {
        return false;
    };
    let Some(selected_code) = pinyin_to_digit_code(selected_pinyin) else {
        return false;
    };
    parse_syllables(candidate).iter().any(|syllable| {
        pinyin_to_digit_code(syllable).is_some_and(|code| {
            code == selected_code
                || code.starts_with(&selected_code)
                || selected_code.starts_with(&code)
        })
    })
}
