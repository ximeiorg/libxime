use super::XimeApi;
use crate::deploy::artifact_path;
use crate::*;

impl XimeApi {
    pub fn user_dict(&mut self, name: &str) -> &mut UserDictionary {
        self.user_dicts.entry(name.to_string()).or_default()
    }

    /// 丢弃常驻内存用户词典缓存；下次切方案时按磁盘 `.userdb` 重新加载。
    ///
    /// 供「重置用户数据」场景使用：磁盘上的 `.userdb` 被外部清掉后，
    /// 常驻缓存不会自动感知（差分执行器每用例 `reset_user` 即靠此复位）。
    pub fn reset_user_dict_cache(&mut self) {
        self.user_dicts.clear();
        self.loaded_user_dicts.clear();
    }

    pub fn sync_user_dict_to_leveldb(&mut self, name: &str, path: impl AsRef<Path>) -> bool {
        let user_id = self.identity.user_id.clone();
        let mut db = dict::user_db::LevelDbUserDb::new(path.as_ref())
            .with_name(name)
            .with_user_id(user_id);
        let ok = self.user_dict(name).sync_to_leveldb(&mut db);
        db.close();
        ok
    }

    pub fn load_user_dict_from_leveldb(&mut self, name: &str, path: impl AsRef<Path>) -> usize {
        let mut db = dict::user_db::LevelDbUserDb::new(path.as_ref()).with_name(name);
        let loaded = self.user_dict(name).load_from_leveldb(&mut db);
        db.close();
        loaded
    }

    /// 取（必要时装上）某本用户词典。
    ///
    /// 的 `Schema`/`UserDictionary` 常驻模型：音节表与 `.userdb`
    /// 只读一次，之后各会话 `shared_clone()` 共用；不再每次切方案重扫。
    pub(crate) fn ensure_user_dict(
        &mut self,
        name: &str,
        data_dir: Option<&Path>,
        tabledb: bool,
    ) -> UserDictionary {
        let loaded_key = format!("{name}\u{1}{tabledb}");
        let already_loaded = self.loaded_user_dicts.contains(&loaded_key);
        let user_id = self.identity.user_id.clone();
        let dir = data_dir
            .map(Path::to_path_buf)
            .or_else(|| self.data_dir.clone());
        let entry = self.user_dicts.entry(name.to_string()).or_default();
        if already_loaded {
            return entry.shared_clone();
        }
        if let Some(dir) = dir {
            let table_path = artifact_path(&dir, &format!("{name}.table.bin"));
            let prism_path = artifact_path(&dir, &format!("{name}.prism.bin"));
            // 码表本身也走进程级共享（见 dict::dictionary::open_shared）。
            if let Ok(dictionary) = dict::dictionary::open_shared(&table_path, &prism_path) {
                let syllabary = (0..dictionary.table().num_syllables())
                    .map(|id| dictionary.table().get_syllable_by_id(id as i32))
                    .collect();
                entry.set_syllabary(syllabary);
            }
            if tabledb {
                let text_path = dir.join(format!("{name}.userdb.txt"));
                if let Ok(text) = std::fs::read_to_string(&text_path) {
                    entry.import_tsv(&text);
                }
            } else {
                let db_path = dir.join(format!("{name}.userdb"));
                if db_path.exists() {
                    let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
                        .with_name(name)
                        .with_user_id(user_id);
                    entry.load_from_leveldb(&mut db);
                }
            }
        }
        self.loaded_user_dicts.insert(loaded_key);
        entry.load();
        entry.shared_clone()
    }

    pub(crate) fn recover_user_dicts(&self, dir: &Path) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("userdb") {
                continue;
            }
            let Some(name) = path.file_stem().and_then(|name| name.to_str()) else {
                continue;
            };
            let mut db = dict::user_db::LevelDbUserDb::new(&path).with_name(name);
            if !db.open() {
                let old = path.with_extension("userdb.old");
                let _ = std::fs::rename(&path, &old);
                let _ = db.remove();
                if !db.open() {
                    continue;
                }
            }
            let has_records = db
                .query_all()
                .iter()
                .any(|(key, _)| !key.starts_with('\u{1}') && !key.starts_with('/'));
            if has_records {
                continue;
            }
            let backup = dir
                .join("sync")
                .join("user_dict")
                .join(format!("{name}.userdb.txt"));
            let Ok(text) = std::fs::read_to_string(backup) else {
                continue;
            };
            let mut dict = dict::user_dictionary::UserDictionary::new();
            if text.lines().next().unwrap_or("").trim() == "# Rime user dictionary" {
                dict.import_plain_tsv(&text);
            } else {
                dict.import_tsv(&text);
            }
            dict.sync_to_leveldb(&mut db);
        }
    }

    pub fn read_user_dict_text(&mut self, name: &str) -> String {
        self.user_dict(name).export_text()
    }

    pub fn import_user_dict_text(&mut self, name: &str, text: &str) -> usize {
        self.user_dict(name).import_text(text)
    }

    pub fn export_user_dict(
        &mut self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> std::io::Result<usize> {
        let text = self.user_dict(name).export_tsv(name);
        let count = text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .count();
        std::fs::write(path, text)?;
        Ok(count)
    }

    /// plain userdb 快照导出（UniformBackup）。
    pub fn backup_user_dict_uniform(
        &mut self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> std::io::Result<usize> {
        let user_id = self.identity.user_id.clone();
        let text = self
            .user_dict(name)
            .export_plain_tsv(name, (!user_id.is_empty()).then_some(user_id.as_str()));
        let count = text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .count();
        std::fs::write(path, text)?;
        Ok(count)
    }

    pub fn import_user_dict_file(
        &mut self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> std::io::Result<usize> {
        let text = std::fs::read_to_string(path)?;
        let first = text.lines().next().unwrap_or("").trim();
        if first == "# Rime user dictionary" {
            Ok(self.user_dict(name).import_plain_tsv(&text))
        } else if first == "# Rime user dictionary export"
            || text.lines().any(|line| line.starts_with("#@"))
        {
            Ok(self.user_dict(name).import_tsv(&text))
        } else {
            Ok(self.import_user_dict_text(name, &text))
        }
    }

    pub fn restore_user_dict_file(
        &mut self,
        name: &str,
        path: impl AsRef<Path>,
    ) -> std::io::Result<usize> {
        let path = path.as_ref();
        let text = std::fs::read_to_string(path)?;
        let first = text.lines().next().unwrap_or("").trim();
        let imported = if first == "# Rime user dictionary" {
            let (metadata, _) = dict::user_db::parse_plain_userdb_text(&text);
            if metadata.get("/db_type").map(String::as_str) != Some("userdb") {
                return Err(std::io::Error::other("not a userdb snapshot"));
            }
            let db_name = metadata.get("/db_name").cloned().unwrap_or_default();
            if db_name.is_empty() {
                return Err(std::io::Error::other("missing db_name"));
            }
            if let Some(dir) = self.data_dir.clone() {
                let mut db = dict::user_db::LevelDbUserDb::new(dir.join(format!("{name}.userdb")))
                    .with_name(name)
                    .with_user_id(self.identity.user_id.clone());
                if !db.open() {
                    return Err(std::io::Error::other("open userdb failed"));
                }
                let ok = db.merge_restore(path);
                db.close();
                if !ok {
                    return Err(std::io::Error::other("restore userdb failed"));
                }
            }
            self.user_dict(name).import_plain_tsv(&text)
        } else {
            let imported = self.import_user_dict_file(name, path)?;
            if let Some(dir) = self.data_dir.clone() {
                let mut db = dict::user_db::LevelDbUserDb::new(dir.join(format!("{name}.userdb")))
                    .with_name(name)
                    .with_user_id(self.identity.user_id.clone());
                let ok = self.user_dict(name).sync_to_leveldb(&mut db);
                db.close();
                if !ok {
                    return Err(std::io::Error::other("sync userdb failed"));
                }
            }
            imported
        };
        Ok(imported)
    }

    /// 立刻把用户词典刷进 LevelDB（阻塞）。
    ///
    /// 正常情况下写盘由后台合并写手完成，按键不等 I/O；但「测试断言落盘结果」
    /// 和「进程退出前」需要确定性，所以留一个同步入口。
    pub fn flush_user_dict(&mut self, session_id: u64) -> bool {
        let Some(session) = self.session(session_id) else {
            return false;
        };
        if session.user_dict.is_none() || session.user_db_path.is_none() {
            return false;
        }
        session.persist_user_dict();
        // 写完就关库：这个入口的用途是「让别的进程/句柄能独占打开」，
        // 参考实现的 `UserDb::Close` 也是这个语义。下一次学习会重新开。
        if let Some(mut writer) = session.user_db.take() {
            writer.shutdown();
        }
        true
    }
}
