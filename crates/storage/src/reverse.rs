//! `Rime::Reverse/3.1` 只读实现。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::mapped_file::MappedFile;
use crate::offset::{read_cstr, read_u32, resolve_offset};
use crate::string_table::{StringTable, StringTableBuilder, StringTableError};
use crate::table::{ShortEntry, Vocabulary};

const FORMAT_PREFIX: &[u8] = b"Rime::Reverse/";
const STEM_SUFFIX: &str = "\u{1f}stem";

#[derive(Debug)]
pub enum ReverseError {
    Io(std::io::Error),
    InvalidFormat(String),
    Truncated,
    StringTable(StringTableError),
}

impl std::fmt::Display for ReverseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "reverse db I/O error: {error}"),
            Self::InvalidFormat(message) => write!(f, "invalid reverse db: {message}"),
            Self::Truncated => write!(f, "truncated reverse db"),
            Self::StringTable(error) => write!(f, "string table error: {error}"),
        }
    }
}

impl std::error::Error for ReverseError {}

impl From<std::io::Error> for ReverseError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<StringTableError> for ReverseError {
    fn from(error: StringTableError) -> Self {
        Self::StringTable(error)
    }
}

/// 只读反向查词典。
pub struct ReverseDb {
    dict_file_checksum: u32,
    dict_settings: String,
    index: Vec<u32>,
    key_trie: StringTable,
    value_trie: StringTable,
}

/// 构建反查表的单条输入。
#[derive(Clone, Debug, PartialEq)]
pub struct ReverseEntry {
    pub text: String,
    pub syllable_id: i32,
    pub weight: f64,
}

impl ReverseEntry {
    pub fn new(text: impl Into<String>, syllable_id: i32, weight: f64) -> Self {
        Self {
            text: text.into(),
            syllable_id,
            weight,
        }
    }
}

/// 多音节反查条目：`code` 是完整音节 id 序列（如 `你好` → `[ni, hao]`）。
#[derive(Clone, Debug)]
pub struct ReverseCodeEntry {
    pub text: String,
    pub code: Vec<i32>,
    pub weight: f64,
}

impl ReverseCodeEntry {
    pub fn new(text: impl Into<String>, code: Vec<i32>, weight: f64) -> Self {
        Self {
            text: text.into(),
            code,
            weight,
        }
    }
}

impl ReverseDb {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ReverseError> {
        let mapped = MappedFile::open(path)?;
        Self::from_bytes(mapped.as_slice())
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ReverseError> {
        if bytes.len() < 64 {
            return Err(ReverseError::Truncated);
        }
        if !bytes.starts_with(FORMAT_PREFIX) {
            return Err(ReverseError::InvalidFormat("bad prefix".to_string()));
        }
        let version: f64 = std::str::from_utf8(&bytes[..32])
            .unwrap_or("")
            .trim_end_matches('\0')
            .rsplit('/')
            .next()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        if !(3.0..=4.0).contains(&version) {
            return Err(ReverseError::InvalidFormat(format!("version {version}")));
        }
        let dict_file_checksum = read_u32(bytes, 32).ok_or(ReverseError::Truncated)?;
        let settings_offset = resolve_offset(bytes, 36);
        let index_size = read_u32(bytes, 40).ok_or(ReverseError::Truncated)? as usize;
        let index_offset = resolve_offset(bytes, 44);
        let key_offset = resolve_offset(bytes, 48).ok_or(ReverseError::Truncated)?;
        let key_size = read_u32(bytes, 52).ok_or(ReverseError::Truncated)? as usize;
        let value_offset = resolve_offset(bytes, 56).ok_or(ReverseError::Truncated)?;
        let value_size = read_u32(bytes, 60).ok_or(ReverseError::Truncated)? as usize;

        let dict_settings = settings_offset
            .and_then(|offset| read_cstr(bytes, offset))
            .unwrap_or_default();
        let mut index = Vec::with_capacity(index_size);
        if index_size > 0 {
            let index_offset = index_offset.ok_or(ReverseError::Truncated)?;
            for i in 0..index_size {
                index.push(read_u32(bytes, index_offset + i * 4).ok_or(ReverseError::Truncated)?);
            }
        }
        let key_image = bytes
            .get(key_offset..key_offset + key_size)
            .ok_or(ReverseError::Truncated)?;
        let value_image = bytes
            .get(value_offset..value_offset + value_size)
            .ok_or(ReverseError::Truncated)?;
        let key_trie = StringTable::from_image(key_image)?;
        let value_trie = StringTable::from_image(value_image)?;
        Ok(Self {
            dict_file_checksum,
            dict_settings,
            index,
            key_trie,
            value_trie,
        })
    }

    /// 从词条与词干构建反查表。
    pub fn build(
        syllabary: &[String],
        entries: &[ReverseEntry],
        stems: &BTreeMap<String, BTreeSet<String>>,
        dict_file_checksum: u32,
    ) -> Result<Self, ReverseError> {
        let entries: Vec<ReverseCodeEntry> = entries
            .iter()
            .map(|entry| {
                ReverseCodeEntry::new(entry.text.clone(), vec![entry.syllable_id], entry.weight)
            })
            .collect();
        Self::build_codes(syllabary, &entries, stems, dict_file_checksum)
    }

    /// 支持多音节词条的反查表构建；`code` 为完整音节序列。
    pub fn build_codes(
        syllabary: &[String],
        entries: &[ReverseCodeEntry],
        stems: &BTreeMap<String, BTreeSet<String>>,
        dict_file_checksum: u32,
    ) -> Result<Self, ReverseError> {
        Self::build_codes_with_settings(syllabary, entries, stems, dict_file_checksum, None)
    }

    /// 同 [`ReverseDb::build_codes`]，并写入 `dict_settings`（规则编码词典需要）。
    pub fn build_codes_with_settings(
        syllabary: &[String],
        entries: &[ReverseCodeEntry],
        stems: &BTreeMap<String, BTreeSet<String>>,
        dict_file_checksum: u32,
        dict_settings: Option<&str>,
    ) -> Result<Self, ReverseError> {
        for entry in entries {
            if entry.code.is_empty()
                || entry
                    .code
                    .iter()
                    .any(|id| *id < 0 || *id as usize >= syllabary.len())
            {
                return Err(ReverseError::InvalidFormat(
                    "invalid syllable id".to_string(),
                ));
            }
        }
        let mut entries = entries.to_vec();
        let code_string = |entry: &ReverseCodeEntry| {
            entry
                .code
                .iter()
                .map(|id| syllabary[*id as usize].as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        // 参考 `ReverseDb::Build`：同文本按音节串升序（UTF-8 字节序）排列。
        entries.sort_by(|a, b| {
            a.text
                .cmp(&b.text)
                .then_with(|| code_string(a).cmp(&code_string(b)))
        });

        let mut groups: Vec<(String, String)> = Vec::new();
        let mut i = 0;
        while i < entries.len() {
            let text = entries[i].text.clone();
            let mut values: Vec<String> = Vec::new();
            while i < entries.len() && entries[i].text == text {
                let value = code_string(&entries[i]);
                if !value.is_empty() && !values.contains(&value) {
                    values.push(value);
                }
                i += 1;
            }
            groups.push((text, values.join(" ")));
        }

        let mut key_builder = StringTableBuilder::new();
        for (text, _) in &groups {
            key_builder.add(text, 0.0);
        }
        for text in stems.keys() {
            key_builder.add(&format!("{text}{STEM_SUFFIX}"), 0.0);
        }
        let key_ids = key_builder.build();

        let mut value_builder = StringTableBuilder::new();
        let mut values = Vec::new();
        for (_, value) in &groups {
            values.push(value.clone());
        }
        for syllables in stems.values() {
            values.push(syllables.iter().cloned().collect::<Vec<_>>().join(" "));
        }
        for value in &values {
            value_builder.add(value, 0.0);
        }
        let value_ids = value_builder.build();

        let index_size = key_ids.iter().copied().max().unwrap_or(0) as usize + 1;
        let mut index = vec![0u32; index_size];
        for (key_id, value_id) in key_ids.iter().zip(value_ids.iter()) {
            index[*key_id as usize] = *value_id;
        }

        let mut data = vec![0u8; 64];
        data[.."Rime::Reverse/3.1".len()].copy_from_slice(b"Rime::Reverse/3.1");
        data[32..36].copy_from_slice(&dict_file_checksum.to_le_bytes());
        data[40..44].copy_from_slice(&(index.len() as u32).to_le_bytes());
        let index_pos = data.len();
        data[44..48].copy_from_slice(&((index_pos - 44) as i32).to_le_bytes());
        for id in &index {
            data.extend_from_slice(&id.to_le_bytes());
        }

        while !data.len().is_multiple_of(8) {
            data.push(0);
        }
        let key_pos = data.len();
        let key_image = key_builder.dump();
        data[48..52].copy_from_slice(&((key_pos - 48) as i32).to_le_bytes());
        data[52..56].copy_from_slice(&(key_image.len() as u32).to_le_bytes());
        data.extend_from_slice(&key_image);

        while !data.len().is_multiple_of(8) {
            data.push(0);
        }
        let value_pos = data.len();
        let value_image = value_builder.dump();
        data[56..60].copy_from_slice(&((value_pos - 56) as i32).to_le_bytes());
        data[60..64].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
        data.extend_from_slice(&value_image);

        if let Some(settings) = dict_settings.filter(|settings| !settings.is_empty()) {
            let settings_pos = data.len();
            data[36..40].copy_from_slice(&((settings_pos - 36) as i32).to_le_bytes());
            data.extend_from_slice(settings.as_bytes());
            data.push(0);
        }

        Self::from_bytes(&data)
    }

    /// 从 `Vocabulary` 构建。
    pub fn build_vocabulary(
        syllabary: &[String],
        vocabulary: &Vocabulary,
        stems: &BTreeMap<String, BTreeSet<String>>,
        dict_file_checksum: u32,
    ) -> Result<Self, ReverseError> {
        let mut entries = Vec::new();
        for (syllable_id, page) in &vocabulary.pages {
            for ShortEntry { text, weight, .. } in &page.entries {
                entries.push(ReverseEntry::new(text.clone(), *syllable_id, *weight));
            }
        }
        Self::build(syllabary, &entries, stems, dict_file_checksum)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ReverseError> {
        let mut data = vec![0u8; 64];
        data[.."Rime::Reverse/3.1".len()].copy_from_slice(b"Rime::Reverse/3.1");
        data[32..36].copy_from_slice(&self.dict_file_checksum.to_le_bytes());
        data[40..44].copy_from_slice(&(self.index.len() as u32).to_le_bytes());
        let index_pos = data.len();
        data[44..48].copy_from_slice(&((index_pos - 44) as i32).to_le_bytes());
        for id in &self.index {
            data.extend_from_slice(&id.to_le_bytes());
        }
        while !data.len().is_multiple_of(8) {
            data.push(0);
        }
        let key_pos = data.len();
        let key_image = self.key_trie.image();
        data[48..52].copy_from_slice(&((key_pos - 48) as i32).to_le_bytes());
        data[52..56].copy_from_slice(&(key_image.len() as u32).to_le_bytes());
        data.extend_from_slice(&key_image);
        while !data.len().is_multiple_of(8) {
            data.push(0);
        }
        let value_pos = data.len();
        let value_image = self.value_trie.image();
        data[56..60].copy_from_slice(&((value_pos - 56) as i32).to_le_bytes());
        data[60..64].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
        data.extend_from_slice(&value_image);
        if !self.dict_settings.is_empty() {
            let settings_pos = data.len();
            data[36..40].copy_from_slice(&((settings_pos - 36) as i32).to_le_bytes());
            data.extend_from_slice(self.dict_settings.as_bytes());
            data.push(0);
        }
        std::fs::write(path, data).map_err(ReverseError::Io)
    }

    pub fn dict_file_checksum(&self) -> u32 {
        self.dict_file_checksum
    }

    pub fn dict_settings(&self) -> &str {
        &self.dict_settings
    }

    /// 普通反查：`text` -> 以空格分隔的音节串。
    pub fn lookup(&self, text: &str) -> Option<String> {
        self.lookup_key(text)
    }

    /// 词干反查：key 带 `\x1fstem` 后缀。
    pub fn lookup_stems(&self, text: &str) -> Option<String> {
        self.lookup_key(&format!("{text}{STEM_SUFFIX}"))
    }

    fn lookup_key(&self, key: &str) -> Option<String> {
        if self.index.is_empty() {
            return None;
        }
        let key_id = self.key_trie.lookup(key);
        if key_id == crate::string_table::INVALID_STRING_ID {
            return None;
        }
        let value_id = *self.index.get(key_id as usize)?;
        let value = self.value_trie.get_string(value_id).ok()?;
        if value.is_empty() { None } else { Some(value) }
    }
}
