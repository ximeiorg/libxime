use dict::dictionary::{DictCompiler, collect_char_codes};

#[test]
fn encodes_dictionary_without_code_column() {
    let dir = std::env::temp_dir().join(format!("xime-no-code-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let chars = dir.join("chars.dict.yaml");
    std::fs::write(
        &chars,
        "---\nname: chars\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n",
    )
    .unwrap();
    let words = dir.join("no_code.dict.yaml");
    std::fs::write(
        &words,
        "---\nname: no_code\nversion: \"1\"\nsort: original\ncolumns:\n  - text\n  - weight\n...\n你好\t10\n",
    )
    .unwrap();
    let codes = collect_char_codes(&[&chars]).unwrap();
    assert_eq!(codes.get("你").unwrap(), &vec![vec!["ni".to_string()]]);
    let table = dir.join("no_code.table.bin");
    let prism = dir.join("no_code.prism.bin");
    DictCompiler::compile_with_encoder(&[&words], &table, &prism, &codes).unwrap();
    let bytes = std::fs::read(&table).unwrap();
    assert!(bytes.len() > 64);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn keeps_multiple_pronunciations_for_encoding() {
    let dir = std::env::temp_dir().join(format!("xime-duoyin-encode-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let chars = dir.join("chars.dict.yaml");
    std::fs::write(
        &chars,
        "---\nname: chars\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n你\tli\t5\n你\tmi\t0.1\n",
    )
    .unwrap();
    let words = dir.join("words.dict.yaml");
    std::fs::write(
        &words,
        "---\nname: words\nversion: \"1\"\nsort: original\ncolumns:\n  - text\n  - weight\n...\n你\t10\n",
    )
    .unwrap();
    let codes = collect_char_codes(&[&chars]).unwrap();
    assert_eq!(codes.get("你").unwrap().len(), 2, "5% 权重阈值应过滤 mi");
    let table = dir.join("words.table.bin");
    let prism = dir.join("words.prism.bin");
    DictCompiler::compile_with_encoder(&[&words], &table, &prism, &codes).unwrap();
    let dictionary = dict::dictionary::Dictionary::open(&table, &prism).unwrap();
    assert_eq!(dictionary.table().num_entries(), 2);
    let _ = std::fs::remove_dir_all(dir);
}
