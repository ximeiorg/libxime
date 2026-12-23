//! 部署任务（名称与参考实现的 DeploymentTask 对齐）。

use super::XimeApi;
use config::{Config, ConfigItem, ConfigList};
use std::path::{Path, PathBuf};

fn ctime_now() -> String {
    chrono::Local::now()
        .format("%a %b %e %H:%M:%S %Y")
        .to_string()
}

fn generate_uuid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let count = u128::from(COUNTER.fetch_add(1, Ordering::Relaxed));
    let pid = u128::from(std::process::id());
    let mixed = now
        .wrapping_mul(6364136223846793005)
        .wrapping_add(count.wrapping_mul(1442695040888963407))
        .wrapping_add(pid);
    let bytes = (mixed as u64 ^ (mixed >> 64) as u64).to_be_bytes();
    let mut hex = String::new();
    for byte in [
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[0] ^ 0x5a,
        bytes[4],
        bytes[5] ^ 0xa5,
        bytes[6],
        bytes[7],
        bytes[1] ^ 0x3c,
        bytes[2],
        bytes[0],
        bytes[3] ^ 0x7e,
        bytes[4],
        bytes[5],
        bytes[6] ^ 0x11,
    ] {
        hex.push_str(&format!("{byte:02x}"));
    }
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

fn yaml_mtime_seconds(dir: &Path) -> u64 {
    let mut latest = std::fs::metadata(dir)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_secs());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return latest;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name == "user.yaml" || !name.ends_with(".yaml") || !path.is_file() {
            continue;
        }
        if let Ok(time) = path
            .metadata()
            .and_then(|meta| meta.modified())
            .and_then(|time| {
                time.duration_since(std::time::UNIX_EPOCH)
                    .map_err(std::io::Error::other)
            })
        {
            latest = latest.max(time.as_secs());
        }
    }
    latest
}

impl XimeApi {
    pub fn installation_update(&mut self) -> bool {
        let Some(user) = self.data_dir.clone() else {
            return false;
        };
        if std::fs::create_dir_all(&user).is_err() {
            return false;
        }
        let path = user.join("installation.yaml");
        let existing = Config::load_from_file(&path)
            .ok()
            .filter(|config| config.root().as_map().is_some());
        let mut config = existing.clone().unwrap_or_default();
        let mut installation_id = config.get_string("installation_id").unwrap_or_default();
        if existing.is_some() {
            if let Some(sync) = config.get_string("sync_dir").filter(|v| !v.is_empty()) {
                self.sync_dir = Some(PathBuf::from(sync));
            } else {
                self.sync_dir = Some(user.join("sync"));
            }
            if let Some(backup) = config.get_bool("backup_config_files") {
                self.backup_config_files = backup;
            }
            if !installation_id.is_empty() {
                self.identity.user_id = installation_id.clone();
                self.deploy_user_id = installation_id.clone();
            }
        } else {
            self.sync_dir = Some(user.join("sync"));
        }
        let last_code = config
            .get_string("distribution_code_name")
            .unwrap_or_default();
        let last_version = config
            .get_string("distribution_version")
            .unwrap_or_default();
        let last_rime = config.get_string("rime_version").unwrap_or_default();
        if !installation_id.is_empty()
            && last_code == self.identity.distribution_code_name
            && last_version == self.identity.distribution_version
            && last_rime == "1.18.0"
        {
            return true;
        }
        let now = ctime_now();
        if installation_id.is_empty() {
            installation_id = generate_uuid();
            self.identity.user_id = installation_id.clone();
            self.deploy_user_id = installation_id.clone();
            config.set_string("installation_id", &installation_id);
            config.set_string("install_time", &now);
        } else {
            config.set_string("update_time", &now);
        }
        if !self.identity.distribution_name.is_empty() {
            config.set_string("distribution_name", &self.identity.distribution_name);
        }
        if !self.identity.distribution_code_name.is_empty() {
            config.set_string(
                "distribution_code_name",
                &self.identity.distribution_code_name,
            );
        }
        if !self.identity.distribution_version.is_empty() {
            config.set_string("distribution_version", &self.identity.distribution_version);
        }
        let sync_text = self.sync_data_path().to_string_lossy().into_owned();
        config.set_string("sync_dir", &sync_text);
        config.set_bool("backup_config_files", self.backup_config_files);
        config.set_string("rime_version", "1.18.0");
        config.save_to_file(&path).is_ok()
    }

    pub fn detect_modifications(&self) -> bool {
        let Some(user) = self.data_dir.clone() else {
            return false;
        };
        let shared = self.shared_data_path();
        let mut last_modified = yaml_mtime_seconds(&user);
        if shared != user {
            last_modified = last_modified.max(yaml_mtime_seconds(&shared));
        }
        let last_build_time = Config::load_from_file(user.join("user.yaml"))
            .ok()
            .and_then(|config| config.get_int("var/last_build_time"))
            .unwrap_or(0);
        last_modified as i64 > last_build_time
    }

    pub fn clean_old_log_files(&self) -> bool {
        let today = chrono::Local::now().format(".%Y%m%d").to_string();
        let app_name = self.app_name.clone();
        let mut dirs: Vec<PathBuf> = common::logging_directories()
            .into_iter()
            .map(PathBuf::from)
            .collect();
        if let Some(user) = self.data_dir.as_ref() {
            for name in ["logs", "log"] {
                let dir = user.join(name);
                if dir.is_dir() && !dirs.contains(&dir) {
                    dirs.push(dir);
                }
            }
        }
        let mut success = true;
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut remove = Vec::new();
            let mut in_use = std::collections::BTreeSet::new();
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
                    continue;
                };
                let file_type = entry.file_type();
                let is_symlink = file_type.as_ref().is_ok_and(|kind| kind.is_symlink());
                if is_symlink {
                    if let Ok(target) = std::fs::read_link(&path)
                        && let Some(target_name) = target.file_name().and_then(|name| name.to_str())
                        && target_name.starts_with(&app_name)
                        && target_name.ends_with(".log")
                    {
                        in_use.insert(target);
                    }
                    continue;
                }
                if file_type.as_ref().is_ok_and(|kind| kind.is_file())
                    && file_name.starts_with(&app_name)
                    && file_name.ends_with(".log")
                    && !file_name.contains(&today)
                {
                    remove.push(path);
                }
            }
            for path in remove {
                if let Some(name) = path.file_name()
                    && in_use.contains(&PathBuf::from(name))
                {
                    continue;
                }
                if std::fs::remove_file(&path).is_err() {
                    success = false;
                }
            }
        }
        success
    }

    pub fn cleanup_trash(&self) -> bool {
        let Some(user) = self.data_dir.clone() else {
            return false;
        };
        if !user.is_dir() {
            return false;
        }
        let trash = user.join("trash");
        let Ok(entries) = std::fs::read_dir(&user) else {
            return false;
        };
        let mut failed = false;
        let mut created = false;
        for entry in entries.flatten() {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let garbage = name == "rime.log"
                || name.ends_with(".bin")
                || name.ends_with(".reverse.kct")
                || name.ends_with(".userdb.kct.old")
                || name.ends_with(".userdb.kct.snapshot");
            if !garbage {
                continue;
            }
            if !created {
                if std::fs::create_dir_all(&trash).is_err() {
                    return false;
                }
                created = true;
            }
            let backup = trash.join(name);
            if std::fs::rename(&path, &backup).is_err() {
                failed = true;
            }
        }
        !failed
    }

    pub fn backup_config_files_task(&self) -> bool {
        if !self.backup_config_files {
            return true;
        }
        let Some(user) = self.data_dir.clone() else {
            return false;
        };
        if !user.is_dir() {
            return false;
        }
        let backup_dir = self.user_data_sync_path();
        if std::fs::create_dir_all(&backup_dir).is_err() {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(&user) else {
            return false;
        };
        let mut failed = false;
        for entry in entries.flatten() {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let is_yaml = name.ends_with(".yaml");
            let is_text = name.ends_with(".txt");
            if !is_yaml && !is_text {
                continue;
            }
            let backup = backup_dir.join(name);
            if let (Ok(left), Ok(right)) = (std::fs::read(&path), std::fs::read(&backup))
                && left == right
            {
                continue;
            }
            if is_yaml
                && !name.ends_with(".custom.yaml")
                && Config::load_from_file(&path)
                    .ok()
                    .and_then(|config| config.get_string("customization"))
                    .is_some()
            {
                continue;
            }
            if std::fs::copy(&path, &backup).is_err() {
                failed = true;
            }
        }
        !failed
    }

    pub fn symlinking_prebuilt_dictionaries(&self) -> bool {
        let Some(user) = self.data_dir.clone() else {
            return false;
        };
        let shared = self.shared_data_path();
        if !shared.is_dir() || !user.is_dir() || shared == user {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(&user) else {
            return false;
        };
        let mut success = true;
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if !meta.file_type().is_symlink() {
                continue;
            }
            let target = std::fs::read_link(&path).ok();
            let bad_link = std::fs::canonicalize(&path).is_err();
            let linked_to_shared = target
                .as_ref()
                .and_then(|target| std::fs::canonicalize(target).ok())
                .and_then(|target| target.parent().map(Path::to_path_buf))
                .and_then(|parent| {
                    std::fs::canonicalize(&shared)
                        .ok()
                        .map(|shared| shared == parent)
                })
                .unwrap_or(false);
            if bad_link || linked_to_shared {
                if std::fs::remove_file(&path).is_err() {
                    success = false;
                }
            }
        }
        success
    }

    pub fn user_dict_upgrade(&mut self) -> bool {
        if let Some(user) = self.data_dir.clone() {
            self.recover_user_dicts(&user);
        }
        true
    }

    pub fn user_dict_sync(&self) -> bool {
        let Some(user) = self.data_dir.clone() else {
            return false;
        };
        let sync_dir = self.sync_data_path();
        if std::fs::create_dir_all(&sync_dir).is_err() {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(&user) else {
            return false;
        };
        let user_id = self.deployer_user_id().to_string();
        let mut names = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("userdb")
                && let Some(name) = path.file_stem().and_then(|name| name.to_str())
            {
                names.push(name.to_string());
            }
        }
        names.sort();
        let mut success = true;
        for name in &names {
            let snapshot_file = format!("{name}.userdb.txt");
            if let Ok(devices) = std::fs::read_dir(&sync_dir) {
                for device in devices.flatten() {
                    let device_dir = device.path();
                    if !device_dir.is_dir() {
                        continue;
                    }
                    let snapshot = device_dir.join(&snapshot_file);
                    if !snapshot.is_file() {
                        continue;
                    }
                    let db_path = user.join(format!("{name}.userdb"));
                    let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
                        .with_name(name)
                        .with_user_id(user_id.clone());
                    if db.open() {
                        if !db.merge_restore(&snapshot) {
                            success = false;
                        }
                        db.close();
                    } else {
                        let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
                            .with_name(name)
                            .with_user_id(user_id.clone());
                        if db.open_read_only() {
                            db.close();
                        }
                        success = false;
                    }
                }
            }
            let backup_dir = sync_dir.join(&user_id);
            if std::fs::create_dir_all(&backup_dir).is_err() {
                success = false;
                continue;
            }
            let snapshot = backup_dir.join(&snapshot_file);
            let db_path = user.join(format!("{name}.userdb"));
            let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
                .with_name(name)
                .with_user_id(user_id.clone());
            let ok = if db.open_read_only() {
                let backed = db.uniform_backup(&snapshot);
                db.close();
                backed
            } else {
                false
            };
            if !ok {
                success = false;
            }
        }
        success
    }

    pub fn config_file_update(&mut self, file_name: &str) -> bool {
        if file_name.ends_with(".schema.yaml") {
            let stem = file_name.trim_end_matches(".schema.yaml");
            return self.write_compiled_schema(stem);
        }
        let (shared, user) = (
            self.shared_data_path(),
            self.data_dir.clone().unwrap_or_else(|| PathBuf::from(".")),
        );
        let source = if shared.join(file_name).is_file() {
            shared.join(file_name)
        } else if user.join(file_name).is_file() {
            user.join(file_name)
        } else {
            return false;
        };
        let Ok(mut config) = Config::load_from_file(&source) else {
            return false;
        };
        let stem = file_name.trim_end_matches(".yaml");
        for dir in [&shared, &user] {
            let custom = dir.join(format!("{stem}.custom.yaml"));
            if let Ok(patch) = Config::load_from_file(&custom) {
                crate::config_patch::apply_config_patch(&mut config, &patch);
            }
        }
        let Ok(compiled) = config.to_yaml_string() else {
            return false;
        };
        let staging = self.staging_data_path();
        let _ = std::fs::create_dir_all(&staging);
        std::fs::write(staging.join(file_name), compiled).is_ok()
    }

    fn write_compiled_schema(&mut self, schema_id: &str) -> bool {
        let file_name = format!("{schema_id}.schema.yaml");
        let shared = self.shared_data_path();
        let user = self.data_dir.clone().unwrap_or_else(|| PathBuf::from("."));
        let source = if shared.join(&file_name).is_file() {
            shared.join(&file_name)
        } else if user.join(&file_name).is_file() {
            user.join(&file_name)
        } else {
            return false;
        };
        let Ok(config) = XimeApi::load_schema_config(&source) else {
            return false;
        };
        let Ok(text) = config.to_yaml_string() else {
            return false;
        };
        let staging = self.staging_data_path();
        if std::fs::create_dir_all(&staging).is_err() {
            return false;
        }
        std::fs::write(staging.join(&file_name), text).is_ok()
    }

    pub fn schema_update(&mut self, source_path: &Path) -> bool {
        let Ok(config) = Config::load_from_file(source_path) else {
            return false;
        };
        let Some(schema_id) = config
            .get_string("schema/schema_id")
            .filter(|id| !id.is_empty())
        else {
            return false;
        };
        if !source_path.is_file() {
            return false;
        }
        let Some(user) = self.data_dir.clone() else {
            return false;
        };
        let source_dir = source_path.parent().unwrap_or_else(|| Path::new("."));
        let staging_schema = self
            .staging_data_path()
            .join(format!("{schema_id}.schema.yaml"));
        let _ = std::fs::create_dir_all(staging_schema.parent().unwrap_or(Path::new(".")));
        // 拷贝源 schema 到用户目录便于后续解析，并编译入库。
        let user_schema = user.join(format!("{schema_id}.schema.yaml"));
        if source_path != user_schema {
            let _ = std::fs::copy(source_path, &user_schema);
        }
        if let Ok(compiled) = XimeApi::load_schema_config(&user_schema) {
            if let Ok(text) = compiled.to_yaml_string() {
                let _ = std::fs::write(&staging_schema, text);
            }
            if let Some(dictionary) = compiled.get_string("translator/dictionary") {
                let dict_source = if user.join(format!("{dictionary}.dict.yaml")).is_file()
                    || user.join(format!("{dictionary}.schema.yaml")).is_file()
                {
                    user.clone()
                } else {
                    source_dir.to_path_buf()
                };
                if dict_source != user
                    && let Ok(entries) = std::fs::read_dir(&dict_source)
                {
                    let prefix = format!("{dictionary}.");
                    for entry in entries.flatten() {
                        let name = entry.file_name();
                        let Some(name) = name.to_str() else {
                            continue;
                        };
                        if name.starts_with(&prefix) || name.ends_with(".dict.yaml") {
                            let _ = std::fs::copy(entry.path(), user.join(name));
                        }
                    }
                }
                self.data_dir = Some(user.clone());
                if self
                    .deploy_schema_with_checksum(&user_schema, &user, &user_schema)
                    .is_err()
                {
                    return false;
                }
            }
        }
        true
    }

    pub fn prebuild_all_schemas(&mut self) -> bool {
        let shared = self.shared_data_path();
        let user = self.data_dir.clone();
        let mut dirs = vec![shared];
        if let Some(user) = user
            && !dirs.contains(&user)
        {
            dirs.push(user);
        }
        let mut success = true;
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut paths: Vec<PathBuf> = entries
                .flatten()
                .map(|entry| entry.path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.ends_with(".schema.yaml"))
                })
                .collect();
            paths.sort();
            for path in paths {
                if !self.schema_update(&path) {
                    success = false;
                }
            }
        }
        success
    }

    pub fn workspace_update(&mut self) -> bool {
        let Some(dir) = self.data_dir.clone() else {
            return false;
        };
        let _ = self.config_file_update("default.yaml");
        let result = self.deploy(&dir);
        if result.is_err() {
            return false;
        }
        let user_config_path = dir.join("user.yaml");
        let mut user_config = Config::load_from_file(&user_config_path).unwrap_or_default();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs() as i64);
        user_config.set_int("var/last_build_time", now);
        let _ = user_config.save_to_file(&user_config_path);
        true
    }

    /// 参考 `Deployer::RunTask` 的任务入口。
    pub fn run_task(&mut self, name: &str) -> bool {
        match name {
            "installation_update" => self.installation_update(),
            "detect_modifications" => self.detect_modifications(),
            "workspace_update" => self.workspace_update(),
            "prebuild_all_schemas" | "prebuild" => self.prebuild_all_schemas(),
            "config_file_update" => false,
            "symlinking_prebuilt_dictionaries" => self.symlinking_prebuilt_dictionaries(),
            "user_dict_upgrade" | "user_dict_recovery" => self.user_dict_upgrade(),
            "user_dict_sync" => self.user_dict_sync(),
            "backup_config_files" => self.backup_config_files_task(),
            "cleanup_trash" => self.cleanup_trash(),
            "clean_old_log_files" | "clean_old_logs" => self.clean_old_log_files(),
            "schema_update" => false,
            _ => false,
        }
    }

    /// 按参考 `RimeDeployWorkspace` 顺序执行同步部署。
    pub fn deploy_workspace(&mut self) -> bool {
        let installed = self.installation_update();
        let workspace = self.workspace_update();
        let upgraded = self.user_dict_upgrade();
        let cleaned = self.cleanup_trash();
        installed && workspace && upgraded && cleaned
    }

    pub fn deploy_schema_file(&mut self, path: &Path) -> bool {
        self.schema_update(path)
    }

    pub fn sync_user_data_task(&mut self) -> bool {
        self.cleanup_all_sessions();
        let _ = self.installation_update();
        let _ = self.backup_config_files_task();
        self.user_dict_sync()
    }

    /// 兼容旧测试/调用：确保 ConfigList/ConfigItem 类型被引用。
    #[allow(dead_code)]
    fn _items() -> (ConfigList, ConfigItem) {
        (ConfigList::new(), ConfigItem::Null)
    }
}
