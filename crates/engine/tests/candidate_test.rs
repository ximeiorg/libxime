//! 移植自上游同名测试。

use std::any::Any;
use std::sync::Arc;

use engine::candidate::{
    Candidate, CandidatePtr, GraphSyllabifier, PhraseCandidate, PhraseEntry, SentenceCandidate,
    SentenceSyllabifier, ShadowCandidate, SimpleCandidate, StaticSpansSyllabifier,
    UniquifiedCandidate, get_genuine_candidate, get_genuine_candidates, phrase_spans,
    uniquify_candidates,
};
use engine::spans::Spans;
use engine::syllable::SyllableGraph;
use std::collections::BTreeMap;

#[derive(Clone)]
struct DecoratedCandidate {
    item: CandidatePtr,
    candidate_type: String,
    preedit: String,
}

impl DecoratedCandidate {
    fn new(item: CandidatePtr, preedit: &str) -> Self {
        Self {
            candidate_type: format!("{}'deco", item.candidate_type()),
            item,
            preedit: preedit.to_string(),
        }
    }
}

impl Candidate for DecoratedCandidate {
    fn candidate_type(&self) -> &str {
        &self.candidate_type
    }
    fn start(&self) -> usize {
        self.item.start()
    }
    fn end(&self) -> usize {
        self.item.end()
    }
    fn quality(&self) -> f64 {
        self.item.quality()
    }
    fn text(&self) -> &str {
        self.item.text()
    }
    fn comment(&self) -> String {
        self.item.comment()
    }
    fn preedit(&self) -> String {
        self.preedit.clone()
    }
    fn genuine(&self) -> Option<CandidatePtr> {
        Some(self.item.clone())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

fn simple(text: &str) -> CandidatePtr {
    Arc::new(SimpleCandidate::new("phrase", 0, 2, text))
}

#[test]
fn plain_candidate_is_its_own_genuine() {
    let c: CandidatePtr = Arc::new(SimpleCandidate::new("word", 0, 1, "test"));
    let genuine = get_genuine_candidate(Some(&c)).unwrap();
    assert!(Arc::ptr_eq(&c, &genuine));
}

#[test]
fn shadow_candidate_unwrapped_to_item() {
    let phrase = simple("测试");
    let shadow: CandidatePtr = Arc::new(ShadowCandidate::new(phrase.clone(), "simplified"));
    let genuine = get_genuine_candidate(Some(&shadow)).unwrap();
    assert!(Arc::ptr_eq(&phrase, &genuine));
}

#[test]
fn uniquified_candidate_unwrapped_to_item() {
    let phrase = simple("测试");
    let unique: CandidatePtr = Arc::new(UniquifiedCandidate::new(phrase.clone(), "unique"));
    let genuine = get_genuine_candidate(Some(&unique)).unwrap();
    assert!(Arc::ptr_eq(&phrase, &genuine));
}

#[test]
fn genuine_protocol_unwraps_decorated_wrapper() {
    let phrase = simple("测试");
    let decorated: CandidatePtr = Arc::new(DecoratedCandidate::new(phrase.clone(), "ce shi"));
    let genuine = get_genuine_candidate(Some(&decorated)).unwrap();
    assert!(Arc::ptr_eq(&phrase, &genuine));

    let candidates = get_genuine_candidates(Some(&decorated));
    assert_eq!(candidates.len(), 1);
    assert!(Arc::ptr_eq(&phrase, candidates[0].as_ref().unwrap()));
}

#[test]
fn genuine_protocol_after_uniquifier() {
    let phrase = simple("测试");
    let decorated: CandidatePtr = Arc::new(DecoratedCandidate::new(phrase.clone(), "ce shi"));
    let unique: CandidatePtr = Arc::new(UniquifiedCandidate::new(decorated, "unique"));
    let genuine = get_genuine_candidate(Some(&unique)).unwrap();
    assert!(Arc::ptr_eq(&phrase, &genuine));
}

#[test]
fn nested_shadow_unwrapped_recursively() {
    let phrase = simple("测试");
    let inner: CandidatePtr = Arc::new(ShadowCandidate::new(phrase.clone(), "a"));
    let outer: CandidatePtr = Arc::new(ShadowCandidate::new(inner, "b"));
    let genuine = get_genuine_candidate(Some(&outer)).unwrap();
    assert!(Arc::ptr_eq(&phrase, &genuine));
}

#[test]
fn null_candidate_tolerated_like_legacy() {
    assert!(get_genuine_candidate(None).is_none());
    let candidates = get_genuine_candidates(None);
    assert_eq!(candidates.len(), 1);
    assert!(candidates[0].is_none());
}

#[test]
fn uniquifier_merges_same_text_into_one_candidate() {
    let system = Arc::new(SimpleCandidate::new("phrase", 0, 2, "你"));
    let user = Arc::new(SimpleCandidate::new("user_phrase", 0, 2, "你"));
    let other = Arc::new(SimpleCandidate::new("phrase", 0, 2, "尼"));
    let result = uniquify_candidates(vec![system, user, other]);
    assert_eq!(result.len(), 2);
    assert_eq!(result[0].text(), "你");
    assert_eq!(result[1].text(), "尼");
    let merged = result[0]
        .as_any()
        .downcast_ref::<engine::candidate::UniquifiedCandidate>()
        .expect("merged");
    assert_eq!(merged.items().len(), 2);
}

fn two_syllable_graph() -> SyllableGraph {
    let mut graph = SyllableGraph::default();
    let mut first = BTreeMap::new();
    first.insert(7, Default::default());
    let mut second = BTreeMap::new();
    second.insert(8, Default::default());
    let mut edges = BTreeMap::new();
    edges.insert(0, BTreeMap::from([(2, first)]));
    edges.insert(2, BTreeMap::from([(5, second)]));
    graph.edges = edges;
    graph
}

#[test]
fn phrase_entry_match_helpers_follow_dict_entry() {
    let mut entry = PhraseEntry {
        text: "你好".to_string(),
        code: vec![1, 2],
        ..Default::default()
    };
    assert!(entry.is_exact_match());
    assert!(!entry.is_predictive_match());
    assert_eq!(entry.matching_code_size(), 2);
    assert_eq!(entry.matching_code(), &[1, 2]);

    entry.matching_code_size = 1;
    assert!(!entry.is_exact_match());
    assert!(entry.is_predictive_match());
    assert_eq!(entry.matching_code_size(), 1);
    assert_eq!(entry.matching_code(), &[1]);
}

#[test]
fn phrase_candidate_exposes_entry_and_syllabifier_spans() {
    let graph = Arc::new(two_syllable_graph());
    let entry = PhraseEntry {
        text: "你好".to_string(),
        code: vec![7, 8],
        weight: -1.5,
        quality_len: 5.0,
        ..Default::default()
    };
    let candidate = PhraseCandidate::new("phrase", 0, 5, entry)
        .with_quality(1.25)
        .with_code_string("ni hao")
        .with_preedit("ni hao")
        .with_comment("comment")
        .with_syllabifier(Arc::new(GraphSyllabifier::new(Arc::clone(&graph), 0)));
    assert_eq!(candidate.text(), "你好");
    assert_eq!(candidate.comment(), "comment");
    assert_eq!(candidate.preedit(), "ni hao");
    assert_eq!(candidate.code(), Some("ni hao"));
    assert_eq!(candidate.quality(), 1.25);
    assert_eq!(candidate.weight(), -1.5);
    assert_eq!(candidate.code_ids(), &[7, 8]);
    assert!(candidate.is_exact_match());
    assert_eq!(candidate.spans().vertices(), &[0, 2, 5]);
    assert_eq!(candidate.entry().quality_len, 5.0);

    // 音节图路径不匹配时 spans 为空（同 C++ `ScriptSyllabifier`）。
    let mut wrong = PhraseEntry {
        text: "错".to_string(),
        code: vec![9],
        ..Default::default()
    };
    wrong.matching_code_size = 1;
    let mismatched = PhraseCandidate::new("phrase", 0, 5, wrong)
        .with_syllabifier(Arc::new(GraphSyllabifier::new(graph, 0)));
    assert!(mismatched.spans().is_empty());
}

#[test]
fn graph_syllabifier_uses_origin_offset() {
    let graph = Arc::new(two_syllable_graph());
    let entry = PhraseEntry {
        text: "你好".to_string(),
        code: vec![7, 8],
        ..Default::default()
    };
    let candidate = PhraseCandidate::new("phrase", 10, 15, entry)
        .with_syllabifier(Arc::new(GraphSyllabifier::new(graph, 10)));
    assert_eq!(candidate.spans().vertices(), &[10, 12, 15]);

    // 静态 spans 忽略 phrase 内容直接返回。
    let static_candidate = PhraseCandidate::new(
        "user_phrase",
        0,
        3,
        PhraseEntry {
            text: "用户".to_string(),
            ..Default::default()
        },
    )
    .with_syllabifier(Arc::new(StaticSpansSyllabifier::new(Spans::from_vertices(
        vec![0, 3],
    ))));
    assert_eq!(static_candidate.spans().vertices(), &[0, 3]);
}

#[test]
fn phrase_spans_unwraps_shadow_and_uniquified() {
    let phrase: CandidatePtr = Arc::new(
        PhraseCandidate::new(
            "phrase",
            0,
            5,
            PhraseEntry {
                text: "你好".to_string(),
                ..Default::default()
            },
        )
        .with_syllabifier(Arc::new(StaticSpansSyllabifier::new(Spans::from_vertices(
            vec![0, 2, 5],
        )))),
    );
    let shadow: CandidatePtr = Arc::new(ShadowCandidate::new(phrase.clone(), "simplified"));
    let unique: CandidatePtr = Arc::new(UniquifiedCandidate::new(shadow.clone(), "unique"));
    assert_eq!(
        phrase_spans(Some(&unique))
            .expect("phrase spans")
            .vertices(),
        &[0, 2, 5]
    );
    let simple: CandidatePtr = Arc::new(SimpleCandidate::new("phrase", 0, 2, "你"));
    assert!(phrase_spans(Some(&simple)).is_none());
    assert!(phrase_spans(None).is_none());
}

#[test]
fn sentence_candidate_extends_components_and_offsets() {
    let mut sentence = SentenceCandidate::new();
    assert!(sentence.empty());
    let first = PhraseEntry {
        text: "你".to_string(),
        code: vec![7],
        weight: 1.0,
        ..Default::default()
    };
    let second = PhraseEntry {
        text: "好".to_string(),
        code: vec![8],
        weight: 2.0,
        ..Default::default()
    };
    sentence.extend(first, 2, 1.0);
    sentence.extend(second, 5, 3.0);
    assert!(!sentence.empty());
    assert_eq!(sentence.size(), 2);
    assert_eq!(sentence.candidate_type(), "sentence");
    assert_eq!(sentence.text(), "你好");
    assert_eq!(sentence.weight(), 3.0);
    assert_eq!(sentence.start(), 0);
    assert_eq!(sentence.end(), 5);
    assert_eq!(sentence.word_lengths(), &[2, 3]);
    assert_eq!(sentence.components().len(), 2);
    assert_eq!(sentence.components()[0].text, "你");
    assert_eq!(sentence.entry().code, vec![7, 8]);
    assert_eq!(sentence.quality(), 0.0);

    sentence.set_quality(0.5);
    sentence.set_comment("整句");
    sentence.set_preedit("ni hao");
    sentence.set_syllabifier(Arc::new(SentenceSyllabifier));
    assert_eq!(sentence.comment(), "整句");
    assert_eq!(sentence.preedit(), "ni hao");
    assert_eq!(sentence.spans().vertices(), &[0, 2, 5]);

    sentence.offset(10);
    assert_eq!(sentence.start(), 10);
    assert_eq!(sentence.end(), 15);
    assert_eq!(sentence.spans().vertices(), &[10, 12, 15]);
}
