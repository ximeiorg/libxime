//! W3.9 万象 Lua 高级脚本端到端兼容回归。
//!
//! 需要 `WANXIANG_LUA` 指向 `rime-wanxiang-base/lua`；未设置时跳过。
mod common;

use std::path::{Path, PathBuf};

use api::XimeApi;

fn wanxiang_lua_dir() -> Option<PathBuf> {
    let source = PathBuf::from(std::env::var_os("WANXIANG_LUA")?);
    if source.file_name().and_then(|name| name.to_str()) == Some("lua") {
        Some(source)
    } else {
        Some(source.join("lua"))
    }
}

fn fixture(tag: &str) -> Option<(PathBuf, XimeApi, u64)> {
    let source = wanxiang_lua_dir()?;
    let dir = std::env::temp_dir().join(format!("xime-wx-compat-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("build")).unwrap();
    common::link_dir(&source, &dir.join("lua")).unwrap();
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    Some((dir, api, id))
}

fn write_dict(dir: &Path, name: &str, body: &str) {
    let path = dir.join(format!("{name}.dict.yaml"));
    std::fs::write(
        &path,
        format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n{body}"),
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&path],
        &dir.join(format!("{name}.table.bin")),
        &dir.join(format!("{name}.prism.bin")),
    )
    .unwrap();
}

fn write_reverse(dir: &Path, name: &str, entries: &[(&str, &str)]) {
    let syllables = entries
        .iter()
        .map(|(code, _)| code.to_string())
        .collect::<Vec<_>>();
    let reverse_entries = entries
        .iter()
        .enumerate()
        .map(|(index, (_, text))| storage::reverse::ReverseEntry {
            text: text.to_string(),
            syllable_id: index as i32,
            weight: 1.0,
        })
        .collect::<Vec<_>>();
    let db = storage::reverse::ReverseDb::build(
        &syllables,
        &reverse_entries,
        &std::collections::BTreeMap::new(),
        0,
    )
    .unwrap();
    db.save(dir.join(format!("{name}.reverse.bin"))).unwrap();
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn key_binder_custom_match_and_send_sequence() {
    let Some((dir, mut api, id)) = fixture("key-binder") else {
        return;
    };
    write_dict(&dir, "test", "你\tni\t10\n");
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - lua_processor@*wanxiang.key_binder
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - script_translator
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
translator:
  dictionary: test
key_binder:
  bindings:
    - match: "^ni$"
      accept: "Control+j"
      send_sequence: "{option:probe=true}"
    - match: "^ni$"
      accept: "Control+k"
      send_sequence: "a"
"#,
    )
    .unwrap();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert_eq!(api.input(id).as_deref(), Some("ni"));
    assert!(api.process_key(id, 'j' as u32, 4));
    assert!(api.get_option("probe"));
    assert!(api.process_key(id, 'k' as u32, 4));
    assert_eq!(api.input(id).as_deref(), Some("nia"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn charset_filter_reads_config_rules() {
    let Some((dir, mut api, id)) = fixture("charset") else {
        return;
    };
    write_dict(&dir, "test", "你\tni\t10\n㐀\ta\t20\n");
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  segmentors:
    - abc_segmentor
  translators:
    - script_translator
  filters:
    - lua_filter@*wanxiang.charset_filter
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
translator:
  dictionary: test
charset_filter:
  - option: true
    base: a
    addlist: []
    blacklist: []
"#,
    )
    .unwrap();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert_eq!(
        api.get_context(id)
            .unwrap()
            .candidates
            .first()
            .map(String::as_str),
        Some("你")
    );
    api.set_input(id, "a");
    let blocked = api.get_context(id).unwrap().candidates;
    assert!(
        !blocked.iter().any(|text| text == "㐀"),
        "ext-a should be filtered by base a: {blocked:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn super_tips_updates_segment_prompt() {
    let Some((dir, mut api, id)) = fixture("tips") else {
        return;
    };
    std::fs::write(dir.join("tips_show.txt"), "提示内容：你好\tnihao\n").unwrap();
    write_dict(&dir, "test", "你好\tnihao\t10\n");
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - lua_processor@*wanxiang.super_tips
    - ascii_composer
    - speller
    - selector
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - script_translator
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
translator:
  dictionary: test
super_tips:
  tips_key: "comma"
  files:
    - tips_show.txt
  disabled_types: []
"#,
    )
    .unwrap();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("super_tips", true);
    api.set_input(id, "nihao");
    let context = api.get_context(id).unwrap();
    assert!(
        context.preedit.contains("〔提示内容：你好〕"),
        "preedit={:?} candidates={:?}",
        context.preedit,
        context.candidates
    );
    assert!(api.process_key(id, ',' as u32, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "你好");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn date_translator_uses_local_timezone() {
    let Some((dir, mut api, id)) = fixture("date") else {
        return;
    };
    write_dict(&dir, "test", "你\tni\t10\n");
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  segmentors:
    - abc_segmentor
  translators:
    - lua_translator@*wanxiang.shijian
    - script_translator
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
translator:
  dictionary: test
key_binder:
  shijian_keys: ["/", "o"]
date_formats:
  - "Y-m-d"
"#,
    )
    .unwrap();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "orq");
    let candidates = api.get_context(id).unwrap().candidates;
    let today = {
        let output = std::process::Command::new("date")
            .arg("+%Y-%m-%d")
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    assert!(
        candidates.iter().any(|text| text == &today),
        "expected today {today:?}, got {candidates:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn super_lookup_auxiliary_code_filters_and_ranks() {
    let Some((dir, mut api, id)) = fixture("lookup") else {
        return;
    };
    write_dict(&dir, "test", "你\tni\t10\n泥\tni\t5\n");
    write_reverse(&dir, "test", &[("ni", "你"), ("ni", "泥")]);
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  segmentors:
    - abc_segmentor
  translators:
    - script_translator
  filters:
    - lua_filter@*wanxiang.super_lookup
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz`'
  delimiter: " '"
translator:
  dictionary: test
wanxiang_lookup:
  tags: [abc]
  key: "`"
  lookup: [test]
  data_source: [db]
  enable_tone: false
  enable_direct: true
"#,
    )
    .unwrap();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni`ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(
        candidates.iter().any(|text| text == "你"),
        "auxiliary code query should keep 你: {candidates:?}"
    );
    api.set_input(id, "ni`zz");
    let filtered = api.get_context(id).unwrap().candidates;
    assert!(
        !filtered.iter().any(|text| text == "你"),
        "non-matching auxiliary code should drop 你: {filtered:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn super_sequence_manual_ordering_persists_in_userdb() {
    let Some((dir, mut api, id)) = fixture("sequence") else {
        return;
    };
    write_dict(&dir, "test", "你\tni\t10\n泥\tni\t8\n拟\tni\t5\n");
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - lua_processor@*wanxiang.super_sequence*P
    - ascii_composer
    - key_binder
    - speller
    - selector
    - navigator
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - script_translator
  filters:
    - lua_filter@*wanxiang.super_sequence*F
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
translator:
  dictionary: test
  enable_user_dict: true
super_sequence:
  db_name: "sequence"
  up: "Control+j"
  down: "Control+k"
  reset: "Control+l"
  pin: "Control+p"
"#,
    )
    .unwrap();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let before = api.get_context(id).unwrap().candidates;
    assert_eq!(before.first().map(String::as_str), Some("你"), "{before:?}");
    assert!(api.highlight_candidate(id, 1));
    assert!(api.process_key(id, 'k' as u32, 4));
    let after = api.get_context(id).unwrap().candidates;
    assert_eq!(
        after.iter().take(3).cloned().collect::<Vec<_>>(),
        vec!["你".to_string(), "拟".to_string(), "泥".to_string()],
        "manual reorder should move highlighted 泥 down: {after:?}"
    );
    api.set_input(id, "n");
    api.set_input(id, "ni");
    let reloaded = api.get_context(id).unwrap().candidates;
    assert_eq!(
        reloaded.get(2).map(String::as_str),
        Some("泥"),
        "{reloaded:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn auto_phrase_filter_loads_and_passes_candidates() {
    let Some((dir, mut api, id)) = fixture("auto-phrase") else {
        return;
    };
    write_dict(&dir, "test", "你\tni\t10\n好\thao\t10\n");
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - ascii_composer
    - key_binder
    - speller
    - selector
    - navigator
    - fluid_editor
  segmentors:
    - abc_segmentor
  translators:
    - script_translator
  filters:
    - lua_filter@*wanxiang.auto_phrase
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
  delimiter: "'"
translator:
  dictionary: test
  enable_user_dict: true
  spelling_hints: 30
  always_show_comments: true
add_user_dict:
  enable_auto_phrase: true
  enable_user_dict: true
  dictionary: test
wanxiang_english:
  dictionary: test
"#,
    )
    .unwrap();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni'hao");
    let context = api.get_context(id).unwrap();
    assert!(
        !context.candidates.is_empty(),
        "expected candidates for ni'hao: {context:?}"
    );
    api.set_input(id, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn user_predict_learns_and_shows_prediction_panel() {
    let Some(source) = wanxiang_lua_dir() else {
        return;
    };
    if !source.join("wanxiang/user_predict.lua").is_file() {
        eprintln!("skip: wanxiang package has no user_predict.lua");
        return;
    }
    let Some((dir, mut api, id)) = fixture("user-predict") else {
        return;
    };
    write_dict(&dir, "test", "你\tni\t10\n好\thao\t10\n");
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - lua_processor@*wanxiang.user_predict*P
    - ascii_composer
    - key_binder
    - speller
    - selector
    - navigator
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - lua_translator@*wanxiang.user_predict*T
    - script_translator
  filters:
    - lua_filter@*wanxiang.user_predict*F
speller:
  alphabet: abcdefghijklmnopqrstuvwxyz
translator:
  dictionary: test
user_predict:
  db_name: "predict"
  context_timeout: 5000
  max_candidates: 5
  max_predictions: 3
  max_context_length: 8
  terminal_symbols: "，。？！～"
  terminal_particles: "吧呢吗啦嘛呀"
"#,
    )
    .unwrap();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("user_predict_post", true);
    for _ in 0..2 {
        api.set_input(id, "ni");
        assert!(api.select_candidate(id, 0));
        assert_eq!(api.get_context(id).unwrap().committed_text, "你");
    }
    api.set_input(id, "ni");
    assert!(api.select_candidate(id, 0));
    let context = api.get_context(id).unwrap();
    assert_eq!(
        api.candidate_types(id).as_deref(),
        Some(&["predict".to_string()][..]),
        "{context:?}"
    );
    assert_eq!(context.candidates, vec!["你".to_string()]);
    assert_eq!(
        api.get_property(id, "wanxiang.user_predict.session")
            .as_deref(),
        Some("1")
    );
    let _ = std::fs::remove_dir_all(dir);
}
