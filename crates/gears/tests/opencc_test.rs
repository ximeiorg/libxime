//! 移植自 `librime/test/simplifier_test.cc` 的 OpenccTest 子集。
//! 使用 ferrous-opencc 的内置标准配置，不依赖外部 .ocd2 路径。

use ferrous_opencc::config::BuiltinConfig;
use gears::opencc::Opencc;

fn opencc(config: BuiltinConfig) -> Opencc {
    Opencc::from_builtin(config).expect("opencc")
}

fn contains(forms: &[String], value: &str) -> bool {
    forms.iter().any(|form| form == value)
}

#[test]
fn convert_word_exact_match() {
    let oc = opencc(BuiltinConfig::T2s);
    let forms = oc.convert_word("裡").expect("converted");
    assert_eq!(forms, vec!["里"]);
}

#[test]
fn convert_word_no_match() {
    let oc = opencc(BuiltinConfig::T2s);
    assert!(oc.convert_word("abc").is_none());
}

#[test]
fn convert_word_chain_expansion() {
    let oc = opencc(BuiltinConfig::S2twp);
    let forms = oc.convert_word("里").expect("converted");
    assert!(contains(&forms, "裡"));
    assert!(!contains(&forms, "裏"));
}

#[test]
fn convert_word_no_change_returns_false() {
    let oc = opencc(BuiltinConfig::T2s);
    assert!(oc.convert_word("里").is_none());
}

#[test]
fn convert_text_full_sentence() {
    let oc = opencc(BuiltinConfig::T2s);
    assert_eq!(oc.convert_text("電話號碼").as_deref(), Some("电话号码"));
}

#[test]
fn convert_text_no_change_returns_false() {
    let oc = opencc(BuiltinConfig::T2s);
    assert!(oc.convert_text("电话号码").is_none());
}

#[test]
fn convert_word_phrase_entry_s2twp() {
    let oc = opencc(BuiltinConfig::S2twp);
    let forms = oc.convert_word("内存").expect("converted");
    assert_eq!(forms, vec!["記憶體"]);
}

#[test]
fn convert_text_char_level_s2tw() {
    let oc = opencc(BuiltinConfig::S2tw);
    assert_eq!(oc.convert_text("内存").as_deref(), Some("內存"));
}

#[test]
fn convert_word_phrase_entry_tw2sp() {
    let oc = opencc(BuiltinConfig::Tw2sp);
    let forms = oc.convert_word("記憶體").expect("converted");
    assert_eq!(forms, vec!["内存"]);
}

#[test]
fn convert_text_char_level_t2s() {
    let oc = opencc(BuiltinConfig::T2s);
    assert_eq!(oc.convert_text("記憶體").as_deref(), Some("记忆体"));
}

#[test]
fn convert_text_s2twp_no_mechanical_replacement() {
    let oc = opencc(BuiltinConfig::S2twp);
    assert_eq!(oc.convert_text("内存").as_deref(), Some("記憶體"));
    assert_eq!(oc.convert_text("海内存知己").as_deref(), Some("海內存知己"));
}

#[test]
fn initialize_invalid_config_path() {
    let oc = Opencc::from_file("/nonexistent/invalid.json");
    assert!(oc.is_none());
}

#[test]
fn convert_word_multiple_values() {
    let converter = opencc(BuiltinConfig::S2t);
    let forms = converter.convert_word("里").unwrap();
    assert!(forms.len() >= 2);
    assert!(contains(&forms, "裏"));
    assert!(contains(&forms, "里"));
}

#[test]
fn convert_word_no_phrase_entry_s2tw() {
    let converter = opencc(BuiltinConfig::S2tw);
    assert!(converter.convert_word("内存").is_none());
}

#[test]
fn loads_custom_opencc_config_file() {
    let dir = std::env::temp_dir().join(format!("xime-opencc-custom-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dict.txt"), "微笑\t😊\n").unwrap();
    let json = r#"{
        "name": "custom-emoji",
        "segmentation": {"type": "mmseg", "dict": {"type": "text", "file": "dict.txt"}},
        "conversion_chain": [{"dict": {"type": "group", "dicts": [{"type": "text", "file": "dict.txt"}]}}]
    }"#;
    std::fs::write(dir.join("emoji.json"), json).unwrap();
    let converter = Opencc::from_file(dir.join("emoji.json")).expect("custom config loads");
    assert_eq!(converter.name(), "emoji");
    assert_eq!(converter.convert_text("微笑").as_deref(), Some("😊"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn text_dictionary_converts_words_and_text() {
    let dir = std::env::temp_dir().join(format!("xime-opencc-text-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("custom.txt");
    std::fs::write(&path, "# comment\n你\t您\n好\t佳\n").unwrap();
    let opencc = gears::opencc::Opencc::from_text_file(&path).expect("text opencc");
    assert_eq!(opencc.convert_text("你好"), Some("您佳".to_string()));
    assert_eq!(opencc.convert_word("你"), Some(vec!["您".to_string()]));
    assert_eq!(opencc.convert_text("abc"), None);
    let _ = std::fs::remove_dir_all(dir);
}
