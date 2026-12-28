//! T9 左侧候选区三态状态机。

use crate::buffer::SyllableOption;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum T9State {
    #[default]
    Idle,
    Input,
    Selection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeftSelection {
    pub selected_option: SyllableOption,
    pub selection_digits: String,
    pub pre_selected_pinyin: String,
}

impl LeftSelection {
    pub fn digit_length(&self) -> i32 {
        self.selected_option.digit_length
    }

    pub fn pinyin(&self) -> &str {
        &self.selected_option.pinyin
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateSnapshot {
    pub state: T9State,
    pub selected_option: Option<SyllableOption>,
    pub selection_candidate_digits: Option<String>,
    pub confirmed_pinyin_before_selection: String,
    pub selection_history: Vec<SyllableOption>,
}

#[derive(Default, Clone)]
pub struct T9StateMachine {
    state: T9State,
    selected_option: Option<SyllableOption>,
    selection_candidate_digits: Option<String>,
    confirmed_pinyin_before_selection: String,
    selection_history: Vec<SyllableOption>,
}

impl T9StateMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> T9State {
        self.state
    }

    pub fn is_idle(&self) -> bool {
        self.state == T9State::Idle
    }

    pub fn is_input(&self) -> bool {
        self.state == T9State::Input
    }

    pub fn is_selection(&self) -> bool {
        self.state == T9State::Selection
    }

    pub fn has_selection(&self) -> bool {
        self.is_selection() && self.selected_option.is_some()
    }

    pub fn selected_option(&self) -> Option<&SyllableOption> {
        self.selected_option.as_ref()
    }

    pub fn selection_candidate_digits(&self) -> Option<&str> {
        self.selection_candidate_digits.as_deref()
    }

    pub fn confirmed_pinyin_before_selection(&self) -> &str {
        &self.confirmed_pinyin_before_selection
    }

    pub fn selection_history(&self) -> &[SyllableOption] {
        &self.selection_history
    }

    pub fn left_selection(&self) -> Option<LeftSelection> {
        if !self.is_selection() {
            return None;
        }
        let selected_option = self.selected_option.clone()?;
        Some(LeftSelection {
            selected_option,
            selection_digits: self.selection_candidate_digits.clone().unwrap_or_default(),
            pre_selected_pinyin: self.confirmed_pinyin_before_selection.clone(),
        })
    }

    pub fn enter_selection(
        &mut self,
        option: SyllableOption,
        candidate_digits: &str,
        confirmed_pinyin: &str,
    ) {
        self.state = T9State::Selection;
        self.selected_option = Some(option.clone());
        self.selection_candidate_digits = Some(candidate_digits.to_string());
        self.confirmed_pinyin_before_selection = confirmed_pinyin.to_string();
        self.selection_history.push(option);
    }

    pub fn enter_idle(&mut self) {
        self.state = T9State::Idle;
        self.selected_option = None;
        self.selection_candidate_digits = None;
        self.confirmed_pinyin_before_selection.clear();
        self.selection_history.clear();
    }

    pub fn enter_input(&mut self) {
        self.state = T9State::Input;
        self.selected_option = None;
        self.selection_candidate_digits = None;
        self.confirmed_pinyin_before_selection.clear();
    }

    pub fn clear_selection_history(&mut self) {
        self.selection_history.clear();
    }

    pub fn remove_last_selection_history_entry(&mut self) {
        self.selection_history.pop();
    }

    pub fn remove_consumed_history_entries(&mut self, consumed_pinyin: &str) {
        let mut remaining = consumed_pinyin;
        while !remaining.is_empty()
            && let Some(first) = self.selection_history.first()
        {
            if remaining.starts_with(&first.pinyin) {
                remaining = &remaining[first.pinyin.len()..];
                self.selection_history.remove(0);
            } else {
                break;
            }
        }
    }

    pub fn snapshot(&self) -> StateSnapshot {
        StateSnapshot {
            state: self.state,
            selected_option: self.selected_option.clone(),
            selection_candidate_digits: self.selection_candidate_digits.clone(),
            confirmed_pinyin_before_selection: self.confirmed_pinyin_before_selection.clone(),
            selection_history: self.selection_history.clone(),
        }
    }

    pub fn restore_from(
        &mut self,
        state: T9State,
        option: Option<SyllableOption>,
        digits: Option<String>,
        confirmed_pinyin: &str,
        history: Vec<SyllableOption>,
    ) {
        self.state = state;
        self.selected_option = option;
        self.selection_candidate_digits = digits;
        self.confirmed_pinyin_before_selection = confirmed_pinyin.to_string();
        self.selection_history = history;
    }
}
