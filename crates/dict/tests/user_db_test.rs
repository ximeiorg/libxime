//! 移植自 `librime/test/user_db_test.cc` 的前三个用例。

use std::path::PathBuf;

use dict::{UserDb, UserDbValue};

fn db_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("xime-user-db-{}-{name}.txt", std::process::id()))
}

#[test]
fn access_record_by_key() {
    let path = db_path("access");
    let mut db = UserDb::new(&path, "user_db_test");
    if db.exists() {
        db.remove();
    }
    assert!(!db.exists());
    assert!(db.open());
    assert!(db.loaded());
    assert!(db.update("abc", "ZYX"));
    assert!(db.update("zyx", "CBA"));
    assert!(db.update("zyx", "ABC"));
    assert_eq!(db.fetch("abc").as_deref(), Some("ZYX"));
    assert_eq!(db.fetch("zyx").as_deref(), Some("ABC"));
    assert!(db.fetch("wvu").is_none());
    assert!(db.erase("zyx"));
    assert!(db.fetch("zyx").is_none());
    assert!(db.close());
    assert!(!db.loaded());
    let _ = std::fs::remove_file(path);
}

#[test]
fn query() {
    let path = db_path("query");
    let mut db = UserDb::new(&path, "user_db_test");
    if db.exists() {
        db.remove();
    }
    assert!(!db.exists());
    assert!(db.open());
    assert!(db.update("abc", "ZYX"));
    assert!(db.update("abc\tdef", "ZYX WVU"));
    assert!(db.update("zyx", "ABC"));
    assert!(db.update("wvu", "DEF"));

    let records = db.query("abc");
    assert_eq!(records.len(), 2);
    assert_eq!(records[0], ("abc".to_string(), "ZYX".to_string()));
    assert_eq!(records[1], ("abc\tdef".to_string(), "ZYX WVU".to_string()));

    assert!(db.query("wvu\tt").is_empty());
    let records = db.query("z");
    assert_eq!(records, vec![("zyx".to_string(), "ABC".to_string())]);
    db.close();
    let _ = std::fs::remove_file(path);
}

#[test]
fn denormal_user_db_value() {
    let value = UserDbValue::new("c=16 d=9.88131e-324 t=1449225");
    assert_eq!(value.commits, 16);
    assert_eq!(value.tick, 1_449_225);
    assert!(value.dee >= 0.0);
    assert!(!value.dee.is_nan());
}

use dict::LevelDbUserDb;

fn leveldb_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("xime-leveldb-{}-{name}", std::process::id()))
}

#[test]
fn recover_from_corrupted_db() {
    let path = leveldb_path("recover");
    let mut db = LevelDbUserDb::new(&path);
    let _ = std::fs::remove_dir_all(&path);
    assert!(!db.exists());
    assert!(db.open());
    assert!(db.loaded());
    assert!(db.update("abc", "ZYX"));
    assert!(db.update("zyx", "ABC"));
    assert!(db.close());

    std::fs::write(path.join("CURRENT"), "MANIFEST-99999999\n").unwrap();
    assert!(db.open());
    assert!(db.loaded());
    assert_eq!(db.fetch("abc").as_deref(), Some("ZYX"));
    assert_eq!(db.fetch("zyx").as_deref(), Some("ABC"));
    db.close();
    let _ = std::fs::remove_dir_all(&path);
}

#[test]
fn skip_recovery_when_db_is_locked() {
    let path = leveldb_path("locked");
    let mut db = LevelDbUserDb::new(&path);
    let _ = std::fs::remove_dir_all(&path);
    assert!(db.open());
    assert!(db.update("abc", "ZYX"));
    assert!(db.close());

    // 另一个连接持有 LOCK。
    let _holder = rusty_leveldb::DB::open(&path, rusty_leveldb::Options::default()).unwrap();
    std::fs::write(path.join("CURRENT"), "MANIFEST-99999999\n").unwrap();
    assert!(!db.open());
    assert!(!db.loaded());

    drop(_holder);
    assert!(db.open());
    assert_eq!(db.fetch("abc").as_deref(), Some("ZYX"));
    db.close();
    let _ = std::fs::remove_dir_all(&path);
}
