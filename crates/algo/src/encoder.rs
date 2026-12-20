//! 规则编码器。

use config::{Config, ConfigItem, ConfigValue};
use regex::Regex;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawCode(pub Vec<String>);

impl RawCode {
    pub fn from_string(code: &str) -> Self {
        Self(
            code.split_whitespace()
                .map(|token| token.to_string())
                .collect(),
        )
    }

    pub fn as_string(&self) -> String {
        self.0.join(" ")
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CodeCoords {
    pub char_index: i32,
    pub code_index: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableEncodingRule {
    pub min_word_length: i32,
    pub max_word_length: i32,
    pub coords: Vec<CodeCoords>,
}

#[derive(Clone, Default)]
pub struct TableEncoder {
    loaded: bool,
    rules: Vec<TableEncodingRule>,
    exclude_patterns: Vec<Regex>,
    tail_anchor: String,
    max_phrase_length: i32,
}

impl TableEncoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// C++ `TableEncoder::max_phrase_length()`：规则允许的最长词组；0 表示未载入。
    pub fn max_phrase_length(&self) -> i32 {
        self.max_phrase_length
    }

    pub fn encoding_rules(&self) -> &[TableEncodingRule] {
        &self.rules
    }

    pub fn tail_anchor(&self) -> &str {
        &self.tail_anchor
    }

    pub fn load_settings(&mut self, config: &Config) -> bool {
        self.loaded = false;
        self.max_phrase_length = 0;
        self.rules.clear();
        self.exclude_patterns.clear();
        self.tail_anchor.clear();

        if let Some(rules) = config.get_list("encoder/rules") {
            for item in rules.iter() {
                let ConfigItem::Map(rule) = item else {
                    continue;
                };
                let Some(ConfigValue::String(formula)) =
                    rule.get("formula").and_then(|v| v.as_value())
                else {
                    continue;
                };
                let mut parsed = TableEncodingRule::default();
                if !Self::parse_formula(formula, &mut parsed) {
                    continue;
                }
                parsed.min_word_length = 0;
                parsed.max_word_length = 0;
                if let Some(value) = rule.get_value("length_equal").and_then(|v| v.as_i64()) {
                    parsed.min_word_length = value as i32;
                    parsed.max_word_length = value as i32;
                    self.max_phrase_length = self.max_phrase_length.max(value as i32);
                } else if let Some(range) =
                    rule.get("length_in_range").and_then(ConfigItem::as_list)
                {
                    if range.size() == 2
                        && let (Some(min), Some(max)) = (
                            range.get_value_at(0).and_then(|v| v.as_i64()),
                            range.get_value_at(1).and_then(|v| v.as_i64()),
                        )
                        && min <= max
                    {
                        parsed.min_word_length = min as i32;
                        parsed.max_word_length = max as i32;
                        self.max_phrase_length = self.max_phrase_length.max(max as i32);
                    } else {
                        continue;
                    }
                }
                self.rules.push(parsed);
            }
        }
        if let Some(patterns) = config.get_list("encoder/exclude_patterns") {
            for item in patterns.iter() {
                if let Some(value) = item.as_value().and_then(|v| v.as_str())
                    && let Ok(pattern) = Regex::new(value)
                {
                    self.exclude_patterns.push(pattern);
                }
            }
        }
        if let Some(anchor) = config.get_string("encoder/tail_anchor") {
            self.tail_anchor = anchor;
        }
        self.loaded = !self.rules.is_empty();
        self.loaded
    }

    fn parse_formula(formula: &str, rule: &mut TableEncodingRule) -> bool {
        if !formula.len().is_multiple_of(2) {
            return false;
        }
        let bytes = formula.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            let char_code = bytes[i];
            let code_code = bytes[i + 1];
            if !char_code.is_ascii_uppercase() || !code_code.is_ascii_lowercase() {
                return false;
            }
            let char_index = if char_code >= b'U' {
                i32::from(char_code) - i32::from(b'Z') - 1
            } else {
                i32::from(char_code) - i32::from(b'A')
            };
            let code_index = if code_code >= b'u' {
                i32::from(code_code) - i32::from(b'z') - 1
            } else {
                i32::from(code_code) - i32::from(b'a')
            };
            rule.coords.push(CodeCoords {
                char_index,
                code_index,
            });
            i += 2;
        }
        true
    }

    pub fn is_code_excluded(&self, code: &str) -> bool {
        self.exclude_patterns
            .iter()
            .any(|pattern| pattern.is_match(code))
    }

    pub fn encode(&self, code: &RawCode, result: &mut String) -> bool {
        let num_syllables = code.len() as i32;
        for rule in &self.rules {
            if num_syllables < rule.min_word_length || num_syllables > rule.max_word_length {
                continue;
            }
            result.clear();
            let mut previous = CodeCoords::default();
            let mut encoded = CodeCoords::default();
            for current in &rule.coords {
                let mut c = *current;
                if c.char_index < 0 {
                    c.char_index += num_syllables;
                }
                if c.char_index >= num_syllables || c.char_index < 0 {
                    continue;
                }
                if current.char_index < 0 && c.char_index < encoded.char_index {
                    continue;
                }
                let start_index = if c.char_index == encoded.char_index {
                    encoded.code_index + 1
                } else {
                    0
                };
                c.code_index = Self::calculate_code_index(
                    &code.0[c.char_index as usize],
                    c.code_index,
                    start_index,
                    &self.tail_anchor,
                );
                if c.code_index >= code.0[c.char_index as usize].len() as i32 || c.code_index < 0 {
                    continue;
                }
                if (current.char_index < 0 || current.code_index < 0)
                    && c.char_index == encoded.char_index
                    && c.code_index <= encoded.code_index
                    && (current.char_index != previous.char_index
                        || current.code_index != previous.code_index)
                {
                    continue;
                }
                let ch = code.0[c.char_index as usize]
                    .as_bytes()
                    .get(c.code_index as usize)
                    .copied()
                    .unwrap_or(0);
                result.push(ch as char);
                previous = *current;
                encoded = c;
            }
            if !result.is_empty() {
                return true;
            }
        }
        false
    }

    fn calculate_code_index(code: &str, index: i32, start: i32, tail_anchor: &str) -> i32 {
        let bytes = code.as_bytes();
        let n = bytes.len() as i32;
        let mut k = 0i32;
        if index < 0 {
            k = n - 1;
            let tail = code
                .char_indices()
                .skip((start + 1).max(0) as usize)
                .find(|(_, c)| tail_anchor.contains(*c))
                .map(|(i, _)| i);
            if let Some(tail) = tail {
                k = tail as i32 - 1;
            }
            let mut remaining = index;
            while {
                remaining += 1;
                remaining < 0
            } {
                k -= 1;
                while k >= 0 && tail_anchor.as_bytes().contains(&bytes[k as usize]) {
                    k -= 1;
                }
            }
        } else {
            let mut remaining = index;
            while {
                let had = remaining > 0;
                remaining -= 1;
                had
            } {
                k += 1;
                while k < n && tail_anchor.as_bytes().contains(&bytes[k as usize]) {
                    k += 1;
                }
            }
        }
        k
    }
}
