//! 编译给定 dict，并与 C++ 预编译 table 做候选/权重对比。
use std::path::{Path, PathBuf};

use algo::syllabifier::Syllabifier;
use config::ConfigCompiler;
use dict::dictionary::{DictCompiler, Dictionary};

fn entries_for(dict: &Dictionary, code: &str) -> Vec<(String, f64)> {
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    if syllabifier.build_syllable_graph(code, dict.prism(), &mut graph) == 0 {
        return Vec::new();
    }
    let Some(buckets) = dict.lookup(&graph, 0, None) else {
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

fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("rime dir"));
    let loader = |resource: &str| {
        let plain = root.join(format!("{resource}.yaml"));
        if plain.is_file() {
            return std::fs::read_to_string(plain).ok();
        }
        std::fs::read_to_string(root.join(format!("{resource}.schema.yaml"))).ok()
    };
    let mut compiler = ConfigCompiler::new(&loader);
    let schema = compiler.compile("rime_ice").expect("schema");
    let out = PathBuf::from(std::env::args().nth(2).expect("out dir"));
    std::fs::create_dir_all(&out).unwrap();
    let table = out.join("rime_ice.table.bin");
    let prism = out.join("rime_ice.prism.bin");
    let started = std::time::Instant::now();
    DictCompiler::compile_with_schema(
        &[&root.join("rime_ice.dict.yaml")],
        &table,
        &prism,
        &std::collections::BTreeMap::new(),
        Some(&schema),
    )
    .expect("compile");
    eprintln!("compiled in {:?}", started.elapsed());
    let ours = Dictionary::open(&table, &prism).unwrap();
    let cpp = Dictionary::open(
        Path::new("/tmp/fx/full/build/rime_ice.table.bin"),
        Path::new("/tmp/fx/full/build/rime_ice.prism.bin"),
    )
    .unwrap();
    eprintln!(
        "syllables ours={} cpp={} entries ours={} cpp={}",
        ours.table().num_syllables(),
        cpp.table().num_syllables(),
        ours.table().num_entries(),
        cpp.table().num_entries()
    );
    for code in ["ni", "zhong", "nihao", "zhongguo", "woshi"] {
        let a = entries_for(&ours, code);
        let b = entries_for(&cpp, code);
        eprintln!("== {code}");
        for i in 0..5 {
            let left = a
                .get(i)
                .map(|(t, w)| format!("{t}:{w:.4}"))
                .unwrap_or_default();
            let right = b
                .get(i)
                .map(|(t, w)| format!("{t}:{w:.4}"))
                .unwrap_or_default();
            eprintln!("  ours {left:<24} cpp {right}");
        }
    }
}
