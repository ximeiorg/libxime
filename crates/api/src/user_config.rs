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

    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.config.get_bool(key)
    }

    pub fn get_int(&self, key: &str) -> Option<i64> {
        self.config.get_int(key)
    }

    pub fn get_string(&self, key: &str) -> Option<String> {
        self.config.get_string(key)
    }

    pub fn set_bool(&mut self, key: &str, value: bool) {
        self.config.set_bool(key, value);
    }

    pub fn set_int(&mut self, key: &str, value: i64) {
        self.config.set_int(key, value);
    }

    pub fn set_string(&mut self, key: &str, value: &str) {
        self.config.set_string(key, value);
    }

    /// 落盘到 `<data_dir>/user.yaml`；未绑定目录时返回 false。
    pub fn save(&self) -> bool {
        self.dir
            .as_ref()
            .is_some_and(|dir| self.config.save_to_file(dir.join("user.yaml")).is_ok())
    }
}
