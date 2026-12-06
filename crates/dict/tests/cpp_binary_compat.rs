//! 与 C++ librime 预编译产物做差分：读取 `full_compiled/build` 的
//! `rime_ice.table.bin` / `rime_ice.prism.bin`。
//!
//! 设置 `XIME_CPP_BUILD_DIR=/path/to/full_compiled/build` 后运行；未设置时跳过。

use std::path::PathBuf;

use algo::syllabifier::Syllabifier;
use dict::dictionary::Dictionary;

fn build_dir() -> Option<PathBuf> {
    std::env::var_os("XIME_CPP_BUILD_DIR").map(PathBuf::from)
}

fn open_rime_ice() -> Option<Dictionary> {
    let dir = build_dir()?;
    let table = dir.join("rime_ice.table.bin");
    let prism = dir.join("rime_ice.prism.bin");
    if !table.is_file() || !prism.is_file() {
        return None;
    }
    Some(Dictionary::open(&table, &prism).expect("open rime_ice"))
}

#[test]
fn cpp_table_weight_domain_matches() {
    let Some(dictionary) = open_rime_ice() else {
        eprintln!("skipped: XIME_CPP_BUILD_DIR not set");
        return;
    };
    let entries = dictionary.lookup_words("ni", false);
    assert_eq!(entries[0].text, "你");
    // C++ Table 存 log 权重；Dictionary 还原 -log(1e8) 后 log 域约 -4.25。
    let weight = entries[0].weight;
    assert!((-5.0..-3.5).contains(&weight), "unexpected weight {weight}");
    assert!(entries.iter().any(|entry| entry.text == "泥"));
}

#[test]
fn cpp_table_script_lookup_full_code() {
    let Some(dictionary) = open_rime_ice() else {
        eprintln!("skipped: XIME_CPP_BUILD_DIR not set");
        return;
    };
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    let farthest = syllabifier.build_syllable_graph("nihao", dictionary.prism(), &mut graph);
    assert!(farthest >= "nihao".len());
    let buckets = dictionary.lookup(&graph, 0, None).expect("lookup");
    let full = buckets.get(&5).expect("full match bucket");
    assert!(full.iter().any(|entry| entry.text == "你好"));
}

#[test]
fn cpp_table_reverse_lookup() {
    let Some(dir) = build_dir() else {
        eprintln!("skipped: XIME_CPP_BUILD_DIR not set");
        return;
    };
    let reverse_path = dir.join("rime_ice.reverse.bin");
    if !reverse_path.is_file() {
        return;
    }
    let reverse = storage::reverse::ReverseDb::load(&reverse_path).expect("load reverse");
    // rime_ice 的 reversedb 只包含单音节（单字）条目。
    assert_eq!(reverse.lookup("你").as_deref(), Some("ni"));
    assert_eq!(reverse.lookup("中").as_deref(), Some("zhong"));
}
