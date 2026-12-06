//! Wanxiang 真实词库的 `speller/algebra` 编译验证。
//! 设置 `WANXIANG_ROOT` 后运行；未设置时跳过。

use std::path::PathBuf;

use algo::syllabifier::Syllabifier;
use config::ConfigCompiler;
use dict::dictionary::{DictCompiler, Dictionary};

#[test]
fn wanxiang_algebra_adds_toneless_prism_keys() {
    let Some(root) = std::env::var_os("WANXIANG_ROOT").map(PathBuf::from) else {
        eprintln!("skipped: WANXIANG_ROOT not set");
        return;
    };
    let zi = root.join("dicts/zi.dict.yaml");
    if !zi.is_file() {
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
    let schema = compiler.compile("wanxiang").expect("schema");

    let dir = std::env::temp_dir().join(format!("xime-wanxiang-algebra-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let table = dir.join("zi.table.bin");
    let prism_path = dir.join("zi.prism.bin");
    DictCompiler::compile_with_schema(
        &[&zi],
        &table,
        &prism_path,
        &std::collections::BTreeMap::new(),
        Some(&schema),
    )
    .expect("compile zi");
    let bytes = std::fs::read(&prism_path).unwrap();
    let bytes: &'static [u8] = Box::leak(bytes.into_boxed_slice());
    let prism = storage::Prism::from_bytes(bytes).expect("prism");
    assert!(prism.get_value(b"ni").is_some(), "missing ni");
    assert!(
        prism.get_value(b"a").is_some(),
        "algebra should derive toneless a"
    );

    let dictionary = Dictionary::open(&table, &prism_path).expect("open");
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    assert!(syllabifier.build_syllable_graph("ni", dictionary.prism(), &mut graph) > 0);
    let entries = dictionary.lookup_words("ni", false);
    assert!(entries.iter().any(|entry| entry.text == "你"));
    let _ = std::fs::remove_dir_all(dir);
}
