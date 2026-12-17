//! W1.2 原生组合生命周期：`Compose → CalculateSegmentation → TranslateSegments`。
//! 覆盖 Compose 由 Context 更新自动触发、保留同前缀已有段、按段惰性翻译、
//! caret 后多翻译一段，以及选项变化后刷新未确认组合。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use config::{ConfigItem, ConfigList, ConfigValue};
use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::context::Context;
use engine::engine::Engine;
use engine::key_event::KeyEvent;
use engine::processor::{ProcessResult, Processor};
use engine::segmentation::{Segment, SegmentStatus, Segmentation};
use engine::segmentor::Segmentor;
use engine::translation::{FifoTranslation, Translation};
use engine::translator::Translator;

/// 每次切一个字节；用来验证按段缓存与按段惰性翻译。
struct ByteSegmentor;

impl Segmentor for ByteSegmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation, _context: &Context) -> bool {
        let start = segmentation.get_current_start_position();
        let end = (start + 1).min(segmentation.input().len());
        if end > start {
            segmentation.add_segment(Segment::new(start, end));
        }
        true
    }
}

/// 记录被翻译的段输入，并返回一个覆盖整段的候选。
struct RecordingTranslator {
    calls: Arc<Mutex<Vec<String>>>,
}

impl Translator for RecordingTranslator {
    fn translate(
        &mut self,
        input: &str,
        _segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        self.calls.lock().expect("calls").push(input.to_string());
        let mut translation = FifoTranslation::new();
        let candidate: CandidatePtr = Arc::new(SimpleCandidate::new(
            "test",
            0,
            input.len(),
            input.to_string(),
        ));
        translation.append(candidate);
        Some(Box::new(translation))
    }
}

/// 把按键字符推进输入；模拟 Speller 等 processor 对 Context 的修改。
struct PushInputProcessor;

impl Processor for PushInputProcessor {
    fn process_key(
        &mut self,
        key: &KeyEvent,
        context: &mut Context,
        _config: &config::Config,
    ) -> ProcessResult {
        if let Some(ch) = char::from_u32(key.keycode()) {
            context.push_input(&ch.to_string());
            ProcessResult::Accepted
        } else {
            ProcessResult::Noop
        }
    }
}

struct ToggleOptionProcessor {
    toggled: Arc<AtomicBool>,
}

impl Processor for ToggleOptionProcessor {
    fn process_key(
        &mut self,
        _key: &KeyEvent,
        context: &mut Context,
        _config: &config::Config,
    ) -> ProcessResult {
        if !self.toggled.swap(true, Ordering::SeqCst) {
            context.set_option("flag", true);
        }
        ProcessResult::Accepted
    }
}

fn make_engine(
    processors: &[&str],
    calls: Arc<Mutex<Vec<String>>>,
    toggled: Option<Arc<AtomicBool>>,
) -> Engine {
    let mut engine = Engine::create();
    engine.register_segmentor("byte_segmentor", Arc::new(|| Box::new(ByteSegmentor)));
    engine.register_translator(
        "recording_translator",
        Arc::new(move || {
            Box::new(RecordingTranslator {
                calls: Arc::clone(&calls),
            })
        }),
    );
    if processors.contains(&"push_input") {
        engine.register_processor("push_input", Arc::new(|| Box::new(PushInputProcessor)));
    }
    if processors.contains(&"toggle_option") {
        let toggled = toggled.expect("toggle flag");
        engine.register_processor(
            "toggle_option",
            Arc::new(move || {
                Box::new(ToggleOptionProcessor {
                    toggled: Arc::clone(&toggled),
                })
            }),
        );
    }

    let mut processor_list = ConfigList::new();
    for name in processors {
        processor_list.push(ConfigValue::String((*name).to_string()));
    }
    engine
        .schema_mut()
        .config_mut()
        .set_item("engine/processors", ConfigItem::List(processor_list));
    let mut segmentor_list = ConfigList::new();
    segmentor_list.push(ConfigValue::String("byte_segmentor".to_string()));
    engine
        .schema_mut()
        .config_mut()
        .set_item("engine/segmentors", ConfigItem::List(segmentor_list));
    let mut translator_list = ConfigList::new();
    translator_list.push(ConfigValue::String("recording_translator".to_string()));
    engine
        .schema_mut()
        .config_mut()
        .set_item("engine/translators", ConfigItem::List(translator_list));
    engine.apply_schema();
    engine
}

fn candidate_texts(engine: &mut Engine, segment_index: usize) -> Vec<String> {
    let Some(segment) = engine
        .context_mut()
        .composition_mut()
        .segments_mut()
        .get_mut(segment_index)
    else {
        return Vec::new();
    };
    let Some(menu) = segment.menu.as_ref() else {
        return Vec::new();
    };
    let mut menu = menu.borrow_mut();
    menu.prepare_all();
    let count = menu.candidate_count();
    (0..count)
        .filter_map(|index| menu.get_candidate_at(index))
        .map(|candidate| candidate.text().to_string())
        .collect()
}

#[test]
fn compose_is_triggered_by_processor_context_updates() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut engine = make_engine(&["push_input"], Arc::clone(&calls), None);
    assert!(!engine.context().is_composing());

    // 处理器只改 Context；组合/菜单应在按键收尾时由原生生命周期建立。
    assert!(engine.process_key(&KeyEvent::new(u32::from(b'a'), 0)));
    assert_eq!(engine.context().input(), "a");
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 1);
    assert_eq!((segments[0].start, segments[0].end), (0, 1));
    assert_eq!(segments[0].status, SegmentStatus::Guess);
    assert_eq!(candidate_texts(&mut engine, 0), vec!["a"]);
    assert_eq!(*calls.lock().expect("calls"), vec!["a"]);

    // 追加输入：同前缀已翻译段保留，只翻译新段。
    assert!(engine.process_key(&KeyEvent::new(u32::from(b'b'), 0)));
    assert_eq!(engine.context().input(), "ab");
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 2);
    assert_eq!((segments[0].start, segments[0].end), (0, 1));
    assert_eq!((segments[1].start, segments[1].end), (1, 2));
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b"]);
    assert_eq!(candidate_texts(&mut engine, 0), vec!["a"]);
    assert_eq!(candidate_texts(&mut engine, 1), vec!["b"]);
}

#[test]
fn compose_keeps_same_prefix_segments_and_translates_only_new_ones() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut engine = make_engine(&[], Arc::clone(&calls), None);
    engine.set_input("abc");
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b", "c"]);
    engine.context_mut().composition_mut().segments_mut()[0].status = SegmentStatus::Confirmed;

    engine.set_input("abd");
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b", "c", "d"]);
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 3);
    assert_eq!(
        segments
            .iter()
            .map(|segment| (segment.start, segment.end))
            .collect::<Vec<_>>(),
        vec![(0, 1), (1, 2), (2, 3)]
    );
    assert_eq!(segments[0].status, SegmentStatus::Confirmed);
    assert_eq!(segments[1].status, SegmentStatus::Guess);
    assert_eq!(segments[2].status, SegmentStatus::Guess);
    assert_eq!(candidate_texts(&mut engine, 0), vec!["a"]);
    assert_eq!(candidate_texts(&mut engine, 1), vec!["b"]);
    assert_eq!(candidate_texts(&mut engine, 2), vec!["d"]);
}

#[test]
fn compose_translates_one_segment_past_caret_at_confirmed_position() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut engine = make_engine(&[], Arc::clone(&calls), None);
    engine.set_input("abc");
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b", "c"]);
    engine.context_mut().composition_mut().segments_mut()[0].status = SegmentStatus::Selected;
    engine.context_mut().set_caret_pos(1);

    engine.compose();
    // 只翻译 caret 后的一段，未到 caret 后的第二轮分词。
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b", "c", "b"]);
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 2);
    assert_eq!((segments[0].start, segments[0].end), (0, 1));
    assert_eq!(segments[0].status, SegmentStatus::Selected);
    assert_eq!((segments[1].start, segments[1].end), (1, 2));
    assert_eq!(segments[1].status, SegmentStatus::Guess);
}

#[test]
fn option_change_refreshes_non_confirmed_composition() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let toggled = Arc::new(AtomicBool::new(false));
    let mut engine = make_engine(
        &["toggle_option"],
        Arc::clone(&calls),
        Some(Arc::clone(&toggled)),
    );
    engine.set_input("ab");
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b"]);

    // 同 C++ `OnOptionUpdate`：选项变化清掉未确认段，并触发一次重组。
    assert!(engine.process_key(&KeyEvent::new(0, 0)));
    assert!(engine.context().get_option("flag"));
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b", "a", "b"]);
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0].status, SegmentStatus::Guess);
    assert_eq!(segments[1].status, SegmentStatus::Guess);
}

#[test]
fn compose_skip_already_translated_segments() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let mut engine = make_engine(&[], Arc::clone(&calls), None);
    engine.set_input("ab");
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b"]);

    // 同一输入再次 Compose：段状态已是 Guess，不再重复调用翻译器。
    engine.compose();
    assert_eq!(*calls.lock().expect("calls"), vec!["a", "b"]);
}
