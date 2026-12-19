use std::collections::BTreeSet;
use std::path::Path;

use gears::Opencc;

#[test]
fn marisa_random_convert_picks_each_prefix_independently() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle-fixtures/opencc");
    let converter = Opencc::from_named("s2t.json", &data_dir).expect("s2t opencc chain");
    let allowed: BTreeSet<&str> = ["發後", "發后", "髮後", "髮后"].into_iter().collect();
    let mut seen = BTreeSet::new();
    for seed in 1..=64u64 {
        let converted = converter
            .random_convert_text_with_seed("发后", seed)
            .expect("converted");
        assert!(allowed.contains(converted.as_str()), "{converted}");
        seen.insert(converted);
    }
    assert!(seen.len() >= 2, "{seen:?}");
}
