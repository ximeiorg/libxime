//! 移植自上游同名测试（用临时目录代替 cwd）。

use std::fs;
use std::path::PathBuf;

use engine::resource::{FallbackResourceResolver, ResourceResolver, ResourceType};

fn minerals() -> ResourceType {
    ResourceType::new("minerals", "not_", ".minerals")
}

fn temp_root(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("xime-resource-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn resolve_path() {
    let root = temp_root("resolve");
    let mut resolver = ResourceResolver::new(minerals());
    resolver.set_root_path(&root);
    let actual = resolver.resolve_path("enough");
    assert!(actual.is_absolute());
    assert_eq!(actual, root.join("not_enough.minerals"));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn fallback_root_path() {
    let root = temp_root("fallback-base");
    let fallback = temp_root("fallback-dir");
    let mut resolver = FallbackResourceResolver::new(minerals());
    resolver.set_root_path(&root);
    resolver.set_fallback_root_path(&fallback);

    // 默认路径不存在，fallback 存在 -> fallback
    let fallback_file = fallback.join("not_present.minerals");
    fs::write(&fallback_file, []).unwrap();
    assert_eq!(resolver.resolve_path("present"), fallback_file);

    // 默认路径存在 -> 默认优先
    let default_file = root.join("not_falling_back.minerals");
    fs::write(&default_file, []).unwrap();
    assert_eq!(resolver.resolve_path("falling_back"), default_file);

    // 两边都不存在 -> 返回默认路径
    assert_eq!(resolver.resolve_path("any"), root.join("not_any.minerals"));

    let _ = fs::remove_dir_all(root);
    let _ = fs::remove_dir_all(fallback);
}
