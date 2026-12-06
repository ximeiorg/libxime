//! 移植自 `librime/test/segmentor_test.cc`。

use engine::engine::Engine;
use engine::segmentation::Segmentation;
use engine::segmentor::require;

fn make_segmentor() -> (Engine, Box<dyn engine::segmentor::Segmentor>) {
    let component = require("abc_segmentor").expect("abc_segmentor component");
    let engine = Engine::create();
    let segmentor = component.create(&engine);
    (engine, segmentor)
}

#[test]
fn no_match() {
    let (_engine, mut segmentor) = make_segmentor();
    let mut segmentation = Segmentation::new();
    segmentation.reset("3.1415926");
    assert!(segmentor.proceed(&mut segmentation));
    assert!(!segmentation.has_finished_segmentation());
    assert_eq!(segmentation.len(), 0);
}

#[test]
fn full_match() {
    let (_engine, mut segmentor) = make_segmentor();
    let mut segmentation = Segmentation::new();
    segmentation.reset("zyxwvutsrqponmlkjihgfedcba");
    assert!(segmentor.proceed(&mut segmentation));
    assert!(segmentation.has_finished_segmentation());
    assert_eq!(segmentation.len(), 1);
    assert_eq!(segmentation.segments()[0].start, 0);
    assert_eq!(segmentation.segments()[0].end, 26);
    assert!(!segmentation.segments()[0].tags.is_empty());
}

#[test]
fn prefix_match() {
    let (_engine, mut segmentor) = make_segmentor();
    let mut segmentation = Segmentation::new();
    segmentation.reset("abcdefg.1415926");
    assert!(segmentor.proceed(&mut segmentation));
    assert!(!segmentation.has_finished_segmentation());
    assert_eq!(segmentation.len(), 1);
    assert_eq!(segmentation.segments()[0].start, 0);
    assert_eq!(segmentation.segments()[0].end, 7);
    assert!(!segmentation.segments()[0].tags.is_empty());
}
