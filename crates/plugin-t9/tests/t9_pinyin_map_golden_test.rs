//! PinyinMap 金文件差分：逐行比对 C++ 参考生成的顺序/长度/编码结果。

use plugin_t9::buffer::SyllableOption;
use plugin_t9::pinyin_map::{first_syllable_options, greedy_split, pinyin_to_digit_code};
use plugin_t9::preedit::normalize_pinyin_comment;

const GOLDEN: &str = include_str!("data/pinyin_map_golden.tsv");

fn format_options(options: &[SyllableOption]) -> String {
    options
        .iter()
        .map(|option| format!("{}:{}", option.pinyin, option.digit_length))
        .collect::<Vec<_>>()
        .join(",")
}

#[test]
fn pinyin_map_matches_reference_golden() {
    let mut processed = 0usize;
    for line in GOLDEN.lines() {
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("options") => {
                assert_eq!(fields.len(), 4, "字段数不符: {line:?}");
                let limit: usize = fields[2].parse().expect("max_results");
                let actual = format_options(&first_syllable_options(fields[1], limit));
                assert_eq!(actual, fields[3], "options 不一致: {line:?}");
            }
            Some("greedy") => {
                assert_eq!(fields.len(), 3, "字段数不符: {line:?}");
                let actual = format_options(&greedy_split(fields[1]));
                assert_eq!(actual, fields[2], "greedy 不一致: {line:?}");
            }
            Some("code") => {
                assert_eq!(fields.len(), 3, "字段数不符: {line:?}");
                let actual = pinyin_to_digit_code(fields[1]).unwrap_or_else(|| "-".to_string());
                assert_eq!(actual, fields[2], "code 不一致: {line:?}");
            }
            Some("normalize") => {
                assert_eq!(fields.len(), 3, "字段数不符: {line:?}");
                assert_eq!(
                    normalize_pinyin_comment(fields[1]),
                    fields[2],
                    "normalize 不一致: {line:?}"
                );
            }
            other => panic!("未知金文件行: {other:?} / {line:?}"),
        }
        processed += 1;
    }
    assert!(processed > 2000, "金文件行数异常: {processed}");
}
