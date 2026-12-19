use engine::context::Context;

#[test]
fn unhandled_key_notifier_connect_and_disconnect() {
    use std::sync::{Arc, atomic::AtomicUsize, atomic::Ordering};
    let mut context = engine::context::Context::new();
    let count = Arc::new(AtomicUsize::new(0));
    let callback_count = Arc::clone(&count);
    let id = context.connect_unhandled_key(move |_ctx, _key| {
        callback_count.fetch_add(1, Ordering::SeqCst);
    });
    let key = engine::key_event::KeyEvent::new(0xff08, 0);
    context.notify_unhandled_key(&key);
    assert_eq!(count.load(Ordering::SeqCst), 1);
    context.disconnect_unhandled_key(id);
    context.notify_unhandled_key(&key);
    assert_eq!(count.load(Ordering::SeqCst), 1);
}

#[test]
fn update_notifier_fires_on_input_and_composition() {
    use std::sync::{Arc, atomic::AtomicUsize, atomic::Ordering};
    let mut context = engine::context::Context::new();
    let count = Arc::new(AtomicUsize::new(0));
    let callback_count = Arc::clone(&count);
    context.connect_update(move |ctx| {
        assert!(ctx.input() == "ni" || ctx.input().is_empty());
        callback_count.fetch_add(1, Ordering::SeqCst);
    });
    context.set_input("ni");
    assert_eq!(count.load(Ordering::SeqCst), 1);
    context.set_input("");
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[test]
fn caret_inserts_and_deletes_at_position() {
    let mut context = Context::new();
    context.set_input("ni");
    context.set_caret_pos(1);
    context.push_input("a");
    assert_eq!(context.input(), "nai");
    assert_eq!(context.caret_pos(), 2);
    assert!(context.pop_input(1));
    assert_eq!(context.input(), "ni");
    assert_eq!(context.caret_pos(), 1);
    assert!(context.delete_input(1));
    assert_eq!(context.input(), "n");
    assert_eq!(context.caret_pos(), 1);
}

#[test]
fn highlight_clamps_to_candidate_count() {
    let mut context = Context::new();
    let menu = context.ensure_menu();
    for text in ["a", "b", "c"] {
        menu.add_candidate(std::sync::Arc::new(
            engine::candidate::SimpleCandidate::new("phrase", 0, 1, text),
        ));
    }
    assert!(context.highlight(1));
    assert_eq!(context.highlighted_index(), 1);
    context.highlight(99);
    assert_eq!(context.highlighted_index(), 2);
}

#[test]
fn highlight_silent_updates_segment_without_update_notification() {
    let mut context = Context::new();
    let menu = context.ensure_menu();
    for text in ["a", "b", "c"] {
        menu.add_candidate(std::sync::Arc::new(
            engine::candidate::SimpleCandidate::new("phrase", 0, 1, text),
        ));
    }
    context.composition_mut().reset("a");
    let mut segment = engine::segmentation::Segment::new(0, 1);
    segment.selected_index = 0;
    context.composition_mut().segments_mut().push(segment);
    let serial = context.update_serial();
    assert!(context.highlight_silent(2));
    assert_eq!(context.highlighted_index(), 2);
    assert_eq!(context.update_serial(), serial);
    assert_eq!(context.composition().segments()[0].selected_index, 2);
}

#[test]
fn context_byte_positions_and_methods() {
    use std::cell::RefCell;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use engine::candidate::SimpleCandidate;
    use engine::menu::Menu;
    use engine::segmentation::{Segment, SegmentStatus};
    use engine::translation::UniqueTranslation;

    let mut context = Context::new();
    assert_eq!(context.composition_epoch(), 1);

    context.set_input("你好");
    assert_eq!(context.caret_pos(), 6);
    context.set_caret_pos(3);
    context.push_input("a");
    assert_eq!(context.input(), "你a好");
    assert_eq!(context.caret_pos(), 4);
    assert!(context.pop_input(1));
    assert_eq!(context.input(), "你好");
    assert_eq!(context.caret_pos(), 3);
    assert!(context.delete_input(3));
    assert_eq!(context.input(), "你");
    assert_eq!(context.caret_pos(), 3);
    // 非字符边界回退到字符起点。
    context.set_input("你好");
    context.set_caret_pos(2);
    assert_eq!(context.caret_pos(), 0);

    let property_notifications = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&property_notifications);
    context.connect_property(move |_ctx, property| {
        assert!(property == "_foo" || property == "foo");
        counter.fetch_add(1, Ordering::SeqCst);
    });
    context.set_property("_foo", "1");
    context.set_property("foo", "2");
    assert_eq!(context.get_property("foo"), "2");
    assert_eq!(context.properties().len(), 2);
    assert_eq!(property_notifications.load(Ordering::SeqCst), 2);
    context.clear_transient_options();
    assert_eq!(context.get_property("_foo"), "");
    assert_eq!(context.get_property("foo"), "2");

    let select_notifications = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&select_notifications);
    context.connect_select(move |_ctx| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    context.set_input("abc");
    let mut menu = Menu::new();
    for text in ["A", "B", "C"] {
        menu.add_translation(Box::new(UniqueTranslation::new(Some(Arc::new(
            SimpleCandidate::new("test", 0, 3, text),
        )))));
    }
    let mut segment = Segment::new(0, 3);
    segment.menu = Some(RefCell::new(menu));
    segment.status = SegmentStatus::Guess;
    context.composition_mut().segments_mut().push(segment);

    assert!(context.get_selected_candidate().is_some());
    assert!(context.select(1));
    assert_eq!(context.highlighted_index(), 1);
    assert_eq!(
        context.composition().back().map(|seg| seg.status),
        Some(SegmentStatus::Selected)
    );
    assert_eq!(
        context.composition().back().map(|seg| seg.selected_index),
        Some(1)
    );
    assert_eq!(select_notifications.load(Ordering::SeqCst), 1);

    context.begin_editing();
    assert!(
        context
            .composition()
            .back()
            .is_some_and(|seg| seg.has_tag("selected_before_editing"))
    );
    assert!(!context.reopen_previous_selection());

    // 刷新未确认组合：移除 Guess 段并补一个空尾段。
    let mut composition = engine::segmentation::Segmentation::new();
    composition.segments_mut().push(Segment::new(0, 1));
    composition.segments_mut().push(Segment::new(1, 2));
    *context.composition_mut() = composition;
    assert!(context.clear_non_confirmed_composition());
    assert_eq!(context.composition().len(), 0);
}

#[test]
fn notifier_family_tracks_events() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mut context = Context::new();
    let select = Arc::new(AtomicUsize::new(0));
    let commit = Arc::new(AtomicUsize::new(0));
    let delete = Arc::new(AtomicUsize::new(0));
    let option = Arc::new(AtomicUsize::new(0));
    context.connect_select({
        let counter = Arc::clone(&select);
        move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    });
    context.connect_commit({
        let counter = Arc::clone(&commit);
        move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    });
    context.connect_delete({
        let counter = Arc::clone(&delete);
        move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    });
    context.connect_option({
        let counter = Arc::clone(&option);
        move |_, _| {
            counter.fetch_add(1, Ordering::SeqCst);
        }
    });
    context.notify_select();
    context.notify_commit();
    context.notify_delete();
    context.set_option("simplification", true);
    context.set_option("simplification", true);
    assert_eq!(select.load(Ordering::SeqCst), 1);
    assert_eq!(commit.load(Ordering::SeqCst), 1);
    assert_eq!(delete.load(Ordering::SeqCst), 1);
    // 不做值比较，重复设置同值也会发 option 通知。
    assert_eq!(option.load(Ordering::SeqCst), 2);
}

#[test]
fn segment_spans_track_phrase_candidate_and_bounds() {
    use engine::candidate::{PhraseCandidate, PhraseEntry, StaticSpansSyllabifier};
    use engine::menu::Menu;
    use engine::segmentation::{Segment, SegmentStatus};
    use engine::spans::Spans;
    use engine::translation::UniqueTranslation;
    use std::cell::RefCell;
    use std::sync::Arc;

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
    menu.add_translation(Box::new(UniqueTranslation::new(Some(phrase))));
    let mut segment = Segment::new(0, 5);
    segment.status = SegmentStatus::Guess;
    segment.menu = Some(RefCell::new(menu));
    segment.refresh_spans();
    assert_eq!(segment.spans.vertices(), &[0, 2, 5]);
    assert_eq!(segment.effective_spans().vertices(), &[0, 2, 5]);
    context.composition_mut().segments_mut().push(segment);

    let spans = context.spans();
    assert_eq!(spans.vertices(), &[0, 2, 5]);
    assert_eq!(spans.previous_stop(5), 2);
    assert_eq!(spans.next_stop(2), 5);

    let mut cleared = Segment::new(0, 2);
    cleared.spans.add_span(0, 2);
    cleared.clear();
    assert!(cleared.spans.is_empty());
    assert!(cleared.effective_spans().vertices() == [0, 2]);
}
