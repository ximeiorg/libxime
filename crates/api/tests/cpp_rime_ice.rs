//! 用 C++ librime 预编译的 rime_ice 产物跑完整 API 路径。
//! 设置 `XIME_CPP_BUILD_DIR=/path/to/full_compiled/build` 后运行。

use api::XimeApi;

#[test]
fn cpp_rime_ice_candidates_and_composition() {
    let Some(dir) = std::env::var_os("XIME_CPP_BUILD_DIR").map(std::path::PathBuf::from) else {
        eprintln!("skipped: XIME_CPP_BUILD_DIR not set");
        return;
    };
    if !dir.join("rime_ice.schema.yaml").is_file() {
        return;
    }
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "rime_ice"));

    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.contains(&"你".to_string()), "{candidates:?}");
    assert!(candidates.contains(&"尼".to_string()), "{candidates:?}");

    api.set_input(id, "nihao");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.contains(&"你好".to_string()), "{candidates:?}");

    assert!(api.select_candidate(id, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "你好");
}
