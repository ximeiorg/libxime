use api::XimeApi;

#[test]
#[ignore = "requires XIME_WUBI_DICT and XIME_WUBI_FREQ"]
fn real_wubi_dictionary_correction() {
    let Some(dict_path) = std::env::var_os("XIME_WUBI_DICT") else {
        return;
    };
    let dir = std::env::temp_dir().join("xime-wubi-correction");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&dict_path, dir.join("wubi86.dict.yaml")).unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("wubi86.dict.yaml")],
        &dir.join("wubi86.table.bin"),
        &dir.join("wubi86.prism.bin"),
    )
    .unwrap();
    std::fs::write(
        dir.join("wubi86.schema.yaml"),
        "schema:\n  schema_id: wubi86\nengine:\n  translators:\n    - correction_translator\ntranslator:\n  dictionary: wubi86\ncorrection:\n  enable: true\n  margin: 0.0\n  max_candidates: 5\n",
    )
    .unwrap();
    let mut api = XimeApi::new();
    if let Some(freq) = std::env::var_os("XIME_WUBI_FREQ") {
        api.set_correction_model_paths(Some(freq.into()), None);
    }
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86"));
    api.set_correction_taps(
        id,
        vec![
            plugin_correction::scoring::TapInfo {
                letter: 'a',
                off_x: 0.0,
                off_y: 0.0,
                has_offset: true,
            },
            plugin_correction::scoring::TapInfo {
                letter: 's',
                off_x: -0.6,
                off_y: 0.0,
                has_offset: true,
            },
        ],
    );
    api.set_input(id, "as");
    let candidates = api.get_context(id).unwrap().candidates;
    eprintln!("wubi correction candidates={candidates:?}");
    api.set_correction_enabled(id, true);
    api.set_input(id, "as");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.iter().any(|text| text == "式"), "{candidates:?}");
    assert!(
        api.candidate_types(id)
            .unwrap()
            .iter()
            .any(|kind| kind == "correction"),
        "missing correction candidates"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires XIME_WUBI_DICT"]
fn real_wubi_reverse_lookup() {
    let Some(dict_path) = std::env::var_os("XIME_WUBI_DICT") else {
        return;
    };
    let dir = std::env::temp_dir().join("xime-wubi-reverse");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(&dict_path, dir.join("wubi86.dict.yaml")).unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("wubi86.dict.yaml")],
        &dir.join("wubi86.table.bin"),
        &dir.join("wubi86.prism.bin"),
    )
    .unwrap();
    let api = XimeApi::new();
    assert!(api.compile_reverse_dictionary("wubi86", &dir).unwrap());
    let reverse = storage::reverse::ReverseDb::load(dir.join("wubi86.reverse.bin")).unwrap();
    let code = reverse.lookup("式").unwrap_or_default();
    eprintln!("reverse 式 = {code}");
    assert!(code.split_whitespace().any(|part| part == "aa"), "{code}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires XIME_WUBI_ASSETS pointing at app/src/main/assets/rime"]
fn real_wubi_schema_switches_and_translates() {
    let Some(assets) = std::env::var_os("XIME_WUBI_ASSETS") else {
        return;
    };
    let assets = std::path::PathBuf::from(assets);
    let dir = std::env::temp_dir().join("xime-wubi-schema");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "wubi86.schema.yaml",
        "wubi86.dict.yaml",
        "symbols.yaml",
        "default.yaml",
    ] {
        std::fs::copy(assets.join(name), dir.join(name)).unwrap();
    }
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("wubi86.dict.yaml")],
        &dir.join("wubi86.table.bin"),
        &dir.join("wubi86.prism.bin"),
    )
    .unwrap();
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86"));
    api.set_input(id, "aa");
    let candidates = api.get_context(id).unwrap().candidates;
    eprintln!("wubi schema candidates={candidates:?}");
    assert!(candidates.iter().any(|text| text == "式"), "{candidates:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires XIME_WUBI_ASSETS and XIME_WUBI_FREQ"]
fn real_wubi_schema_with_correction_patch() {
    let (Some(assets), Some(freq)) = (
        std::env::var_os("XIME_WUBI_ASSETS"),
        std::env::var_os("XIME_WUBI_FREQ"),
    ) else {
        return;
    };
    let assets = std::path::PathBuf::from(assets);
    let dir = std::env::temp_dir().join("xime-wubi-schema-correction");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for name in [
        "wubi86.schema.yaml",
        "wubi86.dict.yaml",
        "symbols.yaml",
        "default.yaml",
    ] {
        std::fs::copy(assets.join(name), dir.join(name)).unwrap();
    }
    std::fs::write(
        dir.join("wubi86.custom.yaml"),
        "patch:\n  \"engine/translators/@before 0\": correction_translator\n  \"correction/enable\": true\n  \"correction/margin\": 0.0\n  \"correction/patch_version\": 2\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("wubi86.dict.yaml")],
        &dir.join("wubi86.table.bin"),
        &dir.join("wubi86.prism.bin"),
    )
    .unwrap();
    let mut api = XimeApi::new();
    api.set_correction_model_paths(Some(freq.into()), None);
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86"));
    api.set_correction_taps(
        id,
        vec![
            plugin_correction::scoring::TapInfo {
                letter: 'a',
                off_x: 0.0,
                off_y: 0.0,
                has_offset: true,
            },
            plugin_correction::scoring::TapInfo {
                letter: 's',
                off_x: -0.6,
                off_y: 0.0,
                has_offset: true,
            },
        ],
    );
    api.set_input(id, "as");
    let candidates = api.get_context(id).unwrap().candidates;
    eprintln!("real wubi correction={candidates:?}");
    api.set_correction_enabled(id, true);
    api.set_input(id, "as");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.iter().any(|text| text == "式"), "{candidates:?}");
    assert!(
        api.candidate_types(id)
            .unwrap()
            .iter()
            .any(|kind| kind == "correction"),
        "missing correction"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires XIME_WUBI_DICT"]
fn real_wubi_lua_reverse_lookup() {
    let Some(dict_path) = std::env::var_os("XIME_WUBI_DICT") else {
        return;
    };
    let dir = std::env::temp_dir().join("xime-wubi-lua-reverse");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::copy(&dict_path, dir.join("wubi86.dict.yaml")).unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("wubi86.dict.yaml")],
        &dir.join("wubi86.table.bin"),
        &dir.join("wubi86.prism.bin"),
    )
    .unwrap();
    let db = storage::reverse::ReverseDb::build(
        &["aa".to_string()],
        &[storage::reverse::ReverseEntry {
            text: "式".into(),
            syllable_id: 0,
            weight: 1.0,
        }],
        &std::collections::BTreeMap::new(),
        0,
    )
    .unwrap();
    db.save(dir.join("wubi86.reverse.bin")).unwrap();
    std::fs::write(
        dir.join("lua/reverse_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local rl = ReverseLookup("wubi86")
  yield(Candidate("rev", 0, #env.engine.context.input, rl:lookup("式") or "", ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("wubi86.schema.yaml"),
        "schema:\n  schema_id: wubi86\nengine:\n  filters:\n    - lua_filter@*reverse_filter\ntranslator:\n  dictionary: wubi86\n",
    )
    .unwrap();
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "wubi86"));
    api.set_input(id, "aa");
    let candidates = api.get_context(id).unwrap().candidates;
    eprintln!("lua reverse={candidates:?}");
    assert!(
        candidates.iter().any(|text| text.contains("aa")),
        "{candidates:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
