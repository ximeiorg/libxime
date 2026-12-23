//! 词典条目收集。
//!
//! 当前覆盖：YAML 表格行解析、显式 code、空 code 按字符编码、去重、
//! word -> codes 查询。preset vocabulary、Encoder 注入与 stem 后续补。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use algo::encoder::{RawCode, ScriptEncoder, TableEncoder, significant_encodings};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RawDictEntry {
    pub text: String,
    pub code: String,
    pub weight: f64,
}

/// 可供 EntryCollector 使用的编码器。
pub trait PhraseEncoder {
    fn encode_phrase(&mut self, phrase: &str, value: &str, collector: &mut EntryCollector) -> bool;
}

pub struct TablePhraseEncoder(pub TableEncoder);

impl PhraseEncoder for TablePhraseEncoder {
    fn encode_phrase(&mut self, phrase: &str, value: &str, collector: &mut EntryCollector) -> bool {
        let encoded = self
            .0
            .encode_phrase(phrase, |word| collector.translate_word(word));
        let mut any = false;
        for code in encoded {
            collector.create_entry(phrase, &code, value);
            any = true;
        }
        any
    }
}

pub struct ScriptPhraseEncoder(pub ScriptEncoder);

impl PhraseEncoder for ScriptPhraseEncoder {
    fn encode_phrase(&mut self, phrase: &str, value: &str, collector: &mut EntryCollector) -> bool {
        let codes = self
            .0
            .encode_phrase(phrase, |word| collector.translate_word(word));
        let mut any = false;
        for code in codes {
            collector.create_entry(phrase, &code.join(" "), value);
            any = true;
        }
        any
    }
}

#[derive(Default)]
pub struct EntryCollector {
    pub entries: Vec<RawDictEntry>,
    pub num_entries: usize,
    words: BTreeMap<String, Vec<(String, f64)>>,
    encode_queue: Vec<(String, String, f64)>,
    collection: BTreeSet<String>,
    preset: BTreeMap<String, f64>,
    has_preset: bool,
    encoder: Option<Box<dyn PhraseEncoder>>,
}

impl EntryCollector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn has_preset(&self) -> bool {
        self.has_preset
    }

    pub fn set_encoder(&mut self, encoder: Box<dyn PhraseEncoder>) {
        self.encoder = Some(encoder);
    }

    pub fn load_preset(&mut self, path: impl AsRef<Path>) -> bool {
        let Ok(text) = std::fs::read_to_string(path) else {
            return false;
        };
        for line in text.lines() {
            let mut columns = line.split('\t');
            let Some(word) = columns.next() else {
                continue;
            };
            let Some(weight) = columns.next() else {
                continue;
            };
            if word.is_empty() {
                continue;
            }
            if let Ok(weight) = weight.parse::<f64>() {
                self.preset.insert(word.to_string(), weight);
            }
        }
        self.has_preset = !self.preset.is_empty();
        self.has_preset
    }

    pub fn resolve_phrase_code(&self, phrase: &str) -> Option<RawCode> {
        let mut codes = Vec::new();
        for ch in phrase.chars() {
            let symbol = ch.to_string();
            let code = self.words.get(&symbol).and_then(|codes| codes.first())?;
            codes.push(code.0.clone());
        }
        Some(RawCode(codes))
    }

    pub fn collection_size(&self) -> usize {
        self.collection.len()
    }

    pub fn create_entry(&mut self, word: &str, code_str: &str, weight_str: &str) {
        if self.has_preset {
            self.collection.insert(word.to_string());
        }
        let scaled = weight_str.ends_with('%');
        let mut weight = 0.0;
        if (weight_str.is_empty() || scaled)
            && let Some(preset_weight) = self.preset.get(word).copied()
        {
            weight = preset_weight;
        }
        if scaled {
            let percentage =
                parse_leading_f64(&weight_str[..weight_str.len() - 1]).unwrap_or(100.0);
            weight *= percentage / 100.0;
        } else if !weight_str.is_empty() {
            weight = parse_leading_f64(weight_str).unwrap_or(0.0);
        }
        if code_str.is_empty() {
            self.encode_queue
                .push((word.to_string(), weight_str.to_string(), weight));
            return;
        }
        if self
            .entries
            .iter()
            .any(|entry| entry.text == word && entry.code == code_str)
        {
            return;
        }
        self.entries.push(RawDictEntry {
            text: word.to_string(),
            code: code_str.to_string(),
            weight,
        });
        if self.has_preset {
            self.collection.insert(word.to_string());
        }
        self.num_entries = self.entries.len();
        if code_str.split_whitespace().count() == 1 {
            self.words
                .entry(word.to_string())
                .or_default()
                .push((code_str.to_string(), weight));
        }
    }

    pub fn translate_word(&mut self, word: &str) -> Vec<String> {
        self.words
            .get(word)
            .map(|values| significant_encodings(values))
            .unwrap_or_default()
    }

    pub fn collect(&mut self, path: impl AsRef<Path>) -> bool {
        let Ok(text) = std::fs::read_to_string(path) else {
            return false;
        };
        let mut in_body = false;
        for line in text.lines() {
            let line = line.trim_end();
            if !in_body {
                if line == "..." {
                    in_body = true;
                }
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let columns: Vec<&str> = line.split('\t').collect();
            if columns.len() < 2 || columns[0].is_empty() {
                continue;
            }
            let code = columns.get(1).copied().unwrap_or("");
            let weight = columns.get(2).copied().unwrap_or("");
            self.create_entry(columns[0], code, weight);
        }
        true
    }

    pub fn finish(&mut self) {
        let queue = std::mem::take(&mut self.encode_queue);
        for (phrase, weight_str, queued_weight) in queue {
            if let Some(mut encoder) = self.encoder.take() {
                let encoded = encoder.encode_phrase(&phrase, &weight_str, self);
                self.encoder = Some(encoder);
                if encoded {
                    continue;
                }
            }
            let Some(code) = self.resolve_phrase_code(&phrase) else {
                continue;
            };
            let code = code.0.join(" ");
            if self
                .entries
                .iter()
                .any(|entry| entry.text == phrase && entry.code == code)
            {
                continue;
            }
            self.entries.push(RawDictEntry {
                text: phrase,
                code,
                weight: queued_weight,
            });
        }
        if self.has_preset {
            let preset = std::mem::take(&mut self.preset);
            for (phrase, weight) in preset {
                if self.collection.contains(&phrase) {
                    continue;
                }
                let Some(code) = self.resolve_phrase_code(&phrase) else {
                    continue;
                };
                let code = code.0.join(" ");
                if let Some(mut encoder) = self.encoder.take() {
                    let encoded = encoder.encode_phrase(&phrase, &weight.to_string(), self);
                    self.encoder = Some(encoder);
                    if encoded {
                        continue;
                    }
                }
                self.entries.push(RawDictEntry {
                    text: phrase,
                    code,
                    weight,
                });
            }
            self.collection.clear();
            self.has_preset = false;
        }
        self.num_entries = self.entries.len();
    }
}

fn parse_leading_f64(value: &str) -> Option<f64> {
    let trimmed = value.trim_start();
    if trimmed.is_empty() {
        return None;
    }
    let mut end = trimmed.len();
    while end > 0 {
        if let Ok(parsed) = trimmed[..end].parse::<f64>() {
            return Some(parsed);
        }
        end -= 1;
        while end > 0 && !trimmed.is_char_boundary(end) {
            end -= 1;
        }
    }
    None
}
