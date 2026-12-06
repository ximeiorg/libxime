//! 移植自 `librime/test/streaming_chord_test.cc`。

use std::thread;
use std::time::Duration;

use config::{ConfigItem, ConfigList, ConfigValue};
use engine::engine::Engine;
use engine::key_event::KeyEvent;
use engine::key_table::{RELEASE_MASK, keycode_by_name};
use gears::chord_processor::StreamingChordProcessor;

fn key(name: &str) -> KeyEvent {
    KeyEvent::new(keycode_by_name(name), 0)
}

fn make_engine() -> Engine {
    let mut engine = Engine::create();
    {
        let schema = engine.schema_mut();
        let config = schema.config_mut();
        config.set_string("schema/schema_id", "test_chord");
        config.set_string("streaming_chord/initial_keys", "S");
        config.set_string("streaming_chord/final_keys", "YAU");
        config.set_int("streaming_chord/chord_duration_ms", 60);
        config.set_int("streaming_chord/chord_timeout_ms", 120);
        config.set_string("streaming_chord/delimiter", "'");
        config.set_string("streaming_chord/key_map/s", "S");
        config.set_string("streaming_chord/key_map/semicolon", "Y");
        config.set_string("streaming_chord/key_map/space", "A");
        config.set_string("streaming_chord/key_map/u", "U");
        let mut list = ConfigList::new();
        list.push(ConfigValue::String("streaming_chord_processor".to_string()));
        config.set_item("engine/processors", ConfigItem::List(list));
    }
    engine.register_processor(
        "streaming_chord_processor",
        std::sync::Arc::new(|| Box::new(StreamingChordProcessor::new())),
    );
    engine.apply_schema();
    engine
}

#[test]
fn solo_tap_with_release_semicolon() {
    let mut engine = make_engine();
    assert!(engine.process_key(&key("semicolon")));
    assert!(engine.context().input().is_empty());
    assert!(!engine.context().composition().is_empty());
    assert_eq!(
        engine
            .context()
            .composition()
            .segments()
            .last()
            .unwrap()
            .prompt,
        "[;]"
    );

    let mut release = key("semicolon");
    release.set_modifier(RELEASE_MASK);
    assert!(engine.process_key(&release));
    assert!(engine.context().input().is_empty());
    assert!(engine.context().composition().is_empty());
    let queued = engine.context_mut().take_pending_synthetic_keys();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].0.keycode(), keycode_by_name("semicolon"));
    assert_eq!(queued[0].1.as_deref(), Some(";"));
}

#[test]
fn solo_tap_without_release_streaming_replay() {
    let mut engine = make_engine();
    assert!(engine.process_key(&key("semicolon")));
    thread::sleep(Duration::from_millis(70));
    assert!(engine.process_key(&key("s")));
    let queued = engine.context_mut().take_pending_synthetic_keys();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].1.as_deref(), Some(";"));
    assert_eq!(engine.context().input(), "S");
}

#[test]
fn forward_chord_tone() {
    let mut engine = make_engine();
    assert!(engine.process_key(&key("s")));
    assert_eq!(engine.context().input(), "S");
    assert!(engine.process_key(&key("semicolon")));
    assert_eq!(engine.context().input(), "SY");
}

#[test]
fn reverse_chord_tone_with_pending_recovery() {
    let mut engine = make_engine();
    assert!(engine.process_key(&key("semicolon")));
    assert_eq!(
        engine
            .context()
            .composition()
            .segments()
            .last()
            .unwrap()
            .prompt,
        "[;]"
    );
    assert!(engine.process_key(&key("s")));
    assert_eq!(engine.context().input(), "YS");
}

#[test]
fn unmapped_key_bypasses_dual_role() {
    let mut engine = make_engine();
    assert!(!engine.process_key(&KeyEvent::new(keycode_by_name("Tab"), 0)));
    assert!(engine.context().composition().is_empty());
}

#[test]
fn double_tap_space_commits_and_swallows_second() {
    let mut engine = make_engine();
    assert!(engine.process_key(&key("space")));
    assert_eq!(
        engine
            .context()
            .composition()
            .segments()
            .last()
            .unwrap()
            .prompt,
        "␣"
    );
    thread::sleep(Duration::from_millis(150));
    assert!(engine.process_key(&key("space")));
    let queued = engine.context_mut().take_pending_synthetic_keys();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].1.as_deref(), Some(" "));
    thread::sleep(Duration::from_millis(150));
    assert!(engine.process_key(&key("s")));
    assert_eq!(engine.context().input(), "S");
    assert!(
        engine
            .context_mut()
            .take_pending_synthetic_keys()
            .is_empty()
    );
}

#[test]
fn timeout_before_chord_inserts_delimiter() {
    let mut engine = make_engine();
    assert!(engine.process_key(&key("s")));
    assert_eq!(engine.context().input(), "S");
    thread::sleep(Duration::from_millis(150));
    assert!(engine.process_key(&key("space")));
    assert_eq!(
        engine
            .context()
            .composition()
            .segments()
            .last()
            .unwrap()
            .prompt,
        "␣"
    );
    assert_eq!(engine.context().input(), "S");
    assert!(engine.process_key(&key("u")));
    assert_eq!(engine.context().input(), "S'AU");
}

#[test]
fn backspace_cancels_pending_solo_key_without_replaying() {
    let mut engine = make_engine();
    assert!(engine.process_key(&key("s")));
    assert_eq!(engine.context().input(), "S");
    thread::sleep(Duration::from_millis(150));
    assert!(engine.process_key(&key("space")));
    assert_eq!(
        engine
            .context()
            .composition()
            .segments()
            .last()
            .unwrap()
            .prompt,
        "␣"
    );
    assert!(engine.process_key(&key("BackSpace")));
    assert!(engine.context().commit_history().is_empty());
    assert!(
        engine
            .context_mut()
            .take_pending_synthetic_keys()
            .is_empty()
    );
    assert_eq!(engine.context().input(), "S");
    assert!(engine.context().composition().is_empty());
}
