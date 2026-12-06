//! 移植自 `librime-t9/test/t9_filter_promote_test.cc`。

use plugin_t9::filter::build_single_char_promotion_order;

fn marks(text: &str) -> Vec<bool> {
    text.chars().map(|ch| ch == 'S').collect()
}

#[test]
fn lift_trailing_singles_after_insertion_point() {
    let order = build_single_char_promotion_order(&marks(".........SSS"), 5, 0);
    assert_eq!(order, vec![0, 1, 2, 3, 4, 9, 10, 11, 5, 6, 7, 8]);
}

#[test]
fn multiple_singles_keep_relative_order() {
    let order = build_single_char_promotion_order(&marks("......S.S.S"), 3, 0);
    assert_eq!(order, vec![0, 1, 2, 6, 8, 10, 3, 4, 5, 7, 9]);
}

#[test]
fn no_singles_keeps_identity() {
    let order = build_single_char_promotion_order(&marks(".........."), 5, 0);
    assert_eq!(order, (0..10).collect::<Vec<_>>());
}

#[test]
fn empty_input_returns_empty() {
    assert!(build_single_char_promotion_order(&[], 5, 0).is_empty());
}

#[test]
fn insertion_point_beyond_list_is_identity() {
    let order = build_single_char_promotion_order(&marks("....S"), 7, 0);
    assert_eq!(order, (0..5).collect::<Vec<_>>());
}

#[test]
fn singles_before_insertion_point_keep_place() {
    let order = build_single_char_promotion_order(&marks("S....S"), 5, 0);
    assert_eq!(order, (0..6).collect::<Vec<_>>());
}

#[test]
fn leading_single_stays_while_trailing_lifted() {
    let order = build_single_char_promotion_order(&marks("S.....SS"), 3, 0);
    assert_eq!(order, vec![0, 1, 2, 6, 7, 3, 4, 5]);
}

#[test]
fn zero_insertion_point_lifts_all_singles_to_front() {
    let order = build_single_char_promotion_order(&marks(".....SS"), 0, 0);
    assert_eq!(order, vec![5, 6, 0, 1, 2, 3, 4]);
}

#[test]
fn zero_insertion_point_with_interleaved_singles() {
    let order = build_single_char_promotion_order(&marks(".S.S."), 0, 0);
    assert_eq!(order, vec![1, 3, 0, 2, 4]);
}

#[test]
fn max_lift_caps_lifted_singles() {
    let order = build_single_char_promotion_order(&marks(".........SSS"), 5, 2);
    assert_eq!(order, vec![0, 1, 2, 3, 4, 9, 10, 5, 6, 7, 8, 11]);
}

#[test]
fn max_lift_zero_means_unlimited() {
    let capped = build_single_char_promotion_order(&marks(".........SSS"), 5, 0);
    let unlimited = build_single_char_promotion_order(&marks(".........SSS"), 5, 0);
    assert_eq!(capped, unlimited);
    assert_eq!(capped, vec![0, 1, 2, 3, 4, 9, 10, 11, 5, 6, 7, 8]);
}

#[test]
fn max_lift_beyond_single_count_lifts_all() {
    let order = build_single_char_promotion_order(&marks(".........SSS"), 5, 10);
    assert_eq!(order, vec![0, 1, 2, 3, 4, 9, 10, 11, 5, 6, 7, 8]);
}

#[test]
fn max_lift_with_zero_insertion_point() {
    let order = build_single_char_promotion_order(&marks(".....SSS"), 0, 1);
    assert_eq!(order, vec![5, 0, 1, 2, 3, 4, 6, 7]);
}
