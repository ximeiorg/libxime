//! 移植自 `librime/test/entry_collector_test.cc` 的前三个用例。

use std::io::Write;

use dict::EntryCollector;

fn temp_file(name: &str, contents: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "xime-entry-collector-{}-{name}",
        std::process::id()
    ));
    let mut file = std::fs::File::create(&path).unwrap();
    file.write_all(contents.as_bytes()).unwrap();
    path
}

#[test]
fn without_preset_does_not_collect_words() {
    let file = temp_file(
        "first.dict.yaml",
        "---\nname: first\nversion: '1'\n...\na\ta\t10\nb\tb\t20\nab\t\t30\n",
    );
    let mut collector = EntryCollector::new();
    assert!(collector.collect(&file));
    assert_eq!(collector.collection_size(), 0);
    collector.finish();
    assert!(!collector.has_preset());
    assert_eq!(collector.num_entries, 3);

    let entries = collector.entries.clone();
    for (text, code, weight) in [("a", "a", 10.0), ("b", "b", 20.0), ("ab", "a b", 30.0)] {
        let matches: Vec<_> = entries.iter().filter(|entry| entry.text == text).collect();
        assert_eq!(matches.len(), 1, "{text}");
        assert_eq!(matches[0].code, code);
        assert_eq!(matches[0].weight, weight);
    }
    let _ = std::fs::remove_file(file);
}

#[test]
fn multiple_word_codes_are_sorted_and_deduplicated() {
    let mut collector = EntryCollector::new();
    collector.create_entry("word", "z", "1");
    collector.create_entry("word", "a", "1");
    collector.create_entry("word", "a", "2");
    let codes = collector.translate_word("word");
    assert_eq!(codes, vec!["a", "z"]);
    assert_eq!(collector.num_entries, 2);
    assert_eq!(collector.entries[1].weight, 1.0);
}

#[test]
fn preserves_distinct_whitespace_in_codes() {
    let mut collector = EntryCollector::new();
    collector.create_entry("word", " a ", "1");
    collector.create_entry("word", "a", "2");
    let codes = collector.translate_word("word");
    assert_eq!(codes, vec![" a ", "a"]);
    assert_eq!(collector.num_entries, 2);
}

use algo::encoder::TableEncoder;
use config::Config;
use dict::entry_collector::{PhraseEncoder, TablePhraseEncoder};

#[test]
fn rule_based_encoder_builds_words_lazily() {
    let file = temp_file(
        "rule_based.dict.yaml",
        "---\nname: rule_based\nversion: '1'\n...\na\tx\t10\nb\ty\t10\nab\t\t5\n",
    );
    let mut config = Config::new();
    config.set_int("encoder/rules/@0/length_equal", 2);
    config.set_string("encoder/rules/@0/formula", "AaBa");
    let mut encoder = TableEncoder::new();
    assert!(encoder.load_settings(&config));

    let mut collector = EntryCollector::new();
    collector.set_encoder(Box::new(TablePhraseEncoder(encoder)));
    assert!(collector.collect(&file));
    collector.finish();

    let entry = collector
        .entries
        .iter()
        .find(|entry| entry.text == "ab")
        .expect("encoded ab");
    assert_eq!(entry.code, "xy");
    assert_eq!(entry.weight, 5.0);
    let _ = std::fs::remove_file(file);
}

struct FixedCodeEncoder;

impl PhraseEncoder for FixedCodeEncoder {
    fn encode_phrase(&mut self, phrase: &str, value: &str, collector: &mut EntryCollector) -> bool {
        collector.create_entry(phrase, "a", value);
        true
    }
}

#[test]
fn deduplicates_entries_added_during_encoding() {
    let file = temp_file(
        "duplicate_encoded.dict.yaml",
        "---\nname: duplicate_encoded\nversion: '1'\n...\nword\ta\t1\nword\t\t2\n",
    );
    let mut collector = EntryCollector::new();
    collector.set_encoder(Box::new(FixedCodeEncoder));
    assert!(collector.collect(&file));
    assert_eq!(collector.entries.len(), 1);
    collector.finish();
    assert_eq!(collector.num_entries, 1);
    assert_eq!(collector.entries[0].text, "word");
    assert_eq!(collector.entries[0].code, "a");
    assert_eq!(collector.entries[0].weight, 1.0);
    let _ = std::fs::remove_file(file);
}

#[test]
fn preset_weights_deduplication_and_release() {
    let preset = temp_file("preset.txt", "a\t100\nb\t80\nab\t60\nba\t40\n");
    let first = temp_file(
        "preset-first.dict.yaml",
        "---\nname: first\nversion: '1'\n...\na\ta\nb\tb\t50%\n",
    );
    let second = temp_file(
        "preset-second.dict.yaml",
        "---\nname: second\nversion: '1'\n...\nab\t\t50%\n",
    );
    let mut collector = EntryCollector::new();
    assert!(collector.load_preset(&preset));
    assert!(collector.has_preset());
    assert!(collector.collect(&first));
    assert!(collector.collect(&second));
    assert_eq!(collector.collection_size(), 3);
    collector.finish();
    assert!(!collector.has_preset());
    assert_eq!(collector.collection_size(), 0);
    assert_eq!(collector.num_entries, 4);

    for (text, code, weight) in [
        ("a", "a", 100.0),
        ("b", "b", 40.0),
        ("ab", "a b", 30.0),
        ("ba", "b a", 40.0),
    ] {
        let entry = collector
            .entries
            .iter()
            .find(|entry| entry.text == text)
            .expect(text);
        assert_eq!(entry.code, code, "{text}");
        assert_eq!(entry.weight, weight, "{text}");
    }
    let _ = std::fs::remove_file(preset);
    let _ = std::fs::remove_file(first);
    let _ = std::fs::remove_file(second);
}
