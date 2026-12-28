use chrono::{Datelike, Local, TimeZone};

use plugin_t9::date_translator::{DateTranslatorConfig, query};

fn default_config() -> DateTranslatorConfig {
    DateTranslatorConfig::from_config(&config::Config::default())
}

fn fixed_now() -> chrono::DateTime<Local> {
    Local
        .with_ymd_and_hms(2026, 12, 28, 12, 0, 0)
        .single()
        .expect("local datetime")
}

#[test]
fn chinese_triggers_match_all_reference_codes() {
    let config = default_config();
    let now = fixed_now();
    for (input, prefix, preedit, offset) in [
        ("518", "今天", "j t", 0),
        ("5'8", "今天", "j t", 0),
        ("5468426", "今天", "j t", 0),
        ("517", "今日", "j r", 0),
        ("54674", "今日", "j r", 0),
        ("918", "昨天", "z t", -1),
        ("9'8", "昨天", "z t", -1),
        ("9868426", "昨天", "z t", -1),
        ("917", "昨日", "z r", -1),
        ("98674", "昨日", "z r", -1),
        ("618", "明天", "m t", 1),
        ("6'8", "明天", "m t", 1),
        ("64648426", "明天", "m t", 1),
        ("617", "明日", "m r", 1),
        ("646474", "明日", "m r", 1),
    ] {
        let candidates = query(&config, input, now).unwrap_or_else(|| panic!("未匹配 {input}"));
        assert_eq!(candidates.len(), 1, "input={input}");
        let candidate = &candidates[0];
        let target = now + chrono::Duration::days(offset);
        let expected = format!("{prefix}({}月{}日)", target.month(), target.day());
        assert_eq!(candidate.text, expected, "input={input}");
        assert_eq!(candidate.kind, "date_hint");
        assert_eq!(candidate.preedit, preedit, "input={input}");
    }
    assert!(query(&config, "jt", now).is_none());
    assert!(query(&config, "j t", now).is_none());
}

#[test]
fn lunar_trigger_codes_match_reference() {
    let config = default_config();
    let now = fixed_now();
    for input in ["n l", "6'5", "nongli", "666454"] {
        let candidates = query(&config, input, now).unwrap_or_else(|| panic!("未匹配 {input}"));
        assert_eq!(candidates.len(), 2, "input={input}");
        assert!(candidates.iter().all(|c| c.kind == "lunar"));
    }
}

#[test]
fn system_triggers_match_keyword_and_digit_code() {
    let config = default_config();
    let now = fixed_now();
    let candidates = query(&config, "rq", now).expect("date");
    assert_eq!(candidates.len(), 3);
    assert!(candidates.iter().all(|c| c.kind == "date"));
    assert!(query(&config, "77", now).is_some());
    assert!(query(&config, "65", now).is_none());
}

#[test]
fn custom_keyword_with_space_derives_digit_code_like_reference() {
    let mut yaml = config::Config::default();
    yaml.set_string("t9/date_translator/date", "jin tian");
    let config = DateTranslatorConfig::from_config(&yaml);
    let now = fixed_now();
    for input in ["jin tian", "5468426"] {
        let candidates = query(&config, input, now).expect(input);
        assert_eq!(candidates.len(), 3, "input={input}");
        assert!(candidates.iter().all(|c| c.kind == "date"));
    }
}
