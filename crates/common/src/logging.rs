//! 日志子系统。
//!
//! 每个 severity 一个文件、阈值文件、`<app>.<SEVERITY>` 符号链接；
//! 无目录时写 stderr。单文件超过 4 MiB 时截断重写。VLOG 默认关闭。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogSeverity {
    Info = 0,
    Warning = 1,
    Error = 2,
    Fatal = 3,
}

impl LogSeverity {
    fn name(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warning => "WARNING",
            Self::Error => "ERROR",
            Self::Fatal => "FATAL",
        }
    }
}

static VLOG_LEVEL: AtomicI32 = AtomicI32::new(0);

/// 单个日志文件上限；达到上限后截断重写，避免长期运行无限增长。
const MAX_LOG_FILE_BYTES: u64 = 4 * 1024 * 1024;

struct LoggerState {
    app_name: String,
    min_level: LogSeverity,
    log_dirs: Vec<PathBuf>,
    initialized: bool,
    files: [Option<PathBuf>; 4],
    sizes: [u64; 4],
}

impl Default for LoggerState {
    fn default() -> Self {
        Self {
            app_name: String::new(),
            min_level: LogSeverity::Info,
            log_dirs: Vec::new(),
            initialized: false,
            files: [None, None, None, None],
            sizes: [0; 4],
        }
    }
}

fn state() -> &'static Mutex<LoggerState> {
    static STATE: OnceLock<Mutex<LoggerState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(LoggerState::default()))
}

pub fn initialize(app_name: &str, min_log_level: i32, log_dir: Option<&Path>) {
    let mut state = state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if state.initialized {
        return;
    }
    state.app_name = app_name.to_string();
    state.min_level = match min_log_level {
        0 => LogSeverity::Info,
        1 => LogSeverity::Warning,
        2 => LogSeverity::Error,
        _ => LogSeverity::Fatal,
    };
    state.log_dirs = match log_dir {
        Some(dir) if !dir.as_os_str().is_empty() => vec![dir.to_path_buf()],
        Some(_) => Vec::new(),
        None => vec![std::env::temp_dir().join("xime-logs")],
    };
    if let Some(dir) = state.log_dirs.first() {
        let _ = fs::create_dir_all(dir);
    }
    state.files = [None, None, None, None];
    state.sizes = [0; 4];
    state.initialized = true;
}

pub fn shutdown() {
    let mut state = state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state.initialized = false;
    state.log_dirs.clear();
    state.files = [None, None, None, None];
    state.sizes = [0; 4];
}

pub fn is_initialized() -> bool {
    state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .initialized
}

pub fn is_log_to_stderr() -> bool {
    let state = state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state.log_dirs.is_empty()
}

pub fn logging_directories() -> Vec<String> {
    let state = state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    state
        .log_dirs
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect()
}

pub fn vlog_is_on(level: i32) -> bool {
    VLOG_LEVEL.load(Ordering::Relaxed) >= level
}

pub fn set_vlog_level(level: i32) {
    VLOG_LEVEL.store(level.max(0), Ordering::Relaxed);
}

pub fn log_fatal(file: &str, line: i32, message: &str) -> ! {
    log_message(LogSeverity::Fatal, file, line, message);
    std::process::abort()
}

pub fn log_if<F: FnOnce()>(condition: bool, _severity: LogSeverity, _file: &str, _line: i32, f: F) {
    if condition {
        f();
    }
}

pub fn log_every_n(
    counter: &std::sync::atomic::AtomicUsize,
    n: usize,
    severity: LogSeverity,
    file: &str,
    line: i32,
    message: &str,
) {
    if n == 0 {
        return;
    }
    let count = counter.fetch_add(1, Ordering::Relaxed);
    if count.is_multiple_of(n) {
        log_message(severity, file, line, message);
    }
}

pub fn log_message(severity: LogSeverity, file: &str, line: i32, message: &str) {
    let mut state = state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !state.initialized || severity < state.min_level {
        return;
    }
    let timestamp = timestamp();
    let line_text = format!(
        "[{timestamp}] [{}] [{}] [{}:{}] {}\n",
        state.app_name,
        severity.name().to_lowercase(),
        file,
        line,
        message
    );
    if state.log_dirs.is_empty() {
        let _ = std::io::stderr().write_all(line_text.as_bytes());
        return;
    }
    for index in 0..=severity as usize {
        let Some(path) = ensure_file(&mut state, index) else {
            continue;
        };
        let bytes = line_text.as_bytes();
        let line_len = bytes.len() as u64;
        let current = state.sizes[index];
        let rotate = current > 0 && current.saturating_add(line_len) > MAX_LOG_FILE_BYTES;
        let mut options = OpenOptions::new();
        options.write(true).create(true);
        if rotate {
            options.truncate(true);
        } else {
            options.append(true);
        }
        if let Ok(mut file) = options.open(&path)
            && file.write_all(bytes).is_ok()
        {
            state.sizes[index] = if rotate { 0 } else { current }.saturating_add(line_len);
        }
    }
    if severity >= LogSeverity::Error {
        let _ = std::io::stderr().write_all(line_text.as_bytes());
    }
}

fn ensure_file(state: &mut LoggerState, index: usize) -> Option<PathBuf> {
    if let Some(path) = &state.files[index] {
        return Some(path.clone());
    }
    let dir = state.log_dirs.first()?.clone();
    let severity = match index {
        0 => LogSeverity::Info,
        1 => LogSeverity::Warning,
        2 => LogSeverity::Error,
        _ => LogSeverity::Fatal,
    };
    let filename = format!(
        "{}.{}.{}.{}.log",
        state.app_name,
        file_stamp(),
        std::process::id(),
        severity.name()
    );
    let path = dir.join(&filename);
    let _ = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map(|_| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
            }
        });
    let link = dir.join(format!("{}.{}", state.app_name, severity.name()));
    let _ = fs::remove_file(&link);
    #[cfg(unix)]
    {
        let _ = std::os::unix::fs::symlink(&path, &link);
    }
    state.sizes[index] = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    state.files[index] = Some(path.clone());
    Some(path)
}

fn timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}", now.as_secs(), now.subsec_millis())
}

fn file_stamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}", now.as_secs())
}
