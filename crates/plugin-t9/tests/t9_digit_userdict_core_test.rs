//! 移植自 `librime-t9/test/t9_digit_userdict_core_test.cc`。
#![allow(clippy::approx_constant)]

use plugin_t9::digit_userdict_core::{Entry, StorageOpKind, T9DigitUserDictCore};

fn lookup_texts(core: &T9DigitUserDictCore, key: &str) -> Vec<String> {
    core.lookup(key, 0)
        .into_iter()
        .map(|entry| entry.text)
        .collect()
}

fn get_update_value(ops: &[plugin_t9::digit_userdict_core::StorageOp], key: &str) -> String {
    ops.iter()
        .find(|op| op.kind == StorageOpKind::Update && op.key == key)
        .map(|op| op.value.clone())
        .unwrap_or_default()
}

fn has_erase_of(ops: &[plugin_t9::digit_userdict_core::StorageOp], key: &str) -> bool {
    ops.iter()
        .any(|op| op.kind == StorageOpKind::Erase && op.key == key)
}

#[test]
fn build_lookup_key_pure_digits() {
    assert_eq!(T9DigitUserDictCore::build_lookup_key("54482"), "54482");
    assert_eq!(T9DigitUserDictCore::build_lookup_key(""), "");
}

#[test]
fn build_lookup_key_with_left_select() {
    assert_eq!(T9DigitUserDictCore::build_lookup_key("j'4482"), "4482:j");
    assert_eq!(T9DigitUserDictCore::build_lookup_key("ji'4482"), "4482:ji");
    assert_eq!(T9DigitUserDictCore::build_lookup_key("JI'4482"), "4482:ji");
}

#[test]
fn build_lookup_key_no_digits() {
    assert_eq!(T9DigitUserDictCore::build_lookup_key("km"), "km");
    assert_eq!(T9DigitUserDictCore::build_lookup_key("k'm'"), "km");
    assert_eq!(T9DigitUserDictCore::build_lookup_key("'"), "");
}

#[test]
fn pinyin_to_full_code_multi_syllable() {
    assert_eq!(
        T9DigitUserDictCore::pinyin_to_full_code("ji hu biao"),
        "54482426"
    );
    assert_eq!(T9DigitUserDictCore::pinyin_to_full_code("ji hua"), "54482");
}

#[test]
fn pinyin_to_full_code_invalid() {
    assert_eq!(T9DigitUserDictCore::pinyin_to_full_code(""), "");
}

#[test]
fn key_value_roundtrip() {
    let entry = Entry {
        text: "几户表".into(),
        pinyin: "ji hu biao".into(),
        dee: 3.14159265358979,
        commits: 7,
        last_tick: 123_456_789,
        full_code: "54482426".into(),
        input_digits: "54482".into(),
    };
    let key = T9DigitUserDictCore::build_key(&entry.input_digits, &entry.full_code, &entry.text);
    assert_eq!(key, "54482\t54482426\t几户表");
    let (input, code, text) = T9DigitUserDictCore::parse_key(&key).unwrap();
    assert_eq!(input, "54482");
    assert_eq!(code, "54482426");
    assert_eq!(text, "几户表");

    let packed = T9DigitUserDictCore::pack_value(&entry);
    let unpacked = T9DigitUserDictCore::unpack_value(&packed).unwrap();
    assert_eq!(unpacked.pinyin, "ji hu biao");
    assert_eq!(unpacked.commits, 7);
    assert_eq!(unpacked.last_tick, 123_456_789);
    assert!((unpacked.dee - 3.14159265358979).abs() < 1e-12);
}

#[test]
fn unpack_value_invalid() {
    assert!(T9DigitUserDictCore::unpack_value("garbage").is_none());
    assert!(T9DigitUserDictCore::unpack_value("p=x c=bad d=1.0 t=1").is_none());
}

#[test]
fn memorize_new_word_lookup_by_dee() {
    let mut core = T9DigitUserDictCore::new();
    let ops = core.memorize("54482", "几户表", "ji hu biao");
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].kind, StorageOpKind::Update);
    assert_eq!(ops[0].key, "54482\t54482426\t几户表");
    assert!(!ops[0].value.is_empty());
    let entries = core.lookup("54482", 0);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].text, "几户表");
    assert_eq!(entries[0].commits, 1);
    assert_eq!(entries[0].dee, 1.0);
}

#[test]
fn lookup_empty_for_unmatched_key() {
    let mut core = T9DigitUserDictCore::new();
    core.memorize("54482", "几户表", "ji hu biao");
    assert!(core.lookup("5432", 0).is_empty());
    assert!(core.lookup("abc555", 0).is_empty());
    assert_eq!(core.lookup("54482", 0).len(), 1);
}

#[test]
fn memorize_repeat_updates_commits_and_dee() {
    let mut core = T9DigitUserDictCore::new();
    core.memorize("54482", "几户表", "ji hu biao");
    let ops = core.memorize("54482", "几户表", "ji hu biao");
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].kind, StorageOpKind::Update);
    let entries = core.lookup("54482", 0);
    assert_eq!(entries[0].commits, 2);
    assert!((entries[0].dee - (1.0 + (-0.005f64).exp())).abs() < 1e-9);
}

#[test]
fn memorize_input_digits_migration() {
    let mut core = T9DigitUserDictCore::new();
    core.memorize("54482", "几户表", "ji hu biao");
    let ops = core.memorize("54482426", "几户表", "ji hu biao");
    assert_eq!(ops.len(), 2);
    assert!(has_erase_of(&ops, "54482\t54482426\t几户表"));
    assert!(!get_update_value(&ops, "54482426\t54482426\t几户表").is_empty());
    assert!(core.lookup("54482", 0).is_empty());
    assert_eq!(lookup_texts(&core, "54482426").len(), 1);
}

#[test]
fn lookup_sort_by_dee_then_commits() {
    let mut core = T9DigitUserDictCore::new();
    core.memorize("54482", "几户表", "ji hu biao");
    core.memorize("54482", "几户表", "ji hu biao");
    core.memorize("54482", "几户啊", "ji hu a");
    let texts = lookup_texts(&core, "54482");
    assert_eq!(texts, vec!["几户表", "几户啊"]);
}

#[test]
fn lookup_left_select_restores_full_digits() {
    let mut core = T9DigitUserDictCore::new();
    core.memorize("54482", "几户啊", "ji hu a");
    core.memorize("54482", "梨花", "li hua");
    core.memorize("482:ji", "里股草", "li gu cao");

    let texts = lookup_texts(&core, "482:ji");
    assert_eq!(texts, vec!["里股草", "几户啊"]);
    assert_eq!(lookup_texts(&core, "4482:j").len(), 0);

    core.memorize("4482:j", "三户地", "san hu di");
    assert_eq!(lookup_texts(&core, "4482:j"), vec!["三户地"]);
    assert_eq!(lookup_texts(&core, "482:li"), vec!["梨花"]);
}

#[test]
fn lookup_left_select_no_restore_for_pure_digits() {
    let mut core = T9DigitUserDictCore::new();
    core.memorize("54482", "几户啊", "ji hu a");
    assert_eq!(lookup_texts(&core, "54482"), vec!["几户啊"]);
    core.memorize("km", "昆明", "kun ming");
    assert_eq!(lookup_texts(&core, "km"), vec!["昆明"]);
}

#[test]
fn forget_decrement_and_remove() {
    let mut core = T9DigitUserDictCore::new();
    core.memorize("54482", "几户表", "ji hu biao");
    core.memorize("54482", "几户表", "ji hu biao");
    let ops = core.forget("54482", "几户表");
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].kind, StorageOpKind::Update);
    let entries = core.lookup("54482", 0);
    assert_eq!(entries[0].commits, 1);
    let dee_after_two = 1.0 + (-0.005f64).exp();
    assert!((entries[0].dee - dee_after_two * (-0.005f64).exp()).abs() < 1e-9);

    let ops = core.forget("54482", "几户表");
    assert_eq!(ops.len(), 1);
    assert_eq!(ops[0].kind, StorageOpKind::Erase);
    assert!(core.lookup("54482", 0).is_empty());
}

#[test]
fn forget_unknown_key_noop() {
    let mut core = T9DigitUserDictCore::new();
    assert!(core.forget("99999", "不存在").is_empty());
}

#[test]
fn formula_p_matches_rime_formula() {
    let dee = T9DigitUserDictCore::formula_d(1.0, 1.0, 0.0, 0.0);
    assert!((dee - 1.0).abs() < 0.001);
    let adjusted = T9DigitUserDictCore::formula_d(0.0, 2.0, dee, 1.0);
    let p = T9DigitUserDictCore::formula_p(0.0, 0.5, 2.0, adjusted);
    let quality = p + 1.2 + 1.0;
    assert!(quality > 2.19 && quality < 2.21);

    let mut dee = 0.0;
    for i in 1..=10 {
        dee = T9DigitUserDictCore::formula_d(1.0, i as f64, dee, (i - 1) as f64);
    }
    let adjusted = T9DigitUserDictCore::formula_d(0.0, 11.0, dee, 10.0);
    let p = T9DigitUserDictCore::formula_p(0.0, 10.0 / 11.0, 11.0, adjusted);
    let quality = p + 1.2 + 1.0;
    assert!(quality > 2.21 && quality < 2.23);
}

#[test]
fn formula_p_quality_scale_alignment() {
    let compute = |commits: i32, tick: i32| {
        let mut dee = 0.0;
        for i in 1..=commits {
            dee = T9DigitUserDictCore::formula_d(1.0, i as f64, dee, (i - 1) as f64);
        }
        let present = tick as f64 + 1.0;
        let adjusted = T9DigitUserDictCore::formula_d(0.0, present, dee, tick as f64);
        let p = T9DigitUserDictCore::formula_p(0.0, commits as f64 / present, present, adjusted);
        p + 1.2 + 1.0
    };
    assert!(compute(2, 2) > compute(1, 1));
    assert!(compute(3, 3) > compute(2, 2));
}

#[test]
fn insert_from_storage_rebuild_index() {
    let mut core = T9DigitUserDictCore::new();
    let e1 = Entry {
        text: "几户表".into(),
        pinyin: "ji hu biao".into(),
        dee: 1.995,
        commits: 2,
        last_tick: 5,
        full_code: "54482426".into(),
        input_digits: "54482".into(),
    };
    core.insert_from_storage(
        &T9DigitUserDictCore::build_key(&e1.input_digits, &e1.full_code, &e1.text),
        &T9DigitUserDictCore::pack_value(&e1),
    );
    let e2 = Entry {
        text: "几户啊".into(),
        pinyin: "ji hu a".into(),
        dee: 1.0,
        commits: 1,
        last_tick: 3,
        full_code: "544822".into(),
        input_digits: "54482".into(),
    };
    core.insert_from_storage(
        &T9DigitUserDictCore::build_key(&e2.input_digits, &e2.full_code, &e2.text),
        &T9DigitUserDictCore::pack_value(&e2),
    );
    assert_eq!(lookup_texts(&core, "54482"), vec!["几户表", "几户啊"]);
    core.reset();
    assert!(core.lookup("54482", 0).is_empty());
    assert_eq!(core.tick(), 0);
}

#[test]
fn insert_from_storage_ignores_bad_value() {
    let mut core = T9DigitUserDictCore::new();
    core.insert_from_storage("54482\t54482426\t几户表", "not-a-value");
    assert!(core.lookup("54482", 0).is_empty());
}

#[test]
fn storage_text_roundtrip() {
    let mut dict = T9DigitUserDictCore::new();
    dict.memorize("64", "你", "ni");
    let text = dict.export_storage();
    assert!(text.contains("你"));
    let mut other = T9DigitUserDictCore::new();
    assert_eq!(other.import_storage(&text), 1);
    assert_eq!(other.export_storage(), text);
}

#[test]
fn leveldb_digit_userdict_persists() {
    use plugin_t9::digit_userdict::T9DigitUserDict;
    let dir = std::env::temp_dir().join(format!("xime-t9-userdb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t9_digit_user.userdb");
    let mut dict = T9DigitUserDict::new(&path);
    dict.set_path(&path);
    assert!(dict.memorize("546", "ji", "ji"));
    assert!(!dict.lookup("546", 10).is_empty());
    dict.compact();
    drop(dict);

    let mut reopened = T9DigitUserDict::new(&path);
    reopened.set_path(&path);
    let entries = reopened.lookup("546", 10);
    assert!(
        entries.iter().any(|entry| entry.text == "ji"),
        "{entries:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
