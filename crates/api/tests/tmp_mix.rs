fn probe(api: &mut api::XimeApi, id: u64, label: &str, keys: &str) {
    api.set_input(id, "");
    let before = api.committed_text(id);
    for ch in keys.chars() {
        api.process_key(id, ch as u32, 0);
    }
    let ctx = api.get_context(id).unwrap();
    println!(
        "[M] {label:<22} keys={keys:<10} composition={:?} cands={:?}",
        ctx.composition,
        ctx.candidates.iter().take(3).collect::<Vec<_>>()
    );
    let after = api.committed_text(id);
    if after != before {
        println!("      commit={after:?}");
    }
}

#[test]
#[ignore]
fn mixed_input() {
    let dir = std::path::PathBuf::from("/tmp/xime-qrepro");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    for schema in ["wubi86_pinyin", "wubi86"] {
        let id = api.create_session();
        assert!(api.switch_schema(id, schema), "{schema}");
        println!("--- {schema} ---");
        probe(&mut api, id, "数字选词", "ni2");
        probe(&mut api, id, "数字选词后继续", "ni2b");
        probe(&mut api, id, "email 触发", "a@b");
        probe(&mut api, id, "问号+@", "???@sk");
        probe(&mut api, id, "英文混输", "aib");
    }
}
