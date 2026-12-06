//! 音节切分，对应 `src/rime/algo/syllabifier.{h,cc}`。
//!
//! 实现 BFS、剪枝、补全、歧义标记与 Transpose；canonicalizer 复用
//! `Projection` 的 reorder 规则。T9 增量缓存留待后续。

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use engine::syllable::{
    SpellingProperties, SpellingType, SyllableGraph, SyllableGraphCache, SyllableId,
};
use storage::prism::Prism;

const COMPLETION_PENALTY: f64 = -2.995_732_273_553_991;

pub struct Syllabifier<'a> {
    delimiters: String,
    enable_completion: bool,
    strict_spelling: bool,
    canonicalizer: Option<&'a mut crate::algebra::Projection>,
    corrector: Option<crate::corrector::NearSearchCorrector>,
}

type Vertex = (usize, SpellingType);

impl<'a> Syllabifier<'a> {
    pub fn new(delimiters: &str) -> Self {
        Self {
            delimiters: delimiters.to_string(),
            enable_completion: false,
            strict_spelling: false,
            canonicalizer: None,
            corrector: None,
        }
    }

    pub fn with_options(
        delimiters: &str,
        enable_completion: bool,
        strict_spelling: bool,
        canonicalizer: Option<&'a mut crate::algebra::Projection>,
    ) -> Self {
        Self {
            delimiters: delimiters.to_string(),
            enable_completion,
            strict_spelling,
            canonicalizer,
            corrector: None,
        }
    }

    pub fn enable_correction(&mut self, corrector: crate::corrector::NearSearchCorrector) {
        self.corrector = Some(corrector);
    }

    /// 返回 `farthest`（对应 C++ `BuildSyllableGraph` 返回值）。
    pub fn build_syllable_graph(
        &mut self,
        input: &str,
        prism: &Prism<'_>,
        graph: &mut SyllableGraph,
    ) -> usize {
        graph.edges.clear();
        graph.vertices.clear();
        graph.indices.clear();
        if input.is_empty() {
            graph.input_length = 0;
            graph.interpreted_length = 0;
            return 0;
        }

        let mut farthest = 0usize;
        let mut queue: BinaryHeap<Reverse<Vertex>> = BinaryHeap::new();
        queue.push(Reverse((0, SpellingType::NormalSpelling)));
        let input_bytes = input.as_bytes();

        while let Some(Reverse((current_pos, vertex_type))) = queue.pop() {
            if graph.vertices.contains_key(&current_pos) {
                continue;
            }
            graph.vertices.insert(current_pos, vertex_type);
            farthest = farthest.max(current_pos);

            let mut begin_pos = current_pos;
            while begin_pos < input_bytes.len()
                && self.delimiters.as_bytes().contains(&input_bytes[begin_pos])
            {
                begin_pos += 1;
            }
            let current_input = &input_bytes[begin_pos..];
            let mut matches: Vec<(usize, i32)> = Vec::new();
            if let Some(canonicalizer) = self.canonicalizer.as_mut() {
                let limit = current_input.len().min(prism.max_key_length());
                for len in 1..=limit {
                    let Ok(syllable) = std::str::from_utf8(&current_input[..len]) else {
                        continue;
                    };
                    let mut syllable = syllable.to_string();
                    canonicalizer.apply_str(&mut syllable);
                    if let Some(value) = prism.get_value(syllable.as_bytes()) {
                        matches.push((len, value));
                    }
                }
            } else {
                matches = prism.common_prefix_search(current_input);
            }

            let leading_gap = begin_pos - current_pos;
            let end_vertices = graph.edges.entry(current_pos).or_default();
            for (length, value) in matches {
                if length == 0 {
                    continue;
                }
                let mut end_pos = current_pos + leading_gap + length;
                while end_pos < input_bytes.len()
                    && self.delimiters.as_bytes().contains(&input_bytes[end_pos])
                {
                    end_pos += 1;
                }
                let matches_input = current_pos == 0 && end_pos == input_bytes.len();
                let spellings = end_vertices.entry(end_pos).or_default();
                let mut end_vertex_type = SpellingType::Invalid;
                for (syllable_id, mut props) in spellings_for(prism, value) {
                    if self.strict_spelling
                        && matches_input
                        && props.spelling_type != SpellingType::NormalSpelling
                    {
                        continue;
                    }
                    props.end_pos = end_pos;
                    match spellings.get(&syllable_id) {
                        Some(existing) => {
                            if props.spelling_type < existing.spelling_type
                                && let Some(existing) = spellings.get_mut(&syllable_id)
                            {
                                existing.spelling_type = props.spelling_type;
                            }
                        }
                        None => {
                            spellings.insert(syllable_id, props.clone());
                        }
                    }
                    if !props.is_correction && props.spelling_type < end_vertex_type {
                        end_vertex_type = props.spelling_type;
                    }
                }
                if spellings.is_empty() {
                    end_vertices.remove(&end_pos);
                    continue;
                }
                if end_vertex_type < vertex_type {
                    end_vertex_type = vertex_type;
                }
                queue.push(Reverse((end_pos, end_vertex_type)));
            }
            if let Some(corrector) = &self.corrector {
                let end_vertices = graph.edges.entry(current_pos).or_default();
                for (length, value) in corrector.search(current_input, prism) {
                    let end_pos = current_pos + leading_gap + length;
                    let spellings = end_vertices.entry(end_pos).or_default();
                    let mut added = false;
                    for (syllable_id, mut props) in spellings_for(prism, value) {
                        props.end_pos = end_pos;
                        props.is_correction = true;
                        props.credibility += corrector.credibility();
                        if let std::collections::btree_map::Entry::Vacant(entry) =
                            spellings.entry(syllable_id)
                        {
                            entry.insert(props);
                            added = true;
                        }
                    }
                    if added {
                        queue.push(Reverse((end_pos, SpellingType::NormalSpelling)));
                    }
                }
            }
            if graph
                .edges
                .get(&current_pos)
                .is_some_and(BTreeMap::is_empty)
            {
                graph.edges.remove(&current_pos);
            }
        }

        self.prune(graph, farthest);
        if self.enable_completion && farthest < input_bytes.len() {
            let keys = prism.expand_search(&input_bytes[farthest..], 512);
            if !keys.is_empty() {
                let end_pos = input_bytes.len();
                let spellings = graph
                    .edges
                    .entry(farthest)
                    .or_default()
                    .entry(end_pos)
                    .or_default();
                for (length, value) in keys {
                    if length < end_pos - farthest {
                        continue;
                    }
                    for (syllable_id, mut props) in spellings_for(prism, value) {
                        if props.spelling_type < SpellingType::Abbreviation {
                            props.spelling_type = SpellingType::Completion;
                            props.credibility += COMPLETION_PENALTY;
                            props.end_pos = end_pos;
                            spellings.insert(syllable_id, props);
                        }
                    }
                }
                if spellings.is_empty() {
                    if let Some(edges) = graph.edges.get_mut(&farthest) {
                        edges.remove(&end_pos);
                    }
                } else {
                    farthest = end_pos;
                }
            }
        }

        graph.input_length = input_bytes.len();
        graph.interpreted_length = farthest;
        transpose(graph);
        farthest
    }

    /// 带 T9 增量缓存的入口。当前实现复用全量 BFS；缓存仅记录元信息。
    pub fn build_syllable_graph_cached(
        &mut self,
        input: &str,
        prism: &Prism<'_>,
        graph: &mut SyllableGraph,
        cache: &mut SyllableGraphCache,
    ) -> usize {
        let farthest = self.build_syllable_graph(input, prism, graph);
        cache.input = input.to_string();
        cache.farthest = farthest;
        cache.graph = graph.clone();
        cache.graph.indices.clear();
        cache.dict_checksum = prism.dict_file_checksum();
        cache.schema_checksum = prism.schema_file_checksum();
        cache.delimiters = self.delimiters.clone();
        cache.enable_completion = self.enable_completion;
        cache.strict_spelling = self.strict_spelling;
        cache.valid = true;
        farthest
    }

    fn prune(&mut self, graph: &mut SyllableGraph, farthest: usize) {
        let mut good = BTreeSet::new();
        good.insert(farthest);
        let last_type = graph
            .vertices
            .get(&farthest)
            .copied()
            .unwrap_or(SpellingType::NormalSpelling)
            .max(SpellingType::FuzzingSpelling);
        for i in (0..farthest).rev() {
            if !graph.vertices.contains_key(&i) {
                continue;
            }
            let Some(edges) = graph.edges.get(&i).cloned() else {
                graph.vertices.remove(&i);
                graph.edges.remove(&i);
                continue;
            };
            let mut kept = BTreeMap::new();
            for (j, spellings) in edges {
                if !good.contains(&j) {
                    continue;
                }
                let mut kept_spellings = BTreeMap::new();
                let mut edge_type = SpellingType::Invalid;
                for (syllable_id, props) in spellings {
                    if props.is_correction {
                        kept_spellings.insert(syllable_id, props);
                        continue;
                    }
                    if props.spelling_type > last_type {
                        continue;
                    }
                    if props.spelling_type < edge_type {
                        edge_type = props.spelling_type;
                    }
                    kept_spellings.insert(syllable_id, props);
                }
                if kept_spellings.is_empty() {
                    continue;
                }
                if edge_type < SpellingType::Abbreviation {
                    check_overlapped_spellings(graph, i, j);
                }
                kept.insert(j, kept_spellings);
            }
            if graph
                .vertices
                .get(&i)
                .copied()
                .unwrap_or(SpellingType::Invalid)
                > last_type
                || kept.is_empty()
            {
                graph.vertices.remove(&i);
                graph.edges.remove(&i);
            } else {
                graph.edges.insert(i, kept);
                good.insert(i);
            }
        }
    }
}

fn spellings_for(prism: &Prism<'_>, value: i32) -> Vec<(SyllableId, SpellingProperties)> {
    let descriptors = prism.query_spelling(value as u32);
    if descriptors.is_empty() {
        vec![(
            value,
            SpellingProperties {
                spelling_type: SpellingType::NormalSpelling,
                ..SpellingProperties::default()
            },
        )]
    } else {
        descriptors
            .into_iter()
            .map(|descriptor| {
                (
                    descriptor.syllable_id as i32,
                    SpellingProperties {
                        spelling_type: match descriptor.spelling_type() {
                            0 => SpellingType::NormalSpelling,
                            1 => SpellingType::FuzzingSpelling,
                            2 => SpellingType::Abbreviation,
                            3 => SpellingType::Completion,
                            4 => SpellingType::Ambiguous,
                            _ => SpellingType::Invalid,
                        },
                        end_pos: 0,
                        credibility: descriptor.credibility,
                        strict_spelling: false,
                        ambiguous_source_positions: BTreeSet::new(),
                        is_correction: descriptor.is_correction(),
                    },
                )
            })
            .collect()
    }
}

fn check_overlapped_spellings(graph: &mut SyllableGraph, start: usize, end: usize) {
    let Some(edges) = graph.edges.get(&start).cloned() else {
        return;
    };
    for (joint, _) in edges {
        if joint >= end {
            break;
        }
        let Some(next_edges) = graph.edges.get(&joint).cloned() else {
            continue;
        };
        for (next_end, spellings) in next_edges {
            if next_end < end {
                continue;
            }
            if next_end == end {
                for (syllable_id, mut props) in spellings {
                    props.ambiguous_source_positions.insert(start);
                    if let Some(target) = graph
                        .edges
                        .get_mut(&joint)
                        .and_then(|edges| edges.get_mut(&next_end))
                    {
                        target.insert(syllable_id, props);
                    }
                }
                graph.vertices.insert(joint, SpellingType::Ambiguous);
            }
            break;
        }
    }
}

fn transpose(graph: &mut SyllableGraph) {
    graph.indices.clear();
    for (start, edges) in &graph.edges {
        let index = graph.indices.entry(*start).or_default();
        for (_, spellings) in edges.iter().rev() {
            for (syllable_id, props) in spellings {
                index.entry(*syllable_id).or_default().push(props.clone());
            }
        }
    }
}
