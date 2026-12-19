//! W2.1：TranslatorOptions 按 `{namespace}` 独立配置。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use config::Config;
use dict::dictionary::DictCompiler;
use dict::translator::ScriptTranslator;
use engine::segmentation::{Segment, Segmentation};
use engine::translator::Translator;

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn translator() -> ScriptTranslator {
    let seq = NEXT.fetch_add(1, Ordering::SeqCst);
    let table =
        std::env::temp_dir().join(format!("xime-w21-{}-{}.table.bin", std::process::id(), seq));
    let prism =
        std::env::temp_dir().join(format!("xime-w21-{}-{}.prism.bin", std::process::id(), seq));
    DictCompiler::compile(&[data("compact_dictionary_test.dict.yaml")], &table, &prism).unwrap();
    ScriptTranslator::open(&table, &prism).unwrap()
}

#[test]
fn configure_default_namespace_reads_translator_section() {
    let config = Config::from_yaml_str(
        r#"
translator:
  delimiter: " '"
  initial_quality: 1.5
  tags: [abc, pinyin]
"#,
    )
    .unwrap();
    let mut translator = translator();
    translator.configure(&config);
    assert_eq!(translator.name_space(), "translator");
    assert_eq!(
        translator.tags(),
        &["abc".to_string(), "pinyin".to_string()]
    );
}

#[test]
fn configure_with_namespace_reads_only_that_namespace() {
    // 同一份配置里两个 namespace，各自读取自己的 tags/blacklist 与
    // TranslatorCommons 字段，互不串扰。
    let config = Config::from_yaml_str(
        r#"
speller:
  delimiter: " '"
translator:
  delimiter: "/"
foo:
  delimiter: "-"
  tags: [abc, foo_tag]
  initial_quality: 2.5
  contextual_suggestions: true
  max_sentences: 500
  sentence_cutoff_threshold: 0.7
  dictionary_exclude: ["被排除"]
bar:
  tags: [abc, bar_tag]
  max_sentences: 2
"#,
    )
    .unwrap();

    let mut foo = translator();
    foo.configure_with_namespace(&config, "foo");
    assert_eq!(foo.name_space(), "foo");
    assert_eq!(foo.tags(), &["abc".to_string(), "foo_tag".to_string()]);
    assert!(foo.blacklist().contains("被排除"));
    assert!(foo.contextual_suggestions());
    assert_eq!(foo.max_sentences(), 100);
    assert!((foo.sentence_cutoff_threshold() - 0.7).abs() < 1e-9);

    let mut bar = translator();
    bar.configure_with_namespace(&config, "bar");
    assert_eq!(bar.name_space(), "bar");
    assert_eq!(bar.tags(), &["abc".to_string(), "bar_tag".to_string()]);
    assert!(bar.blacklist().is_empty());
    assert!(!bar.contextual_suggestions());
    assert_eq!(bar.max_sentences(), 2);
    assert!((bar.sentence_cutoff_threshold() - 0.1).abs() < 1e-9);
}

#[test]
fn near_correction_limited_to_four_candidates() {
    let seq = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("xime-w21-corr-{}-{}", std::process::id(), seq));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("corr_many.dict.yaml"),
        "---\nname: corr_many\nversion: \"1\"\nsort: by_weight\n...\n\
         波\tbo\t100\n诺\tno\t90\n你\tni\t80\n比\tbi\t70\n\
         窝\tvo\t60\n微\tvi\t50\n哦\tob\t40\n",
    )
    .unwrap();
    let table = dir.join("corr_many.table.bin");
    let prism = dir.join("corr_many.prism.bin");
    DictCompiler::compile(&[&dir.join("corr_many.dict.yaml")], &table, &prism).unwrap();
    let mut translator = ScriptTranslator::open(&table, &prism).unwrap();
    let config = Config::from_yaml_str("translator:\n  enable_correction: true\n").unwrap();
    translator.configure(&config);
    let mut segmentation = Segmentation::new();
    let mut segment = Segment::new(0, 2);
    segment.tags.insert("abc".to_string());
    segmentation.segments_mut().push(segment);
    let mut translation = Translator::translate(&mut translator, "bo", &segmentation).unwrap();
    let mut texts = Vec::new();
    while let Some(candidate) = translation.peek() {
        texts.push(candidate.text().to_string());
        translation.next();
    }
    assert_eq!(texts, vec!["波", "诺", "你", "比", "窝"]);
}

#[test]
fn tag_overrides_first_slot_and_tags_append() {
    let config = Config::from_yaml_str(
        r#"
foo:
  tag: wubi
  tags:
    - pinyin
    - extra
"#,
    )
    .unwrap();
    let mut translator = translator();
    translator.configure_with_namespace(&config, "foo");
    assert_eq!(
        translator.tags(),
        &[
            "wubi".to_string(),
            "pinyin".to_string(),
            "extra".to_string()
        ]
    );
}
