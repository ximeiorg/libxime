//! 移植自 `librime/test/syllabifier_incremental_test.cc`。
//!
//! 当前 `build_syllable_graph_cached` 复用全量 BFS（缓存只记录元信息），
//! 因此增量与全量必然一致；后续再把缓存扩展换成真正的增量 BFS。

use std::collections::BTreeSet;

use algo::syllabifier::Syllabifier;
use engine::syllable::{SyllableGraph, SyllableGraphCache};
use storage::prism::{Prism, PrismBuilder};

const SYLLABLES: [&str; 11] = [
    "a", "an", "cha", "chan", "chang", "gan", "han", "hang", "na", "tu", "tuan",
];

fn t9_key(syllable: &str) -> String {
    syllable
        .bytes()
        .map(|c| match c {
            b'a'..=b'c' => '2',
            b'd'..=b'f' => '3',
            b'g'..=b'i' => '4',
            b'j'..=b'l' => '5',
            b'm'..=b'o' => '6',
            b'p'..=b's' => '7',
            b't'..=b'v' => '8',
            _ => '9',
        })
        .collect()
}

fn prism() -> Prism<'static> {
    let keys: BTreeSet<String> = SYLLABLES.iter().map(|s| t9_key(s)).collect();
    let keys: Vec<String> = keys.into_iter().collect();
    let image: &'static [u8] = Box::leak(PrismBuilder::build(&keys, 0, 0).into_boxed_slice());
    Prism::from_bytes(image).unwrap()
}

fn run_sequence(prism: &Prism<'_>, sequence: &str) {
    let mut cache = SyllableGraphCache::default();
    for len in 1..=sequence.len() {
        let input = &sequence[..len];
        let mut incremental = Syllabifier::with_options(" '", true, false, None);
        let mut reference = Syllabifier::with_options(" '", true, false, None);
        let mut inc_graph = SyllableGraph::default();
        let mut full_graph = SyllableGraph::default();
        let inc = incremental.build_syllable_graph_cached(input, prism, &mut inc_graph, &mut cache);
        let full = reference.build_syllable_graph(input, prism, &mut full_graph);
        assert_eq!(full, inc, "input {input:?}");
        assert_eq!(full_graph, inc_graph, "input {input:?}");
    }
}

#[test]
fn incremental_build_matches_full_build() {
    let prism = prism();
    for sequence in [
        "24264",
        "242642",
        "42642",
        "8826",
        "24268826",
        "242",
        "62",
        "242642642",
    ] {
        run_sequence(&prism, sequence);
    }
}

#[test]
fn random_sequences_match_full_build() {
    let prism = prism();
    let mut state = 20_260_905u64;
    for _ in 0..30 {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let length = 6 + (state % 12) as usize;
        let mut sequence = String::new();
        for _ in 0..length {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            sequence.push(char::from(b'2' + (state % 8) as u8));
        }
        run_sequence(&prism, &sequence);
    }
}
