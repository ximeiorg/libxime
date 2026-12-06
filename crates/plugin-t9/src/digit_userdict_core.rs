//! 九键数字用户词典核心，对应 `librime-t9/src/t9_digit_userdict_core.{h,cc}`。

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageOpKind {
    Update,
    Erase,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageOp {
    pub kind: StorageOpKind,
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub text: String,
    pub pinyin: String,
    pub dee: f64,
    pub commits: i32,
    pub last_tick: u64,
    pub full_code: String,
    pub input_digits: String,
}

#[derive(Default)]
pub struct T9DigitUserDictCore {
    entries_by_code: BTreeMap<String, Vec<Entry>>,
    digit_to_code: BTreeMap<String, Vec<String>>,
    tick: u64,
}

fn letter_to_digit(letter: char) -> Option<char> {
    match letter.to_ascii_lowercase() {
        'a' | 'b' | 'c' => Some('2'),
        'd' | 'e' | 'f' => Some('3'),
        'g' | 'h' | 'i' => Some('4'),
        'j' | 'k' | 'l' => Some('5'),
        'm' | 'n' | 'o' => Some('6'),
        'p' | 'q' | 'r' | 's' => Some('7'),
        't' | 'u' | 'v' => Some('8'),
        'w' | 'x' | 'y' | 'z' => Some('9'),
        _ => None,
    }
}

impl T9DigitUserDictCore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn set_tick(&mut self, tick: u64) {
        self.tick = tick;
    }

    pub fn size(&self) -> usize {
        self.entries_by_code.len()
    }

    pub fn formula_d(delta: f64, now: f64, old_dee: f64, old_tick: f64) -> f64 {
        delta + old_dee * ((old_tick - now) / 200.0).exp()
    }

    pub fn formula_p(s: f64, u: f64, t: f64, d: f64) -> f64 {
        let k_m: f64 = 1.0 / (1.0 - (-0.005f64).exp());
        let m = s - (s - u) * (1.0 - (-t / 10000.0).exp()).powi(10);
        if d < 20.0 {
            m + (0.5 - m) * (d / k_m)
        } else {
            m + (1.0 - m) * (4.0f64.powf(d / k_m) - 1.0) / 3.0
        }
    }

    pub fn build_lookup_key(rime_input: &str) -> String {
        let mut left_pinyin = String::new();
        let mut digits = String::new();
        for ch in rime_input.chars() {
            if ('2'..='9').contains(&ch) {
                digits.push(ch);
            } else if ch.is_ascii_alphabetic() {
                left_pinyin.push(ch.to_ascii_lowercase());
            }
        }
        if digits.is_empty() && left_pinyin.is_empty() {
            String::new()
        } else if digits.is_empty() {
            left_pinyin
        } else if left_pinyin.is_empty() {
            digits
        } else {
            format!("{digits}:{left_pinyin}")
        }
    }

    pub fn pinyin_to_full_code(pinyin: &str) -> String {
        if pinyin.is_empty() {
            return String::new();
        }
        let mut result = String::new();
        for syllable in pinyin.split_whitespace() {
            let mut mapped = String::new();
            for ch in syllable.chars() {
                let Some(digit) = letter_to_digit(ch) else {
                    return String::new();
                };
                mapped.push(digit);
            }
            result.push_str(&mapped);
        }
        result
    }

    pub fn build_key(input_digits: &str, full_code: &str, text: &str) -> String {
        format!("{input_digits}\t{full_code}\t{text}")
    }

    pub fn parse_key(key: &str) -> Option<(String, String, String)> {
        let mut parts = key.splitn(3, '\t');
        let input = parts.next()?;
        let code = parts.next()?;
        let text = parts.next()?;
        Some((input.to_string(), code.to_string(), text.to_string()))
    }

    pub fn pack_value(entry: &Entry) -> String {
        format!(
            "p={}\tc={}\td={}\tt={}",
            entry.pinyin, entry.commits, entry.dee, entry.last_tick
        )
    }

    pub fn unpack_value(value: &str) -> Option<Entry> {
        let mut entry = Entry::default();
        let mut seen = [false; 4];
        for field in value.split('\t') {
            let (prefix, value) = field.split_once('=')?;
            match prefix {
                "p" => {
                    entry.pinyin = value.to_string();
                    seen[0] = true;
                }
                "c" => {
                    entry.commits = value.parse().ok()?;
                    seen[1] = true;
                }
                "d" => {
                    entry.dee = value.parse().ok()?;
                    seen[2] = true;
                }
                "t" => {
                    entry.last_tick = value.parse().ok()?;
                    seen[3] = true;
                }
                _ => return None,
            }
        }
        seen.iter().all(|seen| *seen).then_some(entry)
    }

    pub fn memorize(&mut self, digits: &str, text: &str, pinyin: &str) -> Vec<StorageOp> {
        let mut ops = Vec::new();
        if digits.is_empty() || text.is_empty() || pinyin.is_empty() {
            return ops;
        }
        let full_code = Self::pinyin_to_full_code(pinyin);
        if full_code.is_empty() {
            return ops;
        }
        self.tick += 1;
        let tick = self.tick;
        let entries = self.entries_by_code.entry(full_code.clone()).or_default();
        for entry in entries.iter_mut() {
            if entry.text == text {
                entry.commits += 1;
                entry.dee = Self::formula_d(1.0, tick as f64, entry.dee, entry.last_tick as f64);
                entry.last_tick = tick;
                if entry.pinyin.is_empty() {
                    entry.pinyin = pinyin.to_string();
                }
                if entry.input_digits != digits {
                    if let Some(list) = self.digit_to_code.get_mut(&entry.input_digits) {
                        list.retain(|code| code != &full_code);
                        if list.is_empty() {
                            self.digit_to_code.remove(&entry.input_digits);
                        }
                    }
                    ops.push(StorageOp {
                        kind: StorageOpKind::Erase,
                        key: Self::build_key(&entry.input_digits, &full_code, text),
                        value: String::new(),
                    });
                    entry.input_digits = digits.to_string();
                    let list = self.digit_to_code.entry(digits.to_string()).or_default();
                    if !list.contains(&full_code) {
                        list.push(full_code.clone());
                    }
                }
                ops.push(StorageOp {
                    kind: StorageOpKind::Update,
                    key: Self::build_key(&entry.input_digits, &full_code, text),
                    value: Self::pack_value(entry),
                });
                return ops;
            }
        }
        let entry = Entry {
            text: text.to_string(),
            pinyin: pinyin.to_string(),
            dee: Self::formula_d(1.0, tick as f64, 0.0, 0.0),
            commits: 1,
            last_tick: tick,
            full_code: full_code.clone(),
            input_digits: digits.to_string(),
        };
        entries.push(entry.clone());
        let list = self.digit_to_code.entry(digits.to_string()).or_default();
        if !list.contains(&full_code) {
            list.push(full_code.clone());
        }
        ops.push(StorageOp {
            kind: StorageOpKind::Update,
            key: Self::build_key(digits, &full_code, text),
            value: Self::pack_value(&entry),
        });
        ops
    }

    pub fn forget(&mut self, digits: &str, text: &str) -> Vec<StorageOp> {
        let mut ops = Vec::new();
        let Some(codes) = self.digit_to_code.get(digits).cloned() else {
            return ops;
        };
        self.tick += 1;
        let tick = self.tick;
        let mut remaining_codes = Vec::new();
        for code in codes {
            let Some(entries) = self.entries_by_code.get_mut(&code) else {
                continue;
            };
            let mut code_has_remaining = false;
            let mut index = 0;
            while index < entries.len() {
                if entries[index].text == text {
                    entries[index].commits -= 1;
                    if entries[index].commits <= 0 {
                        ops.push(StorageOp {
                            kind: StorageOpKind::Erase,
                            key: Self::build_key(digits, &code, text),
                            value: String::new(),
                        });
                        entries.remove(index);
                        continue;
                    }
                    entries[index].dee = Self::formula_d(
                        0.0,
                        tick as f64,
                        entries[index].dee,
                        entries[index].last_tick as f64,
                    );
                    entries[index].last_tick = tick;
                    ops.push(StorageOp {
                        kind: StorageOpKind::Update,
                        key: Self::build_key(digits, &code, text),
                        value: Self::pack_value(&entries[index]),
                    });
                }
                if entries[index].commits > 0 {
                    code_has_remaining = true;
                }
                index += 1;
            }
            if code_has_remaining {
                remaining_codes.push(code.clone());
            }
            if entries.is_empty() {
                self.entries_by_code.remove(&code);
            }
        }
        if remaining_codes.is_empty() {
            self.digit_to_code.remove(digits);
        } else {
            self.digit_to_code
                .insert(digits.to_string(), remaining_codes);
        }
        ops
    }

    pub fn lookup(&self, digits: &str, limit: usize) -> Vec<Entry> {
        let mut ranked: Vec<(u8, Entry)> = Vec::new();
        if let Some(codes) = self.digit_to_code.get(digits) {
            for code in codes {
                if let Some(entries) = self.entries_by_code.get(code) {
                    for entry in entries {
                        if entry.commits > 0 {
                            ranked.push((0, entry.clone()));
                        }
                    }
                }
            }
        }
        if let Some(colon) = digits.find(':') {
            let remaining = &digits[..colon];
            let left_pinyin = &digits[colon + 1..];
            if left_pinyin.len() >= 2 {
                let left_code = Self::pinyin_to_full_code(left_pinyin);
                if !left_code.is_empty() {
                    let full_digits = format!("{left_code}{remaining}");
                    if full_digits != digits
                        && let Some(codes) = self.digit_to_code.get(&full_digits)
                    {
                        for code in codes {
                            if let Some(entries) = self.entries_by_code.get(code) {
                                for entry in entries {
                                    if entry.commits <= 0 {
                                        continue;
                                    }
                                    let first =
                                        entry.pinyin.split(' ').next().unwrap_or(&entry.pinyin);
                                    if first.starts_with(left_pinyin) {
                                        let duplicate = ranked.iter().any(|(_, existing)| {
                                            existing.text == entry.text
                                                && existing.full_code == entry.full_code
                                        });
                                        if !duplicate {
                                            ranked.push((1, entry.clone()));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        ranked.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| {
                    b.1.dee
                        .partial_cmp(&a.1.dee)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| b.1.commits.cmp(&a.1.commits))
        });
        let mut result: Vec<Entry> = ranked.into_iter().map(|(_, entry)| entry).collect();
        if limit > 0 {
            result.truncate(limit);
        }
        result
    }

    pub fn insert_from_storage(&mut self, key: &str, value: &str) {
        let Some((input_digits, full_code, text)) = Self::parse_key(key) else {
            return;
        };
        let Some(mut entry) = Self::unpack_value(value) else {
            return;
        };
        entry.full_code = full_code.clone();
        entry.input_digits = input_digits.clone();
        entry.text = text.clone();
        let entries = self.entries_by_code.entry(full_code.clone()).or_default();
        if let Some(existing) = entries.iter_mut().find(|existing| existing.text == text) {
            existing.pinyin = entry.pinyin;
            existing.dee = entry.dee;
            existing.commits = entry.commits;
            existing.last_tick = entry.last_tick;
            existing.input_digits = input_digits.clone();
        } else {
            entries.push(entry);
        }
        let list = self.digit_to_code.entry(input_digits).or_default();
        if !list.contains(&full_code) {
            list.push(full_code);
        }
    }

    /// 导出 `key\tvalue` 文本（与 LevelDB 存储同构）。
    pub fn export_storage(&self) -> String {
        let mut text = String::new();
        for entries in self.entries_by_code.values() {
            for entry in entries {
                let key = Self::build_key(&entry.input_digits, &entry.full_code, &entry.text);
                text.push_str(&key);
                text.push('\t');
                text.push_str(&Self::pack_value(entry));
                text.push('\n');
            }
        }
        text
    }

    pub fn import_storage(&mut self, text: &str) -> usize {
        let mut imported = 0;
        for line in text.lines() {
            let parts: Vec<&str> = line.splitn(4, '\t').collect();
            if parts.len() != 4 {
                continue;
            }
            let key = format!("{}\t{}\t{}", parts[0], parts[1], parts[2]);
            self.insert_from_storage(&key, parts[3]);
            imported += 1;
        }
        imported
    }

    pub fn reset(&mut self) {
        self.entries_by_code.clear();
        self.digit_to_code.clear();
        self.tick = 0;
    }
}
