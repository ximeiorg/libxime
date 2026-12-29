//! 用户词典基础类型。
//!
//! 先实现 `UserDbValue`、内存/文本后端 `TextDb`、`UserDb` 包装；
//! LevelDB 后端与 RepairDB 留到后续。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UserDbValue {
    pub commits: i32,
    pub dee: f64,
    pub tick: u64,
}

impl UserDbValue {
    pub fn new(value: &str) -> Self {
        let mut result = Self::default();
        result.unpack(value);
        result
    }

    pub fn pack(&self) -> String {
        format!(
            "c={} d={} t={}",
            self.commits,
            format_cpp_double(self.dee),
            self.tick
        )
    }

    /// 解析 `c=16 d=9.88131e-324 t=1449225`。
    pub fn unpack(&mut self, value: &str) -> bool {
        for part in value.split_whitespace() {
            let Some((key, raw)) = part.split_once('=') else {
                continue;
            };
            match key {
                "c" => match raw.parse::<i32>() {
                    Ok(v) => self.commits = v,
                    Err(_) => return false,
                },
                "d" => match raw.parse::<f64>() {
                    Ok(v) if v.is_finite() => self.dee = v.min(10000.0),
                    Ok(_) => self.dee = 0.0,
                    Err(_) => return false,
                },
                "t" => match raw.parse::<u64>() {
                    Ok(v) => self.tick = v,
                    Err(_) => return false,
                },
                _ => {}
            }
        }
        true
    }
}

/// C++ `ostream << double` 默认精度 6 的有效数字输出（近似 `%.6g`）。
fn format_cpp_double(value: f64) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    if !value.is_finite() {
        return value.to_string();
    }
    let exponent = value.abs().log10().floor() as i32;
    if !(-4..6).contains(&exponent) {
        let scientific = format!("{value:.5e}");
        let Some((mantissa, exponent)) = scientific.split_once('e') else {
            return scientific;
        };
        let mut mantissa = mantissa.to_string();
        if mantissa.contains('.') {
            while mantissa.ends_with('0') {
                mantissa.pop();
            }
            if mantissa.ends_with('.') {
                mantissa.pop();
            }
        }
        let exponent: i32 = exponent.parse().unwrap_or(0);
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.abs());
    }
    let decimals = (5 - exponent).max(0) as usize;
    let mut fixed = format!("{value:.decimals$}");
    if fixed.contains('.') {
        while fixed.ends_with('0') {
            fixed.pop();
        }
        if fixed.ends_with('.') {
            fixed.pop();
        }
    }
    if fixed == "-0" {
        "0".to_string()
    } else {
        fixed
    }
}

/// 简单的 TSV 文本后端。
#[derive(Debug, Default)]
pub struct TextDb {
    path: PathBuf,
    loaded: bool,
    modified: bool,
    data: BTreeMap<String, String>,
}

impl TextDb {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            ..Self::default()
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    pub fn remove(&self) -> bool {
        if self.path.exists() {
            std::fs::remove_file(&self.path).is_ok()
        } else {
            true
        }
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn open(&mut self) -> bool {
        if self.loaded {
            return false;
        }
        self.data.clear();
        if self.path.exists() {
            let Ok(text) = std::fs::read_to_string(&self.path) else {
                return false;
            };
            for line in text.lines() {
                if let Some((key, value)) = line.split_once('\t') {
                    self.data.insert(key.to_string(), value.to_string());
                }
            }
        }
        self.loaded = true;
        self.modified = false;
        true
    }

    pub fn close(&mut self) -> bool {
        if !self.loaded {
            return false;
        }
        if self.modified && self.save().is_err() {
            return false;
        }
        self.loaded = false;
        self.modified = false;
        true
    }

    fn save(&self) -> std::io::Result<()> {
        let mut text = String::new();
        for (key, value) in &self.data {
            text.push_str(key);
            text.push('\t');
            text.push_str(value);
            text.push('\n');
        }
        std::fs::write(&self.path, text)
    }

    pub fn update(&mut self, key: &str, value: &str) -> bool {
        if !self.loaded {
            return false;
        }
        self.data.insert(key.to_string(), value.to_string());
        self.modified = true;
        true
    }

    pub fn fetch(&self, key: &str) -> Option<String> {
        if !self.loaded {
            return None;
        }
        self.data.get(key).cloned()
    }

    pub fn erase(&mut self, key: &str) -> bool {
        if !self.loaded {
            return false;
        }
        if self.data.remove(key).is_some() {
            self.modified = true;
            true
        } else {
            false
        }
    }

    /// 前缀查询，按 key 升序返回。
    pub fn query(&self, prefix: &str) -> Vec<(String, String)> {
        if !self.loaded {
            return Vec::new();
        }
        self.data
            .range(prefix.to_string()..)
            .take_while(|(key, _)| key.starts_with(prefix))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }
}

/// `UserDbWrapper<TextDb>` 的简化包装。
pub struct UserDb {
    db: TextDb,
    name: String,
}

impl UserDb {
    pub fn new(path: impl Into<PathBuf>, db_name: &str) -> Self {
        Self {
            db: TextDb::new(path),
            name: db_name.to_string(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn exists(&self) -> bool {
        self.db.exists()
    }

    pub fn remove(&self) -> bool {
        self.db.remove()
    }

    pub fn loaded(&self) -> bool {
        self.db.loaded()
    }

    pub fn open(&mut self) -> bool {
        self.db.open()
    }

    pub fn close(&mut self) -> bool {
        self.db.close()
    }

    pub fn update(&mut self, key: &str, value: &str) -> bool {
        self.db.update(key, value)
    }

    pub fn fetch(&self, key: &str) -> Option<String> {
        self.db.fetch(key)
    }

    pub fn erase(&mut self, key: &str) -> bool {
        self.db.erase(key)
    }

    pub fn query(&self, prefix: &str) -> Vec<(String, String)> {
        self.db.query(prefix)
    }
}

/// `UserDbWrapper<TextDb>` + C++ `plain_userdb_format`（`.userdb.txt`）。
///
/// 文本格式（`tsv.cc` + `user_db.cc: userdb_entry_parser/formatter`）：
/// - 首行 `# Rime user dictionary`；
/// - 元数据行 `#@<key>\t<value>`；
/// - 词条行 `code\tphrase\tvalue`（`key` 为 `code + "\t" + phrase`，读取时
///   `code` 不以空格结尾会补一个空格；`value` 可空）。
///
/// 与引擎用的通用 `TextDb` 分开实现，保持既有 `UserDb` 测试的
/// `key\tvalue` 简单文本约定不变。
pub struct PlainUserDb {
    path: PathBuf,
    name: String,
    loaded: bool,
    read_only: bool,
    modified: bool,
    data: BTreeMap<String, String>,
    metadata: BTreeMap<String, String>,
}

impl PlainUserDb {
    pub const EXTENSION: &'static str = ".userdb.txt";
    const DESCRIPTION: &'static str = "Rime user dictionary";

    pub fn new(path: impl Into<PathBuf>, name: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            name: name.into(),
            loaded: false,
            read_only: false,
            modified: false,
            data: BTreeMap::new(),
            metadata: BTreeMap::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    pub fn remove(&mut self) -> bool {
        if self.loaded {
            return false;
        }
        match std::fs::remove_file(&self.path) {
            Ok(()) => true,
            Err(error) => error.kind() == std::io::ErrorKind::NotFound,
        }
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn open(&mut self) -> bool {
        if self.loaded {
            return false;
        }
        self.read_only = false;
        self.loaded = true;
        if self.path.exists() {
            self.loaded = self.load_from_file();
        }
        if self.loaded {
            if self.meta_fetch("/db_name").is_none() && !self.create_metadata() {
                eprintln!("Error creating metadata for userdb '{}'.", self.name);
                self.close();
            }
        } else {
            eprintln!("Error opening db '{}'.", self.name);
        }
        self.modified = false;
        self.loaded
    }

    pub fn open_read_only(&mut self) -> bool {
        if self.loaded {
            return false;
        }
        self.loaded = true;
        self.read_only = false;
        self.loaded = self.path.exists() && self.load_from_file();
        if self.loaded {
            self.read_only = true;
        } else {
            eprintln!("Error opening db '{}' read-only.", self.name);
        }
        self.modified = false;
        self.loaded
    }

    pub fn close(&mut self) -> bool {
        if !self.loaded {
            return false;
        }
        if self.modified && !self.save_to_file() {
            return false;
        }
        self.loaded = false;
        self.read_only = false;
        self.data.clear();
        self.metadata.clear();
        self.modified = false;
        true
    }

    pub fn update(&mut self, key: &str, value: &str) -> bool {
        if !self.loaded || self.read_only {
            return false;
        }
        self.data.insert(key.to_string(), value.to_string());
        self.modified = true;
        true
    }

    pub fn erase(&mut self, key: &str) -> bool {
        if !self.loaded || self.read_only {
            return false;
        }
        if self.data.remove(key).is_none() {
            return false;
        }
        self.modified = true;
        true
    }

    pub fn fetch(&self, key: &str) -> Option<String> {
        if !self.loaded {
            return None;
        }
        self.data.get(key).cloned()
    }

    pub fn query_all(&self) -> Vec<(String, String)> {
        if !self.loaded {
            return Vec::new();
        }
        self.data
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect()
    }

    pub fn meta_fetch(&self, key: &str) -> Option<String> {
        if !self.loaded {
            return None;
        }
        self.metadata.get(key).cloned()
    }

    pub fn meta_update(&mut self, key: &str, value: &str) -> bool {
        if !self.loaded || self.read_only {
            return false;
        }
        self.metadata.insert(key.to_string(), value.to_string());
        self.modified = true;
        true
    }

    fn create_metadata(&mut self) -> bool {
        let name = self.name.clone();
        self.meta_update("/db_name", &name)
            && self.meta_update("/rime_version", RIME_VERSION)
            && self.meta_update("/db_type", "userdb")
    }

    fn load_from_file(&mut self) -> bool {
        self.data.clear();
        self.metadata.clear();
        let Ok(bytes) = std::fs::read(&self.path) else {
            return true;
        };
        let text = String::from_utf8_lossy(&bytes);
        let mut enable_comment = true;
        for raw_line in text.split('\n') {
            let line = raw_line.trim_end_matches(|c: char| c.is_ascii_whitespace());
            if line.is_empty() {
                continue;
            }
            if enable_comment && line.starts_with('#') {
                if let Some(meta) = line.strip_prefix("#@") {
                    let row: Vec<&str> = meta.split('\t').collect();
                    if row.len() != 2 {
                        eprintln!("invalid metadata in file: {}", self.path.display());
                    } else {
                        self.metadata.insert(row[0].to_string(), row[1].to_string());
                    }
                } else if line == "# no comment" {
                    enable_comment = false;
                }
                continue;
            }
            let row: Vec<&str> = line.split('\t').collect();
            if row.len() < 2 || row[0].is_empty() || row[1].is_empty() {
                eprintln!("invalid entry in file: {}", self.path.display());
                continue;
            }
            let mut code = row[0].to_string();
            if !code.ends_with(' ') {
                code.push(' ');
            }
            let key = format!("{code}\t{}", row[1]);
            let value = row.get(2).copied().unwrap_or("").to_string();
            self.data.insert(key, value);
        }
        true
    }

    fn save_to_file(&self) -> bool {
        let mut out = String::new();
        out.push_str("# ");
        out.push_str(Self::DESCRIPTION);
        out.push('\n');
        for (key, value) in &self.metadata {
            out.push_str("#@");
            out.push_str(key);
            out.push('\t');
            out.push_str(value);
            out.push('\n');
        }
        for (key, value) in &self.data {
            let row: Vec<&str> = key.split('\t').collect();
            if row.len() != 2 || row[0].is_empty() || row[1].is_empty() {
                continue;
            }
            out.push_str(row[0]);
            out.push('\t');
            out.push_str(row[1]);
            out.push('\t');
            out.push_str(value);
            out.push('\n');
        }
        std::fs::write(&self.path, out).is_ok()
    }
}

/// LevelDB 后端。
/// 与上游 `RIME_VERSION` 对齐，userdb 元数据写入该值。
pub const RIME_VERSION: &str = "1.18.0";

/// 解析 plain userdb（`.userdb.txt`）：首行说明、`#@` 元数据、`code\tphrase\tvalue`。
pub fn parse_plain_userdb_text(text: &str) -> (BTreeMap<String, String>, Vec<(String, String)>) {
    let mut metadata = BTreeMap::new();
    let mut entries = Vec::new();
    let mut enable_comment = true;
    for raw_line in text.split('\n') {
        let line = raw_line.trim_end_matches(|c: char| c.is_ascii_whitespace());
        if line.is_empty() {
            continue;
        }
        if enable_comment && line.starts_with('#') {
            if let Some(meta) = line.strip_prefix("#@") {
                let row: Vec<&str> = meta.split('\t').collect();
                if row.len() == 2 {
                    metadata.insert(row[0].to_string(), row[1].to_string());
                }
            } else if line == "# no comment" {
                enable_comment = false;
            }
            continue;
        }
        let row: Vec<&str> = line.split('\t').collect();
        if row.len() < 2 || row[0].is_empty() || row[1].is_empty() {
            continue;
        }
        let mut code = row[0].to_string();
        if !code.ends_with(' ') {
            code.push(' ');
        }
        let key = format!("{code}\t{}", row[1]);
        let value = row.get(2).copied().unwrap_or("").to_string();
        entries.push((key, value));
    }
    (metadata, entries)
}

/// 生成 plain userdb 文本（`.userdb.txt`）。
pub fn write_plain_userdb_text(
    metadata: &BTreeMap<String, String>,
    entries: &[(String, String)],
) -> String {
    let mut out = String::from("# Rime user dictionary\n");
    for (key, value) in metadata {
        out.push_str("#@");
        out.push_str(key);
        out.push('\t');
        out.push_str(value);
        out.push('\n');
    }
    for (key, value) in entries {
        let Some((code, phrase)) = key.split_once('\t') else {
            continue;
        };
        if code.is_empty() || phrase.is_empty() {
            continue;
        }
        out.push_str(code);
        out.push('\t');
        out.push_str(phrase);
        out.push('\t');
        out.push_str(value);
        out.push('\n');
    }
    out
}

pub struct LevelDbUserDb {
    path: PathBuf,
    db: Option<rusty_leveldb::DB>,
    db_name: Option<String>,
    user_id: Option<String>,
}

impl LevelDbUserDb {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            db: None,
            db_name: None,
            user_id: None,
        }
    }

    /// 关联 userdb 名称；open 成功时写入 `CreateMetadata` 的元数据键。
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.db_name = Some(name.into());
        self
    }

    pub fn with_user_id(mut self, user_id: impl Into<String>) -> Self {
        self.user_id = Some(user_id.into());
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    pub fn remove(&self) -> bool {
        if self.path.exists() {
            std::fs::remove_dir_all(&self.path).is_ok()
        } else {
            true
        }
    }

    pub fn loaded(&self) -> bool {
        self.db.is_some()
    }

    pub fn open(&mut self) -> bool {
        if self.db.is_some() {
            return false;
        }
        let options = || rusty_leveldb::Options {
            create_if_missing: true,
            ..rusty_leveldb::Options::default()
        };
        match rusty_leveldb::DB::open(&self.path, options()) {
            Ok(db) => {
                self.db = Some(db);
                // C++ `LevelDb::Open`：仅在缺少 `/db_name` 元数据时创建。
                if self.meta_fetch("/db_name").is_none() {
                    self.create_metadata();
                }
                true
            }
            Err(_) => {
                // 模拟 `RepairDB`：CURRENT 指向丢失的 manifest 时，
                // 找回目录中最新的 MANIFEST-* 并重写 CURRENT，再试一次。
                if repair_current_file(&self.path)
                    && let Ok(db) = rusty_leveldb::DB::open(&self.path, options())
                {
                    self.db = Some(db);
                    if self.meta_fetch("/db_name").is_none() {
                        self.create_metadata();
                    }
                    return true;
                }
                false
            }
        }
    }

    /// C++ `LevelDb::OpenReadOnly`：`create_if_missing = false`，不写元数据。
    ///
    /// `rusty-leveldb` 4.0 没有只读选项，由调用方（Lua `UserDb` 封装）在
    /// 只读状态拦截 Update/Erase，读路径与原实现一致。
    pub fn open_read_only(&mut self) -> bool {
        if self.db.is_some() {
            return false;
        }
        let options = rusty_leveldb::Options {
            create_if_missing: false,
            ..rusty_leveldb::Options::default()
        };
        match rusty_leveldb::DB::open(&self.path, options) {
            Ok(db) => {
                self.db = Some(db);
                true
            }
            Err(_) => false,
        }
    }

    pub fn close(&mut self) -> bool {
        let Some(mut db) = self.db.take() else {
            return false;
        };
        db.close().is_ok()
    }

    pub fn update(&mut self, key: &str, value: &str) -> bool {
        let Some(db) = self.db.as_mut() else {
            return false;
        };
        db.put(key.as_bytes(), value.as_bytes()).is_ok()
    }

    pub fn fetch(&mut self, key: &str) -> Option<String> {
        let db = self.db.as_mut()?;
        let bytes = db.get(key.as_bytes())?;
        String::from_utf8(bytes.to_vec()).ok()
    }

    pub fn erase(&mut self, key: &str) -> bool {
        let Some(db) = self.db.as_mut() else {
            return false;
        };
        db.delete(key.as_bytes()).is_ok()
    }

    /// 原子写批次（`WriteBatch`）：全部成功或全部失败。
    pub fn write_batch(&mut self, puts: &[(String, String)], deletes: &[String]) -> bool {
        self.write_batch_with_meta(puts, deletes, &[])
    }

    /// 带元数据更新的原子写批次（同 C++ `BeginTransaction` … `CommitTransaction`）。
    pub fn write_batch_with_meta(
        &mut self,
        puts: &[(String, String)],
        deletes: &[String],
        meta: &[(String, String)],
    ) -> bool {
        let Some(db) = self.db.as_mut() else {
            return false;
        };
        let mut batch = rusty_leveldb::WriteBatch::default();
        for (key, value) in puts {
            batch.put(key.as_bytes(), value.as_bytes());
        }
        for key in deletes {
            batch.delete(key.as_bytes());
        }
        for (key, value) in meta {
            let meta_key = format!("\u{1}{key}");
            batch.put(meta_key.as_bytes(), value.as_bytes());
        }
        db.write(batch, false).is_ok()
    }

    /// `Db::CreateMetadata` + `/db_type` + `/user_id`。
    pub fn create_metadata(&mut self) -> bool {
        let Some(name) = self.db_name.clone() else {
            return false;
        };
        let mut ok = true;
        ok &= self.meta_update("/db_name", &name);
        ok &= self.meta_update("/rime_version", crate::user_db::RIME_VERSION);
        ok &= self.meta_update("/db_type", "userdb");
        if let Some(user_id) = self.user_id.clone() {
            ok &= self.meta_update("/user_id", &user_id);
        }
        ok
    }

    /// `UserDbHelper::UniformBackup`：导出 plain userdb 快照。
    pub fn uniform_backup(&mut self, snapshot_path: impl AsRef<Path>) -> bool {
        if !self.loaded() {
            return false;
        }
        let all = self.query_all();
        let mut metadata = BTreeMap::new();
        let mut entries = Vec::new();
        for (key, value) in all {
            if let Some(meta_key) = key.strip_prefix('\u{1}') {
                metadata.insert(meta_key.to_string(), value);
            } else {
                entries.push((key, value));
            }
        }
        let text = write_plain_userdb_text(&metadata, &entries);
        std::fs::write(snapshot_path, text).is_ok()
    }

    /// `UserDbHelper::UniformRestore`：按 plain userdb 快照覆盖写回。
    pub fn uniform_restore(&mut self, snapshot_path: impl AsRef<Path>) -> bool {
        if !self.loaded() {
            return false;
        }
        let Ok(text) = std::fs::read_to_string(snapshot_path) else {
            return false;
        };
        let (metadata, entries) = parse_plain_userdb_text(&text);
        let mut ok = true;
        for (key, value) in metadata {
            ok &= self.meta_update(&key, &value);
        }
        for (key, value) in entries {
            ok &= self.update(&key, &value);
        }
        ok
    }

    /// `UserDictManager::Restore` 的 `UserDbMerger` 合并口径。
    pub fn merge_restore(&mut self, snapshot_path: impl AsRef<Path>) -> bool {
        if !self.loaded() {
            return false;
        }
        let Ok(text) = std::fs::read_to_string(snapshot_path) else {
            return false;
        };
        let (metadata, entries) = parse_plain_userdb_text(&text);
        let our_tick = self
            .meta_fetch("/tick")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(1);
        let their_tick = metadata
            .get("/tick")
            .and_then(|value| value.trim().parse::<u64>().ok())
            .unwrap_or(0);
        let max_tick = our_tick.max(their_tick);
        let mut merged = 0usize;
        for (key, raw_value) in entries {
            let mut incoming = UserDbValue::new(&raw_value);
            if incoming.tick < their_tick {
                incoming.dee = crate::user_dictionary::formula_d(
                    0.0,
                    their_tick as f64,
                    incoming.dee,
                    incoming.tick as f64,
                );
            }
            let mut existing = self
                .fetch(&key)
                .map(|value| UserDbValue::new(&value))
                .unwrap_or_default();
            if existing.tick < our_tick {
                existing.dee = crate::user_dictionary::formula_d(
                    0.0,
                    our_tick as f64,
                    existing.dee,
                    existing.tick as f64,
                );
            }
            if existing.commits.unsigned_abs() < incoming.commits.unsigned_abs() {
                existing.commits = incoming.commits;
            }
            existing.dee = existing.dee.max(incoming.dee);
            existing.tick = max_tick;
            if self.update(&key, &existing.pack()) {
                merged += 1;
            }
        }
        if merged > 0 {
            let _ = self.meta_update("/tick", &max_tick.to_string());
            if let Some(user_id) = self.user_id.clone() {
                let _ = self.meta_update("/user_id", &user_id);
            }
        }
        true
    }

    /// 元数据键使用 `\x01` 前缀。
    pub fn meta_fetch(&mut self, key: &str) -> Option<String> {
        self.fetch(&format!("\u{1}{key}"))
    }

    /// 元数据键使用 `\x01` 前缀。
    pub fn meta_update(&mut self, key: &str, value: &str) -> bool {
        self.update(&format!("\u{1}{key}"), value)
    }

    /// 全量遍历（按 key 升序）。
    pub fn query_all(&mut self) -> Vec<(String, String)> {
        use rusty_leveldb::LdbIterator;
        let Some(db) = self.db.as_mut() else {
            return Vec::new();
        };
        let Ok(mut iter) = db.new_iter() else {
            return Vec::new();
        };
        let mut result = Vec::new();
        while let Some((key, value)) = iter.next() {
            let (Ok(key), Ok(value)) = (String::from_utf8(key), String::from_utf8(value)) else {
                continue;
            };
            result.push((key, value));
        }
        result
    }
}

fn repair_current_file(path: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(path) else {
        return false;
    };
    let mut manifests: Vec<(u64, String)> = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(number) = name.strip_prefix("MANIFEST-") else {
            continue;
        };
        if let Ok(number) = number.parse::<u64>() {
            manifests.push((number, name));
        }
    }
    manifests.sort_by_key(|(number, _)| *number);
    let Some((_, manifest)) = manifests.last() else {
        return false;
    };
    std::fs::write(path.join("CURRENT"), format!("{manifest}\n")).is_ok()
}

#[cfg(test)]
mod tests {
    use super::{UserDbValue, format_cpp_double};

    #[test]
    fn format_cpp_double_matches_default_ostream_precision() {
        assert_eq!(format_cpp_double(0.0), "0");
        assert_eq!(format_cpp_double(1.0), "1");
        assert_eq!(format_cpp_double(0.1), "0.1");
        assert_eq!(format_cpp_double(1.0950124791926823), "1.09501");
        assert_eq!(format_cpp_double(0.9950124791926823), "0.995012");
        assert_eq!(format_cpp_double(123_456.0), "123456");
        assert_eq!(format_cpp_double(1_000_000.0), "1e+06");
        assert_eq!(format_cpp_double(0.0001), "0.0001");
        assert_eq!(format_cpp_double(0.000099), "9.9e-05");
    }

    #[test]
    fn user_db_value_pack_uses_cpp_double_format() {
        let value = UserDbValue {
            commits: 1,
            dee: 1.0950124791926823,
            tick: 2,
        };
        assert_eq!(value.pack(), "c=1 d=1.09501 t=2");
    }
}
