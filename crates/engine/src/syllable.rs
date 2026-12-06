//! 音节图类型，对应 `src/rime/algo/syllabifier.h` 的 `SyllableGraph`。
//!
//! BFS/音节切分本身留待 `algo` 的 `Syllabifier`；这里先提供
//! `Table::Query` 所需的共享数据结构。

use std::collections::{BTreeMap, BTreeSet};

pub type SyllableId = i32;

/// `SpellingType` 的常用取值（与 C++ 枚举一致）。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(i32)]
pub enum SpellingType {
    #[default]
    NormalSpelling = 0,
    FuzzingSpelling = 1,
    Abbreviation = 2,
    Completion = 3,
    Ambiguous = 4,
    Invalid = 5,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpellingProperties {
    pub spelling_type: SpellingType,
    pub end_pos: usize,
    pub credibility: f64,
    pub strict_spelling: bool,
    pub is_correction: bool,
    pub ambiguous_source_positions: BTreeSet<usize>,
}

pub type SyllableMap = BTreeMap<SyllableId, SpellingProperties>;
pub type VertexMap = BTreeMap<usize, SpellingType>;
pub type EndVertexMap = BTreeMap<usize, SyllableMap>;
pub type EdgeMap = BTreeMap<usize, EndVertexMap>;
pub type SpellingPropertiesList = Vec<SpellingProperties>;
pub type SpellingIndex = BTreeMap<SyllableId, SpellingPropertiesList>;
pub type SpellingIndices = BTreeMap<usize, SpellingIndex>;

/// T9 增量缓存占位；当前用于保持 API/测试形状，实际仍走全量 BFS。
#[derive(Clone, Debug, Default)]
pub struct SyllableGraphCache {
    pub input: String,
    pub farthest: usize,
    pub valid: bool,
    pub dict_checksum: u32,
    pub schema_checksum: u32,
    pub delimiters: String,
    pub enable_completion: bool,
    pub strict_spelling: bool,
    pub graph: SyllableGraph,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SyllableGraph {
    pub input_length: usize,
    pub interpreted_length: usize,
    pub vertices: VertexMap,
    pub edges: EdgeMap,
    pub indices: SpellingIndices,
}
