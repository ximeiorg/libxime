//! 移植自 `librime/test/segmentor_test.cc`。

use engine::context::Context;
use engine::engine::Engine;
use engine::segmentation::Segmentation;
use engine::segmentor::Segmentor;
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
    assert!(segmentor.proceed(&mut segmentation, &Context::new()));
    assert!(!segmentation.has_finished_segmentation());
    assert_eq!(segmentation.len(), 0);
}

#[test]
fn full_match() {
    let (_engine, mut segmentor) = make_segmentor();
    let mut segmentation = Segmentation::new();
    segmentation.reset("zyxwvutsrqponmlkjihgfedcba");
    assert!(segmentor.proceed(&mut segmentation, &Context::new()));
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
    assert!(segmentor.proceed(&mut segmentation, &Context::new()));
    assert!(!segmentation.has_finished_segmentation());
    assert_eq!(segmentation.len(), 1);
    assert_eq!(segmentation.segments()[0].start, 0);
    assert_eq!(segmentation.segments()[0].end, 7);
    assert!(!segmentation.segments()[0].tags.is_empty());
}

#[test]
fn fallback_segmentor_extends_raw_segments() {
    use engine::segmentor::FallbackSegmentor;
    let mut segmentation = Segmentation::new();
    segmentation.reset("ab");
    let context = Context::new();
    let mut segmentor = FallbackSegmentor;
    assert!(!segmentor.proceed(&mut segmentation, &context));
    assert_eq!(segmentation.segments().len(), 1);
    assert!(segmentation.segments()[0].has_tag("raw"));
    assert_eq!(
        (
            segmentation.segments()[0].start,
            segmentation.segments()[0].end
        ),
        (0, 1)
    );
    segmentation.forward();
    assert!(!segmentor.proceed(&mut segmentation, &context));
    assert_eq!(
        (
            segmentation.segments()[0].start,
            segmentation.segments()[0].end
        ),
        (0, 2)
    );
}

#[test]
fn ascii_segmentor_marks_whole_input_raw() {
    use engine::segmentor::AsciiSegmentor;
    let mut segmentation = Segmentation::new();
    segmentation.reset("abc");
    let mut context = Context::new();
    context.set_option("ascii_mode", true);
    let mut segmentor = AsciiSegmentor;
    assert!(!segmentor.proceed(&mut segmentation, &context));
    assert_eq!(segmentation.segments().len(), 1);
    assert!(segmentation.segments()[0].has_tag("raw"));
    assert_eq!(segmentation.segments()[0].end, 3);
}

#[test]
fn affix_segmentor_splits_prefix_code_and_suffix() {
    use engine::segmentation::Segment;
    use engine::segmentor::AffixSegmentor;

    let config =
        config::Config::from_yaml_str("affix:\n  tag: abc\n  prefix: \"`\"\n  suffix: \"'\"\n")
            .unwrap();
    let mut segmentor = AffixSegmentor::from_config(&config, "affix");
    let mut segmentation = Segmentation::new();
    segmentation.reset("`ni'");
    let mut initial = Segment::new(0, 4);
    initial.tags.insert("abc".to_string());
    segmentation.add_segment(initial);
    assert!(!segmentor.proceed(&mut segmentation, &Context::new()));
    let tags: Vec<Vec<&str>> = segmentation
        .segments()
        .iter()
        .map(|segment| segment.tags.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(segmentation.segments().len(), 3, "{tags:?}");
    assert_eq!(
        (
            segmentation.segments()[0].start,
            segmentation.segments()[0].end
        ),
        (0, 1)
    );
    assert_eq!(
        (
            segmentation.segments()[1].start,
            segmentation.segments()[1].end
        ),
        (1, 3)
    );
    assert_eq!(
        (
            segmentation.segments()[2].start,
            segmentation.segments()[2].end
        ),
        (3, 4)
    );
    assert!(segmentation.segments()[1].has_tag("abc"));
}
