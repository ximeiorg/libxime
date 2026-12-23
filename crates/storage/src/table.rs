//! `Rime::Table/4.0` 只读实现。
//!
//! 覆盖：Metadata、Syllabary、HeadIndex/TrunkIndex/TailIndex、
//! `QueryWords` / `QueryPhrases` / `TableAccessor`。
//! `Build`/`Save` 与 `Query(SyllableGraph)` 留待后续。

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::Arc;

use engine::{SpellingType, SyllableGraph, SyllableId};

use crate::offset::{read_f32, read_i32, read_u32, resolve_offset};
use crate::string_table::{StringTable, StringTableError};

const FORMAT_PREFIX: &[u8] = b"Rime::Table/";
const METADATA_SIZE: usize = 68;
const LOWEST_COMPATIBLE: f64 = 4.0;

#[derive(Debug)]
pub enum TableError {
    Io(std::io::Error),
    InvalidFormat(String),
    Truncated,
    StringTable(StringTableError),
}

impl std::fmt::Display for TableError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(error) => write!(f, "table I/O error: {error}"),
            Self::InvalidFormat(message) => write!(f, "invalid table: {message}"),
            Self::Truncated => write!(f, "truncated table"),
            Self::StringTable(error) => write!(f, "string table error: {error}"),
        }
    }
}

impl std::error::Error for TableError {}

impl From<std::io::Error> for TableError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<StringTableError> for TableError {
    fn from(error: StringTableError) -> Self {
        Self::StringTable(error)
    }
}

/// `Query` 的结果：end_pos -> accessors。
pub type TableQueryResult = BTreeMap<i32, Vec<TableAccessor>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub text: u32,
    pub weight: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LongEntry {
    pub extra_code: Vec<i32>,
    pub entry: Entry,
}

#[derive(Debug)]
struct TrunkNode {
    key: i32,
    entries: Arc<[Entry]>,
    next: Option<IndexNode>,
}

#[derive(Debug)]
enum IndexNode {
    Trunk(Vec<TrunkNode>),
    Tail(Arc<[LongEntry]>),
}

#[derive(Debug)]
struct HeadNode {
    entries: Arc<[Entry]>,
    next: Option<IndexNode>,
}

/// 查询结果迭代器；对应 `TableAccessor`。
#[derive(Clone, Debug, Default)]
pub struct TableAccessor {
    index_code: Vec<i32>,
    entries: Arc<[Entry]>,
    long_entries: Arc<[LongEntry]>,
    cursor: usize,
    credibility: f64,
    quality_len: f64,
}

impl TableAccessor {
    fn from_entries(
        index_code: Vec<i32>,
        entries: Arc<[Entry]>,
        credibility: f64,
        quality_len: f64,
    ) -> Self {
        Self {
            index_code,
            entries,
            long_entries: Arc::from([]),
            cursor: 0,
            credibility,
            quality_len,
        }
    }

    fn from_long_entries(
        index_code: Vec<i32>,
        entries: Arc<[LongEntry]>,
        credibility: f64,
        quality_len: f64,
    ) -> Self {
        Self {
            index_code,
            entries: Arc::from([]),
            long_entries: entries,
            cursor: 0,
            credibility,
            quality_len,
        }
    }

    pub fn exhausted(&self) -> bool {
        if self.entries.is_empty() && self.long_entries.is_empty() {
            true
        } else {
            self.cursor >= self.entries.len().max(self.long_entries.len())
        }
    }

    pub fn remaining(&self) -> usize {
        if self.entries.is_empty() && self.long_entries.is_empty() {
            0
        } else {
            self.entries.len().max(self.long_entries.len()) - self.cursor
        }
    }

    pub fn entry(&self) -> Option<&Entry> {
        if self.exhausted() {
            return None;
        }
        if !self.entries.is_empty() {
            self.entries.get(self.cursor)
        } else {
            self.long_entries.get(self.cursor).map(|long| &long.entry)
        }
    }

    pub fn extra_code(&self) -> Option<&[i32]> {
        if self.long_entries.is_empty() || self.cursor >= self.long_entries.len() {
            return None;
        }
        Some(&self.long_entries[self.cursor].extra_code)
    }

    pub fn index_code(&self) -> &[i32] {
        &self.index_code
    }

    pub fn code(&self) -> Vec<i32> {
        let mut code = self.index_code.clone();
        if let Some(extra) = self.extra_code() {
            code.extend_from_slice(extra);
        }
        code
    }

    pub fn credibility(&self) -> f64 {
        self.credibility
    }

    pub fn quality_len(&self) -> f64 {
        self.quality_len
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> bool {
        if self.exhausted() {
            return false;
        }
        self.cursor += 1;
        !self.exhausted()
    }
}

/// 构建输入：单音节词条。
#[derive(Clone, Debug, PartialEq)]
pub struct ShortEntry {
    pub text: String,
    pub code: Vec<i32>,
    pub weight: f64,
}

/// 构建输入：某一层的词条页。
#[derive(Clone, Debug, Default)]
pub struct VocabularyPage {
    pub entries: Vec<ShortEntry>,
    pub next_level: Option<Vocabulary>,
}

/// 构建输入：音节 id -> 页。
#[derive(Clone, Debug, Default)]
pub struct Vocabulary {
    pub pages: BTreeMap<i32, VocabularyPage>,
}

/// Compact 词条列表（。
#[derive(Clone, Debug, Default)]
pub struct CompactEntry {
    pub text_offset: usize,
    pub text_len: usize,
    pub syllable_id: i32,
    pub weight: f64,
}

#[derive(Clone, Debug, Default)]
pub struct CompactDictEntryList {
    pub text: String,
    pub entries: Vec<CompactEntry>,
    /// `syllable_id` 分页边界，长度为 `num_syllables + 1`。
    pub page_offsets: Vec<u32>,
}

/// 只读 Table。
pub struct Table {
    bytes: Vec<u8>,
    syllabary: Vec<u32>,
    head: Vec<HeadNode>,
    string_table: StringTable,
    num_syllables: u32,
    num_entries: u32,
    dict_file_checksum: u32,
}

impl Table {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, TableError> {
        Self::from_bytes(std::fs::read(path)?)
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, TableError> {
        if bytes.len() < METADATA_SIZE {
            return Err(TableError::Truncated);
        }
        let format = std::str::from_utf8(&bytes[..32])
            .unwrap_or("")
            .trim_end_matches('\0')
            .to_string();
        if !bytes.starts_with(FORMAT_PREFIX) {
            return Err(TableError::InvalidFormat(format));
        }
        let version: f64 = format[FORMAT_PREFIX.len()..].trim().parse().unwrap_or(0.0);
        if version < LOWEST_COMPATIBLE {
            return Err(TableError::InvalidFormat(format));
        }
        let dict_file_checksum = read_u32(&bytes, 32).ok_or(TableError::Truncated)?;
        let num_syllables = read_u32(&bytes, 36).ok_or(TableError::Truncated)?;
        let num_entries = read_u32(&bytes, 40).ok_or(TableError::Truncated)?;
        let syllabary_offset = resolve_offset(&bytes, 44).ok_or(TableError::Truncated)?;
        let index_offset = resolve_offset(&bytes, 48).ok_or(TableError::Truncated)?;
        let string_table_offset = resolve_offset(&bytes, 60).ok_or(TableError::Truncated)?;
        let string_table_size = read_u32(&bytes, 64).ok_or(TableError::Truncated)? as usize;

        let syllabary = parse_syllabary(&bytes, syllabary_offset)?;
        let head = parse_head(&bytes, index_offset)?;
        let image = bytes
            .get(string_table_offset..string_table_offset + string_table_size)
            .ok_or(TableError::Truncated)?;
        let string_table = StringTable::from_image(image)?;
        Ok(Self {
            bytes,
            syllabary,
            head,
            string_table,
            num_syllables,
            num_entries,
            dict_file_checksum,
        })
    }

    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// 从音节表 + 分层 Vocabulary 构建 Table（语义等价的 `Table::Build`）。
    pub fn build(
        syllabary: &[String],
        vocabulary: &Vocabulary,
        num_entries: u32,
        dict_file_checksum: u32,
    ) -> Result<Self, TableError> {
        let mut texts: Vec<String> = syllabary.to_vec();
        collect_texts(vocabulary, &mut texts);
        let mut unique = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for text in texts {
            if seen.insert(text.clone()) {
                unique.push(text);
            }
        }
        let mut string_builder = crate::string_table::StringTableBuilder::new();
        for text in &unique {
            string_builder.add(text, 1.0);
        }
        let ids: Vec<u32> = string_builder.build();
        let id_map: BTreeMap<String, u32> = unique.into_iter().zip(ids).collect();

        let mut blob = BuildBlob::new();
        blob.data[..FORMAT_PREFIX.len() + 3].copy_from_slice(b"Rime::Table/4.0");
        blob.patch_u32(32, dict_file_checksum);
        blob.patch_u32(36, syllabary.len() as u32);
        blob.patch_u32(40, num_entries);

        let syllabary_pos = blob.pos();
        blob.patch_rel(44, syllabary_pos);
        blob.put_u32(syllabary.len() as u32);
        for syllable in syllabary {
            blob.put_u32(*id_map.get(syllable).ok_or(TableError::Truncated)?);
        }

        let head_pos = blob.pos();
        blob.patch_rel(48, head_pos);
        blob.put_u32(syllabary.len() as u32);
        let head_nodes = blob.pos();
        blob.data.resize(head_nodes + syllabary.len() * 12, 0);

        for syllable_id in 0..syllabary.len() as i32 {
            let node = head_nodes + syllable_id as usize * 12;
            if let Some(page) = vocabulary.pages.get(&syllable_id) {
                write_list(&mut blob, node, &page.entries, &id_map)?;
                if let Some(next) = &page.next_level {
                    let child = build_trunk(&mut blob, next, 1, &id_map)?;
                    blob.patch_rel(node + 8, child);
                }
            } else {
                blob.patch_u32(node, 0);
                blob.patch_i32(node + 4, 0);
            }
        }

        blob.align(8);
        let image = string_builder.dump();
        let image_pos = blob.pos();
        blob.patch_rel(60, image_pos);
        blob.patch_u32(64, image.len() as u32);
        blob.data.extend_from_slice(&image);

        Self::from_bytes(blob.data)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), TableError> {
        std::fs::write(path, &self.bytes).map_err(TableError::Io)
    }

    pub fn dict_file_checksum(&self) -> u32 {
        self.dict_file_checksum
    }

    pub fn num_syllables(&self) -> u32 {
        self.num_syllables
    }

    pub fn num_entries(&self) -> u32 {
        self.num_entries
    }

    pub fn syllabary(&self) -> &[u32] {
        &self.syllabary
    }

    pub fn get_syllable_by_id(&self, syllable_id: i32) -> String {
        if syllable_id < 0 || syllable_id as usize >= self.syllabary.len() {
            return String::new();
        }
        self.string_table
            .get_string(self.syllabary[syllable_id as usize])
            .unwrap_or_default()
    }

    pub fn get_entry_text(&self, entry: &Entry) -> String {
        self.string_table.get_string(entry.text).unwrap_or_default()
    }

    pub fn query_words(&self, syllable_id: i32) -> TableAccessor {
        let query = TableQuery::new(self);
        query.access(syllable_id, 0.0, 0.0)
    }

    pub fn query_phrases(&self, code: &[i32]) -> TableAccessor {
        if code.is_empty() {
            return TableAccessor::default();
        }
        let mut query = TableQuery::new(self);
        for i in 0..3 {
            if code.len() == i + 1 {
                return query.access(code[i], 0.0, 0.0);
            }
            if !query.advance(code[i], 0.0, 0.0, 0) {
                return TableAccessor::default();
            }
        }
        query.access(-1, 0.0, 0.0)
    }

    /// 从 `start_pos` 查询音节图，返回 `end_pos -> accessors`。
    pub fn query(&self, graph: &SyllableGraph, start_pos: usize) -> Option<TableQueryResult> {
        self.query_with_min_end_pos(graph, start_pos, 0)
    }

    /// 同 [`Table::query`]，只收集终点不小于 `min_end_pos` 的桶（0 为不限）。
    pub fn query_with_min_end_pos(
        &self,
        graph: &SyllableGraph,
        start_pos: usize,
        min_end_pos: usize,
    ) -> Option<TableQueryResult> {
        let mut per_start: BTreeMap<i32, TableQueryResult> = BTreeMap::new();
        if !self.query_multi(graph, &[start_pos], &mut per_start, min_end_pos, 0) {
            return None;
        }
        per_start.remove(&(start_pos as i32))
    }

    /// 多起点 BFS 查询；结果按 start 分组。
    pub fn query_multi(
        &self,
        graph: &SyllableGraph,
        start_positions: &[usize],
        result: &mut BTreeMap<i32, TableQueryResult>,
        min_end_pos: usize,
        min_start_pos: usize,
    ) -> bool {
        const MAX_INDEX_CODE_LEN: usize = 3;
        let mut queue: VecDeque<(usize, usize, TableQuery<'_>)> = VecDeque::new();
        for &start_pos in start_positions {
            if start_pos >= graph.interpreted_length {
                continue;
            }
            if min_start_pos != 0 && start_pos < min_start_pos {
                continue;
            }
            queue.push_back((start_pos, start_pos, TableQuery::new(self)));
        }
        if queue.is_empty() {
            return false;
        }
        while let Some((origin, current_pos, mut query)) = queue.pop_front() {
            let Some(index) = graph.indices.get(&current_pos) else {
                continue;
            };
            let collect_here = min_end_pos == 0 || current_pos >= min_end_pos;
            if query.level() == MAX_INDEX_CODE_LEN {
                if collect_here {
                    let accessor = query.access(-1, 0.0, 0.0);
                    if !accessor.exhausted() {
                        result
                            .entry(origin as i32)
                            .or_default()
                            .entry(current_pos as i32)
                            .or_default()
                            .push(accessor);
                    }
                }
                continue;
            }
            for (syll_id, spellings) in index {
                for props in spellings {
                    let end_pos = props.end_pos;
                    let next_credibility = props.credibility;
                    let is_normal = props.spelling_type == SpellingType::NormalSpelling;
                    let delta_quality_len = if is_normal {
                        end_pos.saturating_sub(current_pos) as f64
                    } else {
                        0.0
                    };
                    if min_end_pos == 0 || end_pos >= min_end_pos {
                        let accessor = query.access(*syll_id, next_credibility, delta_quality_len);
                        if !accessor.exhausted() {
                            result
                                .entry(origin as i32)
                                .or_default()
                                .entry(end_pos as i32)
                                .or_default()
                                .push(accessor);
                        }
                    }
                    if end_pos < graph.interpreted_length
                        && (min_start_pos == 0 || end_pos >= min_start_pos)
                        && query.advance(*syll_id, next_credibility, delta_quality_len, current_pos)
                    {
                        queue.push_back((origin, end_pos, query.clone()));
                        query.backdate();
                    }
                }
            }
        }
        !result.is_empty()
    }
}

/// 可重试的 Table 构建器，模拟 `Table` 的 Build 状态。
pub struct TableBuilder {
    syllabary: Vec<String>,
    num_entries: u32,
    dict_file_checksum: u32,
    active: bool,
    table: Option<Table>,
}

impl TableBuilder {
    pub fn new(syllabary: &[String], num_entries: u32, dict_file_checksum: u32) -> Self {
        Self {
            syllabary: syllabary.to_vec(),
            num_entries,
            dict_file_checksum,
            active: true,
            table: None,
        }
    }

    pub fn build(&mut self, vocabulary: &Vocabulary) -> Result<(), TableError> {
        match Table::build(
            &self.syllabary,
            vocabulary,
            self.num_entries,
            self.dict_file_checksum,
        ) {
            Ok(table) => {
                self.table = Some(table);
                self.active = false;
                Ok(())
            }
            Err(error) => {
                self.active = true;
                Err(error)
            }
        }
    }

    pub fn build_compact(&mut self, entries: &CompactDictEntryList) -> Result<(), TableError> {
        let vocabulary = compact_to_vocabulary(&self.syllabary, entries)?;
        self.build(&vocabulary)
    }

    pub fn has_builder(&self) -> bool {
        self.active
    }

    pub fn table(&self) -> Option<&Table> {
        self.table.as_ref()
    }

    pub fn take_table(&mut self) -> Option<Table> {
        self.table.take()
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), TableError> {
        let table = self.table.as_ref().ok_or(TableError::Truncated)?;
        table.save(path)
    }
}

fn compact_to_vocabulary(
    syllabary: &[String],
    entries: &CompactDictEntryList,
) -> Result<Vocabulary, TableError> {
    if entries.page_offsets.len() != syllabary.len() + 1 {
        return Err(TableError::InvalidFormat(
            "compact page_offsets size mismatch".to_string(),
        ));
    }
    let mut vocabulary = Vocabulary::default();
    for syllable_id in 0..syllabary.len() {
        let begin = entries.page_offsets[syllable_id] as usize;
        let end = entries.page_offsets[syllable_id + 1] as usize;
        if begin > end || end > entries.entries.len() {
            return Err(TableError::Truncated);
        }
        let mut page = VocabularyPage::default();
        for entry in &entries.entries[begin..end] {
            let text = entries
                .text
                .get(entry.text_offset..entry.text_offset + entry.text_len)
                .ok_or(TableError::Truncated)?
                .to_string();
            page.entries.push(ShortEntry {
                text,
                code: vec![syllable_id as i32],
                weight: entry.weight,
            });
        }
        if !page.entries.is_empty() {
            vocabulary.pages.insert(syllable_id as i32, page);
        }
    }
    Ok(vocabulary)
}

fn collect_texts(vocabulary: &Vocabulary, texts: &mut Vec<String>) {
    for page in vocabulary.pages.values() {
        for entry in &page.entries {
            texts.push(entry.text.clone());
        }
        if let Some(next) = &page.next_level {
            collect_texts(next, texts);
        }
    }
}

struct BuildBlob {
    data: Vec<u8>,
}

impl BuildBlob {
    fn new() -> Self {
        Self {
            data: vec![0u8; METADATA_SIZE],
        }
    }

    fn pos(&self) -> usize {
        self.data.len()
    }

    fn put_u32(&mut self, value: u32) {
        self.data.extend_from_slice(&value.to_le_bytes());
    }

    fn put_i32(&mut self, value: i32) {
        self.data.extend_from_slice(&value.to_le_bytes());
    }

    fn put_f32(&mut self, value: f32) {
        self.data.extend_from_slice(&value.to_le_bytes());
    }

    fn patch_u32(&mut self, pos: usize, value: u32) {
        self.data[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn patch_i32(&mut self, pos: usize, value: i32) {
        self.data[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn patch_rel(&mut self, field: usize, target: usize) {
        let rel = target as i64 - field as i64;
        self.patch_i32(field, rel as i32);
    }

    fn align(&mut self, alignment: usize) {
        while !self.data.len().is_multiple_of(alignment) {
            self.data.push(0);
        }
    }
}

fn write_entries(
    blob: &mut BuildBlob,
    entries: &[ShortEntry],
    id_map: &BTreeMap<String, u32>,
) -> Result<usize, TableError> {
    if entries.is_empty() {
        return Ok(0);
    }
    let start = blob.pos();
    for entry in entries {
        blob.put_u32(*id_map.get(&entry.text).ok_or(TableError::Truncated)?);
        blob.put_f32(entry.weight as f32);
    }
    Ok(start)
}

fn write_list(
    blob: &mut BuildBlob,
    field: usize,
    entries: &[ShortEntry],
    id_map: &BTreeMap<String, u32>,
) -> Result<(), TableError> {
    blob.patch_u32(field, entries.len() as u32);
    if entries.is_empty() {
        blob.patch_i32(field + 4, 0);
        return Ok(());
    }
    let start = write_entries(blob, entries, id_map)?;
    blob.patch_rel(field + 4, start);
    Ok(())
}

fn build_trunk(
    blob: &mut BuildBlob,
    vocabulary: &Vocabulary,
    depth: usize,
    id_map: &BTreeMap<String, u32>,
) -> Result<usize, TableError> {
    if depth >= 3 {
        return build_tail(blob, vocabulary, id_map);
    }
    let array = blob.pos();
    blob.put_u32(vocabulary.pages.len() as u32);
    let nodes = blob.pos();
    blob.data.resize(nodes + vocabulary.pages.len() * 16, 0);
    for (index, (key, page)) in vocabulary.pages.iter().enumerate() {
        let node = nodes + index * 16;
        blob.patch_i32(node, *key);
        write_list(blob, node + 4, &page.entries, id_map)?;
        if blob.data.len() < node + 16 {
            blob.data.resize(node + 16, 0);
        }
        if let Some(next) = &page.next_level {
            let child = build_trunk(blob, next, depth + 1, id_map)?;
            blob.patch_rel(node + 12, child);
        }
    }
    Ok(array)
}

fn build_tail(
    blob: &mut BuildBlob,
    vocabulary: &Vocabulary,
    id_map: &BTreeMap<String, u32>,
) -> Result<usize, TableError> {
    let page = vocabulary
        .pages
        .get(&-1)
        .ok_or_else(|| TableError::InvalidFormat("missing tail page -1".to_string()))?;
    let array = blob.pos();
    blob.put_u32(page.entries.len() as u32);
    let entries_pos = blob.pos();
    blob.data.resize(entries_pos + page.entries.len() * 16, 0);
    for (index, entry) in page.entries.iter().enumerate() {
        let pos = entries_pos + index * 16;
        let extra = &entry.code[3.min(entry.code.len())..];
        blob.patch_u32(pos, extra.len() as u32);
        if extra.is_empty() {
            blob.patch_i32(pos + 4, 0);
        } else {
            let code_pos = blob.pos();
            for syllable in extra {
                blob.put_i32(*syllable);
            }
            blob.patch_rel(pos + 4, code_pos);
        }
        blob.patch_u32(
            pos + 8,
            *id_map.get(&entry.text).ok_or(TableError::Truncated)?,
        );
        blob.data[pos + 12..pos + 16].copy_from_slice(&(entry.weight as f32).to_le_bytes());
    }
    Ok(array)
}

fn parse_syllabary(data: &[u8], offset: usize) -> Result<Vec<u32>, TableError> {
    let size = read_u32(data, offset).ok_or(TableError::Truncated)? as usize;
    let mut result = Vec::with_capacity(size);
    for i in 0..size {
        let id = read_u32(data, offset + 4 + i * 4).ok_or(TableError::Truncated)?;
        result.push(id);
    }
    Ok(result)
}

fn parse_entries(data: &[u8], list_offset: usize) -> Result<Arc<[Entry]>, TableError> {
    let size = read_u32(data, list_offset).ok_or(TableError::Truncated)? as usize;
    let at = resolve_offset(data, list_offset + 4);
    let mut result = Vec::with_capacity(size);
    if size == 0 {
        return Ok(Arc::from(result));
    }
    let at = at.ok_or(TableError::Truncated)?;
    for i in 0..size {
        let pos = at + i * 8;
        let text = read_u32(data, pos).ok_or(TableError::Truncated)?;
        let weight = read_f32(data, pos + 4).ok_or(TableError::Truncated)?;
        result.push(Entry { text, weight });
    }
    Ok(Arc::from(result))
}

fn parse_code(data: &[u8], list_offset: usize) -> Result<Vec<i32>, TableError> {
    let size = read_u32(data, list_offset).ok_or(TableError::Truncated)? as usize;
    let at = resolve_offset(data, list_offset + 4);
    let mut result = Vec::with_capacity(size);
    if size == 0 {
        return Ok(result);
    }
    let at = at.ok_or(TableError::Truncated)?;
    for i in 0..size {
        result.push(read_i32(data, at + i * 4).ok_or(TableError::Truncated)?);
    }
    Ok(result)
}

fn parse_head(data: &[u8], offset: usize) -> Result<Vec<HeadNode>, TableError> {
    let size = read_u32(data, offset).ok_or(TableError::Truncated)? as usize;
    let mut result = Vec::with_capacity(size);
    for i in 0..size {
        let pos = offset + 4 + i * 12;
        let entries = parse_entries(data, pos)?;
        let next = match resolve_offset(data, pos + 8) {
            Some(next) => Some(parse_index(data, next, 1)?),
            None => None,
        };
        result.push(HeadNode { entries, next });
    }
    Ok(result)
}

fn parse_index(data: &[u8], offset: usize, depth: usize) -> Result<IndexNode, TableError> {
    if depth >= 3 {
        let size = read_u32(data, offset).ok_or(TableError::Truncated)? as usize;
        let mut entries = Vec::with_capacity(size);
        for i in 0..size {
            let pos = offset + 4 + i * 16;
            let extra_code = parse_code(data, pos)?;
            let text = read_u32(data, pos + 8).ok_or(TableError::Truncated)?;
            let weight = read_f32(data, pos + 12).ok_or(TableError::Truncated)?;
            entries.push(LongEntry {
                extra_code,
                entry: Entry { text, weight },
            });
        }
        return Ok(IndexNode::Tail(Arc::from(entries)));
    }
    let size = read_u32(data, offset).ok_or(TableError::Truncated)? as usize;
    let mut nodes = Vec::with_capacity(size);
    for i in 0..size {
        let pos = offset + 4 + i * 16;
        let key = read_i32(data, pos).ok_or(TableError::Truncated)?;
        let entries = parse_entries(data, pos + 4)?;
        let next = match resolve_offset(data, pos + 12) {
            Some(next) => Some(parse_index(data, next, depth + 1)?),
            None => None,
        };
        nodes.push(TrunkNode { key, entries, next });
    }
    Ok(IndexNode::Trunk(nodes))
}

#[derive(Clone)]
struct TableQuery<'a> {
    table: &'a Table,
    level: usize,
    index_code: Vec<i32>,
    credibility: f64,
    quality_len: f64,
    current: Option<&'a IndexNode>,
    parents: Vec<Option<&'a IndexNode>>,
    last_positions: Vec<usize>,
    credibility_history: Vec<f64>,
    quality_history: Vec<f64>,
}

impl<'a> TableQuery<'a> {
    fn new(table: &'a Table) -> Self {
        Self {
            table,
            level: 0,
            index_code: Vec::new(),
            credibility: 0.0,
            quality_len: 0.0,
            current: None,
            parents: Vec::new(),
            last_positions: Vec::new(),
            credibility_history: Vec::new(),
            quality_history: Vec::new(),
        }
    }

    fn level(&self) -> usize {
        self.level
    }

    #[allow(dead_code)]
    fn last_pos(&self) -> usize {
        self.last_positions.last().copied().unwrap_or(0)
    }

    fn access(&self, syllable_id: i32, credibility: f64, quality_len: f64) -> TableAccessor {
        let credibility = self.credibility + credibility;
        let quality_len = self.quality_len + quality_len;
        let mut code = self.index_code.clone();
        if self.level == 0 {
            if syllable_id < 0 || syllable_id as usize >= self.table.head.len() {
                return TableAccessor::default();
            }
            code.push(syllable_id);
            return TableAccessor::from_entries(
                code,
                Arc::clone(&self.table.head[syllable_id as usize].entries),
                credibility,
                quality_len,
            );
        }
        if self.level == 3 {
            if let Some(IndexNode::Tail(entries)) = self.current {
                return TableAccessor::from_long_entries(
                    code,
                    Arc::clone(entries),
                    credibility,
                    quality_len,
                );
            }
            return TableAccessor::default();
        }
        let Some(IndexNode::Trunk(nodes)) = self.current else {
            return TableAccessor::default();
        };
        let Some(node) = nodes.iter().find(|node| node.key == syllable_id) else {
            return TableAccessor::default();
        };
        code.push(syllable_id);
        TableAccessor::from_entries(code, Arc::clone(&node.entries), credibility, quality_len)
    }

    fn advance(
        &mut self,
        syllable_id: SyllableId,
        credibility: f64,
        quality_len: f64,
        last_pos: usize,
    ) -> bool {
        let next = if self.level == 0 {
            if syllable_id < 0 || syllable_id as usize >= self.table.head.len() {
                return false;
            }
            self.table.head[syllable_id as usize].next.as_ref()
        } else if self.level == 1 || self.level == 2 {
            let Some(IndexNode::Trunk(nodes)) = self.current else {
                return false;
            };
            nodes
                .iter()
                .find(|node| node.key == syllable_id)
                .and_then(|node| node.next.as_ref())
        } else {
            return false;
        };
        let Some(next) = next else {
            return false;
        };
        self.parents.push(self.current);
        self.credibility_history.push(self.credibility);
        self.quality_history.push(self.quality_len);
        self.level += 1;
        self.index_code.push(syllable_id);
        self.credibility += credibility;
        self.quality_len += quality_len;
        self.last_positions.push(last_pos);
        self.current = Some(next);
        true
    }

    fn backdate(&mut self) -> bool {
        if self.level == 0 {
            return false;
        }
        self.level -= 1;
        self.current = self.parents.pop().unwrap_or(None);
        self.index_code.pop();
        self.credibility = self.credibility_history.pop().unwrap_or(0.0);
        self.quality_len = self.quality_history.pop().unwrap_or(0.0);
        self.last_positions.pop();
        true
    }
}
