#[test]
#[ignore]
fn wubi_pinyin_q() {
    let dir = std::path::PathBuf::from("/tmp/xime-qrepro");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86_pinyin"));
    for key in ["q", "w", "s", "qk"] {
        api.set_input(id, "");
        for ch in key.chars() {
            api.process_key(id, ch as u32, 0);
        }
        let ctx = api.get_context(id).unwrap();
        let types = api.candidate_types(id).unwrap_or_default();
        let head: Vec<String> = ctx
            .candidates
            .iter()
            .zip(types.iter())
            .take(6)
            .map(|(c, t)| format!("{c}({t},{})", ""))
            .collect();
        println!("[{key}] {head:?} preedit={:?}", ctx.preedit);
    }
}
