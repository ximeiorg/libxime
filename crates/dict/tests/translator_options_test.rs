//! W2.1：TranslatorOptions 按 `{namespace}` 独立配置（C++ Ticket 模型）。

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use config::Config;
use dict::dictionary::DictCompiler;
use dict::translator::ScriptTranslator;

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
