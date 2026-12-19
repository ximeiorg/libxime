use std::sync::Arc;

use engine::candidate::{
    CandidatePtr, PhraseCandidate, PhraseEntry, ShadowCandidate, SimpleCandidate,
};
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
        table_phrase("你好", 2),
        table_phrase("你", 1),
        Arc::new(SimpleCandidate::new("sentence", 0, 2, "你号")) as engine::candidate::CandidatePtr,
    ];
    let reordered = reorder(candidates);
    assert_eq!(reordered[0].text(), "你");
    assert_eq!(reordered[1].text(), "你好");
    assert_eq!(reordered[2].text(), "你号");
}

fn table_phrase(text: &str, end: usize) -> CandidatePtr {
    Arc::new(PhraseCandidate::new(
        "table",
        0,
        end,
        PhraseEntry {
            text: text.to_string(),
            ..Default::default()
        },
    ))
}

#[test]
fn single_char_filter_unwraps_shadow_and_uses_display_text_length() {
    let shadow_single =
        Arc::new(ShadowCandidate::new(table_phrase("你", 1), "simplified")) as CandidatePtr;
    let shadow_multi =
        Arc::new(ShadowCandidate::new(table_phrase("你", 1), "simplified").with_text("你好"))
            as CandidatePtr;
    let sentence = Arc::new(SimpleCandidate::new("sentence", 0, 2, "你号")) as CandidatePtr;
    let reordered = reorder(vec![
        Arc::clone(&shadow_multi),
        table_phrase("你", 1),
        Arc::clone(&shadow_single),
        sentence,
    ]);
    let texts: Vec<&str> = reordered.iter().map(|item| item.text()).collect();
    // 外层 shadow 类型仍按内层 Phrase 识别 table；单字按外层显示文本判定，
    // 因此转成「你好」的 shadow 归入 bottom。
    assert_eq!(texts, ["你", "你", "你好", "你号"]);
}

#[test]
fn engine_single_char_filter_unwraps_shadow_candidates() {
    use engine::filter::{Filter as _, SingleCharFilter};
    use engine::translation::FifoTranslation;

    let shadow_single =
        Arc::new(ShadowCandidate::new(table_phrase("你", 1), "simplified")) as CandidatePtr;
    let shadow_multi =
        Arc::new(ShadowCandidate::new(table_phrase("你", 1), "simplified").with_text("你好"))
            as CandidatePtr;
    let mut fifo = FifoTranslation::new();
    fifo.append(shadow_multi);
    fifo.append(table_phrase("你", 1));
    fifo.append(shadow_single);
    fifo.append(Arc::new(SimpleCandidate::new("sentence", 0, 2, "你号")) as CandidatePtr);
    let mut candidates = Vec::new();
    let mut translated = SingleCharFilter.apply(Box::new(fifo), &mut candidates);
    let mut texts = Vec::new();
    while let Some(candidate) = translated.peek() {
        texts.push(candidate.text().to_string());
        translated.next();
    }
    assert_eq!(texts, ["你", "你", "你好", "你号"]);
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
