//! `columns` 映射与 `stem` 列收集。

use std::path::PathBuf;

use dict::dictionary::collect_stems;

fn data(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xime-columns-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(
        &path,
        "---\nname: columns_test\nversion: \"1\"\nsort: original\ncolumns:\n  - text\n  - weight\n  - code\n  - stem\n...\n你好\t10\tni hao\tnh\n",
    )
    .unwrap();
    path
}

#[test]
fn maps_named_columns_and_collects_stem() {
    let path = data("columns_test.dict.yaml");
    let stems = collect_stems(&[&path]).unwrap();
    assert_eq!(stems.get("你好").unwrap().len(), 1);
    assert!(stems.get("你好").unwrap().contains("nh"));
    let table = path.with_extension("table.bin");
    let prism = path.with_extension("prism.bin");
    dict::dictionary::DictCompiler::compile(&[&path], &table, &prism).unwrap();
    let _dictionary = dict::dictionary::Dictionary::open(&table, &prism).unwrap();
    let _ = std::fs::remove_file(table);
    let _ = std::fs::remove_file(prism);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
