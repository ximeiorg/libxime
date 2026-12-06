//! 键名/修饰键表，对应 `src/rime/key_table.{h,cc}`。
//!
//! 表数据由 C++ 源自动生成（`key_table_data.rs`），生成脚本见
//! `docs/progress.md` 的说明；生成保证 `NAME_TO_CODE` 按名称排序、
//! `CODE_TO_NAME` 按 keycode 排序，便于二分查找。

#[path = "key_table_data.rs"]
mod data;

/// X11 `XK_VoidSymbol`
pub const VOID_SYMBOL: u32 = 0x00ff_ffff;

pub const SHIFT_MASK: i32 = 1 << 0;
pub const LOCK_MASK: i32 = 1 << 1;
pub const CONTROL_MASK: i32 = 1 << 2;
pub const MOD1_MASK: i32 = 1 << 3;
pub const ALT_MASK: i32 = MOD1_MASK;
pub const MOD2_MASK: i32 = 1 << 4;
pub const MOD3_MASK: i32 = 1 << 5;
pub const MOD4_MASK: i32 = 1 << 6;
pub const MOD5_MASK: i32 = 1 << 7;
pub const BUTTON1_MASK: i32 = 1 << 8;
pub const BUTTON2_MASK: i32 = 1 << 9;
pub const BUTTON3_MASK: i32 = 1 << 10;
pub const BUTTON4_MASK: i32 = 1 << 11;
pub const BUTTON5_MASK: i32 = 1 << 12;
pub const SUPER_MASK: i32 = 1 << 26;
pub const HYPER_MASK: i32 = 1 << 27;
pub const META_MASK: i32 = 1 << 28;
pub const RELEASE_MASK: i32 = 1 << 30;
pub const MODIFIER_MASK: i32 = 0x5f00_1fff;

/// 修饰键名，顺序与 C++ `modifier_name[]` 一致。
const MODIFIER_NAMES: [Option<&str>; 32] = [
    Some("Shift"),
    Some("Lock"),
    Some("Control"),
    Some("Alt"),
    Some("Mod2"),
    Some("Mod3"),
    Some("Mod4"),
    Some("Mod5"),
    Some("Button1"),
    Some("Button2"),
    Some("Button3"),
    Some("Button4"),
    Some("Button5"),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    Some("Super"),
    Some("Hyper"),
    Some("Meta"),
    None,
    Some("Release"),
    None,
];

/// 由修饰键名取得掩码；未知名返回 0（大小写敏感）。
pub fn modifier_by_name(name: &str) -> i32 {
    MODIFIER_NAMES
        .iter()
        .enumerate()
        .find_map(|(i, n)| (*n == Some(name)).then_some(1 << i))
        .unwrap_or(0)
}

/// 取最低的已命名修饰位；未命名位会被跳过。
pub fn modifier_name(modifier: i32) -> Option<&'static str> {
    let mut bits = modifier & MODIFIER_MASK;
    let mut i = 0;
    while bits != 0 && i < 32 {
        if bits & 1 != 0
            && let Some(name) = MODIFIER_NAMES[i]
        {
            return Some(name);
        }
        bits >>= 1;
        i += 1;
    }
    None
}

/// 由键名取得 keysym；未知返回 [`VOID_SYMBOL`]。
pub fn keycode_by_name(name: &str) -> u32 {
    data::NAME_TO_CODE
        .binary_search_by(|(n, _)| (*n).cmp(name))
        .ok()
        .map(|i| data::NAME_TO_CODE[i].1)
        .unwrap_or(VOID_SYMBOL)
}

/// 由 keysym 取得键名；未知返回 `None`。
pub fn key_name(keycode: u32) -> Option<&'static str> {
    data::CODE_TO_NAME
        .binary_search_by_key(&keycode, |(code, _)| *code)
        .ok()
        .map(|i| data::CODE_TO_NAME[i].1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifier_lookup() {
        assert_eq!(modifier_by_name("Control"), CONTROL_MASK);
        assert_eq!(modifier_by_name("abracadabra"), 0);
        assert_eq!(modifier_by_name("control"), 0);
        assert_eq!(modifier_name(CONTROL_MASK), Some("Control"));
        assert_eq!(modifier_name(RELEASE_MASK), Some("Release"));
        assert_eq!(modifier_name(CONTROL_MASK | RELEASE_MASK), Some("Control"));
    }

    #[test]
    fn keycode_lookup() {
        assert_eq!(keycode_by_name("A"), 0x41);
        assert_eq!(keycode_by_name("z"), 0x7a);
        assert_eq!(keycode_by_name("0"), 0x30);
        assert_eq!(keycode_by_name("grave"), 0x60);
        assert_eq!(keycode_by_name("abracadabra"), VOID_SYMBOL);
        assert_eq!(keycode_by_name("Control+c"), VOID_SYMBOL);
        assert_eq!(key_name(0x61), Some("a"));
        assert_eq!(key_name(0x20), Some("space"));
        assert_eq!(key_name(0xfffe), None);
        assert_eq!(key_name(0xfffffe), None);
    }
}
