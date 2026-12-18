//! W1.5 Filter 作为持久组件：实例按方案创建一次、跨输入复用，
//! 并按 `applies_to_segment`（C++ `Filter::AppliesToSegment` / `TagMatching`）逐段门控挂入。
//!
//! 对齐 C++ `ConcreteEngine::TranslateSegments`：每个未翻译段新建 Menu，
//! filter 实例来自持久的 `filters_`，仅在 `AppliesToSegment(segment)` 为真时 `AddFilter`。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use config::{Config, ConfigItem, ConfigList, ConfigMap, ConfigValue};
use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::context::Context;
use engine::engine::Engine;
use engine::filter::Filter;
use engine::segmentation::{Segment, Segmentation};
use engine::segmentor::Segmentor;
use engine::translation::{FifoTranslation, Translation};
use engine::translator::Translator;

static FACTORY_CALLS: AtomicUsize = AtomicUsize::new(0);
static APPLY_CALLS: AtomicUsize = AtomicUsize::new(0);
static TEST_LOCK: Mutex<()> = Mutex::new(());

fn lock_tests() -> MutexGuard<'static, ()> {
    TEST_LOCK.lock().expect("filter lifecycle test lock")
}

fn reset_counters() {
    FACTORY_CALLS.store(0, Ordering::SeqCst);
    APPLY_CALLS.store(0, Ordering::SeqCst);
}

/// 按字节切段；`start` 偶数打 `even`，奇数打 `odd`（模拟 recognizer 给的 tag）。
struct TaggedByteSegmentor;

impl Segmentor for TaggedByteSegmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation, _context: &Context) -> bool {
        let start = segmentation.get_current_start_position();
        let end = (start + 1).min(segmentation.input().len());
        if end > start {
            let mut segment = Segment::new(start, end);
            let tag = if start.is_multiple_of(2) {
                "even"
            } else {
                "odd"
            };
            segment.tags.insert(tag.to_string());
            segmentation.add_segment(segment);
        }
        true
    }
}

/// 每段覆盖整段输入的候选，保证段菜单非空、不会走 install_context_menu_fallback 的整串兜底。
struct EchoTranslator;

impl Translator for EchoTranslator {
    fn translate(
        &mut self,
        input: &str,
        _segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        let mut translation = FifoTranslation::new();
        let candidate: CandidatePtr = Arc::new(SimpleCandidate::new(
            "echo",
            0,
            input.len(),
            input.to_string(),
        ));
        translation.append(candidate);
        Some(Box::new(translation))
    }
}

/// 记录 apply 次数；仅在带 `even` tag 的段挂入（对齐 TagMatching::TagsMatch）。
struct EvenOnlyFilter;

impl Filter for EvenOnlyFilter {
    fn apply(
        &mut self,
        translation: Box<dyn Translation>,
        _candidates: &mut Vec<CandidatePtr>,
    ) -> Box<dyn Translation> {
        APPLY_CALLS.fetch_add(1, Ordering::SeqCst);
        translation
    }

    fn applies_to_segment(&self, segment: &Segment) -> bool {
        segment.has_tag("even")
    }
}

fn set_component_list(config: &mut Config, path: &str, name: &str) {
    let mut component = ConfigMap::new();
    component.insert("name", ConfigValue::String(name.to_string()));
    let mut list = ConfigList::new();
    list.push(component);
    config.set_item(path, ConfigItem::List(list));
}

fn setup() -> Engine {
    let mut engine = Engine::create();
    engine.register_segmentor(
        "tagged_byte_segmentor",
        Arc::new(|| Box::new(TaggedByteSegmentor)),
    );
    engine.register_translator("echo_translator", Arc::new(|| Box::new(EchoTranslator)));
    engine.register_filter(
        "even_only_filter",
        Arc::new(|| {
            FACTORY_CALLS.fetch_add(1, Ordering::SeqCst);
            Box::new(EvenOnlyFilter) as Box<dyn Filter>
        }),
    );
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/segmentors",
        "tagged_byte_segmentor",
    );
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/translators",
        "echo_translator",
    );
    set_component_list(
        engine.schema_mut().config_mut(),
        "engine/filters",
        "even_only_filter",
    );
    engine.apply_schema();
    engine
}

#[test]
fn filter_instance_created_once_and_reused_across_inputs() {
    let _guard = lock_tests();
    reset_counters();
    let mut engine = setup();

    // 首次输入触发 filter 工厂创建实例；4 段里 2 段带 even tag → apply 2 次。
    engine.set_input("abcd");
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 1);
    assert_eq!(APPLY_CALLS.load(Ordering::SeqCst), 2);

    // 第二次输入：filter 实例必须复用（工厂不再调用），仅新段的 apply 追加。
    engine.set_input("efgh");
    assert_eq!(
        FACTORY_CALLS.load(Ordering::SeqCst),
        1,
        "filter 工厂只应在方案装配后调用一次"
    );
    assert_eq!(APPLY_CALLS.load(Ordering::SeqCst), 4);
}

#[test]
fn filter_applies_only_to_segments_matching_tag() {
    let _guard = lock_tests();
    reset_counters();
    let mut engine = setup();

    // "abc" 切成 3 段：start 0/2 带 even，start 1 带 odd → 只有 2 段挂 filter。
    engine.set_input("abc");
    assert_eq!(APPLY_CALLS.load(Ordering::SeqCst), 2);
    assert_eq!(FACTORY_CALLS.load(Ordering::SeqCst), 1);
}
