#[test]
#[ignore]
fn order_vs() {
    let dir = std::path::PathBuf::from(std::env::var("XIME_DATA_DIR").unwrap());
    let codes: Vec<String> = std::env::var("XIME_CODES")
        .unwrap()
        .split_whitespace()
        .map(str::to_string)
        .collect();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86_pinyin"));
    for code in codes {
        api.set_input(id, "");
        for ch in code.chars() {
            api.process_key(id, ch as u32, 0);
        }
        let ctx = api.get_context(id).unwrap();
        println!(
            "{{\"code\":\"{code}\",\"candidates\":{:?}}}",
            ctx.candidates.iter().take(200).collect::<Vec<_>>()
        );
    }
}
