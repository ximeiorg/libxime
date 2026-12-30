//! Predict plugin.
//!
//! Reads `Rime::Predict/1.0` mapped files and exposes the prediction
//! candidate list used by the predictor processor.

use std::path::Path;

use storage::darts::{Darts, DartsBuilder};
use storage::mapped_file::MappedFile;
use storage::string_table::{StringTable, StringTableBuilder};
use storage::table::Entry;

const FORMAT_PREFIX: &str = "Rime::Predict/";

#[derive(Clone, Debug, PartialEq)]
pub struct PredictedCandidate {
    pub text: String,
    pub weight: f64,
}

pub struct PredictDb {
    darts: Darts,
    strings: StringTable,
    bytes: Vec<u8>,
}

impl PredictDb {
    pub fn open(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let mapped = MappedFile::open(path)?;
        let bytes = mapped.as_slice().to_vec();
        if bytes.len() < 52 {
            return Err(std::io::Error::other("predict db too small"));
        }
        let format_end = bytes[..32].iter().position(|b| *b == 0).unwrap_or(32);
        let format = String::from_utf8_lossy(&bytes[..format_end]);
        if !format.starts_with(FORMAT_PREFIX) {
            return Err(std::io::Error::other("invalid predict metadata"));
        }
        let key_offset = i32::from_le_bytes(bytes[36..40].try_into().unwrap_or([0; 4]));
        let key_size = u32::from_le_bytes(bytes[40..44].try_into().unwrap_or([0; 4])) as usize;
        let value_offset = i32::from_le_bytes(bytes[44..48].try_into().unwrap_or([0; 4]));
        let value_size = u32::from_le_bytes(bytes[48..52].try_into().unwrap_or([0; 4])) as usize;
        let key_start = offset_base(36, key_offset)?;
        let key_end = key_start
            .checked_add(key_size * 4)
            .ok_or_else(|| std::io::Error::other("bad key trie size"))?;
        let value_start = offset_base(44, value_offset)?;
        let value_end = value_start
            .checked_add(value_size)
            .ok_or_else(|| std::io::Error::other("bad value trie size"))?;
        let darts = Darts::from_bytes(
            bytes
                .get(key_start..key_end)
                .ok_or_else(|| std::io::Error::other("key trie out of range"))?,
        )
        .map_err(|error| std::io::Error::other(error.to_string()))?;
        let strings = StringTable::from_image(
            bytes
                .get(value_start..value_end)
                .ok_or_else(|| std::io::Error::other("value trie out of range"))?,
        )
        .map_err(|error| std::io::Error::other(error.to_string()))?;
        Ok(Self {
            darts,
            strings,
            bytes,
        })
    }

    pub fn lookup(&self, query: &str) -> Vec<PredictedCandidate> {
        let Some(offset) = self.darts.exact_match(query.as_bytes()) else {
            return Vec::new();
        };
        if offset < 0 {
            return Vec::new();
        }
        let offset = offset as usize;
        let Some(size_bytes) = self.bytes.get(offset..offset + 4) else {
            return Vec::new();
        };
        let Ok(size_bytes) = <[u8; 4]>::try_from(size_bytes) else {
            return Vec::new();
        };
        let size = u32::from_le_bytes(size_bytes) as usize;
        let entries_start = offset + 4;
        let entries_end = entries_start.saturating_add(size * std::mem::size_of::<Entry>());
        let Some(entries) = self.bytes.get(entries_start..entries_end) else {
            return Vec::new();
        };
        entries
            .as_chunks::<{ std::mem::size_of::<Entry>() }>()
            .0
            .iter()
            .filter_map(|chunk| {
                let text_id = u32::from_le_bytes(chunk[0..4].try_into().ok()?);
                let weight = f32::from_le_bytes(chunk[4..8].try_into().ok()?) as f64;
                let text = self.strings.get_string(text_id).ok()?;
                Some(PredictedCandidate { text, weight })
            })
            .collect()
    }
}

fn offset_base(base: usize, offset: i32) -> std::io::Result<usize> {
    if offset <= 0 {
        return Err(std::io::Error::other("missing mapped array"));
    }
    base.checked_add(offset as usize)
        .ok_or_else(|| std::io::Error::other("bad mapped offset"))
}

pub struct PredictEngine {
    db: PredictDb,
    max_iterations: i32,
    max_candidates: i32,
    query: String,
    candidates: Vec<PredictedCandidate>,
}

impl PredictEngine {
    pub fn new(db: PredictDb, max_iterations: i32, max_candidates: i32) -> Self {
        Self {
            db,
            max_iterations,
            max_candidates,
            query: String::new(),
            candidates: Vec::new(),
        }
    }

    pub fn from_path(
        path: impl AsRef<Path>,
        max_iterations: i32,
        max_candidates: i32,
    ) -> std::io::Result<Self> {
        Ok(Self::new(
            PredictDb::open(path)?,
            max_iterations,
            max_candidates,
        ))
    }

    pub fn max_iterations(&self) -> i32 {
        self.max_iterations
    }

    pub fn max_candidates(&self) -> i32 {
        self.max_candidates
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn predict(&mut self, context_query: &str) -> bool {
        let mut candidates = self.db.lookup(context_query);
        if candidates.is_empty() {
            self.clear();
            return false;
        }
        if self.max_candidates > 0 {
            candidates.truncate(self.max_candidates as usize);
        }
        self.query = context_query.to_string();
        self.candidates = candidates;
        true
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.candidates.clear();
    }

    pub fn candidates(&self) -> &[PredictedCandidate] {
        &self.candidates
    }

    pub fn translate(&self) -> Vec<PredictedCandidate> {
        self.candidates.clone()
    }
}

/// 构建 `Rime::Predict/1.0` 镜像。
pub struct PredictBuilder;

impl PredictBuilder {
    pub fn build(data: &std::collections::BTreeMap<String, Vec<PredictedCandidate>>) -> Vec<u8> {
        let mut string_table = StringTableBuilder::new();
        let mut keys: Vec<String> = Vec::new();
        let mut groups: Vec<Vec<(String, f32)>> = Vec::new();
        for (key, candidates) in data {
            if candidates.is_empty() {
                continue;
            }
            keys.push(key.clone());
            let mut group = Vec::with_capacity(candidates.len());
            for candidate in candidates {
                string_table.add(&candidate.text, candidate.weight);
                group.push((candidate.text.clone(), candidate.weight as f32));
            }
            groups.push(group);
        }
        let ids = string_table.build();
        let value_image = string_table.dump();

        let mut id_index = 0usize;
        let mut groups_with_ids: Vec<Vec<(u32, f32)>> = Vec::with_capacity(groups.len());
        for group in &groups {
            let mut item = Vec::with_capacity(group.len());
            for (_, weight) in group {
                item.push((ids[id_index], *weight));
                id_index += 1;
            }
            groups_with_ids.push(item);
        }

        // 先占位构建 trie，用其大小计算候选数组的绝对偏移；再用真实偏移重建。
        let placeholder: Vec<(Vec<u8>, i32)> = keys
            .iter()
            .map(|key| (key.as_bytes().to_vec(), 0))
            .collect();
        let placeholder_image = DartsBuilder::build(&placeholder).unwrap_or_default();
        let key_start = align8(52);
        let value_start = align8(key_start + placeholder_image.len());
        let mut cursor = align8(value_start + value_image.len());
        let mut offsets = Vec::with_capacity(groups.len());
        for group in &groups_with_ids {
            // 写入时每组前会 align8；偏移必须包含同样的填充。
            cursor = align8(cursor);
            offsets.push(cursor as i32);
            cursor += 4 + group.len() * 8;
        }

        let entries: Vec<(Vec<u8>, i32)> = keys
            .iter()
            .zip(offsets.iter())
            .map(|(key, offset)| (key.as_bytes().to_vec(), *offset))
            .collect();
        let key_image = DartsBuilder::build(&entries).unwrap_or_default();

        let mut data = vec![0u8; 52];
        data[.."Rime::Predict/1.0".len()].copy_from_slice(b"Rime::Predict/1.0");
        // OffsetPtr 相对字段自身。
        data[36..40].copy_from_slice(&((key_start - 36) as i32).to_le_bytes());
        data[40..44].copy_from_slice(&((key_image.len() / 4) as u32).to_le_bytes());
        data[44..48].copy_from_slice(&((value_start - 44) as i32).to_le_bytes());
        data[48..52].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
        data.resize(key_start, 0);
        data.extend_from_slice(&key_image);
        data.resize(value_start, 0);
        data.extend_from_slice(&value_image);
        for group in &groups_with_ids {
            data.resize(align8(data.len()), 0);
            data.extend_from_slice(&(group.len() as u32).to_le_bytes());
            for (text_id, weight) in group {
                data.extend_from_slice(&text_id.to_le_bytes());
                data.extend_from_slice(&weight.to_le_bytes());
            }
        }
        data
    }

    pub fn save(
        path: impl AsRef<std::path::Path>,
        data: &std::collections::BTreeMap<String, Vec<PredictedCandidate>>,
    ) -> std::io::Result<()> {
        std::fs::write(path, Self::build(data))
    }
}

fn align8(value: usize) -> usize {
    (value + 7) & !7
}
