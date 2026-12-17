//! 造句。
//!
//! 当前实现全量动态规划；`make_sentence_incremental` 暂时复用全量结果，
//! 保证与增量路径等价。

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::candidate::PhraseEntry;

/// 造句图里的词条与候选共用的结构化词条（C++ `DictEntryList` 的元素）。
pub type PoetEntry = PhraseEntry;

pub type DictEntryList = Vec<PhraseEntry>;

/// Grammar 评分接口。
pub trait Grammar {
    fn query(&self, context: &str, word: &str, is_rear: bool) -> f64;
}

/// 无 grammar 时的固定惩罚：log(1e-6)。
pub const GRAMMAR_PENALTY: f64 = -13.815_510_557_964_274;
pub type WordGraph = BTreeMap<i32, BTreeMap<i32, DictEntryList>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Sentence {
    pub text: String,
    pub weight: f64,
    pub word_lengths: Vec<usize>,
    /// 组成句子的词条（同 C++ `Sentence::components`）。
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

#[derive(Default)]
pub struct Poet {
    incremental_graph: RefCell<Option<WordGraph>>,
    incremental_total: RefCell<usize>,
    incremental_states: RefCell<BTreeMap<i32, State>>,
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
        self.make_sentence_impl(graph, total_length, None, exclude_single_word)
    }

    pub fn make_sentence_with_grammar(
        &self,
        graph: &WordGraph,
        total_length: usize,
        grammar: Option<&dyn Grammar>,
    ) -> Option<Sentence> {
        self.make_sentence_impl(graph, total_length, grammar, false)
    }

    /// 造句，并指定是否排除「一条词覆盖整句」——参考实现的造句入口排除它。
    pub fn make_sentence_with_options(
        &self,
        graph: &WordGraph,
        total_length: usize,
        grammar: Option<&dyn Grammar>,
        exclude_single_word: bool,
    ) -> Option<Sentence> {
        self.make_sentence_impl(graph, total_length, grammar, exclude_single_word)
    }

    fn make_sentence_impl(
        &self,
        graph: &WordGraph,
        total_length: usize,
        grammar: Option<&dyn Grammar>,
        exclude_single_word: bool,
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
                    let replace = states
                        .get(end)
                        .is_none_or(|existing| candidate.weight > existing.weight);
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
