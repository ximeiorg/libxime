//! 部署产物路径解析。

use std::path::{Path, PathBuf};

/// 部署产物路径：`build/` 子目录优先（rime 的布局），退回数据目录本身。
///
/// 两边都有时取较新的那份，避免读到旧产物。
pub fn artifact_path(dir: &Path, file: &str) -> PathBuf {
    let plain = dir.join(file);
    let built = dir.join("build").join(file);
    let modified = |path: &Path| {
        std::fs::metadata(path)
            .and_then(|meta| meta.modified())
            .ok()
    };
    match (modified(&plain), modified(&built)) {
        (Some(plain_time), Some(built_time)) => {
            if built_time > plain_time {
                built
            } else {
                plain
            }
        }
        (None, Some(_)) => built,
        _ => plain,
    }
}
