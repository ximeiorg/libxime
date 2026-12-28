//! T9 消费计算金文件差分：ParseSyllables / ComputeConsumedDigitsFromPinyin 等。

use plugin_t9::buffer::SyllableOption;
use plugin_t9::right_commit_utils::{
    ConsumedResultStatus, compute_consumed_digits_from_pinyin, is_all_selected_consumed,
    is_full_commit_by_jianpin_alignment, parse_syllables, should_full_commit_in_selection,
};

const GOLDEN: &str = include_str!("data/right_commit_utils_golden.tsv");

fn parse_history(encoded: &str) -> Vec<SyllableOption> {
    if encoded.is_empty() {
        return Vec::new();
    }
    encoded
        .split('|')
        .filter(|item| !item.is_empty())
        .map(|item| match item.rsplit_once(':') {
            Some((pinyin, length)) => {
                SyllableOption::new(pinyin, length.parse().expect("digit length"))
            }
            None => SyllableOption::new(item, 0),
        })
        .collect()
}

fn status_name(status: ConsumedResultStatus) -> &'static str {
    match status {
        ConsumedResultStatus::FullMatch => "full",
        ConsumedResultStatus::PartialMatch => "partial",
        ConsumedResultStatus::NoMatch => "nomatch",
    }
}

#[test]
fn right_commit_utils_match_reference_golden() {
    let mut processed = 0usize;
    for line in GOLDEN.lines() {
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.first().copied() {
            Some("parse") => {
                assert_eq!(fields.len(), 3, "parse 字段数: {line:?}");
                let actual = parse_syllables(fields[1]);
                let expected: Vec<&str> = if fields[2].is_empty() {
                    Vec::new()
                } else {
                    fields[2].split('|').collect()
                };
                assert_eq!(actual, expected, "parse 不一致: {line:?}");
            }
            Some("consumed") => {
                assert_eq!(fields.len(), 6, "consumed 字段数: {line:?}");
                let candidate = (fields[2] == "1").then_some(fields[3]);
                let result = compute_consumed_digits_from_pinyin(fields[1], candidate);
                assert_eq!(
                    result.consumed_digits.to_string(),
                    fields[4],
                    "digits: {line:?}"
                );
                assert_eq!(
                    status_name(result.status),
                    fields[5],
                    "status 不一致: {line:?}"
                );
            }
            Some("jianpin") => {
                assert_eq!(fields.len(), 4, "jianpin 字段数: {line:?}");
                let syllables = parse_syllables(fields[2]);
                let actual = is_full_commit_by_jianpin_alignment(fields[1], &syllables);
                assert_eq!(
                    usize::from(actual).to_string(),
                    fields[3],
                    "jianpin 不一致: {line:?}"
                );
            }
            Some("allselected") => {
                assert_eq!(fields.len(), 5, "allselected 字段数: {line:?}");
                let syllables = parse_syllables(fields[2]);
                let history = parse_history(fields[3]);
                let actual = is_all_selected_consumed(fields[1], &syllables, &history);
                assert_eq!(
                    usize::from(actual).to_string(),
                    fields[4],
                    "allselected 不一致: {line:?}"
                );
            }
            Some("shouldfull") => {
                assert_eq!(fields.len(), 8, "shouldfull 字段数: {line:?}");
                let consumed: i32 = fields[1].parse().expect("consumed");
                let non_selected: i32 = fields[2].parse().expect("non_selected");
                let candidate = (fields[4] == "1").then_some(fields[5]);
                let actual = should_full_commit_in_selection(
                    consumed,
                    non_selected,
                    fields[3],
                    candidate,
                    fields[6],
                );
                assert_eq!(
                    usize::from(actual).to_string(),
                    fields[7],
                    "shouldfull 不一致: {line:?}"
                );
            }
            other => panic!("未知金文件行: {other:?} / {line:?}"),
        }
        processed += 1;
    }
    assert!(processed > 800, "金文件行数异常: {processed}");
}
