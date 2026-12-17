mod common;
use api::XimeApi;

#[test]
#[ignore = "requires WANXIANG_ROOT pointing at a wanxiang data directory"]
fn full_wanxiang_schema_switches() {
    let Some(root) = std::env::var_os("WANXIANG_ROOT") else {
        return;
    };
    let root = std::path::PathBuf::from(root);
    let dir = std::env::temp_dir().join("xime-wanxiang-full");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("build")).unwrap();
    let _ = std::fs::copy(root.join("default.yaml"), dir.join("build/default.yaml"));
    for entry in std::fs::read_dir(&root).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            if name == "lua" || name == "opencc" || name == "dicts" {
                common::link_dir(&path, &dir.join(&name)).unwrap();
            }
        } else if name.to_string_lossy().ends_with(".yaml") {
            std::fs::copy(&path, dir.join(&name)).unwrap();
        }
    }
    // 主词典通过 import_tables 引入全部子词典，只编译一份即可。
    let path = dir.join("wanxiang.dict.yaml");
    let schema = api::XimeApi::load_schema_config(&dir.join("wanxiang.schema.yaml")).ok();
    if let Err(error) = dict::dictionary::DictCompiler::compile_with_schema(
        &[&path],
        &dir.join("wanxiang.table.bin"),
        &dir.join("wanxiang.prism.bin"),
        &std::collections::BTreeMap::new(),
        schema.as_ref(),
    ) {
        eprintln!("compile wanxiang failed: {error}");
    }
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    let ok = api.switch_schema(id, "wanxiang");
    eprintln!("wanxiang switch={ok}");
    assert!(ok);
    api.set_input(id, "nihao");
    let candidates = api.get_context(id).unwrap().candidates;
    eprintln!("wanxiang candidates={}", candidates.len());
    assert_eq!(
        candidates.first().map(String::as_str),
        Some("你好"),
        "{candidates:?}"
    );
    assert!(api.select_candidate(id, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "你好");
    api.set_input(id, "nh");
    let abbreviated = api.get_context(id).unwrap().candidates;
    assert!(
        abbreviated.iter().any(|text| text == "你好"),
        "{abbreviated:?}"
    );
    api.set_input(id, "nihaoma");
    let phrase = api.get_context(id).unwrap().candidates;
    assert!(phrase.iter().any(|text| text == "你好吗"), "{phrase:?}");
    api.set_option("s2t", true);
    api.set_input(id, "hanyu");
    let traditional = api.get_context(id).unwrap().candidates;
    assert!(
        traditional.iter().any(|text| text == "漢語"),
        "{traditional:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
