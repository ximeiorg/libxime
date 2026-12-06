//! 拼写代数运算（spelling calculus），对应 `src/rime/algo/calculus.{h,cc}`。
//!
//! 支持的公式：
//! - `xlit/abc/ABC/`
//! - `xform/^([zcs])h(.*)$/$1$2/`
//! - `erase/^[czs]h[aoe]ng?$/`
//! - `derive/^([zcs])h/$1/`（可带 `correction` / `abbrev` / `fuzz` 标签）
//! - `fuzz/zyx/zx/`
//! - `abbrev/^([zcs]h).*$/$1/`
//! - `reorder/zyx/`、`reorder/zyx/dedup`
//!
//! 与 C++ 的差异：
//! - 使用 Rust `regex` 代替 Boost.Regex；`\l`/`\u` 会被翻译为 `[a-z]`/`[A-Z]`。
//!   若 schema 使用了 lookaround / 反向引用，需要后续切到 `fancy-regex`（TODO S-06）。
//! - C++ 的异常路径改为 `Option`/`bool`，解析失败返回 `None`，运行期不 panic。

use std::collections::HashMap;

use regex::Regex;

use crate::spelling::{Spelling, SpellingType};

/// log(0.5)，对应 `kAbbreviationPenalty` / `kFuzzySpellingPenalty`。
pub const ABBREVIATION_PENALTY: f64 = -std::f64::consts::LN_2;
/// log(0.5)，对应 `kFuzzySpellingPenalty`。
pub const FUZZY_SPELLING_PENALTY: f64 = -std::f64::consts::LN_2;
/// log(0.01)，对应 `kCorrectionPenalty`。
pub const CORRECTION_PENALTY: f64 = -4.605_170_185_988_091;

/// 运算规则。
pub trait Calculation: Send {
    fn apply(&mut self, spelling: &mut Spelling) -> bool;

    /// 是否把结果作为新增拼写保留。
    fn addition(&self) -> bool {
        true
    }

    /// 是否保留原拼写。
    fn deletion(&self) -> bool {
        true
    }
}

/// 公式解析器。
#[derive(Debug, Default)]
pub struct Calculus;

impl Calculus {
    pub fn new() -> Self {
        Self
    }

    /// 解析一条公式；失败返回 `None`。
    pub fn parse(&self, definition: &str) -> Option<Box<dyn Calculation>> {
        let sep = definition
            .chars()
            .find(|c| !"zyxwvutsrqponmlkjihgfedcba".contains(*c))?;
        let args: Vec<&str> = definition.split(sep).collect();
        match *args.first()? {
            "xlit" => Transliteration::parse(&args).map(|c| Box::new(c) as _),
            "xform" => Transformation::parse(&args).map(|c| Box::new(c) as _),
            "erase" => Erasion::parse(&args).map(|c| Box::new(c) as _),
            "derive" => Derivation::parse(&args),
            "fuzz" => Fuzzing::parse(&args).map(|c| Box::new(c) as _),
            "abbrev" => Abbreviation::parse(&args).map(|c| Box::new(c) as _),
            "reorder" => Reorder::parse(&args).map(|c| Box::new(c) as _),
            _ => None,
        }
    }
}

/// 把 Boost.Regex 中 librime 用到的 `\l` / `\u` 翻译成 Rust regex 语法。
fn compile_pattern(pattern: &str) -> Option<Regex> {
    let mut translated = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('l') => translated.push_str("[a-z]"),
                Some('u') => translated.push_str("[A-Z]"),
                Some(other) => {
                    translated.push('\\');
                    translated.push(other);
                }
                None => translated.push('\\'),
            }
        } else {
            translated.push(c);
        }
    }
    Regex::new(&translated).ok()
}

/// `xlit/left/right/`
#[derive(Debug)]
pub struct Transliteration {
    char_map: HashMap<char, char>,
}

impl Transliteration {
    fn parse(args: &[&str]) -> Option<Self> {
        if args.len() < 3 {
            return None;
        }
        let left: Vec<char> = args[1].chars().collect();
        let right: Vec<char> = args[2].chars().collect();
        if left.len() != right.len() {
            return None;
        }
        Some(Self {
            char_map: left.into_iter().zip(right).collect(),
        })
    }
}

impl Calculation for Transliteration {
    fn apply(&mut self, spelling: &mut Spelling) -> bool {
        if spelling.str.is_empty() {
            return false;
        }
        let mut modified = false;
        let mut result = String::with_capacity(spelling.str.len());
        for c in spelling.str.chars() {
            let next = *self.char_map.get(&c).unwrap_or(&c);
            if next != c {
                modified = true;
            }
            result.push(next);
        }
        if modified {
            spelling.str = result;
        }
        modified
    }
}

/// Rust regex 的 `$1on` 会被解析成组名 `1on`；C++ Boost 语义是 `$1` + `on`。
/// 把 `$<digits>` 统一改成 `${<digits>}`，避免替换结果为空。
fn normalize_replacement(replacement: &str) -> String {
    let mut result = String::with_capacity(replacement.len());
    let mut chars = replacement.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            result.push(ch);
            continue;
        }
        if chars.peek() == Some(&'{') {
            result.push('$');
            continue;
        }
        let mut digits = String::new();
        while let Some(next) = chars.peek().copied() {
            if next.is_ascii_digit() {
                digits.push(next);
                chars.next();
            } else {
                break;
            }
        }
        if digits.is_empty() {
            result.push('$');
        } else {
            result.push_str("${");
            result.push_str(&digits);
            result.push('}');
        }
    }
    result
}

/// `xform/pattern/replacement/`
#[derive(Debug)]
pub struct Transformation {
    pattern: Regex,
    replacement: String,
}

impl Transformation {
    fn new(pattern: &str, replacement: &str) -> Option<Self> {
        if pattern.is_empty() {
            return None;
        }
        Some(Self {
            pattern: compile_pattern(pattern)?,
            replacement: normalize_replacement(replacement),
        })
    }

    fn parse(args: &[&str]) -> Option<Self> {
        if args.len() < 3 {
            return None;
        }
        Self::new(args[1], args[2])
    }
}

impl Calculation for Transformation {
    fn apply(&mut self, spelling: &mut Spelling) -> bool {
        if spelling.str.is_empty() {
            return false;
        }
        let replaced = self
            .pattern
            .replace_all(&spelling.str, self.replacement.as_str());
        if replaced.as_ref() == spelling.str.as_str() {
            return false;
        }
        spelling.str = replaced.into_owned();
        true
    }
}

/// `erase/pattern/`：整串匹配后清空，`addition() == false`。
#[derive(Debug)]
pub struct Erasion {
    pattern: Regex,
}

impl Erasion {
    fn parse(args: &[&str]) -> Option<Self> {
        if args.len() < 2 {
            return None;
        }
        let pattern = args[1];
        if pattern.is_empty() {
            return None;
        }
        let anchored = format!("^(?:{pattern})$");
        Some(Self {
            pattern: compile_pattern(&anchored)?,
        })
    }
}

impl Calculation for Erasion {
    fn apply(&mut self, spelling: &mut Spelling) -> bool {
        if spelling.str.is_empty() {
            return false;
        }
        if !self.pattern.is_match(&spelling.str) {
            return false;
        }
        spelling.str.clear();
        true
    }

    fn addition(&self) -> bool {
        false
    }
}

/// `derive/pattern/replacement/`，`deletion() == false`。
#[derive(Debug)]
pub struct Derivation {
    transformation: Transformation,
}

impl Derivation {
    fn parse(args: &[&str]) -> Option<Box<dyn Calculation>> {
        if args.len() < 3 {
            return None;
        }
        if args.len() > 3 {
            match args[3] {
                "correction" => {
                    return Correction::new(args[1], args[2]).map(|c| Box::new(c) as _);
                }
                "abbrev" => {
                    return Abbreviation::new(args[1], args[2]).map(|c| Box::new(c) as _);
                }
                "fuzz" => {
                    return Fuzzing::new(args[1], args[2]).map(|c| Box::new(c) as _);
                }
                _ => {}
            }
        }
        Transformation::new(args[1], args[2]).map(|t| Box::new(Self { transformation: t }) as _)
    }
}

impl Calculation for Derivation {
    fn apply(&mut self, spelling: &mut Spelling) -> bool {
        self.transformation.apply(spelling)
    }

    fn deletion(&self) -> bool {
        false
    }
}

/// `fuzz/left/right/`：在 `derive` 基础上标记模糊音与惩罚。
#[derive(Debug)]
pub struct Fuzzing {
    transformation: Transformation,
}

impl Fuzzing {
    fn new(pattern: &str, replacement: &str) -> Option<Self> {
        Transformation::new(pattern, replacement).map(|transformation| Self { transformation })
    }

    fn parse(args: &[&str]) -> Option<Self> {
        if args.len() < 3 {
            return None;
        }
        Self::new(args[1], args[2])
    }
}

impl Calculation for Fuzzing {
    fn apply(&mut self, spelling: &mut Spelling) -> bool {
        let applied = self.transformation.apply(spelling);
        if applied {
            spelling.properties.r#type = SpellingType::Fuzzy;
            spelling.properties.credibility += FUZZY_SPELLING_PENALTY;
        }
        applied
    }

    fn deletion(&self) -> bool {
        false
    }
}

/// `abbrev/left/right/`：在 `derive` 基础上标记简拼与惩罚。
#[derive(Debug)]
pub struct Abbreviation {
    transformation: Transformation,
}

impl Abbreviation {
    fn new(pattern: &str, replacement: &str) -> Option<Self> {
        Transformation::new(pattern, replacement).map(|transformation| Self { transformation })
    }

    fn parse(args: &[&str]) -> Option<Self> {
        if args.len() < 3 {
            return None;
        }
        Self::new(args[1], args[2])
    }
}

impl Calculation for Abbreviation {
    fn apply(&mut self, spelling: &mut Spelling) -> bool {
        let applied = self.transformation.apply(spelling);
        if applied {
            spelling.properties.r#type = SpellingType::Abbreviation;
            spelling.properties.credibility += ABBREVIATION_PENALTY;
        }
        applied
    }

    fn deletion(&self) -> bool {
        false
    }
}

/// `derive/.../correction`
#[derive(Debug)]
pub struct Correction {
    transformation: Transformation,
}

impl Correction {
    fn new(pattern: &str, replacement: &str) -> Option<Self> {
        Transformation::new(pattern, replacement).map(|transformation| Self { transformation })
    }
}

impl Calculation for Correction {
    fn apply(&mut self, spelling: &mut Spelling) -> bool {
        let applied = self.transformation.apply(spelling);
        if applied {
            spelling.properties.is_correction = true;
            spelling.properties.credibility += CORRECTION_PENALTY;
        }
        applied
    }

    fn deletion(&self) -> bool {
        false
    }
}

/// `reorder/zyx/` 与 `reorder/zyx/dedup`。
#[derive(Debug)]
pub struct Reorder {
    order: Vec<char>,
    dedup: bool,
}

impl Reorder {
    fn parse(args: &[&str]) -> Option<Self> {
        if args.len() < 2 {
            return None;
        }
        let order: Vec<char> = args[1].chars().collect();
        if order.is_empty() {
            return None;
        }
        Some(Self {
            order,
            dedup: args.len() > 2 && args[2] == "dedup",
        })
    }

    fn key_index(&self, c: char) -> Option<usize> {
        self.order.iter().position(|&k| k == c)
    }
}

impl Calculation for Reorder {
    fn apply(&mut self, spelling: &mut Spelling) -> bool {
        if spelling.str.is_empty() {
            return false;
        }
        let chars: Vec<char> = spelling.str.chars().collect();
        let mut result = String::with_capacity(spelling.str.len());
        let mut modified = false;

        let mut key_count = vec![0usize; self.order.len()];
        let mut group_start: Option<usize> = None;
        let mut last_key_index = 0usize;
        let mut needs_reorder = false;

        fn flush_group(result: &mut String, key_count: &[usize], order: &[char], dedup: bool) {
            for (k, &count) in key_count.iter().enumerate() {
                if count == 0 {
                    continue;
                }
                let n = if dedup { 1 } else { count };
                for _ in 0..n {
                    result.push(order[k]);
                }
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn settle_group(
            end: usize,
            chars: &[char],
            result: &mut String,
            modified: &mut bool,
            key_count: &mut [usize],
            group_start: &mut Option<usize>,
            needs_reorder: bool,
            order: &[char],
            dedup: bool,
        ) {
            let Some(start) = *group_start else {
                return;
            };
            if needs_reorder {
                if !*modified {
                    *modified = true;
                    result.extend(&chars[..start]);
                }
                flush_group(result, key_count, order, dedup);
            } else if *modified {
                result.extend(&chars[start..end]);
            }
            key_count.fill(0);
            *group_start = None;
        }

        let mut i = 0usize;
        while i < chars.len() {
            let c = chars[i];
            if let Some(k) = self.key_index(c) {
                if group_start.is_none() {
                    group_start = Some(i);
                    needs_reorder = false;
                } else if k < last_key_index {
                    needs_reorder = true;
                }
                last_key_index = k;
                key_count[k] += 1;
                if self.dedup && key_count[k] > 1 {
                    needs_reorder = true;
                }
                i += 1;
                continue;
            }

            settle_group(
                i,
                &chars,
                &mut result,
                &mut modified,
                &mut key_count,
                &mut group_start,
                needs_reorder,
                &self.order,
                self.dedup,
            );
            if modified {
                result.push(c);
            }
            i += 1;
        }
        settle_group(
            chars.len(),
            &chars,
            &mut result,
            &mut modified,
            &mut key_count,
            &mut group_start,
            needs_reorder,
            &self.order,
            self.dedup,
        );

        if modified {
            spelling.str = result;
        }
        modified
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply_one(formula: &str, input: &str) -> (bool, Spelling) {
        let calc = Calculus::new();
        let mut c = calc.parse(formula).expect("formula should parse");
        let mut s = Spelling::new(input);
        let applied = c.apply(&mut s);
        (applied, s)
    }

    #[test]
    fn reorder_basic() {
        let formula = "reorder SCZHLFGDBKTPIUÜANREO";
        assert_eq!(apply_one(formula, "FZ").1.str, "ZF");
        assert_eq!(apply_one(formula, "FZURO").1.str, "ZFURO");
        assert_eq!(apply_one(formula, "UZRF").1.str, "ZFUR");
    }

    #[test]
    fn reorder_dedup() {
        let formula = "reorder SCZHLFGDBKTPIUÜANREO dedup";
        assert_eq!(apply_one(formula, "ZZFFUU").1.str, "ZFU");
        assert_eq!(apply_one(formula, "FFZZUU").1.str, "ZFU");
    }
}
