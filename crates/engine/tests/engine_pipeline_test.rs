//! Processor 链与 post_processor 的返回码传播。

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use config::{Config, ConfigItem, ConfigList, ConfigValue};
use engine::context::Context;
use engine::engine::Engine;
use engine::key_event::KeyEvent;
use engine::processor::{ProcessResult, Processor};

struct Rejector;

impl Processor for Rejector {
    fn process_key(
        &mut self,
        _key: &KeyEvent,
        _context: &mut Context,
        _config: &Config,
    ) -> ProcessResult {
        ProcessResult::Rejected
    }
}

struct Acceptor(Arc<AtomicUsize>);

impl Processor for Acceptor {
    fn process_key(
        &mut self,
        _key: &KeyEvent,
        _context: &mut Context,
        _config: &Config,
    ) -> ProcessResult {
        self.0.fetch_add(1, Ordering::SeqCst);
        ProcessResult::Accepted
    }
}

fn make_engine(post: bool, counter: Arc<AtomicUsize>) -> Engine {
    let mut engine = Engine::create();
    {
        let config = engine.schema_mut().config_mut();
        let mut processors = ConfigList::new();
        processors.push(ConfigValue::String("rejector".to_string()));
        config.set_item("engine/processors", ConfigItem::List(processors));
        if post {
            let mut post_processors = ConfigList::new();
            post_processors.push(ConfigValue::String("acceptor".to_string()));
            config.set_item("engine/post_processors", ConfigItem::List(post_processors));
        }
    }
    engine.register_processor("rejector", Arc::new(|| Box::new(Rejector)));
    engine.register_processor(
        "acceptor",
        Arc::new(move || Box::new(Acceptor(counter.clone()))),
    );
    engine.apply_schema();
    engine
}

#[test]
fn rejected_key_still_runs_post_processors() {
    let counter = Arc::new(AtomicUsize::new(0));
    let mut engine = make_engine(true, counter.clone());
    assert!(engine.process_key(&KeyEvent::new('a' as u32, 0)));
    assert_eq!(counter.load(Ordering::SeqCst), 1);
}

#[test]
fn rejected_key_without_post_processor_notifies_unhandled() {
    let counter = Arc::new(AtomicUsize::new(0));
    let mut engine = make_engine(false, counter);
    let seen = Arc::new(AtomicUsize::new(0));
    let callback_seen = seen.clone();
    engine
        .context_mut()
        .connect_unhandled_key(move |_context, _key| {
            callback_seen.fetch_add(1, Ordering::SeqCst);
        });
    assert!(!engine.process_key(&KeyEvent::new('a' as u32, 0)));
    assert_eq!(seen.load(Ordering::SeqCst), 1);
}

#[test]
fn explicit_engine_section_disables_default_chain() {
    // 同 C++ `InitializeComponents`：方案声明了 engine 段但没声明 processors
    // 时是空链，不能再注入标准处理器。
    let mut engine = Engine::create();
    {
        let config = engine.schema_mut().config_mut();
        let mut segmentors = ConfigList::new();
        segmentors.push(ConfigValue::String("abc_segmentor".to_string()));
        config.set_item("engine/segmentors", ConfigItem::List(segmentors));
    }
    let counter = Arc::new(AtomicUsize::new(0));
    let seen = counter.clone();
    engine.register_processor(
        "speller",
        Arc::new(move || Box::new(Acceptor(seen.clone()))),
    );
    engine.apply_schema();
    assert!(!engine.process_key(&KeyEvent::new('a' as u32, 0)));
    assert_eq!(counter.load(Ordering::SeqCst), 0);
    assert!(engine.context().input().is_empty());
}

#[test]
fn schemaless_engine_uses_default_chain() {
    let mut engine = Engine::create();
    let counter = Arc::new(AtomicUsize::new(0));
    let seen = counter.clone();
    engine.register_processor(
        "speller",
        Arc::new(move || Box::new(Acceptor(seen.clone()))),
    );
    engine.apply_schema();
    assert!(engine.process_key(&KeyEvent::new('a' as u32, 0)));
    assert_eq!(counter.load(Ordering::SeqCst), 1);
}
