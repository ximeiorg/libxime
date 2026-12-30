//! 部署任务（名称与参考实现的 DeploymentTask 对齐）。

use super::XimeApi;
use config::{Config, ConfigItem, ConfigList, ConfigMap, ConfigValue};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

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

fn mtime_seconds(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_secs())
}

/// user → shared 资源解析（同 Rime `FallbackResourceResolver`）。
fn resolve_resource_file(resource_id: &str, user: &Path, shared: &Path) -> Option<PathBuf> {
    for dir in [user, shared] {
        let direct = dir.join(format!("{resource_id}.yaml"));
        if direct.is_file() {
            return Some(direct);
        }
        let schema = dir.join(format!("{resource_id}.schema.yaml"));
        if schema.is_file() {
            return Some(schema);
        }
    }
    None
}

/// 完整配置编译：ConfigCompiler（`__include`/`__patch`/`/+`/`/=`）+ custom patch
/// + `__build_info` 时间戳（参考 `AutoPatchConfigPlugin`/`BuildInfoPlugin`）。
fn compile_config_resource(
    file_name: &str,
    user: &Path,
    shared: &Path,
    is_schema: bool,
) -> Option<(Config, std::collections::BTreeMap<String, u64>)> {
    let resource_id = file_name
        .strip_suffix(".yaml")
        .unwrap_or(file_name)
        .to_string();
    let patch_id = if let Some(stem) = resource_id.strip_suffix(".schema") {
        format!("{stem}.custom")
    } else {
        format!("{resource_id}.custom")
    };
    let stamps = Arc::new(Mutex::new(std::collections::BTreeMap::<String, u64>::new()));
    let user_buf = user.to_path_buf();
    let shared_buf = shared.to_path_buf();
    let loader_stamps = Arc::clone(&stamps);
    let loader = move |resource: &str| -> Option<String> {
        let path = resolve_resource_file(resource, &user_buf, &shared_buf);
        let mtime = path.as_ref().map_or(0, |path| mtime_seconds(path));
        if let Ok(mut map) = loader_stamps.lock() {
            map.insert(resource.to_string(), mtime);
        }
        let path = path?;
        std::fs::read_to_string(path).ok()
    };
    let mut compiler = config::ConfigCompiler::new(&loader);
    let mut config = if is_schema {
        compiler
            .compile_schema_patched(&resource_id, &patch_id)
            .ok()?
    } else {
        compiler.compile_patched(&resource_id, &patch_id).ok()?
    };
    if is_schema {
        let patch_stamps = Arc::new(Mutex::new(std::collections::BTreeMap::<String, u64>::new()));
        let user_buf = user.to_path_buf();
        let shared_buf = shared.to_path_buf();
        let loader_stamps = Arc::clone(&patch_stamps);
        let default_loader = move |resource: &str| -> Option<String> {
            let path = resolve_resource_file(resource, &user_buf, &shared_buf);
            let mtime = path.as_ref().map_or(0, |path| mtime_seconds(path));
            if let Ok(mut map) = loader_stamps.lock() {
                map.insert(resource.to_string(), mtime);
            }
            std::fs::read_to_string(path?).ok()
        };
        let mut default_compiler = config::ConfigCompiler::new(&default_loader);
        if let Ok(default_config) = default_compiler.compile_patched("default", "default.custom") {
            if let Ok(yaml) = default_config.to_yaml_string() {
                crate::config_patch::apply_default_preset_fallback(&mut config, Some(&yaml));
            }
            if let Ok(map) = patch_stamps.lock() {
                for (key, value) in map.iter() {
                    // 默认预设被负载进来的资源也进入 build_info。
                    if let Ok(mut main) = stamps.lock() {
                        main.entry(key.clone()).or_insert(*value);
                    }
                }
            }
        }
    }
    let timestamps = stamps
        .lock()
        .ok()
        .map(|map| map.clone())
        .unwrap_or_default();
    let mut timestamps_map = ConfigMap::new();
    for (resource, mtime) in &timestamps {
        timestamps_map.insert(resource.clone(), ConfigValue::Int(*mtime as i64));
    }
    let mut build_info = ConfigMap::new();
    build_info.insert("rime_version", ConfigValue::String("1.18.0".to_string()));
    build_info.insert("timestamps", ConfigItem::Map(timestamps_map));
    config.set_item("__build_info", ConfigItem::Map(build_info));
    Some((config, timestamps))
}

/// 参考 `ConfigNeedsUpdate`：`__build_info/timestamps` 与源文件 mtime 比对。
fn config_needs_update(existing: &Config, user: &Path, shared: &Path) -> bool {
    let Some(build_info) = existing.get_map("__build_info") else {
        return true;
    };
    let Some(timestamps) = build_info.get("timestamps").and_then(ConfigItem::as_map) else {
        return true;
    };
    for (resource, item) in timestamps.iter() {
        let Some(recorded) = item.as_value().and_then(ConfigValue::as_i64) else {
            return true;
        };
        match resolve_resource_file(resource, user, shared) {
            None => {
                if recorded != 0 {
                    return true;
                }
            }
            Some(path) => {
                if recorded != mtime_seconds(&path) as i64 {
                    return true;
                }
            }
        }
    }
    false
}

fn remove_version_suffix(version: &mut String, suffix: &str) -> bool {
    if let Some(pos) = version.find(suffix) {
        version.truncate(pos);
        true
    } else {
        false
    }
}

fn compare_version_string(x: &str, y: &str) -> i32 {
    let (xb, yb) = (x.as_bytes(), y.as_bytes());
    let (mut i, mut j) = (0usize, 0usize);
    while i < xb.len() || j < yb.len() {
        let mut v1 = 0i32;
        let mut v2 = 0i32;
        while i < xb.len() && xb[i] != b'.' {
            v1 = v1 * 10 + i32::from(xb[i].saturating_sub(b'0'));
            i += 1;
        }
        i += 1;
        while j < yb.len() && yb[j] != b'.' {
            v2 = v2 * 10 + i32::from(yb[j].saturating_sub(b'0'));
            j += 1;
        }
        j += 1;
        if v1 > v2 {
            return 1;
        }
        if v1 < v2 {
            return -1;
        }
    }
    0
}

fn trash_deprecated_user_copy(shared: &Path, user: &Path, file_name: &str, version_key: &str) {
    let shared_copy = shared.join(file_name);
    let user_copy = user.join(file_name);
    if !shared_copy.is_file() || !user_copy.is_file() {
        return;
    }
    if let (Ok(a), Ok(b)) = (shared_copy.canonicalize(), user_copy.canonicalize())
        && a == b
    {
        return;
    }
    let mut shared_version = Config::load_from_file(&shared_copy)
        .ok()
        .and_then(|config| config.get_string(version_key))
        .unwrap_or_default();
    remove_version_suffix(&mut shared_version, ".minimal");
    let mut user_version = String::new();
    let mut customized = false;
    if let Ok(config) = Config::load_from_file(&user_copy)
        && let Some(version) = config.get_string(version_key)
    {
        user_version = version;
        customized = remove_version_suffix(&mut user_version, ".custom.");
    }
    let cmp = compare_version_string(&shared_version, &user_version);
    if cmp > 0 || (cmp == 0 && customized) {
        let trash = user.join("trash");
        if std::fs::create_dir_all(&trash).is_ok()
            && let Some(name) = user_copy.file_name()
        {
            let _ = std::fs::rename(&user_copy, trash.join(name));
        }
    }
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
        let saved = config.save_to_file(&path).is_ok();
        let sync_dir = self.deployer_sync_dir();
        for session in self.sessions.values() {
            for runtime in &session.lua_runtimes {
                if let Ok(runtime) = runtime.lock() {
                    runtime.set_sync_dir(&sync_dir);
                }
            }
        }
        saved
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
        let mut success = false;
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
            if (bad_link || linked_to_shared) && std::fs::remove_file(&path).is_err() {
                success = false;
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
        self.config_file_update_with_version(file_name, "")
    }

    pub fn config_file_update_with_version(&mut self, file_name: &str, version_key: &str) -> bool {
        if file_name.ends_with(".schema.yaml") {
            let stem = file_name.trim_end_matches(".schema.yaml");
            return self.write_compiled_schema(stem);
        }
        self.compile_and_stage_config(file_name, version_key, false)
    }

    fn compile_and_stage_config(
        &mut self,
        file_name: &str,
        version_key: &str,
        is_schema: bool,
    ) -> bool {
        let shared = self.shared_data_path();
        let user = self.data_dir.clone().unwrap_or_else(|| PathBuf::from("."));
        // 版本较旧的用户目录副本移到 trash（参考 `TrashDeprecatedUserCopy`）。
        trash_deprecated_user_copy(&shared, &user, file_name, version_key);
        let Some((config, _timestamps)) =
            compile_config_resource(file_name, &user, &shared, is_schema)
        else {
            return false;
        };
        let staging = self.staging_data_path();
        let dest = staging.join(file_name);
        if dest.is_file()
            && let Ok(existing) = Config::load_from_file(&dest)
            && !config_needs_update(&existing, &user, &shared)
        {
            return true;
        }
        let Ok(compiled) = config.to_yaml_string() else {
            return false;
        };
        if std::fs::create_dir_all(&staging).is_err() {
            return false;
        }
        std::fs::write(dest, compiled).is_ok()
    }

    fn write_compiled_schema(&mut self, schema_id: &str) -> bool {
        let file_name = format!("{schema_id}.schema.yaml");
        self.compile_and_stage_config(&file_name, "schema/version", true)
    }

    pub fn schema_update(&mut self, source_path: &Path) -> bool {
        if !source_path.is_file() {
            return false;
        }
        let Ok(config) = Config::load_from_file(source_path) else {
            return false;
        };
        let Some(schema_id) = config
            .get_string("schema/schema_id")
            .filter(|id| !id.is_empty())
        else {
            return false;
        };
        if !self.write_compiled_schema(&schema_id) {
            return false;
        }
        let Some(user) = self.data_dir.clone() else {
            return false;
        };
        let staging_schema = self
            .staging_data_path()
            .join(format!("{schema_id}.schema.yaml"));
        let Ok(compiled) = Config::load_from_file(&staging_schema) else {
            return false;
        };
        if compiled.get_string("translator/dictionary").is_none() {
            return true;
        }
        self.data_dir = Some(user.clone());
        self.deploy_schema_with_checksum(source_path, &user, &staging_schema)
            .is_ok()
    }

    pub fn prebuild_all_schemas(&mut self) -> bool {
        let shared = self.shared_data_path();
        if !shared.is_dir() {
            return false;
        }
        let Ok(entries) = std::fs::read_dir(&shared) else {
            return false;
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
        let mut success = true;
        for path in paths {
            if !self.schema_update(&path) {
                success = false;
            }
        }
        success
    }

    pub fn workspace_update(&mut self) -> bool {
        let Some(dir) = self.data_dir.clone() else {
            return false;
        };
        let shared = self.shared_data_path();
        let _ = self.config_file_update_with_version("default.yaml", "config_version");
        let _ = self.symlinking_prebuilt_dictionaries();
        let default_config = Config::load_from_file(self.staging_data_path().join("default.yaml"))
            .or_else(|_| Config::load_from_file(self.prebuilt_data_path().join("default.yaml")))
            .unwrap_or_default();
        let Some(schema_list) = default_config.get_list("schema_list") else {
            return false;
        };
        let ids: Vec<String> = schema_list
            .iter()
            .filter_map(|item| {
                item.as_map()
                    .and_then(|map| map.get("schema"))
                    .and_then(|value| value.as_value())
                    .map(ConfigValue::to_string_value)
                    .filter(|id| !id.is_empty())
            })
            .collect();
        let mut visited = std::collections::BTreeSet::new();
        let mut failure = false;
        for id in ids {
            self.update_schema_by_id(&id, &dir, &shared, &mut visited, &mut failure, false);
            if let Some(source) = resolve_resource_file(&id, &dir, &shared)
                && let Ok(config) = Config::load_from_file(&source)
                && let Some(dependencies) = config.get_list("schema/dependencies")
            {
                for item in dependencies.iter() {
                    if let Some(dependency) = item.as_value().map(ConfigValue::to_string_value) {
                        self.update_schema_by_id(
                            &dependency,
                            &dir,
                            &shared,
                            &mut visited,
                            &mut failure,
                            true,
                        );
                    }
                }
            }
        }
        // 产物同时放到 build/，避免随后的 cleanup_trash 把用户目录根下的
        // `*.bin` 当作旧格式垃圾移走（参考布局产物位于 staging/prebuilt）。
        let build_dir = dir.join("build");
        if std::fs::create_dir_all(&build_dir).is_ok()
            && let Ok(entries) = std::fs::read_dir(&dir)
        {
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if [
                    ".table.bin",
                    ".prism.bin",
                    ".reverse.bin",
                    ".gram",
                    ".predict.db",
                ]
                .iter()
                .any(|suffix| name.ends_with(suffix))
                {
                    let _ = std::fs::copy(entry.path(), build_dir.join(name));
                }
            }
        }
        let user_config_path = dir.join("user.yaml");
        let mut user_config = Config::load_from_file(&user_config_path).unwrap_or_default();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| duration.as_secs() as i64);
        user_config.set_int("var/last_build_time", now);
        let _ = user_config.save_to_file(&user_config_path);
        !failure
    }

    fn update_schema_by_id(
        &mut self,
        schema_id: &str,
        user: &Path,
        shared: &Path,
        visited: &mut std::collections::BTreeSet<String>,
        failure: &mut bool,
        as_dependency: bool,
    ) {
        if !visited.insert(schema_id.to_string()) {
            return;
        }
        let Some(source) = resolve_resource_file(schema_id, user, shared) else {
            if !as_dependency {
                *failure = true;
            }
            return;
        };
        if !self.schema_update(&source) {
            *failure = true;
        }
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
