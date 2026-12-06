use std::collections::BTreeMap;

use algo::syllabifier::Syllabifier;
use dict::dictionary::{DictCompiler, Dictionary};

fn char_codes(pairs: &[(&str, &[&str])]) -> BTreeMap<String, Vec<Vec<String>>> {
    let mut map = BTreeMap::new();
    for (text, codes) in pairs {
        map.insert(
            text.to_string(),
            codes
                .iter()
                .map(|code| code.split_whitespace().map(str::to_string).collect())
                .collect(),
        );
    }
    map
}

#[test]
fn encoder_rules_encode_auto_phrase() {
    let dir = std::env::temp_dir().join(format!("xime-encoder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dict = dir.join("test.dict.yaml");
    std::fs::write(
        &dict,
        "---\nname: test\nversion: \"1\"\nsort: original\nencoder:\n  rules:\n    - length_equal: 2\n      formula: AaAbBaBb\n...\n工\ta\t10\n戈\tb\t10\n工戈\t\t20\n",
    )
    .unwrap();
    let codes = char_codes(&[("工", &["a"]), ("戈", &["b"])]);
    let table = dir.join("test.table.bin");
    let prism = dir.join("test.prism.bin");
    DictCompiler::compile_with_encoder(&[&dict], &table, &prism, &codes).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    syllabifier.build_syllable_graph("abab", dictionary.prism(), &mut graph);
    let buckets = dictionary.lookup(&graph, 0, None).expect("lookup abab");
    assert!(
        buckets.values().flatten().any(|entry| entry.text == "工戈"),
        "{buckets:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn preset_vocabulary_adds_words_with_weights() {
    let dir = std::env::temp_dir().join(format!("xime-preset-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("essay.txt"), "工戈\t123\n").unwrap();
    let dict = dir.join("test.dict.yaml");
    std::fs::write(
        &dict,
        "---\nname: test\nversion: \"1\"\nuse_preset_vocabulary: true\n...\n工\ta\t10\n戈\tb\t10\n",
    )
    .unwrap();
    let codes = char_codes(&[("工", &["a"]), ("戈", &["b"])]);
    let table = dir.join("test.table.bin");
    let prism = dir.join("test.prism.bin");
    DictCompiler::compile_with_encoder(&[&dict], &table, &prism, &codes).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    syllabifier.build_syllable_graph("ab", dictionary.prism(), &mut graph);
    let buckets = dictionary.lookup(&graph, 0, None).expect("lookup ab");
    assert!(
        buckets.values().flatten().any(|entry| entry.text == "工戈"),
        "{buckets:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
