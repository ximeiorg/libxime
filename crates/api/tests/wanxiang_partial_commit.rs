mod common;
use api::XimeApi;
#[test]
#[ignore]
fn wanxiang_partial_commit_truncates_input() {
    let Some(source) = std::env::var_os("WANXIANG_LUA") else {
        return;
    };
    let dir = std::env::temp_dir().join("xime-tmp-partial2");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    common::link_dir(std::path::Path::new(&source), &dir.join("lua")).unwrap();
    std::fs::write(dir.join("xime.schema.yaml"), "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*wanxiang/partial_commit\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\n  segmentors:\n    - abc_segmentor\ntranslator:\n  dictionary: test\n").unwrap();
    std::fs::write(dir.join("test.dict.yaml"), "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n你好\tnihao\t20\n").unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "nihao");
    assert!(!api.get_context(id).unwrap().candidates.is_empty());
    assert!(api.process_key(id, 49, 4));
    let c = api.get_context(id).unwrap();
    assert_eq!(c.committed_text, "你");
    assert_eq!(c.composition, "hao");
    let _ = std::fs::remove_dir_all(dir);
}
