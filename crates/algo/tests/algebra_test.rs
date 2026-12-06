//! 移植自 `librime/test/algebra_test.cc`（2 个用例）。

use std::f64::consts::LN_2;

use algo::algebra::{Projection, Script, formulae};
use algo::spelling::SpellingType;

#[test]
fn spelling_manipulation() {
    let settings = formulae([
        "xlit/ABCDEFGHIJKLMNOPQRSTUVWXYZ/abcdefghijklmnopqrstuvwxyz/",
        "xform/^([zcs])h(.*)$/$1$2/",
    ]);
    let mut projection = Projection::new();
    assert!(projection.load(&settings));

    let mut value = String::from("Shang");
    assert!(projection.apply_str(&mut value));
    assert_eq!(value, "sang");
}

#[test]
fn projection() {
    let settings = formulae([
        "xform/^(\\l+)\\d$/$1/",
        "erase/^[wxy].*$/",
        "derive/^([zcs])h(.*)$/$1$2/",
        "abbrev/^(\\l).+$/$1/",
        "abbrev/^([zcs]h).+$/$1/",
    ]);
    let mut projection = Projection::new();
    assert!(projection.load(&settings));

    let mut script = Script::new();
    for syllable in [
        "zhang1", "chang2", "shang3", "shang4", "zang1", "cang2", "bang3", "wang4",
    ] {
        script.add_syllable(syllable);
    }

    assert!(projection.apply_script(&mut script));

    assert_eq!(script.len(), 14);
    for key in [
        "zhang", "chang", "shang", "zang", "cang", "sang", "bang", "zh", "ch", "sh", "z", "c", "s",
        "b",
    ] {
        assert!(script.contains_key(key), "missing key {key}");
    }
    for key in ["wang", "wang4", "zhang1", "bang3"] {
        assert!(!script.contains_key(key), "unexpected key {key}");
    }

    assert_eq!(script.get("z").map(Vec::len), Some(2));
    assert_eq!(script.get("zh").map(Vec::len), Some(1));
    let sh = script.get("sh").expect("sh should exist");
    assert_eq!(sh.len(), 2);
    assert_eq!(sh[0].properties.r#type, SpellingType::Abbreviation);
    assert!((sh[0].properties.credibility - (-LN_2)).abs() < 1e-12);
}
