use std::path::Path;

use gears::Opencc;

#[test]
fn t2s_convert_text_applies_normalization_before_conversion() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle-fixtures/opencc");
    let converter = Opencc::from_named("t2s.json", &data_dir).expect("t2s opencc chain");
    // U+F900 豈 → normalization 豈 → t2s 岂；U+FA0C 兀 → 兀。
    assert_eq!(
        converter.convert_text("\u{F900}\u{FA0C}"),
        Some("岂兀".to_string())
    );
}
