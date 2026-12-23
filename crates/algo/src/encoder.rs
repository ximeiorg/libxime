//! 规则编码器。

use config::{Config, ConfigItem, ConfigValue};
use regex::Regex;

/// 编码器 DFS 输出条数上限。
pub const ENCODER_DFS_LIMIT: usize = 32;
/// 脚本编码短语的最大字符数。
pub const MAX_PHRASE_LENGTH: usize = 32;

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
            if self.max_phrase_length > MAX_PHRASE_LENGTH as i32 {
                self.max_phrase_length = MAX_PHRASE_LENGTH as i32;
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
        self.exclude_patterns.iter().any(|pattern| {
            pattern
                .find(code)
                .is_some_and(|found| found.start() == 0 && found.end() == code.len())
        })
    }

    /// 规则词典的短语编码：逐字符取码、应用 `encode` 公式，最多产出 32 条。
    pub fn encode_phrase<F>(&self, phrase: &str, mut translate: F) -> Vec<String>
    where
        F: FnMut(&str) -> Vec<String>,
    {
        if phrase.chars().count() > self.max_phrase_length.max(0) as usize {
            return Vec::new();
        }
        let mut results = Vec::new();
        let mut code: Vec<String> = Vec::new();
        let mut limit = ENCODER_DFS_LIMIT;
        self.dfs_encode_phrase(phrase, &mut translate, &mut code, &mut limit, &mut results);
        results
    }

    fn dfs_encode_phrase<F>(
        &self,
        phrase: &str,
        translate: &mut F,
        code: &mut Vec<String>,
        limit: &mut usize,
        results: &mut Vec<String>,
    ) -> bool
    where
        F: FnMut(&str) -> Vec<String>,
    {
        if phrase.is_empty() {
            if *limit > 0 {
                *limit -= 1;
            }
            let mut encoded = String::new();
            if self.encode(&RawCode(code.clone()), &mut encoded) && !encoded.is_empty() {
                results.push(encoded);
                return true;
            }
            return false;
        }
        let mut chars = phrase.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        let rest = chars.as_str();
        let word = first.to_string();
        let mut ret = false;
        for translation in translate(&word) {
            if self.is_code_excluded(&translation) {
                continue;
            }
            code.push(translation);
            let ok = self.dfs_encode_phrase(rest, translate, code, limit, results);
            ret |= ok;
            code.pop();
            if *limit == 0 {
                return ret;
            }
        }
        ret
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

/// 脚本编码器：按词表递归取码，长词优先，最多产出 32 条。
#[derive(Clone, Debug, Default)]
pub struct ScriptEncoder;

impl ScriptEncoder {
    pub fn new() -> Self {
        Self
    }

    pub fn encode_phrase<F>(&self, phrase: &str, mut translate: F) -> Vec<Vec<String>>
    where
        F: FnMut(&str) -> Vec<String>,
    {
        let mut results = Vec::new();
        if phrase.chars().count() > MAX_PHRASE_LENGTH {
            return results;
        }
        let mut code = Vec::new();
        let mut limit = ENCODER_DFS_LIMIT;
        self.dfs_encode_phrase(phrase, &mut translate, &mut code, &mut limit, &mut results);
        results
    }

    fn dfs_encode_phrase<F>(
        &self,
        phrase: &str,
        translate: &mut F,
        code: &mut Vec<String>,
        limit: &mut usize,
        results: &mut Vec<Vec<String>>,
    ) -> bool
    where
        F: FnMut(&str) -> Vec<String>,
    {
        if phrase.is_empty() {
            if *limit > 0 {
                *limit -= 1;
            }
            results.push(code.clone());
            return true;
        }
        let mut ret = false;
        let mut boundaries: Vec<usize> = phrase
            .char_indices()
            .skip(1)
            .map(|(index, _)| index)
            .collect();
        boundaries.push(phrase.len());
        boundaries.sort_unstable_by(|a, b| b.cmp(a));
        for end in boundaries {
            let word = &phrase[..end];
            for translation in translate(word) {
                code.push(translation);
                let ok = self.dfs_encode_phrase(&phrase[end..], translate, code, limit, results);
                ret |= ok;
                code.pop();
                if *limit == 0 {
                    return ret;
                }
            }
        }
        ret
    }
}

/// 词条多编码选择：总权重 5% 阈值，按编码字符串排序。
pub fn significant_encodings(encodings: &[(String, f64)]) -> Vec<String> {
    if encodings.is_empty() {
        return Vec::new();
    }
    if encodings.len() == 1 {
        let (code, weight) = &encodings[0];
        return if significant_weight(*weight, *weight) {
            vec![code.clone()]
        } else {
            Vec::new()
        };
    }
    let mut encodings = encodings.to_vec();
    encodings.sort_by(|a, b| a.0.cmp(&b.0));
    let total_weight: f64 = encodings.iter().map(|(_, weight)| *weight).sum();
    encodings
        .into_iter()
        .filter(|(_, weight)| significant_weight(*weight, total_weight))
        .map(|(code, _)| code)
        .collect()
}

fn significant_weight(weight: f64, total_weight: f64) -> bool {
    !matches!(
        weight.partial_cmp(&(total_weight * 0.05)),
        Some(std::cmp::Ordering::Less)
    )
}
