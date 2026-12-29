use config::Config;
use engine::context::Context;
use engine::key_event::KeyEvent;
use engine::processor::Processor;
use plugin_t9::T9Processor;

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn test_config() -> Config {
    Config::from_yaml_str("engine:\n  translators:\n    - script_translator\n").expect("config")
}

#[test]
fn digits_accumulate_and_separator_inserts_delimiter() {
    let _guard = LOCK.lock().unwrap();
    plugin_t9::processor::reset_shared_state();
    let mut context = Context::new();
    let config = test_config();
    let mut processor = T9Processor::new();
    for digit in *b"54" {
        assert_eq!(
            processor.process_key(&KeyEvent::new(u32::from(digit), 0), &mut context, &config),
            engine::processor::ProcessResult::Accepted
        );
        assert!(plugin_t9::processor::flush_rime_input(&mut context));
        assert!(!plugin_t9::processor::flush_rime_input(&mut context));
    }
    // 先 flush 后 Context 才收到 set_input（异步 flush 模型）。
    assert_eq!(context.input(), "54");
    assert_eq!(
        processor.process_key(&KeyEvent::new(u32::from(b'1'), 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    plugin_t9::processor::flush_rime_input(&mut context);
    assert_eq!(context.input(), "54'");
}

#[test]
fn backspace_removes_last_digit() {
    let _guard = LOCK.lock().unwrap();
    plugin_t9::processor::reset_shared_state();
    let mut context = Context::new();
    let config = test_config();
    let mut processor = T9Processor::new();
    for digit in *b"54" {
        processor.process_key(&KeyEvent::new(u32::from(digit), 0), &mut context, &config);
        plugin_t9::processor::flush_rime_input(&mut context);
    }
    assert_eq!(
        processor.process_key(&KeyEvent::new(0xff08, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    plugin_t9::processor::flush_rime_input(&mut context);
    assert_eq!(context.input(), "5");
    processor.process_key(&KeyEvent::new(0xff08, 0), &mut context, &config);
    plugin_t9::processor::flush_rime_input(&mut context);
    assert_eq!(context.input(), "");
}

#[test]
fn non_digit_keys_pass_through() {
    let _guard = LOCK.lock().unwrap();
    plugin_t9::processor::reset_shared_state();
    let mut context = Context::new();
    let config = test_config();
    let mut processor = T9Processor::new();
    assert_eq!(
        processor.process_key(&KeyEvent::new(u32::from(b'a'), 0), &mut context, &config),
        engine::processor::ProcessResult::Noop
    );
    assert!(context.input().is_empty());
}

#[test]
fn direct_selection_consumes_leading_digits() {
    let _guard = LOCK.lock().unwrap();
    plugin_t9::processor::reset_shared_state();
    let mut context = Context::new();
    let config = test_config();
    let mut processor = T9Processor::new();
    for digit in *b"546" {
        processor.process_key(&KeyEvent::new(u32::from(digit), 0), &mut context, &config);
    }
    let input = plugin_t9::processor::select_pinyin_direct("ji", 2).expect("selection");
    assert!(input.contains("ji"), "{input}");
    assert_eq!(plugin_t9::processor::remaining_digits(), "ji'6");
}

#[test]
fn right_commit_consumes_matching_digits() {
    let _guard = LOCK.lock().unwrap();
    plugin_t9::processor::reset_shared_state();
    let mut context = Context::new();
    let config = test_config();
    let mut processor = T9Processor::new();
    for digit in *b"54" {
        processor.process_key(&KeyEvent::new(u32::from(digit), 0), &mut context, &config);
    }
    let result = plugin_t9::processor::right_commit("ji", 1, -1);
    assert!(result.is_some());
}

#[test]
fn backspace_undoes_left_selection_before_digits() {
    let _guard = LOCK.lock().unwrap();
    plugin_t9::processor::reset_shared_state();
    let mut context = Context::new();
    let config = test_config();
    let mut processor = T9Processor::new();
    for digit in *b"546" {
        processor.process_key(&KeyEvent::new(u32::from(digit), 0), &mut context, &config);
    }
    plugin_t9::processor::select_pinyin_direct("ji", 2).expect("selection");
    assert_eq!(plugin_t9::processor::remaining_digits(), "ji'6");
    assert_eq!(
        processor.process_key(&KeyEvent::new(0xff08, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    // 撤销左选后恢复完整数字串。
    assert_eq!(plugin_t9::processor::remaining_digits(), "546");
}

#[test]
fn cross_round_state_sequence_stays_consistent() {
    let _guard = LOCK.lock().unwrap();
    plugin_t9::processor::reset_shared_state();
    let mut context = Context::new();
    let config = test_config();
    let mut processor = T9Processor::new();
    for digit in *b"546" {
        assert_eq!(
            processor.process_key(&KeyEvent::new(u32::from(digit), 0), &mut context, &config),
            engine::processor::ProcessResult::Accepted
        );
        plugin_t9::processor::flush_rime_input(&mut context);
    }
    assert_eq!(context.input(), "546");
    assert_eq!(
        processor.process_key(&KeyEvent::new(u32::from(b'1'), 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    plugin_t9::processor::flush_rime_input(&mut context);
    assert_eq!(context.input(), "546'");
    assert_eq!(
        processor.process_key(&KeyEvent::new(0xff08, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    plugin_t9::processor::flush_rime_input(&mut context);
    assert_eq!(context.input(), "546");
    let input = plugin_t9::processor::select_pinyin_direct("ji", 2).expect("左选");
    assert_eq!(input, "ji'6");
    assert_eq!(plugin_t9::processor::remaining_digits(), "ji'6");
    assert!(plugin_t9::processor::panel_state_string().starts_with("SELECTION"));
    assert_eq!(
        processor.process_key(&KeyEvent::new(0xff08, 0), &mut context, &config),
        engine::processor::ProcessResult::Accepted
    );
    plugin_t9::processor::flush_rime_input(&mut context);
    assert_eq!(plugin_t9::processor::remaining_digits(), "546");
}
