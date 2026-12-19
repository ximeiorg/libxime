//! 移植自上游同名测试（跳过 DISABLED 的换位用例）。

use std::collections::BTreeMap;

use algo::corrector::NearSearchCorrector;
use algo::syllabifier::Syllabifier;
use engine::syllable::SyllableGraph;
use storage::prism::{Prism, PrismBuilder};

fn build_prism(syllables: &[&str]) -> (Prism<'static>, BTreeMap<String, i32>) {
    let mut keys: Vec<String> = syllables.iter().map(|s| s.to_string()).collect();
    keys.sort();
    let image: &'static [u8] = Box::leak(PrismBuilder::build(&keys, 0, 0).into_boxed_slice());
    let prism = Prism::from_bytes(image).unwrap();
    let ids = syllables
        .iter()
        .enumerate()
        .map(|(index, syllable)| (syllable.to_string(), index as i32))
        .collect();
    (prism, ids)
}

fn build(input: &str, prism: &Prism<'_>) -> SyllableGraph {
    let mut syllabifier = Syllabifier::new("");
    syllabifier.enable_correction(NearSearchCorrector::new());
    let mut graph = SyllableGraph::default();
    syllabifier.build_syllable_graph(input, prism, &mut graph);
    graph
}

#[test]
fn case_near_substitute() {
    let (prism, ids) = build_prism(&["chang", "tuan"]);
    let graph = build("chsng", &prism);
    assert_eq!(graph.input_length, 5);
    assert_eq!(graph.interpreted_length, 5);
    assert_eq!(graph.vertices.len(), 2);
    assert!(graph.vertices.contains_key(&5));
    assert!(graph.edges[&0][&5].contains_key(&ids["chang"]));
}

#[test]
fn case_far_substitute() {
    let (prism, _) = build_prism(&["chang", "tuan"]);
    let graph = build("chpng", &prism);
    assert_eq!(graph.input_length, 5);
    assert_eq!(graph.interpreted_length, 0);
    assert_eq!(graph.vertices.len(), 1);
    assert!(!graph.vertices.contains_key(&5));
}

#[test]
fn case_correction_syllabify() {
    let (prism, ids) = build_prism(&["chang", "tuan"]);
    let graph = build("chabgtyan", &prism);
    assert_eq!(graph.input_length, 9);
    assert_eq!(graph.interpreted_length, 9);
    assert_eq!(graph.vertices.len(), 3);
    assert!(graph.vertices.contains_key(&9));
    let first = &graph.edges[&0][&5];
    assert!(first.contains_key(&ids["chang"]));
    assert!(first[&ids["chang"]].is_correction);
    let second = &graph.edges[&5][&9];
    assert!(second.contains_key(&ids["tuan"]));
    assert!(second[&ids["tuan"]].is_correction);
}

#[test]
fn case_near_multi_position_substitute() {
    let (prism, ids) = build_prism(&["ni", "no"]);
    let graph = build("bo", &prism);
    let spellings = &graph.edges[&0][&2];
    assert!(spellings[&ids["no"]].is_correction);
    assert!(spellings[&ids["ni"]].is_correction);
}

#[test]
fn case_near_digit_keyboard_neighbor() {
    let (prism, ids) = build_prism(&["1i", "2i"]);
    let graph = build("1i", &prism);
    let spellings = &graph.edges[&0][&2];
    assert!(spellings[&ids["2i"]].is_correction);
}

#[test]
fn case_multiple_edges_1() {
    let (prism, ids) = build_prism(&["j", "ji", "jie", "ju", "jue", "shen"]);
    let graph = build("jiejue", &prism);
    assert_eq!(graph.input_length, 6);
    assert_eq!(graph.interpreted_length, 6);
    let first = &graph.edges[&0][&3];
    assert!(first.contains_key(&ids["jie"]));
    assert!(!first[&ids["jie"]].is_correction);
    assert!(first.contains_key(&ids["jue"]));
    assert!(first[&ids["jue"]].is_correction);
    let second = &graph.edges[&3][&6];
    assert!(second.contains_key(&ids["jie"]));
    assert!(second[&ids["jie"]].is_correction);
    assert!(second.contains_key(&ids["jue"]));
    assert!(!second[&ids["jue"]].is_correction);
}

#[test]
fn case_transpose() {
    let (prism, ids) = build_prism(&["chang", "tuan"]);
    let graph = build("cahng", &prism);
    assert_eq!(graph.input_length, 5);
    assert_eq!(graph.interpreted_length, 5);
    assert_eq!(graph.vertices.len(), 2);
    assert!(graph.vertices.contains_key(&5));
    let spellings = &graph.edges[&0][&5];
    assert_eq!(spellings.len(), 1);
    assert!(spellings.contains_key(&ids["chang"]));
}
