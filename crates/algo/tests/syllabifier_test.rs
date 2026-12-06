//! 移植自 `librime/test/syllabifier_test.cc`。

use std::collections::BTreeMap;

use algo::algebra::Projection;
use algo::syllabifier::Syllabifier;
use config::{ConfigList, ConfigValue};
use engine::syllable::{SpellingType, SyllableGraph};
use storage::prism::{Prism, PrismBuilder};

fn basic_prism() -> (Prism<'static>, BTreeMap<String, i32>) {
    let mut syllables = [
        "a", "an", "cha", "chan", "chang", "gan", "han", "hang", "na", "tu", "tuan",
    ];
    syllables.sort();
    let keys: Vec<String> = syllables.iter().map(|s| s.to_string()).collect();
    let image: &'static [u8] = Box::leak(PrismBuilder::build(&keys, 0, 0).into_boxed_slice());
    let prism = Prism::from_bytes(image).unwrap();
    let ids = syllables
        .iter()
        .enumerate()
        .map(|(index, syllable)| (syllable.to_string(), index as i32))
        .collect();
    (prism, ids)
}

fn build(input: &str, prism: &Prism<'_>) -> (SyllableGraph, usize) {
    let mut syllabifier = Syllabifier::new("");
    let mut graph = SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph(input, prism, &mut graph);
    (graph, farthest)
}

#[test]
fn case_alpha() {
    let (prism, ids) = basic_prism();
    let (graph, farthest) = build("a", &prism);
    assert_eq!(farthest, 1);
    assert_eq!(graph.input_length, 1);
    assert_eq!(graph.interpreted_length, 1);
    assert_eq!(graph.vertices.len(), 2);
    assert_eq!(
        graph
            .vertices
            .get(&1)
            .copied()
            .unwrap_or(SpellingType::NormalSpelling),
        SpellingType::NormalSpelling
    );
    let spellings = &graph.edges[&0][&1];
    assert_eq!(spellings.len(), 1);
    let props = &spellings[&ids["a"]];
    assert_eq!(props.spelling_type, SpellingType::NormalSpelling);
    assert_eq!(props.credibility, 0.0);
}

#[test]
fn case_failure() {
    let (prism, ids) = basic_prism();
    let (graph, farthest) = build("ang", &prism);
    assert_eq!(farthest, 2);
    assert_eq!(graph.vertices.len(), 2);
    assert!(!graph.vertices.contains_key(&1));
    assert!(graph.vertices.contains_key(&2));
    let spellings = &graph.edges[&0][&2];
    assert_eq!(spellings.len(), 1);
    assert!(spellings.contains_key(&ids["an"]));
}

#[test]
fn case_changan() {
    let (prism, ids) = basic_prism();
    let (graph, _) = build("changan", &prism);
    assert_eq!(graph.vertices.len(), 4);
    assert!(!graph.vertices.contains_key(&1));
    assert!(graph.vertices.contains_key(&4));
    assert!(graph.vertices.contains_key(&5));
    let e0 = &graph.edges[&0];
    assert_eq!(e0.len(), 2);
    assert!(e0[&4].contains_key(&ids["chan"]));
    assert!(e0[&5].contains_key(&ids["chang"]));
    assert_eq!(graph.edges[&4].len(), 1);
    assert!(graph.edges[&4][&7].contains_key(&ids["gan"]));
    assert_eq!(graph.edges[&5].len(), 1);
    assert!(graph.edges[&5][&7].contains_key(&ids["an"]));
}

#[test]
fn case_tuan() {
    let (prism, ids) = basic_prism();
    let (graph, _) = build("tuan", &prism);
    assert_eq!(graph.vertices.len(), 3);
    assert!(graph.vertices.contains_key(&2));
    assert!(graph.vertices.contains_key(&4));
    assert_eq!(graph.vertices[&2], SpellingType::Ambiguous);
    assert_eq!(graph.vertices[&4], SpellingType::NormalSpelling);
    let e0 = &graph.edges[&0];
    assert_eq!(e0.len(), 2);
    assert!(e0[&2].contains_key(&ids["tu"]));
    assert!(e0[&4].contains_key(&ids["tuan"]));
    assert!(graph.edges[&2][&4].contains_key(&ids["an"]));
}

#[test]
fn case_chaining_ambiguity() {
    let (prism, _) = basic_prism();
    let (graph, _) = build("anana", &prism);
    assert_eq!(graph.vertices.len(), 6);
}

#[test]
fn transposed_syllable_graph() {
    let (prism, ids) = basic_prism();
    let (graph, _) = build("changan", &prism);
    let index = &graph.indices[&0];
    assert_eq!(index.len(), 2);
    assert!(index.contains_key(&ids["chan"]));
    assert!(index.contains_key(&ids["chang"]));
    assert_eq!(index[&ids["chan"]].len(), 1);
    assert_eq!(index[&ids["chan"]][0].end_pos, 4);
}

#[test]
fn trim_leading_delimiters() {
    let (prism, ids) = basic_prism();
    let mut syllabifier = Syllabifier::new(" '");
    let mut graph = SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph("''a", &prism, &mut graph);
    assert_eq!(farthest, 3);
    assert_eq!(graph.vertices.len(), 2);
    assert!(graph.vertices.contains_key(&3));
    assert_eq!(
        graph
            .vertices
            .get(&1)
            .copied()
            .unwrap_or(SpellingType::NormalSpelling),
        SpellingType::NormalSpelling
    );
    let props = &graph.edges[&0][&3][&ids["a"]];
    assert_eq!(props.spelling_type, SpellingType::NormalSpelling);
    assert_eq!(props.credibility, 0.0);
}

#[test]
fn trim_trailing_delimiters() {
    let (prism, ids) = basic_prism();
    let mut syllabifier = Syllabifier::new(" '");
    let mut graph = SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph("a''", &prism, &mut graph);
    assert_eq!(farthest, 3);
    assert_eq!(graph.vertices.len(), 2);
    assert!(graph.vertices.contains_key(&3));
    assert!(graph.edges[&0][&3].contains_key(&ids["a"]));
}

#[test]
fn trim_both_leading_and_trailing_delimiters() {
    let (prism, ids) = basic_prism();
    let mut syllabifier = Syllabifier::new(" '");
    let mut graph = SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph("''a''", &prism, &mut graph);
    assert_eq!(farthest, 5);
    assert_eq!(graph.vertices.len(), 2);
    assert!(graph.vertices.contains_key(&5));
    assert!(graph.edges[&0][&5].contains_key(&ids["a"]));
}

fn canonical_prism() -> (Prism<'static>, BTreeMap<String, i32>) {
    let mut keys = ["ZF", "ZFUR", "ZFURO", "SA", "HE", "GE", "HGE"];
    keys.sort();
    let key_strings: Vec<String> = keys.iter().map(|s| s.to_string()).collect();
    let image: &'static [u8] =
        Box::leak(PrismBuilder::build(&key_strings, 0, 0).into_boxed_slice());
    let prism = Prism::from_bytes(image).unwrap();
    let ids = keys
        .iter()
        .enumerate()
        .map(|(index, key)| (key.to_string(), index as i32))
        .collect();
    (prism, ids)
}

fn canonicalizer() -> Projection {
    let mut rules = ConfigList::new();
    rules.push(ConfigValue::String("reorder SCZHLFGDBKTPIUÜANREO".into()));
    let mut projection = Projection::new();
    assert!(projection.load(&rules));
    projection
}

#[test]
fn canonicalize_basic_inversion() {
    let (prism, ids) = canonical_prism();
    let mut projection = canonicalizer();
    let mut syllabifier = Syllabifier::with_options("'", false, false, Some(&mut projection));
    let mut graph = SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph("FZURO", &prism, &mut graph);
    assert_eq!(farthest, 5);
    assert_eq!(graph.interpreted_length, 5);
    assert!(graph.edges[&0][&5].contains_key(&ids["ZFURO"]));
}

#[test]
fn canonicalize_cross_hand_interleaving() {
    let (prism, ids) = canonical_prism();
    let mut projection = canonicalizer();
    let mut syllabifier = Syllabifier::with_options("'", false, false, Some(&mut projection));
    let mut graph = SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph("UZRF", &prism, &mut graph);
    assert_eq!(farthest, 4);
    assert!(graph.edges[&0][&4].contains_key(&ids["ZFUR"]));
}

#[test]
fn canonicalize_multi_syllable_streaming() {
    let (prism, ids) = canonical_prism();
    let mut projection = canonicalizer();
    let mut syllabifier = Syllabifier::with_options("'", false, false, Some(&mut projection));

    let mut graph = SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph("FZURO'SA", &prism, &mut graph);
    assert_eq!(farthest, 8);
    assert!(graph.edges[&0][&6].contains_key(&ids["ZFURO"]));
    assert!(graph.edges[&6][&8].contains_key(&ids["SA"]));

    let mut graph = SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph("FZUROSA", &prism, &mut graph);
    assert_eq!(farthest, 7);
    assert!(graph.edges[&0][&5].contains_key(&ids["ZFURO"]));
    assert!(graph.edges[&5][&7].contains_key(&ids["SA"]));
}

#[test]
fn canonicalize_null_fallback() {
    let (prism, _) = canonical_prism();
    let mut syllabifier = Syllabifier::new("'");
    let mut graph = SyllableGraph::default();
    assert_eq!(
        syllabifier.build_syllable_graph("ZFURO", &prism, &mut graph),
        5
    );
    let mut graph = SyllableGraph::default();
    assert_ne!(
        syllabifier.build_syllable_graph("FZURO", &prism, &mut graph),
        5
    );
}
