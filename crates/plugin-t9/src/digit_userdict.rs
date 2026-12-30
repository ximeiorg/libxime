//! `T9DigitUserDict` 的 LevelDB 持久化。

use std::path::{Path, PathBuf};

use dict::user_db::LevelDbUserDb;

use crate::digit_userdict_core::{StorageOpKind, T9DigitUserDictCore};

pub struct T9DigitUserDict {
    core: T9DigitUserDictCore,
    db: LevelDbUserDb,
    path: PathBuf,
    loaded: bool,
}

impl Default for T9DigitUserDict {
    fn default() -> Self {
        Self::new("")
    }
}

impl T9DigitUserDict {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        Self {
            core: T9DigitUserDictCore::new(),
            db: LevelDbUserDb::new(&path).with_name("t9_digit_user"),
            path,
            loaded: false,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn core(&self) -> &T9DigitUserDictCore {
        &self.core
    }

    /// 设置路径并尝试打开 LevelDB；失败时降级为内存模式。
    pub fn set_path(&mut self, path: impl Into<PathBuf>) {
        self.path = path.into();
        self.db = LevelDbUserDb::new(&self.path).with_name("t9_digit_user");
        self.loaded = false;
        if self.db.open() {
            self.load_from_db();
        }
        self.loaded = true;
    }

    pub fn open(&mut self) -> bool {
        self.db.open()
    }

    pub fn load_from_db(&mut self) -> usize {
        if !self.db.loaded() {
            return 0;
        }
        self.core = T9DigitUserDictCore::new();
        if let Some(tick) = self
            .db
            .meta_fetch("/tick")
            .and_then(|tick| tick.parse().ok())
        {
            self.core.set_tick(tick);
        }
        let mut loaded = 0;
        for (key, value) in self.db.query_all() {
            if key.starts_with('/') {
                continue;
            }
            self.core.insert_from_storage(&key, &value);
            loaded += 1;
        }
        loaded
    }

    fn apply_ops(&mut self, ops: &[crate::digit_userdict_core::StorageOp]) {
        if ops.is_empty() || !self.db.loaded() {
            return;
        }
        let mut puts = Vec::new();
        let mut deletes = Vec::new();
        for op in ops {
            match op.kind {
                StorageOpKind::Erase => deletes.push(op.key.clone()),
                StorageOpKind::Update => puts.push((op.key.clone(), op.value.clone())),
            }
        }
        let meta = vec![("/tick".to_string(), self.core.tick().to_string())];
        self.db.write_batch_with_meta(&puts, &deletes, &meta);
    }

    pub fn memorize(&mut self, digits: &str, text: &str, pinyin: &str) -> bool {
        let ops = self.core.memorize(digits, text, pinyin);
        self.apply_ops(&ops);
        true
    }

    pub fn forget(&mut self, digits: &str, text: &str) -> bool {
        let ops = self.core.forget(digits, text);
        self.apply_ops(&ops);
        true
    }

    pub fn lookup(&self, digits: &str, limit: usize) -> Vec<crate::digit_userdict_core::Entry> {
        self.core.lookup(digits, limit)
    }

    /// 关闭再打开，flush memtable。
    pub fn compact(&mut self) {
        if !self.db.loaded() {
            return;
        }
        self.db.close();
        let _ = self.db.open();
    }

    /// 兼容旧 TSV 存储：导入后写入 LevelDB。
    pub fn import_text(&mut self, text: &str) -> usize {
        let count = self.core.import_storage(text);
        if self.db.loaded() {
            for line in self.core.export_storage().lines() {
                if let Some((key, value)) = line.split_once('\t') {
                    self.db.update(key, value);
                }
            }
        }
        count
    }
}
