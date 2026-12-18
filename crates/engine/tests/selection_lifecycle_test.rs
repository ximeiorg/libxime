//! W1.3 原生选择语义：`Select → OnSelect → Close/Forward`、部分上屏、
//! 自动上屏、重开旧选择与确认。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use config::{ConfigItem, ConfigList, ConfigValue};
use engine::candidate::{CandidatePtr, SimpleCandidate};
use engine::context::Context;
use engine::engine::Engine;
use engine::segmentation::{Segment, SegmentStatus, Segmentation};
use engine::segmentor::Segmentor;
use engine::translation::{FifoTranslation, Translation};
use engine::translator::Translator;

/// 每次把未完成的输入切成一段。
struct WholeSegmentor;

impl Segmentor for WholeSegmentor {
    fn proceed(&mut self, segmentation: &mut Segmentation, _context: &Context) -> bool {
        if !segmentation.has_finished_segmentation() {
            let start = segmentation.get_current_start_position();
            let end = segmentation.input().len();
            if end > start {
                segmentation.add_segment(Segment::new(start, end));
            }
        }
        true
    }
}

/// 为段生成候选：`abcd` 产出覆盖 2/4/3 字节的三个候选；其余输入按整段
/// 或剩余段产出候选，`raw` 故意无候选以验证 raw 确认。
struct TestTranslator;

impl Translator for TestTranslator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &Segmentation,
    ) -> Option<Box<dyn Translation>> {
        if input == "raw" {
            return None;
        }
        let segment = segmentation.back()?;
        let start = segment.start;
        let full_len = segmentation.input().len();
        let mut translation = FifoTranslation::new();
        if input == "abcd" {
            for (text, end) in [("AB", start + 2), ("ABCD", start + 4), ("ABC", start + 3)] {
                let candidate: CandidatePtr =
                    Arc::new(SimpleCandidate::new("phrase", start, end, text));
                translation.append(candidate);
            }
        } else if input == "cd" {
            let candidate: CandidatePtr =
                Arc::new(SimpleCandidate::new("phrase", start, full_len, "CD"));
            translation.append(candidate);
        } else {
            let candidate: CandidatePtr =
                Arc::new(SimpleCandidate::new("phrase", start, full_len, input));
            translation.append(candidate);
        }
        Some(Box::new(translation))
    }
}

fn make_engine() -> Engine {
    let mut engine = Engine::create();
    {
        let config = engine.schema_mut().config_mut();
        let mut processors = ConfigList::new();
        processors.push(ConfigValue::String("noop".to_string()));
        config.set_item("engine/processors", ConfigItem::List(processors));
        let mut segmentors = ConfigList::new();
        segmentors.push(ConfigValue::String("whole".to_string()));
        config.set_item("engine/segmentors", ConfigItem::List(segmentors));
        let mut translators = ConfigList::new();
        translators.push(ConfigValue::String("test_translator".to_string()));
        config.set_item("engine/translators", ConfigItem::List(translators));
    }
    engine.register_segmentor("whole", Arc::new(|| Box::new(WholeSegmentor)));
    engine.register_translator("test_translator", Arc::new(|| Box::new(TestTranslator)));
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
fn select_full_candidate_with_auto_commit_commits_and_clears() {
    let mut engine = make_engine();
    // 无编辑器组件时 `_auto_commit` 未设置；显式打开以验证自动上屏分支。
    engine.context_mut().set_option("_auto_commit", true);
    engine.set_input("abcd");
    let events = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let commit_events = Arc::clone(&events);
    engine
        .context_mut()
        .connect_commit(move |_| commit_events.lock().unwrap().push("commit"));
    let update_events = Arc::clone(&events);
    engine
        .context_mut()
        .connect_update(move |_| update_events.lock().unwrap().push("update"));
    let select_events = Arc::clone(&events);
    engine.context_mut().connect_select(move |ctx| {
        assert!(ctx.input().is_empty());
        select_events.lock().unwrap().push("select");
    });

    assert!(engine.select(1));
    assert_eq!(engine.committed_text(), "ABCD");
    assert_eq!(engine.commit_serial(), 1);
    assert!(engine.context().input().is_empty());
    assert!(engine.context().composition().is_empty());
    let history = engine.context().commit_history();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].commit_type, "phrase");
    assert_eq!(history[0].text, "ABCD");
    // 同 C++：commit → Clear(update) → 其余 select 监听者。
    assert_eq!(*events.lock().unwrap(), vec!["commit", "update", "select"]);
}

#[test]
fn select_partial_candidate_truncates_and_recomposes_remainder() {
    let mut engine = make_engine();
    engine.set_input("abcd");
    assert!(engine.select(0));

    // 选中只覆盖前两个字节的候选：段截断标记 partial，余下输入重新组合翻译。
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 2);
    assert_eq!((segments[0].start, segments[0].end), (0, 2));
    assert_eq!(segments[0].status, SegmentStatus::Selected);
    assert!(segments[0].has_tag("partial"));
    assert_eq!((segments[1].start, segments[1].end), (2, 4));
    assert_eq!(segments[1].status, SegmentStatus::Guess);
    assert_eq!(engine.context().input(), "abcd");
    assert_eq!(engine.context().caret_pos(), 4);
    assert_eq!(candidate_texts(&mut engine, 1), vec!["CD"]);
    assert!(engine.context().commit_history().is_empty());
    assert!(engine.committed_text().is_empty());
}

#[test]
fn reopen_previous_selection_restores_partial_segment() {
    let mut engine = make_engine();
    engine.set_input("abcd");
    assert!(engine.select(0));
    assert!(engine.context().composition().len() == 2);

    // 重开部分选择：弹出余下段，恢复原段长度并去掉 partial，候选保留。
    assert!(engine.context_mut().reopen_previous_selection());
    engine.compose();
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 1);
    assert_eq!((segments[0].start, segments[0].end), (0, 4));
    assert_eq!(segments[0].status, SegmentStatus::Guess);
    assert!(!segments[0].has_tag("partial"));
    assert_eq!(candidate_texts(&mut engine, 0), vec!["AB", "ABCD", "ABC"]);
}

#[test]
fn select_full_candidate_without_auto_commit_forwards_empty_segment() {
    let mut engine = make_engine();
    engine.set_input("ab");
    assert!(!engine.context().get_option("_auto_commit"));
    assert!(engine.select(0));

    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0].status, SegmentStatus::Confirmed);
    assert_eq!((segments[0].start, segments[0].end), (0, 2));
    // 末尾补空段继续组合；不自动提交。
    assert_eq!(segments[1].status, SegmentStatus::Void);
    assert_eq!((segments[1].start, segments[1].end), (2, 2));
    assert_eq!(engine.context().input(), "ab");
    assert!(engine.context().commit_history().is_empty());
    assert!(engine.committed_text().is_empty());
}

#[test]
fn confirm_raw_segment_without_candidate_commits_raw_input() {
    let mut engine = make_engine();
    engine.context_mut().set_option("_auto_commit", true);
    engine.set_input("raw");
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 1);
    assert!(segments[0].get_selected_candidate().is_none());

    assert!(engine.confirm_current_selection());
    assert_eq!(engine.committed_text(), "raw");
    let history = engine.context().commit_history();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].commit_type, "raw");
    assert_eq!(history[0].text, "raw");
    assert!(engine.context().composition().is_empty());
}

#[test]
fn invalid_selection_does_not_notify() {
    let mut engine = make_engine();
    let count = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&count);
    engine.context_mut().connect_select(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    assert!(!engine.select(0));
    engine.set_input("ab");
    assert!(!engine.select(5));
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn backspace_rolls_back_confirmed_selection_to_guess() {
    let mut engine = make_engine();
    engine.set_input("ab");
    assert!(engine.select(0));
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 2);
    assert_eq!(segments[0].status, SegmentStatus::Confirmed);
    assert_eq!(segments[1].status, SegmentStatus::Void);
    assert!(engine.context().commit_history().is_empty());

    // 未自动上屏时 Backspace 语义：重开上一段，保留候选并回到 Guess。
    assert!(engine.context_mut().reopen_previous_segment());
    assert!(engine.sync_composition());
    assert_eq!(engine.context().input(), "ab");
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 1);
    assert_eq!(segments[0].status, SegmentStatus::Guess);
    assert_eq!((segments[0].start, segments[0].end), (0, 2));
    assert_eq!(candidate_texts(&mut engine, 0), vec!["ab"]);
    assert!(engine.context().commit_history().is_empty());
    assert!(engine.committed_text().is_empty());
}

#[test]
fn backspace_after_partial_selection_pops_input_and_recomposes() {
    let mut engine = make_engine();
    engine.set_input("abcd");
    assert!(engine.select(0));
    assert_eq!(engine.context().composition().len(), 2);

    // 部分选择后回删一个字节：余段按新输入重组，已选段保留。
    assert!(engine.context_mut().pop_input(1));
    assert!(engine.sync_composition());
    assert_eq!(engine.context().input(), "abc");
    let segments = engine.context().composition().segments();
    assert_eq!(segments.len(), 2);
    assert_eq!((segments[0].start, segments[0].end), (0, 2));
    assert_eq!(segments[0].status, SegmentStatus::Selected);
    assert!(segments[0].has_tag("partial"));
    assert_eq!((segments[1].start, segments[1].end), (2, 3));
    assert_eq!(segments[1].status, SegmentStatus::Guess);
    assert_eq!(candidate_texts(&mut engine, 1), vec!["c"]);
    assert!(engine.context().commit_history().is_empty());
}

#[test]
fn cancel_composition_clears_and_allows_fresh_input() {
    let mut engine = make_engine();
    let aborts = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&aborts);
    engine.context_mut().connect_abort(move |_| {
        counter.fetch_add(1, Ordering::SeqCst);
    });
    engine.set_input("abcd");
    assert!(engine.select(0));
    assert_eq!(engine.context().composition().len(), 2);

    engine.context_mut().abort_composition();
    assert_eq!(aborts.load(Ordering::SeqCst), 1);
    assert!(engine.context().input().is_empty());
    assert!(engine.context().composition().is_empty());
    assert!(engine.context().commit_history().is_empty());

    // 取消后重新输入应回到正常组合。
    engine.set_input("ab");
    assert_eq!(engine.context().input(), "ab");
    assert_eq!(candidate_texts(&mut engine, 0), vec!["ab"]);
}

#[test]
fn pending_confirm_selection_triggers_native_on_select() {
    use engine::key_event::KeyEvent;

    let mut engine = make_engine();
    engine.context_mut().set_option("_auto_commit", true);
    engine.set_input("ab");
    // 处理器请求确认当前选择（Editor ToggleSelection / Confirm 无菜单路径）。
    engine.context_mut().request_confirm_selection();
    assert!(!engine.process_key(&KeyEvent::new(0xfff1, 0)));
    assert_eq!(engine.committed_text(), "ab");
    assert_eq!(engine.commit_serial(), 1);
    assert!(engine.context().input().is_empty());
    assert!(engine.context().composition().is_empty());
}
