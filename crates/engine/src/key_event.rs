//! 按键事件与按键序列，对应 `src/rime/key_event.{h,cc}`。

use std::fmt;

use crate::key_table::{
    ALT_MASK, CONTROL_MASK, LOCK_MASK, RELEASE_MASK, SHIFT_MASK, SUPER_MASK, VOID_SYMBOL, key_name,
    keycode_by_name, modifier_by_name, modifier_name,
};

/// 单个按键事件。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyEvent {
    keycode: u32,
    modifier: i32,
}

impl KeyEvent {
    pub fn new(keycode: u32, modifier: i32) -> Self {
        Self { keycode, modifier }
    }

    pub fn keycode(&self) -> u32 {
        self.keycode
    }

    pub fn set_keycode(&mut self, keycode: u32) {
        self.keycode = keycode;
    }

    pub fn modifier(&self) -> i32 {
        self.modifier
    }

    pub fn set_modifier(&mut self, modifier: i32) {
        self.modifier = modifier;
    }

    pub fn shift(&self) -> bool {
        self.modifier & SHIFT_MASK != 0
    }

    pub fn ctrl(&self) -> bool {
        self.modifier & CONTROL_MASK != 0
    }

    pub fn alt(&self) -> bool {
        self.modifier & ALT_MASK != 0
    }

    pub fn caps(&self) -> bool {
        self.modifier & LOCK_MASK != 0
    }

    pub fn super_key(&self) -> bool {
        self.modifier & SUPER_MASK != 0
    }

    pub fn release(&self) -> bool {
        self.modifier & RELEASE_MASK != 0
    }

    /// 形如 `Control+a` / `Shift+Release+less` / `0xfffe` / `(unknown)`。
    pub fn repr(&self) -> String {
        let mut out = String::new();
        let mut bit = 0;
        while bit < 32 {
            let mask = 1i32 << bit;
            if self.modifier & mask != 0
                && let Some(name) = modifier_name(mask)
            {
                out.push_str(name);
                out.push('+');
            }
            bit += 1;
        }
        if let Some(name) = key_name(self.keycode) {
            out.push_str(name);
            return out;
        }
        if self.keycode <= 0xffff {
            out.push_str(&format!("0x{:04x}", self.keycode));
        } else if self.keycode <= 0x00ff_ffff {
            out.push_str(&format!("0x{:06x}", self.keycode));
        } else {
            return "(unknown)".to_string();
        }
        out
    }

    /// 解析 `repr` 形式；失败时返回 `false`。
    pub fn parse(&mut self, repr: &str) -> bool {
        self.keycode = 0;
        self.modifier = 0;
        if repr.is_empty() {
            return false;
        }
        // 单个 Unicode 字符（含多字节 UTF-8）直接作为 keycode。
        let mut chars = repr.chars();
        if let Some(ch) = chars.next()
            && chars.next().is_none()
        {
            self.keycode = ch as u32;
            return true;
        }

        let mut parts = repr.split('+').peekable();
        while let Some(token) = parts.next() {
            if parts.peek().is_none() {
                let code = keycode_by_name(token);
                if code == VOID_SYMBOL {
                    return false;
                }
                self.keycode = code;
                return true;
            }
            let mask = modifier_by_name(token);
            if mask == 0 {
                return false;
            }
            self.modifier |= mask;
        }
        false
    }
}

impl fmt::Display for KeyEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.repr())
    }
}

impl From<&str> for KeyEvent {
    fn from(repr: &str) -> Self {
        let mut event = Self::default();
        if !event.parse(repr) {
            event.keycode = 0;
            event.modifier = 0;
        }
        event
    }
}

/// 按键序列。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeySequence {
    keys: Vec<KeyEvent>,
}

impl KeySequence {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&KeyEvent> {
        self.keys.get(index)
    }

    pub fn push(&mut self, event: KeyEvent) {
        self.keys.push(event);
    }

    pub fn iter(&self) -> impl Iterator<Item = &KeyEvent> {
        self.keys.iter()
    }

    /// 可表示为一串文字；不可打印/组合键用 `{...}` 包裹。
    pub fn repr(&self) -> String {
        let mut out = String::new();
        for event in &self.keys {
            let repr = event.repr();
            if repr.chars().count() == 1 {
                out.push_str(&repr);
            } else if is_unescaped_character(event) {
                if let Some(c) = char::from_u32(event.keycode) {
                    out.push(c);
                }
            } else {
                out.push('{');
                out.push_str(&repr);
                out.push('}');
            }
        }
        out
    }

    /// 解析按键序列描述；失败时清空并返回 `false`。
    pub fn parse(&mut self, repr: &str) -> bool {
        self.keys.clear();
        let chars: Vec<char> = repr.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            let (start, len) = if chars[i] == '{' && i + 1 < chars.len() {
                let Some(close) = chars[i + 1..].iter().position(|&c| c == '}') else {
                    self.keys.clear();
                    return false;
                };
                (i + 1, close)
            } else {
                (i, 1)
            };
            let token: String = chars[start..start + len].iter().collect();
            let mut event = KeyEvent::default();
            if !event.parse(&token) {
                self.keys.clear();
                return false;
            }
            self.keys.push(event);
            i = start + len + usize::from(chars[i] == '{');
        }
        true
    }
}

impl From<&str> for KeySequence {
    fn from(repr: &str) -> Self {
        let mut sequence = Self::default();
        if !sequence.parse(repr) {
            sequence.keys.clear();
        }
        sequence
    }
}

impl fmt::Display for KeySequence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.repr())
    }
}

fn is_unescaped_character(event: &KeyEvent) -> bool {
    let ch = event.keycode;
    event.modifier == 0
        && (0x20..=0x7e).contains(&ch)
        && ch != u32::from(b'{')
        && ch != u32::from(b'}')
}

#[cfg(test)]
mod tests {
    use super::*;

    const XK_COMMA: u32 = 0x2c;
    const XK_PERIOD: u32 = 0x2e;
    const XK_A: u32 = 0x41;
    const XK_LOWER_A: u32 = 0x61;
    const XK_LESS: u32 = 0x3c;
    const XK_F4: u32 = 0xffc1;
    const XK_PLUS: u32 = 0x2b;
    const XK_SPACE: u32 = 0x20;
    const XK_RETURN: u32 = 0xff0d;
    const XK_Z: u32 = 0x7a;

    #[test]
    fn key_name() {
        assert_eq!(KeyEvent::new(XK_COMMA, 0).repr(), "comma");
        assert_eq!(KeyEvent::new(XK_PERIOD, 0).repr(), "period");
    }

    #[test]
    fn hex_key_name() {
        assert_eq!(KeyEvent::new(0xfffe, 0).repr(), "0xfffe");
        assert_eq!(KeyEvent::new(0xfffffe, 0).repr(), "0xfffffe");
    }

    #[test]
    fn bad_key_name() {
        assert_eq!(KeyEvent::new(0x1000000, 0).repr(), "(unknown)");
    }

    #[test]
    fn modified_key_event() {
        let ke = KeyEvent::new(XK_A, SHIFT_MASK | CONTROL_MASK | RELEASE_MASK);
        assert!(ke.shift());
        assert!(!ke.alt());
        assert!(ke.ctrl());
        assert!(ke.release());
    }

    #[test]
    fn modified_key_event_representation() {
        assert_eq!(KeyEvent::new(XK_LOWER_A, CONTROL_MASK).repr(), "Control+a");
        assert_eq!(
            KeyEvent::new(XK_LESS, SHIFT_MASK | RELEASE_MASK).repr(),
            "Shift+Release+less"
        );
    }

    #[test]
    fn parse_key_event_representation() {
        let mut ke = KeyEvent::default();
        assert!(ke.parse("Shift+Control+Release+A"));
        assert_eq!(ke.keycode(), XK_A);
        assert!(ke.shift());
        assert!(!ke.alt());
        assert!(ke.ctrl());
        assert!(ke.release());
    }

    #[test]
    fn construct_key_event_from_representation() {
        let ke = KeyEvent::from("Alt+F4");
        assert_eq!(ke.keycode(), XK_F4);
        assert!(ke.alt());
        assert!(!ke.release());
    }

    #[test]
    fn equality() {
        let ke0 = KeyEvent::new(XK_PLUS, 0);
        let ke1 = KeyEvent::from("+");
        let ke2 = KeyEvent::from("plus");
        assert_eq!(ke0, ke1);
        assert_eq!(ke1, ke2);
    }

    #[test]
    fn serialization() {
        let ke = KeyEvent::new(XK_COMMA, CONTROL_MASK);
        assert_eq!(format!("{ke}"), "Control+comma");
    }

    #[test]
    fn plain_string() {
        let ks = KeySequence::from("zyx123CBA");
        assert_eq!(ks.len(), 9);
        assert_eq!(ks.get(0).unwrap().keycode(), XK_Z);
        assert!(!ks.get(0).unwrap().release());
        assert_eq!(ks.get(8).unwrap().keycode(), XK_A);
        assert!(!ks.get(8).unwrap().shift());
    }

    #[test]
    fn key_sequence_with_named_keys() {
        let ks = KeySequence::from("zyx 123{space}ABC{Return}");
        assert_eq!(ks.len(), 12);
        assert_eq!(ks.get(3).unwrap().keycode(), XK_SPACE);
        assert_eq!(ks.get(7).unwrap().keycode(), XK_SPACE);
        assert_eq!(ks.get(11).unwrap().keycode(), XK_RETURN);
    }

    #[test]
    fn key_sequence_with_modified_keys() {
        let ks = KeySequence::from("zyx 123{Shift+space}ABC{Control+Alt+Return}");
        assert_eq!(ks.len(), 12);
        assert_eq!(ks.get(3).unwrap().keycode(), XK_SPACE);
        assert!(!ks.get(3).unwrap().shift());
        assert!(!ks.get(3).unwrap().release());
        assert_eq!(ks.get(7).unwrap().keycode(), XK_SPACE);
        assert!(ks.get(7).unwrap().shift());
        assert!(!ks.get(7).unwrap().release());
        assert_eq!(ks.get(11).unwrap().keycode(), XK_RETURN);
        assert!(!ks.get(11).unwrap().shift());
        assert!(ks.get(11).unwrap().ctrl());
        assert!(ks.get(11).unwrap().alt());
        assert!(!ks.get(11).unwrap().release());
    }

    #[test]
    fn stringification() {
        let mut ks = KeySequence::new();
        assert!(ks.parse("z y,x."));
        ks.push(KeyEvent::from("{"));
        ks.push(KeyEvent::from("}"));
        assert_eq!(ks.repr(), "z y,x.{braceleft}{braceright}");
    }

    #[test]
    fn key_sequence_serialization() {
        let ks = KeySequence::from("abc, defg.");
        assert_eq!(format!("{ks}"), "abc, defg.");
    }
}
