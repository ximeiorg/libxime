//! `t9_processor`：九键数字缓冲、左选与 RIME 输入桥接。

use config::Config;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::processor::{ProcessResult, Processor};

use std::sync::{Arc, Mutex, OnceLock};

use crate::buffer::{SyllableOption, T9Buffer};
use crate::panel_state::LeftPanelMode;
use crate::right_commit_handler::{RightCommitContext, T9RightCommitHandler};
use crate::state_machine::T9StateMachine;
use crate::undo_model::T9UndoModel;

#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum PendingAction {
    #[default]
    None,
    SetInput,
    Clear,
    ZombieClear,
}

struct SharedT9 {
    buffer: T9Buffer,
    machine: T9StateMachine,
    undo: T9UndoModel,
    left_column_locked: bool,
    separator_consumed_digits: Option<String>,
    last_choice_consumed_digits: Option<String>,
    original_digit_sequence: String,
    last_commit_digit_sequence: String,
    last_rime_input: String,
    pending_action: PendingAction,
    pending_input: String,
    manual_delimiter: char,
    left_panel_mode: LeftPanelMode,
    phrase_code_cache: Vec<(String, String, String)>,
    undone_right_commit_count: i32,
}

impl Default for SharedT9 {
    fn default() -> Self {
        Self {
            buffer: T9Buffer::default(),
            machine: T9StateMachine::new(),
            undo: T9UndoModel::new(),
            left_column_locked: false,
            separator_consumed_digits: None,
            last_choice_consumed_digits: None,
            original_digit_sequence: String::new(),
            last_commit_digit_sequence: String::new(),
            last_rime_input: String::new(),
            pending_action: PendingAction::None,
            pending_input: String::new(),
            manual_delimiter: '\'',
            left_panel_mode: LeftPanelMode::Pinyin,
            phrase_code_cache: Vec::new(),
            undone_right_commit_count: 0,
        }
    }
}

fn active_shared_ptr() -> &'static Mutex<Option<Arc<Mutex<SharedT9>>>> {
    static ACTIVE: OnceLock<Mutex<Option<Arc<Mutex<SharedT9>>>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(None))
}

fn active_shared() -> Option<Arc<Mutex<SharedT9>>> {
    active_shared_ptr()
        .lock()
        .ok()
        .and_then(|guard| guard.as_ref().map(Arc::clone))
}

impl SharedT9 {
    fn enter_idle(&mut self) {
        self.buffer = T9Buffer::default();
        self.original_digit_sequence.clear();
        self.last_commit_digit_sequence.clear();
        self.machine.enter_idle();
        self.left_column_locked = false;
        self.separator_consumed_digits = None;
        self.last_choice_consumed_digits = None;
        self.undo.clear();
    }

    fn enter_selection(
        &mut self,
        option: SyllableOption,
        candidate_digits: &str,
        confirmed_pinyin: &str,
    ) {
        self.machine
            .enter_selection(option, candidate_digits, confirmed_pinyin);
    }

    fn derive_state_machine_from_undo_model(&mut self) {
        if self.undo.is_empty() {
            self.machine.enter_idle();
            self.left_column_locked = false;
            self.separator_consumed_digits = None;
            self.last_choice_consumed_digits = None;
            return;
        }
        if self.undo.has_selected_segment() {
            self.machine.clear_selection_history();
            for segment in self.undo.segments() {
                if segment.phase == crate::undo_model::SegmentPhase::Selected {
                    self.machine
                        .enter_selection(segment.option.clone(), &segment.digits, "");
                }
            }
            return;
        }
        if self.undo.has_selectable_digits() {
            self.machine.clear_selection_history();
            self.machine.enter_input();
            return;
        }
        self.machine.enter_idle();
    }

    fn send_to_rime(&mut self) {
        if self.buffer.is_empty() {
            self.last_rime_input.clear();
            self.pending_input.clear();
            self.pending_action = PendingAction::Clear;
            return;
        }
        let zombie = self.buffer.consumed_count > 0
            && self.buffer.unassigned().is_empty()
            && self.buffer.selections.is_empty();
        if zombie && self.undo.has_pending_commit() {
            self.last_rime_input.clear();
            self.pending_input.clear();
            self.pending_action = PendingAction::ZombieClear;
            return;
        }
        if self.buffer.selections.is_empty() && self.buffer.consumed_count == 0 {
            let mut raw_input = self.buffer.digit_sequence.clone();
            if !self.buffer.separator_positions.is_empty() {
                let len = raw_input.len() as i32;
                for &raw_pos in self.buffer.separator_positions.iter().rev() {
                    let pos = raw_pos.min(len).max(0) as usize;
                    raw_input.insert(pos, self.manual_delimiter);
                }
            }
            if raw_input == self.last_rime_input {
                return;
            }
            self.last_rime_input = raw_input.clone();
            self.pending_input = raw_input;
            self.pending_action = PendingAction::SetInput;
            return;
        }
        let preedit = self.buffer.to_preedit_string(self.manual_delimiter);
        let rime_input = self.buffer.to_rime_input_string(self.manual_delimiter);
        if preedit == self.last_rime_input {
            return;
        }
        self.last_rime_input = preedit;
        self.pending_input = rime_input;
        self.pending_action = PendingAction::SetInput;
    }

    fn send_pending(&mut self) {
        self.send_to_rime();
    }

    fn handle_left_choice(&mut self, option: SyllableOption) {
        if option.digit_length > self.buffer.unassigned().len() as i32 {
            return;
        }
        let confirmed_pinyin = self.buffer.selected_pinyin();
        if self.left_column_locked {
            self.last_choice_consumed_digits = self.separator_consumed_digits.take();
            if !self.buffer.selections.is_empty() {
                self.buffer = self
                    .buffer
                    .replace_last_selection(&option.pinyin, option.digit_length);
                self.undo.replace_last_selection(option.clone());
            } else {
                self.buffer = self
                    .buffer
                    .add_selection(&option.pinyin, option.digit_length);
                self.undo.left_choice(option.clone());
            }
            self.left_column_locked = false;
            let digits = self.last_choice_consumed_digits.clone().unwrap_or_default();
            self.enter_selection(option, &digits, "");
        } else {
            let len = option.digit_length.max(0) as usize;
            let consumed_digits = self.buffer.unassigned()[..len].to_string();
            self.last_choice_consumed_digits = Some(consumed_digits.clone());
            self.separator_consumed_digits = None;
            self.buffer = self
                .buffer
                .add_selection(&option.pinyin, option.digit_length);
            self.undo.left_choice(option.clone());
            self.enter_selection(option, &consumed_digits, &confirmed_pinyin);
        }
        self.left_column_locked = false;
        self.buffer.separator_positions.clear();
        self.last_rime_input.clear();
    }

    fn replace_selection(&mut self, option: SyllableOption) {
        if !self.machine.is_selection() || self.machine.selected_option().is_none() {
            return;
        }
        let candidate_digits = self
            .machine
            .selection_candidate_digits()
            .unwrap_or_default()
            .to_string();
        if option.digit_length > candidate_digits.len() as i32 {
            return;
        }
        let len = option.digit_length.max(0) as usize;
        let new_consumed = candidate_digits[..len].to_string();
        let remaining = candidate_digits[len..].to_string();
        let prev_opt = self.machine.selected_option().cloned();
        let mut confirmed_prefix = self.buffer.selected_pinyin();
        if let Some(prev) = &prev_opt {
            let plen = prev.pinyin.len();
            if confirmed_prefix.len() >= plen {
                confirmed_prefix.truncate(confirmed_prefix.len() - plen);
            }
        }
        if !self.buffer.selections.is_empty() {
            self.buffer = self
                .buffer
                .replace_last_selection(&option.pinyin, option.digit_length);
        } else {
            self.buffer = self
                .buffer
                .add_selection(&option.pinyin, option.digit_length);
        }
        self.machine.remove_last_selection_history_entry();
        self.enter_selection(option.clone(), &new_consumed, &confirmed_prefix);
        self.undo.replace_last_selection(option);
        if !remaining.is_empty() {
            self.last_choice_consumed_digits = Some(new_consumed);
        }
        self.buffer.separator_positions.clear();
        self.last_rime_input.clear();
    }

    fn select_pinyin(&mut self, pinyin: &str, digit_length: i32) -> Option<String> {
        if self.left_panel_mode == LeftPanelMode::None || digit_length <= 0 || pinyin.is_empty() {
            return None;
        }
        let option = SyllableOption::new(pinyin, digit_length);
        if self.machine.is_selection() && self.buffer.unassigned().is_empty() {
            self.replace_selection(option);
        } else {
            self.handle_left_choice(option);
        }
        self.send_to_rime();
        Some(self.buffer.to_rime_input_string(self.manual_delimiter))
    }

    fn handle_digit(&mut self, digit: char, _context: &mut Context) -> ProcessResult {
        if self.machine.is_idle() {
            self.machine.enter_input();
            self.original_digit_sequence.clear();
        }
        self.undo.digit_pressed(digit);
        self.buffer = self.buffer.add_digit(digit);
        self.original_digit_sequence.push(digit);
        self.send_pending();
        ProcessResult::Accepted
    }

    fn handle_separator(&mut self, key_code: u32, context: &mut Context) -> ProcessResult {
        if self.buffer.is_empty() {
            if key_code == u32::from(b'1') {
                if context.input() == "1" {
                    return ProcessResult::Accepted;
                }
                return ProcessResult::Noop;
            }
            return ProcessResult::Accepted;
        }
        let new_pos = self.buffer.digit_sequence.len() as i32;
        if self.buffer.separator_positions.last() == Some(&new_pos) {
            return ProcessResult::Accepted;
        }
        self.buffer.separator_positions.push(new_pos);
        self.undo.separator_pressed(new_pos);
        let first = self.buffer.separator_position().max(0) as usize;
        let first = first.min(self.buffer.digit_sequence.len());
        self.separator_consumed_digits = Some(self.buffer.digit_sequence[..first].to_string());
        self.left_column_locked = true;
        self.send_pending();
        ProcessResult::Accepted
    }

    fn handle_backspace(&mut self, _context: &mut Context) -> ProcessResult {
        if !self.undo.backspace() {
            return ProcessResult::Noop;
        }
        self.undone_right_commit_count += self.undo.consume_undone_commit_count();
        self.buffer = self.undo.to_buffer();
        self.derive_state_machine_from_undo_model();
        if self.buffer.separator_positions.is_empty() {
            self.left_column_locked = false;
            self.separator_consumed_digits = None;
        }
        self.send_pending();
        ProcessResult::Accepted
    }
}

/// 是否有活跃的 `t9_processor` 实例（对应 C++ `T9ProcessorRequire() != nullptr`）。
pub fn processor_active() -> bool {
    active_shared().is_some()
}

/// 待发送到 RIME 引擎的动作（`SendToRime` 标记，`FlushRimeInput` 消费）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PendingFlush {
    SetInput(String),
    Clear,
    ZombieClear,
}

/// 消费并返回待发送动作（对应 C++ `T9Processor::FlushRimeInput` 的标记消费）。
pub fn take_pending_flush() -> Option<PendingFlush> {
    let shared = active_shared()?;
    let mut state = shared.lock().ok()?;
    state.phrase_code_cache.clear();
    let action = match state.pending_action {
        PendingAction::None => return None,
        PendingAction::SetInput => PendingFlush::SetInput(std::mem::take(&mut state.pending_input)),
        PendingAction::Clear => PendingFlush::Clear,
        PendingAction::ZombieClear => PendingFlush::ZombieClear,
    };
    state.pending_action = PendingAction::None;
    state.pending_input.clear();
    Some(action)
}

/// 把待发送动作直接应用到给定 Context（plugin 单测/工具用）。
pub fn flush_rime_input(context: &mut Context) -> bool {
    match take_pending_flush() {
        None => false,
        Some(PendingFlush::SetInput(input)) => {
            context.set_input(input);
            true
        }
        Some(PendingFlush::Clear) => {
            context.clear();
            true
        }
        Some(PendingFlush::ZombieClear) => {
            context.clear_non_confirmed_composition();
            context.set_input("");
            true
        }
    }
}

/// 左栏选择：把选中的拼音音节并入缓冲，返回新的 Rime 输入串。
pub fn select_pinyin_direct(pinyin: &str, digit_length: i32) -> Option<String> {
    let shared = active_shared()?;
    let mut state = shared.lock().ok()?;
    state.select_pinyin(pinyin, digit_length)
}

/// 右选：按候选拼音消费数字；返回 `(是否全部消费, 剩余输入)`。
/// `rime_consumed_digits` 为真实 RIME 候选 `end()` 换算值，`< 0` 表示回退本地计算。
pub fn right_commit(
    pinyin: &str,
    text_length: usize,
    rime_consumed_digits: i32,
) -> Option<(bool, Option<String>)> {
    right_commit_with_user(pinyin, text_length, rime_consumed_digits, false)
}

/// 右选（带 T9 用户词标记）：用户词整段消费 unassigned。
pub fn right_commit_with_user(
    pinyin: &str,
    text_length: usize,
    rime_consumed_digits: i32,
    is_t9_user_word: bool,
) -> Option<(bool, Option<String>)> {
    let shared = active_shared()?;
    let mut state = shared.lock().ok()?;
    if state.buffer.is_empty() {
        return None;
    }
    let computed_consumed = crate::right_commit_utils::compute_consumed_digits_from_pinyin(
        state.buffer.unassigned(),
        Some(pinyin),
    )
    .consumed_digits as i32;
    let mut rime_consumed = rime_consumed_digits;
    if rime_consumed >= 0 && !state.buffer.selections.is_empty() {
        rime_consumed += state.buffer.consumed_count;
    }
    let consumed = if rime_consumed >= 0 {
        rime_consumed
    } else {
        computed_consumed
    };
    let mut context = RightCommitContext {
        input_buffer: state.buffer.clone(),
        state_machine: state.machine.clone(),
        undo_model: state.undo.clone(),
        left_column_locked: state.left_column_locked,
        separator_consumed_digits: state.separator_consumed_digits.clone(),
        last_choice_consumed_digits: state.last_choice_consumed_digits.clone(),
        manual_delimiter: state.manual_delimiter,
    };
    let fully = T9RightCommitHandler::new().handle_right_commit_with_user(
        &mut context,
        Some(pinyin),
        text_length,
        consumed,
        is_t9_user_word,
    );
    state.buffer = context.input_buffer;
    state.buffer.separator_positions.clear();
    state.undo = context.undo_model;
    state.machine = context.state_machine;
    state.left_column_locked = context.left_column_locked;
    state.separator_consumed_digits = context.separator_consumed_digits;
    state.last_choice_consumed_digits = context.last_choice_consumed_digits;
    state.last_rime_input.clear();
    if fully || state.buffer.is_empty() || state.buffer.is_fully_consumed() {
        Some((true, None))
    } else {
        Some((
            false,
            Some(state.buffer.to_rime_input_string(state.manual_delimiter)),
        ))
    }
}

/// 读取并清零因回退撤销掉的右选提交次数。
pub fn get_and_consume_undone_right_commit_count() -> i32 {
    let Some(shared) = active_shared() else {
        return 0;
    };
    let Ok(mut state) = shared.lock() else {
        return 0;
    };
    let count = state.undone_right_commit_count;
    state.undone_right_commit_count = 0;
    count
}

/// 当前剩余输入串（参考 `GetRemainingDigits`：`ToRimeInputString`，含左选与分隔符）。
pub fn remaining_digits() -> String {
    active_shared()
        .and_then(|shared| {
            shared
                .lock()
                .ok()
                .map(|state| crate::panel_state::get_remaining_digits(&state.buffer))
        })
        .unwrap_or_default()
}

/// 首音节候选列表（左侧面板 kNone 时为空，同参考）。
pub fn first_syllable_options(digits: &str, max_results: usize) -> Vec<String> {
    let Some(shared) = active_shared() else {
        return Vec::new();
    };
    let Ok(state) = shared.lock() else {
        return Vec::new();
    };
    if state.left_panel_mode == LeftPanelMode::None {
        return Vec::new();
    }
    let mut out = Vec::new();
    crate::panel_state::get_first_syllable_options(digits, max_results, &mut out);
    out
}

/// 左栏状态协议串。
pub fn panel_state_string() -> String {
    let Some(shared) = active_shared() else {
        return "IDLE;;;;;0".to_string();
    };
    let Ok(state) = shared.lock() else {
        return "IDLE;;;;;0".to_string();
    };
    if state.left_panel_mode == LeftPanelMode::None {
        return "IDLE;;;;;0".to_string();
    }
    let context = crate::panel_state::T9PanelStateContext {
        input_buffer: &state.buffer,
        state_machine: &state.machine,
        left_column_locked: state.left_column_locked,
        separator_consumed_digits: state.separator_consumed_digits.as_deref(),
    };
    crate::panel_state::get_left_panel_state_string(&context)
}

/// 缓存候选 Phrase 的真实编码（text、原始 comment、空格分隔音节码）。
pub fn cache_phrase_code(text: &str, comment: &str, code: &str) {
    if let Some(shared) = active_shared()
        && let Ok(mut state) = shared.lock()
    {
        state
            .phrase_code_cache
            .push((text.to_string(), comment.to_string(), code.to_string()));
    }
}

/// 按 (text, 归一化 comment) 查找缓存编码。
pub fn find_phrase_code(text: &str, normalized_comment: &str) -> Option<String> {
    let shared = active_shared()?;
    let state = shared.lock().ok()?;
    state
        .phrase_code_cache
        .iter()
        .find(|(cached_text, cached_comment, _)| {
            cached_text == text
                && crate::preedit::normalize_pinyin_comment(cached_comment) == normalized_comment
        })
        .map(|(_, _, code)| code.clone())
}

/// 清空 Phrase 码缓存（每次输入变化后重建）。
pub fn clear_phrase_code_cache() {
    if let Some(shared) = active_shared()
        && let Ok(mut state) = shared.lock()
    {
        state.phrase_code_cache.clear();
    }
}

/// 重置共享缓冲（清空组合/切方案）。
pub fn reset_shared_state() {
    if let Some(shared) = active_shared()
        && let Ok(mut state) = shared.lock()
    {
        let delimiter = state.manual_delimiter;
        let mode = state.left_panel_mode;
        *state = SharedT9 {
            manual_delimiter: delimiter,
            left_panel_mode: mode,
            ..SharedT9::default()
        };
    }
}

pub struct T9Processor {
    shared: Arc<Mutex<SharedT9>>,
    delimiter: char,
    loaded: bool,
}

impl Default for T9Processor {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for T9Processor {
    fn drop(&mut self) {
        if let Ok(mut guard) = active_shared_ptr().lock()
            && let Some(active) = guard.as_ref()
            && Arc::ptr_eq(active, &self.shared)
        {
            *guard = None;
        }
    }
}

impl T9Processor {
    pub fn new() -> Self {
        let shared = Arc::new(Mutex::new(SharedT9::default()));
        if let Ok(mut guard) = active_shared_ptr().lock() {
            *guard = Some(Arc::clone(&shared));
        }
        Self {
            shared,
            delimiter: '\'',
            loaded: false,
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
        let has_script_translator = config.get_list("engine/translators").is_some_and(|list| {
            list.iter().any(|item| {
                item.as_value()
                    .and_then(|value| value.as_str())
                    .is_some_and(|name| name == "script_translator")
            })
        });
        let explicit_mode = config.get_string("t9/left_panel_mode").unwrap_or_default();
        let mode =
            crate::panel_state::resolve_left_panel_mode(has_script_translator, &explicit_mode);
        if let Ok(mut state) = self.shared.lock() {
            state.manual_delimiter = self.delimiter;
            state.left_panel_mode = mode;
        }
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
        if key.release() || key.ctrl() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }
        let Ok(mut state) = self.shared.lock() else {
            return ProcessResult::Noop;
        };
        if context.input().is_empty()
            && !state.buffer.is_empty()
            && state.pending_action == PendingAction::None
            && !state.undo.has_pending_commit()
        {
            state.enter_idle();
        }
        let code = key.keycode();
        if (u32::from(b'2')..=u32::from(b'9')).contains(&code) {
            let digit = char::from_u32(code).unwrap_or('2');
            return state.handle_digit(digit, context);
        }
        if code == u32::from(b'1') || code == u32::from(b'\'') {
            return state.handle_separator(code, context);
        }
        if code == 0xff08 || code == 0x08 {
            return state.handle_backspace(context);
        }
        ProcessResult::Noop
    }
}
