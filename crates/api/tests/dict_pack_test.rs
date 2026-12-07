//! 词典扩展包（`translator/packs`）：
//! 额外的 `*.dict.yaml` 独立编成 `<pack>.table.bin`，音节表沿用主码表，
//! 查询时与主表并用。

use std::path::PathBuf;

use api::XimeApi;

fn fixture(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xime-pack-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn pack_entries_are_queryable_next_to_the_main_table() {
    let dir = fixture("query");
    // 主词典只提供音节，扩展包提供词组。
    std::fs::write(
        dir.join("main.dict.yaml"),
        "---\nname: main\nversion: \"1\"\nsort: original\n...\n粗\tcu\t1\n比\tbi\t1\n之\tzhi\t1\n语\tyu\t1\n好\thao\t1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("my_pack.dict.yaml"),
        "---\nname: my_pack\nversion: \"1\"\nsort: original\n...\n醋\tcu\t5\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - table_translator\ntranslator:\n  dictionary: main\n  packs:\n    - my_pack\n",
    )
    .unwrap();

    let api = XimeApi::new();
    let mut api = {
        assert!(
            api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
                .unwrap()
        );
        let mut api = XimeApi::new();
        api.set_data_dir(&dir);
        api
    };
    // 扩展包独立编译，且只有 table.bin（不重建 prism）。
    assert!(dir.join("my_pack.table.bin").is_file(), "扩展包没有编译");
    assert!(
        !dir.join("my_pack.prism.bin").is_file(),
        "扩展包不该单独出 prism"
    );

    let session = api.create_session();
    assert!(api.switch_schema(session, "xime"));

    api.set_input(session, "cu");
    let candidates = api.get_context(session).unwrap().candidates;
    assert!(
        candidates.iter().any(|text| text == "醋"),
        "扩展包里的词查不到：{candidates:?}"
    );
    assert!(
        candidates.iter().any(|text| text == "粗"),
        "主表的词应当还在：{candidates:?}"
    );

    // 主表本身照常可用。
    api.set_input(session, "hao");
    let candidates = api.get_context(session).unwrap().candidates;
    assert!(candidates.iter().any(|text| text == "好"), "{candidates:?}");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pack_syllables_must_match_the_main_table() {
    let dir = fixture("mismatch");
    std::fs::write(
        dir.join("main.dict.yaml"),
        "---\nname: main\nversion: \"1\"\nsort: original\n...\n好\thao\t1\n",
    )
    .unwrap();
    // `ku` 不在主表音节表里，整条应被丢弃，而不是错位塞进去。
    std::fs::write(
        dir.join("bad_pack.dict.yaml"),
        "---\nname: bad_pack\nversion: \"1\"\nsort: original\n...\n酷\tku\t1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - table_translator\ntranslator:\n  dictionary: main\n  packs:\n    - bad_pack\n",
    )
    .unwrap();
    let api = XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let session = api.create_session();
    assert!(api.switch_schema(session, "xime"));
    api.set_input(session, "ku");
    let candidates = api.get_context(session).unwrap().candidates;
    assert!(
        !candidates.iter().any(|text| text == "酷"),
        "音节不匹配的词条不该出现：{candidates:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn pack_phrase_is_reachable_through_the_script_translator() {
    // 文档的原例：扩展包提供多音节词组，靠主码表的音节表拼拼音。
    let dir = fixture("phrase");
    std::fs::write(
        dir.join("main.dict.yaml"),
        "---\nname: main\nversion: \"1\"\nsort: original\n...\n粗\tcu\t1\n比\tbi\t1\n之\tzhi\t1\n语\tyu\t1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("my_pack.dict.yaml"),
        "---\nname: my_pack\nversion: \"1\"\nsort: original\n...\n粗鄙之语\tcu bi zhi yu\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - script_translator\ntranslator:\n  dictionary: main\n  packs:\n    - my_pack\n",
    )
    .unwrap();
    let api = XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let session = api.create_session();
    assert!(api.switch_schema(session, "xime"));

    api.set_input(session, "cubizhiyu");
    let candidates = api.get_context(session).unwrap().candidates;
    assert!(
        candidates.iter().any(|text| text == "粗鄙之语"),
        "扩展包的多音节词组查不到：{candidates:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn table_translator_falls_back_to_sentence() {
    // 码表查不到整串时造句；「一条词覆盖整句」要被排除，前缀词条跟在后面。
    let dir = fixture("sentence");
    std::fs::write(
        dir.join("main.dict.yaml"),
        "---\nname: main\nversion: \"1\"\nsort: original\n...\n粗\tcu\t1\n比\tbi\t1\n之\tzhi\t1\n语\tyu\t1\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("my_pack.dict.yaml"),
        "---\nname: my_pack\nversion: \"1\"\nsort: original\n...\n粗鄙之语\tcu bi zhi yu\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - table_translator\ntranslator:\n  dictionary: main\n  packs:\n    - my_pack\n",
    )
    .unwrap();
    let api = XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let session = api.create_session();
    assert!(api.switch_schema(session, "xime"));

    api.set_input(session, "cubizhiyu");
    let candidates = api.get_context(session).unwrap().candidates;
    assert_eq!(
        candidates,
        vec!["粗比之语".to_string(), "粗".to_string()],
        "造句结果应与参考实现一致"
    );
    let _ = std::fs::remove_dir_all(dir);
}
