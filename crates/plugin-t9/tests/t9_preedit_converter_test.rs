//! 移植自 `librime-t9/test/t9_preedit_converter_test.cc`。

use plugin_t9::preedit::{convert_candidate_preedit, convert_preedit, normalize_pinyin_comment};

#[test]
fn regular_multi_syllable() {
    assert_eq!(convert_preedit("54482", "ji gua"), "jigua");
}

#[test]
fn regular_three_syllable() {
    assert_eq!(convert_preedit("5482", "ji hua"), "jihua");
}

#[test]
fn separator_in_preedit() {
    assert_eq!(convert_preedit("ji'5", "ji kan"), "ji k");
}

#[test]
fn multi_digit_after_separator() {
    assert_eq!(convert_preedit("ji'43", "ji kan"), "ji kan");
}

#[test]
fn space_separator_in_preedit() {
    assert_eq!(convert_preedit("ji 5", "ji kan"), "ji k");
}

#[test]
fn last_single_digit_jianpin() {
    assert_eq!(convert_preedit("5", "le"), "l");
}

#[test]
fn last_single_digit_zh_ch_sh() {
    assert_eq!(convert_preedit("9", "zhong"), "zh");
    assert_eq!(convert_preedit("2", "cheng"), "ch");
    assert_eq!(convert_preedit("7", "shen"), "sh");
}

#[test]
fn last_single_digit_after_separator() {
    assert_eq!(convert_preedit("ji'4", "ji guo"), "ji g");
}

#[test]
fn single_segment_multiple_pinyins() {
    assert_eq!(convert_preedit("564", "le ming"), "leming");
}

#[test]
fn chinese_mixed_preedit() {
    assert_eq!(convert_preedit("公民7", "gong min"), "公民g");
}

#[test]
fn chinese_at_end() {
    assert_eq!(convert_preedit("7公民", "shen"), "shen公民");
}

#[test]
fn empty_preedit() {
    assert_eq!(convert_preedit("", "ji gua"), "");
}

#[test]
fn empty_comment() {
    assert_eq!(convert_preedit("54482", ""), "54482");
}

#[test]
fn english_no_comment_uses_candidate_text() {
    assert_eq!(convert_candidate_preedit("8378", "", "test"), "test");
    assert_eq!(convert_candidate_preedit("8378", "", "vest"), "vest");
}

#[test]
fn english_unity_suffix_comment_uses_candidate_text() {
    assert_eq!(convert_candidate_preedit("8378", "~s", "tests"), "tests");
    assert_eq!(convert_candidate_preedit("8378", "~ed", "tested"), "tested");
}

#[test]
fn chinese_pinyin_comment_still_converts() {
    assert_eq!(
        convert_candidate_preedit("54482", "ji gua", "计划"),
        "jigua"
    );
    assert_eq!(convert_candidate_preedit("5", "le", "了"), "l");
}

#[test]
fn no_digits() {
    assert_eq!(convert_preedit("jigua", "ji gua"), "jigua");
}

#[test]
fn comment_whitespace_only() {
    assert_eq!(convert_preedit("54482", "   "), "54482");
}

#[test]
fn uppercase_comment() {
    assert_eq!(convert_preedit("54482", "JI GUA"), "jigua");
}

#[test]
fn mixed_case_comment() {
    assert_eq!(convert_preedit("54482", "Ji Gua"), "jigua");
}

#[test]
fn toned_comment_regular() {
    assert_eq!(convert_preedit("54482", "jī huà"), "jihua");
}

#[test]
fn toned_comment_three_syllable() {
    assert_eq!(convert_preedit("5482", "jī huà"), "jihua");
}

#[test]
fn toned_comment_all_tones() {
    assert_eq!(convert_preedit("54482", "ī í ǐ ì"), "iiii");
    assert_eq!(convert_preedit("54482", "ā á ǎ à"), "aaaa");
    assert_eq!(convert_preedit("54482", "ē é ě è"), "eeee");
    assert_eq!(convert_preedit("54482", "ō ó ǒ ò"), "oooo");
    assert_eq!(convert_preedit("54482", "ū ú ǔ ù"), "uuuu");
    assert_eq!(convert_preedit("54482", "ǖ ǘ ǚ ǜ"), "vvvv");
    assert_eq!(convert_preedit("54482", "ü"), "v");
}

#[test]
fn toned_comment_n_and_m() {
    assert_eq!(convert_preedit("54482", "ń ň ǹ"), "nnn");
    assert_eq!(convert_preedit("54482", "ḿ"), "m");
}

#[test]
fn toned_comment_weird_delimiter() {
    assert_eq!(convert_preedit("54482", "〔jī〕〔huà〕"), "jihua");
}

#[test]
fn toned_comment_single_digit_jianpin() {
    assert_eq!(convert_preedit("5", "jī"), "j");
}

#[test]
fn toned_comment_single_segment_multi() {
    assert_eq!(convert_preedit("54482", "jī huà"), "jihua");
}

#[test]
fn toned_comment_mixed_case() {
    assert_eq!(convert_preedit("54482", "JĪ HUÀ"), "jihua");
}

#[test]
fn toned_comment_preserve_existing() {
    assert_eq!(convert_preedit("54482", "ji gua"), "jigua");
    assert_eq!(convert_preedit("54482", "ji hua"), "jihua");
    assert_eq!(convert_preedit("5", "le"), "l");
    assert_eq!(convert_preedit("9", "zhong"), "zh");
}

#[test]
fn normalize_toned_and_toneless_equivalent() {
    assert_eq!(
        normalize_pinyin_comment("jì huà"),
        normalize_pinyin_comment("ji hua")
    );
    assert_eq!(
        normalize_pinyin_comment("jī"),
        normalize_pinyin_comment("ji")
    );
    assert_eq!(
        normalize_pinyin_comment("huà"),
        normalize_pinyin_comment("hua")
    );
}

#[test]
fn normalize_basic() {
    assert_eq!(normalize_pinyin_comment("jì huà"), "ji hua");
    assert_eq!(normalize_pinyin_comment("ji hua"), "ji hua");
    assert_eq!(normalize_pinyin_comment("jī guā"), "ji gua");
}

#[test]
fn normalize_neutral_tone_preserved() {
    assert_eq!(normalize_pinyin_comment("bò ji"), "bo ji");
    assert_eq!(normalize_pinyin_comment("xiào hua"), "xiao hua");
    assert_eq!(normalize_pinyin_comment("ji"), "ji");
    assert_eq!(normalize_pinyin_comment("hua"), "hua");
}

#[test]
fn normalize_non_letter_chars_dropped() {
    assert_eq!(normalize_pinyin_comment("〔jì〕〔huà〕"), "jihua");
    assert_eq!(normalize_pinyin_comment("nǐ3"), "ni");
}

#[test]
fn normalize_uppercase() {
    assert_eq!(normalize_pinyin_comment("JĪ HUÀ"), "ji hua");
    assert_eq!(normalize_pinyin_comment("JI HUA"), "ji hua");
}
