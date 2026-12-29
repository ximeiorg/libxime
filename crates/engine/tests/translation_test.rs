//! 移植自上游 `translation_test`：Cache/Distinct/Prefetch 翻译流语义。

use std::sync::Arc;

use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::translation::{
    CacheTranslation, DistinctTranslation, FifoTranslation, PrefetchTranslation, Translation,
    UniquifiedTranslation,
};

fn candidate(text: &str) -> CandidatePtr {
    Arc::new(SimpleCandidate::new("test", 0, 1, text))
}

fn fifo(items: &[&str]) -> Box<dyn Translation> {
    let mut translation = FifoTranslation::new();
    for item in items {
        translation.append(candidate(item));
    }
    Box::new(translation)
}

fn drain(translation: &mut dyn Translation) -> Vec<String> {
    let mut out = Vec::new();
    while let Some(candidate) = translation.peek() {
        out.push(candidate.text().to_string());
        translation.next();
    }
    out
}

#[test]
fn cache_translation_reuses_peek_until_next() {
    let mut translation = CacheTranslation::new(fifo(&["a", "b"]));
    assert_eq!(translation.peek().expect("first").text(), "a");
    assert_eq!(translation.peek().expect("cached").text(), "a");
    assert!(translation.next());
    assert_eq!(translation.peek().expect("second").text(), "b");
    assert!(translation.next());
    assert!(translation.exhausted());
    assert!(translation.peek().is_none());
    assert!(!translation.next());
}

#[test]
fn distinct_translation_skips_duplicate_texts() {
    let mut translation = DistinctTranslation::new(fifo(&["a", "a", "b", "a", "c"]));
    assert_eq!(drain(&mut translation), vec!["a", "b", "c"]);
}

#[test]
fn distinct_translation_keeps_same_text_with_different_quality_but_skips_it() {
    let mut source = FifoTranslation::new();
    source.append(Arc::new(
        SimpleCandidate::new("phrase", 0, 2, "你好").with_quality(1.0),
    ));
    source.append(Arc::new(
        SimpleCandidate::new("user_phrase", 0, 2, "你好").with_quality(2.0),
    ));
    source.append(Arc::new(SimpleCandidate::new("phrase", 0, 2, "你们")));
    let mut translation = DistinctTranslation::new(Box::new(source));
    let mut seen = Vec::new();
    while let Some(candidate) = translation.peek() {
        seen.push((candidate.text().to_string(), candidate.quality()));
        translation.next();
    }
    assert_eq!(
        seen,
        vec![("你好".to_string(), 1.0), ("你们".to_string(), 0.0)]
    );
}

#[test]
fn prefetch_translation_pops_cache_before_source() {
    let mut replenished = false;
    let mut translation =
        PrefetchTranslation::with_replenisher(fifo(&["source-1", "source-2"]), move |cache| {
            if replenished {
                return false;
            }
            replenished = true;
            cache.push_back(candidate("prefetched-1"));
            cache.push_back(candidate("prefetched-2"));
            true
        });
    assert_eq!(
        translation.peek().expect("prefetched").text(),
        "prefetched-1"
    );
    assert!(translation.next());
    assert_eq!(
        translation.peek().expect("prefetched").text(),
        "prefetched-2"
    );
    assert!(translation.next());
    assert_eq!(translation.peek().expect("source").text(), "source-1");
    assert!(translation.next());
    assert_eq!(translation.peek().expect("source").text(), "source-2");
    assert!(translation.next());
    assert!(translation.exhausted());
}

#[test]
fn prefetch_translation_without_replenisher_forwards_to_source() {
    let mut translation = PrefetchTranslation::new(fifo(&["a", "b"]));
    assert_eq!(drain(&mut translation), vec!["a", "b"]);
}

struct PreviousAware {
    text: &'static str,
    lose_after_provided: bool,
    exhausted: bool,
}

impl Translation for PreviousAware {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        self.exhausted = true;
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            None
        } else {
            Some(candidate(self.text))
        }
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        self.exhausted = exhausted;
    }

    fn compare(
        &mut self,
        mut other: Option<&mut dyn Translation>,
        previous: &[CandidatePtr],
    ) -> i32 {
        if self.lose_after_provided && !previous.is_empty() {
            return 1;
        }
        let Some(other) = other.as_mut() else {
            return -1;
        };
        if other.exhausted() {
            return -1;
        }
        let theirs = other
            .peek()
            .map(|candidate| candidate.text().to_string())
            .unwrap_or_default();
        if self.text <= theirs.as_str() { -1 } else { 1 }
    }
}

#[test]
fn uniquified_translation_keeps_merge_patch_when_source_exhausts_on_last_slot() {
    let mut menu = engine::menu::Menu::new();
    menu.add_translation(Box::new(UniquifiedTranslation::new(fifo(&[
        "a", "b", "c", "d", "e", "e",
    ]))));
    assert_eq!(menu.prepare(5), 5);
    let page = menu.create_page(5, 0).expect("page");
    assert_eq!(page.candidates.len(), 5);
    assert_eq!(page.candidates[4].text(), "e");
    assert_eq!(page.candidates[4].candidate_type(), "uniquified");
}

#[test]
fn merged_translation_sees_live_provided_candidates() {
    let mut menu = engine::menu::Menu::new();
    menu.add_translation(Box::new(PreviousAware {
        text: "first",
        lose_after_provided: false,
        exhausted: false,
    }));
    menu.add_translation(Box::new(PreviousAware {
        text: "second",
        lose_after_provided: true,
        exhausted: false,
    }));
    menu.add_translation(Box::new(PreviousAware {
        text: "third",
        lose_after_provided: false,
        exhausted: false,
    }));
    assert_eq!(menu.prepare(2), 2);
    let page = menu.create_page(2, 0).expect("page");
    let texts: Vec<&str> = page.candidates.iter().map(|c| c.text()).collect();
    assert_eq!(texts, vec!["first", "third"]);
}
