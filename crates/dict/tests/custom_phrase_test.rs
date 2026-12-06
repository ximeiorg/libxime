//! 移植自 `librime/test/custom_phrase_test.cc`。

use dict::UserDictionary;

#[test]
fn unweighted_table_entry_is_not_discarded() {
    let entry =
        UserDictionary::create_dict_entry("zdydu \t自定义短语", "c=0 d=0 t=0", 1, 1.0, 0.0, None)
            .expect("unweighted custom_phrase row should survive");
    assert_eq!(entry.text, "自定义短语");
}

#[test]
fn very_old_decayed_entry_is_discarded() {
    assert!(
        UserDictionary::create_dict_entry(
            "foo \tbar",
            "c=1 d=1e-201 t=1000",
            1000,
            1.0,
            0.0,
            None,
        )
        .is_none()
    );
}
