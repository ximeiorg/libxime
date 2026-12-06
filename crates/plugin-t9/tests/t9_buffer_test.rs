//! 移植自 `librime-t9/test/t9_buffer_test.cc`。

use plugin_t9::buffer::{SyllableOption, T9Buffer};

#[test]
fn add_digit_extends_digit_sequence() {
    let buffer = T9Buffer::default().add_digit('5').add_digit('4');
    assert_eq!(buffer.digit_sequence, "54");
}

#[test]
fn add_selection_updates_selections_and_consumed_count() {
    let buffer = T9Buffer::new("54482").add_selection("ji", 2);
    assert_eq!(buffer.selections.len(), 1);
    assert_eq!(buffer.selections[0].pinyin, "ji");
    assert_eq!(buffer.consumed_count, 2);
    assert_eq!(buffer.unassigned(), "482");
}

#[test]
fn to_buffer_string_with_selections() {
    let buffer = T9Buffer::with_state("54482", vec![SyllableOption::new("ji", 2)], 2, 5, false, -1);
    assert_eq!(buffer.to_buffer_string('\''), "ji'482");
}

#[test]
fn to_preedit_string_with_selections() {
    let buffer = T9Buffer::with_state("54482", vec![SyllableOption::new("ji", 2)], 2, 5, false, -1);
    assert_eq!(buffer.to_preedit_string('\''), "ji'482");
}

#[test]
fn empty_is_empty_returns_true() {
    assert!(T9Buffer::default().is_empty());
    assert!(!T9Buffer::new("5").is_empty());
}

#[test]
fn add_digit_total_digits_entered_increments() {
    let buffer = T9Buffer::default().add_digit('5');
    assert_eq!(buffer.total_digits_entered, 1);
    let buffer = buffer.add_digit('4');
    assert_eq!(buffer.total_digits_entered, 2);
}

#[test]
fn add_selection_fully_consumed_unassigned_empty() {
    let buffer = T9Buffer::new("54").add_selection("ji", 2);
    assert!(buffer.is_fully_consumed());
    assert_eq!(buffer.unassigned(), "");
}

#[test]
fn to_buffer_string_pure_digits_returns_digits() {
    assert_eq!(T9Buffer::new("54482").to_buffer_string('\''), "54482");
}

#[test]
fn to_buffer_string_fully_consumed_returns_selected_pinyin() {
    assert_eq!(
        T9Buffer::new("54")
            .add_selection("ji", 2)
            .to_buffer_string('\''),
        "ji"
    );
}

#[test]
fn to_buffer_string_fully_consumed_but_shortened_keeps_trailing_apostrophe() {
    let buffer = T9Buffer::with_state("5", vec![SyllableOption::new("ji", 2)], 2, 2, false, -1);
    assert_eq!(buffer.to_buffer_string('\''), "ji'");
}

#[test]
fn replace_last_selection_swaps_pinyin() {
    let buffer = T9Buffer::new("54").add_selection("ji", 2);
    let replaced = buffer.replace_last_selection("li", 2);
    assert_eq!(replaced.selections[0].pinyin, "li");
    assert_eq!(replaced.consumed_count, 2);
}

#[test]
fn to_preedit_string_jianpin_jianpin_inserts_separator() {
    let buffer = T9Buffer::with_state(
        "55",
        vec![SyllableOption::new("j", 1), SyllableOption::new("l", 1)],
        2,
        2,
        false,
        -1,
    );
    assert_eq!(buffer.to_preedit_string('\''), "j'l");
}

#[test]
fn to_buffer_string_quanpin_jianpin_no_separator_between_abbrevs() {
    let buffer = T9Buffer::with_state(
        "55",
        vec![SyllableOption::new("j", 1), SyllableOption::new("l", 1)],
        2,
        2,
        false,
        -1,
    );
    assert_eq!(buffer.to_buffer_string('\''), "jl");
}

#[test]
fn clear_returns_empty_buffer() {
    let cleared = T9Buffer::new("54482").add_selection("ji", 2).clear();
    assert!(cleared.is_empty());
    assert_eq!(cleared.consumed_count, 0);
    assert!(cleared.selections.is_empty());
}

#[test]
fn has_separator_returns_whether_positions_exist() {
    let no_sep = T9Buffer::new("543");
    assert!(!no_sep.has_separator());
    assert_eq!(no_sep.separator_position(), -1);
    let mut sep = T9Buffer::new("543");
    sep.separator_positions = vec![1];
    assert!(sep.has_separator());
    assert_eq!(sep.separator_position(), 1);
}

#[test]
fn to_buffer_string_multiple_separators() {
    let mut buffer = T9Buffer::new("5436");
    buffer.separator_positions = vec![1, 3];
    assert_eq!(buffer.to_buffer_string('\''), "5'43'6");
}

#[test]
fn to_rime_input_string_multiple_separators() {
    let mut buffer = T9Buffer::new("5436");
    buffer.separator_positions = vec![1, 3];
    assert_eq!(buffer.to_rime_input_string('\''), "5'43'6");
}

#[test]
fn to_preedit_string_multiple_separators() {
    let mut buffer = T9Buffer::new("5436");
    buffer.separator_positions = vec![1, 3];
    assert_eq!(buffer.to_preedit_string('\''), "5'43'6");
}

#[test]
fn with_remaining_digits_clears_separators() {
    let mut buffer = T9Buffer::new("5436");
    buffer.separator_positions = vec![1, 3];
    let rebuilt = buffer.with_remaining_digits("6", &buffer);
    assert_eq!(rebuilt.digit_sequence, "6");
    assert!(rebuilt.separator_positions.is_empty());
    assert!(!rebuilt.has_separator());
}

#[test]
fn constructor_has_sep_sep_pos_back_compat() {
    let buffer = T9Buffer::with_state("543", vec![], 0, 3, true, 1);
    assert!(buffer.has_separator());
    assert_eq!(buffer.separator_position(), 1);
    assert_eq!(buffer.to_buffer_string('\''), "5'43");
}

#[test]
fn assert_invariants_strictly_increasing_positions() {
    let mut buffer = T9Buffer::new("5436");
    buffer.separator_positions = vec![1, 3];
    buffer.assert_invariants();
}
