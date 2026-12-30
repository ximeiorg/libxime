//! C++ `user_config`（`<data_dir>/user.yaml`）的 Rust 侧实现。
//!
//! 只承载 Switcher 需要的键：`var/previously_selected_schema`、
//! `var/schema_access_time/<id>`、`var/option/<name>`。用 `config::Config`
//! 读写，落盘结构与 yaml-cpp `Config::Save` 等价（嵌套 map）。

use std::path::{Path, PathBuf};

use config::Config;

#[derive(Default)]
pub struct UserConfig {
    config: Config,
    dir: Option<PathBuf>,
}

impl UserConfig {
    /// 绑定数据目录并读取已有 `user.yaml`（不存在则为空配置）。
    pub fn bind_dir(&mut self, dir: &Path) {
        if self.dir.as_deref() == Some(dir) {
            return;
        }
        self.dir = Some(dir.to_path_buf());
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

    fn reload_from_disk(&mut self) {
        if let Some(config) = self.disk_config() {
            self.config = config;
        }
    }

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        match self.disk_config() {
            Some(config) => config.get_bool(key),
            None => self.config.get_bool(key),
        }
    }

    pub fn get_int(&self, key: &str) -> Option<i64> {
        match self.disk_config() {
            Some(config) => config.get_int(key),
            None => self.config.get_int(key),
        }
    }

    pub fn get_string(&self, key: &str) -> Option<String> {
        match self.disk_config() {
            Some(config) => config.get_string(key),
            None => self.config.get_string(key),
        }
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.reload_from_disk();
        self.config.set_bool(key, value);
    }

    pub fn set_int(&mut self, key: &str, value: i64) {
        self.reload_from_disk();
        self.config.set_int(key, value);
    }

    pub fn set_string(&mut self, key: &str, value: &str) {
        self.reload_from_disk();
        self.config.set_string(key, value);
    }

    /// 落盘到 `<data_dir>/user.yaml`；未绑定目录时返回 false。
    pub fn save(&self) -> bool {
        self.dir
            .as_ref()
            .is_some_and(|dir| self.config.save_to_file(dir.join("user.yaml")).is_ok())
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
}
