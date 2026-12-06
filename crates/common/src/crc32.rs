//! CRC-32，语义对齐 `boost::crc_32_type` 的 `crc_(initial_remainder)` 用法。
//!
//! librime 的 `ChecksumComputer` 构造方式是：
//!
//! ```cpp
//! boost::crc_32_type crc_;
//! ChecksumComputer(uint32_t initial_remainder = 0) : crc_(initial_remainder) {}
//! ```
//!
//! 注意：这里的 `initial_remainder` 是**直接写入余数寄存器**，不是标准的
//! `0xFFFFFFFF` 初始值；因此 `ChecksumComputer(0)` 与标准 zlib CRC-32 不同。
//! 用 Boost 1.89 实测：
//!
//! - `crc_32_type(0)` + `"abc"` → `0x359a672f`
//! - `crc_32_type()`（默认 `0xFFFFFFFF`）+ `"abc"` → `0x352441c2`
//!
//! 本实现按前者的语义复刻，避免词典/配置 checksum 与 C++ 版不一致。

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::OnceLock;

const POLY_REFLECTED: u32 = 0xEDB8_8320;
const FINAL_XOR: u32 = 0xFFFF_FFFF;

fn table() -> &'static [u32; 256] {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let mut crc = i as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ POLY_REFLECTED
                } else {
                    crc >> 1
                };
            }
            *slot = crc;
        }
        table
    })
}

/// 增量 CRC-32 计算器。
///
/// `new(0)` 复刻 `ChecksumComputer()` 的默认语义；`new(0xFFFF_FFFF)` 则是
/// 标准的 CRC-32/ISO-HDLC（zlib）。
#[derive(Clone, Debug)]
pub struct Crc32 {
    remainder: u32,
}

impl Default for Crc32 {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Crc32 {
    pub fn new(initial_remainder: u32) -> Self {
        Self {
            remainder: initial_remainder,
        }
    }

    /// 重置到指定余数。
    pub fn reset(&mut self, initial_remainder: u32) {
        self.remainder = initial_remainder;
    }

    pub fn process_byte(&mut self, byte: u8) {
        let idx = ((self.remainder ^ u32::from(byte)) & 0xFF) as usize;
        self.remainder = table()[idx] ^ (self.remainder >> 8);
    }

    pub fn process_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.process_byte(b);
        }
    }

    /// 返回最终 checksum（`remainder ^ 0xFFFFFFFF`）。
    pub fn checksum(&self) -> u32 {
        self.remainder ^ FINAL_XOR
    }

    /// 读取文件并更新 CRC；读取失败时返回 `io::Error`。
    pub fn process_file(&mut self, path: &Path) -> io::Result<()> {
        let mut file = File::open(path)?;
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            self.process_bytes(&buf[..n]);
        }
        Ok(())
    }
}

/// 便捷函数：按 `ChecksumComputer()` 的默认语义计算一段字节。
pub fn checksum(bytes: &[u8]) -> u32 {
    let mut c = Crc32::new(0);
    c.process_bytes(bytes);
    c.checksum()
}

/// 便捷函数：按 `ChecksumComputer()` 的默认语义计算文件。
pub fn checksum_file(path: &Path) -> io::Result<u32> {
    let mut c = Crc32::new(0);
    c.process_file(path)?;
    Ok(c.checksum())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boost_init_zero_abc() {
        // Boost 1.89: boost::crc_32_type c(0); process_bytes("abc", 3);
        assert_eq!(checksum(b"abc"), 0x359a_672f);
    }

    #[test]
    fn standard_zlib_style() {
        let mut c = Crc32::new(0xFFFF_FFFF);
        c.process_bytes(b"abc");
        assert_eq!(c.checksum(), 0x3524_41c2);
    }

    #[test]
    fn empty_input() {
        assert_eq!(checksum(b""), 0xFFFF_FFFF);
    }

    #[test]
    fn incremental_matches_one_shot() {
        let mut a = Crc32::new(0);
        a.process_bytes(b"hello ");
        a.process_bytes(b"world");
        assert_eq!(a.checksum(), checksum(b"hello world"));
    }
}
