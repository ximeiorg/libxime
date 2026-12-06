//! 移植自 `librime/test/reverse_lookup_delimiter_test.cc` 的
//! `HonorsSchemaDelimiter`：反查/查询链路必须使用 schema 声明的分词符。

use std::path::PathBuf;

use algo::syllabifier::Syllabifier;
use dict::dictionary::{DictCompiler, Dictionary};
use engine::syllable::SyllableGraph;

fn data(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn lookup(input: &str, delimiter: &str) -> Vec<String> {
    let id = format!("{}-{}", std::process::id(), input.replace('\'', "_"));
    let table = std::env::temp_dir().join(format!("xime-rev-{id}.table.bin"));
    let prism = std::env::temp_dir().join(format!("xime-rev-{id}.prism.bin"));
    DictCompiler::compile(&[data("dictionary_test.dict.yaml")], &table, &prism).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    let mut syllabifier = Syllabifier::new(delimiter);
    let mut graph = SyllableGraph::default();
    let consumed = syllabifier.build_syllable_graph(input, dictionary.prism(), &mut graph);
    let mut texts = Vec::new();
    if consumed == input.len()
        && let Some(entries) = dictionary.lookup(&graph, 0, None)
        && let Some((_, last)) = entries.iter().next_back()
    {
        texts.extend(last.iter().map(|entry| entry.text.clone()));
    }
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
    texts
}

#[test]
fn honors_schema_delimiter() {
    assert!(lookup("xian", " '").iter().any(|text| text == "西安"));
    assert!(lookup("xi'an", " '").iter().any(|text| text == "西安"));
}
