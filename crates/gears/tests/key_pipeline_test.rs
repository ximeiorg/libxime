use std::sync::Arc;

use config::Config;
use engine::candidate::SimpleCandidate;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::processor::Processor;
use engine::segmentation::Segment;
use gears::{AsciiComposer, ExpressEditor, Navigator, Selector, Speller};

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
    let mut binder = gears::KeyBinder::default();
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
    // C++ Editor 不处理方向键：光标右移由 Navigator 负责。
    let mut navigator = Navigator::default();
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff53, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 1);
    let result = editor.process_key(&KeyEvent::new(0xff9f, 0), &mut context, &config);
    assert_eq!(result, engine::processor::ProcessResult::Noop);
}

#[test]
fn selector_highlights_candidates_with_arrows_in_linear_layout() {
    let mut context = context_with_candidate("甲");
    // C++ Selector 键位只在 linear 布局绑定 Left/Right（stacked 直达
    // Navigator 移光标）。
    context.set_option("_linear", true);
    context
        .ensure_menu()
        .add_candidate(Arc::new(SimpleCandidate::new("phrase", 0, 1, "乙")));
    let config = Config::default();
    let mut selector = Selector;
    assert_eq!(
        selector.process_key(&KeyEvent::new(0xff53, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.highlighted_index(), 1);
    assert_eq!(
        selector.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.highlighted_index(), 0);
}

#[test]
fn navigator_arrows_move_caret_in_stacked_layout() {
    let mut context = Context::new();
    context.set_input("ni");
    context.set_caret_pos(2);
    let config = Config::default();
    let mut navigator = gears::Navigator::default();
    // stacked：Selector 不绑 Left/Right，Navigator 逐字符移光标并发 update。
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 1);
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 0);
    let serial = context.update_serial();
    // 首切分点再 Left：不动也不发 update，仍消费按键。
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 0);
    assert_eq!(context.update_serial(), serial);
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff53, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 1);
}

#[test]
fn navigator_syllable_jump_position_before_delimiter() {
    let mut context = Context::new();
    context.set_input("ni'hao");
    {
        let comp = context.composition_mut();
        comp.reset("ni'hao");
        comp.add_segment(Segment::new(0, 2));
        comp.forward();
        comp.add_segment(Segment::new(2, 3));
        comp.forward();
        comp.add_segment(Segment::new(3, 6));
    }
    context.set_caret_pos(6);
    let mut config = Config::default();
    config.set_string("speller/delimiter", " '");
    let mut navigator = gears::Navigator::default();
    // 默认 after_delimiter：Ctrl+Left 跳到分隔符后的音节起点 3。
    assert_eq!(
        navigator.process_key(
            &KeyEvent::new(0xff51, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 3);
    // before_delimiter：落点回退到分隔符之前 2。
    context.set_caret_pos(6);
    config.set_string("navigator/syllable_jump_position", "before_delimiter");
    assert_eq!(
        navigator.process_key(
            &KeyEvent::new(0xff51, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 2);
    // Ctrl+Right 走 JumpRight：从分隔符前越过到下一停点 6。
    assert_eq!(
        navigator.process_key(
            &KeyEvent::new(0xff53, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 6);
}

#[test]
fn navigator_left_jumps_between_syllable_spans() {
    let mut context = Context::new();
    context.set_input("nihao");
    {
        let comp = context.composition_mut();
        comp.reset("nihao");
        comp.add_segment(Segment::new(0, 2));
        comp.forward();
        comp.add_segment(Segment::new(2, 5));
    }
    context.set_caret_pos(5);
    let config = Config::default();
    let mut navigator = gears::Navigator::default();
    // 多段且 caret 落在顶点：按切分点跳转而非逐字符。
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 2);
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 0);
    // 首个切分点再 Left：迴转到结尾前的上一个停点。
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 2);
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
    config.set_string("speller/delimiter", " '");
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
fn speller_use_space_still_requires_space_in_delimiter() {
    let mut config = Config::default();
    config.set_string("speller/delimiter", "'");
    config.set_bool("speller/use_space", true);
    let mut context = Context::new();
    context.set_input("a");
    let mut speller = Speller;
    assert_eq!(
        speller.process_key(&KeyEvent::new(0x20, 0), &mut context, &config),
        engine::processor::ProcessResult::Noop
    );
    assert_eq!(context.input(), "a");
}

#[test]
fn speller_expects_initial_at_current_segment_start() {
    let mut config = Config::default();
    config.set_string("speller/alphabet", "zb");
    config.set_string("speller/initials", "z");
    let mut context = Context::new();
    context.set_input("zb");
    context.set_caret_pos(2);
    context
        .composition_mut()
        .segments_mut()
        .push(engine::segmentation::Segment::new(2, 2));
    let mut speller = Speller;
    assert_eq!(
        speller.process_key(&KeyEvent::new(u32::from(b'b'), 0), &mut context, &config),
        engine::processor::ProcessResult::Noop
    );
    assert_eq!(context.input(), "zb");
    assert_eq!(
        speller.process_key(&KeyEvent::new(u32::from(b'z'), 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
}

#[test]
fn selector_keypad_digit_selects_candidate() {
    let config = Config::default();
    let mut context = Context::new();
    let menu = context.ensure_menu();
    for text in ["a", "b", "c"] {
        menu.add_candidate(std::sync::Arc::new(
            engine::candidate::SimpleCandidate::new("phrase", 0, 1, text),
        ));
    }
    let mut selector = Selector;
    assert_eq!(
        selector.process_key(&KeyEvent::new(0xffb2, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.take_pending_select_index(), Some(1));
}

#[test]
fn navigator_keypad_moves_caret_and_notifies_update() {
    let config = Config::default();
    let mut context = Context::new();
    context.set_input("ni");
    let serial = context.update_serial();
    let mut navigator = Navigator::default();
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff96, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 1);
    assert!(context.update_serial() > serial);
}

#[test]
fn editor_ctrl_arrows_jump_between_syllables() {
    use engine::candidate::{PhraseCandidate, PhraseEntry, StaticSpansSyllabifier};
    use engine::menu::Menu;
    use engine::segmentation::Segment;
    use engine::spans::Spans;

    let mut context = Context::new();
    context.set_input("nihao");
    let phrase = Arc::new(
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
    let mut menu = Menu::new();
    menu.add_candidate(phrase);
    let mut segment = Segment::new(0, 5);
    segment.menu = Some(std::cell::RefCell::new(menu));
    context.composition_mut().segments_mut().push(segment);
    context.set_caret_pos(5);
    let config = Config::default();
    // C++ Ctrl+Left 音节跳转归 Navigator；编辑器只处理 Ctrl+BackSpace。
    let mut navigator = Navigator::default();
    assert_eq!(
        navigator.process_key(
            &KeyEvent::new(0xff51, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 2);
    let mut editor = ExpressEditor::default();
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
fn editor_escape_clears_previous_segment() {
    use engine::segmentation::{Segment, SegmentStatus};

    let mut context = Context::new();
    context.set_input("nihao");
    let mut first = Segment::new(0, 2);
    first.status = SegmentStatus::Selected;
    let mut rest = Segment::new(2, 5);
    rest.status = SegmentStatus::Guess;
    context.composition_mut().segments_mut().push(first);
    context.composition_mut().segments_mut().push(rest);
    let config = Config::default();
    let mut editor = ExpressEditor::default();
    assert_eq!(
        editor.process_key(&KeyEvent::new(0xff1b, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    // `ClearPreviousSegment` 截到末段起点（选中段保留），不是整串清空；
    // 段结构交给下一次 Compose 重建。
    assert_eq!(context.input(), "ni");
}

#[test]
fn editor_toggle_selection_reopens_trailing_empty_segment() {
    use engine::segmentation::{Segment, SegmentStatus};

    let mut context = Context::new();
    context.set_input("ni");
    let mut selected = Segment::new(0, 2);
    selected.status = SegmentStatus::Confirmed;
    let mut trailing = Segment::new(2, 2);
    trailing.status = SegmentStatus::Void;
    context.composition_mut().segments_mut().push(selected);
    context.composition_mut().segments_mut().push(trailing);
    context.set_caret_pos(2);
    let mut config = Config::default();
    config.set_string("editor/bindings/Tab", "toggle_selection");
    let mut editor = ExpressEditor::default();
    assert_eq!(
        editor.process_key(&KeyEvent::new(0xff09, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.composition().len(), 1);
    assert_eq!(
        context.composition().segments()[0].status,
        SegmentStatus::Guess
    );
}

#[test]
fn editor_delete_candidate_requests_session_delete() {
    let mut context = Context::new();
    let config = Config::default();
    let mut editor = ExpressEditor::default();
    assert_eq!(
        editor.process_key(
            &KeyEvent::new(0xffff, engine::key_table::CONTROL_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    assert!(context.take_pending_delete_candidate());
}

#[test]
fn navigator_vertical_uses_up_down_and_moves_caret() {
    let mut context = context_with_candidate("甲");
    context
        .ensure_menu()
        .add_candidate(Arc::new(SimpleCandidate::new("phrase", 0, 1, "乙")));
    context.set_option("_vertical", true);
    let config = Config::default();
    // 竖排堆叠：Selector 绑 Right=PrevCandidate / Left=NextCandidate。
    let mut selector = Selector;
    assert_eq!(
        selector.process_key(&KeyEvent::new(0xff51, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.highlighted_index(), 1);
    // 竖排 Navigator：Down=Forward / Up=Rewind。
    context.set_input("nihao");
    {
        let comp = context.composition_mut();
        comp.reset("nihao");
        comp.add_segment(Segment::new(0, 2));
        comp.forward();
        comp.add_segment(Segment::new(2, 5));
    }
    context.set_caret_pos(5);
    let mut navigator = gears::Navigator::default();
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff54, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 2);
    assert_eq!(
        navigator.process_key(&KeyEvent::new(0xff52, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.caret_pos(), 0);
    context.set_caret_pos(5);
    // 竖排默认键位：Ctrl+Up = LeftBySyllable（Left/Right 归 Selector）。
    assert_eq!(
        navigator.process_key(
            &KeyEvent::new(0xff52, engine::key_table::CONTROL_MASK),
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
fn navigator_uses_segment_bounds_for_syllable_jump() {
    let mut context = Context::new();
    context.set_input("nihao");
    {
        let comp = context.composition_mut();
        comp.reset("nihao");
        comp.add_segment(Segment::new(0, 2));
        comp.forward();
        comp.add_segment(Segment::new(2, 5));
    }
    context.set_caret_pos(5);
    let config = Config::default();
    let mut navigator = gears::Navigator::default();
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

#[test]
fn speller_marks_selected_segment_before_editing() {
    use engine::segmentation::{Segment, SegmentStatus};

    let mut context = Context::new();
    context.set_input("ni");
    let mut segment = Segment::new(0, 2);
    segment.status = SegmentStatus::Selected;
    context.composition_mut().segments_mut().push(segment);
    let config = Config::default();
    let mut speller = Speller;
    assert_eq!(
        speller.process_key(&KeyEvent::new(u32::from(b'h'), 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(context.input(), "nih");
    assert!(
        context.composition().segments()[0].has_tag("selected_before_editing"),
        "Speller 编辑输入前应标记选中段"
    );
    // 被标记后 `ReopenPreviousSelection` 不再重开该选择。
    assert!(!context.reopen_previous_selection());
}
