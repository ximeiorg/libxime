//! W2.1：按 `klass@namespace` 装配翻译器（对齐 C++ `Ticket` 模型）。

use std::sync::{Arc, Mutex};

use config::{ConfigItem, ConfigList, ConfigValue};
use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::engine::Engine;
use engine::segmentation::{Segment, Segmentation};
use engine::translation::{FifoTranslation, Translation};
use engine::translator::Translator;

/// 记录创建时拿到的 namespace，产出一个以 namespace 命名的候选。
struct NamespaceTranslator {
    name_space: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Translator for NamespaceTranslator {
    fn translate(
        &mut self,
        _input: &str,
        _segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        self.seen
            .lock()
            .expect("seen")
            .push(self.name_space.clone());
        let mut translation = FifoTranslation::new();
        let candidate: CandidatePtr = Arc::new(SimpleCandidate::new(
            "ns",
            0,
            _input.len(),
            self.name_space.clone(),
        ));
        translation.append(candidate);
        Some(Box::new(translation))
    }
}

fn engine_with_translators(specs: &[&str]) -> Engine {
    let mut engine = Engine::create();
    {
        let config = engine.schema_mut().config_mut();
        let mut list = ConfigList::new();
        for spec in specs {
            list.push(ConfigValue::String((*spec).to_string()));
        }
        config.set_item("engine/translators", ConfigItem::List(list));
    }
    engine.context_mut().set_input("ni");
    engine
}

/// 构造一段覆盖全部输入的未翻译段（status=Void），供 translate_segments 处理。
fn one_void_segment(engine: &Engine) -> Segmentation {
    let input = engine.context().input();
    let mut segmentation = Segmentation::new();
    segmentation.reset(input);
    segmentation.add_segment(Segment::new(0, input.len()));
    segmentation.forward();
    segmentation
}

#[test]
fn namespaced_transcript_uses_ticket_factory_and_receives_namespace() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine_with_translators(&["script_translator@foo"]);
    let seen_factory = seen.clone();
    engine.register_translator_ticket(
        "script_translator",
        Arc::new(move |name_space| {
            Box::new(NamespaceTranslator {
                name_space: name_space.to_string(),
                seen: seen_factory.clone(),
            })
        }),
    );
    engine.apply_schema();
    let mut segmentation = one_void_segment(&engine);
    engine.translate_segments(&mut segmentation);
    let namespaces = seen.lock().expect("seen").clone();
    assert!(!namespaces.is_empty() && namespaces.iter().all(|n| n == "foo"));
}

#[test]
fn plain_transcript_still_uses_full_name_factory() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine_with_translators(&["script_translator"]);
    let seen_factory = seen.clone();
    // 完整名兼容工厂：不应传 namespace，且优先于 ticket 工厂。
    engine.register_translator(
        "script_translator",
        Arc::new(move || {
            Box::new(NamespaceTranslator {
                name_space: "legacy".to_string(),
                seen: seen_factory.clone(),
            })
        }),
    );
    let ticket_seen = Arc::new(Mutex::new(Vec::new()));
    let ticket_seen_factory = ticket_seen.clone();
    engine.register_translator_ticket(
        "script_translator",
        Arc::new(move |name_space| {
            Box::new(NamespaceTranslator {
                name_space: name_space.to_string(),
                seen: ticket_seen_factory.clone(),
            })
        }),
    );
    engine.apply_schema();
    let mut segmentation = one_void_segment(&engine);
    engine.translate_segments(&mut segmentation);
    let namespaces = seen.lock().expect("seen").clone();
    assert!(!namespaces.is_empty() && namespaces.iter().all(|n| n == "legacy"));
    assert!(ticket_seen.lock().expect("seen").is_empty());
}

#[test]
fn two_namespaces_of_same_klass_create_independent_instances() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine_with_translators(&["table_translator@abc", "table_translator@pinyin"]);
    let seen_factory = seen.clone();
    engine.register_translator_ticket(
        "table_translator",
        Arc::new(move |name_space| {
            Box::new(NamespaceTranslator {
                name_space: name_space.to_string(),
                seen: seen_factory.clone(),
            })
        }),
    );
    engine.apply_schema();
    let mut segmentation = one_void_segment(&engine);
    engine.translate_segments(&mut segmentation);
    let namespaces = seen.lock().expect("seen").clone();
    let mut order: Vec<String> = Vec::new();
    for name_space in namespaces {
        if !order.contains(&name_space) {
            order.push(name_space);
        }
    }
    assert_eq!(order, vec!["abc".to_string(), "pinyin".to_string()]);
}
