//! T9 filter 纯函数，对应 `librime-t9/src/t9_filter.cc` 的提权排序。
#![allow(clippy::needless_range_loop)]

/// 首音节单字提权排序。
///
/// 只提升插入点之后的单字；`max_lift == 0` 表示不限制。
pub fn build_single_char_promotion_order(
    is_first_syllable_single: &[bool],
    promote_after: usize,
    max_lift: usize,
) -> Vec<usize> {
    let n = is_first_syllable_single.len();
    let identity: Vec<usize> = (0..n).collect();
    if n == 0 {
        return identity;
    }
    let mut promote = Vec::new();
    for index in promote_after.min(n)..n {
        if !is_first_syllable_single[index] {
            continue;
        }
        if max_lift > 0 && promote.len() >= max_lift {
            break;
        }
        promote.push(index);
    }
    if promote.is_empty() {
        return identity;
    }
    let mut lifted = vec![false; n];
    for &index in &promote {
        lifted[index] = true;
    }
    let mut order = Vec::with_capacity(n);
    let mut next_lifted = 0usize;
    for index in 0..n {
        if index == promote_after {
            while next_lifted < promote.len() {
                order.push(promote[next_lifted]);
                next_lifted += 1;
            }
        }
        if !lifted[index] {
            order.push(index);
        }
    }
    order
}
