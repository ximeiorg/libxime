use config::Config;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::key_table::RELEASE_MASK;
use engine::processor::Processor;
use gears::ChordComposer;

fn config() -> Config {
    Config::from_yaml_str(
        r#"
chord_composer:
  alphabet: "asdf"
  finish_chord_on_first_key_release: true
  bindings:
    Return: commit_raw_input
  output_format:
    - "xlit/abcdefghijklmnopqrstuvwxyz/ABCDEFGHIJKLMNOPQRSTUVWXYZ/"
"#,
    )
    .unwrap()
}

#[test]
fn chording_keys_produce_output() {
    let mut composer = ChordComposer::from_config(&config());
    let mut context = Context::new();
    let config = config();
    assert_eq!(
        composer.process_key(&KeyEvent::new('a' as u32, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert!(context.get_option("_chord_typing"));
    assert_eq!(
        composer.process_key(&KeyEvent::new('s' as u32, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(
        composer.process_key(
            &KeyEvent::new('a' as u32, RELEASE_MASK),
            &mut context,
            &config
        ),
        engine::processor::ProcessResult::Accepted
    );
    let synthetic = context.take_pending_synthetic_keys();
    assert_eq!(synthetic.len(), 2);
    assert_eq!(synthetic[0].1.as_deref(), Some("A"));
    assert_eq!(synthetic[1].1.as_deref(), Some("S"));
    assert_eq!(context.take_pending_commit(), None);
}

#[test]
fn unhandled_printable_key_clears_raw_sequence() {
    let mut composer = ChordComposer::from_config(&config());
    let mut context = Context::new();
    let config = config();
    let _ = composer.process_key(&KeyEvent::new('a' as u32, 0), &mut context, &config);
    context.notify_unhandled_key(&KeyEvent::new('x' as u32, 0));
    let _ = composer.process_key(&KeyEvent::new(0xff0d, 0), &mut context, &config);
    assert_eq!(context.take_pending_commit(), None);
}

#[test]
fn commit_raw_input_binding_commits_buffer() {
    let mut composer = ChordComposer::from_config(&config());
    let mut context = Context::new();
    let config = config();
    // `f` is a chording key but without a chord partner it is still consumed;
    // simulate a raw key by directly typing an ASCII key outside alphabet.
    let _ = composer.process_key(&KeyEvent::new('x' as u32, 0), &mut context, &config);
    assert_eq!(
        composer.process_key(&KeyEvent::new(0xff0d, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    assert_eq!(
        context.take_pending_commit(),
        Some(("x".to_string(), "raw".to_string()))
    );
}
