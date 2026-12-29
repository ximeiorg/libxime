//! W4.1/W4.2：词典收集、权重、预设词表、编码器作用范围与反查产物。

use std::path::{Path, PathBuf};

use algo::syllabifier::Syllabifier;
use common::crc32::Crc32;
use dict::dictionary::{
    DictCompiler, Dictionary, LOG_WEIGHT_OFFSET, expected_dict_checksum, expected_dict_checksum_in,
};
use engine::syllable::SyllableGraph;
use storage::reverse::ReverseDb;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xime-compile-w4-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_file(dir: &Path, name: &str, content: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

fn find(dictionary: &Dictionary, input: &str, text: &str) -> Option<dict::DictEntry> {
    dictionary
        .lookup_words(input, false)
        .into_iter()
        .find(|entry| entry.text == text)
}

fn lookup_in_graph(dictionary: &Dictionary, input: &str, text: &str) -> Option<dict::DictEntry> {
    let mut syllabifier = Syllabifier::new("");
    let mut graph = SyllableGraph::default();
    syllabifier.build_syllable_graph(input, dictionary.prism(), &mut graph);
    dictionary
        .lookup(&graph, 0, None)?
        .into_values()
        .flatten()
        .find(|entry| entry.text == text)
}

fn checksum(paths: &[&Path]) -> u32 {
    let mut crc = Crc32::new(0);
    for path in paths {
        crc.process_file(path).unwrap();
    }
    crc.checksum()
}

#[test]
fn import_tables_is_direct_only_and_checksum_matches_source_scope() {
    let dir = temp_dir("imports");
    let main = write_file(
        &dir,
        "main.dict.yaml",
        "---\nname: main\nversion: \"1\"\nimport_tables:\n  - imported\n  - main\n...\n你\tni\t10\n",
    );
    let imported = write_file(
        &dir,
        "imported.dict.yaml",
        "---\nname: imported\nversion: \"1\"\nimport_tables:\n  - nested\n...\n好\thao\t5\n",
    );
    let nested = write_file(
        &dir,
        "nested.dict.yaml",
        "---\nname: nested\nversion: \"1\"\n...\n吗\tma\t3\n",
    );
    let table = dir.join("main.table.bin");
    let prism = dir.join("main.prism.bin");
    DictCompiler::compile(&[&main], &table, &prism).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    assert!(find(&dictionary, "ni", "你").is_some());
    assert!(find(&dictionary, "hao", "好").is_some());
    assert!(
        find(&dictionary, "ma", "吗").is_none(),
        "递归 import 不应被收集"
    );
    let expected = checksum(&[main.as_path(), imported.as_path()]);
    assert_eq!(expected_dict_checksum(&[&main]), expected);
    assert_eq!(dictionary.table().dict_file_checksum(), expected);
    assert_ne!(expected, checksum(&[&nested]));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn preset_vocabulary_and_percent_weights_use_resolved_weights() {
    let dir = temp_dir("weights");
    write_file(&dir, "vocab.txt", "甲乙\t100\n丙\t80\n丁\t77\n戊\t200\n");
    let dict = write_file(
        &dir,
        "main.dict.yaml",
        "---\nname: main\nversion: \"1\"\nvocabulary: vocab\n...\n甲\ta\t10\n乙\tb\t10\n丙\tc\t50%\n丁\td\n戊\te\t25%\n",
    );
    let table = dir.join("main.table.bin");
    let prism = dir.join("main.prism.bin");
    DictCompiler::compile(&[&dict], &table, &prism).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();

    let weight_of = |input: &str, text: &str| -> f64 {
        if let Some(entry) = find(&dictionary, input, text) {
            return entry.weight;
        }
        lookup_in_graph(&dictionary, input, text)
            .unwrap_or_else(|| panic!("missing {text} for {input}"))
            .weight
    };
    let approx = |actual: f64, surface: f64| -> bool {
        (actual - (surface.ln() - LOG_WEIGHT_OFFSET)).abs() < 1e-6
    };
    // 50% * preset(丙)=80 -> 40
    assert!(approx(weight_of("c", "丙"), 40.0));
    // 空权重回落 preset(丁)=77
    assert!(approx(weight_of("d", "丁"), 77.0));
    // 25% * preset(戊)=200 -> 50
    assert!(approx(weight_of("e", "戊"), 50.0));
    // preset 中的多字词通过脚本编码加入：甲(a) 乙(b) -> a b
    assert!(approx(weight_of("ab", "甲乙"), 100.0));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn preset_vocabulary_resolves_user_then_shared_dirs() {
    let root = temp_dir("preset-shared");
    let user = root.join("user");
    let shared = root.join("shared");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    write_file(&shared, "vocab.txt", "甲乙\t100\n");
    let dict = write_file(
        &user,
        "main.dict.yaml",
        "---\nname: main\nversion: \"1\"\nvocabulary: vocab\n...\n甲\ta\t10\n乙\tb\t10\n",
    );
    let table = user.join("main.table.bin");
    let prism = user.join("main.prism.bin");
    dict::dictionary::DictCompiler::compile_with_schema_checksum_in(
        &[&dict],
        &table,
        &prism,
        &std::collections::BTreeMap::new(),
        None,
        0,
        &[user.clone(), shared.clone()],
    )
    .unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    assert!(lookup_in_graph(&dictionary, "ab", "甲乙").is_some());
    assert_eq!(
        dictionary.table().dict_file_checksum(),
        expected_dict_checksum_in(&[&dict], &[user.clone(), shared.clone()])
    );
    // 用户目录优先：覆盖 shared 同名词表。
    write_file(&user, "vocab.txt", "甲乙\t100\n乙丙\t100\n");
    write_file(&shared, "vocab.txt", "甲乙\t100\n");
    let table2 = user.join("main2.table.bin");
    let prism2 = user.join("main2.prism.bin");
    dict::dictionary::DictCompiler::compile_with_schema_checksum_in(
        &[&dict],
        &table2,
        &prism2,
        &std::collections::BTreeMap::new(),
        None,
        0,
        &[user.clone(), shared],
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn preset_filters_do_not_filter_explicit_entries() {
    let dir = temp_dir("preset-filters");
    write_file(&dir, "essay.txt", "丙丁\t10\n甲乙\t100\n甲乙丙\t100\n");
    let dict = write_file(
        &dir,
        "main.dict.yaml",
        "---\nname: main\nversion: \"1\"\nuse_preset_vocabulary: true\nmax_phrase_length: 2\nmin_phrase_weight: 50\n...\n甲\ta\t1\n乙\tb\t1\n丙\tc\t1\n丁\td\t1\n甲乙丙\ta b c\t1\n",
    );
    let table = dir.join("main.table.bin");
    let prism = dir.join("main.prism.bin");
    DictCompiler::compile(&[&dict], &table, &prism).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();
    assert!(
        lookup_in_graph(&dictionary, "abc", "甲乙丙").is_some(),
        "显式词条不受 preset max_phrase_length/min_phrase_weight 过滤"
    );
    assert!(
        lookup_in_graph(&dictionary, "ab", "甲乙").is_some(),
        "preset 中合格词应加入"
    );
    assert!(
        lookup_in_graph(&dictionary, "cd", "丙丁").is_none(),
        "preset 低于 min_phrase_weight 应过滤"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn encoder_rules_apply_only_to_auto_encoded_entries() {
    let dir = temp_dir("encoder-scope");
    let dict = write_file(
        &dir,
        "main.dict.yaml",
        "---\nname: main\nversion: \"1\"\nencoder:\n  rules:\n    - length_equal: 2\n      formula: AaBa\n...\n甲\ta\t10\n乙\tb\t10\n丙\tc\t10\n丁\td\t10\n甲乙\ta b\t10\n丙丁\t\t10\n",
    );
    let table = dir.join("main.table.bin");
    let prism = dir.join("main.prism.bin");
    DictCompiler::compile(&[&dict], &table, &prism).unwrap();
    let dictionary = Dictionary::open(&table, &prism).unwrap();

    let explicit = lookup_in_graph(&dictionary, "ab", "甲乙").expect("explicit entry");
    assert_eq!(
        dictionary.decode(&explicit.code),
        vec!["a", "b"],
        "显式编码不应被规则编码器改写"
    );
    let auto = lookup_in_graph(&dictionary, "cd", "丙丁").expect("auto entry");
    assert_eq!(
        dictionary.decode(&auto.code),
        vec!["cd"],
        "无编码词条应走规则编码器"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn rule_encoder_reverse_db_records_dict_settings_and_checksum() {
    let dir = temp_dir("reverse-settings");
    let dict = write_file(
        &dir,
        "main.dict.yaml",
        "---\nname: main\nversion: \"1\"\nencoder:\n  rules:\n    - length_equal: 2\n      formula: AaBa\n...\n甲\ta\t10\n乙\tb\t10\n丙\tc\t10\n丁\td\t10\n丙丁\t\t10\n",
    );
    let table = dir.join("main.table.bin");
    let prism = dir.join("main.prism.bin");
    DictCompiler::compile(&[&dict], &table, &prism).unwrap();
    let reverse = ReverseDb::load(dir.join("main.reverse.bin")).expect("reverse.bin");
    assert_eq!(reverse.dict_file_checksum(), checksum(&[dict.as_path()]));
    assert!(
        reverse.dict_settings().contains("encoder"),
        "规则编码词典应把 DictSettings 写入 reverse.bin：{:?}",
        reverse.dict_settings()
    );
    assert_eq!(reverse.lookup("丙丁").as_deref(), Some("cd"));
    let _ = std::fs::remove_dir_all(dir);
}
