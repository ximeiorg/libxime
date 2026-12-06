//! 对应 `librime-t9/src/t9_string_utils.{h,cc}`。

use crate::buffer::SyllableOption;

pub fn count_letters(text: &str) -> i32 {
    text.chars().filter(|ch| ch.is_ascii_alphabetic()).count() as i32
}

pub fn count_letters_opt(text: Option<&str>) -> i32 {
    text.map_or(0, count_letters)
}

pub fn starts_with(text: &str, prefix: &str) -> bool {
    text.starts_with(prefix)
}

pub fn ends_with(text: &str, suffix: &str) -> bool {
    text.ends_with(suffix)
}

pub fn drop_prefix(text: &str, count: i32) -> String {
    if count <= 0 {
        return text.to_string();
    }
    text.chars().skip(count as usize).collect()
}

pub fn take_prefix(text: &str, count: i32) -> String {
    if count <= 0 {
        return String::new();
    }
    text.chars().take(count as usize).collect()
}

pub fn drop_last(text: &str, count: i32) -> String {
    if count <= 0 {
        return text.to_string();
    }
    let length = text.chars().count();
    text.chars()
        .take(length.saturating_sub(count as usize))
        .collect()
}

pub fn filter_letters(text: &str) -> String {
    text.chars().filter(|ch| ch.is_ascii_alphabetic()).collect()
}

pub fn join_pinyins(selections: &[SyllableOption]) -> String {
    selections
        .iter()
        .map(|selection| selection.pinyin.as_str())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_operations() {
        assert_eq!(count_letters("ni3hao"), 5);
        assert!(starts_with("nihao", "ni"));
        assert!(ends_with("nihao", "hao"));
        assert_eq!(drop_prefix("nihao", 2), "hao");
        assert_eq!(take_prefix("nihao", 2), "ni");
        assert_eq!(drop_last("nihao", 2), "nih");
        assert_eq!(filter_letters("ni3-hao"), "nihao");
        assert_eq!(
            join_pinyins(&[SyllableOption::new("ni", 2), SyllableOption::new("hao", 3)]),
            "nihao"
        );
    }
}
