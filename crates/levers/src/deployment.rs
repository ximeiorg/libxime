//! 部署任务的最小实现，对应 `src/rime/lever/deployment_tasks.cc`
//! 的 `InstallationUpdate`。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use config::{Config, ConfigItem, ConfigList};

fn now_string() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs().to_string())
        .unwrap_or_else(|_| "0".to_string())
}

pub struct Deployer {
    root: PathBuf,
    pub distribution_code_name: String,
    pub distribution_name: String,
    pub distribution_version: String,
}

impl Deployer {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            distribution_code_name: String::new(),
            distribution_name: String::new(),
            distribution_version: String::new(),
        }
    }

    pub fn run_task(&self, task: &str) -> bool {
        match task {
            "installation_update" => self.installation_update(),
            "workspace_update" => self.workspace_update(),
            "schema_update"
            | "config_file_update"
            | "prebuild_all_schemas"
            | "symlinking_prebuilt_dictionaries"
            | "user_dict_upgrade"
            | "user_dict_sync"
            | "detect_modifications" => true,
            "backup_config_files" => self.backup_config_files(),
            "cleanup_trash" => {
                let trash = self.root.join("trash");
                !trash.exists() || std::fs::remove_dir_all(trash).is_ok()
            }
            "clean_old_logs" => self.clean_old_logs(),
            _ => false,
        }
    }

    fn workspace_update(&self) -> bool {
        ["build", "sync", "trash"]
            .iter()
            .all(|name| std::fs::create_dir_all(self.root.join(name)).is_ok())
    }

    fn backup_config_files(&self) -> bool {
        let backup = self.root.join("backup_config");
        if std::fs::create_dir_all(&backup).is_err() {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("yaml") {
                let Some(name) = path.file_name() else {
                    continue;
                };
                let _ = std::fs::copy(&path, backup.join(name));
            }
        }
        true
    }

    fn clean_old_logs(&self) -> bool {
        let log_dir = self.root.join("log");
        if !log_dir.exists() {
            return true;
        }
        let Ok(entries) = std::fs::read_dir(log_dir) else {
            return false;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("log") {
                let _ = std::fs::remove_file(path);
            }
        }
        true
    }

    fn installation_path(&self) -> PathBuf {
        self.root.join("installation.yaml")
    }

    fn installation_update(&self) -> bool {
        let path = self.installation_path();
        let existing = Config::load_from_file(&path).ok();
        let existing = existing.filter(|config| config.root().as_map().is_some());

        let mut config = existing.clone().unwrap_or_default();
        let previous_version = config.get_string("distribution_version");
        let fresh = existing.is_none();

        config.set_string("distribution_code_name", &self.distribution_code_name);
        config.set_string("distribution_name", &self.distribution_name);
        config.set_string("distribution_version", &self.distribution_version);
        if fresh {
            config.set_string("install_time", &now_string());
            config.set_string("installation_id", &format!("installation-{}", now_string()));
            config.set_string("rime_version", "1.18.0");
            config.set_string("sync_dir", "sync");
            config.set_item("backup_config_files", ConfigItem::List(ConfigList::new()));
        } else if previous_version.as_deref() != Some(self.distribution_version.as_str()) {
            config.set_string("update_time", &now_string());
        }
        if !config.has_key("sync_dir") {
            config.set_string("sync_dir", "sync");
        }
        if !config.has_key("backup_config_files") {
            config.set_item("backup_config_files", ConfigItem::List(ConfigList::new()));
        }
        if !config.has_key("install_time") {
            config.set_string("install_time", &now_string());
        }
        if !config.has_key("installation_id") {
            config.set_string("installation_id", &format!("installation-{}", now_string()));
        }
        if !config.has_key("rime_version") {
            config.set_string("rime_version", "1.18.0");
        }
        config.save_to_file(Path::new(&path)).is_ok()
    }
}
