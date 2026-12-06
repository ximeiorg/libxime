//! `t9_processor`：九键数字缓冲到 Rime 输入的桥接。
//!
//! 对应 `librime-t9/src/t9_processor.cc` 的按键主链（数字、分词、退格）；
//! 左栏选择/撤销由后续步骤补齐。

use config::Config;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::processor::{ProcessResult, Processor};

use std::sync::{Mutex, OnceLock};

use crate::buffer::{SyllableOption, T9Buffer};
use crate::right_commit_handler::{RightCommitContext, T9RightCommitHandler};
use crate::state_machine::T9StateMachine;
use crate::undo_model::T9UndoModel;

#[derive(Default)]
struct SharedT9 {
    buffer: T9Buffer,
    machine: T9StateMachine,
    undo: T9UndoModel,
    left_column_locked: bool,
    separator_consumed_digits: Option<String>,
}

fn shared() -> &'static Mutex<SharedT9> {
    static SHARED: OnceLock<Mutex<SharedT9>> = OnceLock::new();
    SHARED.get_or_init(|| Mutex::new(SharedT9::default()))
}

fn sync_shared(buffer: &T9Buffer, machine: &T9StateMachine, undo: &T9UndoModel) {
    if let Ok(mut state) = shared().lock() {
        state.buffer = buffer.clone();
        state.machine = machine.clone();
        state.undo = undo.clone();
    }
}

/// 左栏选择：把选中的拼音音节并入缓冲，返回新的 Rime 输入串。
pub fn select_pinyin_direct(pinyin: &str, digit_length: i32) -> Option<String> {
    let mut state = shared().lock().ok()?;
    if state.buffer.is_empty() || digit_length <= 0 {
        return None;
    }
    let confirmed = state.buffer.selected_pinyin();
    let digits = state.buffer.digit_sequence.clone();
    state.buffer = state.buffer.add_selection(pinyin, digit_length);
    state
        .undo
        .left_choice(SyllableOption::new(pinyin, digit_length));
    state.machine.enter_selection(
        SyllableOption::new(pinyin, digit_length),
        &digits,
        &confirmed,
    );
    Some(state.buffer.to_rime_input_string('\''))
}

/// 右选：按候选拼音消费数字；返回 `(是否全部消费, 剩余输入)`。
pub fn right_commit(pinyin: &str, text_length: usize) -> Option<(bool, Option<String>)> {
    let mut state = shared().lock().ok()?;
    if state.buffer.is_empty() {
        return None;
    }
    let consumed = crate::right_commit_utils::compute_consumed_digits_from_pinyin(
        state.buffer.unassigned(),
        Some(pinyin),
    )
    .consumed_digits as i32;
    let previous_buffer = state.buffer.clone();
    let mut context = RightCommitContext {
        input_buffer: state.buffer.clone(),
        state_machine: state.machine.clone(),
        left_column_locked: state.left_column_locked,
        separator_consumed_digits: state.separator_consumed_digits.clone(),
        last_choice_consumed_digits: None,
        manual_delimiter: '\'',
    };
    let fully = T9RightCommitHandler::new().handle_right_commit(
        &mut context,
        Some(pinyin),
        text_length,
        consumed,
    );
    state.buffer = context.input_buffer;
    let new_buffer = state.buffer.clone();
    state.undo.sync_right_commit(&previous_buffer, &new_buffer);
    state.machine = context.state_machine;
    state.left_column_locked = context.left_column_locked;
    state.separator_consumed_digits = context.separator_consumed_digits;
    if fully || state.buffer.is_empty() || state.buffer.is_fully_consumed() {
        Some((true, None))
    } else {
        Some((false, Some(state.buffer.to_rime_input_string('\''))))
    }
}

/// 当前未消费的数字串。
pub fn remaining_digits() -> String {
    shared()
        .lock()
        .map(|state| state.buffer.unassigned().to_string())
        .unwrap_or_default()
}

/// 左栏状态协议串。
pub fn panel_state_string() -> String {
    let Ok(state) = shared().lock() else {
        return "IDLE;;;;;0".to_string();
    };
    let context = crate::panel_state::T9PanelStateContext {
        input_buffer: &state.buffer,
        state_machine: &state.machine,
        left_column_locked: state.left_column_locked,
        separator_consumed_digits: state.separator_consumed_digits.as_deref(),
    };
    crate::panel_state::get_left_panel_state_string(&context)
}

/// 重置共享缓冲（清空组合/切方案）。
pub fn reset_shared_state() {
    if let Ok(mut state) = shared().lock() {
        *state = SharedT9::default();
    }
}

pub struct T9Processor {
    buffer: T9Buffer,
    machine: T9StateMachine,
    undo: T9UndoModel,
    delimiter: char,
    loaded: bool,
}

impl Default for T9Processor {
    fn default() -> Self {
        Self {
            buffer: T9Buffer::default(),
            machine: T9StateMachine::new(),
            undo: T9UndoModel::new(),
            delimiter: '\'',
            loaded: false,
        }
    }
}

impl T9Processor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn buffer(&self) -> &T9Buffer {
        &self.buffer
    }

    fn sync_from_shared(&mut self) {
        if let Ok(state) = shared().lock()
            && (!state.buffer.is_empty() || !state.undo.is_empty())
        {
            self.buffer = state.buffer.clone();
            self.machine = state.machine.clone();
            self.undo = state.undo.clone();
        }
    }

    fn ensure_loaded(&mut self, config: &Config) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        if let Some(delimiter) = config.get_string("speller/delimiter")
            && let Some(ch) = delimiter.chars().nth(1)
        {
            self.delimiter = ch;
        }
    }

    fn sync_input(&self, context: &mut Context) {
        let input = self.buffer.to_rime_input_string(self.delimiter);
        if context.input() != input {
            context.set_input(&input);
        }
    }

    fn handle_digit(&mut self, digit: char, context: &mut Context) -> ProcessResult {
        if self.buffer.is_empty() {
            self.buffer = T9Buffer::new("");
            self.machine.enter_input();
        }
        self.buffer = self.buffer.add_digit(digit);
        self.undo.digit_pressed(digit);
        self.sync_input(context);
        sync_shared(&self.buffer, &self.machine, &self.undo);
        ProcessResult::Accepted
    }

    fn handle_separator(&mut self, context: &mut Context) -> ProcessResult {
        if self.buffer.is_empty() {
            return ProcessResult::Noop;
        }
        let position = self.buffer.digit_sequence.len() as i32;
        if self.buffer.separator_positions.last() == Some(&position) {
            return ProcessResult::Accepted;
        }
        self.buffer.separator_positions.push(position);
        self.undo.separator_pressed(position);
        self.sync_input(context);
        sync_shared(&self.buffer, &self.machine, &self.undo);
        ProcessResult::Accepted
    }

    fn handle_backspace(&mut self, context: &mut Context) -> ProcessResult {
        if self.buffer.is_empty() {
            return ProcessResult::Noop;
        }
        if self.undo.backspace() {
            self.buffer = self.undo.to_buffer();
        } else {
            self.buffer.digit_sequence.pop();
            let length = self.buffer.digit_sequence.len() as i32;
            self.buffer.separator_positions.retain(|pos| *pos <= length);
        }
        if self.buffer.digit_sequence.is_empty() {
            self.buffer = T9Buffer::default();
            self.machine.enter_idle();
        }
        self.sync_input(context);
        sync_shared(&self.buffer, &self.machine, &self.undo);
        ProcessResult::Accepted
    }
}

impl Processor for T9Processor {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        self.ensure_loaded(config);
        self.sync_from_shared();
        if key.release() || key.ctrl() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }
        let code = key.keycode();
        if (u32::from(b'2')..=u32::from(b'9')).contains(&code) {
            return self.handle_digit(char::from_u32(code).unwrap_or('0'), context);
        }
        if code == u32::from(b'1') || code == u32::from(b'\'') {
            return self.handle_separator(context);
        }
        if code == 0xff08 || code == 0x08 {
            return self.handle_backspace(context);
        }
        // 空格/回车交给 editor 上屏。
        ProcessResult::Noop
    }
}
