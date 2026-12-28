//! T9 左侧面板状态。

use crate::buffer::T9Buffer;
use crate::state_machine::T9StateMachine;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LeftPanelMode {
    Pinyin,
    None,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LeftPanelState {
    Idle,
    Input,
    Selection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftPanelStateData {
    pub state: LeftPanelState,
    pub selected_pinyin: String,
    pub selected_digit_length: i32,
    pub selection_candidate_digits: String,
    pub panel_digits: String,
    pub left_locked: bool,
}

impl Default for LeftPanelStateData {
    fn default() -> Self {
        Self {
            state: LeftPanelState::Idle,
            selected_pinyin: String::new(),
            selected_digit_length: 0,
            selection_candidate_digits: String::new(),
            panel_digits: String::new(),
            left_locked: false,
        }
    }
}

pub struct T9PanelStateContext<'a> {
    pub input_buffer: &'a T9Buffer,
    pub state_machine: &'a T9StateMachine,
    pub left_column_locked: bool,
    pub separator_consumed_digits: Option<&'a str>,
}

pub fn resolve_left_panel_mode(has_script_translator: bool, explicit_mode: &str) -> LeftPanelMode {
    match explicit_mode {
        "none" => LeftPanelMode::None,
        "pinyin" => LeftPanelMode::Pinyin,
        _ => {
            if has_script_translator {
                LeftPanelMode::Pinyin
            } else {
                LeftPanelMode::None
            }
        }
    }
}

pub fn get_left_panel_state(ctx: &T9PanelStateContext<'_>, out: &mut LeftPanelStateData) {
    let machine = ctx.state_machine;
    out.left_locked = ctx.left_column_locked;
    out.state = match machine.state() {
        crate::state_machine::T9State::Idle => LeftPanelState::Idle,
        crate::state_machine::T9State::Input => LeftPanelState::Input,
        crate::state_machine::T9State::Selection => LeftPanelState::Selection,
    };
    let option = machine.selected_option();
    let selection_candidate_digits = machine
        .selection_candidate_digits()
        .unwrap_or_default()
        .to_string();
    out.selection_candidate_digits = selection_candidate_digits.clone();
    let unassigned = ctx.input_buffer.unassigned().to_string();
    // unassigned 非空时左侧面板显示当前输入段候选，不报告 selectedOption。
    if unassigned.is_empty() {
        if let Some(option) = option {
            out.selected_pinyin = option.pinyin.clone();
            out.selected_digit_length = option.digit_length;
        } else {
            out.selected_pinyin.clear();
            out.selected_digit_length = 0;
        }
    } else {
        out.selected_pinyin.clear();
        out.selected_digit_length = 0;
    }
    if machine.is_idle() {
        out.panel_digits.clear();
        return;
    }
    if ctx.left_column_locked
        && let Some(separator_digits) = ctx.separator_consumed_digits
    {
        out.panel_digits = if ctx.input_buffer.selections.is_empty() {
            separator_digits.to_string()
        } else {
            unassigned.clone()
        };
        if out.panel_digits.is_empty() {
            out.panel_digits = selection_candidate_digits;
        }
        if out.panel_digits.is_empty() {
            out.panel_digits = separator_digits.to_string();
        }
    } else {
        out.panel_digits = unassigned;
        if out.panel_digits.is_empty() {
            out.panel_digits = selection_candidate_digits;
        }
        if out.panel_digits.is_empty()
            && let Some(separator_digits) = ctx.separator_consumed_digits
        {
            out.panel_digits = separator_digits.to_string();
        }
    }
}

pub fn get_left_panel_state_string(ctx: &T9PanelStateContext<'_>) -> String {
    let mut data = LeftPanelStateData::default();
    get_left_panel_state(ctx, &mut data);
    let state = match data.state {
        LeftPanelState::Idle => "IDLE",
        LeftPanelState::Input => "INPUT",
        LeftPanelState::Selection => "SELECTION",
    };
    format!(
        "{};{};{};{};{};{}",
        state,
        data.selected_pinyin,
        data.selected_digit_length,
        data.selection_candidate_digits,
        data.panel_digits,
        i32::from(data.left_locked)
    )
}

pub fn get_remaining_digits(buffer: &T9Buffer) -> String {
    buffer.to_rime_input_string('\'')
}

pub fn get_first_syllable_options(digits: &str, max_results: usize, out: &mut Vec<String>) {
    let options = crate::pinyin_map::first_syllable_options(digits, max_results);
    out.clear();
    out.reserve(options.len());
    for option in options {
        out.push(format!("{}|{}", option.pinyin, option.digit_length));
    }
}

pub fn consume_undone_right_commit_count(count: &mut i32) -> i32 {
    let value = *count;
    *count = 0;
    value
}
