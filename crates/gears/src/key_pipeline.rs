//! 标准按键处理器（ascii_composer / speller / punctuator /
//! selector / navigator / editor）。
//!
//! 这些组件只修改 `Context`（输入/选项/待上屏/翻页请求），不直接持有
//! Session 的翻译器或菜单构建逻辑；API 层在 `Engine::process_key` 之后
//! 统一重建组合并执行上屏。

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use config::{Config, ConfigItem};
use engine::context::Context;
use engine::key_event::{KeyEvent, KeySequence};
use engine::processor::{ProcessResult, Processor};
use engine::segmentation::{Segment, Segmentation};
use engine::segmentor::Segmentor;
use engine::spans::Spans;
use fancy_regex::Regex;

const XK_BACKSPACE: u32 = 0xff08;
const XK_RETURN: u32 = 0xff0d;
const XK_ESCAPE: u32 = 0xff1b;
const XK_CAPS_LOCK: u32 = 0xffe5;
const XK_PAGE_UP: u32 = 0xff55;
const XK_PAGE_DOWN: u32 = 0xff56;
const XK_UP: u32 = 0xff52;
const XK_DOWN: u32 = 0xff54;
const XK_LEFT: u32 = 0xff51;
const XK_RIGHT: u32 = 0xff53;
const XK_HOME: u32 = 0xff50;
const XK_END: u32 = 0xff57;
const XK_DELETE: u32 = 0xffff;

fn alphabet(config: &Config) -> String {
    config
        .get_string("speller/alphabet")
        .unwrap_or_else(|| "zyxwvutsrqponmlkjihgfedcbaZYXWVUTSRQPONMLKJIHGFEDCBA".to_string())
}

/// `ascii_composer` 的 `switch_key` 样式。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
enum AsciiSwitchStyle {
    #[default]
    Noop,
    InlineAscii,
    CommitText,
    CommitCode,
    Clear,
    Set,
    Unset,
}

const XK_SHIFT_L: u32 = 0xffe1;
const XK_SHIFT_R: u32 = 0xffe2;
const XK_CONTROL_L: u32 = 0xffe3;
const XK_CONTROL_R: u32 = 0xffe4;
const XK_ALT_L: u32 = 0xffe9;
const XK_ALT_R: u32 = 0xffea;
const XK_SUPER_L: u32 = 0xffeb;
const XK_SUPER_R: u32 = 0xffec;
const XK_EISU_TOGGLE: u32 = 0xff2d;
const XK_KP_0: u32 = 0xffb0;
const XK_KP_9: u32 = 0xffb9;
const XK_KP_DECIMAL: u32 = 0xffae;

fn is_modifier_key(code: u32) -> bool {
    matches!(
        code,
        XK_SHIFT_L
            | XK_SHIFT_R
            | XK_CONTROL_L
            | XK_CONTROL_R
            | XK_ALT_L
            | XK_ALT_R
            | XK_SUPER_L
            | XK_SUPER_R
    )
}

fn is_keypad_digit(code: u32) -> bool {
    (XK_KP_0..=XK_KP_9).contains(&code) || code == XK_KP_DECIMAL
}

fn keypad_char(code: u32) -> char {
    if code == XK_KP_DECIMAL {
        '.'
    } else {
        char::from(b'0' + (code - XK_KP_0) as u8)
    }
}

fn parse_switch_style(value: &ConfigItem) -> AsciiSwitchStyle {
    match value.as_value().map(|value| value.to_string_value()) {
        Some(style) => match style.as_str() {
            "inline_ascii" => AsciiSwitchStyle::InlineAscii,
            "commit_text" => AsciiSwitchStyle::CommitText,
            "commit_code" => AsciiSwitchStyle::CommitCode,
            "clear" => AsciiSwitchStyle::Clear,
            "set_ascii_mode" => AsciiSwitchStyle::Set,
            "unset_ascii_mode" => AsciiSwitchStyle::Unset,
            _ => AsciiSwitchStyle::Noop,
        },
        None => AsciiSwitchStyle::Noop,
    }
}

/// `ascii_composer/bindings` 的上屏动作。
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum RawInputAction {
    CommitRawInput,
    CommitRawInputWithSpace,
}

/// `ascii_composer`：CapsLock / switch_key / 临时西文态。
pub struct AsciiComposer {
    loaded: bool,
    switch_key: BTreeMap<u32, AsciiSwitchStyle>,
    /// `ascii_composer/bindings` 键位表。
    bindings: BTreeMap<KeyEvent, RawInputAction>,
    caps_lock_style: AsciiSwitchStyle,
    good_old_caps_lock: bool,
    inline_uppercase: bool,
    inline_keypad: bool,
    modifier_pressed: Option<u32>,
    toggle_deadline: Option<Instant>,
    raw_keys: String,
    cached_input: String,
    cached_raw_keys: String,
    is_inline_ascii: bool,
    /// 上一次 ASCII 模式切换是不是 CapsLock 干的。
    ///
    /// `good_old_caps_lock` 下，如果用户是用 Shift 之类别的键切到西文的，
    /// CapsLock 不应该再把它切回去。
    toggle_with_caps: bool,
}

impl Default for AsciiComposer {
    fn default() -> Self {
        Self {
            loaded: false,
            switch_key: BTreeMap::new(),
            bindings: BTreeMap::new(),
            caps_lock_style: AsciiSwitchStyle::Noop,
            good_old_caps_lock: false,
            inline_uppercase: false,
            inline_keypad: false,
            modifier_pressed: None,
            toggle_deadline: None,
            raw_keys: String::new(),
            cached_input: String::new(),
            cached_raw_keys: String::new(),
            is_inline_ascii: false,
            toggle_with_caps: false,
        }
    }
}

impl AsciiComposer {
    fn ensure_loaded(&mut self, config: &Config) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.good_old_caps_lock = config
            .get_bool("ascii_composer/good_old_caps_lock")
            .unwrap_or(false);
        self.inline_uppercase = config
            .get_bool("ascii_composer/inline_uppercase")
            .unwrap_or(false);
        self.inline_keypad = config
            .get_bool("ascii_composer/inline_keypad")
            .unwrap_or(false);
        if let Some(map) = config.get_map("ascii_composer/switch_key") {
            for (name, value) in map.iter() {
                let style = parse_switch_style(value);
                if style == AsciiSwitchStyle::Noop {
                    continue;
                }
                let mut key = KeyEvent::default();
                if key.parse(name) && key.modifier() == 0 {
                    self.switch_key.insert(key.keycode(), style);
                }
            }
        }
        if let Some(style) = self.switch_key.get(&XK_CAPS_LOCK).copied() {
            self.caps_lock_style = match style {
                AsciiSwitchStyle::InlineAscii | AsciiSwitchStyle::Set | AsciiSwitchStyle::Unset => {
                    AsciiSwitchStyle::Clear
                }
                style => style,
            };
        }
        // `ascii_composer/bindings` 定义
        // 上屏动作绑定；`noop` 解除既有绑定，非法动作/按键跳过。方案配置
        // 已由预设回落合并，无需再查预设。
        if let Some(map) = config.get_map("ascii_composer/bindings") {
            for (name, value) in map.iter() {
                let action = match value.as_value().map(|value| value.to_string_value()) {
                    Some(style) => match style.as_str() {
                        "commit_raw_input" => Some(RawInputAction::CommitRawInput),
                        "commit_raw_input_with_space" => {
                            Some(RawInputAction::CommitRawInputWithSpace)
                        }
                        "noop" => None,
                        _ => continue,
                    },
                    None => continue,
                };
                let mut key = KeyEvent::default();
                if !key.parse(name) {
                    continue;
                }
                match action {
                    Some(action) => self.bindings.insert(key, action),
                    None => self.bindings.remove(&key),
                };
            }
        }
    }

    fn toggle_with_key(&mut self, context: &mut Context, keycode: u32) -> bool {
        let Some(style) = self.switch_key.get(&keycode).copied() else {
            return false;
        };
        if style == AsciiSwitchStyle::Noop {
            return false;
        }
        let old_mode = context.get_option("ascii_mode");
        let new_mode = match style {
            AsciiSwitchStyle::Set => true,
            AsciiSwitchStyle::Unset => false,
            _ => !old_mode,
        };
        if old_mode == new_mode {
            return false;
        }
        self.switch_ascii_mode(context, new_mode, style);
        // 记录这次切换是不是 CapsLock 干的。
        self.toggle_with_caps = keycode == XK_CAPS_LOCK;
        true
    }

    fn switch_ascii_mode(
        &mut self,
        context: &mut Context,
        ascii_mode: bool,
        style: AsciiSwitchStyle,
    ) {
        // 不在组合中时只切换选项，
        // 不走清空/上屏那套（判据是 `!IsComposing()`，不是「输入串为空」——
        // 已确认段还在时组合同样算存在）。
        if !context.is_composing() {
            context.set_option("ascii_mode", ascii_mode);
            return;
        }
        self.is_inline_ascii = false;
        context.set_inline_ascii_active(false);
        match style {
            AsciiSwitchStyle::InlineAscii => self.transit_inline_ascii(context, ascii_mode),
            AsciiSwitchStyle::CommitText => {
                // `Context::ConfirmCurrentSelection` → `OnSelect`：确认当前高亮候选
                // 并按其真实类型提交（`_auto_commit`）/学习；`ascii_mode` 选项在
                // select 通知之后才设置，因此挂到选择结算之后补发。
                let index = context.highlighted_index();
                self.raw_keys.clear();
                if context.select_menu_candidate(index) {
                    context.request_option_after_select("ascii_mode", ascii_mode);
                    return;
                }
            }
            AsciiSwitchStyle::CommitCode => {
                let text = if self.raw_keys.is_empty() {
                    context.input().to_string()
                } else {
                    self.raw_keys.clone()
                };
                // `ClearNonConfirmedComposition` 不通知；`CommitText` 静默上屏；
                // `Clear` 发唯一一次 update。
                context.clear_non_confirmed_composition();
                context.request_commit_silent(text);
                context.clear();
                self.raw_keys.clear();
            }
            AsciiSwitchStyle::Clear | AsciiSwitchStyle::Set | AsciiSwitchStyle::Unset => {
                // 输入与组合一起清。
                context.clear();
                self.raw_keys.clear();
            }
            AsciiSwitchStyle::Noop => {}
        }
        context.set_option("ascii_mode", ascii_mode);
    }

    fn transit_inline_ascii(&mut self, context: &mut Context, entering: bool) {
        if entering {
            // C++ `TransitInlineAscii(true)`：保存快照、清未确认组合（不发通知）、
            // `set_input(raw_keys)` 恒发一次 update。随后 `SwitchAsciiMode` 的
            // `set_option("ascii_mode", true)` 经 `OnOptionUpdate` 刷新未确认段
            // 再发一次 update——本实现组合延迟重组，这里显式补出该次 update。
            self.cached_input = context.input().to_string();
            self.cached_raw_keys = self.raw_keys.clone();
            context.clear_non_confirmed_composition();
            let raw = self.raw_keys.clone();
            context.set_input_forced(&raw);
            context.notify_update();
            self.is_inline_ascii = true;
            context.set_inline_ascii_active(true);
            return;
        }
        // 退出临时西文（C++ 已在 `SwitchAsciiMode` 开头清 `is_inline_ascii_`）。
        if !self.cached_input.is_empty() && self.raw_keys == self.cached_raw_keys {
            // 未修改：`set_input` 还原中文快照（恒发 update）；随后的
            // `set_option(ascii_mode, false)` 刷新未确认段再发一次 update。
            let cached = self.cached_input.clone();
            context.set_input_forced(&cached);
        } else {
            // 已修改：静默上屏当前西文并清空组合（`Clear` 发一次 update）。
            let input = context.input().to_string();
            context.request_commit_silent(input);
            context.clear();
            self.raw_keys.clear();
        }
        self.cached_input.clear();
        self.cached_raw_keys.clear();
        self.is_inline_ascii = false;
    }

    fn enter_inline_ascii_with_char(&mut self, context: &mut Context, ch: char) {
        self.cached_input = context.input().to_string();
        self.cached_raw_keys = self.raw_keys.clone();
        self.raw_keys.push(ch);
        context.clear_non_confirmed_composition();
        let raw = self.raw_keys.clone();
        context.set_input_forced(&raw);
        // C++ `set_option` → `OnOptionUpdate` 刷新未确认段产生的 update。
        context.notify_update();
        context.set_option("ascii_mode", true);
        self.is_inline_ascii = true;
        context.set_inline_ascii_active(true);
    }

    fn commit_and_reset(&mut self, context: &mut Context, text: String) {
        self.is_inline_ascii = false;
        context.set_inline_ascii_active(false);
        // 静默上屏（`Engine::CommitText`）+ `Clear` 唯一一次 update。
        context.request_commit_silent(text);
        context.clear();
        self.raw_keys.clear();
        self.cached_input.clear();
        self.cached_raw_keys.clear();
        self.modifier_pressed = None;
        if context.get_option("ascii_mode") {
            context.set_option("ascii_mode", false);
        }
    }

    fn process_caps_lock(&mut self, key: &KeyEvent, context: &mut Context) -> ProcessResult {
        let ch = key.keycode();
        if ch == XK_CAPS_LOCK {
            if key.release() {
                return ProcessResult::Rejected;
            }
            // 按下时清掉修饰键待判定。
            self.modifier_pressed = None;
            // 暂时禁用「CapsLock 当大写键」的行为：用户可能已经用别的键
            // （如 Shift）切到西文，此时 CapsLock 不该把它切回去。
            if self.good_old_caps_lock && !self.toggle_with_caps && context.get_option("ascii_mode")
            {
                return ProcessResult::Rejected;
            }
            // 约定收到的是切换**前**的 CapsLock 状态（宿主会先把锁定位
            // 异或掉再送进来），因此新模式取 `!caps` 而不是翻转。
            self.toggle_with_caps = !key.caps();
            let style = self.caps_lock_style;
            self.switch_ascii_mode(context, !key.caps(), style);
            // `good_old_caps_lock` 时让按键透传，系统照常切 CapsLock 灯。
            return if self.good_old_caps_lock {
                ProcessResult::Rejected
            } else {
                ProcessResult::Accepted
            };
        }
        if key.caps() {
            if !self.good_old_caps_lock
                && !key.release()
                && !key.ctrl()
                && !key.alt()
                && !key.super_key()
                && let Some(mut ch) = char::from_u32(ch)
                && ch.is_ascii_alphabetic()
            {
                ch = if ch.is_ascii_lowercase() {
                    ch.to_ascii_uppercase()
                } else {
                    ch.to_ascii_lowercase()
                };
                // 大写键直出静默上屏。
                context.request_commit_silent(ch.to_string());
                return ProcessResult::Accepted;
            }
            return ProcessResult::Rejected;
        }
        ProcessResult::Noop
    }
}

impl Processor for AsciiComposer {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        self.ensure_loaded(config);
        // `OnContextUpdate` 已退出临时西文（input 清空）时同步本地轨道标记与快照。
        if self.is_inline_ascii && !context.inline_ascii_active() {
            self.is_inline_ascii = false;
            self.cached_input.clear();
            self.cached_raw_keys.clear();
        }
        let ch = key.keycode();

        // 1. 修饰键释放：500ms 内的单击切换。
        if key.release() {
            if is_modifier_key(ch) {
                if self.modifier_pressed == Some(ch)
                    && self
                        .toggle_deadline
                        .is_some_and(|deadline| Instant::now() < deadline)
                {
                    self.toggle_with_key(context, ch);
                }
                self.modifier_pressed = None;
                self.toggle_deadline = None;
            }
            return ProcessResult::Noop;
        }

        // 2. 多修饰键组合放行。
        if usize::from(key.shift())
            + usize::from(key.ctrl())
            + usize::from(key.alt())
            + usize::from(key.super_key())
            > 1
        {
            self.modifier_pressed = None;
            return ProcessResult::Noop;
        }

        // 3. CapsLock。
        //    只有配置了 `Caps_Lock` 切换样式（`caps_lock_switch_style_ != Noop`）
        //    才处理 CapsLock。没有配置时 CapsLock 不被消费，落到
        //    `unhandled_key`，由系统自己切换 CapsLock 状态。
        if self.caps_lock_style != AsciiSwitchStyle::Noop {
            let result = self.process_caps_lock(key, context);
            if result != ProcessResult::Noop {
                return result;
            }
        }

        // 4. 独立修饰键按下：记录待判定状态。
        if ch == XK_EISU_TOGGLE {
            self.modifier_pressed = None;
            self.toggle_with_key(context, ch);
            return ProcessResult::Accepted;
        }
        if is_modifier_key(ch) {
            if self.modifier_pressed.is_none() {
                self.modifier_pressed = Some(ch);
                self.toggle_deadline = Some(Instant::now() + Duration::from_millis(500));
            }
            return ProcessResult::Noop;
        }

        // 常规按键按下，解除单击修饰键的待判定。
        self.modifier_pressed = None;
        self.toggle_deadline = None;

        // 5. 自定义按键绑定（无 fallback）：精确匹配 keycode+modifier；
        //    动作无东西可上屏时（账本空且不在组合中）返回 false，按键继续下落。
        if let Some(action) = self.bindings.get(key).copied()
            && !(self.raw_keys.is_empty() && !context.is_composing())
        {
            let text = if self.raw_keys.is_empty() {
                context.input().to_string()
            } else {
                self.raw_keys.clone()
            };
            let text = if action == RawInputAction::CommitRawInputWithSpace {
                format!("{text} ")
            } else {
                text
            };
            self.commit_and_reset(context, text);
            return ProcessResult::Accepted;
        }

        // 未被 bindings 截留的常规快捷键（Ctrl / Alt / Super）放行给操作系统。
        if key.ctrl() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }

        let ascii_mode = context.get_option("ascii_mode");

        // 6. 小键盘数字：临时西文态直接回显。
        if self.inline_keypad && context.is_composing() && is_keypad_digit(ch) {
            let digit = keypad_char(ch);
            if !ascii_mode {
                self.enter_inline_ascii_with_char(context, digit);
            } else {
                self.raw_keys.push(digit);
                context.push_input(&digit.to_string());
            }
            return ProcessResult::Accepted;
        }

        // 7. 临时西文态结算：空格/回车上屏并回到中文。
        if ascii_mode && context.is_composing() {
            if ch == 0x20 && key.modifier() == 0 {
                let text = format!("{} ", context.input());
                self.commit_and_reset(context, text);
                return ProcessResult::Accepted;
            }
            if (ch == XK_RETURN || ch == 0xff8d) && key.modifier() == 0 {
                let text = context.input().to_string();
                self.commit_and_reset(context, text);
                return ProcessResult::Accepted;
            }
        }

        // 8. 中文态输入大写字母：进入临时西文。
        // 账本清理：不在输入中（刚上过屏）且末位不是字母（例如刚落过一个空格），
        // 说明上一次输入已经结算，账本要清空——否则每次上屏前的编码都会攒下来，
        // 下次 Shift 上屏时一起带出来。
        if !context.is_composing()
            && !self.raw_keys.is_empty()
            && self
                .raw_keys
                .chars()
                .last()
                .is_some_and(|ch| !ch.is_ascii_alphabetic())
        {
            self.raw_keys.clear();
            self.cached_input.clear();
            self.cached_raw_keys.clear();
        }
        let starts_with_alpha = self
            .raw_keys
            .chars()
            .next()
            .is_none_or(|ch| ch.is_ascii_alphabetic());
        if self.inline_uppercase
            && !ascii_mode
            && starts_with_alpha
            && let Some(ch) = char::from_u32(ch)
            && ch.is_ascii_uppercase()
        {
            self.enter_inline_ascii_with_char(context, ch);
            return ProcessResult::Accepted;
        }

        // 9. 纯西文态且无输入：交还系统。
        if ascii_mode && !context.is_composing() {
            return ProcessResult::Rejected;
        }

        // 10. 可打印字符入账。
        if (0x20..0x7f).contains(&ch) {
            if let Some(ch) = char::from_u32(ch) {
                self.raw_keys.push(ch);
                if ascii_mode {
                    context.push_input(&ch.to_string());
                    return ProcessResult::Accepted;
                }
            }
            return ProcessResult::Noop;
        }

        // 11. BackSpace / Escape 同步账本。
        if ch == XK_BACKSPACE {
            self.raw_keys.pop();
            self.cached_input.clear();
            self.cached_raw_keys.clear();
            return ProcessResult::Noop;
        }
        if ch == XK_ESCAPE {
            self.raw_keys.clear();
            self.cached_input.clear();
            self.cached_raw_keys.clear();
            return ProcessResult::Noop;
        }

        ProcessResult::Noop
    }
}

/// `speller`：接受字母表内的字符。
#[derive(Default)]
pub struct Speller;

impl Processor for Speller {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        if key.release() || key.ctrl() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }
        let code = key.keycode();
        if !(0x20..0x7f).contains(&code) {
            return ProcessResult::Noop;
        }
        let use_space = config.get_bool("speller/use_space").unwrap_or(false);
        if code == 0x20 && (!use_space || key.shift()) {
            return ProcessResult::Noop;
        }
        let alphabet = alphabet(config);
        let initials = config
            .get_string("speller/initials")
            .filter(|initials| !initials.is_empty())
            .unwrap_or_else(|| alphabet.clone());
        let finals = config.get_string("speller/finals").unwrap_or_default();
        let delimiters = config.get_string("speller/delimiter").unwrap_or_default();
        let ch = char::from_u32(code).unwrap_or('\0');
        if !alphabet.contains(ch) && !delimiters.contains(ch) {
            return ProcessResult::Noop;
        }
        let caret = context.caret_pos();
        let expecting_an_initial =
            if caret == 0 || caret == context.composition().get_current_start_position() {
                true
            } else {
                let previous = context
                    .input()
                    .get(..caret)
                    .and_then(|prefix| prefix.chars().next_back())
                    .unwrap_or('\0');
                finals.contains(previous) || !alphabet.contains(previous)
            };
        if !initials.contains(ch) && expecting_an_initial {
            return ProcessResult::Noop;
        }
        // `Speller::ProcessKeyEvent` 在写入新键前处理 `max_length`/`manual`
        // 模式下的无候选清理；`auto` 在写入并尝试自动上屏后处理。
        let auto_clear = config.get_string("speller/auto_clear").unwrap_or_default();
        // C++ `if (is_initial && AutoSelectAtMaxCodeLength(ctx)) ... else if (...)`
        // ——本键已由最长码自动上屏时跳过前置清理。
        let auto_selected_at_max_code = context.take_auto_selected_at_max_code();
        if !auto_selected_at_max_code
            && matches!(auto_clear.as_str(), "max_length" | "manual")
            && context.menu().is_none()
        {
            let max_code_length = config.get_int("speller/max_code_length").unwrap_or(0);
            if auto_clear == "manual"
                || max_code_length <= 0
                || context.input().len() >= max_code_length as usize
            {
                context.clear();
            }
        }
        context.push_input(&ch.to_string());
        // 编辑输入前标记之前的选中段。
        context.begin_editing();
        ProcessResult::Accepted
    }
}

/// `selector`：候选/翻页导航与数字选词（C++ `Selector`）。
///
/// 四张键表按 `文本方向 | 候选布局` 索引（水平/垂直 × 堆叠/线性）：
/// 默认键位在构造时写入，再按 `selector`、`selector/linear`、
/// `selector/vertical`、`selector/vertical/linear` 的 `bindings` 覆盖；
/// 动作名见 [`SELECTOR_ACTIONS`]。键表未命中时回落数字/自定义选词键。
#[derive(Default)]
pub struct Selector;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectorAction {
    PreviousCandidate,
    NextCandidate,
    PreviousPage,
    NextPage,
    Home,
    End,
}

const SELECTOR_ACTIONS: &[(&str, Option<SelectorAction>)] = &[
    (
        "previous_candidate",
        Some(SelectorAction::PreviousCandidate),
    ),
    ("next_candidate", Some(SelectorAction::NextCandidate)),
    ("previous_page", Some(SelectorAction::PreviousPage)),
    ("next_page", Some(SelectorAction::NextPage)),
    ("home", Some(SelectorAction::Home)),
    ("end", Some(SelectorAction::End)),
    ("noop", None),
];

const XK_KP_HOME: u32 = 0xff95;
const XK_KP_LEFT: u32 = 0xff96;
const XK_KP_UP: u32 = 0xff97;
const XK_KP_RIGHT: u32 = 0xff98;
const XK_KP_DOWN: u32 = 0xff99;
const XK_KP_PAGE_UP: u32 = 0xff9a;
const XK_KP_PAGE_DOWN: u32 = 0xff9b;
const XK_KP_END: u32 = 0xff9c;

/// C++ `KeyBindingProcessor::LoadConfig`：`<section>/bindings` 为按键名到
/// 动作名的映射；`noop` 表示解除该键绑定（从键表删除），未知动作/非法键跳过。
fn load_key_bindings<A: Copy>(
    config: &Config,
    section: &str,
    action_defs: &[(&str, Option<A>)],
    keymap: &mut BTreeMap<KeyEvent, A>,
) {
    let Some(bindings) = config.get_map(&format!("{section}/bindings")) else {
        return;
    };
    for (key_name, item) in bindings.iter() {
        let Some(value) = item.as_value() else {
            continue;
        };
        let action_name = value.to_string_value();
        let Some((_, action)) = action_defs
            .iter()
            .find(|(name, _)| *name == action_name.as_str())
        else {
            continue;
        };
        let mut key = KeyEvent::default();
        if !key.parse(key_name) {
            continue;
        }
        match action {
            Some(action) => {
                keymap.insert(key, *action);
            }
            None => {
                keymap.remove(&key);
            }
        }
    }
}

fn schema_page_size(config: &Config) -> usize {
    let page_size = config.get_int("menu/page_size").unwrap_or(0);
    if page_size < 1 { 5 } else { page_size as usize }
}

fn mark_paging(context: &mut Context) {
    if let Some(segment) = context.composition_mut().segments_mut().last_mut() {
        segment.tags.insert("paging".to_string());
    }
}

fn selector_linear_layout(context: &Context) -> bool {
    context.get_option("_linear") || context.get_option("_horizontal")
}

/// 当前段是否有候选菜单：正常组合看末段段菜单；无组合段的简化状态
///（API 注入候选、无 segmentor 方案）退回 Context 菜单镜像。
fn selector_segment_has_menu(context: &Context) -> bool {
    match context.composition().segments().last() {
        Some(segment) => segment.menu.is_some(),
        None => context.menu().is_some(),
    }
}

fn selector_selected_index(context: &Context) -> Option<usize> {
    match context.composition().segments().last() {
        Some(segment) => Some(segment.selected_index),
        None => context.menu().map(|_| context.highlighted_index()),
    }
}

/// C++ `Selector` 四张默认键表。
fn selector_default_keymap(selector: usize) -> BTreeMap<KeyEvent, SelectorAction> {
    let mut map = BTreeMap::new();
    let mut bind = |code: u32, modifier: i32, action: SelectorAction| {
        map.insert(KeyEvent::new(code, modifier), action);
    };
    match selector {
        // Horizontal | Stacked
        0 => {
            bind(XK_UP, 0, SelectorAction::PreviousCandidate);
            bind(XK_KP_UP, 0, SelectorAction::PreviousCandidate);
            bind(XK_DOWN, 0, SelectorAction::NextCandidate);
            bind(XK_KP_DOWN, 0, SelectorAction::NextCandidate);
            bind(XK_PAGE_UP, 0, SelectorAction::PreviousPage);
            bind(XK_KP_PAGE_UP, 0, SelectorAction::PreviousPage);
            bind(XK_PAGE_DOWN, 0, SelectorAction::NextPage);
            bind(XK_KP_PAGE_DOWN, 0, SelectorAction::NextPage);
            bind(XK_HOME, 0, SelectorAction::Home);
            bind(XK_KP_HOME, 0, SelectorAction::Home);
            bind(XK_END, 0, SelectorAction::End);
            bind(XK_KP_END, 0, SelectorAction::End);
        }
        // Horizontal | Linear
        2 => {
            bind(XK_LEFT, 0, SelectorAction::PreviousCandidate);
            bind(XK_KP_LEFT, 0, SelectorAction::PreviousCandidate);
            bind(XK_RIGHT, 0, SelectorAction::NextCandidate);
            bind(XK_KP_RIGHT, 0, SelectorAction::NextCandidate);
            bind(XK_UP, 0, SelectorAction::PreviousPage);
            bind(XK_KP_UP, 0, SelectorAction::PreviousPage);
            bind(XK_DOWN, 0, SelectorAction::NextPage);
            bind(XK_KP_DOWN, 0, SelectorAction::NextPage);
            bind(XK_PAGE_UP, 0, SelectorAction::PreviousPage);
            bind(XK_KP_PAGE_UP, 0, SelectorAction::PreviousPage);
            bind(XK_PAGE_DOWN, 0, SelectorAction::NextPage);
            bind(XK_KP_PAGE_DOWN, 0, SelectorAction::NextPage);
            bind(XK_HOME, 0, SelectorAction::Home);
            bind(XK_KP_HOME, 0, SelectorAction::Home);
            bind(XK_END, 0, SelectorAction::End);
            bind(XK_KP_END, 0, SelectorAction::End);
        }
        // Vertical | Stacked
        1 => {
            bind(XK_RIGHT, 0, SelectorAction::PreviousCandidate);
            bind(XK_KP_RIGHT, 0, SelectorAction::PreviousCandidate);
            bind(XK_LEFT, 0, SelectorAction::NextCandidate);
            bind(XK_KP_LEFT, 0, SelectorAction::NextCandidate);
            bind(XK_PAGE_UP, 0, SelectorAction::PreviousPage);
            bind(XK_KP_PAGE_UP, 0, SelectorAction::PreviousPage);
            bind(XK_PAGE_DOWN, 0, SelectorAction::NextPage);
            bind(XK_KP_PAGE_DOWN, 0, SelectorAction::NextPage);
            bind(XK_HOME, 0, SelectorAction::Home);
            bind(XK_KP_HOME, 0, SelectorAction::Home);
            bind(XK_END, 0, SelectorAction::End);
            bind(XK_KP_END, 0, SelectorAction::End);
        }
        // Vertical | Linear
        _ => {
            bind(XK_UP, 0, SelectorAction::PreviousCandidate);
            bind(XK_KP_UP, 0, SelectorAction::PreviousCandidate);
            bind(XK_DOWN, 0, SelectorAction::NextCandidate);
            bind(XK_KP_DOWN, 0, SelectorAction::NextCandidate);
            bind(XK_RIGHT, 0, SelectorAction::PreviousPage);
            bind(XK_KP_RIGHT, 0, SelectorAction::PreviousPage);
            bind(XK_LEFT, 0, SelectorAction::NextPage);
            bind(XK_KP_LEFT, 0, SelectorAction::NextPage);
            bind(XK_PAGE_UP, 0, SelectorAction::PreviousPage);
            bind(XK_KP_PAGE_UP, 0, SelectorAction::PreviousPage);
            bind(XK_PAGE_DOWN, 0, SelectorAction::NextPage);
            bind(XK_KP_PAGE_DOWN, 0, SelectorAction::NextPage);
            bind(XK_HOME, 0, SelectorAction::Home);
            bind(XK_KP_HOME, 0, SelectorAction::Home);
            bind(XK_END, 0, SelectorAction::End);
            bind(XK_KP_END, 0, SelectorAction::End);
        }
    }
    map
}

fn selector_action(action: SelectorAction, context: &mut Context, config: &Config) -> bool {
    let linear = selector_linear_layout(context);
    match action {
        SelectorAction::PreviousCandidate => {
            if linear && context.caret_pos() < context.input().len() {
                return false;
            }
            let Some(selected_index) = selector_selected_index(context) else {
                return false;
            };
            if selected_index == 0 {
                return !linear;
            }
            context.highlight(selected_index - 1);
            mark_paging(context);
            true
        }
        SelectorAction::NextCandidate => {
            if linear && context.caret_pos() < context.input().len() {
                return false;
            }
            if !selector_segment_has_menu(context) {
                return false;
            }
            let Some(selected_index) = selector_selected_index(context) else {
                return false;
            };
            let index = selected_index + 1;
            let count = context.prepare_menu(index + 1);
            if count <= index {
                return true;
            }
            context.highlight(index);
            mark_paging(context);
            true
        }
        SelectorAction::PreviousPage => {
            let page_size = schema_page_size(config);
            let Some(selected_index) = selector_selected_index(context) else {
                return false;
            };
            let index = selected_index.saturating_sub(page_size);
            context.highlight(index);
            mark_paging(context);
            true
        }
        SelectorAction::NextPage => {
            if !selector_segment_has_menu(context) {
                return false;
            }
            let Some(selected_index) = selector_selected_index(context) else {
                return false;
            };
            let page_size = schema_page_size(config);
            let mut index = selected_index + page_size;
            let page_start = (index / page_size) * page_size;
            let count = context.prepare_menu(page_start + page_size);
            if count <= page_start {
                let page_down_cycle = config.get_bool("menu/page_down_cycle").unwrap_or(false);
                if page_down_cycle {
                    index = 0;
                } else {
                    return true;
                }
            } else if index >= count {
                index = count - 1;
            }
            context.highlight(index);
            mark_paging(context);
            true
        }
        SelectorAction::Home => {
            let Some(selected_index) = selector_selected_index(context) else {
                return false;
            };
            if selected_index > 0 {
                context.highlight(0);
                return true;
            }
            false
        }
        SelectorAction::End => {
            if context.caret_pos() < context.input().len() {
                return false;
            }
            selector_action(SelectorAction::Home, context, config)
        }
    }
}

fn selector_select_candidate_at(context: &mut Context, index: usize, config: &Config) {
    let Some(selected_index) = selector_selected_index(context) else {
        return;
    };
    let page_size = schema_page_size(config);
    if index >= page_size {
        return;
    }
    let page_start = (selected_index / page_size) * page_size;
    let _ = context.select_menu_candidate(page_start + index);
}

impl Processor for Selector {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        if key.release() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }
        if !selector_segment_has_menu(context) {
            return ProcessResult::Noop;
        }
        if context
            .composition()
            .segments()
            .last()
            .is_some_and(|segment| segment.has_tag("raw"))
        {
            return ProcessResult::Noop;
        }
        let vertical = context.get_option("_vertical");
        let linear = selector_linear_layout(context);
        let selector = (if vertical { 1 } else { 0 }) | (if linear { 2 } else { 0 });
        let mut keymap = selector_default_keymap(selector);
        let section = match selector {
            0 => "selector",
            2 => "selector/linear",
            1 => "selector/vertical",
            _ => "selector/vertical/linear",
        };
        load_key_bindings(config, section, SELECTOR_ACTIONS, &mut keymap);
        if let Some(action) = keymap.get(key).copied()
            && selector_action(action, context, config)
        {
            return ProcessResult::Accepted;
        }
        // C++ `KeyBindingProcessor::ProcessKeyEvent` 的 ctrl/alt 提前返回只是
        // 不再尝试 Shift 回退；返回 kNoop 后仍继续数字选词分支。
        let ch = key.keycode();
        let select_keys = config
            .get_string("menu/alternative_select_keys")
            .unwrap_or_default();
        let index = if !select_keys.is_empty() && !key.ctrl() && (0x20..0x7f).contains(&ch) {
            char::from_u32(ch).and_then(|ch| select_keys.chars().position(|c| c == ch))
        } else if (0x30..=0x39).contains(&ch) {
            Some(((ch - 0x30) + 9) as usize % 10)
        } else if (0xffb0..=0xffb9).contains(&ch) {
            Some(((ch - 0xffb0) + 9) as usize % 10)
        } else {
            None
        };
        if let Some(index) = index {
            selector_select_candidate_at(context, index, config);
            return ProcessResult::Accepted;
        }
        ProcessResult::Noop
    }
}

/// `navigator`：光标导航（按切分点/音节跳转、逐字符移动、Home/End）。
///
/// 键表按文本方向分两张（`navigator`、`navigator/vertical` 的 `bindings`），
/// 动作名见 [`NAVIGATOR_ACTIONS`]；`Shift` 通过 `ShiftAsControl`/`IgnoreShift`
/// 回退匹配（`FallbackOptions::All`）。spans 缓存跨按键保留，`OnSelect`
/// 效果（`select_serial` 变化）时清空。
#[derive(Default)]
pub struct Navigator {
    input: String,
    spans: Spans,
    select_serial: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavigatorAction {
    Rewind,
    Forward,
    LeftByChar,
    RightByChar,
    LeftBySyllable,
    RightBySyllable,
    LeftByCharNoLoop,
    RightByCharNoLoop,
    LeftBySyllableNoLoop,
    RightBySyllableNoLoop,
    Home,
    End,
}

const NAVIGATOR_ACTIONS: &[(&str, Option<NavigatorAction>)] = &[
    ("rewind", Some(NavigatorAction::Rewind)),
    ("forward", Some(NavigatorAction::Forward)),
    ("left_by_char", Some(NavigatorAction::LeftByChar)),
    ("right_by_char", Some(NavigatorAction::RightByChar)),
    ("left_by_syllable", Some(NavigatorAction::LeftBySyllable)),
    ("right_by_syllable", Some(NavigatorAction::RightBySyllable)),
    (
        "left_by_char_no_loop",
        Some(NavigatorAction::LeftByCharNoLoop),
    ),
    (
        "right_by_char_no_loop",
        Some(NavigatorAction::RightByCharNoLoop),
    ),
    (
        "left_by_syllable_no_loop",
        Some(NavigatorAction::LeftBySyllableNoLoop),
    ),
    (
        "right_by_syllable_no_loop",
        Some(NavigatorAction::RightBySyllableNoLoop),
    ),
    ("home", Some(NavigatorAction::Home)),
    ("end", Some(NavigatorAction::End)),
    ("noop", None),
];

fn navigator_default_keymap(orientation: usize) -> BTreeMap<KeyEvent, NavigatorAction> {
    use engine::key_table::CONTROL_MASK;
    let mut map = BTreeMap::new();
    let mut bind = |code: u32, modifier: i32, action: NavigatorAction| {
        map.insert(KeyEvent::new(code, modifier), action);
    };
    match orientation {
        // Horizontal
        0 => {
            bind(XK_LEFT, 0, NavigatorAction::Rewind);
            bind(XK_LEFT, CONTROL_MASK, NavigatorAction::LeftBySyllable);
            bind(XK_KP_LEFT, 0, NavigatorAction::LeftByChar);
            bind(XK_RIGHT, 0, NavigatorAction::Forward);
            bind(XK_RIGHT, CONTROL_MASK, NavigatorAction::RightBySyllable);
            bind(XK_KP_RIGHT, 0, NavigatorAction::RightByChar);
        }
        // Vertical
        _ => {
            bind(XK_UP, 0, NavigatorAction::Rewind);
            bind(XK_UP, CONTROL_MASK, NavigatorAction::LeftBySyllable);
            bind(XK_KP_UP, 0, NavigatorAction::LeftByChar);
            bind(XK_DOWN, 0, NavigatorAction::Forward);
            bind(XK_DOWN, CONTROL_MASK, NavigatorAction::RightBySyllable);
            bind(XK_KP_DOWN, 0, NavigatorAction::RightByChar);
        }
    }
    bind(XK_HOME, 0, NavigatorAction::Home);
    bind(XK_KP_HOME, 0, NavigatorAction::Home);
    bind(XK_END, 0, NavigatorAction::End);
    bind(XK_KP_END, 0, NavigatorAction::End);
    map
}

fn navigator_before_delimiter(config: &Config) -> bool {
    config
        .get_string("navigator/syllable_jump_position")
        .as_deref()
        == Some("before_delimiter")
}

fn navigator_set_caret(context: &mut Context, pos: usize) {
    context.set_caret_pos(pos);
    context.notify_update();
}

impl Navigator {
    /// C++ `Navigator::BeginMove`：标记编辑并维护 spans 缓存；`select_serial`
    /// 变化等价于 C++ `OnSelect` 清空 spans。
    fn begin_move(&mut self, context: &mut Context) {
        context.begin_editing();
        let select_serial = context.select_serial();
        if select_serial != self.select_serial {
            self.select_serial = select_serial;
            self.spans.clear();
        }
        let input = context.input().to_string();
        if self.input != input || context.caret_pos() > self.spans.end() {
            self.input = input;
            self.spans.clear();
            for segment in context.composition().segments() {
                if let Some(candidate) = segment.get_selected_candidate()
                    && let Some(spans) = engine::candidate::phrase_spans(Some(&candidate))
                {
                    self.spans.add_spans(&spans);
                }
                self.spans.add_span(segment.start, segment.end);
            }
        }
    }

    fn jump_left(
        &mut self,
        context: &mut Context,
        config: &Config,
        start_pos: usize,
        loop_: bool,
    ) -> bool {
        let delimiters = config.get_string("speller/delimiter").unwrap_or_default();
        let input = context.input().to_string();
        let caret_pos = context.caret_pos();
        let end_of_translation = self.spans.end();
        let end_of_input = input.len();
        let span_start_pos = skip_delimiters_backward(&input, &delimiters, caret_pos);
        let mut new_pos = if span_start_pos > end_of_translation {
            end_of_translation
        } else if loop_ && span_start_pos <= start_pos {
            if end_of_input > end_of_translation {
                end_of_input
            } else {
                start_pos.max(self.spans.previous_stop(end_of_input))
            }
        } else {
            start_pos.max(self.spans.previous_stop(span_start_pos))
        };
        if navigator_before_delimiter(config) {
            new_pos = skip_delimiters_backward(&input, &delimiters, new_pos);
        }
        if new_pos != caret_pos {
            navigator_set_caret(context, new_pos);
            return true;
        }
        false
    }

    fn jump_right(
        &mut self,
        context: &mut Context,
        config: &Config,
        start_pos: usize,
        loop_: bool,
    ) -> bool {
        let delimiters = config.get_string("speller/delimiter").unwrap_or_default();
        let input = context.input().to_string();
        let caret_pos = context.caret_pos();
        let end_of_translation = self.spans.end();
        let end_of_input = input.len();
        let span_end_pos = skip_delimiters_forward(&input, &delimiters, caret_pos);
        let mut new_pos = if loop_ && span_end_pos == end_of_input {
            self.spans.next_stop(start_pos)
        } else if span_end_pos >= end_of_translation {
            end_of_input
        } else {
            self.spans.next_stop(span_end_pos)
        };
        if navigator_before_delimiter(config) {
            new_pos = skip_delimiters_backward(&input, &delimiters, new_pos);
        }
        if new_pos != caret_pos {
            navigator_set_caret(context, new_pos);
            return true;
        }
        false
    }

    fn move_left(&mut self, context: &mut Context) -> bool {
        let caret_pos = context.caret_pos();
        if caret_pos == 0 {
            return false;
        }
        navigator_set_caret(context, caret_pos - 1);
        true
    }

    fn move_right(&mut self, context: &mut Context) -> bool {
        let caret_pos = context.caret_pos();
        if caret_pos >= context.input().len() {
            return false;
        }
        navigator_set_caret(context, caret_pos + 1);
        true
    }

    fn go_home(&mut self, context: &mut Context) -> bool {
        let caret_pos = context.caret_pos();
        let confirmed_pos = {
            let composition = context.composition();
            let mut confirmed_pos = caret_pos;
            if !composition.segments().is_empty() {
                for segment in composition.segments().iter().rev() {
                    if segment.status >= engine::segmentation::SegmentStatus::Selected {
                        break;
                    }
                    confirmed_pos = segment.start;
                }
            }
            confirmed_pos
        };
        if confirmed_pos < caret_pos {
            navigator_set_caret(context, confirmed_pos);
            return true;
        }
        if caret_pos != 0 {
            navigator_set_caret(context, 0);
            return true;
        }
        false
    }

    fn go_to_end(&mut self, context: &mut Context) -> bool {
        let end_pos = context.input().len();
        if context.caret_pos() != end_pos {
            navigator_set_caret(context, end_pos);
            return true;
        }
        false
    }

    fn dispatch(
        &mut self,
        action: NavigatorAction,
        context: &mut Context,
        config: &Config,
    ) -> bool {
        self.begin_move(context);
        match action {
            NavigatorAction::Rewind => {
                let confirmed_pos = context.composition().get_confirmed_position();
                let caret_pos = context.caret_pos();
                if self.spans.count_in(confirmed_pos, self.spans.end()) > 1
                    && self.spans.has_vertex(caret_pos)
                {
                    self.jump_left(context, config, confirmed_pos, true);
                } else {
                    self.move_left(context);
                }
            }
            NavigatorAction::Forward => {
                let confirmed_pos = context.composition().get_confirmed_position();
                let caret_pos = context.caret_pos();
                if self.spans.count_in(confirmed_pos, self.spans.end()) > 1
                    && self.spans.has_vertex(caret_pos)
                {
                    self.jump_right(context, config, confirmed_pos, true);
                } else {
                    self.move_right(context);
                }
            }
            NavigatorAction::LeftByChar => {
                if !self.move_left(context) {
                    self.go_to_end(context);
                }
            }
            NavigatorAction::RightByChar => {
                if !self.move_right(context) {
                    self.go_home(context);
                }
            }
            NavigatorAction::LeftBySyllable => {
                let confirmed_pos = context.composition().get_confirmed_position();
                self.jump_left(context, config, confirmed_pos, true);
            }
            NavigatorAction::RightBySyllable => {
                let confirmed_pos = context.composition().get_confirmed_position();
                self.jump_right(context, config, confirmed_pos, true);
            }
            NavigatorAction::LeftByCharNoLoop => {
                self.move_left(context);
            }
            NavigatorAction::RightByCharNoLoop => {
                self.move_right(context);
            }
            NavigatorAction::LeftBySyllableNoLoop => {
                let confirmed_pos = context.composition().get_confirmed_position();
                self.jump_left(context, config, confirmed_pos, false);
            }
            NavigatorAction::RightBySyllableNoLoop => {
                self.jump_right(context, config, 0, false);
            }
            NavigatorAction::Home => {
                self.go_home(context);
            }
            NavigatorAction::End => {
                self.go_to_end(context);
            }
        }
        true
    }
}

impl Processor for Navigator {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        if key.release() {
            return ProcessResult::Noop;
        }
        if !context.is_composing() {
            return ProcessResult::Noop;
        }
        let vertical = context.get_option("_vertical");
        let orientation = if vertical { 1 } else { 0 };
        let mut keymap = navigator_default_keymap(orientation);
        let section = if vertical {
            "navigator/vertical"
        } else {
            "navigator"
        };
        load_key_bindings(config, section, NAVIGATOR_ACTIONS, &mut keymap);
        if let Some(action) = keymap.get(key).copied()
            && self.dispatch(action, context, config)
        {
            return ProcessResult::Accepted;
        }
        // `FallbackOptions::All`：ctrl/alt 不再回退；Shift 先当 Control 再忽略。
        if key.ctrl() || key.alt() {
            return ProcessResult::Noop;
        }
        if key.shift() {
            use engine::key_table::{CONTROL_MASK, SHIFT_MASK};
            let shift_as_control =
                KeyEvent::new(key.keycode(), (key.modifier() & !SHIFT_MASK) | CONTROL_MASK);
            if let Some(action) = keymap.get(&shift_as_control).copied()
                && self.dispatch(action, context, config)
            {
                return ProcessResult::Accepted;
            }
            let ignore_shift = KeyEvent::new(key.keycode(), key.modifier() & !SHIFT_MASK);
            if let Some(action) = keymap.get(&ignore_shift).copied()
                && self.dispatch(action, context, config)
            {
                return ProcessResult::Accepted;
            }
        }
        ProcessResult::Noop
    }
}

/// C++ `Navigator::SkipDelimiterBackward`：按字节向左跳过分隔符。
fn skip_delimiters_backward(input: &str, delimiters: &str, mut pos: usize) -> usize {
    let bytes = input.as_bytes();
    let delimiters = delimiters.as_bytes();
    while pos > 0 && delimiters.contains(&bytes[pos - 1]) {
        pos -= 1;
    }
    pos
}

/// C++ `Navigator::SkipDelimiterForward`：按字节向右跳过分隔符（不越过末字节）。
fn skip_delimiters_forward(input: &str, delimiters: &str, mut pos: usize) -> usize {
    let bytes = input.as_bytes();
    let delimiters = delimiters.as_bytes();
    while !bytes.is_empty() && pos + 1 < bytes.len() && delimiters.contains(&bytes[pos]) {
        pos += 1;
    }
    pos
}

/// 当前选中候选是真实 Phrase 时，
/// 按它的音节 spans 回删到上一个切分点。
fn pop_input_by_syllable(context: &mut Context) -> bool {
    let caret = context.caret_pos();
    if caret == 0 {
        return false;
    }
    let Some(candidate) = context.get_selected_candidate() else {
        return false;
    };
    let Some(spans) = engine::candidate::phrase_spans(Some(&candidate)) else {
        return false;
    };
    let stop = spans.previous_stop(caret);
    if stop != caret {
        context.pop_input(caret - stop);
        return true;
    }
    false
}

/// `editor` 的动作（express_editor / fluid_editor 共用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorAction {
    Confirm,
    ToggleSelection,
    CommitComment,
    CommitRawInput,
    CommitScriptText,
    CommitComposition,
    RevertLastEdit,
    BackToPreviousInput,
    BackToPreviousSyllable,
    DeleteCandidate,
    DeleteChar,
    CancelComposition,
    Noop,
}

impl EditorAction {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "confirm" => Self::Confirm,
            "toggle_selection" => Self::ToggleSelection,
            "commit_comment" => Self::CommitComment,
            "commit_raw_input" => Self::CommitRawInput,
            "commit_script_text" => Self::CommitScriptText,
            "commit_composition" => Self::CommitComposition,
            "revert" => Self::RevertLastEdit,
            "back" => Self::BackToPreviousInput,
            "back_syllable" => Self::BackToPreviousSyllable,
            "delete_candidate" => Self::DeleteCandidate,
            "delete" => Self::DeleteChar,
            "cancel" => Self::CancelComposition,
            "noop" => Self::Noop,
            _ => return None,
        })
    }
}

/// 默认按键绑定（express_editor）。
fn default_editor_bindings() -> Vec<((u32, i32), EditorAction)> {
    use engine::key_table::{CONTROL_MASK, SHIFT_MASK};
    vec![
        ((0x20, 0), EditorAction::Confirm),
        ((XK_BACKSPACE, 0), EditorAction::RevertLastEdit),
        (
            (XK_BACKSPACE, CONTROL_MASK),
            EditorAction::BackToPreviousSyllable,
        ),
        ((XK_RETURN, 0), EditorAction::CommitRawInput),
        ((XK_RETURN, CONTROL_MASK), EditorAction::CommitScriptText),
        (
            (XK_RETURN, CONTROL_MASK | SHIFT_MASK),
            EditorAction::CommitComment,
        ),
        ((XK_DELETE, 0), EditorAction::DeleteChar),
        ((XK_DELETE, CONTROL_MASK), EditorAction::DeleteCandidate),
        ((XK_ESCAPE, 0), EditorAction::CancelComposition),
    ]
}

/// `fluid_editor` 的默认键位（句式流：空格断词、回车按句上屏）。
fn default_fluid_editor_bindings() -> Vec<((u32, i32), EditorAction)> {
    use engine::key_table::{CONTROL_MASK, SHIFT_MASK};
    vec![
        ((0x20, 0), EditorAction::Confirm),
        ((XK_BACKSPACE, 0), EditorAction::BackToPreviousInput),
        (
            (XK_BACKSPACE, CONTROL_MASK),
            EditorAction::BackToPreviousSyllable,
        ),
        ((XK_RETURN, 0), EditorAction::CommitComposition),
        ((XK_RETURN, CONTROL_MASK), EditorAction::CommitRawInput),
        ((XK_RETURN, SHIFT_MASK), EditorAction::CommitScriptText),
        (
            (XK_RETURN, CONTROL_MASK | SHIFT_MASK),
            EditorAction::CommitComment,
        ),
        ((XK_DELETE, 0), EditorAction::DeleteChar),
        ((XK_DELETE, CONTROL_MASK), EditorAction::DeleteCandidate),
        ((XK_ESCAPE, 0), EditorAction::CancelComposition),
    ]
}

fn modifier_mask(key: &KeyEvent) -> i32 {
    use engine::key_table::{ALT_MASK, CONTROL_MASK, SHIFT_MASK, SUPER_MASK};
    key.modifier() & (SHIFT_MASK | CONTROL_MASK | ALT_MASK | SUPER_MASK)
}

/// `express_editor` / `fluid_editor`：按 `editor/bindings` 分派编辑动作。
pub struct ExpressEditor {
    loaded: bool,
    fluid: bool,
    char_handler: EditorCharHandler,
    bindings: Vec<((u32, i32), EditorAction)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditorCharHandler {
    DirectCommit,
    AddToInput,
    Noop,
}

impl ExpressEditor {
    /// 句式流编辑器：默认键位与 express_editor 不同。
    pub fn fluid() -> Self {
        Self {
            loaded: false,
            fluid: true,
            char_handler: EditorCharHandler::AddToInput,
            bindings: default_fluid_editor_bindings(),
        }
    }

    fn ensure_loaded(&mut self, config: &Config) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.bindings = if self.fluid {
            default_fluid_editor_bindings()
        } else {
            default_editor_bindings()
        };
        if let Some(handler) = config.get_string("editor/char_handler") {
            self.char_handler = match handler.as_str() {
                "direct_commit" => EditorCharHandler::DirectCommit,
                "add_to_input" => EditorCharHandler::AddToInput,
                "noop" => EditorCharHandler::Noop,
                _ => self.char_handler,
            };
        }
        if let Some(map) = config.get_map("editor/bindings") {
            for (key_name, value) in map.iter() {
                let Some(action) = value
                    .as_value()
                    .and_then(|value| EditorAction::parse(value.to_string_value().as_str()))
                else {
                    continue;
                };
                let mut key = KeyEvent::default();
                if !key.parse(key_name) {
                    continue;
                }
                let binding = (key.keycode(), modifier_mask(&key));
                self.bindings.retain(|(existing, _)| *existing != binding);
                self.bindings.push((binding, action));
            }
        }
    }

    fn run_action(&mut self, action: EditorAction, context: &mut Context) -> ProcessResult {
        match action {
            EditorAction::Confirm => {
                // 与参考实现 `Editor::Confirm` 一致：先确认**当前高亮**的候选，
                // 没有候选菜单才把整串编码原样上屏。原来写死选第 0 个，
                // 用方向键移动高亮之后按空格就会上屏错的候选。
                if self.fluid
                    && context.menu().is_some()
                    && context
                        .composition()
                        .back()
                        .and_then(|segment| segment.get_selected_candidate())
                        .is_some()
                {
                    context.clear_menu();
                    context.request_confirm_selection();
                    return ProcessResult::Accepted;
                }
                if context.menu().is_some() {
                    let index = context.highlighted_index();
                    if context.select_menu_candidate(index) {
                        return ProcessResult::Accepted;
                    }
                }
                if context.input().is_empty() {
                    return ProcessResult::Noop;
                }
                // 参考实现 `Editor::Confirm`：`ConfirmCurrentSelection() ||
                // Commit()`。fluid 下首次空格已确认候选并 `forward()` 出空尾段，
                // 再次空格对空尾段确认失败，应提交整个 composition（含已确认候选，
                // 并走学习链路），而不是把整串编码当 raw 上屏。
                // express_editor 首次空格即 `_auto_commit` 提交，不会留空尾段；
                // 无 translator 的纯输入方案末段是 raw 段（end != start），
                // 两者都不受影响。
                if context.composition().back().is_some_and(|segment| {
                    segment.end == segment.start && segment.get_selected_candidate().is_none()
                }) {
                    context.request_commit_composition();
                    return ProcessResult::Accepted;
                }
                let input = context.input().to_string();
                context.request_commit(input, "raw");
                ProcessResult::Accepted
            }
            EditorAction::CommitComment => {
                let comment = context
                    .menu_mut()
                    .and_then(|menu| menu.get_candidate_at(0))
                    .map(|candidate| candidate.comment())
                    .filter(|comment| !comment.is_empty());
                if let Some(comment) = comment {
                    context.request_sink_text(comment);
                }
                ProcessResult::Accepted
            }
            EditorAction::CommitRawInput => {
                if context.input().is_empty() {
                    return ProcessResult::Noop;
                }
                if context.is_composing() {
                    context.clear_non_confirmed_composition();
                    context.request_commit_composition();
                    return ProcessResult::Accepted;
                }
                let input = context.input().to_string();
                context.request_commit(input, "raw");
                ProcessResult::Accepted
            }
            EditorAction::CommitScriptText => {
                if context.input().is_empty() {
                    return ProcessResult::Noop;
                }
                context.request_script_commit();
                ProcessResult::Accepted
            }
            EditorAction::CommitComposition => {
                // 参考实现 `Editor::CommitComposition`：有高亮候选就确认它，
                // 否则提交整串输入。
                if self.fluid
                    && context.menu().is_some()
                    && context
                        .composition()
                        .back()
                        .and_then(|segment| segment.get_selected_candidate())
                        .is_some()
                {
                    context.request_confirm_selection();
                    context.request_commit_composition();
                    return ProcessResult::Accepted;
                }
                if context.menu().is_some() {
                    let index = context.highlighted_index();
                    if context.select_menu_candidate(index) {
                        return ProcessResult::Accepted;
                    }
                }
                // 参考实现 `Editor::CommitComposition`：确认失败或确认后无菜单
                // 时走 `Context::Commit()`，提交已确认段而非把整串编码当 raw。
                // fluid 下首次空格已确认候选并 forward 出空尾段，此时菜单为空；
                // 若直接 raw 上屏会丢掉已确认段与学习（如 b,n,i,space,Return
                // 的「把你」sentence 候选）。express_editor 的 Return 绑定是
                // CommitRawInput，不受此分支影响。
                if context.composition().back().is_some_and(|segment| {
                    segment.end == segment.start && segment.get_selected_candidate().is_none()
                }) {
                    context.request_commit_composition();
                    return ProcessResult::Accepted;
                }
                if context.input().is_empty() {
                    return ProcessResult::Noop;
                }
                let input = context.input().to_string();
                context.request_commit(input, "raw");
                ProcessResult::Accepted
            }
            EditorAction::RevertLastEdit => {
                // 优先重开上一次选择；
                // 否则回删一个字符并重开上一段。
                if context.reopen_previous_selection() {
                    ProcessResult::Accepted
                } else if context.pop_input(1) {
                    context.reopen_previous_segment();
                    ProcessResult::Accepted
                } else {
                    ProcessResult::Noop
                }
            }
            EditorAction::BackToPreviousInput => {
                // 退回到上一次输入段/选择。
                if context.reopen_previous_segment()
                    || context.reopen_previous_selection()
                    || context.pop_input(1)
                {
                    ProcessResult::Accepted
                } else {
                    ProcessResult::Noop
                }
            }
            EditorAction::BackToPreviousSyllable => {
                if context.reopen_previous_selection() {
                    return ProcessResult::Accepted;
                }
                let popped = pop_input_by_syllable(context) || context.pop_input(1);
                if popped {
                    let input = context.input().to_string();
                    context.composition_mut().reset(&input);
                    context.reopen_previous_segment();
                    ProcessResult::Accepted
                } else {
                    ProcessResult::Noop
                }
            }
            EditorAction::DeleteChar => {
                context.delete_input(1);
                ProcessResult::Accepted
            }
            EditorAction::DeleteCandidate => {
                context.request_delete_candidate();
                ProcessResult::Accepted
            }
            EditorAction::ToggleSelection => {
                if !context.reopen_previous_segment() {
                    if context.menu().is_some() {
                        if self.fluid
                            && context
                                .composition()
                                .back()
                                .and_then(|segment| segment.get_selected_candidate())
                                .is_some()
                        {
                            context.clear_menu();
                            context.request_confirm_selection();
                        } else {
                            let index = context.highlighted_index();
                            let _ = context.select_menu_candidate(index);
                        }
                    } else {
                        context.request_confirm_selection();
                    }
                }
                ProcessResult::Accepted
            }
            EditorAction::Noop => ProcessResult::Noop,
            EditorAction::CancelComposition => {
                if !context.is_composing() && context.menu().is_none() {
                    return ProcessResult::Noop;
                }
                // 有旧段先退回到旧段起点，否则清空。
                if !context.clear_previous_segment() {
                    context.clear();
                }
                context.clear_menu();
                ProcessResult::Accepted
            }
        }
    }
}

impl Default for ExpressEditor {
    fn default() -> Self {
        Self {
            loaded: false,
            fluid: false,
            char_handler: EditorCharHandler::DirectCommit,
            bindings: default_editor_bindings(),
        }
    }
}

impl Processor for ExpressEditor {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        if key.release() {
            return ProcessResult::Noop;
        }
        self.ensure_loaded(config);

        let binding = (key.keycode(), modifier_mask(key));
        if let Some((_, action)) = self.bindings.iter().find(|(bound, _)| *bound == binding) {
            let action = *action;
            return self.run_action(action, context);
        }

        let code = key.keycode();
        if !key.ctrl() && !key.alt() && !key.super_key() && (0x21..0x7f).contains(&code) {
            match self.char_handler {
                EditorCharHandler::AddToInput => {
                    if let Some(ch) = char::from_u32(code) {
                        context.push_input(&ch.to_string());
                        context.begin_editing();
                        return ProcessResult::Accepted;
                    }
                }
                EditorCharHandler::DirectCommit => {
                    if context.is_composing() {
                        context.request_commit_composition();
                        return ProcessResult::Rejected;
                    }
                }
                EditorCharHandler::Noop => {}
            }
        }
        ProcessResult::Noop
    }
}

/// 带配置的标点分段器（Engine 的 Segmentor 工厂无法传 Config）。
pub struct PunctSegmentorWithConfig {
    shapes: Vec<(String, ConfigMapClone)>,
    digit_separators: String,
}

type ConfigMapClone = config::ConfigMap;

impl PunctSegmentorWithConfig {
    pub fn from_config(config: &Config) -> Self {
        let mut shapes = Vec::new();
        for shape in ["half_shape", "full_shape", "symbols"] {
            if let Some(map) = config.get_map(&format!("punctuator/{shape}")) {
                shapes.push((shape.to_string(), map.clone()));
            }
        }
        let digit_separators = config
            .get_string("punctuator/digit_separators")
            .unwrap_or_else(|| ".:".to_string());
        Self {
            shapes,
            digit_separators,
        }
    }

    fn definition(&self, shape: &str, key: &str) -> Option<&ConfigItem> {
        punct_definition_in(&self.shapes, shape, key)
    }
}

impl Segmentor for PunctSegmentorWithConfig {
    fn proceed(&mut self, segmentation: &mut Segmentation, context: &Context) -> bool {
        let input = segmentation.input();
        let start = segmentation.get_current_start_position();
        if start >= input.len() {
            return false;
        }
        let Some(ch) = input[start..].chars().next() else {
            return true;
        };
        if !(0x20..0x7f).contains(&(ch as u32)) || ch.is_ascii_alphanumeric() {
            return true;
        }
        let shape = if context.get_option("full_shape") {
            "full_shape"
        } else {
            "half_shape"
        };
        let key = ch.to_string();
        if self.definition(shape, &key).is_none() {
            return true;
        }
        let mut segment = Segment::new(start, start + 1);
        let digit_number =
            start == 0 && self.digit_separators.contains(ch) && is_after_digit_number(context);
        if digit_number && input.as_bytes().get(start + 1) == Some(&b' ') {
            // C++ `PunctSegmentor::Proceed`：数字分隔符后紧跟空格时把空格并入段
            // （「space to be committed directly」），PunctTranslator 输出 `. `。
            segment.end += 1;
        }
        let tag = if digit_number {
            "punct_number"
        } else {
            "punct"
        };
        segment.tags.insert(tag.to_string());
        segmentation.add_segment(segment);
        false
    }
}

/// `punct_translator`：把 `punct` 段翻译成 `punctuator/<shape>` 里的候选。
pub struct PunctTranslator {
    shapes: Vec<(String, ConfigMapClone)>,
}

impl PunctTranslator {
    pub fn from_config(config: &Config) -> Self {
        let segmentor = PunctSegmentorWithConfig::from_config(config);
        Self {
            shapes: segmentor.shapes,
        }
    }
}

impl From<Vec<(String, ConfigMapClone)>> for PunctTranslator {
    fn from(shapes: Vec<(String, ConfigMapClone)>) -> Self {
        Self { shapes }
    }
}

impl engine::translator::Translator for PunctTranslator {
    fn translate(
        &mut self,
        _input: &str,
        _segmentation: &Segmentation,
    ) -> Option<Box<dyn engine::translation::Translation>> {
        // 没有上下文就不知道全/半角，留给 `translate_in`。
        None
    }

    fn translate_in(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
        context: &Context,
    ) -> Option<Box<dyn engine::translation::Translation>> {
        // 参考实现按当前开关取表；翻译的是「当前段」，多段标点累积时是末尾那段。
        let shape = if context.get_option("full_shape") {
            "full_shape"
        } else {
            "half_shape"
        };
        let full_input = input == context.input();
        let find_tag = |tag: &str| {
            if full_input {
                segmentation
                    .segments()
                    .iter()
                    .rev()
                    .find(|segment| segment.has_tag(tag))
            } else {
                segmentation.segments().iter().find(|segment| {
                    segment.has_tag(tag)
                        && context.input().get(segment.start..segment.end) == Some(input)
                })
            }
        };
        if let Some(segment) = find_tag("punct_number") {
            let key = if full_input {
                input
                    .get(segment.start..segment.end)
                    .unwrap_or(input)
                    .to_string()
            } else {
                input.to_string()
            };
            if key.is_empty() {
                return None;
            }
            // C++ `PunctTranslator` 的 `formatter_` 即 `ShapeFormatter`：全角态把
            // 候选文本按半角→全角转换（`PunctTranslator::Query` 的 punct_number 分支）。
            let key = punct_shape_format(&key, context.get_option("full_shape"));
            let one_key = segment.end.saturating_sub(segment.start) == 1;
            let candidate = engine::candidate::SimpleCandidate::new(
                "punct",
                segment.start,
                segment.end,
                key.clone(),
            )
            .with_comment(punct_comment(&key))
            .with_preedit(if one_key { key } else { String::new() });
            let mut translation = engine::translation::FifoTranslation::new();
            translation.append(std::sync::Arc::new(candidate));
            return Some(Box::new(translation));
        }
        let segment = find_tag("punct")?;
        // `translate_segments` 传入的是段文本（绝对 start 不一定从 0 起），
        // `install_context_menu_fallback` 传入的是完整输入；两种口径都要能取到段文本。
        let key = if full_input {
            input
                .get(segment.start..segment.end)
                .filter(|text| !text.is_empty())
                .unwrap_or(input)
        } else {
            input
        };
        let item = punct_definition_in(&self.shapes, shape, key)?;
        let values = punct_values(item);
        if values.is_empty() {
            return None;
        }
        // 单键段带全/半角提示与 preedit。
        let one_key = segment.end.saturating_sub(segment.start) == 1;
        let mut translation = engine::translation::FifoTranslation::new();
        for value in values {
            let candidate = engine::candidate::SimpleCandidate::new(
                "punct",
                segment.start,
                segment.end,
                value.clone(),
            )
            .with_comment(punct_comment(&value))
            .with_preedit(if one_key { value } else { String::new() });
            translation.append(std::sync::Arc::new(candidate));
        }
        Some(Box::new(translation))
    }
}

/// C++ `ShapeFormatter::Format`：`full_shape` 开启时把文本里的半角空格/可打印
/// ASCII 转成全角；整串都不在 `0x20..=0x7e` 时原样返回。
fn punct_shape_format(text: &str, full_shape: bool) -> String {
    if !full_shape {
        return text.to_string();
    }
    let bytes = text.as_bytes();
    if bytes.iter().all(|&byte| !(0x20..=0x7e).contains(&byte)) {
        return text.to_string();
    }
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        if byte == 0x20 {
            out.extend_from_slice("\u{3000}".as_bytes());
        } else if byte > 0x20 && byte <= 0x7e {
            let full = 0xFF01u32 + u32::from(byte - 0x21);
            if let Some(ch) = char::from_u32(full) {
                let mut buf = [0u8; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_string())
}

/// 标点定义查询：先查当前形状的表，再退回 `punctuator/symbols`（参考实现
/// `PunctConfig::GetPunctDefinition` 的顺序）。
fn punct_definition<'a>(config: &'a Config, shape: &str, key: &str) -> Option<&'a ConfigItem> {
    config
        .get_map(&format!("punctuator/{shape}"))
        .and_then(|map| map.get(key))
        .or_else(|| {
            config
                .get_map("punctuator/symbols")
                .and_then(|map| map.get(key))
        })
}

fn punct_definition_in<'a>(
    shapes: &'a [(String, ConfigMapClone)],
    shape: &str,
    key: &str,
) -> Option<&'a ConfigItem> {
    let find = |name: &str| {
        shapes
            .iter()
            .find(|(candidate, _)| candidate == name)
            .and_then(|(_, map)| map.get(key))
    };
    find(shape).or_else(|| find("symbols"))
}

/// 标点候选 comment：按候选字符判定全/半角。
fn punct_comment(punct: &str) -> String {
    let half_shape = "〔半角〕";
    let full_shape = "〔全角〕";
    let mut is_half = false;
    let mut is_full = false;
    let mut chars = punct.chars();
    if let Some(ch) = chars.next()
        && chars.next().is_none()
    {
        // length == 1 unicode character
        let cp = ch as u32;
        let is_ascii = (0x20..0x7f).contains(&cp);
        let is_ideographic_space = cp == 0x3000;
        let is_full_shape_ascii = (0xFF01..=0xFF5E).contains(&cp);
        let is_kana = (0x30A1..=0x30FC).contains(&cp)
            || matches!(cp, 0x3001 | 0x3002 | 0x300C | 0x300D | 0x309B | 0x309C);
        let is_half_shape_kana = (0xFF61..=0xFF9F).contains(&cp);
        let is_hangul = (0x3131..=0x3164).contains(&cp);
        let is_half_shape_hangul = (0xFFA0..=0xFFDC).contains(&cp);
        let is_full_shape_narrow_symbol =
            cp == 0xFF5F || cp == 0xFF60 || (0xFFE0..=0xFFE6).contains(&cp);
        let is_narrow_symbol = matches!(
            cp,
            0x00A2 | 0x00A3 | 0x00A5 | 0x00A6 | 0x00AC | 0x00AF | 0x2985 | 0x2986
        );
        let is_half_shape_wide_symbol = (0xFFE8..=0xFFEE).contains(&cp);
        let is_wide_symbol =
            (0x2190..=0x2193).contains(&cp) || matches!(cp, 0x2502 | 0x25A0 | 0x25CB);
        is_half = is_ascii
            || is_half_shape_kana
            || is_half_shape_hangul
            || is_narrow_symbol
            || is_half_shape_wide_symbol;
        is_full = is_ideographic_space
            || is_full_shape_ascii
            || is_kana
            || is_hangul
            || is_full_shape_narrow_symbol
            || is_wide_symbol;
    }
    if is_half {
        half_shape.to_string()
    } else if is_full {
        full_shape.to_string()
    } else {
        String::new()
    }
}

fn is_after_digit_number(context: &Context) -> bool {
    context.commit_history().last().is_some_and(|record| {
        (record.commit_type == "thru" || record.commit_type == "raw")
            && record
                .text
                .as_bytes()
                .last()
                .is_some_and(u8::is_ascii_digit)
    })
}

fn punct_values(item: &ConfigItem) -> Vec<String> {
    match item {
        ConfigItem::Value(value) => vec![value.to_string_value()],
        ConfigItem::List(list) => list
            .iter()
            .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
            .collect(),
        ConfigItem::Map(map) => {
            if let Some(value) = map.get_value("commit") {
                vec![value.to_string_value()]
            } else if let Some(list) = map.get("pair").and_then(ConfigItem::as_list) {
                list.iter()
                    .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                    .collect()
            } else {
                Vec::new()
            }
        }
        ConfigItem::Null => Vec::new(),
    }
}

/// `punctuator`：`punctuator/<shape>` 映射与动作分派。
#[derive(Default)]
pub struct Punctuator;

/// 标点 `PushInput`/重转之后、同步重组完成时的后续动作（C++ `ProcessKeyEvent`
/// 在 `Compose` 之后立刻执行的 `punctuation_is_translated` 分支）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PunctuatorAction {
    None,
    /// `ConfirmCurrentSelection()`（唯一值定义 / 成对奇偶切换后确认）。
    ConfirmSelection,
    /// `ctx->Commit()`（带 `commit` 的标点定义直出）。
    CommitComposition,
    /// `ctx->composition().Forward()`（数字分隔符非提交模式）。
    ForwardComposition,
}

fn punctuator_shape(context: &Context) -> &'static str {
    if context.get_option("full_shape") {
        "full_shape"
    } else {
        "half_shape"
    }
}

fn punctuation_is_translated(context: &Context, tag: &str) -> bool {
    let Some(segment) = context.composition().segments().last() else {
        return false;
    };
    if !segment.has_tag(tag) {
        return false;
    }
    segment
        .get_selected_candidate()
        .is_some_and(|candidate| candidate.candidate_type() == "punct")
}

fn is_after_digit_separator(context: &Context) -> bool {
    context
        .composition()
        .segments()
        .first()
        .is_some_and(|segment| {
            segment.has_tag("punct_number")
                && segment.end.saturating_sub(segment.start) == context.input().len()
        })
}

fn reconvert_digit_separator_as_punct(
    key: &str,
    digit_separators: &str,
    context: &mut Context,
) -> bool {
    if digit_separators.is_empty() || context.input() != key {
        return false;
    }
    let first_is_punct_number = context
        .composition()
        .segments()
        .first()
        .is_some_and(|segment| segment.has_tag("punct_number"));
    if !first_is_punct_number {
        return false;
    }
    if let Some(segment) = context.composition_mut().segments_mut().first_mut() {
        segment.tags.remove("punct_number");
        segment.tags.insert("punct".to_string());
        segment.status = engine::segmentation::SegmentStatus::Void;
    }
    context.reopen_previous_segment();
    true
}

impl Punctuator {
    /// C++ `AlternatePunct`：仅列表定义；末段为 `punct` 且输入切片等于按键时
    /// 前进一个候选下标（不发 update，只改选中项并回到 guess）。
    fn alternate_punct(key: &str, item: &ConfigItem, context: &mut Context) -> bool {
        if !matches!(item, ConfigItem::List(_)) {
            return false;
        }
        let Some(segment) = context.composition().segments().last() else {
            return false;
        };
        if segment.status <= engine::segmentation::SegmentStatus::Void
            || !segment.has_tag("punct")
            || context.input().get(segment.start..segment.end) != Some(key)
        {
            return false;
        }
        let selected_index = segment.selected_index;
        let candidate_count = segment
            .menu
            .as_ref()
            .map(|cell| {
                let mut menu = cell.borrow_mut();
                let _ = menu.prepare(selected_index + 2);
                menu.candidate_count()
            })
            .unwrap_or(0);
        if candidate_count == 0 {
            return false;
        }
        let next = (selected_index + 1) % candidate_count;
        if let Some(segment) = context.composition_mut().segments_mut().last_mut() {
            segment.selected_index = next;
            segment.status = engine::segmentation::SegmentStatus::Guess;
        }
        context.set_highlighted_index(next);
        true
    }
}

/// C++ `ProcessKeyEvent` 在 `ReconvertDigitSeparatorAsPunct || PushInput` 之后、
/// 同步重组完成时执行的判定：唯一值确认 / 自动提交 / 成对奇偶确认。
pub fn punctuator_post_action(
    context: &mut Context,
    config: &Config,
    key: &str,
) -> PunctuatorAction {
    if !punctuation_is_translated(context, "punct") {
        return PunctuatorAction::None;
    }
    let shape = punctuator_shape(context);
    let Some(item) = punct_definition(config, shape, key) else {
        return PunctuatorAction::None;
    };
    if matches!(item, ConfigItem::Value(_)) {
        return PunctuatorAction::ConfirmSelection;
    }
    let ConfigItem::Map(map) = item else {
        return PunctuatorAction::None;
    };
    if map.get_value("commit").is_some() {
        return PunctuatorAction::CommitComposition;
    }
    if map.get("pair").is_some() {
        let Some(segment) = context.composition().segments().last() else {
            return PunctuatorAction::None;
        };
        if segment.status <= engine::segmentation::SegmentStatus::Void || !segment.has_tag("punct")
        {
            return PunctuatorAction::None;
        }
        let ready = segment
            .menu
            .as_ref()
            .is_some_and(|cell| cell.borrow_mut().prepare(2) >= 2);
        if !ready {
            return PunctuatorAction::None;
        }
        let oddness_key = format!("{shape}:{key}");
        let oddness = context.bump_punct_pair_oddness(&oddness_key);
        let selected = context
            .composition()
            .segments()
            .last()
            .map(|segment| segment.selected_index)
            .unwrap_or(0);
        let next = (selected as i32 + oddness).rem_euclid(2) as usize;
        if let Some(segment) = context.composition_mut().segments_mut().last_mut() {
            segment.selected_index = next;
        }
        context.set_highlighted_index(next);
        return PunctuatorAction::ConfirmSelection;
    }
    PunctuatorAction::None
}

/// 数字分隔符推入后的判定（C++ `ConvertDigitSeparator` 的
/// `punctuation_is_translated("punct_number")` 分支）。
pub fn punctuator_digit_separator_action(context: &mut Context, commit: bool) -> PunctuatorAction {
    if !punctuation_is_translated(context, "punct_number") {
        return PunctuatorAction::None;
    }
    if commit {
        PunctuatorAction::CommitComposition
    } else {
        PunctuatorAction::ForwardComposition
    }
}

impl Processor for Punctuator {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        if key.release() || key.ctrl() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }
        let code = key.keycode();
        if !(0x20..0x7f).contains(&code) {
            return ProcessResult::Noop;
        }
        let Some(ch) = char::from_u32(code) else {
            return ProcessResult::Noop;
        };
        if context.get_option("ascii_punct") {
            return ProcessResult::Noop;
        }
        let key_text = ch.to_string();
        // 数字分隔符段（`1.`）后紧跟数字或空格：中止组合、把整段与当前字符
        // 一起推入并提交（C++：`AbortComposition → PushInput(s) → Commit`）。
        if (ch.is_ascii_digit() || ch == ' ') && is_after_digit_separator(context) {
            let combined = {
                let first = context
                    .composition()
                    .segments()
                    .first()
                    .map(|segment| (segment.start, segment.end))
                    .unwrap_or((0, 0));
                let mut text = context
                    .input()
                    .get(first.0..first.1)
                    .unwrap_or_default()
                    .to_string();
                text.push(ch);
                text
            };
            context.abort_composition();
            context.push_input(&combined);
            context.request_commit_composition();
            return ProcessResult::Accepted;
        }
        let use_space = config.get_bool("punctuator/use_space").unwrap_or(false);
        if !use_space && ch == ' ' && context.is_composing() {
            return ProcessResult::Noop;
        }
        let digit_separators = config
            .get_string("punctuator/digit_separators")
            .unwrap_or_else(|| ".:".to_string());
        // ConvertDigitSeparator：整数/分隔符后的数字直出场景，在无组合时把分隔
        // 符推入输入，重组后由 `punctuator_digit_separator_action` 决定提交/前移。
        if digit_separators.contains(ch)
            && context.composition().is_empty()
            && is_after_digit_number(context)
        {
            let separator_commit = config
                .get_string("punctuator/digit_separator_action")
                .is_some_and(|action| action == "commit");
            context.push_input(&key_text);
            context.set_pending_punctuator_digit_separator(separator_commit);
            return ProcessResult::Accepted;
        }
        let shape = punctuator_shape(context);
        // 未定义就放行给应用（否则 `-`、`=` 这类没配的符号会被吞掉，打不出来）。
        let Some(item) = punct_definition(config, shape, &key_text) else {
            return ProcessResult::Noop;
        };
        if Punctuator::alternate_punct(&key_text, item, context) {
            return ProcessResult::Accepted;
        }
        let reconverted = reconvert_digit_separator_as_punct(&key_text, &digit_separators, context);
        if !reconverted {
            context.push_input(&key_text);
        }
        // `Reconvert || PushInput` 命中后进入 `punctuation_is_translated` 分支；
        // 重组在 Engine 收尾，故把按键记下由 Session 在重组后执行动作判定。
        context.set_pending_punctuator_key(&key_text);
        ProcessResult::Accepted
    }
}

/// `recognizer`：输入加上当前字符命中 `recognizer/patterns` 时消费该键，
/// 防止 Speller/Punctuator 抢先处理（tag/segment 仍由 API/Lua 处理）。
#[derive(Default)]
pub struct Recognizer;

impl Processor for Recognizer {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        if key.release() || key.ctrl() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }
        let code = key.keycode();
        if !(0x20..0x7f).contains(&code) {
            return ProcessResult::Noop;
        }
        let Some(patterns) = config.get_map("recognizer/patterns") else {
            return ProcessResult::Noop;
        };
        if code == 0x20 && !config.get_bool("recognizer/use_space").unwrap_or(false) {
            return ProcessResult::Noop;
        }
        let Some(ch) = char::from_u32(code) else {
            return ProcessResult::Noop;
        };
        let input = format!("{}{}", context.input(), ch);
        let confirmed = context.composition().get_confirmed_position();
        let active = input.get(confirmed..).unwrap_or(&input);
        let current_end = context.composition().get_current_end_position();
        let segment_starts: Vec<usize> = context
            .composition()
            .segments()
            .iter()
            .map(|segment| segment.start)
            .collect();
        for (_, value) in patterns.iter() {
            let Some(value) = value.as_value().map(|value| value.to_string_value()) else {
                continue;
            };
            let Ok(pattern) = Regex::new(&value) else {
                continue;
            };
            let Some(found) = pattern.find(active).ok().flatten() else {
                continue;
            };
            let start = confirmed + found.start();
            if found.end() == active.len()
                && (start == current_end || segment_starts.contains(&start))
            {
                context.push_input(&ch.to_string());
                return ProcessResult::Accepted;
            }
        }
        ProcessResult::Noop
    }
}

/// `key_binder`：条件绑定（`send`/`send_sequence`/`toggle`/`set_option`/
/// `unset_option`/`select`）与翻页键重释（`.` 后接字母）。
#[derive(Default)]
pub struct KeyBinder {
    /// 上一记真正派发过翻页动作的按键键码（`0` 表示无）。
    last_paging_key: u32,
    /// 连续命中翻页绑定的次数（C++ `paging_keystroke_count_`）。
    paging_keystroke_count: u32,
}

fn binding_condition_matches(when: &str, context: &Context) -> bool {
    match when {
        "composing" => context.is_composing(),
        "has_menu" => context.has_menu() && !context.get_option("ascii_mode"),
        "paging" => context
            .composition()
            .segments()
            .last()
            .is_some_and(|segment| segment.has_tag("paging")),
        "predicting" => context
            .composition()
            .segments()
            .last()
            .is_some_and(|segment| segment.has_tag("prediction")),
        "always" => true,
        _ => false,
    }
}

/// `when` 条件在 C++ `KeyBindingConditions` 集合里的枚举序（越小越优先）。
/// C++ 中同一按键的多条绑定按 `whence` 升序排列，同 `whence` 后声明的排在前面。
fn binding_condition_rank(when: &str) -> Option<u8> {
    match when {
        "predicting" => Some(1),
        "paging" => Some(2),
        "has_menu" => Some(3),
        "composing" => Some(4),
        "always" => Some(5),
        _ => None,
    }
}

/// 方案 `switches[]` 一项的解析视图（C++ `Switches` 所需子集）。
struct KbSwitch {
    radio: bool,
    name: String,
    options: Vec<String>,
    reset_value: i32,
}

#[derive(Clone)]
struct KbSwitchOption {
    radio: bool,
    option_name: String,
    reset_value: i32,
    switch_index: usize,
    option_index: usize,
}

fn kb_parse_switches(config: &Config) -> Vec<KbSwitch> {
    let Some(list) = config.get_list("switches") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in list.iter() {
        let Some(map) = item.as_map() else {
            continue;
        };
        let reset_value = map
            .get_value("reset")
            .map(|value| value.to_string_value())
            .and_then(|text| text.trim().parse::<i32>().ok())
            .unwrap_or(-1);
        if let Some(name) = map.get_value("name").map(|value| value.to_string_value()) {
            out.push(KbSwitch {
                radio: false,
                name,
                options: Vec::new(),
                reset_value,
            });
        } else if let Some(options) = map.get("options").and_then(ConfigItem::as_list) {
            let options: Vec<String> = options
                .iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .collect();
            out.push(KbSwitch {
                radio: true,
                name: String::new(),
                options,
                reset_value,
            });
        }
    }
    out
}

fn kb_option_by_name(switches: &[KbSwitch], name: &str) -> Option<KbSwitchOption> {
    for (switch_index, switch) in switches.iter().enumerate() {
        if switch.radio {
            for (option_index, option) in switch.options.iter().enumerate() {
                if option == name {
                    return Some(KbSwitchOption {
                        radio: true,
                        option_name: option.clone(),
                        reset_value: switch.reset_value,
                        switch_index,
                        option_index,
                    });
                }
            }
        } else if switch.name == name {
            return Some(KbSwitchOption {
                radio: false,
                option_name: switch.name.clone(),
                reset_value: switch.reset_value,
                switch_index,
                option_index: 0,
            });
        }
    }
    None
}

fn kb_option_by_index(switches: &[KbSwitch], index: usize) -> Option<KbSwitchOption> {
    let switch = switches.get(index)?;
    if switch.radio {
        let first = switch.options.first()?;
        Some(KbSwitchOption {
            radio: true,
            option_name: first.clone(),
            reset_value: switch.reset_value,
            switch_index: index,
            option_index: 0,
        })
    } else {
        Some(KbSwitchOption {
            radio: false,
            option_name: switch.name.clone(),
            reset_value: switch.reset_value,
            switch_index: index,
            option_index: 0,
        })
    }
}

fn kb_radio_selected(
    switches: &[KbSwitch],
    option: &KbSwitchOption,
    context: &Context,
) -> Option<KbSwitchOption> {
    let switch = switches.get(option.switch_index)?;
    for (index, name) in switch.options.iter().enumerate() {
        if context.get_option(name) {
            return Some(KbSwitchOption {
                radio: true,
                option_name: name.clone(),
                reset_value: switch.reset_value,
                switch_index: option.switch_index,
                option_index: index,
            });
        }
    }
    None
}

fn kb_radio_select(context: &mut Context, switches: &[KbSwitch], target: &KbSwitchOption) {
    let Some(switch) = switches.get(target.switch_index) else {
        return;
    };
    for (index, name) in switch.options.iter().enumerate() {
        let value = index == target.option_index;
        if context.get_option(name) != value {
            context.set_option(name, value);
        }
    }
}

fn kb_cycle(switches: &[KbSwitch], current: &KbSwitchOption) -> Option<KbSwitchOption> {
    let switch = switches.get(current.switch_index)?;
    if switch.options.is_empty() {
        return None;
    }
    let next = (current.option_index + 1) % switch.options.len();
    if next == current.option_index {
        return None;
    }
    Some(KbSwitchOption {
        radio: true,
        option_name: switch.options.get(next)?.clone(),
        reset_value: switch.reset_value,
        switch_index: current.switch_index,
        option_index: next,
    })
}

fn kb_reset(switches: &[KbSwitch], current: &KbSwitchOption) -> Option<KbSwitchOption> {
    let switch = switches.get(current.switch_index)?;
    let default_state = if current.reset_value >= 0 {
        current.reset_value as usize
    } else {
        0
    };
    if default_state >= switch.options.len() || default_state == current.option_index {
        return None;
    }
    Some(KbSwitchOption {
        radio: true,
        option_name: switch.options.get(default_state)?.clone(),
        reset_value: switch.reset_value,
        switch_index: current.switch_index,
        option_index: default_state,
    })
}

/// C++ `toggle_option`：支持 `@index` 取开关项；单选组按选中项轮转/无选中时选目标；
/// 未定义的开关名按字面选项名翻转。
fn kb_toggle_option(context: &mut Context, config: &Config, option: &str) {
    let switches = kb_parse_switches(config);
    let found = if let Some(rest) = option.strip_prefix('@') {
        let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
        if digits.is_empty() {
            None
        } else {
            digits
                .parse::<usize>()
                .ok()
                .and_then(|index| kb_option_by_index(&switches, index))
        }
    } else {
        kb_option_by_name(&switches, option)
    };
    if let Some(the_option) = &found
        && the_option.radio
    {
        match kb_radio_selected(&switches, the_option, context) {
            None => kb_radio_select(context, &switches, the_option),
            Some(selected) => {
                if let Some(next) = kb_cycle(&switches, &selected) {
                    kb_radio_select(context, &switches, &next);
                }
            }
        }
        return;
    }
    let option_name = found
        .map(|the_option| the_option.option_name)
        .unwrap_or_else(|| option.to_string());
    let value = !context.get_option(&option_name);
    context.set_option(&option_name, value);
}

fn kb_set_option(context: &mut Context, config: &Config, option: &str) {
    let switches = kb_parse_switches(config);
    if let Some(the_option) = kb_option_by_name(&switches, option)
        && the_option.radio
    {
        kb_radio_select(context, &switches, &the_option);
        return;
    }
    context.set_option(option, true);
}

fn kb_unset_option(context: &mut Context, config: &Config, option: &str) {
    let switches = kb_parse_switches(config);
    if let Some(the_option) = kb_option_by_name(&switches, option)
        && the_option.radio
    {
        if context.get_option(option)
            && let Some(default_option) = kb_reset(&switches, &the_option)
        {
            kb_radio_select(context, &switches, &default_option);
        }
        return;
    }
    context.set_option(option, false);
}

enum KbAction {
    Send(KeySequence),
    Toggle(String),
    SetOption(String),
    UnsetOption(String),
    Select(String),
}

struct KbLoaded {
    key: KeyEvent,
    when: String,
    whence: u8,
    order: usize,
    action: KbAction,
    /// 绑定目标是翻页键（C++ `is_paging`）：据此记录待重释的翻页键。
    paging_target: bool,
}

fn kb_target_is_paging(event: &KeyEvent) -> bool {
    matches!(event.keycode(), 0xff55 | 0xff56 | 0xff9a | 0xff9b)
}

fn kb_load_bindings(config: &Config) -> Vec<KbLoaded> {
    let Some(bindings) = config.get_list("key_binder/bindings") else {
        return Vec::new();
    };
    let mut loaded = Vec::new();
    for (order, item) in bindings.iter().enumerate() {
        let Some(map) = item.as_map() else {
            continue;
        };
        let Some(when) = map.get_value("when").map(|value| value.to_string_value()) else {
            continue;
        };
        let Some(whence) = binding_condition_rank(&when) else {
            continue;
        };
        let Some(accept) = map.get_value("accept").map(|value| value.to_string_value()) else {
            continue;
        };
        let mut key = KeyEvent::default();
        if !key.parse(&accept) {
            continue;
        }
        let mut paging_target = false;
        let action = if let Some(send) = map.get_value("send").map(|value| value.to_string_value())
        {
            let mut single = KeyEvent::default();
            if !single.parse(&send) {
                continue;
            }
            paging_target = kb_target_is_paging(&single);
            let mut sequence = KeySequence::new();
            sequence.push(single);
            KbAction::Send(sequence)
        } else if let Some(target) = map
            .get_value("send_sequence")
            .map(|value| value.to_string_value())
        {
            let mut sequence = KeySequence::new();
            if !sequence.parse(&target) {
                continue;
            }
            paging_target = sequence.iter().any(kb_target_is_paging);
            KbAction::Send(sequence)
        } else if let Some(option) = map.get_value("toggle").map(|value| value.to_string_value()) {
            KbAction::Toggle(option)
        } else if let Some(option) = map
            .get_value("set_option")
            .map(|value| value.to_string_value())
        {
            KbAction::SetOption(option)
        } else if let Some(option) = map
            .get_value("unset_option")
            .map(|value| value.to_string_value())
        {
            KbAction::UnsetOption(option)
        } else if let Some(schema) = map.get_value("select").map(|value| value.to_string_value()) {
            KbAction::Select(schema)
        } else {
            continue;
        };
        loaded.push(KbLoaded {
            key,
            when,
            whence,
            order,
            action,
            paging_target,
        });
    }
    loaded
}

impl KeyBinder {
    fn clear_paging_state(&mut self) {
        self.last_paging_key = 0;
        self.paging_keystroke_count = 0;
    }

    /// C++ `KeyBinder::ReinterpretPagingKey`：恰好按过一次翻页键 `.` 后紧跟字母，
    /// 把 `.` 补进输入再让后续处理器照常追加字母（用于网址输入）。
    fn reinterpret_paging_key(&mut self, key: &KeyEvent, context: &mut Context) -> bool {
        if key.release() || key.modifier() != 0 {
            return false;
        }
        let ch = key.keycode();
        let is_alpha = char::from_u32(ch).is_some_and(|ch| ch.is_ascii_alphabetic());
        if self.paging_keystroke_count == 1 && self.last_paging_key == u32::from(b'.') && is_alpha {
            let input = context.input().to_string();
            if !input.is_empty() && !input.ends_with('.') {
                context.push_input(".");
                self.clear_paging_state();
                return true;
            }
        }
        false
    }
}

impl Processor for KeyBinder {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        // `redirecting_`：合成键回放时不再匹配绑定，避免递归。
        if context.is_synthetic_key() {
            return ProcessResult::Noop;
        }
        let loaded = kb_load_bindings(config);
        if loaded.is_empty() {
            return ProcessResult::Noop;
        }
        // 上一键触发过翻页且当前是字母：补回 `.` 并放行给下游处理器。
        if self.reinterpret_paging_key(key, context) {
            return ProcessResult::Noop;
        }
        let mut candidates: Vec<&KbLoaded> = loaded.iter().filter(|b| b.key == *key).collect();
        if candidates.is_empty() {
            if !key.release() {
                self.clear_paging_state();
            }
            return ProcessResult::Noop;
        }
        // C++ `KeyBindings::Bind` 用 `lower_bound` 按 whence 升序插入，
        // 同 whence 的后声明绑定排在前面。
        candidates.sort_by_key(|binding| (binding.whence, std::cmp::Reverse(binding.order)));
        for binding in candidates {
            if !binding_condition_matches(&binding.when, context) {
                continue;
            }
            if binding.paging_target {
                self.last_paging_key = key.keycode();
                self.paging_keystroke_count = self.paging_keystroke_count.wrapping_add(1);
            } else {
                self.clear_paging_state();
            }
            match &binding.action {
                KbAction::Send(sequence) => {
                    for event in sequence.iter() {
                        context.push_synthetic_key(*event, None);
                    }
                }
                KbAction::Toggle(option) => kb_toggle_option(context, config, option),
                KbAction::SetOption(option) => kb_set_option(context, config, option),
                KbAction::UnsetOption(option) => kb_unset_option(context, config, option),
                KbAction::Select(schema) => context.request_schema_select(schema),
            }
            return ProcessResult::Accepted;
        }
        if !key.release() {
            self.clear_paging_state();
        }
        ProcessResult::Noop
    }
}

/// `matcher`：按 `recognizer/patterns` 为完整输入打 tag。
#[derive(Default)]
pub struct Matcher;

impl Segmentor for Matcher {
    fn proceed(&mut self, segmentation: &mut Segmentation, _context: &Context) -> bool {
        let input = segmentation.input();
        let start = segmentation.get_current_start_position();
        if start >= input.len() {
            return true;
        }
        let active = &input[start..];
        // Config 在构造时不可得；由 Engine 通过 `with_config` 注入。
        let _ = active;
        true
    }
}

/// 带配置的 matcher（Engine 的 Segmentor 工厂无法传 Config）。
pub struct MatcherWithConfig {
    patterns: Vec<(String, Regex)>,
}

impl MatcherWithConfig {
    pub fn from_config(config: &Config) -> Self {
        let mut patterns = Vec::new();
        if let Some(map) = config.get_map("recognizer/patterns") {
            for (tag, value) in map.iter() {
                let Some(value) = value.as_value().map(|value| value.to_string_value()) else {
                    continue;
                };
                if let Ok(regex) = Regex::new(&value) {
                    patterns.push((tag.clone(), regex));
                }
            }
        }
        Self { patterns }
    }
}

impl Segmentor for MatcherWithConfig {
    fn proceed(&mut self, segmentation: &mut Segmentation, _context: &Context) -> bool {
        if self.patterns.is_empty() {
            return true;
        }
        // C++ `Matcher::Proceed`：`RecognizerPatterns::GetMatch` 在「已确认位置之后」
        // 做 regex_search，要求匹配终点落在输入末尾、起点等于当前段终点或任一
        // 既有段起点；命中后先回退起点晚于匹配起点的段，再以匹配段覆盖/扩展。
        let input = segmentation.input().to_string();
        let j = segmentation.get_current_end_position();
        let k = segmentation.get_confirmed_position();
        if k > input.len() || !input.is_char_boundary(k) {
            return true;
        }
        let active = &input[k..];
        for (tag, pattern) in &self.patterns {
            let Ok(Some(found)) = pattern.find(active) else {
                continue;
            };
            let start = k + found.start();
            let end = k + found.end();
            if end != input.len() {
                continue;
            }
            let allowed = start == j
                || segmentation
                    .segments()
                    .iter()
                    .take_while(|segment| start >= segment.start)
                    .any(|segment| segment.start == start);
            if !allowed {
                continue;
            }
            while segmentation.get_current_start_position() > start {
                segmentation.pop_back();
            }
            let mut segment = Segment::new(start, end);
            segment.tags.insert(tag.clone());
            segmentation.add_segment(segment);
            break;
        }
        true
    }
}
