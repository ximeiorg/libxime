//! 移植自 `librime/test/deployment_tasks_test.cc`。

use std::path::PathBuf;

use config::Config;
use levers::Deployer;

fn root(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("xime-deployment-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn installation_update() {
    let root = root("update");
    let mut deployer = Deployer::new(&root);
    deployer.distribution_code_name = "xime-test".into();
    deployer.distribution_name = "xime-test".into();
    deployer.distribution_version = "1.0.0".into();
    assert!(deployer.run_task("installation_update"));

    let path = root.join("installation.yaml");
    let config = Config::load_from_file(&path).unwrap();
    assert_eq!(
        config.get_string("distribution_code_name").as_deref(),
        Some("xime-test")
    );
    assert_eq!(
        config.get_string("distribution_name").as_deref(),
        Some("xime-test")
    );
    assert_eq!(
        config.get_string("distribution_version").as_deref(),
        Some("1.0.0")
    );
    for key in [
        "backup_config_files",
        "install_time",
        "installation_id",
        "rime_version",
        "sync_dir",
    ] {
        assert!(config.has_key(key), "{key}");
    }
    let sync_dir = config.get_string("sync_dir").unwrap();
    assert_eq!(sync_dir, "sync");
    assert!(!config.has_key("update_time"));

    deployer.distribution_version = "2.0.0".into();
    assert!(deployer.run_task("installation_update"));
    let config = Config::load_from_file(&path).unwrap();
    assert_eq!(
        config.get_string("distribution_version").as_deref(),
        Some("2.0.0")
    );
    assert!(config.has_key("update_time"));
    assert_eq!(
        config.get_string("sync_dir").as_deref(),
        Some(sync_dir.as_str())
    );
    let update_time = config.get_string("update_time").unwrap();

    assert!(deployer.run_task("installation_update"));
    let config = Config::load_from_file(&path).unwrap();
    assert_eq!(
        config.get_string("update_time").as_deref(),
        Some(update_time.as_str())
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn installation_update_recover() {
    let root = root("recover");
    std::fs::write(root.join("installation.yaml"), "abc").unwrap();
    let mut deployer = Deployer::new(&root);
    deployer.distribution_code_name = "xime-test".into();
    deployer.distribution_name = "xime-test".into();
    deployer.distribution_version = "2.0.0".into();
    assert!(deployer.run_task("installation_update"));
    let config = Config::load_from_file(root.join("installation.yaml")).unwrap();
    assert_eq!(
        config.get_string("distribution_version").as_deref(),
        Some("2.0.0")
    );
    assert!(!config.has_key("update_time"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn custom_settings_bool() {
    let mut settings =
        levers::CustomSettings::new("flavored_api_test", "rime_test").expect("settings");
    assert!(settings.customize_bool("test_key", true));
    assert_eq!(settings.get_bool("test_key"), Some(true));
    settings.destroy();
}

#[test]
fn workspace_backup_and_cleanup_tasks() {
    let root = root("tasks");
    std::fs::write(root.join("default.yaml"), "config_version: 1\n").unwrap();
    std::fs::create_dir_all(root.join("trash")).unwrap();
    std::fs::write(root.join("trash/old"), "x").unwrap();
    let deployer = Deployer::new(&root);
    assert!(deployer.run_task("workspace_update"));
    assert!(root.join("build").is_dir());
    assert!(root.join("sync").is_dir());
    assert!(deployer.run_task("backup_config_files"));
    assert!(root.join("backup_config/default.yaml").is_file());
    assert!(deployer.run_task("cleanup_trash"));
    assert!(!root.join("trash").exists());
    assert!(deployer.run_task("schema_update"));
    assert!(!deployer.run_task("unknown-task"));
    let _ = std::fs::remove_dir_all(root);
}
