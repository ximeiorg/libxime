//! 使用 C++ `dictionary_test.dict.yaml` 编译 Table/Prism，并做词典查询。

use std::collections::BTreeSet;
use std::path::PathBuf;

use algo::syllabifier::Syllabifier;
use dict::dictionary::{DictCompiler, Dictionary};

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn compile(name: &str) -> (Dictionary, PathBuf, PathBuf) {
    let table = std::env::temp_dir().join(format!("xime-{name}-{}.table.bin", std::process::id()));
    let prism = std::env::temp_dir().join(format!("xime-{name}-{}.prism.bin", std::process::id()));
    DictCompiler::compile(&[data("dictionary_test.dict.yaml")], &table, &prism).unwrap();
    (Dictionary::open(&table, &prism).unwrap(), table, prism)
}

#[test]
fn simple_lookup() {
    let (dictionary, table, prism) = compile("dict-simple");
    let entries = dictionary.lookup_words("zhong", false);
    assert!(!entries.is_empty());
    assert_eq!(entries[0].text, "中");
    assert_eq!(dictionary.decode(&entries[0].code), vec!["zhong"]);
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}

#[test]
fn predictive_lookup() {
    let (dictionary, table, prism) = compile("dict-predictive");
    let entries = dictionary.lookup_words("z", true);
    assert!(!entries.is_empty());
    // 去掉编译期简拼后，预测按完整音节桶 + 权重排序；"咋"仍在 "za" 桶中。
    assert!(entries.iter().any(|entry| entry.text == "咋"));
    assert_eq!(dictionary.decode(&entries[0].code), vec!["za"]);
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}

#[test]
fn script_lookup() {
    let (dictionary, table, prism) = compile("dict-script");
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    syllabifier.build_syllable_graph("shurufa", &dictionary_prism(&prism), &mut graph);
    let result = dictionary.lookup(&graph, 0, None).expect("lookup");
    assert!(result.contains_key(&3));
    assert!(!result[&3].is_empty());
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}

#[test]
fn script_lookup_with_exclude() {
    let (dictionary, table, prism) = compile("dict-exclude");
    let mut blacklist = BTreeSet::new();
    blacklist.insert("给".to_string());
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    syllabifier.build_syllable_graph("gei", &dictionary_prism(&prism), &mut graph);
    assert!(dictionary.lookup(&graph, 0, Some(&blacklist)).is_none());
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}

fn dictionary_prism(path: &PathBuf) -> storage::Prism<'static> {
    let bytes: &'static [u8] = Box::leak(std::fs::read(path).unwrap().into_boxed_slice());
    storage::Prism::from_bytes(bytes).unwrap()
}

fn compiled(name: &str) -> Dictionary {
    let (dictionary, table, prism) = compile(name);
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
    dictionary
}

#[test]
fn predictive_lookup_order() {
    let dictionary = compiled("dict-order-z");
    let entries = dictionary.lookup_words("z", true);
    assert!(entries.len() >= 50);
    for window in entries.windows(2).skip(1) {
        if window[0].remaining_code_length == window[1].remaining_code_length {
            assert!(window[0].weight >= window[1].weight);
        } else {
            assert!(window[0].remaining_code_length < window[1].remaining_code_length);
        }
    }

    let dictionary = compiled("dict-order-empty");
    let entries = dictionary.lookup_words("", true);
    assert!(entries.len() >= 1000);
    for window in entries.windows(2).skip(1) {
        if window[0].remaining_code_length == window[1].remaining_code_length {
            assert!(window[0].weight >= window[1].weight);
        } else {
            assert!(window[0].remaining_code_length < window[1].remaining_code_length);
        }
    }
}

#[test]
fn copied_iterators_are_independent() {
    let dictionary = compiled("dict-copy");
    let entries = dictionary.lookup_words("z", true);
    assert!(!entries.is_empty());
    let copy = entries.clone();
    let assigned = entries.clone();
    let drain = |items: Vec<dict::DictEntry>| {
        items
            .into_iter()
            .map(|entry| entry.text)
            .collect::<Vec<_>>()
    };
    let from_copy = drain(copy);
    let from_assigned = drain(assigned);
    let from_original = drain(entries);
    assert_eq!(from_original, from_copy);
    assert_eq!(from_original, from_assigned);
}

#[test]
fn skip_drops_cached_entry() {
    let dictionary = compiled("dict-skip");
    let peeked = dictionary.lookup_words("z", true);
    let fresh = dictionary.lookup_words("z", true);
    assert!(peeked.len() > 3);
    let a = &peeked[3];
    let b = &fresh[3];
    assert_eq!(a.text, b.text);
    assert_eq!(dictionary.decode(&a.code), dictionary.decode(&b.code));
}

#[test]
fn table_lookup_with_exclude() {
    let dictionary = compiled("dict-table-exclude");
    let mut blacklist = BTreeSet::new();
    blacklist.insert("给".to_string());
    let entries = dictionary.lookup_words_filtered("gei", true, Some(&blacklist));
    assert!(entries.is_empty());
}

#[test]
fn long_phrase_matches_extra_code_end() {
    let (dictionary, table, prism) = compile("dict-long-phrase");
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    syllabifier.build_syllable_graph("buhaoyisi", &dictionary_prism(&prism), &mut graph);
    let result = dictionary.lookup(&graph, 0, None).expect("lookup");
    // 4 音节词条必须落在第 4 个音节之后的桶，而不是 3 音节桶。
    let entries = result.get(&9).expect("end_pos 9");
    let entry = entries
        .iter()
        .find(|entry| entry.text == "不好意思")
        .expect("long phrase");
    assert_eq!(
        dictionary.decode(&entry.code),
        vec!["bu", "hao", "yi", "si"]
    );
    assert_eq!(entry.remaining_code_length, 0);
    assert!(
        result
            .get(&7)
            .is_none_or(|entries| !entries.iter().any(|entry| entry.text == "不好意思"))
    );
    // 写侧校验：tail 页的 LongEntry 必须带 1 个 extra_code，且 code() 仍是完整 4 音节。
    let accessor = dictionary.table().query_phrases(&entry.code);
    assert_eq!(accessor.code(), entry.code);
    assert_eq!(accessor.extra_code().map(<[i32]>::len), Some(1));
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}

#[test]
fn compile_writes_dict_file_checksum() {
    let table =
        std::env::temp_dir().join(format!("xime-checksum-{}.table.bin", std::process::id()));
    let prism =
        std::env::temp_dir().join(format!("xime-checksum-{}.prism.bin", std::process::id()));
    let dict = data("dictionary_test.dict.yaml");
    DictCompiler::compile(&[&dict], &table, &prism).unwrap();
    let expected = common::crc32::checksum_file(&dict).unwrap();
    let table_bytes = std::fs::read(&table).unwrap();
    let prism_bytes = std::fs::read(&prism).unwrap();
    assert_eq!(
        u32::from_le_bytes(table_bytes[32..36].try_into().unwrap()),
        expected
    );
    assert_eq!(
        u32::from_le_bytes(prism_bytes[32..36].try_into().unwrap()),
        expected
    );
    // 未传 schema 时 schema checksum 为 0，与 C++ `schema_file.empty()` 一致。
    assert_eq!(
        u32::from_le_bytes(prism_bytes[36..40].try_into().unwrap()),
        0
    );
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
}
