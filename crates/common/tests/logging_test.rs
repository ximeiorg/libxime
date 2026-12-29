//! 移植自上游同名测试 的主要用例（不含 death test / stderr 重定向）。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn test_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

use common::logging::{
    LogSeverity, initialize, is_initialized, is_log_to_stderr, log_message, logging_directories,
    set_vlog_level, shutdown, vlog_is_on,
};

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xime-logging-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn log_files(dir: &Path, severity: &str) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && !path.is_symlink()
                && path.extension().and_then(|e| e.to_str()) == Some("log")
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.contains(&format!(".{severity}.log")))
        })
        .collect()
}

#[test]
fn writes_severity_threshold_files_and_links() {
    let _guard = test_lock().lock().unwrap();
    shutdown();
    let dir = temp_dir("threshold");
    initialize("rime.logging.test", 0, Some(&dir));
    assert!(is_initialized());
    assert_eq!(logging_directories().len(), 1);
    assert!(log_files(&dir, "INFO").is_empty());
    #[cfg(unix)]
    for severity in ["INFO", "WARNING", "ERROR", "FATAL"] {
        assert!(!dir.join(format!("rime.logging.test.{severity}")).exists());
    }

    log_message(LogSeverity::Info, "file.rs", 1, "info-message");
    assert_eq!(log_files(&dir, "INFO").len(), 1);
    assert!(log_files(&dir, "WARNING").is_empty());
    #[cfg(unix)]
    assert!(dir.join("rime.logging.test.INFO").exists());

    log_message(LogSeverity::Warning, "file.rs", 2, "warning-message");
    assert_eq!(log_files(&dir, "WARNING").len(), 1);
    log_message(LogSeverity::Error, "file.rs", 3, "error-message");
    assert_eq!(log_files(&dir, "ERROR").len(), 1);
    log_message(LogSeverity::Fatal, "file.rs", 4, "fatal-message");
    assert_eq!(log_files(&dir, "FATAL").len(), 1);

    let info = std::fs::read_to_string(&log_files(&dir, "INFO")[0]).unwrap();
    assert!(info.contains("info-message"));
    assert!(info.contains("fatal-message"));
    let warning = std::fs::read_to_string(&log_files(&dir, "WARNING")[0]).unwrap();
    assert!(!warning.contains("info-message"));
    assert!(warning.contains("warning-message"));
    let error = std::fs::read_to_string(&log_files(&dir, "ERROR")[0]).unwrap();
    assert!(!error.contains("warning-message"));
    assert!(error.contains("error-message"));
    let fatal = std::fs::read_to_string(&log_files(&dir, "FATAL")[0]).unwrap();
    assert!(!fatal.contains("error-message"));
    assert!(fatal.contains("fatal-message"));

    shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn filters_severities_below_min_level() {
    let _guard = test_lock().lock().unwrap();
    shutdown();
    let dir = temp_dir("filter");
    initialize("rime.logging.test", 2, Some(&dir));
    log_message(LogSeverity::Info, "file.rs", 1, "info-message");
    log_message(LogSeverity::Warning, "file.rs", 2, "warning-message");
    assert!(log_files(&dir, "INFO").is_empty());
    assert!(log_files(&dir, "WARNING").is_empty());
    log_message(LogSeverity::Error, "file.rs", 3, "error-message");
    assert_eq!(log_files(&dir, "ERROR").len(), 1);
    assert_eq!(log_files(&dir, "WARNING").len(), 1);
    assert_eq!(log_files(&dir, "INFO").len(), 1);
    for severity in ["INFO", "WARNING", "ERROR"] {
        let content = std::fs::read_to_string(&log_files(&dir, severity)[0]).unwrap();
        assert!(!content.contains("info-message"));
        assert!(!content.contains("warning-message"));
        assert!(content.contains("error-message"));
    }
    assert!(log_files(&dir, "FATAL").is_empty());
    shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn vlog_is_off_until_enabled() {
    let _guard = test_lock().lock().unwrap();
    shutdown();
    set_vlog_level(0);
    assert!(!vlog_is_on(1));
    assert!(!vlog_is_on(2));
    set_vlog_level(1);
    assert!(vlog_is_on(1));
    assert!(!vlog_is_on(2));
    set_vlog_level(0);
}

#[test]
fn empty_log_dir_logs_to_stderr() {
    let _guard = test_lock().lock().unwrap();
    shutdown();
    initialize("rime.logging.test", 0, Some(Path::new("")));
    assert!(is_initialized());
    assert!(is_log_to_stderr());
    assert!(logging_directories().is_empty());
    log_message(LogSeverity::Info, "file.rs", 1, "stderr-message");
    shutdown();
}

#[test]
fn null_log_dir_reports_candidates() {
    let _guard = test_lock().lock().unwrap();
    shutdown();
    initialize("rime.logging.test", 0, None);
    assert!(!logging_directories().is_empty());
    shutdown();
}

#[test]
fn log_if_does_not_evaluate_disabled_branch() {
    let _guard = test_lock().lock().unwrap_or_else(|e| e.into_inner());
    shutdown();
    let mut evaluated = false;
    common::logging::log_if(false, LogSeverity::Info, "file.rs", 1, || {
        evaluated = true;
    });
    assert!(!evaluated);
    let dir = temp_dir("log-if");
    initialize("rime.logging.test", 0, Some(&dir));
    common::logging::log_if(true, LogSeverity::Info, "file.rs", 2, || {
        log_message(LogSeverity::Info, "file.rs", 2, "log-if-message");
    });
    let content = std::fs::read_to_string(&log_files(&dir, "INFO")[0]).unwrap();
    assert!(content.contains("log-if-message"));
    shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn log_every_n_evaluates_on_schedule() {
    let _guard = test_lock().lock().unwrap_or_else(|e| e.into_inner());
    shutdown();
    let dir = temp_dir("every-n");
    initialize("rime.logging.test", 0, Some(&dir));
    let counter = std::sync::atomic::AtomicUsize::new(0);
    for _ in 0..3 {
        common::logging::log_every_n(
            &counter,
            2,
            LogSeverity::Info,
            "file.rs",
            1,
            "every-n-message",
        );
    }
    shutdown();
    let content = std::fs::read_to_string(&log_files(&dir, "INFO")[0]).unwrap();
    assert_eq!(content.matches("every-n-message").count(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn mirrors_errors_to_stderr_when_logging_to_file() {
    use std::os::fd::AsRawFd;

    let _guard = test_lock().lock().unwrap_or_else(|e| e.into_inner());
    shutdown();
    let dir = temp_dir("stderr-mirror");
    initialize("rime.logging.test", 0, Some(&dir));

    let capture_path = dir.join("captured-stderr.txt");
    let capture = std::fs::File::create(&capture_path).unwrap();
    let saved = unsafe { libc::dup(2) };
    assert!(saved >= 0);
    assert!(unsafe { libc::dup2(capture.as_raw_fd(), 2) } >= 0);

    log_message(LogSeverity::Info, "file.rs", 1, "info-not-mirrored");
    log_message(LogSeverity::Error, "file.rs", 2, "error-mirrored");
    let _ = std::io::Write::flush(&mut std::io::stderr());

    assert!(unsafe { libc::dup2(saved, 2) } >= 0);
    unsafe { libc::close(saved) };
    drop(capture);

    let captured = std::fs::read_to_string(&capture_path).unwrap();
    assert!(!captured.contains("info-not-mirrored"));
    assert!(captured.contains("error-mirrored"));
    shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[cfg(unix)]
#[test]
fn fatal_flushes_and_aborts() {
    let _guard = test_lock().lock().unwrap_or_else(|e| e.into_inner());
    shutdown();
    let dir = temp_dir("fatal");
    initialize("rime.logging.test", 0, Some(&dir));

    let pid = unsafe { libc::fork() };
    assert!(pid >= 0);
    if pid == 0 {
        common::logging::log_fatal("file.rs", 1, "fatal-message");
    }
    let mut status = 0;
    assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
    assert!(libc::WIFSIGNALED(status));

    let fatal = std::fs::read_to_string(&log_files(&dir, "FATAL")[0]).unwrap();
    assert!(fatal.contains("fatal-message"));
    for severity in ["INFO", "WARNING", "ERROR"] {
        let content = std::fs::read_to_string(&log_files(&dir, severity)[0]).unwrap();
        assert!(content.contains("fatal-message"), "{severity}");
    }
    shutdown();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn truncates_log_file_after_size_cap() {
    let _guard = test_lock().lock().unwrap_or_else(|e| e.into_inner());
    shutdown();
    let dir = temp_dir("size-cap");
    initialize("rime.logging.test", 0, Some(&dir));
    let chunk = "x".repeat(1024 * 1024);
    for index in 1..=6 {
        log_message(
            LogSeverity::Info,
            "file.rs",
            index,
            &format!("message-{index}-{chunk}"),
        );
    }
    let path = &log_files(&dir, "INFO")[0];
    let meta = std::fs::metadata(path).unwrap();
    assert!(
        meta.len() <= 4 * 1024 * 1024 + 4096,
        "日志文件未截断: {}",
        meta.len()
    );
    let content = std::fs::read_to_string(path).unwrap();
    assert!(!content.contains("message-1-"));
    assert!(content.contains("message-6-"));
    shutdown();
    let _ = std::fs::remove_dir_all(dir);
}
