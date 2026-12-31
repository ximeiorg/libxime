//! C++ `user_config`（`<data_dir>/user.yaml`）的 Rust 侧实现。
//!
//! 只承载 Switcher 需要的键：`var/previously_selected_schema`、
//! `var/schema_access_time/<id>`、`var/option/<name>`。用 `config::Config`
//! 读写，落盘结构与 yaml-cpp `Config::Save` 等价（嵌套 map）。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use config::Config;

#[derive(Default)]
pub struct UserConfig {
    config: Config,
    dir: Option<PathBuf>,
    /// 尚未落盘的修改键（set_* 时记录）。落盘时以磁盘最新内容为底合并这些键：
    /// 既保留外部写入（JNI/C API/另一进程）的更新，也不会像以前那样在连续调用
    /// set_string + set_int 时，后一次 reload 把前一次的修改冲掉
    /// （`var/previously_selected_schema` 因此一直没能落盘）。
    dirty: BTreeSet<String>,
}

impl UserConfig {
    /// 绑定数据目录并读取已有 `user.yaml`（不存在则为空配置）。
    pub fn bind_dir(&mut self, dir: &Path) {
        if self.dir.as_deref() == Some(dir) {
            return;
        }
        self.dir = Some(dir.to_path_buf());
        self.dirty.clear();
        let path = dir.join("user.yaml");
        self.config = if path.is_file() {
            Config::load_from_file(&path).unwrap_or_default()
        } else {
            Config::default()
        };
    }

    fn disk_config(&self) -> Option<Config> {
        let path = self.dir.as_ref()?.join("user.yaml");
        if !path.is_file() {
            return None;
        }
        Config::load_from_file(&path).ok()
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        if self.dirty.contains(key) {
            return self.config.get_bool(key);
        }
        match self.disk_config() {
            Some(config) => config.get_bool(key),
            None => self.config.get_bool(key),
        }
    }

    pub fn get_int(&self, key: &str) -> Option<i64> {
        if self.dirty.contains(key) {
            return self.config.get_int(key);
        }
        match self.disk_config() {
            Some(config) => config.get_int(key),
            None => self.config.get_int(key),
        }
    }

    pub fn get_string(&self, key: &str) -> Option<String> {
        if self.dirty.contains(key) {
            return self.config.get_string(key);
        }
        match self.disk_config() {
            Some(config) => config.get_string(key),
            None => self.config.get_string(key),
        }
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.config.set_bool(key, value);
        self.dirty.insert(key.to_string());
    }

    pub fn set_int(&mut self, key: &str, value: i64) {
        self.config.set_int(key, value);
        self.dirty.insert(key.to_string());
    }

    pub fn set_string(&mut self, key: &str, value: &str) {
        self.config.set_string(key, value);
        self.dirty.insert(key.to_string());
    }

    /// 落盘到 `<data_dir>/user.yaml`：磁盘最新内容为底、覆盖本次 dirty 的键；
    /// 未绑定目录或写入失败时返回 false（dirty 保留，下次可重试）。
    pub fn save(&mut self) -> bool {
        let Some(dir) = self.dir.as_ref() else {
            return false;
        };
        let path = dir.join("user.yaml");
        let mut merged = if path.is_file() {
            Config::load_from_file(&path).unwrap_or_default()
        } else {
            Config::default()
        };
        for key in &self.dirty {
            if let Some(item) = self.config.get_item(key).cloned() {
                merged.set_item(key, item);
            }
        }
        if merged.save_to_file(&path).is_err() {
            return false;
        }
        self.config = merged;
        self.dirty.clear();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_external_updates_and_merges_on_write() {
        let dir = std::env::temp_dir().join(format!("xime-user-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("user.yaml"), "var:\n  a: 1\n").unwrap();
        let mut config = UserConfig::default();
        config.bind_dir(&dir);
        assert_eq!(config.get_int("var/a"), Some(1));
        // 模拟 JNI/C API 直接写文件。
        std::fs::write(dir.join("user.yaml"), "var:\n  a: 2\n  b: 3\n").unwrap();
        assert_eq!(config.get_int("var/a"), Some(2));
        config.set_int("var/c", 4);
        assert!(config.save());
        let saved = Config::load_from_file(dir.join("user.yaml")).unwrap();
        assert_eq!(saved.get_int("var/a"), Some(2));
        assert_eq!(saved.get_int("var/b"), Some(3));
        assert_eq!(saved.get_int("var/c"), Some(4));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn consecutive_sets_are_not_lost() {
        let dir = std::env::temp_dir().join(format!("xime-user-config-seq-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut config = UserConfig::default();
        config.bind_dir(&dir);
        // 模拟 schema.rs：先写 previously_selected_schema，再写访问时间，再 save。
        // 以前 set_int 里的 reload 会把前一次 set_string 的修改冲掉。
        config.set_string("var/previously_selected_schema", "wubi86_pinyin");
        config.set_int("var/schema_access_time/wubi86_pinyin", 100);
        assert!(config.save());
        let saved = Config::load_from_file(dir.join("user.yaml")).unwrap();
        assert_eq!(
            saved
                .get_string("var/previously_selected_schema")
                .as_deref(),
            Some("wubi86_pinyin")
        );
        assert_eq!(
            saved.get_int("var/schema_access_time/wubi86_pinyin"),
            Some(100)
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
