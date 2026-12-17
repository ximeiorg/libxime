use std::sync::Arc;

use config::Config;
use engine::candidate::SimpleCandidate;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::processor::Processor;
use gears::{AsciiComposer, ExpressEditor, Selector, Speller};

fn context_with_candidate(text: &str) -> Context {
    let mut context = Context::new();
    context
        .ensure_menu()
        .add_candidate(Arc::new(SimpleCandidate::new("phrase", 0, 2, text)));
    context
}

#[test]
fn speller_appends_alphabet_keys() {
    let mut context = Context::new();
    let config = Config::default();
    let mut speller = Speller;
    let result = speller.process_key(&KeyEvent::new(u32::from(b'n'), 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Accepted);
    assert_eq!(context.input(), "n");
}

#[test]
fn selector_requests_commit_of_candidate() {
    let mut context = context_with_candidate("你");
    let config = Config::default();
    let mut selector = Selector;
    let result = selector.process_key(&KeyEvent::new(u32::from(b'1'), 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Accepted);
    assert_eq!(
        context.take_pending_commit(),
        Some(("你".to_string(), "phrase".to_string()))
    );
}

#[test]
fn editor_backspace_pops_input() {
    let mut context = Context::new();
    context.set_input("ni");
    let config = Config::default();
    let mut editor = ExpressEditor::default();
    let result = editor.process_key(&KeyEvent::new(0xff08, 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Accepted);
    assert_eq!(context.input(), "n");
}

#[test]
fn ascii_composer_rejects_empty_inline_ascii() {
    let mut context = Context::new();
    context.set_option("ascii_mode", true);
    let config = Config::default();
    let mut composer = AsciiComposer::default();
    let result = composer.process_key(&KeyEvent::new(u32::from(b'a'), 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Rejected);
}

#[test]
fn key_binder_sends_page_up() {
    let mut context = context_with_candidate("你");
    context.set_input("ni");
    let config = Config::from_yaml_str(
        "key_binder:\n  bindings:\n    - { when: has_menu, accept: minus, send: Page_Up }\n",
    )
    .unwrap();
    let mut binder = gears::KeyBinder;
    let result = binder.process_key(&KeyEvent::new(u32::from(b'-'), 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Accepted);
    let queued = context.take_pending_synthetic_keys();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].0.keycode(), 0xff55);
}

#[test]
fn recognizer_consumes_pattern_prefix() {
    let mut context = Context::new();
    let config = Config::from_yaml_str("recognizer:\n  patterns:\n    sym: \"^/.*$\"\n").unwrap();
    let mut recognizer = gears::Recognizer;
    let result = recognizer.process_key(&KeyEvent::new(u32::from(b'/'), 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Accepted);
    assert_eq!(context.input(), "/");
}

#[test]
fn matcher_supports_lookahead_patterns() {
    use engine::segmentor::Segmentor;
    let config =
        Config::from_yaml_str("recognizer:\n  patterns:\n    url: \"^https?://(?!bad).*$\"\n")
            .unwrap();
    let mut matcher = gears::MatcherWithConfig::from_config(&config);
    let mut segmentation = engine::segmentation::Segmentation::new();
    segmentation.reset("https://good.example");
    assert!(matcher.proceed(&mut segmentation, &Context::new()));
    assert!(
        segmentation
            .segments()
            .iter()
            .any(|segment| segment.has_tag("url"))
    );
}

#[test]
fn ascii_switch_key_clear_on_shift_tap() {
    let mut config = Config::default();
    config.set_string("ascii_composer/switch_key/Shift_L", "clear");
    let mut context = Context::new();
    context.set_input("ni");
    let mut composer = AsciiComposer::default();
    let press = KeyEvent::new(0xffe1, 0);
    assert_eq!(
        composer.process_key(&press, &mut context, &config),
        engine::processor::ProcessResult::Noop
    );
    let mut release = KeyEvent::new(0xffe1, 0);
    release.set_modifier(engine::key_table::RELEASE_MASK);
    assert_eq!(
        composer.process_key(&release, &mut context, &config),
        engine::processor::ProcessResult::Noop
    );
    assert!(context.input().is_empty());
    assert!(context.get_option("ascii_mode"));
}

#[test]
fn ascii_switch_key_commit_code_on_shift_tap() {
    let mut config = Config::default();
    config.set_string("ascii_composer/switch_key/Shift_L", "commit_code");
    let mut context = Context::new();
    context.set_input("ni");
    let mut composer = AsciiComposer::default();
    let press = KeyEvent::new(0xffe1, 0);
    composer.process_key(&press, &mut context, &config);
    let mut release = KeyEvent::new(0xffe1, 0);
    release.set_modifier(engine::key_table::RELEASE_MASK);
    composer.process_key(&release, &mut context, &config);
    assert_eq!(
        context.take_pending_commit(),
        Some(("ni".to_string(), "raw".to_string()))
    );
}

#[test]
fn ascii_inline_uppercase_enters_inline_and_space_commits() {
    let mut config = Config::default();
    config.set_bool("ascii_composer/inline_uppercase", true);
    let mut context = Context::new();
    let mut composer = AsciiComposer::default();
    let upper = KeyEvent::new(u32::from(b'A'), 1 << 0);
    assert_eq!(
        composer.process_key(&upper, &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.input(), "A");
    assert!(context.get_option("ascii_mode"));
    let space = KeyEvent::new(0x20, 0);
    assert_eq!(
        composer.process_key(&space, &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(
        context.take_pending_commit(),
        Some(("A ".to_string(), "raw".to_string()))
    );
    assert!(!context.get_option("ascii_mode"));
}

#[test]
fn ascii_switch_inline_ascii_restores_cached_input() {
    let mut config = Config::default();
    config.set_string("ascii_composer/switch_key/Shift_L", "inline_ascii");
    let mut context = Context::new();
    context.set_input("ni");
    let mut composer = AsciiComposer::default();
    for ch in *b"ni" {
        composer.process_key(&KeyEvent::new(u32::from(ch), 0), &mut context, &config);
    }
    composer.process_key(&KeyEvent::new(0xffe1, 0), &mut context, &config);
    let mut release = KeyEvent::new(0xffe1, 0);
    release.set_modifier(engine::key_table::RELEASE_MASK);
    composer.process_key(&release, &mut context, &config);
    assert!(context.get_option("ascii_mode"));
    composer.process_key(&KeyEvent::new(0xffe1, 0), &mut context, &config);
    composer.process_key(&release, &mut context, &config);
    assert_eq!(context.input(), "ni");
    assert!(!context.get_option("ascii_mode"));
}

#[test]
fn editor_moves_caret_and_deletes_at_position() {
    let mut context = Context::new();
    context.set_input("ni");
    context.set_caret_pos(1);
    let config = Config::default();
    let mut editor = ExpressEditor::default();
    let result = editor.process_key(&KeyEvent::new(0xff08, 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Accepted);
    assert_eq!(context.input(), "i");
    assert_eq!(context.caret_pos(), 0);
    let result = editor.process_key(&KeyEvent::new(0xff53, 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Accepted);
    assert_eq!(context.caret_pos(), 1);
    let result = editor.process_key(&KeyEvent::new(0xff9f, 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Noop);
}

#[test]
fn navigator_highlights_candidates_with_arrows() {
    let mut context = context_with_candidate("甲");
    context
        .ensure_menu()
        .add_candidate(Arc::new(SimpleCandidate::new("phrase", 0, 1, "乙")));
    let config = Config::default();
    let mut navigator = gears::Navigator;
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff53, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.highlighted_index(), 1);
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.highlighted_index(), 0);
}

#[test]
fn speller_rejects_non_initial_after_syllable_boundary() {
    let mut config = Config::default();
    config.set_string("speller/initials", "zcs");
    config.set_string("speller/finals", "aeiou");
    let mut context = Context::new();
    let mut speller = Speller;
    // 开头必须是声母。
    assert_eq!(
        speller.process_key(&KeyEvent::new(u32::from(b'b'), 0), &mut context, &config),
        engine::processor::ProcessResult::Noop
    );
    assert!(context.input().is_empty());
    assert_eq!(
        speller.process_key(&KeyEvent::new(u32::from(b'z'), 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(
        speller.process_key(&KeyEvent::new(u32::from(b'b'), 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.input(), "zb");
}

#[test]
fn speller_use_space_appends_space() {
    let mut config = Config::default();
    config.set_bool("speller/use_space", true);
    let mut context = Context::new();
    context.set_input("a");
    let mut speller = Speller;
    assert_eq!(
        speller.process_key(&KeyEvent::new(0x20, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.input(), "a ");
}

#[test]
fn editor_ctrl_arrows_jump_between_syllables() {
    let mut context = Context::new();
    context.set_input("nihao");
    context.set_syllable_spans(vec![(0, 2), (2, 5)]);
    context.set_caret_pos(5);
    let config = Config::default();
    let mut editor = ExpressEditor::default();
    assert_eq!(
        editor.process_key(
            &KeyEvent::new(0xff51, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 2);
    assert_eq!(
        editor.process_key(
            &KeyEvent::new(0xff08, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.input(), "hao");
}

#[test]
fn navigator_vertical_uses_up_down_and_moves_caret() {
    let mut context = context_with_candidate("甲");
    context
        .ensure_menu()
        .add_candidate(Arc::new(SimpleCandidate::new("phrase", 0, 1, "乙")));
    context.set_option("_vertical", true);
    let config = Config::default();
    let mut navigator = gears::Navigator;
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff54, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.highlighted_index(), 1);
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff52, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.highlighted_index(), 0);
    context.set_input("nihao");
    context.set_caret_pos(5);
    context.set_syllable_spans(vec![(0, 2), (2, 5)]);
    assert_eq!(
        navigator.process_key(
            &KeyEvent::new(0xff51, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 2);
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff50, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 0);
}

#[test]
fn navigator_uses_segment_spans_for_syllable_jump() {
    use engine::segmentation::Segment;
    use engine::spans::Spans;

    let mut context = Context::new();
    context.set_input("nihao");
    let mut segment = Segment::new(0, 5);
    segment.spans = Spans::from_vertices(vec![0, 2, 5]);
    context.composition_mut().segments_mut().push(segment);
    context.set_caret_pos(5);
    let config = Config::default();
    let mut navigator = gears::Navigator;
    assert_eq!(
        navigator.process_key(
            &KeyEvent::new(0xff51, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 2);
}
