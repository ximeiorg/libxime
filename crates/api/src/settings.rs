use super::XimeApi;
use crate::config_patch::{apply_config_patch, apply_default_preset_fallback, patched_preset};
use crate::*;

impl XimeApi {
    /// 解析并缓存方案配置。
    ///
    /// 方案配置按文件签名（mtime + 长度）缓存，重新部署后自动失效。
    pub fn load_schema_config_cached(schema_path: &Path) -> std::io::Result<config::Config> {
        use std::sync::{Mutex, OnceLock};
        type ConfigCache =
            std::collections::HashMap<std::path::PathBuf, (u64, u64, config::Config)>;
        static CACHE: OnceLock<Mutex<ConfigCache>> = OnceLock::new();

        let signature = |path: &Path| -> Option<(u64, u64)> {
            let meta = std::fs::metadata(path).ok()?;
            let mtime = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|delta| delta.as_secs())
                .unwrap_or(0);
            Some((mtime, meta.len()))
        };
        // 排查用：`XIME_NO_CONFIG_CACHE=1` 关掉缓存，排除缓存导致的陈旧配置。
        if std::env::var_os("XIME_NO_CONFIG_CACHE").is_some() {
            return Self::load_schema_config(schema_path);
        }
        let Some((mtime, len)) = signature(schema_path) else {
            // 文件都不在，交给原实现报错。
            return Self::load_schema_config(schema_path);
        };

        let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
        {
            let cache = cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some((cached_mtime, cached_len, config)) = cache.get(schema_path)
                && (*cached_mtime, *cached_len) == (mtime, len)
            {
                return Ok(config.clone());
            }
        }
        let config = Self::load_schema_config(schema_path)?;
        let mut cache = cache
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cache.insert(schema_path.to_path_buf(), (mtime, len, config.clone()));
        Ok(config)
    }

    pub fn load_schema_config(schema_path: &Path) -> std::io::Result<config::Config> {
        let file_name = schema_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        let stem = file_name
            .strip_suffix(".schema.yaml")
            .ok_or_else(|| std::io::Error::other("schema file name"))?;
        let dir = schema_path.parent().unwrap_or_else(|| Path::new("."));
        // `default.custom.yaml` 先应用到 `default` 预设，再供 schema `import_preset`。
        let default_preset = patched_preset(dir, "default");
        let loader_preset = default_preset.clone();
        let loader = move |resource: &str| {
            if resource == "default"
                && let Some(preset) = &loader_preset
            {
                return Some(preset.clone());
            }
            let plain = dir.join(format!("{resource}.yaml"));
            if plain.is_file() {
                return std::fs::read_to_string(plain).ok();
            }
            std::fs::read_to_string(dir.join(format!("{resource}.schema.yaml"))).ok()
        };
        let mut compiler = config::ConfigCompiler::new(&loader);
        let mut config = compiler
            .compile_schema(stem)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let custom = schema_path.with_file_name(format!("{stem}.custom.yaml"));
        if let Ok(patch) = config::Config::load_from_file(&custom) {
            apply_config_patch(&mut config, &patch);
        }
        apply_default_preset_fallback(&mut config, default_preset.as_deref());
        Ok(config)
    }

    /// 校验一份 YAML 能否被配置层解析。
    pub fn validate_config_file(&self, path: impl AsRef<Path>) -> bool {
        config::Config::load_from_file(path).is_ok()
    }

    pub fn set_user_config_string(&mut self, key: &str, value: &str) -> bool {
        self.user_config
            .insert(key.to_string(), ConfigValue::String(value.to_string()));
        true
    }

    pub fn get_user_config_string(&self, key: &str) -> Option<&str> {
        match self.user_config.get(key) {
            Some(ConfigValue::String(value)) => Some(value),
            _ => None,
        }
    }

    pub fn set_user_config_bool(&mut self, key: &str, value: bool) -> bool {
        self.user_config
            .insert(key.to_string(), ConfigValue::Bool(value));
        true
    }

    pub fn get_user_config_bool(&self, key: &str) -> Option<bool> {
        match self.user_config.get(key) {
            Some(ConfigValue::Bool(value)) => Some(*value),
            _ => None,
        }
    }

    pub fn save_user_config(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let mut text = String::new();
        for (key, value) in &self.user_config {
            match value {
                ConfigValue::String(value) => {
                    text.push_str(&format!("{key}=s:{value}\n"));
                }
                ConfigValue::Bool(value) => {
                    text.push_str(&format!("{key}=b:{value}\n"));
                }
            }
        }
        std::fs::write(path, text)
    }

    pub fn load_user_config(&mut self, path: impl AsRef<Path>) -> std::io::Result<usize> {
        let text = std::fs::read_to_string(path)?;
        let mut loaded = 0;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if let Some(value) = value.strip_prefix("s:") {
                self.set_user_config_string(key, value);
                loaded += 1;
            } else if let Some(value) = value.strip_prefix("b:")
                && let Ok(value) = value.parse::<bool>()
            {
                self.set_user_config_bool(key, value);
                loaded += 1;
            }
        }
        Ok(loaded)
    }

    pub fn set_option(&mut self, name: &str, value: bool) {
        self.options.insert(name.to_string(), value);
        for session in self.sessions.values_mut() {
            // `Engine::OnOptionUpdate`：选项必须写入 Context，条件组件、
            // Lua `ctx:get_option` 与 ascii_mode 依赖它；选项变化清掉未确认
            // 段后由引擎收尾重组。
            session.set_session_option(name, value);
        }
    }

    pub fn get_option(&self, name: &str) -> bool {
        // 有活动 session 时反映其 Context；无 session 时回退到全局默认。
        if let Some(session) = self.sessions.values().next() {
            return session.active_context().get_option(name);
        }
        self.options.get(name).copied().unwrap_or(false)
    }

    /// 绑定指定会话的选项读写（C API 语义）。
    pub fn set_session_option(&mut self, session_id: u64, name: &str, value: bool) -> bool {
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return false;
        };
        session.last_active.set(std::time::Instant::now());
        session.set_session_option(name, value);
        true
    }

    pub fn session_option(&mut self, session_id: u64, name: &str) -> Option<bool> {
        let session = self.sessions.get(&session_id)?;
        Some(session.active_context().get_option(name))
    }

    /// 清理 5 分钟未活动的会话。
    pub fn cleanup_stale_sessions(&mut self) -> usize {
        let now = std::time::Instant::now();
        let before = self.sessions.len();
        let removed: Vec<u64> = self
            .sessions
            .iter()
            .filter(|(_, session)| now.duration_since(session.last_active.get()).as_secs() > 5 * 60)
            .map(|(id, _)| *id)
            .collect();
        for id in removed {
            self.destroy_session(id);
        }
        before - self.sessions.len()
    }

    /// 清理全部会话。
    pub fn cleanup_all_sessions(&mut self) {
        let ids: Vec<u64> = self.sessions.keys().copied().collect();
        for id in ids {
            self.destroy_session(id);
        }
    }

    /// 属性写入指定会话的 `Context`，
    /// 由 `Context::set_property` 发 property 通知（含 Lua 同步）。
    pub fn set_property(&mut self, session_id: u64, name: &str, value: &str) -> bool {
        let Some(session) = self.sessions.get_mut(&session_id) else {
            return false;
        };
        session.engine.context_mut().set_property(name, value);
        session.drain_lua_writes();
        true
    }

    /// 从指定会话的 `Context` 读属性。
    pub fn get_property(&self, session_id: u64, name: &str) -> Option<String> {
        let session = self.sessions.get(&session_id)?;
        let value = session.engine.context().get_property(name);
        if value.is_empty() { None } else { Some(value) }
    }

    pub fn schema_string(&mut self, session_id: u64, key: &str) -> Option<String> {
        self.session(session_id)
            .and_then(|session| session.engine.schema().config().get_string(key))
    }

    /// 当前方案 id。
    pub fn get_current_schema(&mut self, session_id: u64) -> Option<String> {
        self.session(session_id).and_then(|session| {
            session
                .engine
                .schema()
                .config()
                .get_string("schema/schema_id")
        })
    }
}
