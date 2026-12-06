//! Segmentation / Composition 的基础行为测试。
//! C++ 侧 `segmentor_test` 依赖 Engine/AbcSegmentor，这里先覆盖数据模型。

use std::cell::RefCell;
use std::sync::Arc;

use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::composition::Composition;
use engine::menu::Menu;
use engine::segmentation::{Segment, SegmentStatus};
use engine::translation::UniqueTranslation;

fn candidate(text: &str, start: usize, end: usize) -> CandidatePtr {
    Arc::new(SimpleCandidate::new("test", start, end, text))
}

fn segment_with(candidate: Option<CandidatePtr>, start: usize, end: usize) -> Segment {
    let mut segment = Segment::new(start, end);
    if let Some(candidate) = candidate {
        let mut menu = Menu::new();
        menu.add_translation(Box::new(UniqueTranslation::new(Some(candidate))));
        segment.menu = Some(RefCell::new(menu));
        segment.status = SegmentStatus::Selected;
    }
    segment
}

#[test]
fn add_overwrite_forward_trim() {
    let mut segmentation = engine::segmentation::Segmentation::new();
    segmentation.reset("abc");
    assert!(segmentation.add_segment(Segment::new(0, 1)));
    assert!(segmentation.add_segment(Segment::new(0, 2)));
    assert_eq!(segmentation.len(), 1);
    assert_eq!(segmentation.segments()[0].end, 2);
    assert!(segmentation.forward());
    assert!(segmentation.add_segment(Segment::new(2, 2)));
    assert!(segmentation.trim());
    assert_eq!(segmentation.len(), 1);
    assert_eq!(segmentation.segments()[0].end, 2);
    assert!(!segmentation.has_finished_segmentation());
}

#[test]
fn reset_keeps_unchanged_prefix() {
    let mut segmentation = engine::segmentation::Segmentation::new();
    segmentation.reset("abc");
    assert!(segmentation.add_segment(Segment::new(0, 2)));
    assert!(segmentation.forward());
    segmentation.reset("abd");
    assert_eq!(segmentation.len(), 2);
    assert_eq!(segmentation.segments()[0].end, 2);
    segmentation.reset("xbc");
    assert!(segmentation.is_empty() || segmentation.segments()[0].end == 0);
}

#[test]
fn close_splits_partial_candidate() {
    let mut segment = segment_with(Some(candidate("Ab", 0, 2)), 0, 3);
    segment.close();
    assert_eq!(segment.end, 2);
    assert!(segment.has_tag("partial"));
}

#[test]
fn reopen_restores_partial_segment() {
    let mut segment = segment_with(Some(candidate("Ab", 0, 2)), 0, 3);
    segment.close();
    assert!(segment.reopen(3));
    assert_eq!(segment.end, 3);
    assert!(!segment.has_tag("partial"));
    assert_eq!(segment.status, SegmentStatus::Guess);
    assert!(!segment.reopen(2));
}

#[test]
fn commit_text_skips_phony_segments() {
    let mut composition = Composition::new();
    composition.reset("abc");
    composition.add_segment(segment_with(Some(candidate("A", 0, 1)), 0, 1));
    composition.forward();
    let mut phony = Segment::new(1, 2);
    phony.tags.insert("phony".to_string());
    composition.add_segment(phony);
    composition.forward();
    composition.add_segment(Segment::new(2, 3));
    assert_eq!(composition.get_commit_text(), "Ac");
}

#[test]
fn preedit_uses_candidate_preedit_and_selection() {
    let candidate = Arc::new(SimpleCandidate::new("test", 0, 3, "A").with_preedit("X"));
    let mut composition = Composition::new();
    composition.reset("abc");
    composition.add_segment(segment_with(Some(candidate), 0, 3));
    let preedit = composition.get_preedit("abc", 3, "");
    assert_eq!(preedit.text, "X");
    assert_eq!(preedit.caret_pos, 1);
    assert_eq!(preedit.sel_start, 0);
    assert_eq!(preedit.sel_end, 1);
    assert_eq!(composition.get_commit_text(), "A");
}

#[test]
fn text_before_and_preview() {
    let mut composition = Composition::new();
    composition.reset("ab");
    composition.add_segment(segment_with(Some(candidate("A", 0, 1)), 0, 1));
    composition.forward();
    composition.add_segment(Segment::new(1, 2));
    assert_eq!(composition.get_text_before(1), "A");
    let preview = composition.get_candidate_preview("ab");
    assert_eq!(preview.text_before_selection, "A");
    assert_eq!(preview.selected_text, "b");
    assert_eq!(preview.text_after_selection, "");
}
