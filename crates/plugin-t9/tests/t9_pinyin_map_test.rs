//! 移植自 `librime-t9/test/t9_pinyin_map_test.cc`。

use plugin_t9::buffer::SyllableOption;
use plugin_t9::pinyin_map::{
    are_digit_codes_matching, candidates, first_syllable_options, greedy_split,
    letter_to_digit_public, pinyin_to_digit_code,
};

fn contains_pinyin(options: &[SyllableOption], pinyin: &str) -> bool {
    options.iter().any(|option| option.pinyin == pinyin)
}

fn pinyins_of(options: &[SyllableOption]) -> Vec<String> {
    options.iter().map(|option| option.pinyin.clone()).collect()
}

fn digit_lengths_of(options: &[SyllableOption]) -> Vec<i32> {
    options.iter().map(|option| option.digit_length).collect()
}

#[test]
fn first_syllable_options_54_returns_ji_and_li() {
    let options = first_syllable_options("54", 12);
    assert!(contains_pinyin(&options, "ji"));
    assert!(contains_pinyin(&options, "li"));
}

#[test]
fn first_syllable_options_5_returns_j_k_l() {
    let options = first_syllable_options("5", 12);
    assert!(contains_pinyin(&options, "j"));
    assert!(contains_pinyin(&options, "k"));
    assert!(contains_pinyin(&options, "l"));
}

#[test]
fn first_syllable_options_482_returns_hua_and_gua() {
    let options = first_syllable_options("482", 12);
    assert!(contains_pinyin(&options, "hua"));
    assert!(contains_pinyin(&options, "gua"));
}

#[test]
fn first_syllable_options_empty_returns_empty() {
    assert!(first_syllable_options("", 12).is_empty());
}

#[test]
fn greedy_split_54482_returns_ji_and_gua() {
    let split = greedy_split("54482");
    assert_eq!(pinyins_of(&split), vec!["ji", "gua"]);
    assert_eq!(digit_lengths_of(&split), vec![2, 3]);
}

#[test]
fn greedy_split_54_returns_ji() {
    let split = greedy_split("54");
    assert_eq!(pinyins_of(&split), vec!["ji"]);
    assert_eq!(digit_lengths_of(&split), vec![2]);
}

#[test]
fn greedy_split_empty_returns_empty() {
    assert!(greedy_split("").is_empty());
}

#[test]
fn greedy_split_54143_returns_ji_only() {
    assert_eq!(pinyins_of(&greedy_split("54143")), vec!["ji"]);
}

#[test]
fn greedy_split_24264_returns_at_least_one_syllable() {
    assert!(!greedy_split("24264").is_empty());
}

#[test]
fn pinyin_to_digit_code_ji_returns_54() {
    assert_eq!(pinyin_to_digit_code("ji").as_deref(), Some("54"));
}

#[test]
fn pinyin_to_digit_code_gua_returns_482() {
    assert_eq!(pinyin_to_digit_code("gua").as_deref(), Some("482"));
}

#[test]
fn pinyin_to_digit_code_invalid_returns_nullopt() {
    assert!(pinyin_to_digit_code("@#$").is_none());
}

#[test]
fn pinyin_to_digit_code_cache_hit() {
    let first = pinyin_to_digit_code("zhang");
    let second = pinyin_to_digit_code("zhang");
    assert_eq!(first.as_deref(), Some("94264"));
    assert_eq!(first, second);
}

#[test]
fn pinyin_to_digit_code_uppercase_normalized() {
    assert_eq!(pinyin_to_digit_code("JI").as_deref(), Some("54"));
}

#[test]
fn are_digit_codes_matching_he_ge_returns_true() {
    assert!(are_digit_codes_matching("he", "ge"));
}

#[test]
fn are_digit_codes_matching_he_hu_returns_false() {
    assert!(!are_digit_codes_matching("he", "hu"));
}

#[test]
fn are_digit_codes_matching_g_ge_returns_true_prefix() {
    assert!(are_digit_codes_matching("g", "ge"));
}

#[test]
fn are_digit_codes_matching_invalid_returns_false() {
    assert!(!are_digit_codes_matching("@", "a"));
}

#[test]
fn letter_to_digit_j_returns_5() {
    assert_eq!(letter_to_digit_public('j'), '5');
}

#[test]
fn letter_to_digit_a_returns_2() {
    assert_eq!(letter_to_digit_public('a'), '2');
}

#[test]
fn letter_to_digit_z_returns_9() {
    assert_eq!(letter_to_digit_public('z'), '9');
}

#[test]
fn letter_to_digit_uppercase_normalized() {
    assert_eq!(letter_to_digit_public('J'), '5');
}

#[test]
fn letter_to_digit_invalid_returns_0() {
    assert_eq!(letter_to_digit_public('@'), '\0');
}

#[test]
fn candidates_54_returns_pinyin_strings() {
    let values = candidates("54", 12);
    assert!(!values.is_empty());
    assert!(values.iter().any(|value| value == "ji"));
    assert!(values.iter().any(|value| value == "li"));
}
