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
            if !ascii_mode {
                self.is_inline_ascii = false;
                self.cached_input.clear();
                self.cached_raw_keys.clear();
            }
            context.set_option("ascii_mode", ascii_mode);
            return;
        }
        self.is_inline_ascii = false;
        match style {
            AsciiSwitchStyle::InlineAscii => self.transit_inline_ascii(context, ascii_mode),
            AsciiSwitchStyle::CommitText => {
                let text = context
                    .first_menu_candidate_text()
                    .unwrap_or_else(|| context.input().to_string());
                context.request_commit(text, "raw");
                self.raw_keys.clear();
            }
            AsciiSwitchStyle::CommitCode => {
                let text = if self.raw_keys.is_empty() {
                    context.input().to_string()
                } else {
                    self.raw_keys.clone()
                };
                // 静默口径。
                context.request_commit_silent(text);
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
            self.cached_input = context.input().to_string();
            self.cached_raw_keys = self.raw_keys.clone();
            context.set_input("");
            context.clear_menu();
            let raw = self.raw_keys.clone();
            context.set_input(&raw);
            self.is_inline_ascii = true;
            return;
        }
        if !self.cached_input.is_empty() && self.raw_keys == self.cached_raw_keys {
            let cached = self.cached_input.clone();
            context.set_input(&cached);
        } else {
            let input = context.input().to_string();
            // 已修改的 inline ascii 静默上屏。
            context.request_commit_silent(input);
            context.set_input("");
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
        context.set_input("");
        context.clear_menu();
        let raw = self.raw_keys.clone();
        context.set_input(&raw);
        context.set_option("ascii_mode", true);
        self.is_inline_ascii = true;
    }

    fn commit_and_reset(&mut self, context: &mut Context, text: String) {
        self.is_inline_ascii = false;
        // 静默口径：随后的 `set_input("")` 只发 update。
        context.request_commit_silent(text);
        context.set_input("");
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
        if matches!(auto_clear.as_str(), "max_length" | "manual") && context.menu().is_none() {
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

/// `selector`：数字/自定义选词键。
#[derive(Default)]
pub struct Selector;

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
        // 当前段没有候选菜单、或当前段是 `raw` 时都不算选词键，
        // 交给后面的处理器（否则数字键会被无声吞掉）。
        if context.menu().is_none()
            || context
                .composition()
                .back()
                .is_some_and(|segment| segment.has_tag("raw"))
        {
            return ProcessResult::Noop;
        }
        let keycode = key.keycode();
        let ch = char::from_u32(keycode);
        let select_keys = config
            .get_string("menu/alternative_select_keys")
            .unwrap_or_default();
        let index = if !select_keys.is_empty() && !key.ctrl() {
            ch.and_then(|ch| select_keys.chars().position(|candidate| candidate == ch))
        } else {
            match keycode {
                0x31..=0x39 => Some((keycode - 0x31) as usize),
                0x30 => Some(9),
                0xffb1..=0xffb9 => Some((keycode - 0xffb1) as usize),
                0xffb0 => Some(9),
                _ => None,
            }
        };
        let Some(index) = index else {
            return ProcessResult::Noop;
        };
        // `Selector::SelectCandidateAt` 按当前页起点偏移；越界也消费按键。
        let index = context.page_start() + index;
        let _ = context.select_menu_candidate(index);
        ProcessResult::Accepted
    }
}

/// `navigator`：光标导航（Rewind/Forward 按切分点跳转或逐字符移动）、翻页；
/// linear 布局下另接管 Selector 的 Left/Right 候选高亮。
#[derive(Default)]
pub struct Navigator;

impl Processor for Navigator {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        if key.release() || key.alt() || key.super_key() {
            return ProcessResult::Noop;
        }
        if context.input().is_empty() && context.menu().is_none() {
            return ProcessResult::Noop;
        }
        let has_menu = context.menu().is_some();
        let vertical = context.get_option("_vertical");
        let code = key.keycode();
        // C++ `Navigator::LoadConfig` 读 `navigator/syllable_jump_position`：
        // `before_delimiter` 时跳转落点回退到分隔符之前（`ToSyllableEnd`）。
        let before_delimiter = config
            .get_string("navigator/syllable_jump_position")
            .as_deref()
            == Some("before_delimiter");
        if key.ctrl() {
            // Navigator: Ctrl+Left/Right 按音节跳转（`LeftBySyllable`/`RightBySyllable`）。
            if code == XK_LEFT || code == XK_RIGHT {
                context.begin_editing();
                let confirmed = context.composition().get_confirmed_position();
                let spans = context.spans();
                let caret = context.caret_pos();
                let delimiters = config.get_string("speller/delimiter").unwrap_or_default();
                let target = if code == XK_LEFT {
                    navigator_jump_left(
                        &spans,
                        &delimiters,
                        context.input(),
                        confirmed,
                        caret,
                        before_delimiter,
                    )
                } else {
                    navigator_jump_right(
                        &spans,
                        &delimiters,
                        context.input(),
                        confirmed,
                        caret,
                        before_delimiter,
                    )
                };
                if target != caret {
                    context.set_caret_pos(target);
                    context.notify_update();
                }
                return ProcessResult::Accepted;
            }
        }
        match code {
            XK_PAGE_UP | XK_PAGE_DOWN if has_menu => {
                context.request_page(if code == XK_PAGE_UP { -1 } else { 1 });
                ProcessResult::Accepted
            }
            XK_UP | XK_DOWN if vertical && has_menu => {
                let current = context.highlighted_index();
                let next = if code == XK_UP {
                    current.saturating_sub(1)
                } else {
                    current.saturating_add(1)
                };
                context.highlight(next);
                ProcessResult::Accepted
            }
            XK_LEFT | XK_RIGHT if !vertical => {
                let is_left = code == XK_LEFT;
                // C++ Selector 键位：stacked 不绑 Left/Right，直达 Navigator；
                // linear 绑定 Prev/NextCandidate，仅 caret 在输入末尾且非边界
                // 时高亮，否则交还 Navigator 移光标。
                let linear = context.get_option("_linear") || context.get_option("_horizontal");
                if linear
                    && has_menu
                    && context.caret_pos() >= context.input().len()
                    && selector_arrow_highlight(context, is_left)
                {
                    return ProcessResult::Accepted;
                }
                // C++ `Navigator::Rewind`/`Forward`：多段时按 spans 跳转，
                // 否则逐字符移动；恒消费按键，光标移动触发 update 重组。
                context.begin_editing();
                let confirmed = context.composition().get_confirmed_position();
                let spans = context.spans();
                let caret = context.caret_pos();
                let delimiters = config.get_string("speller/delimiter").unwrap_or_default();
                let target =
                    if spans.count_in(confirmed, spans.end()) > 1 && spans.has_vertex(caret) {
                        if is_left {
                            navigator_jump_left(
                                &spans,
                                &delimiters,
                                context.input(),
                                confirmed,
                                caret,
                                before_delimiter,
                            )
                        } else {
                            navigator_jump_right(
                                &spans,
                                &delimiters,
                                context.input(),
                                confirmed,
                                caret,
                                before_delimiter,
                            )
                        }
                    } else if is_left {
                        caret.saturating_sub(1)
                    } else {
                        (caret + 1).min(context.input().len())
                    };
                if target != caret {
                    context.set_caret_pos(target);
                    context.notify_update();
                }
                ProcessResult::Accepted
            }
            XK_HOME | 0xff95 => {
                context.begin_editing();
                context.set_caret_pos(0);
                context.notify_update();
                ProcessResult::Accepted
            }
            XK_END | 0xff9c => {
                context.begin_editing();
                let end = context.input().len();
                context.set_caret_pos(end);
                context.notify_update();
                ProcessResult::Accepted
            }
            0xff96 | 0xff97 => {
                let caret = context.caret_pos();
                if let Some(previous) = context
                    .input()
                    .get(..caret)
                    .and_then(|prefix| prefix.char_indices().next_back())
                    .map(|(index, _)| index)
                {
                    context.begin_editing();
                    context.clear_menu();
                    context.set_caret_pos(previous);
                    context.notify_update();
                } else if caret == 0 && !context.input().is_empty() {
                    let end = context.input().len();
                    context.begin_editing();
                    context.set_caret_pos(end);
                    context.notify_update();
                }
                ProcessResult::Accepted
            }
            0xff98 | 0xff99 => {
                let caret = context.caret_pos();
                if let Some(next) = context
                    .input()
                    .get(caret..)
                    .and_then(|tail| tail.chars().next())
                    .map(|ch| caret + ch.len_utf8())
                {
                    context.begin_editing();
                    context.clear_menu();
                    context.set_caret_pos(next);
                    context.notify_update();
                } else if caret > 0 {
                    context.begin_editing();
                    context.set_caret_pos(0);
                    context.notify_update();
                }
                ProcessResult::Accepted
            }
            _ => ProcessResult::Noop,
        }
    }
}

fn previous_syllable_start(context: &Context, caret: usize) -> usize {
    let spans = context.spans();
    if spans.is_empty() {
        0
    } else {
        spans.previous_stop(caret)
    }
}

fn next_syllable_end(context: &Context, caret: usize) -> usize {
    let spans = context.spans();
    if spans.is_empty() {
        context.input().len()
    } else {
        spans.next_stop(caret)
    }
}

/// C++ `Selector::PreviousCandidate`/`NextCandidate` 的 linear 键位分支：
/// 高亮移动并打 `paging` 标签；Next 越过菜单末尾时 C++ `Prepare` 吞键不动
/// 返回 true，Prev 在首候选时返回 false 交还 Navigator。
fn selector_arrow_highlight(context: &mut Context, is_left: bool) -> bool {
    let index = context.highlighted_index();
    if is_left {
        if index == 0 {
            return false;
        }
        context.highlight(index - 1);
    } else {
        let count = context.menu().map_or(0, |menu| menu.candidate_count());
        if index + 1 >= count {
            return true;
        }
        context.highlight(index + 1);
    }
    if let Some(segment) = context.composition_mut().segments_mut().last_mut() {
        segment.tags.insert("paging".to_string());
    }
    true
}

/// C++ `Navigator::SkipDelimiterBackward`/`SkipDelimiterForward`。
fn skip_delimiters_backward(input: &str, delimiters: &str, mut pos: usize) -> usize {
    while pos > 0 && delimiters.contains(input.as_bytes()[pos - 1] as char) {
        pos -= 1;
    }
    pos
}

fn skip_delimiters_forward(input: &str, delimiters: &str, mut pos: usize) -> usize {
    while pos + 1 < input.len() && delimiters.contains(input.as_bytes()[pos] as char) {
        pos += 1;
    }
    pos
}

/// C++ `Navigator::JumpLeft`（Rewind 分支，loop=true）：跳到前一个切分点；
/// caret 已越过翻译末尾时跳到翻译末尾；已在首切分点则迴转到输入结尾
/// （未翻译完）或自结尾向前找。
fn navigator_jump_left(
    spans: &Spans,
    delimiters: &str,
    input: &str,
    start_pos: usize,
    caret_pos: usize,
    before_delimiter: bool,
) -> usize {
    let end_of_translation = spans.end();
    let end_of_input = input.len();
    let span_start_pos = skip_delimiters_backward(input, delimiters, caret_pos);
    let new_pos = if span_start_pos > end_of_translation {
        end_of_translation
    } else if span_start_pos <= start_pos {
        if end_of_input > end_of_translation {
            end_of_input
        } else {
            start_pos.max(spans.previous_stop(end_of_input))
        }
    } else {
        start_pos.max(spans.previous_stop(span_start_pos))
    };
    if before_delimiter {
        skip_delimiters_backward(input, delimiters, new_pos)
    } else {
        new_pos
    }
}

/// C++ `Navigator::JumpRight`（Forward 分支，loop=true）。
fn navigator_jump_right(
    spans: &Spans,
    delimiters: &str,
    input: &str,
    start_pos: usize,
    caret_pos: usize,
    before_delimiter: bool,
) -> usize {
    let end_of_translation = spans.end();
    let end_of_input = input.len();
    let span_end_pos = skip_delimiters_forward(input, delimiters, caret_pos);
    let new_pos = if span_end_pos == end_of_input {
        spans.next_stop(start_pos)
    } else if span_end_pos >= end_of_translation {
        end_of_input
    } else {
        spans.next_stop(span_end_pos)
    };
    if before_delimiter {
        skip_delimiters_backward(input, delimiters, new_pos)
    } else {
        new_pos
    }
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

        let caret = context.caret_pos();
        let result = match key.keycode() {
            XK_LEFT => {
                if key.ctrl() {
                    let start = previous_syllable_start(context, caret);
                    if start == caret {
                        return ProcessResult::Noop;
                    }
                    context.set_caret_pos(start);
                    context.notify_update();
                    return ProcessResult::Accepted;
                }
                let Some(previous) = context
                    .input()
                    .get(..caret)
                    .and_then(|prefix| prefix.char_indices().next_back())
                    .map(|(index, _)| index)
                else {
                    return ProcessResult::Noop;
                };
                context.set_caret_pos(previous);
                ProcessResult::Accepted
            }
            XK_RIGHT => {
                if key.ctrl() {
                    let end = next_syllable_end(context, caret);
                    if end == caret {
                        return ProcessResult::Noop;
                    }
                    context.set_caret_pos(end);
                    context.notify_update();
                    return ProcessResult::Accepted;
                }
                let Some(next) = context
                    .input()
                    .get(caret..)
                    .and_then(|suffix| suffix.chars().next())
                    .map(|ch| caret + ch.len_utf8())
                else {
                    return ProcessResult::Noop;
                };
                context.set_caret_pos(next);
                ProcessResult::Accepted
            }
            XK_HOME => {
                if key.ctrl() {
                    return ProcessResult::Noop;
                }
                context.set_caret_pos(0);
                ProcessResult::Accepted
            }
            XK_END => {
                if key.ctrl() {
                    return ProcessResult::Noop;
                }
                context.set_caret_pos(context.input().len());
                ProcessResult::Accepted
            }
            _ => ProcessResult::Noop,
        };
        if result != ProcessResult::Noop {
            return result;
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
        let tag =
            if start == 0 && self.digit_separators.contains(ch) && is_after_digit_number(context) {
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

/// `punctuator`：`punctuator/<shape>` 映射。
#[derive(Default)]
pub struct Punctuator {
    /// 已插入的左括号/左引号：再按同一个键时补上右半边（参考实现 `PairPunct`）。
    pending_pair: Option<(u32, String)>,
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

/// 组合区在界面上显示的文本：词典组合取已选候选，纯标点组合按定义逐个符号渲染。
fn composition_prefix(context: &mut Context, config: &Config, shape: &str) -> String {
    let input = context.input().to_string();
    if input.is_empty() {
        return String::new();
    }
    // 段结构先抄出来，后面要按定义查表（不能再借 Context）。
    let spans: Vec<(usize, usize, bool)> = context
        .composition()
        .segments()
        .iter()
        .map(|segment| (segment.start, segment.end, segment.has_tag("punct")))
        .collect();
    if spans.iter().any(|(_, _, punct)| !punct) {
        // 组合区里还有词典候选：沿用「已选候选优先」的文本。
        let highlighted = context.highlighted_index();
        let index = highlighted.min(
            context
                .menu_mut()
                .map(|menu| menu.candidate_count().saturating_sub(1))
                .unwrap_or(0),
        );
        return context
            .menu_mut()
            .and_then(|menu| menu.get_candidate_at(index))
            .map(|candidate| candidate.text().to_string())
            .unwrap_or(input);
    }
    let highlighted = context.highlighted_index();
    let mut text = String::new();
    let mut end = 0usize;
    for (start, span_end, punct) in spans {
        let Some(slice) = input.get(start..span_end) else {
            continue;
        };
        let rendered = punct
            .then(|| punct_definition(config, shape, slice))
            .flatten()
            .map(punct_values)
            .filter(|values| !values.is_empty());
        match rendered {
            Some(values) => {
                // 只有最后一段（菜单对应的那段）会因反复按键改变选中项。
                let index = if span_end == input.len() {
                    highlighted
                } else {
                    0
                };
                text.push_str(&values[index % values.len()]);
            }
            None => text.push_str(slice),
        }
        end = span_end;
    }
    text.push_str(&input[end..]);
    text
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
        if context.get_option("ascii_punct") {
            return ProcessResult::Noop;
        }
        let code = key.keycode();
        if !(0x20..0x7f).contains(&code) {
            return ProcessResult::Noop;
        }
        let Some(ch) = char::from_u32(code) else {
            return ProcessResult::Noop;
        };
        let use_space = config.get_bool("punctuator/use_space").unwrap_or(false);
        let digit_separators = config
            .get_string("punctuator/digit_separators")
            .unwrap_or_else(|| ".:".to_string());
        if digit_separators.contains(ch)
            && context.input() == ch.to_string()
            && context
                .composition()
                .segments()
                .first()
                .is_some_and(|segment| segment.has_tag("punct_number"))
        {
            if let Some(segment) = context.composition_mut().segments_mut().first_mut() {
                segment.tags.remove("punct_number");
                segment.tags.insert("punct".to_string());
                segment.status = engine::segmentation::SegmentStatus::Void;
            }
            context.reopen_previous_segment();
            return ProcessResult::Accepted;
        }
        if (ch.is_ascii_digit() || ch == ' ')
            && context
                .composition()
                .segments()
                .first()
                .is_some_and(|segment| {
                    segment.has_tag("punct_number")
                        && segment.end.saturating_sub(segment.start) == context.input().len()
                })
        {
            let combined = format!("{}{}", context.input(), ch);
            context.abort_composition();
            context.push_input(&combined);
            context.request_commit_composition();
            return ProcessResult::Accepted;
        }
        // 组合中空格是选词/确认键，交给 selector/editor；只有 use_space
        // 才让空格作为普通标点键继续处理。
        if ch == ' ' && !use_space && context.is_composing() {
            return ProcessResult::Noop;
        }
        let shape = if context.get_option("full_shape") {
            "full_shape"
        } else {
            "half_shape"
        };
        let key_text = ch.to_string();
        let separator_commit = config
            .get_string("punctuator/digit_separator_action")
            .is_some_and(|action| action == "commit");
        if separator_commit
            && digit_separators.contains(ch)
            && context.composition().is_empty()
            && is_after_digit_number(context)
            && punct_definition(config, shape, &key_text).is_some()
        {
            context.push_input(&key_text);
            context.request_commit(key_text, "punct");
            return ProcessResult::Accepted;
        }
        if !separator_commit
            && digit_separators.contains(ch)
            && context.composition().is_empty()
            && is_after_digit_number(context)
            && punct_definition(config, shape, &key_text).is_some()
        {
            context.push_input(&key_text);
            context.request_digit_separator_forward();
            return ProcessResult::Accepted;
        }
        // 未定义就放行给应用（否则 `-`、`=` 这类没配的符号会被吞掉，打不出来）。
        let Some(item) = punct_definition(config, shape, &key_text) else {
            self.pending_pair = None;
            return ProcessResult::Noop;
        };
        let values = punct_values(item);
        if values.is_empty() {
            self.pending_pair = None;
            return ProcessResult::Noop;
        }
        if ch == ' ' && use_space && !context.input().is_empty() {
            // 组合中已存在词典段：空格仅追加输入，交由后续重组/选词。
            context.push_input(&key_text);
            return ProcessResult::Accepted;
        }
        let prefix = composition_prefix(context, config, shape);
        // 成对符号：同一个键再按一次，补上右半边（`PairPunct`）。
        if let Some((pending_key, closing)) = self.pending_pair.clone() {
            self.pending_pair = None;
            if pending_key == code {
                context.push_input(&key_text);
                context.request_commit_selected(format!("{prefix}{closing}"), "punct");
                return ProcessResult::Accepted;
            }
        }
        if let ConfigItem::Map(map) = item
            && let Some(list) = map.get("pair").and_then(ConfigItem::as_list)
        {
            let marks: Vec<String> = list
                .iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .collect();
            if let Some(opening) = marks.first() {
                context.push_input(&key_text);
                context.request_commit_selected(format!("{prefix}{opening}"), "punct");
                if let Some(closing) = marks.get(1) {
                    self.pending_pair = Some((code, closing.clone()));
                }
                return ProcessResult::Accepted;
            }
        }
        // 参考实现：定义是**单个字符串**时调用 `ConfirmCurrentSelection()`
        // 直接上屏（`ConfirmUniquePunct`）；只有列表才交给选词键。
        let commit_immediately = matches!(item, ConfigItem::Value(_))
            || matches!(item, ConfigItem::Map(map) if map.get_value("commit").is_some());
        if commit_immediately {
            let symbol = values[0].clone();
            let unique_value = matches!(item, ConfigItem::Value(_));
            let pushed_input = unique_value
                || matches!(item, ConfigItem::Map(map) if map.get_value("commit").is_some());
            if pushed_input {
                context.push_input(&key_text);
            }
            if unique_value {
                context.request_commit_selected(format!("{prefix}{symbol}"), "punct");
            } else {
                context.request_commit(format!("{prefix}{symbol}"), "punct");
            }
            if !pushed_input {
                context.set_input("");
                context.clear_menu();
            }
            return ProcessResult::Accepted;
        }
        // 候选列表：同一个键再按一次换下一个候选（参考实现 `AlternatePunct`），
        // 否则把标点推进组合区——候选由 `punct_segmentor` + `punct_translator`
        // 生成，应用里才有组合串与候选窗（不再自己拼一个空组合的菜单）。
        let menu_count = context
            .menu_mut()
            .map(|menu| menu.candidate_count())
            .unwrap_or(0);
        if context.input().ends_with(&key_text) && menu_count > 1 {
            let next = (context.highlighted_index() + 1) % menu_count;
            context.highlight_silent(next);
            return ProcessResult::Accepted;
        }
        self.pending_pair = None;
        context.push_input(&key_text);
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

/// `key_binder`：支持常用 `send`/`toggle`/`set_option`/`unset_option` 绑定。
#[derive(Default)]
pub struct KeyBinder;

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

impl Processor for KeyBinder {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        config: &Config,
    ) -> ProcessResult {
        if key.release() {
            return ProcessResult::Noop;
        }
        // `redirecting_`：合成键回放时不再匹配绑定，避免递归。
        if context.is_synthetic_key() {
            return ProcessResult::Noop;
        }
        let Some(bindings) = config.get_list("key_binder/bindings") else {
            return ProcessResult::Noop;
        };
        for item in bindings.iter() {
            let Some(map) = item.as_map() else {
                continue;
            };
            let Some(when) = map.get_value("when").map(|value| value.to_string_value()) else {
                continue;
            };
            let Some(accept) = map.get_value("accept").map(|value| value.to_string_value()) else {
                continue;
            };
            let mut expected = KeyEvent::default();
            if !expected.parse(&accept) || expected != *key {
                continue;
            }
            if !binding_condition_matches(&when, context) {
                continue;
            }
            if let Some(send) = map.get_value("send").map(|value| value.to_string_value()) {
                let mut single = KeyEvent::default();
                if single.parse(&send) {
                    context.push_synthetic_key(single, None);
                    return ProcessResult::Accepted;
                }
                let mut sequence = KeySequence::new();
                if sequence.parse(&send) && !sequence.is_empty() {
                    for event in sequence.iter() {
                        context.push_synthetic_key(*event, None);
                    }
                    return ProcessResult::Accepted;
                }
            }
            if let Some(option) = map.get_value("toggle").map(|value| value.to_string_value()) {
                let value = !context.get_option(&option);
                context.set_option(&option, value);
                return ProcessResult::Accepted;
            }
            if let Some(option) = map
                .get_value("set_option")
                .map(|value| value.to_string_value())
            {
                context.set_option(&option, true);
                return ProcessResult::Accepted;
            }
            if let Some(option) = map
                .get_value("unset_option")
                .map(|value| value.to_string_value())
            {
                context.set_option(&option, false);
                return ProcessResult::Accepted;
            }
            if let Some(text) = map
                .get_value("send_sequence")
                .map(|value| value.to_string_value())
            {
                let mut sequence = KeySequence::new();
                if sequence.parse(&text) && !sequence.is_empty() {
                    for event in sequence.iter() {
                        context.push_synthetic_key(*event, None);
                    }
                    return ProcessResult::Accepted;
                }
            }
            if let Some(schema) = map.get_value("select").map(|value| value.to_string_value()) {
                context.request_schema_select(&schema);
                return ProcessResult::Accepted;
            }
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
        let input = segmentation.input().to_string();
        let start = segmentation.get_current_start_position();
        if start >= input.len() {
            return true;
        }
        let active = &input[start..];
        for (tag, pattern) in &self.patterns {
            if let Ok(Some(found)) = pattern.find(active)
                && found.start() == 0
                && start + found.end() == input.len()
            {
                let mut segment = Segment::new(start, input.len());
                segment.tags.insert(tag.clone());
                segmentation.add_segment(segment);
                break;
            }
        }
        true
    }
}
