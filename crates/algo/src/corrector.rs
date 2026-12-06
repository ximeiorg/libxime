//! 近邻纠错，对应 `src/rime/dict/corrector.{h,cc}` 的 `NearSearchCorrector`。
//!
//! 简化实现：对输入前缀做一次键盘邻键替换/相邻换位，再查询 Prism。

use std::collections::BTreeMap;

use storage::prism::Prism;

const CORRECTION_CREDIBILITY: f64 = -4.605_170_185_988_091;

#[derive(Default)]
pub struct NearSearchCorrector;

impl NearSearchCorrector {
    pub fn new() -> Self {
        Self
    }

    /// 返回 `(matched_len, prism_value)`；不包含原样匹配。
    pub fn search(&self, input: &[u8], prism: &Prism<'_>) -> Vec<(usize, i32)> {
        let mut results = BTreeMap::new();
        let max_len = input.len().min(prism.max_key_length());
        for len in 1..=max_len {
            let prefix = &input[..len];
            if let Some(value) = prism.get_value(prefix) {
                results.insert((len, value), ());
            }
            for position in 0..len {
                let mut variant = prefix.to_vec();
                let original = variant[position];
                for &replacement in keyboard_neighbors(original) {
                    variant[position] = replacement;
                    if let Some(value) = prism.get_value(&variant) {
                        results.insert((len, value), ());
                    }
                }
                variant[position] = original;
            }
            if len >= 2 {
                for position in 0..len - 1 {
                    let mut variant = prefix.to_vec();
                    variant.swap(position, position + 1);
                    if let Some(value) = prism.get_value(&variant) {
                        results.insert((len, value), ());
                    }
                }
            }
        }
        results.into_keys().collect()
    }

    pub fn credibility(&self) -> f64 {
        CORRECTION_CREDIBILITY
    }
}

fn keyboard_neighbors(ch: u8) -> &'static [u8] {
    match ch {
        b'q' => b"w",
        b'w' => b"qe",
        b'e' => b"wr",
        b'r' => b"et",
        b't' => b"ry",
        b'y' => b"tu",
        b'u' => b"yi",
        b'i' => b"uo",
        b'o' => b"ip",
        b'p' => b"o[",
        b'a' => b"s",
        b's' => b"ad",
        b'd' => b"sf",
        b'f' => b"dg",
        b'g' => b"fh",
        b'h' => b"gj",
        b'j' => b"hk",
        b'k' => b"jl",
        b'l' => b"k;",
        b'z' => b"x",
        b'x' => b"zc",
        b'c' => b"xv",
        b'v' => b"cb",
        b'b' => b"vn",
        b'n' => b"bm",
        b'm' => b"n,",
        _ => b"",
    }
}
