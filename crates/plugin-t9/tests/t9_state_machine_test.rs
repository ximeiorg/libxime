//! 移植自 `librime-t9/test/t9_state_machine_test.cc`。

use plugin_t9::buffer::SyllableOption;
use plugin_t9::state_machine::{T9State, T9StateMachine};

#[test]
fn initial_state_is_idle() {
    let sm = T9StateMachine::new();
    assert_eq!(sm.state(), T9State::Idle);
    assert!(sm.is_idle());
    assert!(!sm.is_input());
    assert!(!sm.is_selection());
    assert!(!sm.has_selection());
}

#[test]
fn enter_input_transitions_idle_to_input() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    assert!(sm.is_input());
    assert!(sm.selected_option().is_none());
    assert!(sm.selection_candidate_digits().is_none());
}

#[test]
fn enter_input_from_input_stays_input() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_input();
    assert!(sm.is_input());
}

#[test]
fn enter_selection_transitions_to_selection() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    assert!(sm.is_selection());
    assert!(sm.has_selection());
    assert_eq!(sm.selected_option().unwrap().pinyin, "ji");
    assert_eq!(sm.selection_candidate_digits(), Some("54"));
}

#[test]
fn enter_selection_replaces_previous_selection() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    sm.enter_selection(SyllableOption::new("li", 2), "54", "");
    assert_eq!(sm.selected_option().unwrap().pinyin, "li");
}

#[test]
fn enter_selection_adds_to_selection_history() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    assert_eq!(sm.selection_history().len(), 1);
    sm.enter_selection(SyllableOption::new("li", 2), "54", "");
    assert_eq!(sm.selection_history().len(), 2);
    assert_eq!(sm.selection_history()[1].pinyin, "li");
}

#[test]
fn enter_idle_transitions_any_state_to_idle() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    sm.enter_idle();
    assert!(sm.is_idle());
    assert!(sm.selected_option().is_none());
    assert!(sm.selection_candidate_digits().is_none());
}

#[test]
fn enter_idle_from_input_transitions_to_idle() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_idle();
    assert!(sm.is_idle());
}

#[test]
fn enter_idle_clears_selection_history() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    sm.enter_idle();
    assert!(sm.selection_history().is_empty());
}

#[test]
fn snapshot_captures_current_state() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    let snapshot = sm.snapshot();
    assert_eq!(snapshot.state, T9State::Selection);
    assert_eq!(snapshot.selected_option.unwrap().pinyin, "ji");
    assert_eq!(snapshot.selection_candidate_digits.as_deref(), Some("54"));
}

#[test]
fn restore_from_recovers_state_from_raw_values() {
    let mut sm = T9StateMachine::new();
    sm.enter_idle();
    sm.restore_from(
        T9State::Selection,
        Some(SyllableOption::new("gua", 3)),
        Some("482".to_string()),
        "",
        Vec::new(),
    );
    assert!(sm.is_selection());
    assert_eq!(sm.selected_option().unwrap().pinyin, "gua");
    assert_eq!(sm.selection_candidate_digits(), Some("482"));
}

#[test]
fn has_selection_false_when_selection_but_no_selected_option() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.restore_from(T9State::Selection, None, None, "", Vec::new());
    assert!(sm.is_selection());
    assert!(!sm.has_selection());
}

#[test]
fn remove_last_selection_history_entry() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    sm.enter_selection(SyllableOption::new("li", 2), "54", "");
    sm.remove_last_selection_history_entry();
    assert_eq!(sm.selection_history().len(), 1);
    assert_eq!(sm.selection_history()[0].pinyin, "ji");
}

#[test]
fn clear_selection_history() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    sm.clear_selection_history();
    assert!(sm.selection_history().is_empty());
}

#[test]
fn remove_consumed_history_entries_consumes_matching() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("li", 2), "54", "");
    sm.enter_selection(SyllableOption::new("gua", 3), "482", "");
    sm.remove_consumed_history_entries("ligua");
    assert!(sm.selection_history().is_empty());
}

#[test]
fn remove_consumed_history_entries_partial_consume() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("li", 2), "54", "");
    sm.enter_selection(SyllableOption::new("gua", 3), "482", "");
    sm.remove_consumed_history_entries("li");
    assert_eq!(sm.selection_history().len(), 1);
    assert_eq!(sm.selection_history()[0].pinyin, "gua");
}

#[test]
fn remove_consumed_history_entries_no_match_keeps_all() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "");
    sm.remove_consumed_history_entries("gua");
    assert_eq!(sm.selection_history().len(), 1);
}

#[test]
fn left_selection_returns_context_in_selection_state() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    sm.enter_selection(SyllableOption::new("ji", 2), "54", "prefix");
    let left = sm.left_selection().unwrap();
    assert_eq!(left.pinyin(), "ji");
    assert_eq!(left.digit_length(), 2);
    assert_eq!(left.selection_digits, "54");
    assert_eq!(left.pre_selected_pinyin, "prefix");
}

#[test]
fn left_selection_returns_nullopt_in_input_state() {
    let mut sm = T9StateMachine::new();
    sm.enter_input();
    assert!(sm.left_selection().is_none());
}
