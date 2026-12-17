//! 跨平台测试辅助：目录链接在 Unix 用 symlink，其他平台递归复制。

use std::io;
use std::path::Path;

#[cfg(unix)]
pub fn link_dir(source: &Path, target: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(source, target)
}

#[cfg(not(unix))]
pub fn link_dir(source: &Path, target: &Path) -> io::Result<()> {
    fn copy_dir(source: &Path, target: &Path) -> io::Result<()> {
        std::fs::create_dir_all(target)?;
        for entry in std::fs::read_dir(source)? {
            let entry = entry?;
            let destination = target.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                copy_dir(&entry.path(), &destination)?;
            } else {
                std::fs::copy(entry.path(), destination)?;
            }
        }
        Ok(())
    }
    copy_dir(source, target)
}
