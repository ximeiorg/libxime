//! 用 C++ 预编译的 rime_ice.table.bin 验证纠错的完整码查询路径
//! （Syllabifier + LookupAll，而不是单音节 LookupWords）。
//!
//! 设置 `XIME_CPP_BUILD_DIR` 后运行；未设置时跳过。

use std::path::PathBuf;

use dict::dictionary::Dictionary;
use plugin_correction::scoring::{CodeState, CorrectionLookup};
use plugin_correction::translator::DictionaryLookup;

#[test]
fn multi_syllable_exact_code_is_found() {
    let Some(dir) = std::env::var_os("XIME_CPP_BUILD_DIR").map(PathBuf::from) else {
        eprintln!("skipped: XIME_CPP_BUILD_DIR not set");
        return;
    };
    let table = dir.join("rime_ice.table.bin");
    let prism = dir.join("rime_ice.prism.bin");
    if !table.is_file() || !prism.is_file() {
        return;
    }
    let dictionary = Dictionary::open(&table, &prism).expect("open");
    let lookup = DictionaryLookup {
        dictionary: &dictionary,
        user_dict: None,
        user_entries: 2,
        use_user_dict: false,
        blacklist: None,
    };
    let result = lookup.lookup("nihao");
    assert_eq!(result.state, CodeState::Word);
    assert!(
        result.entries.iter().any(|entry| entry.text == "你好"),
        "entries: {:?}",
        result.entries
    );
    assert!(result.lang_weight > -30.0);
}
