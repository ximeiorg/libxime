//! 只读 mmap 文件封装，对应 `src/rime/dict/mapped_file.cc` 的读取部分。

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use memmap2::{Mmap, MmapOptions};

/// 只读内存映射文件。
pub struct MappedFile {
    mmap: Mmap,
    path: PathBuf,
}

impl MappedFile {
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        // SAFETY: 文件在 mmap 生命周期内保持打开由 `Mmap` 自身保证；这里只读映射，
        // 并且不假设文件内容在映射期间被其他进程修改（与 librime 的用法一致）。
        let mmap = unsafe { MmapOptions::new().map(&file)? };
        Ok(Self { mmap, path })
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.mmap
    }

    pub fn len(&self) -> usize {
        self.mmap.len()
    }

    pub fn is_empty(&self) -> bool {
        self.mmap.is_empty()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn opens_and_exposes_bytes() {
        let mut path = std::env::temp_dir();
        path.push("xime_mapped_file_test.bin");
        let mut f = File::create(&path).unwrap();
        f.write_all(b"hello").unwrap();
        drop(f);

        let mapped = MappedFile::open(&path).unwrap();
        assert_eq!(mapped.as_slice(), b"hello");
        assert_eq!(mapped.len(), 5);
        assert!(!mapped.is_empty());

        let _ = std::fs::remove_file(path);
    }
}

/// 可增长、按指定对齐分配字节的缓冲区，模拟 `MappedFile::Allocate*` 的
/// 对齐语义（不落盘）。
#[derive(Debug, Default)]
pub struct ByteAllocator {
    data: Vec<u8>,
}

impl ByteAllocator {
    pub fn new(capacity: usize) -> Self {
        Self {
            data: vec![0u8; capacity],
        }
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn allocate<T>(&mut self) -> Option<usize> {
        self.allocate_aligned_bytes(std::mem::size_of::<T>(), std::mem::align_of::<T>())
    }

    /// 返回分配起点；`alignment` 必须是 2 的幂。
    pub fn allocate_aligned_bytes(&mut self, num_bytes: usize, alignment: usize) -> Option<usize> {
        if alignment == 0 || !alignment.is_power_of_two() {
            return None;
        }
        let offset = (self.data.len() + alignment - 1) & !(alignment - 1);
        let new_len = offset.checked_add(num_bytes)?;
        if new_len > self.data.len() {
            self.data.resize(new_len, 0);
        }
        Some(offset)
    }
}
