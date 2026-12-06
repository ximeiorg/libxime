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
    // 重复设置同值不触发 option notifier。
    assert_eq!(option.load(Ordering::SeqCst), 1);
}
