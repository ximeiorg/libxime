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

fn option(pinyin: &str, digit_length: i32) -> SyllableOption {
    SyllableOption::new(pinyin, digit_length)
}

#[test]
fn first_syllable_options_covers_all_413_syllables() {
    let missing = [
        ("chua", "2482"),
        ("den", "336"),
        ("dia", "342"),
        ("fiao", "3426"),
        ("kei", "534"),
        ("lo", "56"),
        ("nun", "686"),
        ("rua", "782"),
        ("tei", "834"),
    ];
    for (pinyin, digits) in missing {
        let options = first_syllable_options(digits, 100);
        assert!(
            options
                .iter()
                .any(|option| option.pinyin == pinyin
                    && option.digit_length == digits.len() as i32),
            "缺少音节 {pinyin} ({digits})，得到 {:?}",
            pinyins_of(&options)
        );
    }
}

#[test]
fn first_syllable_options_matches_reference_order_and_lengths() {
    assert_eq!(
        first_syllable_options("54", 12),
        vec![
            option("ji", 2),
            option("li", 2),
            option("j", 1),
            option("k", 1),
            option("l", 1),
        ]
    );
    assert_eq!(
        first_syllable_options("482", 12),
        vec![
            option("gua", 3),
            option("hua", 3),
            option("gu", 2),
            option("hu", 2),
            option("g", 1),
            option("h", 1),
            option("i", 1),
        ]
    );
    assert_eq!(
        first_syllable_options("2", 12),
        vec![option("a", 1), option("b", 1), option("c", 1)]
    );
}

#[test]
fn first_syllable_options_max_results_boundaries() {
    assert_eq!(first_syllable_options("54", 0), vec![option("ji", 2)]);
    assert!(first_syllable_options("5", 0).is_empty());
    assert!(first_syllable_options("2", 0) == vec![option("a", 1)]);
    assert_eq!(first_syllable_options("54", 1), vec![option("ji", 2)]);
    assert_eq!(
        first_syllable_options("54", 2),
        vec![option("ji", 2), option("li", 2)]
    );
}

#[test]
fn pinyin_to_digit_code_normalizes_tones_and_ignores_punctuation() {
    assert_eq!(pinyin_to_digit_code("lì").as_deref(), Some("54"));
    assert_eq!(pinyin_to_digit_code("LÌ").as_deref(), Some("54"));
    assert_eq!(pinyin_to_digit_code("j@i").as_deref(), Some("54"));
    assert_eq!(pinyin_to_digit_code("zh'ang").as_deref(), Some("94264"));
    assert_eq!(pinyin_to_digit_code("ü").as_deref(), Some("8"));
    assert_eq!(pinyin_to_digit_code("ń").as_deref(), Some("6"));
    assert_eq!(pinyin_to_digit_code("ḿ").as_deref(), Some("6"));
    assert_eq!(pinyin_to_digit_code("Ü").as_deref(), Some("8"));
    assert_eq!(pinyin_to_digit_code("jì huà"), None);
    assert_eq!(pinyin_to_digit_code(""), None);
    assert_eq!(pinyin_to_digit_code("@#$"), None);
    assert_eq!(pinyin_to_digit_code("İ"), None);
}
