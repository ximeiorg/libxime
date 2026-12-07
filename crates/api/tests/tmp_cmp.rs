#[test]
#[ignore]
fn cmp_wubi_pinyin() {
    let dir = std::path::PathBuf::from("/tmp/cmp-libxime");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86_pinyin"));
    for code in ["q", "w", "qk"] {
        api.set_input(id, "");
        for ch in code.chars() {
            api.process_key(id, ch as u32, 0);
        }
        let ctx = api.get_context(id).unwrap();
        let types = api.candidate_types(id).unwrap_or_default();
        let head: Vec<String> = ctx
            .candidates
            .iter()
            .zip(types.iter())
            .take(8)
            .map(|(c, t)| format!("{c}[{t}]"))
            .collect();
        println!("[libxime {code}] n={} {head:?}", ctx.candidates.len());
    }
}
