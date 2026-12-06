//! 用同一份 `rime_ice.dict.yaml` 编译 Rust table/prism，与 C++ 预编译产物
//! 对比候选与权重。
//!
//! 设置 `XIME_CPP_FULL_DIR=/path/to/full_compiled` 后运行；未设置时跳过。
//! 该测试会重新编译 44MB 词库，默认不随 workspace 测试执行。

use std::path::PathBuf;

use algo::syllabifier::Syllabifier;
use config::ConfigCompiler;
use dict::dictionary::{DictCompiler, Dictionary};

fn entries_for(dictionary: &Dictionary, code: &str) -> Vec<(String, f64)> {
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    if syllabifier.build_syllable_graph(code, dictionary.prism(), &mut graph) == 0 {
        return Vec::new();
    }
    let Some(buckets) = dictionary.lookup(&graph, 0, None) else {
        return Vec::new();
    };
    let mut result: Vec<(String, f64)> = buckets
        .get(&(code.len() as i32))
        .map(|entries| {
            entries
                .iter()
                .map(|entry| (entry.text.clone(), entry.weight))
                .collect()
        })
        .unwrap_or_default();
    result.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    result
}

#[test]
fn compiled_rime_ice_matches_cpp_candidates_and_weights() {
    let Some(root) = std::env::var_os("XIME_CPP_FULL_DIR").map(PathBuf::from) else {
        eprintln!("skipped: XIME_CPP_FULL_DIR not set");
        return;
    };
    if !root.join("rime_ice.dict.yaml").is_file() {
        return;
    }
    let loader = |resource: &str| {
        let plain = root.join(format!("{resource}.yaml"));
        if plain.is_file() {
            return std::fs::read_to_string(plain).ok();
        }
        std::fs::read_to_string(root.join(format!("{resource}.schema.yaml"))).ok()
    };
    let mut compiler = ConfigCompiler::new(&loader);
    let schema = compiler.compile("rime_ice").expect("schema");
    let out = std::env::temp_dir().join(format!("xime-rime-ice-parity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let table = out.join("rime_ice.table.bin");
    let prism = out.join("rime_ice.prism.bin");
    let dict_path = root.join("rime_ice.dict.yaml");
    let char_codes = dict::dictionary::collect_char_codes(&[&dict_path]).expect("char codes");
    let schema_path = root.join("build/rime_ice.schema.yaml");
    let schema_checksum = dict::dictionary::checksum_file(&schema_path).unwrap_or(0);
    DictCompiler::compile_with_schema_checksum(
        &[&dict_path],
        &table,
        &prism,
        &char_codes,
        Some(&schema),
        schema_checksum,
    )
    .expect("compile");
    let ours = Dictionary::open(&table, &prism).unwrap();
    let cpp = Dictionary::open(
        &root.join("build/rime_ice.table.bin"),
        &root.join("build/rime_ice.prism.bin"),
    )
    .unwrap();
    assert_eq!(ours.table().num_syllables(), cpp.table().num_syllables());
    assert_eq!(ours.table().num_entries(), cpp.table().num_entries());
    assert_eq!(
        ours.table().dict_file_checksum(),
        cpp.table().dict_file_checksum()
    );
    assert_eq!(
        ours.prism().dict_file_checksum(),
        cpp.prism().dict_file_checksum()
    );
    assert_eq!(
        ours.prism().schema_file_checksum(),
        cpp.prism().schema_file_checksum()
    );
    for code in ["ni", "zhong", "nihao", "zhongguo", "woshi"] {
        let left = entries_for(&ours, code);
        let right = entries_for(&cpp, code);
        assert_eq!(left.len(), right.len(), "{code} entry count");
        for (a, b) in left.iter().zip(&right) {
            assert_eq!(a.0, b.0, "{code} text");
            assert!((a.1 - b.1).abs() < 1e-6, "{code} weight {} vs {}", a.1, b.1);
        }
    }
    let _ = std::fs::remove_dir_all(out);
}
