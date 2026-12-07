#[test]
#[ignore]
fn digits_without_menu() {
    let dir = std::path::PathBuf::from("/tmp/xime-qrepro");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    for schema in ["wubi86", "wubi86_pinyin"] {
        let id = api.create_session();
        assert!(api.switch_schema(id, schema), "{schema}");
        for key in ['1', '5', '9', '0'] {
            api.set_input(id, "");
            let before = api.committed_text(id);
            let handled = api.process_key(id, key as u32, 0);
            let after = api.committed_text(id);
            println!(
                "[D] {schema:<14} 键={key} handled={handled} composition={:?} commit={:?}",
                api.get_context(id).unwrap().composition,
                (after != before).then_some(after)
            );
        }
    }
}
