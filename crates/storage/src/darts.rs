//! Darts-clone double-array 的只读 Rust 实现。
//!
//!
//! `exactMatchSearch` / `commonPrefixSearch` / `traverse`。
//!
//! 二进制布局与 相同：每个 unit 是 32 位整数，按宿主字节序存放；
//! Android 的 arm64/armv7/x86/x86_64 都是小端，host 测试也按小端解析。
//! 构建（`build`）尚未实现，见 TODO P3。

use std::fmt;

const HAS_LEAF_BIT: u32 = 1 << 8;
const OFFSET_BIT: u32 = 1 << 9;
const VALUE_MASK: u32 = (1 << 31) - 1;
const LABEL_MASK: u32 = (1 << 31) | 0xFF;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DartsError {
    Empty,
    Unaligned,
}

impl fmt::Display for DartsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "darts array is empty"),
            Self::Unaligned => write!(f, "darts array size is not a multiple of 4"),
        }
    }
}

impl std::error::Error for DartsError {}

/// 只读 double-array。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Darts {
    units: Vec<u32>,
}

impl Darts {
    /// 从 `DoubleArray::array()` 的原始字节镜像构造。
    pub fn from_bytes(data: &[u8]) -> Result<Self, DartsError> {
        if data.is_empty() {
            return Err(DartsError::Empty);
        }
        if !data.len().is_multiple_of(4) {
            return Err(DartsError::Unaligned);
        }
        let units = data
            .as_chunks::<4>()
            .0
            .iter()
            .map(|chunk| u32::from_le_bytes(*chunk))
            .collect();
        Ok(Self { units })
    }

    /// unit 数量。
    pub fn size(&self) -> usize {
        self.units.len()
    }

    /// 镜像字节数。
    pub fn total_size(&self) -> usize {
        self.units.len() * 4
    }

    #[inline]
    fn unit(&self, pos: usize) -> Option<u32> {
        self.units.get(pos).copied()
    }

    #[inline]
    fn has_leaf(unit: u32) -> bool {
        (unit & HAS_LEAF_BIT) != 0
    }

    #[inline]
    fn value(unit: u32) -> i32 {
        (unit & VALUE_MASK) as i32
    }

    #[inline]
    fn label(unit: u32) -> u32 {
        unit & LABEL_MASK
    }

    #[inline]
    fn offset(unit: u32) -> u32 {
        (unit >> 10) << ((unit & OFFSET_BIT) >> 6)
    }

    /// 精确匹配；返回叶子的 value，未命中返回 `None`。
    pub fn exact_match(&self, key: &[u8]) -> Option<i32> {
        let mut node_pos = 0usize;
        let mut unit = self.unit(node_pos)?;

        for &b in key {
            node_pos ^= (Self::offset(unit) ^ u32::from(b)) as usize;
            unit = self.unit(node_pos)?;
            if Self::label(unit) != u32::from(b) {
                return None;
            }
        }

        if !Self::has_leaf(unit) {
            return None;
        }
        node_pos ^= Self::offset(unit) as usize;
        let leaf = self.unit(node_pos)?;
        Some(Self::value(leaf))
    }

    /// 前缀搜索；返回 `(匹配长度, value)`，按长度递增。
    pub fn common_prefix_search(&self, key: &[u8]) -> Vec<(usize, i32)> {
        let mut results = Vec::new();
        let mut node_pos = 0usize;
        let Some(mut unit) = self.unit(node_pos) else {
            return results;
        };
        node_pos ^= Self::offset(unit) as usize;

        for (i, &b) in key.iter().enumerate() {
            node_pos ^= usize::from(b);
            let Some(next) = self.unit(node_pos) else {
                break;
            };
            unit = next;
            if Self::label(unit) != u32::from(b) {
                break;
            }
            node_pos ^= Self::offset(unit) as usize;
            if Self::has_leaf(unit)
                && let Some(leaf) = self.unit(node_pos)
            {
                results.push((i + 1, Self::value(leaf)));
            }
        }
        results
    }

    /// 从任意节点开始做前缀搜索。
    pub fn common_prefix_search_from(&self, key: &[u8], node_pos: usize) -> Vec<(usize, i32)> {
        let mut results = Vec::new();
        let mut id = node_pos;
        for (i, &b) in key.iter().enumerate() {
            let Some(unit) = self.unit(id) else {
                break;
            };
            id ^= (Self::offset(unit) ^ u32::from(b)) as usize;
            let Some(next) = self.unit(id) else {
                break;
            };
            if Self::label(next) != u32::from(b) {
                break;
            }
            if Self::has_leaf(next)
                && let Some(leaf) = self.unit(id ^ Self::offset(next) as usize)
            {
                results.push((i + 1, Self::value(leaf)));
            }
        }
        results
    }

    /// 从 `node_pos`/`key_pos` 继续遍历到 `length`（或到 key 末尾）。
    ///
    /// 返回值保持一致：
    /// - `-2`：无法继续（label 不匹配）
    /// - `-1`：走完 key 但没有叶子
    /// - 其他：叶子 value
    pub fn traverse_to(
        &self,
        key: &[u8],
        node_pos: &mut usize,
        key_pos: &mut usize,
        length: usize,
    ) -> i32 {
        let Some(mut unit) = self.unit(*node_pos) else {
            return -2;
        };
        let mut id = *node_pos;
        let end = if length == 0 {
            key.len()
        } else {
            length.min(key.len())
        };

        while *key_pos < end {
            let b = key[*key_pos];
            id ^= (Self::offset(unit) ^ u32::from(b)) as usize;
            let Some(next) = self.unit(id) else {
                return -2;
            };
            unit = next;
            if Self::label(unit) != u32::from(b) {
                return -2;
            }
            *node_pos = id;
            *key_pos += 1;
        }

        if !Self::has_leaf(unit) {
            return -1;
        }
        id ^= Self::offset(unit) as usize;
        match self.unit(id) {
            Some(leaf) => Self::value(leaf),
            None => -2,
        }
    }

    /// 从 `node_pos`/`key_pos` 遍历到输入末尾。
    pub fn traverse(&self, key: &[u8], node_pos: &mut usize, key_pos: &mut usize) -> i32 {
        self.traverse_to(key, node_pos, key_pos, key.len())
    }
}

/// 简易 double-array 构建器：生成与 Darts-clone 查询兼容的 32 位 unit 镜像。
///
/// 不追求与 builder 字节一致，只保证 `exact_match` /
/// `common_prefix_search` / `traverse` 语义一致；供 Prism::Build 使用。
pub struct DartsBuilder;

struct BuildNode {
    children: std::collections::BTreeMap<u8, usize>,
    value: Option<i32>,
    pos: usize,
    base: usize,
}

impl DartsBuilder {
    pub fn build(keys: &[(Vec<u8>, i32)]) -> Result<Vec<u8>, DartsError> {
        let mut sorted = keys.to_vec();
        sorted.sort_by(|a, b| a.0.cmp(&b.0));
        sorted.dedup_by(|a, b| a.0 == b.0);

        let mut nodes = vec![BuildNode {
            children: std::collections::BTreeMap::new(),
            value: None,
            pos: 0,
            base: 0,
        }];
        for (key, value) in &sorted {
            let mut current = 0usize;
            for &byte in key {
                let next = if let Some(&next) = nodes[current].children.get(&byte) {
                    next
                } else {
                    let next = nodes.len();
                    nodes.push(BuildNode {
                        children: std::collections::BTreeMap::new(),
                        value: None,
                        pos: 0,
                        base: 0,
                    });
                    nodes[current].children.insert(byte, next);
                    next
                };
                current = next;
            }
            if nodes[current].value.is_none() {
                nodes[current].value = Some(*value);
            }
        }

        let mut units: Vec<u32> = vec![0];
        let mut used: Vec<bool> = vec![true];
        let mut base_hint = 1usize;
        assign_node(&mut nodes, 0, 0, &mut units, &mut used, &mut base_hint)?;
        Ok(units.iter().flat_map(|unit| unit.to_le_bytes()).collect())
    }
}

fn assign_node(
    nodes: &mut Vec<BuildNode>,
    index: usize,
    label: u8,
    units: &mut Vec<u32>,
    used: &mut Vec<bool>,
    base_hint: &mut usize,
) -> Result<(), DartsError> {
    let has_leaf = nodes[index].value.is_some();
    let children: Vec<(u8, usize)> = nodes[index]
        .children
        .iter()
        .map(|(label, child)| (*label, *child))
        .collect();

    let node_pos = nodes[index].pos;
    let offset_encodable = |base: usize| {
        let offset = node_pos ^ base;
        offset < (1 << 21) || (offset < (1 << 29) && offset & 0xFF == 0)
    };
    let start = (*base_hint).max(1);
    let mut base = start;
    loop {
        let base_free = used.get(base).is_none_or(|used| !used);
        let children_free = children.iter().all(|(label, _)| {
            let position = base ^ usize::from(*label);
            used.get(position).is_none_or(|used| !used)
        });
        if base_free && children_free && offset_encodable(base) {
            break;
        }
        base += 1;
        if base > 1 << 28 {
            // Wrap to reuse holes below the hint.
            base = 1;
            while base < start {
                let base_free = used.get(base).is_none_or(|used| !used);
                let children_free = children.iter().all(|(label, _)| {
                    let position = base ^ usize::from(*label);
                    used.get(position).is_none_or(|used| !used)
                });
                if base_free && children_free && offset_encodable(base) {
                    break;
                }
                base += 1;
            }
            if base >= start {
                return Err(DartsError::Empty);
            }
            break;
        }
    }
    *base_hint = base + 1;

    nodes[index].base = base;
    let offset = node_pos ^ base;
    let encoded_offset = if offset < (1 << 21) {
        (offset as u32) << 10
    } else {
        ((offset as u32) << 2) | OFFSET_BIT
    };
    ensure_units(units, used, node_pos);
    units[node_pos] = encoded_offset | u32::from(has_leaf) << 8 | u32::from(label);
    ensure_units(units, used, base);
    used[base] = true;
    if has_leaf {
        units[base] = (nodes[index].value.unwrap_or(0) as u32 & VALUE_MASK) | (1 << 31);
    }

    for (label, child) in &children {
        let position = base ^ usize::from(*label);
        ensure_units(units, used, position);
        used[position] = true;
        nodes[*child].pos = position;
    }
    for (label, child) in children {
        assign_node(nodes, child, label, units, used, base_hint)?;
    }
    Ok(())
}

fn ensure_units(units: &mut Vec<u32>, used: &mut Vec<bool>, position: usize) {
    if units.len() <= position {
        units.resize(position + 1, 0);
        used.resize(position + 1, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 由 （0.32）生成：keys = a, ab, abc, b, ba, 中文
    // values = 1,2,3,4,5,6
    const FIXTURE: &[u8] = include_bytes!("../tests/data/darts.bin");

    fn darts() -> Darts {
        Darts::from_bytes(FIXTURE).expect("fixture should parse")
    }

    #[test]
    fn built_array_roundtrips() {
        let keys: Vec<(Vec<u8>, i32)> = vec![
            (b"a".to_vec(), 1),
            (b"ab".to_vec(), 2),
            (b"abc".to_vec(), 3),
            (b"b".to_vec(), 4),
            (b"ba".to_vec(), 5),
            ("中文".as_bytes().to_vec(), 6),
        ];
        let image = DartsBuilder::build(&keys).unwrap();
        let da = Darts::from_bytes(&image).unwrap();
        assert_eq!(da.exact_match(b"a"), Some(1));
        assert_eq!(da.exact_match(b"abc"), Some(3));
        assert_eq!(da.exact_match("中文".as_bytes()), Some(6));
        assert_eq!(da.exact_match(b"abcd"), None);
        assert_eq!(
            da.common_prefix_search(b"abc"),
            vec![(1, 1), (2, 2), (3, 3)]
        );
    }

    #[test]
    fn built_traverse_terminal_with_child() {
        let keys: Vec<(Vec<u8>, i32)> = vec![
            (b"good".to_vec(), 2),
            (b"goodbye".to_vec(), 3),
            (b"google".to_vec(), 4),
        ];
        let da = Darts::from_bytes(&DartsBuilder::build(&keys).unwrap()).unwrap();
        let mut np = 0;
        let mut kp = 0;
        assert_eq!(da.traverse(b"goo", &mut np, &mut kp), -1);
        let mut np2 = np;
        let mut kp2 = 0;
        assert_eq!(da.traverse(b"d", &mut np2, &mut kp2), 2);
        let mut np3 = np2;
        let mut kp3 = 0;
        let ret = da.traverse(b"b", &mut np3, &mut kp3);
        assert_eq!(ret, -1);
        let mut np4 = np3;
        let mut kp4 = 0;
        assert_eq!(da.traverse(b"ye", &mut np4, &mut kp4), 3);
    }

    #[test]
    fn exact_match() {
        let da = darts();
        assert_eq!(da.exact_match(b"a"), Some(1));
        assert_eq!(da.exact_match(b"ab"), Some(2));
        assert_eq!(da.exact_match(b"abc"), Some(3));
        assert_eq!(da.exact_match(b"b"), Some(4));
        assert_eq!(da.exact_match(b"ba"), Some(5));
        assert_eq!(da.exact_match("中文".as_bytes()), Some(6));
        assert_eq!(da.exact_match(b"abcd"), None);
        assert_eq!(da.exact_match(b"c"), None);
    }

    #[test]
    fn common_prefix_search() {
        let da = darts();
        assert_eq!(
            da.common_prefix_search(b"abc"),
            vec![(1, 1), (2, 2), (3, 3)]
        );
        assert_eq!(
            da.common_prefix_search(b"abcd"),
            vec![(1, 1), (2, 2), (3, 3)]
        );
        assert_eq!(da.common_prefix_search(b"ba"), vec![(1, 4), (2, 5)]);
        assert_eq!(da.common_prefix_search("中文".as_bytes()), vec![(6, 6)]);
        assert!(da.common_prefix_search(b"z").is_empty());
    }

    #[test]
    fn traverse_reports_status_like_cpp() {
        let da = darts();
        let mut node_pos = 0usize;
        let mut key_pos = 0usize;
        assert_eq!(da.traverse(b"ab", &mut node_pos, &mut key_pos), 2);
        assert_eq!(key_pos, 2);

        // 空 key：停在根节点，根没有叶子 → -1
        let mut node_pos = 0usize;
        let mut key_pos = 0usize;
        assert_eq!(da.traverse(b"", &mut node_pos, &mut key_pos), -1);

        // 走到 "abc" 后没有 'd' 转移 → -2
        let mut node_pos = 0usize;
        let mut key_pos = 0usize;
        assert_eq!(da.traverse(b"abcd", &mut node_pos, &mut key_pos), -2);

        let mut node_pos = 0usize;
        let mut key_pos = 0usize;
        assert_eq!(da.traverse(b"z", &mut node_pos, &mut key_pos), -2);
    }

    #[test]
    fn size_and_unaligned() {
        let da = darts();
        assert_eq!(da.total_size(), FIXTURE.len());
        assert_eq!(da.size(), FIXTURE.len() / 4);
        assert_eq!(Darts::from_bytes(&[]), Err(DartsError::Empty));
        assert_eq!(Darts::from_bytes(&[1, 2, 3]), Err(DartsError::Unaligned));
    }
}
