//! 移植自上游同名测试 的前三个用例。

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
fn leveldb_metadata_includes_user_id_and_is_not_overwritten() {
    let path = leveldb_path("metadata");
    let _ = std::fs::remove_dir_all(&path);
    let mut db = LevelDbUserDb::new(&path)
        .with_name("test")
        .with_user_id("user-1");
    assert!(db.open());
    assert_eq!(db.meta_fetch("/db_name").as_deref(), Some("test"));
    assert_eq!(db.meta_fetch("/rime_version").as_deref(), Some("1.18.0"));
    assert_eq!(db.meta_fetch("/db_type").as_deref(), Some("userdb"));
    assert_eq!(db.meta_fetch("/user_id").as_deref(), Some("user-1"));
    assert!(db.close());

    let mut db = LevelDbUserDb::new(&path)
        .with_name("test")
        .with_user_id("user-2");
    assert!(db.open());
    assert_eq!(
        db.meta_fetch("/user_id").as_deref(),
        Some("user-1"),
        "已存在元数据的库不应每次打开都覆盖 user_id"
    );
    db.close();
    let _ = std::fs::remove_dir_all(&path);
}

#[test]
fn uniform_backup_and_merge_restore() {
    let dir = std::env::temp_dir().join(format!("xime-uniform-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source_path = dir.join("source.userdb");
    let mut source = LevelDbUserDb::new(&source_path)
        .with_name("test")
        .with_user_id("u1");
    assert!(source.open());
    assert!(source.meta_update("/tick", "10"));
    assert!(source.update("ni \t你", "c=2 d=1 t=10"));
    assert!(source.update("hao \t好", "c=1 d=0.5 t=8"));
    let snapshot = dir.join("test.userdb.txt");
    assert!(source.uniform_backup(&snapshot));
    source.close();

    let text = std::fs::read_to_string(&snapshot).unwrap();
    assert!(text.starts_with("# Rime user dictionary\n"));
    assert!(text.contains("#@/db_name\ttest\n"));
    assert!(text.contains("#@/user_id\tu1\n"));
    assert!(text.contains("ni \t你\tc=2 d=1 t=10\n"));

    let dest_path = dir.join("dest.userdb");
    let mut dest = LevelDbUserDb::new(&dest_path)
        .with_name("test")
        .with_user_id("u2");
    assert!(dest.open());
    assert!(dest.meta_update("/tick", "20"));
    assert!(dest.update("ni \t你", "c=1 d=0.9 t=15"));
    assert!(dest.merge_restore(&snapshot));
    let ni = dict::UserDbValue::new(&dest.fetch("ni \t你").unwrap());
    assert_eq!(ni.commits, 2);
    assert!((ni.dee - 1.0).abs() < 1e-9);
    assert_eq!(ni.tick, 20);
    let hao = dict::UserDbValue::new(&dest.fetch("hao \t好").unwrap());
    assert_eq!(hao.commits, 1);
    assert_eq!(hao.tick, 20);
    assert_eq!(dest.meta_fetch("/tick").as_deref(), Some("20"));
    assert_eq!(dest.meta_fetch("/user_id").as_deref(), Some("u2"));
    dest.close();
    let _ = std::fs::remove_dir_all(&dir);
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
