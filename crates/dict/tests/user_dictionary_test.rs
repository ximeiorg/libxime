//! 移植自上游同名测试 的非缓存/非事务用例。
#![allow(clippy::field_reassign_with_default)]

use dict::user_dictionary::{DictEntry, UserDictionary};

fn add(dict: &mut UserDictionary, code: &str, text: &str, commits: i32, tick: u64) {
    let value = format!("c={commits} d=0.5 t={tick}");
    assert!(dict.add_raw(&format!("{code} \t{text}"), &value));
}

fn lookup(dict: &UserDictionary, input: &str, text: &str, predictive: bool) -> Option<DictEntry> {
    dict.lookup_words(input, predictive)
        .into_iter()
        .find(|entry| entry.text == text)
}

#[test]
fn exact_match_fields() {
    let mut dict = UserDictionary::new();
    add(&mut dict, "ni", "你", 1, 50);
    dict.reload();
    let entry = lookup(&dict, "ni", "你", false).unwrap();
    assert_eq!(entry.text, "你");
    assert_eq!(entry.commit_count, 1);
}

#[test]
fn exact_match_multiple_entries() {
    let mut dict = UserDictionary::new();
    add(&mut dict, "da", "大", 1, 50);
    add(&mut dict, "da", "打", 1, 50);
    dict.reload();
    assert_eq!(lookup(&dict, "da", "大", false).unwrap().text, "大");
    assert_eq!(lookup(&dict, "da", "打", false).unwrap().text, "打");
}

#[test]
fn update_entry_after_lookup() {
    let mut dict = UserDictionary::new();
    add(&mut dict, "ni", "你", 1, 50);
    dict.reload();
    assert_eq!(lookup(&dict, "ni", "你", false).unwrap().commit_count, 1);
    let mut update = DictEntry::default();
    update.text = "你".into();
    update.custom_code = "ni".into();
    update.commit_count = 1;
    assert!(dict.update_entry(&update, 1));
    assert!(lookup(&dict, "ni", "你", false).unwrap().commit_count >= 1);
}

#[test]
fn add_new_entry_via_update_entry() {
    let mut dict = UserDictionary::new();
    let mut entry = DictEntry::default();
    entry.text = "泥".into();
    entry.custom_code = "ni".into();
    entry.commit_count = 1;
    assert!(dict.update_entry(&entry, 1));
    assert_eq!(lookup(&dict, "ni", "泥", false).unwrap().text, "泥");
}

#[test]
fn delete_entry() {
    let mut dict = UserDictionary::new();
    add(&mut dict, "shi", "是", 1, 50);
    dict.reload();
    assert!(lookup(&dict, "shi", "是", false).is_some());
    let mut del = DictEntry::default();
    del.text = "是".into();
    del.custom_code = "shi".into();
    assert!(dict.update_entry(&del, -1));
    assert!(lookup(&dict, "shi", "是", false).is_none());
}

#[test]
fn delete_then_revive() {
    let mut dict = UserDictionary::new();
    add(&mut dict, "bu", "不", 1, 50);
    dict.reload();
    let mut del = DictEntry::default();
    del.text = "不".into();
    del.custom_code = "bu".into();
    assert!(dict.update_entry(&del, -1));
    let mut revive = DictEntry::default();
    revive.text = "不".into();
    revive.custom_code = "bu".into();
    assert!(dict.update_entry(&revive, 1));
    assert!(lookup(&dict, "bu", "不", false).is_some());
}

#[test]
fn batch_add_then_lookup() {
    let mut dict = UserDictionary::new();
    for i in 0..50 {
        let mut entry = DictEntry::default();
        entry.text = format!("test{i}");
        entry.custom_code = "ni".into();
        entry.commit_count = 1;
        assert!(dict.update_entry(&entry, 1));
    }
    assert!(!dict.lookup_words("ni", true).is_empty());
}

#[test]
fn multiple_code_syllables() {
    let mut dict = UserDictionary::new();
    add(&mut dict, "ni hao", "你好", 1, 50);
    dict.reload();
    assert_eq!(lookup(&dict, "ni hao", "你好", false).unwrap().text, "你好");
}

#[test]
fn delete_then_recommit_revives_entry() {
    let mut dict = UserDictionary::new();
    let mut entry = DictEntry::default();
    entry.text = "你好".into();
    entry.custom_code = "ni hao".into();
    assert!(dict.update_entry(&entry, 1));
    assert_eq!(
        lookup(&dict, "ni hao", "你好", false).unwrap().commit_count,
        1
    );

    let mut del = DictEntry::default();
    del.text = "你好".into();
    del.custom_code = "ni hao".into();
    assert!(dict.update_entry(&del, -1));
    assert!(lookup(&dict, "ni hao", "你好", false).is_none());

    let mut recommit = DictEntry::default();
    recommit.text = "你好".into();
    recommit.custom_code = "ni hao".into();
    assert!(dict.update_entry(&recommit, 1));
    assert!(lookup(&dict, "ni hao", "你好", false).unwrap().commit_count >= 1);
}

#[test]
fn update_entry_round_trip() {
    let mut dict = UserDictionary::new();
    add(&mut dict, "ren", "人", 1, 50);
    dict.reload();
    let entry = lookup(&dict, "ren", "人", false).unwrap();
    let mut update = DictEntry::default();
    update.text = entry.text.clone();
    update.code = entry.code.clone();
    update.custom_code = "ren".into();
    update.commit_count = entry.commit_count;
    assert!(dict.update_entry(&update, 1));
}

#[test]
fn refresh_cache_across_instances() {
    let mut first = UserDictionary::new();
    let second = first.shared_clone();
    let mut entry = DictEntry::default();
    entry.text = "泥".into();
    entry.custom_code = "ni".into();
    assert!(first.update_entry(&entry, 1));
    assert!(
        second
            .lookup_words("ni", false)
            .iter()
            .any(|e| e.text == "泥")
    );
}

#[test]
fn delete_from_another_instance_invalidates_cache() {
    let mut first = UserDictionary::new();
    let mut second = first.shared_clone();
    let mut entry = DictEntry::default();
    entry.text = "你好".into();
    entry.custom_code = "ni hao".into();
    assert!(first.update_entry(&entry, 1));
    assert!(
        first
            .lookup_words("ni hao", false)
            .iter()
            .any(|e| e.text == "你好")
    );

    let mut del = DictEntry::default();
    del.text = "你好".into();
    del.custom_code = "ni hao".into();
    assert!(second.update_entry(&del, -1));
    assert!(
        !first
            .lookup_words("ni hao", false)
            .iter()
            .any(|e| e.text == "你好")
    );

    assert!(first.update_entry(&entry, 1));
    assert!(
        first
            .lookup_words("ni hao", false)
            .iter()
            .any(|e| e.text == "你好")
    );
}

#[test]
fn predictive_lookup() {
    let mut dict = UserDictionary::new();
    add(&mut dict, "ni", "你", 1, 50);
    add(&mut dict, "ni hao", "你好", 1, 50);
    dict.reload();
    assert!(
        dict.lookup_words("ni", true)
            .iter()
            .any(|entry| entry.text == "你好")
    );
}

#[test]
fn shared_cache_second_instance_does_not_rescan_db() {
    let mut first = UserDictionary::new();
    assert!(first.load());
    let scans = first.load_scans();
    assert!(scans > 0);
    let mut second = first.shared_clone();
    assert!(second.load());
    assert_eq!(second.load_scans(), scans);
}

#[test]
fn transaction_updates_and_rollback_across_instances() {
    let mut first = UserDictionary::new();
    let mut second = first.shared_clone();
    let entry = DictEntry {
        text: "你好".to_string(),
        custom_code: "ni hao".to_string(),
        ..DictEntry::default()
    };
    assert!(first.new_transaction());
    assert!(first.update_entry(&entry, 1));
    assert!(second.update_entry(&entry, 1));
    let found = first.lookup_words("ni hao", false);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].commit_count, 2);
    assert_eq!(second.lookup_words("ni hao", false).len(), 1);
    assert!(first.revert_recent_transaction());
    assert!(first.lookup_words("ni hao", false).is_empty());
    assert!(second.lookup_words("ni hao", false).is_empty());

    assert!(first.new_transaction());
    assert!(first.update_entry(&entry, 1));
    assert!(first.commit_pending_transaction());
    assert_eq!(second.lookup_words("ni hao", false).len(), 1);

    assert!(second.new_transaction());
    assert!(second.update_entry(&entry, -1));
    assert!(first.lookup_words("ni hao", false).is_empty());
    assert!(second.revert_recent_transaction());
    assert_eq!(first.lookup_words("ni hao", false).len(), 1);
}

#[test]
fn export_import_text_roundtrip() {
    let mut dictionary = UserDictionary::new();
    dictionary.add_raw("ni \t你", "c=2 d=0.5 t=50");
    let text = dictionary.export_text();
    assert!(text.contains("ni \t你"));
    let mut other = UserDictionary::new();
    assert_eq!(other.import_text(&text), 1);
    assert_eq!(other.lookup_words("ni", false).len(), 1);
    assert_eq!(other.lookup_words("ni", false)[0].text, "你");
}

#[test]
fn syncs_to_leveldb_and_back() {
    let dir = std::env::temp_dir().join(format!("xime-userdb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut db = dict::user_db::LevelDbUserDb::new(&dir);
    let mut dictionary = UserDictionary::new();
    dictionary.add_raw("ni \t你", "c=1 d=0.5 t=0");
    assert!(dictionary.sync_to_leveldb(&mut db));
    db.close();

    let mut db = dict::user_db::LevelDbUserDb::new(&dir);
    let mut loaded = UserDictionary::new();
    assert_eq!(loaded.load_from_leveldb(&mut db), 1);
    assert_eq!(loaded.lookup_words("ni", false)[0].text, "你");
    db.close();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lookup_words_sorts_by_weight() {
    let mut dictionary = UserDictionary::new();
    dictionary.add_raw("ni \t尼", "c=1 d=1 t=0");
    dictionary.add_raw("ni \t你", "c=1 d=5 t=0");
    let words = dictionary.lookup_words("ni", false);
    assert_eq!(words[0].text, "你");
    assert_eq!(words[1].text, "尼");
}

#[test]
fn lookup_decays_dee_as_tick_advances() {
    let mut dictionary = UserDictionary::new();
    dictionary.add_raw("ni \t你", "c=1 d=0.5 t=1");
    let fresh = dictionary.lookup_words("ni", false)[0].weight;
    dictionary.set_tick(5000);
    let aged = dictionary.lookup_words("ni", false)[0].weight;
    assert!(aged < fresh, "aged={aged} fresh={fresh}");
}

#[test]
fn tick_meta_roundtrip_through_leveldb() {
    let dir = std::env::temp_dir().join(format!("xime-userdb-tick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut db = dict::user_db::LevelDbUserDb::new(&dir);
    let mut dictionary = UserDictionary::new();
    dictionary.set_tick(1234);
    assert!(dictionary.add_raw("ni \t你", "c=2 d=0.5 t=100"));
    assert!(dictionary.sync_to_leveldb(&mut db));
    db.close();

    let mut db = dict::user_db::LevelDbUserDb::new(&dir);
    let mut loaded = UserDictionary::new();
    assert_eq!(loaded.load_from_leveldb(&mut db), 1);
    assert_eq!(loaded.tick(), 1234);
    assert_eq!(loaded.lookup_words("ni", false)[0].text, "你");
    db.close();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn dirty_cleared_only_after_successful_persistence() {
    let dir = std::env::temp_dir().join(format!("xime-userdb-dirty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut dictionary = UserDictionary::new();
    dictionary.add_raw("ni \t你", "c=1 d=0.5 t=1");
    assert!(dictionary.has_dirty());

    // 路径不可打开：失败时保留 dirty。
    let bad_path =
        std::env::temp_dir().join(format!("xime-userdb-dirty-file-{}", std::process::id()));
    std::fs::write(&bad_path, b"x").unwrap();
    let mut bad = dict::user_db::LevelDbUserDb::new(bad_path.join("db"));
    assert!(!dictionary.sync_to_leveldb(&mut bad));
    assert!(dictionary.has_dirty());

    let mut db = dict::user_db::LevelDbUserDb::new(&dir);
    assert!(dictionary.sync_to_leveldb(&mut db));
    assert!(!dictionary.has_dirty());
    db.close();

    // 从库加载不产生新的 dirty。
    let mut db = dict::user_db::LevelDbUserDb::new(&dir);
    let mut loaded = UserDictionary::new();
    assert_eq!(loaded.load_from_leveldb(&mut db), 1);
    assert!(!loaded.has_dirty());
    db.close();
    let _ = std::fs::remove_file(&bad_path);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn new_transaction_commits_previous_pending_snapshot() {
    let mut dictionary = UserDictionary::new();
    let entry = DictEntry {
        text: "泥".to_string(),
        custom_code: "ni".to_string(),
        ..DictEntry::default()
    };
    assert!(dictionary.new_transaction());
    assert!(dictionary.update_entry(&entry, 1));
    // 第二次开启事务会先确认前一事务（保留已有写入）。
    assert!(dictionary.new_transaction());
    assert!(dictionary.revert_recent_transaction());
    assert!(
        dictionary
            .lookup_words("ni", false)
            .iter()
            .any(|e| e.text == "泥")
    );
}

#[test]
fn encoded_user_words_follow_normal_exact_entries() {
    let mut dictionary = UserDictionary::new();
    dictionary.add_raw("\u{7f}enc\u{1f}ni \t泥", "c=100 d=1 t=1");
    dictionary.add_raw("ni \t你", "c=1 d=1 t=1");
    let words = dictionary.lookup_words("ni", false);
    assert_eq!(
        words.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(),
        vec!["你", "泥"]
    );
    assert!(!words[0].constructed);
    assert!(words[1].constructed);
}

#[test]
fn plain_tsv_export_and_import_roundtrip_merges() {
    let mut dictionary = UserDictionary::new();
    dictionary.set_tick(5);
    dictionary.add_raw("ni \t你", "c=2 d=1 t=5");
    let text = dictionary.export_plain_tsv("test", Some("u1"));
    assert!(text.starts_with("# Rime user dictionary\n"));
    assert!(text.contains("#@/db_name\ttest\n"));
    assert!(text.contains("#@/rime_version\t1.18.0\n"));
    assert!(text.contains("#@/db_type\tuserdb\n"));
    assert!(text.contains("#@/tick\t5\n"));
    assert!(text.contains("#@/user_id\tu1\n"));
    assert!(text.contains("ni \t你\tc=2 d=1 t=5\n"));

    let mut other = UserDictionary::new();
    assert_eq!(other.import_plain_tsv(&text), 1);
    assert_eq!(other.tick(), 5);
    let entry = other.lookup_words("ni", false);
    assert_eq!(entry[0].text, "你");
    assert_eq!(entry[0].commit_count, 2);

    let mut existing = UserDictionary::new();
    existing.set_tick(20);
    existing.add_raw("ni \t你", "c=1 d=0.9 t=15");
    assert_eq!(existing.import_plain_tsv(&text), 1);
    let merged = existing.lookup_words("ni", false);
    assert_eq!(merged[0].commit_count, 2);
    assert_eq!(existing.tick(), 20);
}

#[test]
fn readonly_and_disabled_user_dictionaries() {
    let mut dictionary = UserDictionary::new();
    dictionary.add_raw("ni \t你", "c=1 d=1 t=1");
    assert_eq!(dictionary.lookup_words("ni", false).len(), 1);

    dictionary.set_readonly(true);
    let entry = DictEntry {
        text: "泥".to_string(),
        custom_code: "ni".to_string(),
        ..DictEntry::default()
    };
    assert!(!dictionary.update_entry(&entry, 1));
    assert_eq!(dictionary.lookup_words("ni", false).len(), 1);
    dictionary.set_readonly(false);

    dictionary.disable();
    assert!(dictionary.lookup_words("ni", false).is_empty());
    assert!(!dictionary.load());
    assert!(!dictionary.update_entry(&entry, 1));
    dictionary.enable();
    assert!(dictionary.load());
    assert!(dictionary.update_entry(&entry, 1));
}

#[test]
fn update_entry_writes_real_tick_and_dee() {
    let mut dictionary = UserDictionary::new();
    dictionary.set_tick(100);
    let entry = DictEntry {
        text: "泥".to_string(),
        custom_code: "ni".to_string(),
        ..DictEntry::default()
    };
    assert!(dictionary.update_entry(&entry, 1));
    assert_eq!(dictionary.tick(), 101);
    let text = dictionary.export_text();
    assert!(text.contains("t=101"), "export: {text}");
    assert!(!text.contains("t=0"), "export: {text}");
}

#[test]
fn transaction_rollback_restores_only_changed_entries() {
    let mut dictionary = UserDictionary::new();
    add(&mut dictionary, "ni", "你", 1, 50);
    let _ = dictionary.take_dirty_entries();

    assert!(dictionary.new_transaction());
    let existing = DictEntry {
        text: "你".to_string(),
        custom_code: "ni".to_string(),
        ..DictEntry::default()
    };
    let created = DictEntry {
        text: "新".to_string(),
        custom_code: "xin".to_string(),
        ..DictEntry::default()
    };
    assert!(dictionary.update_entry(&existing, 1));
    assert!(dictionary.update_entry(&created, 1));
    assert_eq!(
        lookup(&dictionary, "ni", "你", false).map(|entry| entry.commit_count),
        Some(2)
    );
    assert!(lookup(&dictionary, "xin", "新", false).is_some());

    assert!(dictionary.revert_recent_transaction());
    assert_eq!(
        lookup(&dictionary, "ni", "你", false).map(|entry| entry.commit_count),
        Some(1)
    );
    assert!(lookup(&dictionary, "xin", "新", false).is_none());
    let dirty = dictionary.take_dirty_entries();
    assert_eq!(dirty.len(), 1);
    assert_eq!(dirty[0].0, "ni \t你");
}
