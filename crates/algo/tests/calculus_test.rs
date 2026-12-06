//! 移植自 `librime/test/calculus_test.cc`（12 个用例）。

use algo::calculus::{ABBREVIATION_PENALTY, CORRECTION_PENALTY, Calculus};
use algo::spelling::{Spelling, SpellingType};

fn apply(formula: &str, input: &str) -> (bool, Spelling) {
    let calculus = Calculus::new();
    let mut calc = calculus.parse(formula).expect("formula should parse");
    let mut spelling = Spelling::new(input);
    let applied = calc.apply(&mut spelling);
    (applied, spelling)
}

#[test]
fn transliteration() {
    let (applied, s) = apply(
        "xlit abcdefghijklmnopqrstuvwxyz ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        "abracadabra",
    );
    assert!(applied);
    assert_eq!(s.str, "ABRACADABRA");
}

#[test]
fn transformation() {
    let formula = "xform/^([zcs])h(.*)$/$1$2/";
    let calculus = Calculus::new();
    let mut calc = calculus.parse(formula).unwrap();
    let mut s = Spelling::new("shang");
    assert!(calc.apply(&mut s));
    assert_eq!(s.str, "sang");

    s.str = "bang".into();
    assert!(!calc.apply(&mut s));
}

#[test]
fn erasion() {
    let calculus = Calculus::new();
    let mut calc = calculus.parse("erase/^[czs]h[aoe]ng?$/").unwrap();
    assert!(!calc.addition());
    assert!(calc.deletion());

    let mut s = Spelling::new("shang");
    assert!(calc.apply(&mut s));
    assert_eq!(s.str, "");

    s.str = "bang".into();
    assert!(!calc.apply(&mut s));
}

#[test]
fn derivation() {
    let calculus = Calculus::new();
    let mut calc = calculus.parse("derive/^([zcs])h/$1/").unwrap();
    assert!(calc.addition());
    assert!(!calc.deletion());

    let mut s = Spelling::new("shang");
    assert!(calc.apply(&mut s));
    assert_eq!(s.str, "sang");

    s.str = "bang".into();
    assert!(!calc.apply(&mut s));
}

#[test]
fn abbreviation() {
    let calculus = Calculus::new();
    let mut calc = calculus.parse("abbrev/^([zcs]h).*$/$1/").unwrap();
    assert!(calc.addition());
    assert!(!calc.deletion());

    let mut s = Spelling::new("shang");
    assert!(calc.apply(&mut s));
    assert_eq!(s.str, "sh");
    assert_eq!(s.properties.r#type, SpellingType::Abbreviation);
    assert!((s.properties.credibility - ABBREVIATION_PENALTY).abs() < 1e-12);
}

#[test]
fn correction_tag() {
    let calculus = Calculus::new();
    let mut calc = calculus.parse("derive/^([zcs])h/$1/correction").unwrap();
    let mut s = Spelling::new("shang");
    assert!(calc.apply(&mut s));
    assert_eq!(s.str, "sang");
    assert!(s.properties.is_correction);
    assert!((s.properties.credibility - CORRECTION_PENALTY).abs() < 1e-12);
}

#[test]
fn reorder_basic_inversion() {
    let formula = "reorder SCZHLFGDBKTPIUÜANREO";
    let cases = [("FZ", "ZF"), ("FZURO", "ZFURO"), ("UZRF", "ZFUR")];
    for (input, expected) in cases {
        let (applied, s) = apply(formula, input);
        assert!(applied, "expected {input} to be reordered");
        assert_eq!(s.str, expected, "input={input}");
    }
}

#[test]
fn reorder_already_ordered() {
    let formula = "reorder SCZHLFGDBKTPIUÜANREO";
    for input in ["ZFURO", "ZF"] {
        let (applied, s) = apply(formula, input);
        assert!(!applied, "expected {input} unchanged");
        assert_eq!(s.str, input);
    }
}

#[test]
fn reorder_with_delimiter() {
    let formula = "reorder SCZHLFGDBKTPIUÜANREO";
    let cases = [
        ("FZURO'UN", "ZFURO'UN"),
        ("FZ'NU", "ZF'UN"),
        ("'FZ", "'ZF"),
        ("FZ'", "ZF'"),
    ];
    for (input, expected) in cases {
        let (applied, s) = apply(formula, input);
        assert!(applied, "expected {input} to be reordered");
        assert_eq!(s.str, expected, "input={input}");
    }
}

#[test]
fn reorder_deduplication() {
    let calculus = Calculus::new();
    let mut no_dedup = calculus.parse("reorder SCZHLFGDBKTPIUÜANREO").unwrap();
    let mut dedup = calculus
        .parse("reorder SCZHLFGDBKTPIUÜANREO dedup")
        .unwrap();

    let mut s = Spelling::new("ZZFFUU");
    assert!(!no_dedup.apply(&mut s));
    assert_eq!(s.str, "ZZFFUU");

    let mut s = Spelling::new("ZZFFUU");
    assert!(dedup.apply(&mut s));
    assert_eq!(s.str, "ZFU");

    let mut s = Spelling::new("FFZZUU");
    assert!(dedup.apply(&mut s));
    assert_eq!(s.str, "ZFU");
}

#[test]
fn reorder_non_order_characters() {
    let formula = "reorder zyx";
    let (applied, s) = apply(formula, "xzyaxzy");
    assert!(applied);
    assert_eq!(s.str, "zyxazyx");

    let (applied, s) = apply(formula, "xzyAxzyB");
    assert!(applied);
    assert_eq!(s.str, "zyxAzyxB");
}

#[test]
fn reorder_non_order_characters_with_dedup() {
    let formula = "reorder zyx dedup";
    let (applied, s) = apply(formula, "xzxyaxzy");
    assert!(applied);
    assert_eq!(s.str, "zyxazyx");
}

#[test]
fn reorder_parse_validation() {
    let calculus = Calculus::new();
    assert!(calculus.parse("reorder").is_none());
    assert!(calculus.parse("reorder ").is_none());
    assert!(calculus.parse("reorder zyx").is_some());
    assert!(calculus.parse("reorder zyx dedup").is_some());
}

#[test]
fn replacement_followed_by_literal_letters() {
    // `$1on` 必须解释为组 1 + "on"，而不是组名 "1on"。
    let (applied, s) = apply("derive/(.+)ong$/$1on/", "zhong");
    assert!(applied);
    assert_eq!(s.str, "zhon");
}
