//! 移植自上游同名测试。

use algo::encoder::{CodeCoords, RawCode, TableEncoder};
use config::Config;

#[test]
fn settings() {
    let mut config = Config::new();
    config.set_int("encoder/rules/@0/length_equal", 2);
    config.set_string("encoder/rules/@0/formula", "AaAzBaBz");
    config.set_int("encoder/rules/@1/length_equal", 3);
    config.set_string("encoder/rules/@1/formula", "AaBaCaBz");
    config.set_int("encoder/rules/@2/length_in_range/@0", 4);
    config.set_int("encoder/rules/@2/length_in_range/@1", 9);
    config.set_string("encoder/rules/@2/formula", "AaBaCaZz");

    let mut encoder = TableEncoder::new();
    assert!(encoder.load_settings(&config));
    assert!(encoder.loaded());
    let rules = encoder.encoding_rules();
    assert_eq!(rules.len(), 3);
    assert_eq!(rules[0].min_word_length, 2);
    assert_eq!(rules[0].max_word_length, 2);
    assert_eq!(rules[2].min_word_length, 4);
    assert_eq!(rules[2].max_word_length, 9);
    assert_eq!(
        rules[0].coords,
        vec![
            CodeCoords {
                char_index: 0,
                code_index: 0
            },
            CodeCoords {
                char_index: 0,
                code_index: -1
            },
            CodeCoords {
                char_index: 1,
                code_index: 0
            },
            CodeCoords {
                char_index: 1,
                code_index: -1
            },
        ]
    );
    assert_eq!(
        rules[2].coords,
        vec![
            CodeCoords {
                char_index: 0,
                code_index: 0
            },
            CodeCoords {
                char_index: 1,
                code_index: 0
            },
            CodeCoords {
                char_index: 2,
                code_index: 0
            },
            CodeCoords {
                char_index: -1,
                code_index: -1
            },
        ]
    );
}

#[test]
fn exclude_patterns() {
    let mut config = Config::new();
    config.set_string("encoder/exclude_patterns/@0", "^x.*$");
    let mut encoder = TableEncoder::new();
    let _ = encoder.load_settings(&config);
    assert!(encoder.is_code_excluded("x"));
    assert!(encoder.is_code_excluded("xyz"));
    assert!(!encoder.is_code_excluded("XYZ"));

    // boost::regex_match 是整串匹配，不是子串搜索。
    let mut config = Config::new();
    config.set_string("encoder/exclude_patterns/@0", "x");
    let mut encoder = TableEncoder::new();
    let _ = encoder.load_settings(&config);
    assert!(encoder.is_code_excluded("x"));
    assert!(!encoder.is_code_excluded("xy"));
}

#[test]
fn max_phrase_length_is_capped_at_32() {
    let mut config = Config::new();
    config.set_int("encoder/rules/@0/length_in_range/@0", 1);
    config.set_int("encoder/rules/@0/length_in_range/@1", 99);
    config.set_string("encoder/rules/@0/formula", "Aa");
    let mut encoder = TableEncoder::new();
    assert!(encoder.load_settings(&config));
    assert_eq!(encoder.max_phrase_length(), 32);
}

#[test]
fn script_encoder_respects_limit_and_relative_weight() {
    use algo::encoder::ScriptEncoder;
    let encoder = ScriptEncoder::new();
    let mut calls = 0;
    let codes = encoder.encode_phrase("abc", |word| {
        calls += 1;
        match word {
            "a" => vec!["x".to_string()],
            "b" => vec!["y".to_string(), "z".to_string()],
            "c" => vec!["w".to_string()],
            _ => Vec::new(),
        }
    });
    assert!(calls > 0);
    assert_eq!(
        codes,
        vec![
            vec!["x".to_string(), "y".to_string(), "w".to_string()],
            vec!["x".to_string(), "z".to_string(), "w".to_string()],
        ]
    );
    assert!(
        encoder
            .encode_phrase(&"a".repeat(33), |_| Vec::new())
            .is_empty()
    );
}

#[test]
fn encode() {
    let mut config = Config::new();
    let c0 = RawCode::from_string("abc def");
    let c1 = RawCode::from_string("abc def ghi");
    let mut result = String::new();

    config.set_int("encoder/rules/@0/length_equal", 2);
    config.set_string("encoder/rules/@0/formula", "AaAbBaBb");
    let mut encoder = TableEncoder::new();
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&c0, &mut result));
    assert_eq!(result, "abde");

    config.set_int("encoder/rules/@1/length_in_range/@0", 3);
    config.set_int("encoder/rules/@1/length_in_range/@1", 5);
    config.set_string("encoder/rules/@1/formula", "AaAzBaBzCaCz");
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&c1, &mut result));
    assert_eq!(result, "acdfgi");

    config.set_string("encoder/rules/@0/formula", "AaAzBaBzCaCz");
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&c0, &mut result));
    assert_eq!(result, "acdf");

    config.set_string("encoder/rules/@0/formula", "AaAbZyZz");
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&c0, &mut result));
    assert_eq!(result, "abef");

    config.set_string("encoder/rules/@0/formula", "AaAaBbBbZzZz");
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&c0, &mut result));
    assert_eq!(result, "aaeeff");

    config.set_string("encoder/rules/@1/formula", "AzAzByByZaZa");
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&c1, &mut result));
    assert_eq!(result, "cceegg");

    config.set_string("encoder/rules/@0/formula", "AaBaYaZaZz");
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&c0, &mut result));
    assert_eq!(result, "adf");
}

#[test]
fn tail_anchor() {
    let mut config = Config::new();
    config.set_int("encoder/rules/@0/length_equal", 3);
    config.set_string("encoder/tail_anchor", "'");
    let code = RawCode::from_string("zyx'wvu'tsr qpo'nmlk'jih gfedcba");
    let mut result = String::new();

    config.set_string("encoder/rules/@0/formula", "AaAzBaBzCaCz");
    let mut encoder = TableEncoder::new();
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&code, &mut result));
    assert_eq!(result, "zxqoga");

    config.set_string("encoder/rules/@0/formula", "AaAbAcAzBwBxByBz");
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&code, &mut result));
    assert_eq!(result, "zyxuqpo");

    config.set_string("encoder/rules/@0/formula", "AaAbAcAdAzBaBxByBz");
    assert!(encoder.load_settings(&config));
    assert!(encoder.encode(&code, &mut result));
    assert_eq!(result, "zyxwuqpo");
}
