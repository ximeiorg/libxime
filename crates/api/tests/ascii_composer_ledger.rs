//! `ascii_composer` 的按键账本：上屏结算后必须清空。
//!
//! 不清的表现是：打几段中文后，再打一串编码按 Shift，会把之前几段的编码
//! 一起上屏（"qi tdutkaasbs"）。需要真实方案数据：
//!   XIME_RIME_DATA_DIR=/tmp/xime-qrepro cargo test -p api --test ascii_composer_ledger -- --ignored

fn press(api: &mut api::XimeApi, id: u64, text: &str) {
    for ch in text.chars() {
        api.process_key(id, ch as u32, 0);
    }
}

#[test]
#[ignore = "需要真实方案数据目录（XIME_RIME_DATA_DIR）"]
fn shift_only_carries_current_code() {
    let dir = std::env::var("XIME_RIME_DATA_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|_| std::path::PathBuf::from("/tmp/xime-qrepro"));
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86_pinyin"));

    // 打几段中文，每段用空格上屏。
    for code in ["q", "i", "tdut", "ka"] {
        press(&mut api, id, code);
        press(&mut api, id, " ");
    }
    // 再打一串没有上屏的编码，然后按左 Shift。
    press(&mut api, id, "asbs");
    let handled = api.process_key(id, 0xffe1, 0);
    let _ = api.process_key(id, 0xffe1, 1 << 30);
    let committed = api.committed_text(id);
    println!("Shift 上屏 = {committed:?}  handled={handled}");
    assert_eq!(committed.as_deref(), Some("asbs"), "只应带上当前这串编码");
}
