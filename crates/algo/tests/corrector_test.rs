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
fn edit_distance_corrector_keeps_own_tree_state() {
    use algo::corrector::EditDistanceCorrector;
    let (prism, ids) = build_prism(&["chang", "tuan"]);
    let syllabary = vec!["chang".to_string(), "tuan".to_string()];
    let corrector = EditDistanceCorrector::build(&syllabary, None).unwrap();
    let corrections = corrector.tolerance_search(&prism, "chsng", 5);
    assert_eq!(corrections.get(ids["chang"]).map(|c| c.length), Some(5));
    assert_eq!(EditDistanceCorrector::levenshtein_distance("a", "a"), 0);
    assert_eq!(EditDistanceCorrector::levenshtein_distance("a", "b"), 2);
    assert_eq!(EditDistanceCorrector::levenshtein_distance("a", "s"), 1);
    assert!(EditDistanceCorrector::restricted_distance("chang", "chsng", 5) <= 5);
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
fn case_transpose_not_corrected() {
    // 参考实现的禁用用例：NearSearch 只做邻键替换，不做换位。
    let (prism, _ids) = build_prism(&["chang", "tuan"]);
    let graph = build("cahng", &prism);
    assert_eq!(graph.input_length, 5);
    assert_eq!(graph.interpreted_length, 0);
    assert_eq!(graph.vertices.len(), 1);
    assert!(!graph.vertices.contains_key(&5));
}

#[test]
fn correction_filters_non_normal_spellings_and_uses_fixed_credibility() {
    use storage::prism::SpellingSpec;
    // ni 是 normal 拼写，no 只有 abbreviation 描述符。
    let syllabary = vec!["ni".to_string(), "no".to_string()];
    let mut spellings = BTreeMap::new();
    spellings.insert(
        "ni".to_string(),
        vec![SpellingSpec {
            syllable_id: 0,
            type_code: 0,
            credibility: -0.5,
            tips: String::new(),
        }],
    );
    spellings.insert(
        "no".to_string(),
        vec![SpellingSpec {
            syllable_id: 1,
            type_code: 2,
            credibility: -0.5,
            tips: String::new(),
        }],
    );
    let image: &'static [u8] =
        Box::leak(PrismBuilder::build_script(&syllabary, &spellings, 0, 0).into_boxed_slice());
    let prism = Prism::from_bytes(image).unwrap();
    let graph = build("bo", &prism);
    let spellings = &graph.edges[&0][&2];
    assert!(spellings.contains_key(&0), "normal 拼写的纠错应保留");
    assert!(
        !spellings.contains_key(&1),
        "非 normal 描述符的纠错应被过滤"
    );
    let props = &spellings[&0];
    assert!(props.is_correction);
    assert!(
        (props.credibility - algo::corrector::CORRECTION_CREDIBILITY).abs() < 1e-12,
        "纠错 credibility 应覆盖为固定值，实际 {}",
        props.credibility
    );
}

#[test]
fn case_prism_v4_still_corrects() {
    let syllables = ["chang", "tuan"];
    let mut keys: Vec<String> = syllables.iter().map(|s| s.to_string()).collect();
    keys.sort();
    let mut image = PrismBuilder::build(&keys, 0, 0);
    image[.."Rime::Prism/4.0".len()].copy_from_slice(b"Rime::Prism/4.0");
    let image: &'static [u8] = Box::leak(image.into_boxed_slice());
    let prism = Prism::from_bytes(image).unwrap();
    assert_eq!(prism.max_key_length(), 0);
    assert_eq!(prism.effective_max_key_length(5), 5);
    let graph = build("chsng", &prism);
    assert_eq!(graph.interpreted_length, 5);
    assert!(graph.edges[&0][&5].keys().next().is_some());
}
