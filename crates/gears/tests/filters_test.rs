use std::sync::Arc;

use engine::candidate::SimpleCandidate;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::processor::{ProcessResult, Processor};
use gears::charset_filter::{filter_candidates, is_extended_cjk};
use gears::shape::{ShapeProcessor, format_text};
use gears::single_char_filter::reorder;

#[test]
fn charset_filter_detects_extended_cjk() {
    assert!(is_extended_cjk(0x3400));
    assert!(is_extended_cjk(0x20000));
    assert!(!is_extended_cjk('你' as u32));
    let candidates = vec![
        Arc::new(SimpleCandidate::new("table", 0, 1, "你")) as engine::candidate::CandidatePtr,
        Arc::new(SimpleCandidate::new("table", 0, 1, "\u{3400}"))
            as engine::candidate::CandidatePtr,
    ];
    let filtered = filter_candidates(candidates);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].text(), "你");
}

#[test]
fn single_char_filter_hoists_table_single_chars() {
    let candidates = vec![
        Arc::new(SimpleCandidate::new("table", 0, 2, "你好")) as engine::candidate::CandidatePtr,
        Arc::new(SimpleCandidate::new("table", 0, 1, "你")) as engine::candidate::CandidatePtr,
        Arc::new(SimpleCandidate::new("sentence", 0, 2, "你号")) as engine::candidate::CandidatePtr,
    ];
    let reordered = reorder(candidates);
    assert_eq!(reordered[0].text(), "你");
    assert_eq!(reordered[1].text(), "你好");
    assert_eq!(reordered[2].text(), "你号");
}

#[test]
fn shape_processor_commits_fullwidth_character() {
    let mut context = Context::new();
    context.set_option("full_shape", true);
    let mut processor = ShapeProcessor;
    let result = processor.process_key(
        &KeyEvent::new(u32::from(b'a'), 0),
        &mut context,
        &config::Config::default(),
    );
    assert_eq!(result, ProcessResult::Accepted);
    let (text, kind) = context.take_pending_commit().expect("commit");
    assert_eq!(text, "ａ");
    assert_eq!(kind, "raw");
    assert_eq!(format_text("a 1"), "ａ　１");
}
