//! 造句。
//!
//! 当前实现全量动态规划；`make_sentence_incremental` 暂时复用全量结果，
//! 保证与增量路径等价。

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::candidate::PhraseEntry;

/// 造句图里的词条与候选共用的结构化词条。
pub type PoetEntry = PhraseEntry;

pub type DictEntryList = Vec<PhraseEntry>;

/// Grammar 评分接口。
pub trait Grammar {
    fn query(&self, context: &str, word: &str, is_rear: bool) -> f64;
}

/// 无 grammar 时的固定惩罚：log(1e-6)。
pub const GRAMMAR_PENALTY: f64 = -13.815_510_557_964_274;
pub type WordGraph = BTreeMap<i32, BTreeMap<i32, DictEntryList>>;

/// 候选行偏好：脚本默认按权重；码表用 LeftAssociate 平局规则。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareStyle {
    Weight,
    LeftAssociate,
}

fn line_less(
    a_weight: f64,
    a_lengths: &[usize],
    b_weight: f64,
    b_lengths: &[usize],
    style: CompareStyle,
) -> bool {
    if a_weight < b_weight {
        return true;
    }
    if a_weight == b_weight && style == CompareStyle::LeftAssociate {
        if a_lengths.len() != b_lengths.len() {
            return a_lengths.len() > b_lengths.len();
        }
        return a_lengths < b_lengths;
    }
    false
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sentence {
    pub text: String,
    pub weight: f64,
    pub word_lengths: Vec<usize>,
    /// 组成句子的词条。
    pub components: Vec<PhraseEntry>,
}

impl Sentence {
    pub fn size(&self) -> usize {
        self.word_lengths.len()
    }
}

#[derive(Clone)]
struct State {
    weight: f64,
    text: String,
    word_lengths: Vec<usize>,
    components: Vec<PhraseEntry>,
}

#[derive(Clone)]
struct BeamLine {
    weight: f64,
    hash: u64,
    text: String,
    word_lengths: Vec<usize>,
    components: Vec<PhraseEntry>,
    last_word: String,
    context: String,
}

impl BeamLine {
    fn empty() -> Self {
        Self {
            weight: 0.0,
            hash: 0,
            text: String::new(),
            word_lengths: Vec::new(),
            components: Vec::new(),
            last_word: String::new(),
            context: String::new(),
        }
    }
}

type BeamStates = BTreeMap<usize, BTreeMap<String, BeamLine>>;

fn beam_top(states: &BeamStates, start: usize, compare: CompareStyle) -> Vec<BeamLine> {
    let Some(source_state) = states.get(&start) else {
        return Vec::new();
    };
    let mut top: Vec<BeamLine> = source_state.values().cloned().collect();
    top.sort_by(|a, b| {
        if line_less(
            b.weight,
            &b.word_lengths,
            a.weight,
            &a.word_lengths,
            compare,
        ) {
            std::cmp::Ordering::Less
        } else if line_less(
            a.weight,
            &a.word_lengths,
            b.weight,
            &b.word_lengths,
            compare,
        ) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    top.truncate(7);
    top
}

#[allow(clippy::too_many_arguments)]
fn expand_beam_edge(
    states: &mut BeamStates,
    top: &[BeamLine],
    start: usize,
    end: usize,
    entries: &[PhraseEntry],
    rear_end: usize,
    exclude_single_word: bool,
    preceding_text: &str,
    grammar: Option<&dyn Grammar>,
    compare: CompareStyle,
) {
    if exclude_single_word && start == 0 && end == rear_end {
        return;
    }
    let is_rear = end == rear_end;
    for candidate in top {
        for entry in entries {
            let context = if candidate.components.is_empty() {
                preceding_text.to_string()
            } else {
                candidate.context.clone()
            };
            let grammar_weight = grammar
                .map(|grammar| grammar.query(&context, &entry.text, is_rear))
                .unwrap_or(GRAMMAR_PENALTY);
            let weight = candidate.weight + entry.weight + grammar_weight;
            let mut word_lengths = candidate.word_lengths.clone();
            word_lengths.push(end.saturating_sub(start));
            let replace = match states.get(&end).and_then(|target| target.get(&entry.text)) {
                None => true,
                Some(existing) => line_less(
                    existing.weight,
                    &existing.word_lengths,
                    weight,
                    &word_lengths,
                    compare,
                ),
            };
            if !replace {
                continue;
            }
            let mut hash = candidate.hash;
            for byte in entry.text.bytes() {
                hash = hash.wrapping_mul(31).wrapping_add(byte as u64);
            }
            let last_word = entry.text.clone();
            let context = if candidate.components.is_empty() {
                last_word.clone()
            } else {
                format!("{}{}", candidate.last_word, last_word)
            };
            let mut components = candidate.components.clone();
            components.push(entry.clone());
            let line = BeamLine {
                weight,
                hash,
                text: format!("{}{}", candidate.text, entry.text),
                word_lengths,
                components,
                last_word: last_word.clone(),
                context,
            };
            states.entry(end).or_default().insert(last_word, line);
        }
    }
}

fn extract_best_beam_line(
    states: &BeamStates,
    total_length: usize,
    compare: CompareStyle,
) -> Option<BeamLine> {
    let final_state = states.get(&total_length)?;
    let best = final_state
        .values()
        .fold(None::<&BeamLine>, |best, line| match best {
            Some(current)
                if !line_less(
                    current.weight,
                    &current.word_lengths,
                    line.weight,
                    &line.word_lengths,
                    compare,
                ) =>
            {
                Some(current)
            }
            _ => Some(line),
        })?
        .clone();
    (!best.components.is_empty()).then_some(best)
}

#[derive(Default)]
pub struct Poet {
    incremental_graph: RefCell<Option<WordGraph>>,
    incremental_total: RefCell<usize>,
    incremental_states: RefCell<BTreeMap<i32, State>>,
    beam_incremental_graph: RefCell<Option<WordGraph>>,
    beam_incremental_total: RefCell<usize>,
    beam_incremental_states: RefCell<BeamStates>,
    beam_incremental_preceding: RefCell<String>,
    beam_incremental_grammar: RefCell<Option<usize>>,
    beam_incremental_compare: RefCell<Option<CompareStyle>>,
}

impl Poet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn make_sentence(&self, graph: &WordGraph, total_length: usize) -> Option<Sentence> {
        self.make_sentence_with_grammar(graph, total_length, None)
    }

    /// 造句；`exclude_single_word` 时跳过「一条词覆盖整句」的边。
    pub fn make_sentence_excluding_single_word(
        &self,
        graph: &WordGraph,
        total_length: usize,
        exclude_single_word: bool,
    ) -> Option<Sentence> {
        self.make_sentence_impl(
            graph,
            total_length,
            None,
            exclude_single_word,
            CompareStyle::Weight,
        )
    }

    pub fn make_sentence_with_grammar(
        &self,
        graph: &WordGraph,
        total_length: usize,
        grammar: Option<&dyn Grammar>,
    ) -> Option<Sentence> {
        self.make_sentence_with_context(graph, total_length, "", grammar, false)
    }

    /// 造句，并指定是否排除「一条词覆盖整句」——参考实现的造句入口排除它。
    pub fn make_sentence_with_options(
        &self,
        graph: &WordGraph,
        total_length: usize,
        grammar: Option<&dyn Grammar>,
        exclude_single_word: bool,
    ) -> Option<Sentence> {
        self.make_sentence_with_context(graph, total_length, "", grammar, exclude_single_word)
    }

    /// 单句造句入口：有 grammar 时按末尾词合并的 beam 搜索（每层保留
    /// 前 7 条），grammar 上下文首词取 preceding_text、后续取最近两词；
    /// 无 grammar 维持动态规划。
    pub fn make_sentence_with_context(
        &self,
        graph: &WordGraph,
        total_length: usize,
        preceding_text: &str,
        grammar: Option<&dyn Grammar>,
        exclude_single_word: bool,
    ) -> Option<Sentence> {
        self.make_sentence_with_context_and_compare(
            graph,
            total_length,
            preceding_text,
            grammar,
            exclude_single_word,
            CompareStyle::Weight,
        )
    }

    /// 同 [`Self::make_sentence_with_context`]，可指定平局比较策略
    /// （码表使用 `LeftAssociate`）。
    pub fn make_sentence_with_context_and_compare(
        &self,
        graph: &WordGraph,
        total_length: usize,
        preceding_text: &str,
        grammar: Option<&dyn Grammar>,
        exclude_single_word: bool,
        compare: CompareStyle,
    ) -> Option<Sentence> {
        if grammar.is_some() {
            self.make_sentence_beam_search(
                graph,
                total_length,
                preceding_text,
                grammar,
                exclude_single_word,
                compare,
            )
        } else {
            self.make_sentence_impl(graph, total_length, grammar, exclude_single_word, compare)
        }
    }

    fn make_sentence_beam_search(
        &self,
        graph: &WordGraph,
        total_length: usize,
        preceding_text: &str,
        grammar: Option<&dyn Grammar>,
        exclude_single_word: bool,
        compare: CompareStyle,
    ) -> Option<Sentence> {
        let mut states = BeamStates::new();
        states
            .entry(0)
            .or_default()
            .insert(String::new(), BeamLine::empty());
        for (&start_pos, edges) in graph {
            let Ok(start) = usize::try_from(start_pos) else {
                continue;
            };
            let top = beam_top(&states, start, compare);
            if top.is_empty() {
                continue;
            }
            for (&end_pos, entries) in edges {
                let Ok(end) = usize::try_from(end_pos) else {
                    continue;
                };
                expand_beam_edge(
                    &mut states,
                    &top,
                    start,
                    end,
                    entries,
                    total_length,
                    exclude_single_word,
                    preceding_text,
                    grammar,
                    compare,
                );
            }
        }
        let best = extract_best_beam_line(&states, total_length, compare)?;
        Some(Sentence {
            text: best.text,
            weight: best.weight,
            word_lengths: best.word_lengths,
            components: best.components,
        })
    }

    /// 多句候选：按末尾词合并的 beam 搜索（宽度 `count * 3`），
    /// 按权重降序取前 `count` 条并按相对差阈值截断。
    pub fn make_sentences_with_grammar(
        &self,
        graph: &WordGraph,
        total_length: usize,
        preceding_text: &str,
        count: usize,
        cutoff_threshold: f64,
        grammar: Option<&dyn Grammar>,
    ) -> Vec<Sentence> {
        if count == 0 {
            return Vec::new();
        }
        let beam_width = count * 3;
        let mut states: BTreeMap<usize, Vec<BeamLine>> = BTreeMap::new();
        states.insert(0, vec![BeamLine::empty()]);
        for (&start_pos, edges) in graph {
            let Ok(start) = usize::try_from(start_pos) else {
                continue;
            };
            let Some(source_state) = states.get(&start).cloned() else {
                continue;
            };
            for (&end_pos, entries) in edges {
                let Ok(end) = usize::try_from(end_pos) else {
                    continue;
                };
                if start == 0 && end == total_length {
                    continue;
                }
                let is_rear = end == total_length;
                let extend = |source: &BeamLine, entry: &PhraseEntry| {
                    let context = if source.components.is_empty() {
                        preceding_text.to_string()
                    } else {
                        source.context.clone()
                    };
                    let grammar_weight = grammar
                        .map(|grammar| grammar.query(&context, &entry.text, is_rear))
                        .unwrap_or(GRAMMAR_PENALTY);
                    let mut hash = source.hash;
                    for byte in entry.text.bytes() {
                        hash = hash.wrapping_mul(31).wrapping_add(byte as u64);
                    }
                    let last_word = entry.text.clone();
                    let context = if source.components.is_empty() {
                        last_word.clone()
                    } else {
                        format!("{}{}", source.last_word, last_word)
                    };
                    let mut word_lengths = source.word_lengths.clone();
                    word_lengths.push(end.saturating_sub(start));
                    let mut components = source.components.clone();
                    components.push(entry.clone());
                    BeamLine {
                        weight: source.weight + entry.weight + grammar_weight,
                        hash,
                        text: format!("{}{}", source.text, entry.text),
                        word_lengths,
                        components,
                        last_word,
                        context,
                    }
                };
                for source in &source_state {
                    for entry in entries {
                        let candidate = extend(source, entry);
                        let target = states.entry(end).or_default();
                        if let Some(existing) =
                            target.iter().position(|line| line.hash == candidate.hash)
                        {
                            if candidate.weight > target[existing].weight {
                                target.remove(existing);
                            } else {
                                continue;
                            }
                        }
                        let insert_at = target
                            .iter()
                            .position(|line| line.weight < candidate.weight)
                            .unwrap_or(target.len());
                        target.insert(insert_at, candidate);
                        if target.len() > beam_width {
                            target.pop();
                        }
                    }
                }
            }
        }
        let Some(found) = states.get(&total_length) else {
            return Vec::new();
        };
        let mut results = Vec::new();
        let mut cutoff = cutoff_threshold;
        let acceleration = 1.0 - 1.0 / count as f64;
        let mut last_weight = 0.0;
        for (index, line) in found.iter().enumerate().take(count) {
            if index > 0 {
                if (line.weight - last_weight).abs() / last_weight.abs() > cutoff {
                    break;
                }
                cutoff *= acceleration;
            }
            last_weight = line.weight;
            results.push(Sentence {
                text: line.text.clone(),
                weight: line.weight,
                word_lengths: line.word_lengths.clone(),
                components: line.components.clone(),
            });
        }
        results
    }

    fn make_sentence_incremental_beam(
        &self,
        graph: &WordGraph,
        total_length: usize,
        preceding_text: &str,
        grammar: Option<&dyn Grammar>,
        compare: CompareStyle,
    ) -> Option<Sentence> {
        let grammar = grammar?;
        let grammar_key = grammar as *const dyn Grammar as *const () as usize;
        let old_total = *self.beam_incremental_total.borrow();
        let preceding_same = self.beam_incremental_preceding.borrow().as_str() == preceding_text;
        let grammar_same = *self.beam_incremental_grammar.borrow() == Some(grammar_key);
        let compare_same = *self.beam_incremental_compare.borrow() == Some(compare);
        let graph_extends = self
            .beam_incremental_graph
            .borrow()
            .as_ref()
            .is_some_and(|cached| {
                cached.iter().all(|(&start, edges)| {
                    graph.get(&start).is_some_and(|current| {
                        edges.iter().all(|(end, entries)| {
                            current.get(end).map(Vec::as_slice) == Some(entries.as_slice())
                        })
                    })
                })
            });
        let has_edge_to_old_total = old_total > 0
            && graph.iter().any(|(&start_pos, edges)| {
                usize::try_from(start_pos).is_ok_and(|start| start < old_total)
                    && edges.contains_key(&(old_total as i32))
            });
        let reuse = old_total > 0
            && total_length > old_total
            && preceding_same
            && grammar_same
            && compare_same
            && graph_extends
            && has_edge_to_old_total;
        if reuse {
            let mut states = self.beam_incremental_states.borrow_mut();
            if states.contains_key(&old_total) {
                states.insert(old_total, BTreeMap::new());
            }
            for (&start_pos, edges) in graph {
                let Ok(start) = usize::try_from(start_pos) else {
                    continue;
                };
                if start >= old_total {
                    break;
                }
                if !states.contains_key(&start) {
                    continue;
                }
                let Some(entries) = edges.get(&(old_total as i32)) else {
                    continue;
                };
                let top = beam_top(&states, start, compare);
                if top.is_empty() {
                    continue;
                }
                expand_beam_edge(
                    &mut states,
                    &top,
                    start,
                    old_total,
                    entries,
                    usize::MAX,
                    false,
                    preceding_text,
                    Some(grammar),
                    compare,
                );
            }
            for (&start_pos, edges) in graph {
                let Ok(start) = usize::try_from(start_pos) else {
                    continue;
                };
                if start >= total_length || !states.contains_key(&start) {
                    continue;
                }
                let top = beam_top(&states, start, compare);
                if top.is_empty() {
                    continue;
                }
                for (&end_pos, entries) in edges {
                    let Ok(end) = usize::try_from(end_pos) else {
                        continue;
                    };
                    if end < old_total + 1 {
                        continue;
                    }
                    expand_beam_edge(
                        &mut states,
                        &top,
                        start,
                        end,
                        entries,
                        total_length,
                        true,
                        preceding_text,
                        Some(grammar),
                        compare,
                    );
                }
            }
            let result =
                extract_best_beam_line(&states, total_length, compare).map(|best| Sentence {
                    text: best.text,
                    weight: best.weight,
                    word_lengths: best.word_lengths,
                    components: best.components,
                });
            drop(states);
            *self.beam_incremental_graph.borrow_mut() = Some(graph.clone());
            *self.beam_incremental_total.borrow_mut() = total_length;
            *self.beam_incremental_preceding.borrow_mut() = preceding_text.to_string();
            *self.beam_incremental_grammar.borrow_mut() = Some(grammar_key);
            *self.beam_incremental_compare.borrow_mut() = Some(compare);
            return result;
        }
        let mut states = BeamStates::new();
        states
            .entry(0)
            .or_default()
            .insert(String::new(), BeamLine::empty());
        for (&start_pos, edges) in graph {
            let Ok(start) = usize::try_from(start_pos) else {
                continue;
            };
            let top = beam_top(&states, start, compare);
            if top.is_empty() {
                continue;
            }
            for (&end_pos, entries) in edges {
                let Ok(end) = usize::try_from(end_pos) else {
                    continue;
                };
                expand_beam_edge(
                    &mut states,
                    &top,
                    start,
                    end,
                    entries,
                    total_length,
                    true,
                    preceding_text,
                    Some(grammar),
                    compare,
                );
            }
        }
        let result = extract_best_beam_line(&states, total_length, compare).map(|best| Sentence {
            text: best.text,
            weight: best.weight,
            word_lengths: best.word_lengths,
            components: best.components,
        });
        *self.beam_incremental_states.borrow_mut() = states;
        *self.beam_incremental_graph.borrow_mut() = Some(graph.clone());
        *self.beam_incremental_total.borrow_mut() = total_length;
        *self.beam_incremental_preceding.borrow_mut() = preceding_text.to_string();
        *self.beam_incremental_grammar.borrow_mut() = Some(grammar_key);
        *self.beam_incremental_compare.borrow_mut() = Some(compare);
        result
    }

    fn make_sentence_impl(
        &self,
        graph: &WordGraph,
        total_length: usize,
        grammar: Option<&dyn Grammar>,
        exclude_single_word: bool,
        compare: CompareStyle,
    ) -> Option<Sentence> {
        let mut states: BTreeMap<i32, State> = BTreeMap::new();
        states.insert(
            0,
            State {
                weight: 0.0,
                text: String::new(),
                word_lengths: Vec::new(),
                components: Vec::new(),
            },
        );
        for pos in 0..=total_length as i32 {
            let Some(current) = states.get(&pos).cloned() else {
                continue;
            };
            let Some(edges) = graph.get(&pos) else {
                continue;
            };
            for (end, entries) in edges {
                if *end <= pos {
                    continue;
                }
                // 一条词覆盖整句时不作为造句结果（与参考实现一致）。
                if exclude_single_word && pos == 0 && *end == total_length as i32 {
                    continue;
                }
                for entry in entries {
                    let grammar_weight = grammar
                        .map(|grammar| {
                            grammar.query(&current.text, &entry.text, *end == total_length as i32)
                        })
                        .unwrap_or(GRAMMAR_PENALTY);
                    let candidate = State {
                        weight: current.weight + entry.weight + grammar_weight,
                        text: format!("{}{}", current.text, entry.text),
                        word_lengths: {
                            let mut lengths = current.word_lengths.clone();
                            lengths.push((*end - pos) as usize);
                            lengths
                        },
                        components: {
                            let mut components = current.components.clone();
                            components.push(entry.clone());
                            components
                        },
                    };
                    let replace = states.get(end).is_none_or(|existing| {
                        line_less(
                            existing.weight,
                            &existing.word_lengths,
                            candidate.weight,
                            &candidate.word_lengths,
                            compare,
                        )
                    });
                    if replace {
                        states.insert(*end, candidate);
                    }
                }
            }
        }
        states.remove(&(total_length as i32)).map(|state| Sentence {
            text: state.text,
            weight: state.weight,
            word_lengths: state.word_lengths,
            components: state.components,
        })
    }

    /// 增量路径：图不变时复用已求解前缀状态，只扩展新增位置。
    pub fn make_sentence_incremental(
        &self,
        graph: &WordGraph,
        total_length: usize,
    ) -> Option<Sentence> {
        self.make_sentence_incremental_with_grammar(graph, total_length, None)
    }

    pub fn make_sentence_incremental_with_grammar(
        &self,
        graph: &WordGraph,
        total_length: usize,
        grammar: Option<&dyn Grammar>,
    ) -> Option<Sentence> {
        self.make_sentence_incremental_with_context_and_grammar(graph, total_length, "", grammar)
    }

    /// 带 preceding 的增量造句。有 grammar 时走 BeamSearch lattice 增量缓存
    /// （权重平局策略）；无 grammar 沿用 DP 增量缓存。
    pub fn make_sentence_incremental_with_context_and_grammar(
        &self,
        graph: &WordGraph,
        total_length: usize,
        preceding_text: &str,
        grammar: Option<&dyn Grammar>,
    ) -> Option<Sentence> {
        self.make_sentence_incremental_with_context_and_compare(
            graph,
            total_length,
            preceding_text,
            grammar,
            CompareStyle::Weight,
        )
    }

    /// 带 preceding 与平局策略的增量造句；grammar 增量缓存区分
    /// `CompareStyle`（Weight / LeftAssociate），改变策略会重建缓存。
    pub fn make_sentence_incremental_with_context_and_compare(
        &self,
        graph: &WordGraph,
        total_length: usize,
        preceding_text: &str,
        grammar: Option<&dyn Grammar>,
        compare: CompareStyle,
    ) -> Option<Sentence> {
        if grammar.is_some() {
            return self.make_sentence_incremental_beam(
                graph,
                total_length,
                preceding_text,
                grammar,
                compare,
            );
        }
        if compare != CompareStyle::Weight {
            return self.make_sentence_with_context_and_compare(
                graph,
                total_length,
                preceding_text,
                grammar,
                true,
                compare,
            );
        }
        let graph_changed = self
            .incremental_graph
            .borrow()
            .as_ref()
            .is_none_or(|cached| cached != graph);
        let cached_total = *self.incremental_total.borrow();
        if graph_changed || total_length < cached_total {
            let mut states = self.incremental_states.borrow_mut();
            states.clear();
            states.insert(
                0,
                State {
                    weight: 0.0,
                    text: String::new(),
                    word_lengths: Vec::new(),
                    components: Vec::new(),
                },
            );
            *self.incremental_total.borrow_mut() = 0;
            *self.incremental_graph.borrow_mut() = Some(graph.clone());
        }
        let start = *self.incremental_total.borrow();
        let mut states = self.incremental_states.borrow_mut();
        for pos in start as i32..=total_length as i32 {
            let Some(current) = states.get(&pos).cloned() else {
                continue;
            };
            let Some(edges) = graph.get(&pos) else {
                continue;
            };
            for (end, entries) in edges {
                if *end <= pos || *end > total_length as i32 {
                    continue;
                }
                for entry in entries {
                    let grammar_weight = grammar
                        .map(|grammar| {
                            grammar.query(&current.text, &entry.text, *end == total_length as i32)
                        })
                        .unwrap_or(GRAMMAR_PENALTY);
                    let candidate = State {
                        weight: current.weight + entry.weight + grammar_weight,
                        text: format!("{}{}", current.text, entry.text),
                        word_lengths: {
                            let mut lengths = current.word_lengths.clone();
                            lengths.push((*end - pos) as usize);
                            lengths
                        },
                        components: {
                            let mut components = current.components.clone();
                            components.push(entry.clone());
                            components
                        },
                    };
                    let replace = states
                        .get(end)
                        .is_none_or(|existing| candidate.weight > existing.weight);
                    if replace {
                        states.insert(*end, candidate);
                    }
                }
            }
        }
        *self.incremental_total.borrow_mut() = total_length;
        states
            .get(&(total_length as i32))
            .cloned()
            .map(|state| Sentence {
                text: state.text,
                weight: state.weight,
                word_lengths: state.word_lengths,
                components: state.components,
            })
    }
}
