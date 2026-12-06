//! 移植自 `librime/test/conditional_component_test.cc` 的 Processor 用例。
//! Translator/Filter/Segmentor 依赖完整 Engine 管道，暂未纳入。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use config::{Config, ConfigItem, ConfigList, ConfigMap, ConfigValue};
use engine::engine::Engine;
use engine::key_event::KeyEvent;
use engine::processor::{ProcessResult, Processor};

static CALLS: AtomicUsize = AtomicUsize::new(0);
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn lock_tests() -> MutexGuard<'static, ()> {
    TEST_LOCK.lock().expect("conditional test lock")
}

struct CountingProcessor;

impl Processor for CountingProcessor {
    fn process_key(
        &mut self,
        _key: &KeyEvent,
        _context: &mut engine::context::Context,
        _config: &Config,
    ) -> ProcessResult {
        CALLS.fetch_add(1, Ordering::SeqCst);
        ProcessResult::Noop
    }
}

fn key() -> KeyEvent {
    KeyEvent::new(0x61, 0)
}

fn setup() -> Engine {
    CALLS.store(0, Ordering::SeqCst);
    let mut engine = Engine::create();
    engine.register_processor(
        "test_counting_processor",
        Arc::new(|| Box::new(CountingProcessor)),
    );
    engine
}

fn set_component_list(config: &mut Config, path: &str, name: &str, when: Option<&str>) {
    let mut component = ConfigMap::new();
    component.insert("name", ConfigValue::String(name.to_string()));
    if let Some(when) = when {
        component.insert("when", ConfigValue::String(when.to_string()));
    }
    let mut list = ConfigList::new();
    list.push(component);
    config.set_item(path, ConfigItem::List(list));
}

fn set_combined_condition(
    config: &mut Config,
    path: &str,
    operation: &str,
    conditions: &[(&str, bool)],
) {
    let mut component = ConfigMap::new();
    component.insert(
        "name",
        ConfigValue::String("test_counting_processor".to_string()),
    );
    let mut condition_list = ConfigList::new();
    for (option, value) in conditions {
        let mut condition = ConfigMap::new();
        condition.insert("option", ConfigValue::String(option.to_string()));
        condition.insert("value", ConfigValue::Bool(*value));
        condition_list.push(condition);
    }
    let mut when = ConfigMap::new();
    when.insert(operation, condition_list);
    component.insert("when", when);
    let mut list = ConfigList::new();
    list.push(component);
    config.set_item(path, ConfigItem::List(list));
}

#[test]
fn processor_can_be_enabled_and_disabled_by_option() {
    let _guard = lock_tests();
    let mut engine = setup();
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/processors",
        "test_counting_processor",
        Some("option_0"),
    );
    engine.apply_schema();
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    engine.context_mut().set_option("option_0", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    engine.context_mut().set_option("option_0", false);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn negated_condition_is_supported() {
    let _guard = lock_tests();
    let mut engine = setup();
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/processors",
        "test_counting_processor",
        Some("!option_0"),
    );
    engine.apply_schema();
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    engine.context_mut().set_option("option_0", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

#[test]
fn all_condition_requires_every_option() {
    let _guard = lock_tests();
    let mut engine = setup();
    set_combined_condition(
        engine.schema_mut().config_mut(),
        "engine/processors",
        "all_of",
        &[("option_0", true), ("option_1", false)],
    );
    engine.apply_schema();
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    engine.context_mut().set_option("option_0", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    engine.context_mut().set_option("option_1", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    engine.context_mut().set_option("option_1", false);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);
}

#[test]
fn any_condition_requires_one_matching_option() {
    let _guard = lock_tests();
    let mut engine = setup();
    set_combined_condition(
        engine.schema_mut().config_mut(),
        "engine/processors",
        "any_of",
        &[("option_0", true), ("option_1", true)],
    );
    engine.apply_schema();
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    engine.context_mut().set_option("option_1", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    engine.context_mut().set_option("option_0", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);

    engine.context_mut().set_option("option_1", false);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 3);

    engine.context_mut().set_option("option_0", false);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 3);
}

#[test]
fn nested_conditions_and_none_of_are_supported() {
    let _guard = lock_tests();
    let mut engine = setup();
    let mut all_of = ConfigList::new();
    let mut option = ConfigMap::new();
    option.insert("option", ConfigValue::String("option_0".into()));
    option.insert("value", ConfigValue::Bool(true));
    all_of.push(option);
    all_of.push(ConfigValue::String("option_1".into()));
    let mut nested_all = ConfigMap::new();
    nested_all.insert("all_of", all_of);

    let mut none_of = ConfigList::new();
    none_of.push(ConfigValue::String("option_2".into()));
    let mut nested_none = ConfigMap::new();
    nested_none.insert("none_of", none_of);

    let mut any_of = ConfigList::new();
    any_of.push(nested_all);
    any_of.push(nested_none);
    let mut when = ConfigMap::new();
    when.insert("any_of", any_of);

    let mut component = ConfigMap::new();
    component.insert(
        "name",
        ConfigValue::String("test_counting_processor".into()),
    );
    component.insert("when", when);
    let mut list = ConfigList::new();
    list.push(component);
    engine
        .schema_mut()
        .config_mut()
        .set_item("engine/processors", ConfigItem::List(list));
    engine.apply_schema();

    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    engine.context_mut().set_option("option_0", true);
    engine.context_mut().set_option("option_1", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);

    engine.context_mut().set_option("option_0", false);
    engine.context_mut().set_option("option_1", false);
    engine.context_mut().set_option("option_2", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 2);
}

#[test]
fn invalid_when_type_does_not_enable_component() {
    let _guard = lock_tests();
    let mut engine = setup();
    let mut component = ConfigMap::new();
    component.insert(
        "name",
        ConfigValue::String("test_counting_processor".into()),
    );
    let mut invalid_when = ConfigList::new();
    invalid_when.push(ConfigValue::String("option_0".into()));
    component.insert("when", invalid_when);
    let mut list = ConfigList::new();
    list.push(component);
    engine
        .schema_mut()
        .config_mut()
        .set_item("engine/processors", ConfigItem::List(list));
    engine.apply_schema();

    assert!(!engine.process_key(&key()));
    engine.context_mut().set_option("option_0", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn empty_when_does_not_enable_component() {
    let _guard = lock_tests();
    let mut engine = setup();
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/processors",
        "test_counting_processor",
        Some(""),
    );
    engine.apply_schema();
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

#[test]
fn unknown_condition_key_does_not_enable_component() {
    let _guard = lock_tests();
    let mut engine = setup();
    let mut option = ConfigMap::new();
    option.insert("option", ConfigValue::String("option_0".into()));
    option.insert("value", ConfigValue::Bool(true));
    option.insert("vale", ConfigValue::Bool(true));
    let mut condition_list = ConfigList::new();
    condition_list.push(option);
    let mut unknown = ConfigMap::new();
    unknown.insert("unknown", condition_list);

    let mut component = ConfigMap::new();
    component.insert(
        "name",
        ConfigValue::String("test_counting_processor".into()),
    );
    component.insert("when", unknown);
    let mut list = ConfigList::new();
    list.push(component);
    engine
        .schema_mut()
        .config_mut()
        .set_item("engine/processors", ConfigItem::List(list));
    engine.apply_schema();

    engine.context_mut().set_option("option_0", true);
    assert!(!engine.process_key(&key()));
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);
}

struct CountingSegmentor;

impl engine::segmentor::Segmentor for CountingSegmentor {
    fn proceed(
        &mut self,
        _segmentation: &mut engine::segmentation::Segmentation,
        _context: &engine::context::Context,
    ) -> bool {
        CALLS.fetch_add(1, Ordering::SeqCst);
        true
    }
}

#[test]
fn segmentor_can_be_skipped_by_option() {
    let _guard = lock_tests();
    CALLS.store(0, Ordering::SeqCst);
    let mut engine = Engine::create();
    engine.register_segmentor(
        "test_counting_segmentor",
        Arc::new(|| Box::new(CountingSegmentor)),
    );
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/segmentors",
        "test_counting_segmentor",
        Some("option_0"),
    );
    engine.apply_schema();

    engine.set_input("a");
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    engine.context_mut().set_option("option_0", true);
    engine.set_input("a");
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    engine.context_mut().set_option("option_0", false);
    engine.set_input("a");
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}

struct TestAbcSegmentor;

impl engine::segmentor::Segmentor for TestAbcSegmentor {
    fn proceed(
        &mut self,
        segmentation: &mut engine::segmentation::Segmentation,
        _context: &engine::context::Context,
    ) -> bool {
        let input = segmentation.input().to_string();
        if !input.is_empty() {
            segmentation.add_segment(engine::segmentation::Segment::new(0, input.len()));
        }
        true
    }
}

struct CountingFilter;

impl engine::filter::Filter for CountingFilter {
    fn apply(
        &mut self,
        translation: Box<dyn engine::translation::Translation>,
        _candidates: &mut Vec<engine::candidate::CandidatePtr>,
    ) -> Box<dyn engine::translation::Translation> {
        CALLS.fetch_add(1, Ordering::SeqCst);
        translation
    }
}

#[test]
fn translator_and_filter_follow_option_changes() {
    let _guard = lock_tests();
    CALLS.store(0, Ordering::SeqCst);
    let mut engine = Engine::create();
    engine.register_segmentor("abc_segmentor", Arc::new(|| Box::new(TestAbcSegmentor)));
    engine.register_translator(
        "echo_translator",
        Arc::new(|| Box::new(engine::translator::EchoTranslator)),
    );
    engine.register_filter(
        "test_counting_filter",
        Arc::new(|| Box::new(CountingFilter)),
    );

    let mut segmentors = ConfigList::new();
    segmentors.push(ConfigValue::String("abc_segmentor".into()));
    engine
        .schema_mut()
        .config_mut()
        .set_item("engine/segmentors", ConfigItem::List(segmentors));
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/translators",
        "echo_translator",
        Some("option_0"),
    );
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/filters",
        "test_counting_filter",
        Some("option_0"),
    );
    engine.apply_schema();

    engine.set_input("a");
    assert_eq!(engine.context().composition().size(), 1);
    assert!(!engine.context().has_menu());
    assert_eq!(CALLS.load(Ordering::SeqCst), 0);

    engine.context_mut().set_option("option_0", true);
    engine.set_input("a");
    assert_eq!(engine.context().composition().size(), 1);
    assert!(engine.context().has_menu());
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);

    engine.context_mut().set_option("option_0", false);
    engine.set_input("a");
    assert_eq!(engine.context().composition().size(), 1);
    assert!(!engine.context().has_menu());
    assert_eq!(CALLS.load(Ordering::SeqCst), 1);
}
