//! 版本字符串比较，对应 librime `algo/utilities.cc` 的
//! `CompareVersionString`。
//!
//! 行为与 C++ 保持一致（包括对非数字字符按 `c - '0'` 处理的历史行为）。

/// 按 librime 的规则比较两个版本字符串。
///
/// 返回 `-1` / `0` / `1`。
pub fn compare_version_string(x: &str, y: &str) -> i32 {
    let xb = x.as_bytes();
    let yb = y.as_bytes();
    let (mut i, mut j) = (0usize, 0usize);
    let (m, n) = (xb.len(), yb.len());

    while i < m || j < n {
        let mut v1: i32 = 0;
        let mut v2: i32 = 0;

        while i < m && xb[i] != b'.' {
            v1 = v1 * 10 + i32::from(xb[i] - b'0');
            i += 1;
        }
        i += 1;

        while j < n && yb[j] != b'.' {
            v2 = v2 * 10 + i32::from(yb[j] - b'0');
            j += 1;
        }
        j += 1;

        if v1 > v2 {
            return 1;
        }
        if v1 < v2 {
            return -1;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_numeric_segments() {
        assert_eq!(compare_version_string("1.2.3", "1.2.3"), 0);
        assert_eq!(compare_version_string("1.2.3", "1.10.0"), -1);
        assert_eq!(compare_version_string("2.0", "1.99"), 1);
        assert_eq!(compare_version_string("1.2", "1.2.0"), 0);
        assert_eq!(compare_version_string("1", "1.0"), 0);
    }
}
