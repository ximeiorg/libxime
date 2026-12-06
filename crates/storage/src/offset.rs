//! 自相对偏移（`OffsetPtr`）与内联结构的读取工具。
//!
//! C++ 侧：
//! ```cpp
//! template <class T, class Offset = int32_t>
//! class OffsetPtr {
//!   T* get() const { return reinterpret_cast<T*>((char*)&offset_ + offset_); }
//! };
//! ```
//! 即偏移是相对**字段自身地址**的，不是相对文件头。

pub(crate) fn read_u32(data: &[u8], offset: usize) -> Option<u32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub(crate) fn read_i32(data: &[u8], offset: usize) -> Option<i32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

pub(crate) fn read_f32(data: &[u8], offset: usize) -> Option<f32> {
    let bytes = data.get(offset..offset + 4)?;
    Some(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// 解析一个 `OffsetPtr` 字段：返回绝对偏移；0 表示空。
pub(crate) fn resolve_offset(data: &[u8], field_offset: usize) -> Option<usize> {
    let relative = read_i32(data, field_offset)?;
    if relative == 0 {
        return None;
    }
    let absolute = (field_offset as i64).checked_add(i64::from(relative))?;
    if absolute < 0 || absolute as usize > data.len() {
        return None;
    }
    Some(absolute as usize)
}

/// 读取 NUL 结尾的字符串。
pub(crate) fn read_cstr(data: &[u8], offset: usize) -> Option<String> {
    let tail = data.get(offset..)?;
    let end = tail.iter().position(|&b| b == 0)?;
    std::str::from_utf8(&tail[..end]).ok().map(str::to_owned)
}

/// 读取固定长度、NUL 填充的字符串。
pub(crate) fn read_fixed_str(data: &[u8], offset: usize, len: usize) -> Option<String> {
    let bytes = data.get(offset..offset + len)?;
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(len);
    std::str::from_utf8(&bytes[..end]).ok().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_self_relative_offset() {
        // 字段在 4，值 12 → 指向 16
        let mut data = vec![0u8; 32];
        data[4..8].copy_from_slice(&12i32.to_le_bytes());
        assert_eq!(resolve_offset(&data, 4), Some(16));

        // 0 表示空
        data[4..8].copy_from_slice(&0i32.to_le_bytes());
        assert_eq!(resolve_offset(&data, 4), None);

        // 越界
        data[4..8].copy_from_slice(&1000i32.to_le_bytes());
        assert_eq!(resolve_offset(&data, 4), None);
    }

    #[test]
    fn reads_cstr() {
        let data = b"hello\0world\0";
        assert_eq!(read_cstr(data, 0).as_deref(), Some("hello"));
        assert_eq!(read_cstr(data, 6).as_deref(), Some("world"));
        assert_eq!(read_cstr(data, 12), None);
    }
}
