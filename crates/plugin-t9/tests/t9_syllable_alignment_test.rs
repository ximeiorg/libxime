//! 移植自 `librime-t9/test/t9_syllable_alignment_test.cc`。

use plugin_t9::buffer::{SyllableOption, T9Buffer};
use plugin_t9::syllable_alignment::{MatchType, SyllableAlignment};

fn align_from(pinyin: Option<&str>) -> SyllableAlignment {
    SyllableAlignment::from_candidate_pinyin(pinyin)
}

#[test]
fn factory_empty_input() {
    let a = align_from(None);
    assert!(a.empty());
    assert_eq!(a.syllable_count(), 0);
    assert_eq!(a.total_digit_length, 0);
    assert!(align_from(Some("")).empty());
    assert!(align_from(Some("  ")).empty());
}

#[test]
fn factory_single_syllable() {
    let a = align_from(Some("ji"));
    assert_eq!(a.syllable_count(), 1);
    assert_eq!(a.syllables[0], "ji");
    assert_eq!(a.syllable_codes[0], "54");
    assert_eq!(a.total_digit_length, 2);
}

#[test]
fn factory_multiple_syllables() {
    let a = align_from(Some("ji hua"));
    assert_eq!(a.syllable_count(), 2);
    assert_eq!(a.syllables[0], "ji");
    assert_eq!(a.syllables[1], "hua");
    assert_eq!(a.syllable_codes[0], "54");
    assert_eq!(a.syllable_codes[1], "482");
    assert_eq!(a.total_digit_length, 5);
}

#[test]
fn factory_preserves_invalid_syllable_as_empty_code() {
    let a = align_from(Some("ji hua"));
    assert_eq!(a.syllable_count(), 2);
    assert!(!a.syllable_codes[0].is_empty());
    assert!(!a.syllable_codes[1].is_empty());
}

#[test]
fn empty_alignment_returns_default() {
    let a = align_from(None);
    let buffer = T9Buffer::new("54482");
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 0);
    assert_eq!(result.digits_consumed, 0);
    assert!(!result.covers_all_selections);
    assert!(!result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::None);
}

#[test]
fn empty_buffer_returns_default() {
    let a = align_from(Some("ji hua"));
    let buffer = T9Buffer::default();
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 0);
    assert_eq!(result.digits_consumed, 0);
    assert!(result.covers_all_selections);
    assert!(!result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::None);
}

#[test]
fn empty_buffer_and_empty_alignment_all_false() {
    let a = align_from(None);
    let buffer = T9Buffer::default();
    let result = a.align_with_buffer(&buffer);
    assert!(!result.covers_all_selections);
    assert!(!result.covers_unassigned);
}

#[test]
fn digit_segment_full_match() {
    let a = align_from(Some("ji hua"));
    let buffer = T9Buffer::new("54482");
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 0);
    assert_eq!(result.digits_consumed, 5);
    assert!(result.covers_all_selections);
    assert!(result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Full);
}

#[test]
fn digit_segment_prefix_match_single_syllable() {
    let a = align_from(Some("ji"));
    let buffer = T9Buffer::new("5");
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.digits_consumed, 1);
    assert!(result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Prefix);
}

#[test]
fn digit_segment_partial_coverage_does_not_cover_unassigned() {
    let a = align_from(Some("ji"));
    let buffer = T9Buffer::new("54482");
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.digits_consumed, 2);
    assert!(!result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Full);
}

#[test]
fn apostrophe_multi_syllable_extra_syllables_consume_unassigned() {
    let a = align_from(Some("ji hua"));
    let buffer = T9Buffer::with_state("54482", vec![SyllableOption::new("ji", 2)], 2, 5, false, -1);
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 1);
    assert_eq!(result.digits_consumed, 5);
    assert!(result.covers_all_selections);
    assert!(result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Full);
}

#[test]
fn apostrophe_selection_prefix_of_candidate() {
    let a = align_from(Some("ji hua"));
    let buffer = T9Buffer::with_state("5482", vec![SyllableOption::new("j", 1)], 1, 4, false, -1);
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 1);
    assert_eq!(result.digits_consumed, 4);
    assert!(result.covers_all_selections);
    assert!(result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Full);
}

#[test]
fn apostrophe_candidate_prefix_of_selection() {
    let a = align_from(Some("j hua"));
    let buffer = T9Buffer::with_state("54482", vec![SyllableOption::new("ji", 2)], 2, 5, false, -1);
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 1);
    assert_eq!(result.digits_consumed, 5);
    assert!(result.covers_all_selections);
    assert!(result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Full);
}

#[test]
fn apostrophe_selection_not_covered_stops_phase1() {
    let a = align_from(Some("zhe li"));
    let buffer = T9Buffer::with_state("54482", vec![SyllableOption::new("ji", 2)], 2, 5, false, -1);
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 0);
    assert_eq!(result.digits_consumed, 0);
    assert!(!result.covers_all_selections);
    assert!(!result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::None);
}

#[test]
fn letter_buffer_covers_all_selections_no_unassigned() {
    let a = align_from(Some("ji hua"));
    let buffer = T9Buffer::with_state(
        "544",
        vec![SyllableOption::new("ji", 2), SyllableOption::new("h", 1)],
        3,
        3,
        false,
        -1,
    );
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 2);
    assert_eq!(result.digits_consumed, 3);
    assert!(result.covers_all_selections);
    assert!(result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Prefix);
}

#[test]
fn letter_buffer_partial_selection_coverage() {
    let a = align_from(Some("ji hua"));
    let buffer = T9Buffer::with_state(
        "5442",
        vec![
            SyllableOption::new("ji", 2),
            SyllableOption::new("h", 1),
            SyllableOption::new("a", 1),
        ],
        4,
        4,
        false,
        -1,
    );
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 2);
    assert_eq!(result.digits_consumed, 3);
    assert!(!result.covers_all_selections);
    assert!(!result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Prefix);
}

#[test]
fn unassigned_non_greedy_prefix_match() {
    let a = align_from(Some("hai hui"));
    let buffer = T9Buffer::new("4482");
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.digits_consumed, 2);
    assert!(!result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Prefix);
}

#[test]
fn unassigned_multi_syllable_full_match() {
    let a = align_from(Some("ji hua"));
    let buffer = T9Buffer::new("54482");
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.digits_consumed, 5);
    assert!(result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Full);
}

#[test]
fn unassigned_consumed_even_when_selection_not_covered() {
    let a = align_from(Some("li guan hua"));
    let buffer = T9Buffer::with_state(
        "54482",
        vec![SyllableOption::new("l", 1), SyllableOption::new("a", 1)],
        2,
        5,
        false,
        -1,
    );
    let result = a.align_with_buffer(&buffer);
    assert_eq!(result.selections_consumed, 1);
    assert_eq!(result.digits_consumed, 2);
    assert_eq!(result.unassigned_consumed, 1);
    assert!(!result.covers_all_selections);
    assert!(!result.covers_unassigned);
    assert_eq!(result.last_match_type, MatchType::Prefix);
}
