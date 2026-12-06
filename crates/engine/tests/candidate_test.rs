//! 移植自 `librime/test/candidate_test.cc`。

use std::any::Any;
use std::sync::Arc;

use engine::candidate::{
    Candidate, CandidatePtr, ShadowCandidate, SimpleCandidate, UniquifiedCandidate,
    get_genuine_candidate, get_genuine_candidates, uniquify_candidates,
};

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
