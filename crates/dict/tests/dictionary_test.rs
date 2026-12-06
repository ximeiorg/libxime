//! 移植自 `librime/test/dictionary_test.cc` 的 compact 查询用例。

use std::path::PathBuf;

use dict::dictionary::{DictCompiler, Dictionary};

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

#[test]
fn compiles_and_queries_all_single_syllables() {
    let table = std::env::temp_dir().join(format!("xime-compact-{}.table.bin", std::process::id()));
    let prism = std::env::temp_dir().join(format!("xime-compact-{}.prism.bin", std::process::id()));
    DictCompiler::compile(&[data("compact_dictionary_test.dict.yaml")], &table, &prism).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    let entries = dictionary.lookup_words("a", false);
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].text, "one");
    assert_eq!(entries[1].text, "two");
    let entries = dictionary.lookup_words("b", false);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].text, "three");
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}

#[test]
fn compiles_all_single_syllable_pack() {
    let table = std::env::temp_dir().join(format!(
        "xime-compact-pack-{}.table.bin",
        std::process::id()
    ));
    let prism = std::env::temp_dir().join(format!(
        "xime-compact-pack-{}.prism.bin",
        std::process::id()
    ));
    DictCompiler::compile(
        &[
            data("compact_dictionary_test.dict.yaml"),
            data("compact_dictionary_pack_test.dict.yaml"),
        ],
        &table,
        &prism,
    )
    .unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    let entries = dictionary.lookup_words("a", false);
    assert_eq!(entries.len(), 3);
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.text.as_str())
            .collect::<Vec<_>>(),
        vec!["one", "two", "four"]
    );
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}

#[test]
fn ready() {
    let table = std::env::temp_dir().join(format!("xime-ready-{}.table.bin", std::process::id()));
    let prism = std::env::temp_dir().join(format!("xime-ready-{}.prism.bin", std::process::id()));
    DictCompiler::compile(&[data("compact_dictionary_test.dict.yaml")], &table, &prism).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    assert!(dictionary.loaded());
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}
