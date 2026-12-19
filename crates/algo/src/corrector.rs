//! 近邻纠错。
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
            if len >= 2 {
                let mut variant = Vec::with_capacity(len);
                collect_variants(prefix, 0, 0, 5, &mut variant, prism, &mut results);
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

fn collect_variants(
    prefix: &[u8],
    position: usize,
    distance: usize,
    max_distance: usize,
    variant: &mut Vec<u8>,
    prism: &Prism<'_>,
    results: &mut BTreeMap<(usize, i32), ()>,
) {
    if position == prefix.len() {
        if distance > 0
            && let Some(value) = prism.get_value(variant)
        {
            results.insert((prefix.len(), value), ());
        }
        return;
    }
    let original = prefix[position];
    variant.push(original);
    collect_variants(
        prefix,
        position + 1,
        distance,
        max_distance,
        variant,
        prism,
        results,
    );
    variant.pop();
    if distance < max_distance {
        for &replacement in keyboard_neighbors(original) {
            variant.push(replacement);
            collect_variants(
                prefix,
                position + 1,
                distance + 1,
                max_distance,
                variant,
                prism,
                results,
            );
            variant.pop();
        }
    }
}

fn keyboard_neighbors(ch: u8) -> &'static [u8] {
    match ch {
        b'1' => b"2qw",
        b'2' => b"13qwe",
        b'3' => b"24wer",
        b'4' => b"35ert",
        b'5' => b"46rty",
        b'6' => b"57tyu",
        b'7' => b"68yui",
        b'8' => b"79uio",
        b'9' => b"80iop",
        b'0' => b"9-op[",
        b'-' => b"0=p[]",
        b'=' => b"-[]\\",
        b'[' => b"p]",
        b']' => b"[\\",
        b'\\' => b"]",
        b';' => b"l'",
        b'\'' => b";",
        b',' => b"m.",
        b'.' => b",/",
        b'/' => b".",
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
