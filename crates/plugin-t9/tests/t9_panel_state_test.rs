use plugin_t9::buffer::{SyllableOption, T9Buffer};
use plugin_t9::panel_state::{
    LeftPanelMode, LeftPanelState, LeftPanelStateData, T9PanelStateContext, get_left_panel_state,
    resolve_left_panel_mode,
};
use plugin_t9::state_machine::T9StateMachine;

fn make_context<'a>(
    buffer: &'a T9Buffer,
    machine: &'a T9StateMachine,
    locked: bool,
    sep_digits: Option<&'a str>,
) -> T9PanelStateContext<'a> {
    T9PanelStateContext {
        input_buffer: buffer,
        state_machine: machine,
        left_column_locked: locked,
        separator_consumed_digits: sep_digits,
    }
}

#[test]
fn separator_key_left_column_locked_uses_unassigned() {
    let mut buffer =
        T9Buffer::with_state("54482", vec![SyllableOption::new("ji", 2)], 2, 5, false, -1);
    buffer.separator_positions = vec![5];
    let mut machine = T9StateMachine::new();
    machine.enter_input();
    let context = make_context(&buffer, &machine, true, Some("54482"));
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(&context, &mut data);
    assert_eq!(data.panel_digits, "482");
    assert!(data.left_locked);
    assert_eq!(data.state, LeftPanelState::Input);
}

#[test]
fn left_column_not_locked_uses_unassigned() {
    let buffer = T9Buffer::with_state("54482", vec![SyllableOption::new("ji", 2)], 2, 5, false, -1);
    let mut machine = T9StateMachine::new();
    machine.enter_input();
    let context = make_context(&buffer, &machine, false, None);
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(&context, &mut data);
    assert_eq!(data.panel_digits, "482");
    assert!(!data.left_locked);
}

#[test]
fn left_column_locked_unassigned_empty_falls_back_to_sep_digits() {
    let buffer = T9Buffer::with_state(
        "54482",
        vec![SyllableOption::new("ji", 2), SyllableOption::new("hua", 3)],
        5,
        5,
        false,
        -1,
    );
    let mut machine = T9StateMachine::new();
    machine.enter_input();
    let context = make_context(&buffer, &machine, true, Some("482"));
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(&context, &mut data);
    assert_eq!(data.panel_digits, "482");
    assert!(data.left_locked);
}

#[test]
fn idle_state_returns_empty_panel_digits() {
    let buffer = T9Buffer::default();
    let machine = T9StateMachine::new();
    let context = make_context(&buffer, &machine, false, None);
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(&context, &mut data);
    assert!(data.panel_digits.is_empty());
    assert_eq!(data.state, LeftPanelState::Idle);
    assert!(!data.left_locked);
}

#[test]
fn separator_no_selections_use_separator_consumed_digits() {
    let mut buffer = T9Buffer::new("543");
    buffer.separator_positions = vec![1];
    let mut machine = T9StateMachine::new();
    machine.enter_input();
    let context = make_context(&buffer, &machine, true, Some("5"));
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(&context, &mut data);
    assert_eq!(data.panel_digits, "5");
    assert!(data.left_locked);
    assert_eq!(data.state, LeftPanelState::Input);
}

#[test]
fn separator_with_selections_use_unassigned() {
    let mut buffer =
        T9Buffer::with_state("543", vec![SyllableOption::new("j", 1)], 1, 3, false, -1);
    buffer.separator_positions = vec![1];
    let mut machine = T9StateMachine::new();
    machine.enter_input();
    let context = make_context(&buffer, &machine, true, Some("5"));
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(&context, &mut data);
    assert_eq!(data.panel_digits, "43");
    assert!(data.left_locked);
    assert_eq!(data.state, LeftPanelState::Input);
}

#[test]
fn auto_with_script_translator_returns_pinyin() {
    assert_eq!(resolve_left_panel_mode(true, ""), LeftPanelMode::Pinyin);
    assert_eq!(resolve_left_panel_mode(true, "auto"), LeftPanelMode::Pinyin);
}

#[test]
fn auto_without_script_translator_returns_none() {
    assert_eq!(resolve_left_panel_mode(false, ""), LeftPanelMode::None);
    assert_eq!(resolve_left_panel_mode(false, "auto"), LeftPanelMode::None);
}

#[test]
fn explicit_none_overrides_auto() {
    assert_eq!(resolve_left_panel_mode(true, "none"), LeftPanelMode::None);
    assert_eq!(resolve_left_panel_mode(false, "none"), LeftPanelMode::None);
}

#[test]
fn explicit_pinyin_overrides_auto() {
    assert_eq!(
        resolve_left_panel_mode(false, "pinyin"),
        LeftPanelMode::Pinyin
    );
    assert_eq!(
        resolve_left_panel_mode(true, "pinyin"),
        LeftPanelMode::Pinyin
    );
}

#[test]
fn panel_state_string_uses_state_names() {
    let buffer = T9Buffer::default();
    let machine = T9StateMachine::new();
    let context = make_context(&buffer, &machine, false, None);
    let text = plugin_t9::panel_state::get_left_panel_state_string(&context);
    assert!(text.starts_with("IDLE;"), "{text}");
}

#[test]
fn unassigned_nonempty_clears_selected_option_view() {
    let buffer = T9Buffer::new("543");
    let mut machine = T9StateMachine::new();
    machine.enter_selection(SyllableOption::new("ji", 2), "54", "");
    let context = make_context(&buffer, &machine, false, None);
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(&context, &mut data);
    assert_eq!(data.state, LeftPanelState::Selection);
    assert!(data.selected_pinyin.is_empty());
    assert_eq!(data.selected_digit_length, 0);
    assert_eq!(data.selection_candidate_digits, "54");
    assert_eq!(data.panel_digits, "543");
}

#[test]
fn empty_unassigned_falls_back_to_selection_candidate_digits() {
    let buffer = T9Buffer::default();
    let mut machine = T9StateMachine::new();
    machine.enter_selection(SyllableOption::new("ji", 2), "54", "");
    let context = make_context(&buffer, &machine, false, None);
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(&context, &mut data);
    assert_eq!(data.selected_pinyin, "ji");
    assert_eq!(data.selected_digit_length, 2);
    assert_eq!(data.panel_digits, "54");
}

#[test]
fn idle_state_clears_stale_panel_digits() {
    let buffer = T9Buffer::default();
    let machine = T9StateMachine::new();
    let context = make_context(&buffer, &machine, false, None);
    let mut data = LeftPanelStateData {
        panel_digits: "stale".to_string(),
        ..LeftPanelStateData::default()
    };
    get_left_panel_state(&context, &mut data);
    assert!(data.panel_digits.is_empty());
}

#[test]
fn first_syllable_options_returns_full_pinyin_map() {
    let mut out = vec!["stale".to_string()];
    plugin_t9::panel_state::get_first_syllable_options("54", 12, &mut out);
    assert_eq!(
        out,
        vec![
            "ji|2".to_string(),
            "li|2".to_string(),
            "j|1".to_string(),
            "k|1".to_string(),
            "l|1".to_string()
        ]
    );
    plugin_t9::panel_state::get_first_syllable_options("", 12, &mut out);
    assert!(out.is_empty());
}
