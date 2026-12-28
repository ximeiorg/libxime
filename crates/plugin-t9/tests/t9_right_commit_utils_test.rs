use plugin_t9::buffer::SyllableOption;
use plugin_t9::right_commit_utils::{
    ConsumedResultStatus, compute_consumed_digits_from_pinyin, count_digits_in_prefix,
    is_all_selected_consumed, is_full_commit_by_jianpin_alignment, parse_syllables,
    should_full_commit_in_selection,
};

#[test]
fn parse_syllables_empty_input() {
    assert!(parse_syllables("").is_empty());
}

#[test]
fn parse_syllables_single() {
    assert_eq!(parse_syllables("ji"), vec!["ji"]);
}

#[test]
fn parse_syllables_multiple() {
    assert_eq!(parse_syllables("ji hua"), vec!["ji", "hua"]);
}

#[test]
fn parse_syllables_multiple_spaces() {
    assert_eq!(parse_syllables("  zhe   li  "), vec!["zhe", "li"]);
}

#[test]
fn parse_syllables_apostrophe() {
    assert_eq!(parse_syllables("pi'h"), vec!["pi", "h"]);
}

#[test]
fn parse_syllables_filters_non_letters() {
    assert_eq!(parse_syllables("ji 123 hua"), vec!["ji", "hua"]);
}

#[test]
fn consumed_letter_count_when_candidate_has_letters() {
    assert_eq!(
        compute_consumed_digits_from_pinyin("54482", Some("ji")).consumed_digits,
        2
    );
    assert_eq!(
        compute_consumed_digits_from_pinyin("54482", Some("ji hua")).consumed_digits,
        5
    );
    assert_eq!(
        compute_consumed_digits_from_pinyin("54482", Some("j")).consumed_digits,
        1
    );
}

#[test]
fn consumed_falls_back_to_first_syllable_when_empty() {
    let result = compute_consumed_digits_from_pinyin("54482", Some(""));
    assert!(result.consumed_digits == 1 || result.consumed_digits == 2);
}

#[test]
fn consumed_falls_back_to_first_syllable_when_none() {
    let result = compute_consumed_digits_from_pinyin("54482", None);
    assert!(result.consumed_digits == 1 || result.consumed_digits == 2);
}

#[test]
fn consumed_zero_for_empty_segment() {
    assert_eq!(
        compute_consumed_digits_from_pinyin("", None).consumed_digits,
        0
    );
    assert_eq!(
        compute_consumed_digits_from_pinyin("", Some("ji")).consumed_digits,
        0
    );
}

#[test]
fn consumed_partial_syllable_when_letter_count_exceeds_segment() {
    assert_eq!(
        compute_consumed_digits_from_pinyin("9435", Some("zhe li")).consumed_digits,
        4
    );
}

#[test]
fn consumed_partial_syllable_with_remaining_digits() {
    assert_eq!(
        compute_consumed_digits_from_pinyin("94356", Some("zhe li")).consumed_digits,
        4
    );
}

#[test]
fn consumed_full_syllable_match() {
    assert_eq!(
        compute_consumed_digits_from_pinyin("54482", Some("ji hua")).consumed_digits,
        5
    );
}

#[test]
fn consumed_greedy_fallback() {
    assert!(compute_consumed_digits_from_pinyin("9435", None).consumed_digits > 0);
}

#[test]
fn jianpin_alignment_matches() {
    let comment = vec!["ka".to_string(), "ha".to_string(), "er".to_string()];
    assert!(is_full_commit_by_jianpin_alignment("khe", &comment));
}

#[test]
fn jianpin_alignment_syllable_count_mismatch() {
    let comment = vec!["ka".to_string(), "ha".to_string()];
    assert!(!is_full_commit_by_jianpin_alignment("khe", &comment));
}

#[test]
fn jianpin_alignment_first_digit_mismatch() {
    let comment = vec!["ba".to_string(), "ha".to_string(), "er".to_string()];
    assert!(!is_full_commit_by_jianpin_alignment("khe", &comment));
}

#[test]
fn jianpin_alignment_empty_comment() {
    assert!(!is_full_commit_by_jianpin_alignment("khe", &[]));
}

#[test]
fn jianpin_alignment_unmappable_selected_pinyin() {
    let comment = vec!["ka".to_string(), "ha".to_string(), "er".to_string()];
    assert!(!is_full_commit_by_jianpin_alignment("k1e", &comment));
}

#[test]
fn all_selected_fully_aligned() {
    let history = vec![SyllableOption::new("pi", 2), SyllableOption::new("h", 1)];
    let comment = vec!["pi".to_string(), "h".to_string()];
    assert!(is_all_selected_consumed("pih", &comment, &history));
}

#[test]
fn all_selected_empty_history() {
    let comment = vec!["pi".to_string()];
    assert!(!is_all_selected_consumed("pi", &comment, &[]));
}

#[test]
fn all_selected_history_not_covering_buffer() {
    let history = vec![SyllableOption::new("pi", 2)];
    let comment = vec!["pi".to_string()];
    assert!(!is_all_selected_consumed("pih", &comment, &history));
}

#[test]
fn all_selected_syllable_count_mismatch() {
    let history = vec![SyllableOption::new("pi", 2), SyllableOption::new("h", 1)];
    let comment = vec!["pih".to_string()];
    assert!(!is_all_selected_consumed("pih", &comment, &history));
}

#[test]
fn all_selected_digit_code_mismatch() {
    let history = vec![SyllableOption::new("pi", 2), SyllableOption::new("h", 1)];
    let comment = vec!["ji".to_string(), "h".to_string()];
    assert!(!is_all_selected_consumed("pih", &comment, &history));
}

#[test]
fn full_commit_when_all_consumed_and_syllable_matches() {
    assert!(should_full_commit_in_selection(
        4,
        4,
        "",
        Some("li gu b"),
        "b"
    ));
}

#[test]
fn partial_consumption_prevents_full_commit() {
    assert!(!should_full_commit_in_selection(
        2,
        4,
        "",
        Some("li gu b"),
        "b"
    ));
}

#[test]
fn remaining_digits_prevents_full_commit() {
    assert!(!should_full_commit_in_selection(
        4,
        4,
        "6",
        Some("li gu b"),
        "b"
    ));
}

#[test]
fn no_matching_syllable_prevents_full_commit() {
    assert!(!should_full_commit_in_selection(
        4,
        4,
        "",
        Some("li gu da"),
        "b"
    ));
}

#[test]
fn null_candidate_pinyin_prevents_full_commit() {
    assert!(!should_full_commit_in_selection(4, 4, "", None, "b"));
}

#[test]
fn parse_syllables_matches_reference_delimiters() {
    assert_eq!(
        parse_syllables("ji\thua\nle\rpi"),
        vec!["ji", "hua", "le", "pi"]
    );
    // 全角空格不是参考实现的分隔符，包含 ASCII 字母时作为同一个音节保留。
    assert_eq!(parse_syllables("ji\u{3000}hua"), vec!["ji\u{3000}hua"]);
    assert_eq!(parse_syllables("ji'hua"), vec!["ji", "hua"]);
}

#[test]
fn consumed_fallback_uses_first_syllable_options() {
    let result = compute_consumed_digits_from_pinyin("96636", None);
    assert_eq!(result.consumed_digits, 2);
    assert_eq!(result.status, ConsumedResultStatus::PartialMatch);
    let invalid = compute_consumed_digits_from_pinyin("1", None);
    assert_eq!(invalid.consumed_digits, 0);
    assert_eq!(invalid.status, ConsumedResultStatus::NoMatch);
    let empty = compute_consumed_digits_from_pinyin("", Some("ji"));
    assert_eq!(empty.consumed_digits, 0);
    assert_eq!(empty.status, ConsumedResultStatus::NoMatch);
}

#[test]
fn consumed_status_distinguishes_full_partial_and_no_match() {
    let full = compute_consumed_digits_from_pinyin("54482", Some("ji hua"));
    assert_eq!(full.consumed_digits, 5);
    assert_eq!(full.status, ConsumedResultStatus::FullMatch);
    let partial = compute_consumed_digits_from_pinyin("9435", Some("zhe li"));
    assert_eq!(partial.consumed_digits, 4);
    assert_eq!(partial.status, ConsumedResultStatus::PartialMatch);
    let no_match = compute_consumed_digits_from_pinyin("123", Some("ji hua"));
    assert_eq!(no_match.consumed_digits, 0);
    assert_eq!(no_match.status, ConsumedResultStatus::NoMatch);
}

#[test]
fn consumed_normalizes_toned_candidate_pinyin() {
    let result = compute_consumed_digits_from_pinyin("54482", Some("lì huà"));
    assert_eq!(result.consumed_digits, 5);
    assert_eq!(result.status, ConsumedResultStatus::FullMatch);
}

#[test]
fn count_digits_in_prefix_ignores_separators_and_clamps_end() {
    assert_eq!(count_digits_in_prefix("54'426", 6), 5);
    assert_eq!(count_digits_in_prefix("54'426", 3), 2);
    assert_eq!(count_digits_in_prefix("54426", 2), 2);
    assert_eq!(count_digits_in_prefix("54426", 99), 5);
    assert_eq!(count_digits_in_prefix("54あ6", 4), 2);
    assert_eq!(count_digits_in_prefix("", 3), 0);
}
