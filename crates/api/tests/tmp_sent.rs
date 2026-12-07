#[test]
#[ignore]
fn sentence_dbg() {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/pack-fix");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, body) in [
        ("main.dict.yaml", "---\nname: main\nversion: \"1\"\nsort: original\n...\n粗\tcu\t1\n比\tbi\t1\n之\tzhi\t1\n语\tyu\t1\n"),
        ("my_pack.dict.yaml", "---\nname: my_pack\nversion: \"1\"\nsort: original\n...\n醋\tcu\t5\n粗鄙之语\tcu bi zhi yu\n"),
        (
            "default.yaml",
            "config_version: \"1\"\nengine:\n  processors:\n    - ascii_composer\n    - speller\n    - selector\n    - navigator\n    - express_editor\n  segmentors:\n    - abc_segmentor\n    - fallback_segmentor\nspeller:\n  alphabet: abcdefghijklmnopqrstuvwxyz\n  delimiter: \" '\"\nmenu:\n  page_size: 5\n",
        ),
        (
            "xime.schema.yaml",
            "schema:\n  schema_id: xime\nengine:\n  translators:\n    - table_translator\ntranslator:\n  dictionary: main\n  packs:\n    - my_pack\n",
        ),
    ] {
        std::fs::write(dir.join(name), body).unwrap();
    }
    let api = api::XimeApi::new();
    api.deploy_schema(dir.join("xime.schema.yaml"), &dir).unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    for code in ["cu", "cubizhiyu", "cubizhiy", "cubi"] {
        api.set_input(id, "");
        for ch in code.chars() {
            api.process_key(id, ch as u32, 0);
        }
        println!(
            "[S] {code:<10} {:?}",
            api.get_context(id).unwrap().candidates
        );
    }
}
