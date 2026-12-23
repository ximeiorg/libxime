//! `.prism.bin` 只读实现。
//!
//! 格式：`Rime::Prism/5.0`
//! - `Metadata`（320 字节，自相对 `OffsetPtr`）
//! - Darts double-array 镜像
//! - `SpellingMap`：`Array<List<SpellingDescriptor>>`
//!
//! 目前只实现读取；`Prism::Build`/`Save` 在 P3 后半段补。

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::marker::PhantomData;

use crate::darts::Darts;
use crate::offset::{read_cstr, read_f32, read_fixed_str, read_i32, read_u32, resolve_offset};

const METADATA_SIZE: usize = 320;
const METADATA_SIZE_V4: usize = 316;
const FORMAT_OFFSET: usize = 0;
const FORMAT_LEN: usize = 32;
const DICT_CHECKSUM_OFFSET: usize = 32;
const SCHEMA_CHECKSUM_OFFSET: usize = 36;
const NUM_SYLLABLES_OFFSET: usize = 40;
const NUM_SPELLINGS_OFFSET: usize = 44;
const DOUBLE_ARRAY_SIZE_OFFSET: usize = 48;
const DOUBLE_ARRAY_OFFSET: usize = 52;
const SPELLING_MAP_OFFSET: usize = 56;
const ALPHABET_OFFSET: usize = 60;
const ALPHABET_LEN: usize = 256;
const MAX_KEY_LENGTH_OFFSET: usize = 316;

const FORMAT_PREFIX: &str = "Rime::Prism/";
const TYPE_IS_CORRECTION_MASK: i32 = 1 << 30;
const SPELLING_TYPE_MASK: i32 = !TYPE_IS_CORRECTION_MASK;
const DEFAULT_ALPHABET: &str = "abcdefghijklmnopqrstuvwxyz";

#[derive(Clone, Debug, PartialEq)]
pub enum PrismError {
    TooShort,
    BadFormat(String),
    UnsupportedVersion(f64),
    BadDoubleArray,
}

impl fmt::Display for PrismError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => write!(f, "prism file too short"),
            Self::BadFormat(s) => write!(f, "bad prism format: {s}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported prism version {v}"),
            Self::BadDoubleArray => write!(f, "bad double-array image"),
        }
    }
}

impl std::error::Error for PrismError {}

/// 一条拼写描述（对应 `prism::SpellingDescriptor`）。
#[derive(Clone, Debug, PartialEq)]
pub struct SpellingDescriptor {
    pub syllable_id: u32,
    /// 打包后的 `SpellingType`；`is_correction` 是 bit 30。
    pub type_code: i32,
    pub credibility: f64,
    pub tips: String,
}

impl SpellingDescriptor {
    pub fn spelling_type(&self) -> i32 {
        self.type_code & SPELLING_TYPE_MASK
    }

    pub fn is_correction(&self) -> bool {
        self.type_code & TYPE_IS_CORRECTION_MASK != 0
    }
}

/// 一条前缀/扩展匹配：`(matched_length, value)`。
pub type PrismMatch = (usize, i32);

/// 只读 Prism。
pub struct Prism<'a> {
    data: Vec<u8>,
    darts: Darts,
    format: f64,
    spelling_map: Option<usize>,
    alphabet: String,
    dict_file_checksum: u32,
    schema_file_checksum: u32,
    num_syllables: u32,
    num_spellings: u32,
    max_key_length: usize,
    _marker: PhantomData<&'a ()>,
}

impl<'a> Prism<'a> {
    pub fn from_bytes(data: &'a [u8]) -> Result<Self, PrismError> {
        Self::from_owned(data.to_vec())
    }

    pub fn from_owned(data: Vec<u8>) -> Result<Self, PrismError> {
        let bytes = data.as_slice();
        if bytes.len() < METADATA_SIZE_V4 {
            return Err(PrismError::TooShort);
        }
        let format_str =
            read_fixed_str(bytes, FORMAT_OFFSET, FORMAT_LEN).ok_or(PrismError::TooShort)?;
        let Some(version_str) = format_str.strip_prefix(FORMAT_PREFIX) else {
            return Err(PrismError::BadFormat(format_str));
        };
        let format: f64 = version_str
            .parse()
            .map_err(|_| PrismError::BadFormat(format_str.clone()))?;
        if format < 4.0 - f64::EPSILON {
            return Err(PrismError::UnsupportedVersion(format));
        }
        let metadata_size = if format >= 5.0 - f64::EPSILON {
            METADATA_SIZE
        } else {
            METADATA_SIZE_V4
        };
        if bytes.len() < metadata_size {
            return Err(PrismError::TooShort);
        }

        let array_size =
            read_u32(bytes, DOUBLE_ARRAY_SIZE_OFFSET).ok_or(PrismError::TooShort)? as usize;
        let array_offset =
            resolve_offset(bytes, DOUBLE_ARRAY_OFFSET).ok_or(PrismError::TooShort)?;
        let array_bytes = array_size.checked_mul(4).ok_or(PrismError::TooShort)?;
        let array_end = array_offset
            .checked_add(array_bytes)
            .ok_or(PrismError::TooShort)?;
        let image = bytes
            .get(array_offset..array_end)
            .ok_or(PrismError::TooShort)?;
        let darts = Darts::from_bytes(image).map_err(|_| PrismError::BadDoubleArray)?;

        let spelling_map = if format > 1.0 - f64::EPSILON {
            resolve_offset(bytes, SPELLING_MAP_OFFSET)
        } else {
            None
        };
        let alphabet = read_fixed_str(bytes, ALPHABET_OFFSET, ALPHABET_LEN)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_ALPHABET.to_string());
        let dict_file_checksum = read_u32(bytes, DICT_CHECKSUM_OFFSET).unwrap_or(0);
        let schema_file_checksum = read_u32(bytes, SCHEMA_CHECKSUM_OFFSET).unwrap_or(0);
        let num_syllables = read_u32(bytes, NUM_SYLLABLES_OFFSET).unwrap_or(0);
        let num_spellings = read_u32(bytes, NUM_SPELLINGS_OFFSET).unwrap_or(0);
        let max_key_length = if format >= 5.0 - f64::EPSILON {
            read_u32(bytes, MAX_KEY_LENGTH_OFFSET).unwrap_or(0) as usize
        } else {
            0
        };

        Ok(Self {
            data,
            darts,
            format,
            spelling_map,
            alphabet,
            dict_file_checksum,
            schema_file_checksum,
            num_syllables,
            num_spellings,
            max_key_length,
            _marker: PhantomData,
        })
    }

    pub fn has_key(&self, key: &[u8]) -> bool {
        self.darts.exact_match(key).is_some()
    }

    pub fn get_value(&self, key: &[u8]) -> Option<i32> {
        self.darts.exact_match(key)
    }

    pub fn common_prefix_search(&self, key: &[u8]) -> Vec<PrismMatch> {
        self.darts.common_prefix_search(key)
    }

    /// 保持一致：先尝试当前前缀，再按 alphabet BFS 扩展。
    pub fn expand_search(&self, key: &[u8], limit: usize) -> Vec<PrismMatch> {
        let mut result = Vec::new();
        let mut node_pos = 0usize;
        let mut key_pos = 0usize;
        let ret = self.darts.traverse(key, &mut node_pos, &mut key_pos);
        if ret == -2 {
            return result;
        }
        if ret != -1 {
            result.push((key_pos, ret));
            if limit != 0 && result.len() >= limit {
                return result;
            }
        }

        let mut queue = VecDeque::new();
        queue.push_back((node_pos, key_pos));
        while let Some((parent_node, parent_length)) = queue.pop_front() {
            for c in self.alphabet.bytes() {
                let mut next_node = parent_node;
                let mut next_key_pos = 0usize;
                let ret = self.darts.traverse(&[c], &mut next_node, &mut next_key_pos);
                if ret <= -2 {
                    continue;
                }
                let matched_length = parent_length + next_key_pos;
                queue.push_back((next_node, matched_length));
                if ret >= 0 {
                    result.push((matched_length, ret));
                    if limit != 0 && result.len() >= limit {
                        return result;
                    }
                }
            }
        }
        result
    }

    /// 查询某个音节 ID 对应的拼写列表。
    pub fn query_spelling(&self, syllable_id: u32) -> Vec<SpellingDescriptor> {
        let Some(map_offset) = self.spelling_map else {
            return Vec::new();
        };
        let data = self.data.as_slice();
        let Some(count) = read_u32(data, map_offset) else {
            return Vec::new();
        };
        if syllable_id >= count {
            return Vec::new();
        }
        let item_offset = map_offset + 4 + syllable_id as usize * 8;
        let Some(list_size) = read_u32(data, item_offset) else {
            return Vec::new();
        };
        let Some(list_offset) = resolve_offset(data, item_offset + 4) else {
            return Vec::new();
        };

        let mut result = Vec::with_capacity(list_size as usize);
        for i in 0..list_size as usize {
            let desc_offset = list_offset + i * 16;
            let (Some(syllable_id), Some(type_code), Some(credibility)) = (
                read_u32(data, desc_offset),
                read_i32(data, desc_offset + 4),
                read_f32(data, desc_offset + 8),
            ) else {
                break;
            };
            let tips = resolve_offset(data, desc_offset + 12)
                .and_then(|off| read_cstr(data, off))
                .unwrap_or_default();
            result.push(SpellingDescriptor {
                syllable_id,
                type_code,
                credibility: f64::from(credibility),
                tips,
            });
        }
        result
    }

    pub fn format(&self) -> f64 {
        self.format
    }

    pub fn array_size(&self) -> usize {
        self.darts.size()
    }

    pub fn max_key_length(&self) -> usize {
        self.max_key_length
    }

    /// 有效键长上限：旧格式（v4 及更早）没有该字段，按调用方给出的
    /// 输入长度上限处理，避免退回 0 导致音节/纠错搜索被整体禁用。
    pub fn effective_max_key_length(&self, requested: usize) -> usize {
        if self.max_key_length == 0 {
            requested
        } else {
            requested.min(self.max_key_length)
        }
    }

    pub fn trie(&self) -> &Darts {
        &self.darts
    }

    pub fn dict_file_checksum(&self) -> u32 {
        self.dict_file_checksum
    }

    pub fn schema_file_checksum(&self) -> u32 {
        self.schema_file_checksum
    }

    pub fn num_syllables(&self) -> u32 {
        self.num_syllables
    }

    pub fn num_spellings(&self) -> u32 {
        self.num_spellings
    }

    pub fn alphabet(&self) -> &str {
        &self.alphabet
    }

    pub fn darts(&self) -> &Darts {
        &self.darts
    }
}

/// 构建 prism 时的单条拼写描述。
#[derive(Clone, Debug, PartialEq)]
pub struct SpellingSpec {
    pub syllable_id: u32,
    pub type_code: i32,
    pub credibility: f64,
    pub tips: String,
}

/// `Prism::Build`（无 script 的 syllabary keyset 版本，以及带
/// spelling algebra 的 script 版本）。
pub struct PrismBuilder;

impl PrismBuilder {
    /// 返回完整 `.prism.bin` 镜像。
    pub fn build(keys: &[String], dict_file_checksum: u32, schema_file_checksum: u32) -> Vec<u8> {
        Self::build_impl(
            keys,
            None,
            keys.len() as u32,
            dict_file_checksum,
            schema_file_checksum,
        )
    }

    /// 带 spelling algebra 的 prism；`spellings` 的 key 是派生拼写。
    pub fn build_script(
        syllabary: &[String],
        spellings: &BTreeMap<String, Vec<SpellingSpec>>,
        dict_file_checksum: u32,
        schema_file_checksum: u32,
    ) -> Vec<u8> {
        let keys: Vec<String> = spellings.keys().cloned().collect();
        Self::build_impl(
            &keys,
            Some(spellings),
            syllabary.len() as u32,
            dict_file_checksum,
            schema_file_checksum,
        )
    }

    fn build_impl(
        keys: &[String],
        spellings: Option<&BTreeMap<String, Vec<SpellingSpec>>>,
        num_syllables: u32,
        dict_file_checksum: u32,
        schema_file_checksum: u32,
    ) -> Vec<u8> {
        let mut sorted = keys.to_vec();
        sorted.sort();
        sorted.dedup();
        let darts_keys: Vec<(Vec<u8>, i32)> = sorted
            .iter()
            .enumerate()
            .map(|(index, key)| (key.as_bytes().to_vec(), index as i32))
            .collect();
        let image = match crate::darts::DartsBuilder::build(&darts_keys) {
            Ok(image) => image,
            Err(_) => crate::darts::DartsBuilder::build(&[]).expect("darts empty build"),
        };
        let array_size = image.len() / 4;
        let max_key_length = sorted.iter().map(String::len).max().unwrap_or(0);

        let mut data = vec![0u8; METADATA_SIZE];
        data[.."Rime::Prism/5.0".len()].copy_from_slice(b"Rime::Prism/5.0");
        data[DICT_CHECKSUM_OFFSET..DICT_CHECKSUM_OFFSET + 4]
            .copy_from_slice(&dict_file_checksum.to_le_bytes());
        data[SCHEMA_CHECKSUM_OFFSET..SCHEMA_CHECKSUM_OFFSET + 4]
            .copy_from_slice(&schema_file_checksum.to_le_bytes());
        data[NUM_SYLLABLES_OFFSET..NUM_SYLLABLES_OFFSET + 4]
            .copy_from_slice(&num_syllables.to_le_bytes());
        data[NUM_SPELLINGS_OFFSET..NUM_SPELLINGS_OFFSET + 4]
            .copy_from_slice(&(sorted.len() as u32).to_le_bytes());
        data[DOUBLE_ARRAY_SIZE_OFFSET..DOUBLE_ARRAY_SIZE_OFFSET + 4]
            .copy_from_slice(&(array_size as u32).to_le_bytes());
        data[MAX_KEY_LENGTH_OFFSET..MAX_KEY_LENGTH_OFFSET + 4]
            .copy_from_slice(&(max_key_length as u32).to_le_bytes());

        let mut alphabet = std::collections::BTreeSet::new();
        for key in &sorted {
            for byte in key.bytes() {
                alphabet.insert(byte);
            }
        }
        let alphabet: Vec<u8> = alphabet.into_iter().collect();
        let alphabet_len = alphabet.len().min(ALPHABET_LEN - 1);
        data[ALPHABET_OFFSET..ALPHABET_OFFSET + alphabet_len]
            .copy_from_slice(&alphabet[..alphabet_len]);

        while !data.len().is_multiple_of(4) {
            data.push(0);
        }
        let darts_pos = data.len();
        data[DOUBLE_ARRAY_OFFSET..DOUBLE_ARRAY_OFFSET + 4]
            .copy_from_slice(&((darts_pos - DOUBLE_ARRAY_OFFSET) as i32).to_le_bytes());
        data.extend_from_slice(&image);

        if let Some(spellings) = spellings {
            while !data.len().is_multiple_of(8) {
                data.push(0);
            }
            let map_pos = data.len();
            data[SPELLING_MAP_OFFSET..SPELLING_MAP_OFFSET + 4]
                .copy_from_slice(&((map_pos - SPELLING_MAP_OFFSET) as i32).to_le_bytes());
            data.extend_from_slice(&(sorted.len() as u32).to_le_bytes());
            let items_pos = data.len();
            data.resize(items_pos + sorted.len() * 8, 0);
            for (index, key) in sorted.iter().enumerate() {
                let list = spellings.get(key).map(Vec::as_slice).unwrap_or(&[]);
                let item = items_pos + index * 8;
                data[item..item + 4].copy_from_slice(&(list.len() as u32).to_le_bytes());
                if list.is_empty() {
                    continue;
                }
                while !data.len().is_multiple_of(8) {
                    data.push(0);
                }
                let descriptors_pos = data.len();
                data[item + 4..item + 8]
                    .copy_from_slice(&((descriptors_pos - (item + 4)) as i32).to_le_bytes());
                let descriptors_start = data.len();
                data.resize(descriptors_start + list.len() * 16, 0);
                let mut tips_patch: Vec<(usize, String)> = Vec::new();
                for (i, spec) in list.iter().enumerate() {
                    let at = descriptors_start + i * 16;
                    data[at..at + 4].copy_from_slice(&spec.syllable_id.to_le_bytes());
                    data[at + 4..at + 8].copy_from_slice(&spec.type_code.to_le_bytes());
                    data[at + 8..at + 12].copy_from_slice(&(spec.credibility as f32).to_le_bytes());
                    if !spec.tips.is_empty() {
                        tips_patch.push((at + 12, spec.tips.clone()));
                    }
                }
                for (field, tips) in tips_patch {
                    let tips_pos = data.len();
                    data[field..field + 4]
                        .copy_from_slice(&((tips_pos - field) as i32).to_le_bytes());
                    data.extend_from_slice(tips.as_bytes());
                    data.push(0);
                }
            }
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARTS: &[u8] = include_bytes!("../tests/data/darts.bin");

    fn put_u32(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_i32(data: &mut [u8], offset: usize, value: i32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn put_f32(data: &mut [u8], offset: usize, value: f32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }

    /// 按 `Prism::Build` 的布局手工拼一个最小 prism：
    /// spelling map 3 项，descriptor 4 个。
    fn fixture() -> Vec<u8> {
        let mut data = vec![0u8; 1600];
        data[.."Rime::Prism/5.0".len()].copy_from_slice(b"Rime::Prism/5.0");
        put_u32(&mut data, DICT_CHECKSUM_OFFSET, 0x1122_3344);
        put_u32(&mut data, SCHEMA_CHECKSUM_OFFSET, 0x5566_7788);
        put_u32(&mut data, NUM_SYLLABLES_OFFSET, 3);
        put_u32(&mut data, NUM_SPELLINGS_OFFSET, 3);
        put_u32(
            &mut data,
            DOUBLE_ARRAY_SIZE_OFFSET,
            (DARTS.len() / 4) as u32,
        );
        put_i32(
            &mut data,
            DOUBLE_ARRAY_OFFSET,
            320 - DOUBLE_ARRAY_OFFSET as i32,
        );
        data[320..320 + DARTS.len()].copy_from_slice(DARTS);
        data[ALPHABET_OFFSET..ALPHABET_OFFSET + 4].copy_from_slice(b"abc\0");
        put_u32(&mut data, MAX_KEY_LENGTH_OFFSET, 3);

        // spelling map at 1344
        let map = 1344usize;
        put_i32(
            &mut data,
            SPELLING_MAP_OFFSET,
            map as i32 - SPELLING_MAP_OFFSET as i32,
        );
        put_u32(&mut data, map, 3);
        // item 0: 1 descriptor at 1400
        put_u32(&mut data, 1348, 1);
        put_i32(&mut data, 1352, 1400 - 1352);
        // item 1: 2 descriptors at 1416
        put_u32(&mut data, 1356, 2);
        put_i32(&mut data, 1360, 1416 - 1360);
        // item 2: 1 descriptor at 1448
        put_u32(&mut data, 1364, 1);
        put_i32(&mut data, 1368, 1448 - 1368);

        // descriptors
        put_u32(&mut data, 1400, 0);
        put_i32(&mut data, 1404, 0);
        put_f32(&mut data, 1408, 0.0);
        put_i32(&mut data, 1412, 0);

        put_u32(&mut data, 1416, 1);
        put_i32(&mut data, 1420, 2);
        put_f32(&mut data, 1424, -(std::f64::consts::LN_2 as f32));
        put_i32(&mut data, 1428, 1500 - 1428);

        put_u32(&mut data, 1432, 2);
        put_i32(&mut data, 1436, (1i32) | (1 << 30));
        put_f32(&mut data, 1440, -1.0);
        put_i32(&mut data, 1444, 0);

        put_u32(&mut data, 1448, 0);
        put_i32(&mut data, 1452, 0);
        put_f32(&mut data, 1456, 0.0);
        put_i32(&mut data, 1460, 0);

        data[1500..1504].copy_from_slice(b"tip\0");
        data
    }

    #[test]
    fn metadata_and_checksums() {
        let data = fixture();
        let prism = Prism::from_bytes(&data).unwrap();
        assert_eq!(prism.format(), 5.0);
        assert_eq!(prism.dict_file_checksum(), 0x1122_3344);
        assert_eq!(prism.schema_file_checksum(), 0x5566_7788);
        assert_eq!(prism.num_syllables(), 3);
        assert_eq!(prism.num_spellings(), 3);
        assert_eq!(prism.max_key_length(), 3);
        assert_eq!(prism.alphabet(), "abc");
        assert_eq!(prism.array_size(), DARTS.len() / 4);
    }

    #[test]
    fn lookup_and_prefix() {
        let data = fixture();
        let prism = Prism::from_bytes(&data).unwrap();
        assert!(prism.has_key(b"ab"));
        assert_eq!(prism.get_value(b"ab"), Some(2));
        assert!(!prism.has_key(b"abcd"));
        assert_eq!(
            prism.common_prefix_search(b"abc"),
            vec![(1, 1), (2, 2), (3, 3)]
        );
    }

    #[test]
    fn expand_search() {
        let data = fixture();
        let prism = Prism::from_bytes(&data).unwrap();
        let results = prism.expand_search(b"a", 10);
        assert!(results.contains(&(1, 1)));
        assert!(results.contains(&(2, 2)));
        assert!(results.contains(&(3, 3)));
    }

    #[test]
    fn query_spelling() {
        let data = fixture();
        let prism = Prism::from_bytes(&data).unwrap();
        let spellings = prism.query_spelling(1);
        assert_eq!(spellings.len(), 2);
        assert_eq!(spellings[0].syllable_id, 1);
        assert_eq!(spellings[0].spelling_type(), 2);
        assert_eq!(spellings[0].tips, "tip");
        assert!(!spellings[0].is_correction());
        assert_eq!(spellings[1].syllable_id, 2);
        assert!(spellings[1].is_correction());
        assert_eq!(spellings[1].spelling_type(), 1);

        assert!(prism.query_spelling(3).is_empty());
    }

    #[test]
    fn rejects_old_or_bad_versions() {
        let data = fixture();
        assert!(Prism::from_bytes(&data[..100]).is_err());

        let mut v4 = data.clone();
        v4[..32].fill(0);
        v4[.."Rime::Prism/4.0".len()].copy_from_slice(b"Rime::Prism/4.0");
        assert!(Prism::from_bytes(&v4).is_ok());

        let mut old = data.clone();
        old[..32].fill(0);
        old[.."Rime::Prism/3.0".len()].copy_from_slice(b"Rime::Prism/3.0");
        assert!(matches!(
            Prism::from_bytes(&old),
            Err(PrismError::UnsupportedVersion(_))
        ));

        let mut bad = data;
        bad[..32].fill(0);
        bad[.."NotAPrism".len()].copy_from_slice(b"NotAPrism");
        assert!(matches!(
            Prism::from_bytes(&bad),
            Err(PrismError::BadFormat(_))
        ));
    }
}
