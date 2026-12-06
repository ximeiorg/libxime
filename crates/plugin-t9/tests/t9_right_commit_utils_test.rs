//! 移植自 `librime-t9/test/t9_right_commit_utils_test.cc`。

use plugin_t9::buffer::SyllableOption;
use plugin_t9::right_commit_utils::{
    compute_consumed_digits_from_pinyin, is_all_selected_consumed,
    is_full_commit_by_jianpin_alignment, parse_syllables, should_full_commit_in_selection,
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
