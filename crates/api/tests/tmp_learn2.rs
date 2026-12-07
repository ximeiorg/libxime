#[test]
#[ignore]
fn learn_drops_first() {
    let dir = std::path::PathBuf::from("/tmp/xime-qrepro2");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86"));

    let list = |api: &mut api::XimeApi| -> Vec<String> {
        api.get_context(id)
            .unwrap()
            .candidates
            .into_iter()
            .take(5)
            .collect()
    };

    for code in ["q", "w", "qk", "wq", "thg", "qng", "abcd", "kf"] {
        api.set_input(id, "");
        for ch in code.chars() {
            api.process_key(id, ch as u32, 0);
        }
        let before = list(&mut api);
        let handled = api.process_key(id, 0x20, 0);
        let commit = api.committed_text(id);
        api.flush_user_dict(id);
        api.set_input(id, "");
        for ch in code.chars() {
            api.process_key(id, ch as u32, 0);
        }
        let after = list(&mut api);
        let mark = if before.first() != after.first() || before.get(1) != after.get(1) {
            " <<< CHANGED"
        } else {
            ""
        };
        println!("[{code}] space={handled} commit={commit:?}");
        println!("   before={before:?}");
        println!("   after ={after:?}{mark}");
    }
}
