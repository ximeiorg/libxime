mod common;
use api::XimeApi;

#[test]
fn create_and_destroy_session() {
    let mut api = XimeApi::new();
    let id = api.create_session();
    assert_ne!(id, 0);
    assert!(api.get_context(id).is_some());
    assert!(api.destroy_session(id));
    assert!(api.get_context(id).is_none());
    assert!(!api.destroy_session(id));
}

#[test]
fn empty_session_context_and_status() {
    let mut api = XimeApi::new();
    let id = api.create_session();
    let context = api.get_context(id).unwrap();
    assert!(context.candidates.is_empty());
    assert!(!context.has_menu);
    let status = api.get_status(id).unwrap();
    assert!(!status.is_composing);
    assert!(api.set_input(id, "ni"));
    assert!(api.get_status(id).unwrap().is_composing);
}

#[test]
fn process_key_and_commit() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    assert!(api.process_key(id, u32::from(b'n'), 0));
    assert!(api.process_key(id, u32::from(b'i'), 0));
    assert_eq!(api.get_context(id).unwrap().composition, "ni");
    assert_eq!(api.commit(id).as_deref(), Some("ni"));
    assert!(!api.get_context(id).unwrap().has_menu);
}

#[test]
fn backspace_removes_last_character() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "nihao");
    assert!(api.process_key(id, 0xff08, 0));
    assert_eq!(api.get_context(id).unwrap().composition, "niha");
}

#[test]
fn user_dictionary_export_import_file() {
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "ni \t你\tc=1 d=0.5 t=0\n");
    let path = std::env::temp_dir().join(format!("xime-userdict-{}.txt", std::process::id()));
    let count = api.export_user_dict("test", &path).unwrap();
    assert_eq!(count, 1);
    let exported = std::fs::read_to_string(&path).unwrap();
    assert!(exported.starts_with("# Rime user dictionary export"));
    assert!(exported.contains("你\tni\t1"));
    let mut other = api::XimeApi::new();
    assert_eq!(other.import_user_dict_file("test", &path).unwrap(), 1);
    assert_eq!(other.read_user_dict_text("test").lines().count(), 1);
    let _ = std::fs::remove_file(path);
}

#[test]
fn user_config_string_and_bool() {
    let mut api = api::XimeApi::new();
    assert!(api.set_user_config_string("key", "value"));
    assert_eq!(api.get_user_config_string("key"), Some("value"));
    assert_eq!(api.get_user_config_string("missing"), None);
    assert!(api.set_user_config_bool("flag", true));
    assert_eq!(api.get_user_config_bool("flag"), Some(true));
    assert_eq!(api.get_user_config_bool("key"), None);
}

#[test]
fn user_config_persists_to_disk() {
    let mut api = api::XimeApi::new();
    api.set_user_config_string("key", "value");
    api.set_user_config_bool("flag", true);
    let path = std::env::temp_dir().join(format!("xime-config-{}.txt", std::process::id()));
    api.save_user_config(&path).unwrap();
    let mut other = api::XimeApi::new();
    assert_eq!(other.load_user_config(&path).unwrap(), 2);
    assert_eq!(other.get_user_config_string("key"), Some("value"));
    assert_eq!(other.get_user_config_bool("flag"), Some(true));
    let _ = std::fs::remove_file(path);
}

#[test]
fn commit_is_reported_in_context() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "ni");
    assert_eq!(api.commit(id).as_deref(), Some("ni"));
    assert_eq!(api.get_context(id).unwrap().committed_text, "ni");
}

#[test]
fn deploy_scans_schemas_and_writes_manifest() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("xime.schema.yaml"), "schema:").unwrap();
    std::fs::write(dir.join("t9.schema.yaml"), "schema:").unwrap();
    let api = api::XimeApi::new();
    assert_eq!(api.deploy(&dir).unwrap(), 2);
    let manifest = std::fs::read_to_string(dir.join("xime_deploy_manifest.txt")).unwrap();
    assert!(manifest.contains("xime"));
    assert!(manifest.contains("t9"));
    assert!(!dir.join(".xime_deployed").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn validate_config_file_accepts_yaml_and_rejects_garbage() {
    let api = api::XimeApi::new();
    let dir = std::env::temp_dir().join(format!("xime-config-validate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let valid = dir.join("valid.yaml");
    std::fs::write(&valid, "schema:\n  schema_id: test\n").unwrap();
    assert!(api.validate_config_file(&valid));
    let invalid = dir.join("invalid.yaml");
    std::fs::write(&invalid, "[unclosed\n").unwrap();
    assert!(!api.validate_config_file(&invalid));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_schema_compiles_declared_dictionary() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-schema-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: testdict\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("testdict.dict.yaml"),
        "---\nname: testdict\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    assert!(dir.join("testdict.table.bin").is_file());
    assert!(dir.join("testdict.prism.bin").is_file());
    assert!(dir.join("testdict.reverse.bin").is_file());
    // 用 schema 文件 CRC 判断 prism 是否过期。
    let prism = std::fs::read(dir.join("testdict.prism.bin")).unwrap();
    let expected = dict::dictionary::checksum_file(&dir.join("xime.schema.yaml")).unwrap();
    assert_eq!(
        u32::from_le_bytes(prism[36..40].try_into().unwrap()),
        expected
    );
    // reverse.bin 必须记录 table 的 dict checksum，才能判断是否过期。
    let table = std::fs::read(dir.join("testdict.table.bin")).unwrap();
    let reverse = std::fs::read(dir.join("testdict.reverse.bin")).unwrap();
    assert_eq!(
        u32::from_le_bytes(reverse[32..36].try_into().unwrap()),
        u32::from_le_bytes(table[32..36].try_into().unwrap())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn history_translator_returns_recent_commits() {
    let dir = std::env::temp_dir().join(format!("xime-history-translator-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - history_translator\nhistory:\n  input: hist\n  size: 3\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.commit_text(id, "你好");
    api.set_input(id, "hist");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.first().map(String::as_str), Some("你好"));
    assert_eq!(api.candidate_types(id).unwrap()[0], "phrase");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn encoder_builds_phrase_from_commit_history() {
    let dir = std::env::temp_dir().join(format!("xime-encode-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n  enable_encoder: true\n  encode_commit_history: true\n  max_phrase_length: 5\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n你好\tni hao\t8\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(api.compile_reverse_dictionary("test", &dir).unwrap());
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.commit_text_typed(id, "你", "table");
    api.commit_text_typed(id, "好", "table");
    let words = api.user_dict("test").lookup_words("ni hao", false);
    assert!(words.iter().any(|entry| entry.text == "你好"), "{words:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn correction_respects_tags() {
    let dir = std::env::temp_dir().join(format!("xime-correction-tags-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\n  translators:\n    - correction_translator\ntranslator:\n  dictionary: test\ncorrection:\n  enable: true\n  margin: 0.0\n  tags: [xyz]\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n诺\tno\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let delta = plugin_correction::geometry::delta_of(8, 14);
    api.set_correction_taps(
        id,
        vec![
            plugin_correction::scoring::TapInfo {
                letter: 'n',
                off_x: 0.0,
                off_y: 0.0,
                has_offset: true,
            },
            plugin_correction::scoring::TapInfo {
                letter: 'i',
                off_x: delta.dx * 0.8,
                off_y: delta.dy * 0.8,
                has_offset: true,
            },
        ],
    );
    api.set_correction_enabled(id, true);
    api.set_input(id, "ni");
    let types = api.candidate_types(id).unwrap();
    assert!(!types.iter().any(|kind| kind == "correction"), "{types:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn synthetic_correction_candidate_has_comment() {
    let dir =
        std::env::temp_dir().join(format!("xime-correction-synthetic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - correction_translator\ntranslator:\n  dictionary: test\ncorrection:\n  enable: true\n  margin: 0.0\n  min_frac_word: 0.0\n  min_frac_prefix: 0.0\n  max_candidates: 5\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n诺\tno\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let delta = plugin_correction::geometry::delta_of(8, 14);
    api.set_correction_taps(
        id,
        vec![
            plugin_correction::scoring::TapInfo {
                letter: 'n',
                off_x: 0.0,
                off_y: 0.0,
                has_offset: true,
            },
            plugin_correction::scoring::TapInfo {
                letter: 'i',
                off_x: delta.dx * 0.8,
                off_y: delta.dy * 0.8,
                has_offset: true,
            },
        ],
    );
    api.set_correction_enabled(id, true);
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    let position = context
        .candidates
        .iter()
        .position(|text| text == "诺")
        .unwrap_or_else(|| panic!("missing correction candidate: {:?}", context.candidates));
    assert_eq!(
        context.candidate_comments[position], "纠错",
        "{:?}",
        context.candidate_comments
    );
    assert_eq!(api.candidate_types(id).unwrap()[position], "correction");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn correction_requires_host_side_channel_enabled() {
    // C++ CorrectionPriors 的 enabled 门控：schema correction/enable 之外，
    // 宿主侧信道（nativeSetEnabled）也必须开启，同一组 taps 才产出纠错候选。
    let dir = std::env::temp_dir().join(format!("xime-correction-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - correction_translator\ntranslator:\n  dictionary: test\ncorrection:\n  enable: true\n  margin: 0.0\n  min_frac_word: 0.0\n  min_frac_prefix: 0.0\n  max_candidates: 5\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n诺\tno\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let delta = plugin_correction::geometry::delta_of(8, 14);
    api.set_correction_taps(
        id,
        vec![
            plugin_correction::scoring::TapInfo {
                letter: 'n',
                off_x: 0.0,
                off_y: 0.0,
                has_offset: true,
            },
            plugin_correction::scoring::TapInfo {
                letter: 'i',
                off_x: delta.dx * 0.8,
                off_y: delta.dy * 0.8,
                has_offset: true,
            },
        ],
    );
    api.set_input(id, "ni");
    let types = api.candidate_types(id).unwrap();
    assert!(
        !types.iter().any(|kind| kind == "correction"),
        "priors off should not produce correction candidates: {types:?}"
    );
    api.set_correction_enabled(id, true);
    api.set_input(id, "");
    api.set_input(id, "ni");
    let types = api.candidate_types(id).unwrap();
    assert!(
        types.iter().any(|kind| kind == "correction"),
        "missing correction candidates after enabling: {types:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unity_table_encoder_learns_phrase_from_reverse_code() {
    let dir = std::env::temp_dir().join(format!("xime-unity-encoder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n  enable_encoder: true\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n你好\tni hao\t8\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(api.compile_reverse_dictionary("test", &dir).unwrap());
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.add_candidate(id, "你好");
    assert!(api.select_candidate(id, 0));
    assert!(api.flush_user_dict(id));
    let words = api.user_dict("test").lookup_words("ni hao", false);
    assert!(words.iter().any(|entry| entry.text == "你好"), "{words:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_list_translator_lists_and_selects_schemas() {
    let dir = std::env::temp_dir().join(format!("xime-schema-list-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("a.schema.yaml"),
        "schema:\n  schema_id: a\n  name: 甲\nengine:\n  translators:\n    - schema_list_translator\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("b.schema.yaml"),
        "schema:\n  schema_id: b\n  name: 乙\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "a"));
    api.set_input(id, "");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates, vec!["甲".to_string(), "乙".to_string()]);
    assert_eq!(
        context.candidate_comments.first().map(String::as_str),
        Some("✓")
    );
    assert!(api.select_candidate(id, 1));
    assert_eq!(api.get_status(id).unwrap().schema_id, "b");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switch_translator_lists_and_toggles_options() {
    let dir = std::env::temp_dir().join(format!("xime-switch-translator-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - switch_translator\nswitches:\n  - name: ascii_mode\n    states: [中, 西]\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates, vec!["中".to_string()]);
    assert_eq!(
        context.candidate_comments.first().map(String::as_str),
        Some("→ 西")
    );
    assert!(api.select_candidate(id, 0));
    assert!(api.get_option("ascii_mode"));
    api.set_input(id, "");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.first().map(String::as_str), Some("西"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn echo_translator_returns_raw_input_when_empty() {
    let dir = std::env::temp_dir().join(format!("xime-echo-translator-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - echo_translator\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "abc");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates, vec!["abc".to_string()]);
    assert_eq!(api.candidate_types(id).unwrap()[0], "raw");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reverse_lookup_applies_comment_format() {
    let dir = std::env::temp_dir().join(format!("xime-reverse-format-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\n  translators:\n    - reverse_lookup_translator\nabc_segmentor:\n  extra_tags: [reverse_lookup]\nreverse_lookup:\n  dictionary: test\n  target: translator\n  comment_format:\n    - \"xform/^ni$/ni-2/\"\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(api.compile_reverse_dictionary("test", &dir).unwrap());
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    assert!(
        context
            .candidate_comments
            .iter()
            .any(|comment| comment == "ni-2"),
        "{:?}",
        context.candidate_comments
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reverse_lookup_respects_tags() {
    let dir = std::env::temp_dir().join(format!("xime-reverse-tags-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\n  translators:\n    - reverse_lookup_translator\n  filters:\n    - uniquifier\nabc_segmentor:\n  extra_tags: [reverse_lookup]\nreverse_lookup:\n  dictionary: test\n  target: translator\n  tags: [reverse_lookup]\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(api.compile_reverse_dictionary("test", &dir).unwrap());
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let types = api.candidate_types(id).unwrap();
    // 段带触发标签（`abc_segmentor` 的 `extra_tags`）时产出
    // `reverse_lookup` 候选。参考实现实跑同一 schema 确认候选为
    // 「你 / reverse_lookup」。W1.7 起反查翻译器挂进引擎组件链，不再由
    // Session 手工插入（原先插入的候选会被引擎段菜单覆盖）。
    assert!(
        types.iter().any(|kind| kind == "reverse_lookup"),
        "{types:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reverse_lookup_filter_annotates_existing_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-reverse-filter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - reverse_lookup_filter\nreverse_lookup_filter:\n  target: translator\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(api.compile_reverse_dictionary("test", &dir).unwrap());
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    let comment = context
        .candidate_comments
        .first()
        .cloned()
        .unwrap_or_default();
    assert!(comment.contains("ni"), "{comment}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reverse_lookup_candidate_uses_input_as_preedit() {
    // W1.7：反查翻译器挂进引擎组件链后，候选 preedit 是原输入
    // preedit 是原输入，不是候选文本。
    let dir = std::env::temp_dir().join(format!("xime-reverse-preedit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\n  translators:\n    - reverse_lookup_translator\nabc_segmentor:\n  extra_tags: [reverse_lookup]\nreverse_lookup:\n  dictionary: test\n  target: translator\n  tags: [reverse_lookup]\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(api.compile_reverse_dictionary("test", &dir).unwrap());
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.first().map(String::as_str), Some("你"));
    // preedit 是输入串本身，不是候选文本。
    assert_eq!(
        context.candidate_preedits.first().map(String::as_str),
        Some("ni"),
        "{:?}",
        context.candidate_preedits
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reverse_lookup_translator_adds_code_comments() {
    let dir = std::env::temp_dir().join(format!("xime-reverse-lookup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\n  translators:\n    - reverse_lookup_translator\nabc_segmentor:\n  extra_tags: [reverse_lookup]\nreverse_lookup:\n  dictionary: test\n  target: translator\n\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(api.compile_reverse_dictionary("test", &dir).unwrap());
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.first().map(String::as_str), Some("你"));
    // 反查候选排在系统精确候选之后，注释可能出现在后续候选上。
    assert!(
        context
            .candidate_comments
            .iter()
            .any(|comment| comment == "ni"),
        "{:?}",
        context.candidate_comments
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reverse_dictionary_includes_multi_syllable_phrases() {
    let dir = std::env::temp_dir().join(format!("xime-reverse-phrase-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: testdict\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("testdict.dict.yaml"),
        "---\nname: testdict\nversion: \"1\"\nsort: original\n...\n你\tni\t100\n你好\tni hao\t80\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let reverse = storage::reverse::ReverseDb::load(dir.join("testdict.reverse.bin")).unwrap();
    assert_eq!(reverse.lookup("你").as_deref(), Some("ni"));
    assert_eq!(reverse.lookup("你好").as_deref(), Some("ni hao"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_schema_compiles_dependencies() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-dep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  dependencies:\n    - depdict\ntranslator:\n  dictionary: testdict\n",
    )
    .unwrap();
    for name in ["testdict", "depdict"] {
        std::fs::write(
            dir.join(format!("{name}.dict.yaml")),
            format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n"),
        )
        .unwrap();
    }
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    assert!(dir.join("testdict.table.bin").is_file());
    assert!(dir.join("depdict.table.bin").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_schema_applies_custom_patch() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-patch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: base\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.custom.yaml"),
        "patch:\n  translator/dictionary: patched\n",
    )
    .unwrap();
    for name in ["base", "patched"] {
        std::fs::write(
            dir.join(format!("{name}.dict.yaml")),
            format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n"),
        )
        .unwrap();
    }
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    assert!(dir.join("patched.table.bin").is_file());
    assert!(!dir.join("base.table.bin").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_schema_resolves_include() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-include-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  __include: dict_include:/\n",
    )
    .unwrap();
    std::fs::write(dir.join("dict_include.yaml"), "dictionary: incdict\n").unwrap();
    std::fs::write(
        dir.join("incdict.dict.yaml"),
        "---\nname: incdict\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    assert!(dir.join("incdict.table.bin").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_schema_applies_append_patch() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-append-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  dependencies:\n    - base\ntranslator:\n  dictionary: main\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.custom.yaml"),
        "patch:\n  +schema/dependencies: extra\n",
    )
    .unwrap();
    for name in ["main", "base", "extra"] {
        std::fs::write(
            dir.join(format!("{name}.dict.yaml")),
            format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n"),
        )
        .unwrap();
    }
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    assert!(dir.join("main.table.bin").is_file());
    assert!(dir.join("base.table.bin").is_file());
    assert!(dir.join("extra.table.bin").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn options_are_per_engine_and_default_false() {
    let mut api = api::XimeApi::new();
    assert!(!api.get_option("ascii_mode"));
    api.set_option("ascii_mode", true);
    assert!(api.get_option("ascii_mode"));
    api.set_option("ascii_mode", false);
    assert!(!api.get_option("ascii_mode"));
}

#[test]
fn deploy_schema_keeps_matching_prebuilt_table() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-prebuilt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: prebuilt\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("prebuilt.dict.yaml"),
        "---\nname: prebuilt\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let table_path = dir.join("prebuilt.table.bin");
    let table = std::fs::read(&table_path).unwrap();
    // 重新落一次产物把 mtime 拨到最新，再部署：校验和一致才复用，不重编。
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&table_path, &table).unwrap();
    let modified = std::fs::metadata(&table_path).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    assert_eq!(std::fs::read(&table_path).unwrap(), table);
    assert_eq!(
        std::fs::metadata(&table_path).unwrap().modified().unwrap(),
        modified
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_schema_builds_reverse_stems() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-stems-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: stemdict\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("stemdict.dict.yaml"),
        "---\nname: stemdict\nversion: \"1\"\nsort: original\ncolumns:\n  - text\n  - code\n  - weight\n  - stem\n...\n你好\tni hao\t10\tnh\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let reverse = storage::reverse::ReverseDb::load(dir.join("stemdict.reverse.bin")).unwrap();
    assert_eq!(reverse.lookup_stems("你好").as_deref(), Some("nh"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_schema_applies_suffix_append_patch() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-append2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  dependencies:\n    - base\ntranslator:\n  dictionary: main\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.custom.yaml"),
        "patch:\n  schema/dependencies/+: extra\n",
    )
    .unwrap();
    for name in ["main", "base", "extra"] {
        std::fs::write(
            dir.join(format!("{name}.dict.yaml")),
            format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n"),
        )
        .unwrap();
    }
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    assert!(dir.join("extra.table.bin").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn injected_candidates_can_be_selected() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "ni");
    assert!(api.add_candidate(id, "你"));
    assert!(api.add_candidate(id, "尼"));
    assert_eq!(api.get_context(id).unwrap().candidates, vec!["你", "尼"]);
    assert!(api.select_candidate(id, 1));
    assert_eq!(api.get_context(id).unwrap().committed_text, "尼");
    assert!(api.get_context(id).unwrap().composition.is_empty());
    assert!(!api.select_candidate(id, 5));
}

#[test]
fn candidate_comments_are_exposed() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "ni");
    api.add_candidate_with_comment(id, "你", "ni3");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates, vec!["你"]);
    assert_eq!(context.candidate_comments, vec!["ni3"]);
}

#[test]
fn page_candidates_follow_page_size_and_page_no() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    for text in ["一", "二", "三", "四", "五"] {
        api.add_candidate(id, text);
    }
    api.set_page_size(id, 2);
    assert_eq!(api.page_candidates(id), vec!["一", "二"]);
    assert!(api.page_down(id));
    assert_eq!(api.page_candidates(id), vec!["三", "四"]);
    assert!(api.page_down(id));
    assert_eq!(api.page_candidates(id), vec!["五"]);
    assert!(!api.page_down(id));
    assert!(api.page_up(id));
    assert_eq!(api.page_candidates(id), vec!["三", "四"]);
}

#[test]
fn commit_text_sets_committed_without_input() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "64");
    assert!(api.commit_text(id, "你"));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.committed_text, "你");
    assert!(context.composition.is_empty());
}

#[test]
fn page_pairs_carry_comments() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.add_candidate_with_comment(id, "你", "ni3");
    api.add_candidate_with_comment(id, "尼", "ni2");
    api.set_page_size(id, 1);
    assert_eq!(
        api.page_candidate_pairs(id),
        vec![("你".to_string(), "ni3".to_string())]
    );
    assert!(api.page_down(id));
    assert_eq!(
        api.page_candidate_pairs(id),
        vec![("尼".to_string(), "ni2".to_string())]
    );
}

#[test]
fn deployed_artifacts_keep_upstream_magic() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-magic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: magic\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("magic.dict.yaml"),
        "---\nname: magic\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let read = |name: &str| std::fs::read(dir.join(name)).unwrap();
    assert!(read("magic.table.bin").starts_with(b"Rime::Table/4.0"));
    assert!(read("magic.prism.bin").starts_with(b"Rime::Prism/5.0"));
    assert!(read("magic.reverse.bin").starts_with(b"Rime::Reverse/3.1"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_records_schema_compile_errors() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-err-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bad.schema.yaml"), "schema: [unclosed\n").unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("bad.schema.yaml"), &dir)
            .is_err(),
        "deploy_schema should fail for invalid schema"
    );
    assert_eq!(api.deploy(&dir).unwrap(), 1);
    let errors = std::fs::read_to_string(dir.join("xime_deploy_errors.txt")).unwrap();
    assert!(errors.contains("bad"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_schema_auto_encodes_without_code_column() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-auto-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  dependencies:\n    - chars\ntranslator:\n  dictionary: words\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("chars.dict.yaml"),
        "---\nname: chars\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("words.dict.yaml"),
        "---\nname: words\nversion: \"1\"\nsort: original\ncolumns:\n  - text\n  - weight\n...\n你好\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    assert!(dir.join("words.table.bin").is_file());
    let bytes = std::fs::read(dir.join("words.table.bin")).unwrap();
    assert!(bytes.len() > 64);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_warns_about_lua_components() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-lua-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("lua.schema.yaml"),
        "schema:\n  schema_id: lua\nengine:\n  filters:\n    - lua_filter@*corrector\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert_eq!(api.deploy(&dir).unwrap(), 1);
    let warnings = std::fs::read_to_string(dir.join("xime_deploy_warnings.txt")).unwrap();
    assert!(warnings.contains("lua_filter@*corrector"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_warns_about_empty_auto_encoded_table() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-empty-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: words\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("words.dict.yaml"),
        "---\nname: words\nversion: \"1\"\nsort: original\ncolumns:\n  - text\n  - weight\n...\n你好\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert_eq!(api.deploy(&dir).unwrap(), 1);
    let warnings = std::fs::read_to_string(dir.join("xime_deploy_warnings.txt")).unwrap();
    assert!(warnings.contains("table 为空"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switch_schema_status_uses_schema_name() {
    let dir = std::env::temp_dir().join(format!("xime-schema-name-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  name: 曦码\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let status = api.get_status(id).unwrap();
    assert_eq!(status.schema_id, "xime");
    assert_eq!(status.schema_name, "曦码");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn switch_schema_updates_status() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(api.get_status(id).unwrap().schema_id, "xime");
    assert_eq!(api.get_status(id).unwrap().schema_name, "xime?");
}

#[test]
fn switch_schema_loads_config_from_data_dir() {
    let dir = std::env::temp_dir().join(format!("xime-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  name: Xime\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(
        api.schema_string(id, "schema/name").as_deref(),
        Some("Xime")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switched_schema_translates_input_to_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-translate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    assert!(context.candidates.iter().any(|text| text == "你"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switched_schema_applies_opencc_simplifier() {
    let dir = std::env::temp_dir().join(format!("xime-simplify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    install_opencc(&dir);
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - script_translator\n  filters:\n    - simplifier\ntranslator:\n  dictionary: test\nsimplifier:\n  opencc_config: s2t.json\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n里\tli\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("simplification", true);
    api.set_input(id, "li");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.iter().any(|text| text == "裏"), "{candidates:?}");
    api.set_option("simplification", false);
    api.set_input(id, "li");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.iter().any(|text| text == "里"), "{candidates:?}");
    assert!(
        !candidates.iter().any(|text| text == "裏"),
        "{candidates:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lookup_text_uses_compiled_reverse_dictionary() {
    let dir = std::env::temp_dir().join(format!("xime-reverse-lookup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(api.lookup_text(id, "你").as_deref(), Some("ni"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn space_selects_first_candidate_and_escape_clears() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "ni");
    api.add_candidate(id, "你");
    assert!(api.process_key(id, 0x20, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "你");
    api.set_input(id, "hao");
    assert!(api.process_key(id, 0xff1b, 0));
    assert!(api.get_context(id).unwrap().composition.is_empty());
}

#[test]
fn page_and_global_selection_use_different_indices() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    for text in ["甲", "乙", "丙"] {
        api.add_candidate(id, text);
    }
    api.set_page_size(id, 2);
    assert!(api.page_down(id));
    assert!(api.select_candidate_on_page(id, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "丙");

    let id = api.create_session();
    for text in ["甲", "乙", "丙"] {
        api.add_candidate(id, text);
    }
    api.set_page_size(id, 2);
    assert!(api.page_down(id));
    assert!(api.select_candidate(id, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "甲");
}

#[test]
fn translated_candidates_are_paged() {
    let dir = std::env::temp_dir().join(format!("xime-page-translate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n你\tni\t30\n尼\tni\t20\n呢\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    api.set_page_size(id, 1);
    assert_eq!(api.page_candidates(id), vec!["你"]);
    assert!(api.page_down(id));
    assert_eq!(api.page_candidates(id), vec!["尼"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switch_schema_applies_menu_page_size() {
    let dir = std::env::temp_dir().join(format!("xime-page-size-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nmenu:\n  page_size: 2\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(api.page_size(id), Some(2));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deleting_candidates_updates_page() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    for text in ["甲", "乙", "丙"] {
        api.add_candidate(id, text);
    }
    assert!(api.delete_candidate(id, 1));
    assert_eq!(api.get_context(id).unwrap().candidates, vec!["甲", "丙"]);
    assert!(!api.delete_candidate(id, 9));
    api.set_page_size(id, 1);
    assert!(api.delete_candidate_on_page(id, 0));
    assert_eq!(api.page_candidates(id), vec!["丙"]);
}

#[test]
fn duplicate_dictionary_entries_are_unique() {
    let dir = std::env::temp_dir().join(format!("xime-unique-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert_eq!(candidates, vec!["你"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bypass_lookup_does_not_change_composition() {
    let dir = std::env::temp_dir().join(format!("xime-bypass-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(api.lookup(id, "ni"), vec!["你"]);
    assert!(api.get_context(id).unwrap().composition.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn user_dictionary_words_appear_as_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-user-candidate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "ni \t你\tc=3 d=1 t=1\n");
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(api.user_dict("test").lookup_words("ni", false).len(), 1);
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .iter()
            .any(|text| text == "你")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn selecting_candidate_updates_user_dictionary_commit_count() {
    let dir = std::env::temp_dir().join(format!("xime-user-commit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "ni \t你\tc=1 d=1 t=1\n");
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.select_candidate(id, 0));
    let entries = api.user_dict("test").lookup_words("ni", false);
    assert_eq!(entries[0].commit_count, 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn key_selection_learns_user_dictionary_entry() {
    let dir = std::env::temp_dir().join(format!("xime-key-learn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "ni \t你\tc=1 d=1 t=1\n");
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    // 空格经 ExpressEditor 选首个候选，走 Context 的 pending_commit 路径。
    assert!(api.process_key(id, 0x20, 0));
    let entries = api.user_dict("test").lookup_words("ni", false);
    assert_eq!(entries[0].commit_count, 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn user_dictionary_leveldb_roundtrip() {
    let dir = std::env::temp_dir().join(format!("xime-userdb-api-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "ni \t你\tc=1 d=0.5 t=0\n");
    assert!(api.sync_user_dict_to_leveldb("test", &dir));
    let mut db = dict::user_db::LevelDbUserDb::new(&dir).with_name("test");
    assert!(db.open());
    assert_eq!(db.meta_fetch("/db_name").as_deref(), Some("test"));
    assert_eq!(db.meta_fetch("/db_type").as_deref(), Some("userdb"));
    assert!(db.meta_fetch("/rime_version").is_some());
    db.close();
    let mut other = api::XimeApi::new();
    assert_eq!(other.load_user_dict_from_leveldb("test", &dir), 1);
    assert_eq!(
        other.user_dict("test").lookup_words("ni", false)[0].text,
        "你"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn selecting_candidate_persists_to_userdb_leveldb() {
    let dir = std::env::temp_dir().join(format!("xime-userdb-session-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let mut seed = dict::user_dictionary::UserDictionary::new();
    seed.add_raw("ni \t你", "c=1 d=0.5 t=0");
    let mut db = dict::user_db::LevelDbUserDb::new(dir.join("test.userdb"));
    seed.sync_to_leveldb(&mut db);
    db.close();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.select_candidate(id, 0));
    assert!(api.flush_user_dict(id));

    let mut db = dict::user_db::LevelDbUserDb::new(dir.join("test.userdb"));
    let mut loaded = dict::user_dictionary::UserDictionary::new();
    assert_eq!(loaded.load_from_leveldb(&mut db), 1);
    assert_eq!(loaded.lookup_words("ni", false)[0].commit_count, 2);
    db.close();
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn dependency_dictionaries_contribute_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-deps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  dependencies:\n    - dep\ntranslator:\n  dictionary: main\n",
    )
    .unwrap();
    for (name, text) in [("main", "你"), ("dep", "尼")] {
        let dict_yaml = dir.join(format!("{name}.dict.yaml"));
        std::fs::write(
            &dict_yaml,
            format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n{text}\tni\t10\n"),
        )
        .unwrap();
        dict::dictionary::DictCompiler::compile(
            &[&dict_yaml],
            &dir.join(format!("{name}.table.bin")),
            &dir.join(format!("{name}.prism.bin")),
        )
        .unwrap();
    }
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.contains(&"你".to_string()), "{candidates:?}");
    assert!(candidates.contains(&"尼".to_string()), "{candidates:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_reports_missing_dependency_dictionary() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-missing-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  dependencies:\n    - missing\ntranslator:\n  dictionary: main\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("main.dict.yaml"),
        "---\nname: main\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert_eq!(api.deploy(&dir).unwrap(), 1);
    let errors = std::fs::read_to_string(dir.join("xime_deploy_errors.txt")).unwrap();
    assert!(errors.contains("missing.dict.yaml"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deleting_candidate_marks_user_dictionary_entry_deleted() {
    let dir = std::env::temp_dir().join(format!("xime-user-delete-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "ni \t你\tc=1 d=1 t=1\n");
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.delete_candidate(id, 0));
    assert!(api.user_dict("test").lookup_words("ni", false).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn user_dictionary_completions_follow_exact_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-user-completion-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "nihao \t你好\tc=2 d=2 t=1\n");
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    let exact = candidates.iter().position(|text| text == "你").unwrap();
    let completion = candidates.iter().position(|text| text == "你好").unwrap();
    assert!(exact < completion, "{candidates:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn user_dictionary_candidates_are_prioritized() {
    let dir = std::env::temp_dir().join(format!("xime-user-priority-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "ni \t尼\tc=2 d=2 t=1\n");
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert_eq!(api.get_context(id).unwrap().candidates[0], "尼");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn bypass_lookup_includes_user_dictionary() {
    let dir = std::env::temp_dir().join(format!("xime-bypass-user-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.import_user_dict_text("test", "ni \t你\tc=1 d=1 t=1\n");
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(api.lookup(id, "ni"), vec!["你"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_lua_filter_rewrites_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-schema-lua-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/rewrite.lua"),
        r#"
local M = {}
function M.func(input, env)
  for cand in input:iter() do
    -- C++ `CandidateReg::set_text` 只对 SimpleCandidate 生效；Phrase 候选
    -- 改文本需要包一层 ShadowCandidate。
    yield(ShadowCandidate(cand, cand.type, cand.text .. "!", cand.comment))
  end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*rewrite\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert_eq!(api.get_context(id).unwrap().candidates[0], "你!");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_lua_translator_adds_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-schema-lua-tr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/extra.lua"),
        r#"
local M = {}
function M.func(input, segment, env)
  yield(Candidate("lua", 0, #input, "L" .. input, "luatr"))
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - lua_translator@*extra\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"Lni".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_lua_processor_can_reject_keys() {
    let dir = std::env::temp_dir().join(format!("xime-schema-lua-proc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/guard.lua"),
        r#"
local M = {}
function M.func(key, env)
  if key.keycode == 120 then
    return 0
  end
  return 2
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*guard\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(!api.process_key(id, 'x' as u32, 0));
    assert!(api.process_key(id, 'n' as u32, 0));
    assert_eq!(api.get_context(id).unwrap().composition, "n");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_processor_select_action_commits_candidate() {
    let dir = std::env::temp_dir().join(format!("xime-lua-action-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/picker.lua"),
        r#"
local M = {}
function M.func(key, env)
  if key.keycode == 120 then
    env.engine.context:select(0)
    return 1
  end
  return 2
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*picker\n    - ascii_composer\n    - speller\n    - express_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert_eq!(api.get_context(id).unwrap().candidates[0], "你");
    assert!(api.process_key(id, 'x' as u32, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "你");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_filter_reads_schema_config() {
    let dir = std::env::temp_dir().join(format!("xime-schema-lua-config-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/config_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local suffix = env.engine.schema.config:get_string("test/suffix") or "?"
  for cand in input:iter() do
    yield(ShadowCandidate(cand, cand.type, cand.text .. suffix, cand.comment))
  end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*config_filter\ntest:\n  suffix: \"~\"\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert_eq!(api.get_context(id).unwrap().candidates[0], "你~");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn correction_translator_adds_nearby_candidate() {
    let dir = std::env::temp_dir().join(format!("xime-correction-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - correction_translator\ncorrection:\n  enable: true\n  margin: 0.1\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n把\tba\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_correction_taps(
        id,
        vec![
            plugin_correction::scoring::TapInfo {
                letter: 'v',
                off_x: 0.6,
                off_y: 0.0,
                has_offset: true,
            },
            plugin_correction::scoring::TapInfo {
                letter: 'a',
                off_x: 0.0,
                off_y: 0.0,
                has_offset: true,
            },
        ],
    );
    api.set_correction_enabled(id, true);
    api.set_input(id, "va");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"把".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn write_predict_db(dir: &std::path::Path, key: &str, text: &str) {
    let mut strings = storage::string_table::StringTableBuilder::new();
    strings.add(text, 1.0);
    let ids = strings.build();
    let value_image = strings.dump();
    let mut trie = storage::darts::DartsBuilder::build(&[(key.as_bytes().to_vec(), 0)]).unwrap();
    let key_offset = 64usize;
    let value_offset = key_offset + trie.len();
    let candidates_offset = value_offset + value_image.len();
    trie =
        storage::darts::DartsBuilder::build(&[(key.as_bytes().to_vec(), candidates_offset as i32)])
            .unwrap();
    let mut bytes = vec![0u8; 64];
    bytes[.."Rime::Predict/1.0".len()].copy_from_slice(b"Rime::Predict/1.0");
    bytes[36..40].copy_from_slice(&((key_offset as i32 - 36) as u32).to_le_bytes());
    bytes[40..44].copy_from_slice(&((trie.len() / 4) as u32).to_le_bytes());
    bytes[44..48].copy_from_slice(&((value_offset as i32 - 44) as u32).to_le_bytes());
    bytes[48..52].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&trie);
    bytes.extend_from_slice(&value_image);
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&ids[0].to_le_bytes());
    bytes.extend_from_slice(&1.0f32.to_le_bytes());
    std::fs::write(dir.join("predict.db"), bytes).unwrap();
}

#[test]
fn predictor_adds_candidates_after_commit() {
    let dir = std::env::temp_dir().join(format!("xime-predictor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - predictor\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\n  translators:\n    - predict_translator\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    write_predict_db(&dir, "你", "世界");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("prediction", true);
    api.commit_text(id, "你");
    let context = api.get_context(id).unwrap();
    assert!(context.candidates.contains(&"世界".to_string()));
    assert_eq!(context.committed_text, "你");
    let _ = std::fs::remove_dir_all(dir);
}

fn write_gram_db(dir: &std::path::Path, context: &str, word: &str) {
    let key = plugin_octagram::encoding::encode(&format!("{context}{word}"));
    let image = storage::darts::DartsBuilder::build(&[(key, 10000)]).unwrap();
    let mut bytes = vec![0u8; 64];
    bytes[.."Rime::Grammar/1.0".len()].copy_from_slice(b"Rime::Grammar/1.0");
    bytes[36..40].copy_from_slice(&((image.len() / 4) as u32).to_le_bytes());
    bytes[40..44].copy_from_slice(&((64i32 - 40i32) as u32).to_le_bytes());
    bytes.extend_from_slice(&image);
    std::fs::write(dir.join("zh.gram"), bytes).unwrap();
}

#[test]
fn schema_loads_grammar_database() {
    let dir = std::env::temp_dir().join(format!("xime-grammar-api-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ngrammar:\n  language: zh\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_gram_db(&dir, "你好", "世界");
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let score = api.grammar_query(id, "你好", "世界", true).unwrap();
    assert!(score > -20.0, "score={score}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_loads_grammar_database_from_shared_dir() {
    let root = std::env::temp_dir().join(format!("xime-grammar-shared-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let user = root.join("user");
    let shared = root.join("shared");
    std::fs::create_dir_all(&user).unwrap();
    std::fs::create_dir_all(&shared).unwrap();
    std::fs::write(
        user.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ngrammar:\n  language: zh\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_gram_db(&shared, "你好", "世界");
    std::fs::write(
        user.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&user);
    api.configure_traits(&api::TraitsConfig {
        shared_data_dir: Some(shared.to_string_lossy().into_owned()),
        ..Default::default()
    });
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let score = api.grammar_query(id, "你好", "世界", true).unwrap();
    assert!(score > -20.0, "score={score}");
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn grammar_lifecycle_clears_and_falls_back() {
    let dir = std::env::temp_dir().join(format!("xime-grammar-lifecycle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime_a.schema.yaml"),
        "schema:\n  schema_id: xime_a\ngrammar:\n  language: zh\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime_b.schema.yaml"),
        "schema:\n  schema_id: xime_b\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    write_gram_db(&dir, "你好", "世界");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();

    assert!(api.switch_schema(id, "xime_a"));
    let high = api.grammar_query(id, "你好", "世界", false).unwrap();
    assert!(high > -12.0, "high={high}");

    // 切到无 grammar 配置的方案：旧模型不得沿用，按空库默认惩罚。
    assert!(api.switch_schema(id, "xime_b"));
    let plain = api.grammar_query(id, "你好", "世界", false).unwrap();
    assert!((plain + 12.0).abs() < 1e-9, "plain={plain}");

    // 切回有模型的方案恢复命中。
    assert!(api.switch_schema(id, "xime_a"));
    assert!(api.grammar_query(id, "你好", "世界", false).unwrap() > -12.0);

    // 模型损坏后从别的方案切回：打开失败降级为默认惩罚，不保留旧句柄。
    std::fs::write(dir.join("zh.gram"), b"broken gram").unwrap();
    assert!(api.switch_schema(id, "xime_b"));
    assert!(api.switch_schema(id, "xime_a"));
    let broken = api.grammar_query(id, "你好", "世界", false).unwrap();
    assert!((broken + 12.0).abs() < 1e-9, "broken={broken}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn backspace_clears_prediction_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-predict-clear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - predictor\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\n  translators:\n    - predict_translator\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    write_predict_db(&dir, "你", "世界");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("prediction", true);
    api.commit_text(id, "你");
    assert!(!api.get_context(id).unwrap().candidates.is_empty());
    // Predictor 消费 BackSpace：清空占位预测段并 accepted。
    assert!(api.process_key(id, 0xff08, 0));
    assert!(api.get_context(id).unwrap().candidates.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_memory_reads_dictionary_entries() {
    let dir = std::env::temp_dir().join(format!("xime-lua-memory-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/memory_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local mem = Memory(env.engine, env.engine.schema)
  if mem:dict_lookup("ni", false, 10) then
    for entry in mem:iter_dict() do
      yield(Candidate("memory", 0, 2, entry.text, "mem"))
    end
  end
  for cand in input:iter() do
    yield(cand)
  end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*memory_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.contains(&"你".to_string()), "{candidates:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_lua_segmentor_runs() {
    let dir = std::env::temp_dir().join(format!("xime-lua-seg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/seg.lua"),
        r#"
local M = {}
function M.func(seg, env)
  seg:add_segment(0, 2, { "abc" })
  return true
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - lua_segmentor@*seg\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"你".to_string())
    );
    let segments = api.segmentation(id).unwrap();
    assert!(
        segments
            .iter()
            .any(|(_, _, tags)| tags.iter().any(|tag| tag == "abc")),
        "{segments:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_memory_translator_yields_dictionary_entries() {
    let dir = std::env::temp_dir().join(format!("xime-lua-mem-tr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/mem_tr.lua"),
        r#"
local M = {}
function M.func(input, segment, env)
  local mem = Memory(env.engine, env.engine.schema)
  if mem:dict_lookup(input, false, 10) then
    for entry in mem:iter_dict() do
      yield(Candidate("mem", 0, #input, "L" .. entry.text, "mem"))
    end
  end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - lua_translator@*mem_tr\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"L你".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_reverse_lookup_reads_reverse_database() {
    let dir = std::env::temp_dir().join(format!("xime-lua-reverse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/rev_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local db = ReverseLookup("test")
  local code = db:lookup("你")
  if code ~= "" then
    yield(Candidate("reverse", 0, #input, "R" .. code, "rev"))
  end
  for cand in input:iter() do
    yield(cand)
  end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*rev_filter\nwanxiang_lookup:\n  lookup: [test]\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let db = storage::reverse::ReverseDb::build(
        &["ni".to_string(), "hao".to_string()],
        &[storage::reverse::ReverseEntry {
            text: "你".into(),
            syllable_id: 0,
            weight: 1.0,
        }],
        &std::collections::BTreeMap::new(),
        0,
    )
    .unwrap();
    db.save(dir.join("test.reverse.bin")).unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"Rni".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
#[ignore = "requires WANXIANG_LUA pointing at a wanxiang lua directory"]
fn wanxiang_super_lookup_initializes_and_translates() {
    let Some(source) = std::env::var_os("WANXIANG_LUA") else {
        return;
    };
    let dir = std::env::temp_dir().join(format!("xime-super-lookup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    common::link_dir(std::path::Path::new(&source), &dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - lua_processor@*wanxiang/partial_commit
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
  filters:
    - lua_filter@*wanxiang/super_lookup
translator:
  dictionary: test
wanxiang_lookup:
  lookup: [test]
  data_source: [db]
  enable_tone: false
  enable_direct: true
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.schema.yaml"),
        "schema:\n  schema_id: test\nspeller:\n  algebra:\n    - xlit/abc/abc\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let db = storage::reverse::ReverseDb::build(
        &["ni".to_string()],
        &[storage::reverse::ReverseEntry {
            text: "你".into(),
            syllable_id: 0,
            weight: 1.0,
        }],
        &std::collections::BTreeMap::new(),
        0,
    )
    .unwrap();
    db.save(dir.join("test.reverse.bin")).unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni`ni");
    eprintln!(
        "super={:?} types={:?}",
        api.get_context(id).unwrap().candidates,
        api.candidate_types(id)
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn abc_segmentor_is_registered_from_schema() {
    let dir = std::env::temp_dir().join(format!("xime-abc-seg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni`ni");
    eprintln!("super={:?}", api.get_context(id).unwrap().candidates);
    let segments = api.segmentation(id).unwrap();
    assert!(
        segments
            .iter()
            .any(|(_, _, tags)| tags.iter().any(|tag| tag == "abc")),
        "{segments:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_segmentor_can_emit_multiple_segments() {
    let dir = std::env::temp_dir().join(format!("xime-lua-seg2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/seg2.lua"),
        r#"
local M = {}
function M.func(seg, env)
  seg:add_segment(0, 1, { "abc" })
  seg:add_segment(1, 2, { "abc", "partial" })
  return true
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - lua_segmentor@*seg2\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let segments = api.segmentation(id).unwrap();
    assert_eq!(segments.len(), 2, "{segments:?}");
    assert!(segments[1].2.iter().any(|tag| tag == "partial"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_component_translator_queries_dictionary() {
    let dir = std::env::temp_dir().join(format!("xime-component-tr-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/component_tr.lua"),
        r#"
local M = {}
function M.func(input, segment, env)
  local tr = Component.Translator(env.engine, "test", "script_translator")
  local translation = tr:query(input, segment)
  if translation then
    for cand in translation:iter() do
      yield(ShadowCandidate(cand, "component", "C" .. cand.text, ""))
    end
  end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - lua_translator@*component_tr\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"C你".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_component_translator_uses_namespace_dictionary() {
    let dir = std::env::temp_dir().join(format!("xime-component-ns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/ns_tr.lua"),
        r#"
local M = {}
function M.func(input, segment, env)
  local tr = Component.Translator(env.engine, "custom_phrase", "script_translator")
  local translation = tr:query(input, segment)
  if translation then
    for cand in translation:iter() do
      yield(ShadowCandidate(cand, "component", "N" .. cand.text, ""))
    end
  end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - lua_translator@*ns_tr\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("custom_phrase.dict.yaml"),
        "---\nname: custom_phrase\nversion: \"1\"\nsort: original\n...\n好\thao\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("custom_phrase.dict.yaml")],
        &dir.join("custom_phrase.table.bin"),
        &dir.join("custom_phrase.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "hao");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"N好".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reverse_prefix_still_translates_base_code() {
    let dir = std::env::temp_dir().join(format!("xime-reverse-prefix-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni`a");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"你".to_string())
    );
    assert_eq!(api.get_context(id).unwrap().composition, "ni`a");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_processor_can_commit_selected_candidate() {
    let dir = std::env::temp_dir().join(format!("xime-lua-commit-proc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/commit_proc.lua"),
        r#"
local M = {}
function M.func(key, env)
  if key:ctrl() and key.keycode == 50 then
    local ctx = env.engine.context
    local cand = ctx:get_candidate(0)
    if cand then
      env.engine:commit_text("C" .. cand.text)
      ctx:clear()
      return 1
    end
  end
  return 2
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*commit_proc\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.process_key(id, 50, 4));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.committed_text, "C你");
    assert!(context.candidates.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_processor_can_restore_remaining_input_after_commit() {
    let dir = std::env::temp_dir().join(format!("xime-lua-restore-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/restore.lua"),
        r#"
local M = {}
local pending = nil
function M.init(env)
  env.engine.context.update_notifier:connect(function(ctx)
    if pending then
      ctx.input = pending
      pending = nil
    end
  end)
end
function M.func(key, env)
  if key:ctrl() and key.keycode == 50 then
    pending = "a"
    env.engine:commit_text("X")
    env.engine.context:clear()
    return 1
  end
  return 2
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*restore\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.process_key(id, 50, 4));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.committed_text, "X");
    assert_eq!(context.composition, "a");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn commit_reverse_input_returns_base_code() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "ni`a");
    assert_eq!(api.commit(id).as_deref(), Some("ni"));
    assert_eq!(api.get_context(id).unwrap().committed_text, "ni");
}

#[test]
fn lua_schema_loads_other_schema_config() {
    let dir = std::env::temp_dir().join(format!("xime-lua-schema-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/schema_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local schema = Schema("other")
  local list = schema.config:get_list("speller/algebra")
  if list and list.size > 0 then
    yield(Candidate("schema", 0, #env.engine.context.input,
      tostring(list.size) .. ":" .. list:get_value_at(0).value
      .. ":" .. schema.schema_id .. ":" .. schema.schema_name
      .. ":" .. schema.page_size .. ":" .. schema.select_keys
      .. ":" .. schema.config:get_string("schema/schema_id"), ""))
  end
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*schema_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("other.schema.yaml"),
        "__include: other_base:/\nschema:\n  schema_id: other\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("other_base.yaml"),
        "speller:\n  algebra:\n    - xlit/abc/ABC\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"1:xlit/abc/ABC:other:other:5::other".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_context_sees_commit_history() {
    let dir = std::env::temp_dir().join(format!("xime-lua-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/history_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local history = env.engine.context:get_commit_history()
  yield(Candidate("history", 0, #env.engine.context.input,
    tostring(#history) .. ":" .. tostring(history[1] and history[1].text), ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*history_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("prediction", true);
    api.commit_text(id, "你");
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"1:你".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn write_predict_db_multi(dir: &std::path::Path, key: &str, texts: &[&str]) {
    let mut strings = storage::string_table::StringTableBuilder::new();
    for text in texts {
        strings.add(text, 1.0);
    }
    let ids = strings.build();
    let value_image = strings.dump();
    let trie = storage::darts::DartsBuilder::build(&[(key.as_bytes().to_vec(), 0)]).unwrap();
    let key_offset = 64usize;
    let value_offset = key_offset + trie.len();
    let candidates_offset = value_offset + value_image.len();
    let mut trie =
        storage::darts::DartsBuilder::build(&[(key.as_bytes().to_vec(), candidates_offset as i32)])
            .unwrap();
    let _ = &mut trie;
    let mut bytes = vec![0u8; 64];
    bytes[.."Rime::Predict/1.0".len()].copy_from_slice(b"Rime::Predict/1.0");
    bytes[36..40].copy_from_slice(&((key_offset as i32 - 36) as u32).to_le_bytes());
    bytes[40..44].copy_from_slice(&((trie.len() / 4) as u32).to_le_bytes());
    bytes[44..48].copy_from_slice(&((value_offset as i32 - 44) as u32).to_le_bytes());
    bytes[48..52].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&trie);
    bytes.extend_from_slice(&value_image);
    bytes.extend_from_slice(&(texts.len() as u32).to_le_bytes());
    for id in &ids {
        bytes.extend_from_slice(&id.to_le_bytes());
        bytes.extend_from_slice(&1.0f32.to_le_bytes());
    }
    std::fs::write(dir.join("predict.db"), bytes).unwrap();
}

#[test]
fn grammar_reranks_prediction_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-grammar-predict-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - predictor\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\n  translators:\n    - predict_translator\ngrammar:\n  language: zh\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    write_predict_db_multi(&dir, "你", &["世界", "你好"]);
    write_gram_db(&dir, "你", "你好");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("prediction", true);
    let good = api.grammar_query(id, "你", "你好", true).unwrap();
    let bad = api.grammar_query(id, "你", "世界", true).unwrap();
    assert!(good > bad, "good={good} bad={bad}");
    api.commit_text(id, "你");
    let candidates = api.get_context(id).unwrap().candidates;
    assert_eq!(
        candidates.first().map(String::as_str),
        Some("你好"),
        "{candidates:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn predict_translator_component_produces_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-predict-translator-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - predict_translator\n",
    )
    .unwrap();
    write_predict_db_multi(&dir, "你", &["世界"]);
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("prediction", true);
    api.commit_text(id, "你");
    let context = api.get_context(id).unwrap();
    assert!(context.candidates.iter().any(|text| text == "世界"));
    assert_eq!(api.candidate_types(id).unwrap()[0], "prediction");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn dollar_key_predicts_at_session_start() {
    let dir = std::env::temp_dir().join(format!("xime-predict-start-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - predictor\n  translators:\n    - predict_translator\n",
    )
    .unwrap();
    write_predict_db_multi(&dir, "$", &["你好"]);
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("prediction", true);
    let context = api.get_context(id).unwrap();
    assert!(context.candidates.iter().any(|text| text == "你好"));
    assert_eq!(api.candidate_types(id).unwrap()[0], "prediction");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sentence_candidate_is_built_from_dictionary_pieces() {
    let dir = std::env::temp_dir().join(format!("xime-sentence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "nihao");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"你好".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ctrl_digit_selects_candidate_instead_of_appending() {
    let dir = std::env::temp_dir().join(format!("xime-ctrl-digit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n尼\tni\t9\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert_eq!(api.get_context(id).unwrap().candidates, vec!["你", "尼"]);
    assert!(api.process_key(id, 0x32, 4));
    assert_eq!(api.get_context(id).unwrap().committed_text, "尼");
    assert!(api.get_context(id).unwrap().composition.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_memory_update_userdict_reaches_session_dictionary() {
    let dir = std::env::temp_dir().join(format!("xime-lua-userdict-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/update_userdict.lua"),
        r#"
local M = {}
function M.func(input, env)
  local mem = Memory(env.engine, env.engine.schema)
  mem:update_userdict({ text = "新", code = "xin" }, 1, "")
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*update_userdict\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let words = api.user_dict("test").lookup_words("xin", false);
    assert!(words.iter().any(|entry| entry.text == "新"), "{words:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_context_sees_engine_segment_tags() {
    let dir = std::env::temp_dir().join(format!("xime-lua-seg-tags-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/tag_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local seg = env.engine.context.composition:back()
  local tag = seg and seg.tags["abc"] and "abc" or "none"
  yield(Candidate("tag", 0, #env.engine.context.input, tag, ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\n  filters:\n    - lua_filter@*tag_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"abc".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_include_is_compiled_on_switch() {
    let dir = std::env::temp_dir().join(format!("xime-schema-include-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "__include: base:/\nschema:\n  schema_id: xime\n",
    )
    .unwrap();
    std::fs::write(dir.join("base.yaml"), "translator:\n  dictionary: test\n").unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let compiled = api::XimeApi::load_schema_config(&dir.join("xime.schema.yaml")).unwrap();
    eprintln!(
        "compiled dict={:?}",
        compiled.get_string("translator/dictionary")
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"你".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_filter_receives_init_env() {
    let dir = std::env::temp_dir().join(format!("xime-lua-filter-init-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/init_filter.lua"),
        r#"
local M = {}
function M.init(env) env.__inited = true end
function M.func(input, env)
  yield(Candidate("init", 0, #env.engine.context.input,
    env.__inited and "yes" or "no", ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*init_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"yes".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_config_list_value_at_reads_first_item() {
    let dir = std::env::temp_dir().join(format!("xime-lua-list-value-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/list_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local list = env.engine.schema.config:get_list("wanxiang_lookup/data_source")
  local value = list and list:get_value_at(0).value or nil
  yield(Candidate("list", 0, #env.engine.context.input,
    tostring(list and list.size) .. ":" .. tostring(value), ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*list_filter\nwanxiang_lookup:\n  data_source: [db]\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"1:db".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn candidate_types_are_exposed() {
    let mut api = api::XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "ni");
    assert!(api.candidate_types(id).unwrap().is_empty());
}

#[test]
fn selecting_prediction_does_not_learn_empty_code() {
    let dir = std::env::temp_dir().join(format!("xime-predict-learn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - predictor\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\n  translators:\n    - predict_translator\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    write_predict_db(&dir, "你", "世界");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("prediction", true);
    api.commit_text(id, "你");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"世界".to_string())
    );
    assert!(api.select_candidate(id, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "世界");
    assert!(api.user_dict("test").lookup_words("", false).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_memory_predictive_lookup_finds_full_code() {
    let dir = std::env::temp_dir().join(format!("xime-lua-predictive-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/predictive_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local mem = Memory(env.engine, env.engine.schema)
  if mem:dict_lookup("nini", true, 200) then
    for entry in mem:iter_dict() do yield(Candidate("p", 0, #input, entry.text, "")) end
  end
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*predictive_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tnini\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"你".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn correction_custom_patch_injects_translator() {
    let dir = std::env::temp_dir().join(format!("xime-correction-patch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.custom.yaml"),
        "patch:\n  \"engine/translators/@before 0\": correction_translator\n  \"correction/enable\": true\n  \"correction/patch_version\": 2\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n把\tba\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_correction_taps(
        id,
        vec![
            plugin_correction::scoring::TapInfo {
                letter: 'v',
                off_x: 0.6,
                off_y: 0.0,
                has_offset: true,
            },
            plugin_correction::scoring::TapInfo {
                letter: 'a',
                off_x: 0.0,
                off_y: 0.0,
                has_offset: true,
            },
        ],
    );
    api.set_correction_enabled(id, true);
    api.set_input(id, "va");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"把".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_processor_can_read_context_menu() {
    let dir = std::env::temp_dir().join(format!("xime-lua-menu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/menu_proc.lua"),
        r#"
local M = {}
function M.func(key, env)
  if key:ctrl() and key.keycode == 49 then
    local ctx = env.engine.context
    local count = ctx.menu and ctx.menu:candidate_count() or -1
    env.engine:commit_text(tostring(count))
    ctx:clear()
    return 1
  end
  return 2
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*menu_proc\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n尼\tni\t9\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.process_key(id, 49, 4));
    assert_eq!(api.get_context(id).unwrap().committed_text, "2");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_processor_sees_candidate_types() {
    let dir = std::env::temp_dir().join(format!("xime-lua-types-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/type_proc.lua"),
        r#"
local M = {}
function M.func(key, env)
  if key:ctrl() and key.keycode == 49 then
    local cand = env.engine.context:get_candidate(0)
    env.engine:commit_text(cand and cand.type or "nil")
    env.engine.context:clear()
    return 1
  end
  return 2
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*type_proc\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.process_key(id, 49, 4));
    assert_eq!(api.get_context(id).unwrap().committed_text, "phrase");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_segment_menu_keeps_candidate_type() {
    let dir = std::env::temp_dir().join(format!("xime-lua-segtype-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/seg_proc.lua"),
        r#"
local M = {}
function M.func(key, env)
  if key:ctrl() and key.keycode == 49 then
    local seg = env.engine.context.composition:back()
    local cand = seg and seg.menu and seg.menu:get_candidate_at(0)
    env.engine:commit_text(cand and cand.type or "nil")
    env.engine.context:clear()
    return 1
  end
  return 2
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*seg_proc\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.process_key(id, 49, 4));
    assert_eq!(api.get_context(id).unwrap().committed_text, "phrase");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_engine_exposes_switcher() {
    let dir = std::env::temp_dir().join(format!("xime-lua-switcher-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/switcher_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local switcher = env.engine:get_switcher()
  yield(Candidate("sw", 0, #env.engine.context.input, tostring(switcher ~= nil), ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*switcher_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"true".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_component_suffix_flags_are_stripped() {
    let dir = std::env::temp_dir().join(format!("xime-lua-flag-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/flag_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  yield(Candidate("flag", 0, #env.engine.context.input, "flagged", ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*flag_filter*F\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"flagged".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_function_translator_module_runs() {
    let dir = std::env::temp_dir().join(format!("xime-lua-funcmod-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/func_trans.lua"),
        r#"
return function(input, seg, env)
  if input == "ni" then
    yield(Candidate("func", seg.start, seg._end, "functional", ""))
  end
end
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - lua_translator@*func_trans\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"functional".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_config_value_has_string_getter() {
    let dir = std::env::temp_dir().join(format!("xime-lua-configvalue-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/value_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local value = env.engine.schema.config:get_value("custom/name")
  yield(Candidate("value", 0, #env.engine.context.input, value and value:get_string() or "nil", ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ncustom:\n  name: hello\nengine:\n  filters:\n    - lua_filter@*value_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"hello".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_config_list_get_at_returns_value_wrapper() {
    let dir = std::env::temp_dir().join(format!("xime-lua-configlist-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/list_value_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local list = env.engine.schema.config:get_list("charset_filter")
  local item = list and list:get_at(0)
  local map = item and item:get_map()
  local value = map and map:get_value("option")
  local text = value and value.value or "nil"
  yield(Candidate("list", 0, #env.engine.context.input, text, ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ncharset_filter:\n  - option: foo\nengine:\n  filters:\n    - lua_filter@*list_value_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"foo".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_commit_notifier_fires_after_commit() {
    let dir = std::env::temp_dir().join(format!("xime-lua-notifier-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/notifier_filter.lua"),
        r#"
local M = {}
function M.init(env)
  env.engine.context.commit_notifier:connect(function(entry) _G.__xime_seen = entry.text end)
end
function M.func(input, env)
  yield(Candidate("seen", 0, #env.engine.context.input, "seen:" .. tostring(_G.__xime_seen), ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*notifier_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("prediction", true);
    api.commit_text(id, "你");
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"你".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_userdb_query_iterates_values() {
    let dir = std::env::temp_dir().join(format!("xime-lua-userdb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/userdb_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local db = UserDb("test", "userdb")
  db:open()
  db:update("k", "v")
  local found = ""
  for key, value in db:query("k"):iter() do found = key .. "=" .. value end
  db:close()
  yield(Candidate("db", 0, #env.engine.context.input, found, ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*userdb_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"k=v".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn tone_digits_are_ignored_for_script_lookup() {
    let dir = std::env::temp_dir().join(format!("xime-tone-digits-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n你好\tni hao\t100\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni3hao3");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"你好".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn named_simplifier_applies_when_option_enabled() {
    let dir = std::env::temp_dir().join(format!("xime-named-simplifier-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    install_opencc(&dir);
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - script_translator\n  filters:\n    - simplifier@s2t\ntranslator:\n  dictionary: test\ns2t:\n  option_name: s2t\n  opencc_config: s2t.json\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n汉语\thanyu\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("s2t", true);
    api.set_input(id, "hanyu");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(
        candidates.iter().any(|text| text == "漢語"),
        "{candidates:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn named_simplifier_missing_config_does_not_convert() {
    let dir = std::env::temp_dir().join(format!("xime-simplifier-fallback-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - script_translator\n  filters:\n    - simplifier@s2t\ntranslator:\n  dictionary: test\ns2t:\n  option_name: s2t\n  opencc_config: wanxiang_s2t.json\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n汉语\thanyu\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("s2t", true);
    api.set_input(id, "hanyu");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(
        candidates.iter().any(|text| text == "汉语"),
        "{candidates:?}"
    );
    assert!(
        !candidates.iter().any(|text| text == "漢語"),
        "{candidates:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

fn install_opencc(dir: &std::path::Path) {
    let src =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle-fixtures/opencc");
    std::fs::create_dir_all(dir.join("opencc")).unwrap();
    for entry in std::fs::read_dir(src).unwrap().flatten() {
        let path = entry.path();
        if path.is_file() {
            std::fs::copy(&path, dir.join("opencc").join(entry.file_name())).unwrap();
        }
    }
}

#[test]
fn pinyin_abbreviation_codes_are_generated() {
    let dir = std::env::temp_dir().join(format!("xime-abbrev-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nspeller:\n  algebra:\n    - abbrev/^([a-z]).+$/$1/\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你好\tni hao\t100\n",
    )
    .unwrap();
    let schema = api::XimeApi::load_schema_config(&dir.join("xime.schema.yaml")).unwrap();
    dict::dictionary::DictCompiler::compile_with_schema(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
        &std::collections::BTreeMap::new(),
        Some(&schema),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "nh");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"你好".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_userdb_persists_to_user_data_dir() {
    let dir = std::env::temp_dir().join(format!("xime-userdb-persist-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/userdb_persist.lua"),
        r#"
local M = {}
function M.func(input, env)
  local first = UserDb("persist_test", "userdb")
  first:open()
  first:update("答案", "42")
  first:close()
  local second = UserDb("persist_test", "userdb")
  second:open()
  local value = second:fetch("答案")
  second:close()
  yield(Candidate("db", 0, #env.engine.context.input, tostring(value), ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*userdb_persist\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"42".to_string())
    );
    assert!(dir.join("persist_test.userdb").is_dir());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_userdb_persists_across_sessions() {
    let dir = std::env::temp_dir().join(format!("xime-userdb-sessions-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/userdb_sessions.lua"),
        r#"
local M = {}
function M.func(input, env)
  local db = UserDb("shared_test", "userdb")
  db:open()
  if env.engine.context.input == "save" then db:update("k", "persisted") end
  local value = db:fetch("k")
  if value == nil then value = "missing" end
  db:close()
  yield(Candidate("db", 0, #env.engine.context.input, value, ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*userdb_sessions\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let first = api.create_session();
    assert!(api.switch_schema(first, "xime"));
    api.set_input(first, "save");
    assert!(
        api.get_context(first)
            .unwrap()
            .candidates
            .contains(&"persisted".to_string())
    );
    let second = api.create_session();
    assert!(api.switch_schema(second, "xime"));
    api.set_input(second, "ni");
    assert!(
        api.get_context(second)
            .unwrap()
            .candidates
            .contains(&"persisted".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_opencc_and_regex_globals_work() {
    let dir = std::env::temp_dir().join(format!("xime-lua-opencc-regex-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    common::link_dir(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tools/oracle-fixtures/opencc"),
        &dir.join("opencc"),
    )
    .unwrap();
    std::fs::write(
        dir.join("lua/tools_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local opencc = Opencc("s2t.json")
  local converted = opencc and opencc:convert("汉语") or "nil"
  local regex = Regex("[a-z]+")
  local found = regex and regex:find("abc123") or "nil"
  yield(Candidate("tools", 0, #env.engine.context.input, converted .. "/" .. found, ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*tools_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(
        api.get_context(id)
            .unwrap()
            .candidates
            .contains(&"漢語/abc".to_string())
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_memory_iterators_and_userdict_fields() {
    let dir = std::env::temp_dir().join(format!("xime-lua-iter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/iter_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local mem = Memory(env.engine, env.engine.schema)
  local iterator = mem:dictiter_lookup("ni", false)
  local count = 0
  for _ in iterator:iter() do count = count + 1 end
  local rejected = mem.user_dict:update_entry({ text = "新", code = "xin" }, 1, "", "other")
  local accepted = mem.user_dict:update_entry({ text = "新", code = "xin" }, 1, "", "test")
  local tick = mem.user_dict.tick or -1
  yield(Candidate("iter", 0, #env.engine.context.input,
    tostring(iterator.size) .. "/" .. tostring(iterator.exhausted) .. "/" .. tostring(count)
      .. "/" .. tostring(rejected) .. "/" .. tostring(accepted) .. "/" .. tostring(tick), ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*iter_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.contains(&"1/true/1/false/true/1".to_string()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn digit_key_selects_candidate_without_ctrl() {
    let mut api = XimeApi::new();
    let id = api.create_session();
    api.add_candidate(id, "甲");
    api.add_candidate(id, "乙");
    api.add_candidate(id, "丙");
    assert!(api.process_key(id, u32::from(b'2'), 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "乙");
}

#[test]
fn editor_arrow_and_backspace_respect_caret() {
    let mut api = XimeApi::new();
    let id = api.create_session();
    api.set_input(id, "ni");
    assert_eq!(api.caret_pos(id), Some(2));
    assert!(api.process_key(id, 0xff51, 0));
    assert_eq!(api.caret_pos(id), Some(1));
    assert!(api.process_key(id, 0xff08, 0));
    assert_eq!(api.get_context(id).unwrap().composition, "i");
    assert_eq!(api.caret_pos(id), Some(0));
    assert!(api.set_caret_pos(id, 1));
    assert_eq!(api.caret_pos(id), Some(1));
    assert_eq!(api.get_context(id).unwrap().caret_pos, 1);
}

#[test]
fn caps_lock_switch_key_switches_ascii_mode_and_commits_ascii() {
    let dir = std::env::temp_dir().join(format!("xime-caps-ascii-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // CapsLock 只有在配置了
    // `ascii_composer/switch_key` 时才是模式切换键。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nascii_composer:\n  switch_key:\n    Caps_Lock: clear\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(!api.get_option("ascii_mode"));
    // 新模式取 `!key_event.caps()`
    // （宿主送的是切换前的 CapsLock 状态），不是简单翻转。
    assert!(api.process_key(id, 0xffe5, 0));
    assert!(api.get_option("ascii_mode"));
    // 纯西文态且无输入时放行系统；这里先给一个组合，再把字符推进输入。
    api.set_input(id, "a");
    assert!(api.process_key(id, u32::from(b'n'), 0));
    assert_eq!(api.get_context(id).unwrap().composition, "an");
    assert_eq!(api.commit(id).as_deref(), Some("an"));
    // caps 位为 1（灯刚灭）→ 回到中文态。
    api.process_key(id, 0xffe5, 1 << 1);
    assert!(!api.get_option("ascii_mode"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn table_translator_without_completion_only_returns_exact_code() {
    let dir = std::env::temp_dir().join(format!("xime-table-exact-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  translators:
    - table_translator
translator:
  dictionary: test
  enable_completion: false
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n工\ta\t100\n式\taa\t80\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "a");
    let context = api.get_context(id).unwrap();
    assert!(context.candidates.iter().any(|text| text == "工"));
    assert!(!context.candidates.iter().any(|text| text == "式"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn t9_default_promotion_marks_duplicate_single_as_uniquified() {
    // 有 script_translator 时默认单字提权（插入点第 5），
    // 窗口首项与头部末项重叠产生的重复「民」由 uniquifier 合并成 `uniquified`。
    let dir = std::env::temp_dir().join(format!("xime-t9-uniq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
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
  filters:
    - t9_filter
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba9876543210
  initials: zyxwvutsrqponmlkjihgfedcba9876543210
  delimiter: " '"
  algebra:
    - derive/[abc]/2/
    - derive/[def]/3/
    - derive/[hgi]/4/
    - derive/[jkl]/5/
    - derive/[omn]/6/
    - derive/[pqrs]/7/
    - derive/[tuv]/8/
    - derive/[wxyz]/9/
translator:
  dictionary: test
  spelling_hints: 100
  always_show_comments: true
menu:
  page_size: 5
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n你\tni\t100\n你好\tnihao\t80\n诺\tno\t80\n吗\tma\t70\n民\tmin\t60\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "6");
    let context = api.get_context(id).unwrap();
    let types = api.candidate_types(id).unwrap();
    assert_eq!(context.candidates.first().map(String::as_str), Some("你"));
    assert_eq!(
        types.get(4).map(String::as_str),
        Some("uniquified"),
        "第 5 个候选应为重复单字合并后的 uniquified，候选={:?} 类型={:?}",
        context.candidates,
        types
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn t9_processor_accumulates_digits_and_supports_separator() {
    let dir = std::env::temp_dir().join(format!("xime-t9-processor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - t9_processor
    - express_editor
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b'5'), 0));
    api.t9_flush_rime_input(id);
    assert!(api.process_key(id, u32::from(b'4'), 0));
    api.t9_flush_rime_input(id);
    assert_eq!(api.get_context(id).unwrap().composition, "54");
    assert!(api.process_key(id, u32::from(b'1'), 0));
    api.t9_flush_rime_input(id);
    assert_eq!(api.get_context(id).unwrap().composition, "54'");
    // 末尾分隔符作为位置元素先删，数字保留。
    assert!(api.process_key(id, 0xff08, 0));
    api.t9_flush_rime_input(id);
    assert_eq!(api.get_context(id).unwrap().composition, "54");
    assert!(api.process_key(id, 0xff08, 0));
    api.t9_flush_rime_input(id);
    assert_eq!(api.get_context(id).unwrap().composition, "5");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn t9_date_translator_inserts_date_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-t9-date-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - express_editor
  translators:
    - t9_date_translator
t9:
  date_translator:
    idx: 1
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b'r'), 0));
    assert!(api.process_key(id, u32::from(b'q'), 0));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.len(), 3);
    assert!(
        context.candidates[0].len() == 10
            && context.candidates[0].as_bytes()[4] == b'-'
            && context.candidates[0].as_bytes()[7] == b'-'
    );
    assert_eq!(api.candidate_types(id).unwrap()[0], "date");
    // 农历触发词。
    api.set_input(id, "");
    assert!(api.process_key(id, u32::from(b'n'), 0));
    assert!(api.process_key(id, u32::from(b'l'), 0));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.len(), 2);
    assert_eq!(api.candidate_types(id).unwrap()[0], "lunar");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn table_translator_prefers_exact_code_and_adds_completion() {
    let dir = std::env::temp_dir().join(format!("xime-table-translator-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  translators:
    - table_translator
translator:
  dictionary: test
  enable_completion: true
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n工\ta\t100\n式\taa\t80\n文\taaa\t70\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "a");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.first().map(String::as_str), Some("工"));
    let types = api.candidate_types(id).unwrap();
    assert_eq!(types.first().map(String::as_str), Some("table"));
    let completion = context
        .candidates
        .iter()
        .position(|text| text == "式")
        .expect("completion candidate");
    assert_eq!(types[completion], "completion");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn table_translator_does_not_insert_sentence_when_completion_exists() {
    // 只有在主翻译器没有候选时才回退造句。
    let dir = std::env::temp_dir().join(format!("xime-table-sentence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  translators:
    - table_translator
translator:
  dictionary: test
  enable_completion: true
  enable_sentence: true
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t100\n好\thao\t90\n你好\tnihao\t80\n爱\tai\t70\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "nih");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.first().map(String::as_str), Some("你好"));
    assert_eq!(context.composition, "nih");
    let types = api.candidate_types(id).unwrap();
    assert_eq!(types.first().map(String::as_str), Some("completion"));
    assert!(!types.iter().any(|kind| kind == "sentence"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ascii_switch_key_clear_runs_on_release() {
    let dir = std::env::temp_dir().join(format!("xime-ascii-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
ascii_composer:
  switch_key:
    Shift_L: clear
engine:
  processors:
    - ascii_composer
    - speller
    - express_editor
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b'n'), 0));
    assert!(api.process_key(id, u32::from(b'i'), 0));
    assert_eq!(api.get_context(id).unwrap().composition, "ni");
    // 按下 Shift 只记录待判定；释放时才执行 clear。
    assert!(!api.process_key(id, 0xffe1, 0));
    assert!(api.process_key(id, 0xffe1, 1 << 30));
    assert_eq!(api.get_context(id).unwrap().composition, "");
    assert!(api.get_option("ascii_mode"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn t9_filter_promotes_single_char_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-t9-promote-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  filters:
    - t9_filter
t9:
  single_char_promote_after: 1
translator:
  dictionary: test
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t100\n你好\tni\t90\n尼\tni\t80\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert_eq!(candidates.first().map(String::as_str), Some("你"));
    assert_eq!(
        candidates.get(1).map(String::as_str),
        Some("尼"),
        "{candidates:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn speller_auto_selects_at_max_code_length() {
    let dir = std::env::temp_dir().join(format!("xime-auto-select-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 只有 `table` 类候选会到最长码自动上屏；脚本翻译的 `phrase` 不在此列。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nspeller:\n  auto_select: true\n  max_code_length: 2\nengine:\n  processors:\n    - speller\n    - selector\n    - express_editor\n  translators:\n    - table_translator\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b'n'), 0));
    assert!(api.process_key(id, u32::from(b'i'), 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "你");
    assert_eq!(api.get_context(id).unwrap().composition, "");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn speller_auto_clears_at_max_length_without_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-auto-clear-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nspeller:\n  auto_clear: max_length\n  max_code_length: 2\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b'z'), 0));
    assert!(api.process_key(id, u32::from(b'z'), 0));
    // 前两次按键保留到最长码；下一次按键前才清空旧输入再写入新键。
    assert_eq!(api.get_context(id).unwrap().composition, "zz");
    assert!(api.process_key(id, u32::from(b'z'), 0));
    assert_eq!(api.get_context(id).unwrap().composition, "z");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn key_binder_replays_sent_key_through_pipeline() {
    let dir = std::env::temp_dir().join(format!("xime-keybinder-send-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - key_binder
    - speller
    - express_editor
key_binder:
  bindings:
    - { when: always, accept: F1, send: a }
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, 0xffbe, 0));
    assert_eq!(api.get_context(id).unwrap().composition, "a");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn commit_history_is_capped_and_state_labels_resolve() {
    let dir = std::env::temp_dir().join(format!("xime-history-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
switches:
  - name: ascii_mode
    states: [中, 西]
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(api.state_label(id, "ascii_mode", 0).as_deref(), Some("中"));
    assert_eq!(api.state_label(id, "ascii_mode", 1).as_deref(), Some("西"));
    for index in 0..25 {
        api.commit_text(id, &format!("w{index}"));
    }
    let history = api.commit_history(id).unwrap();
    assert_eq!(history.len(), 20);
    assert_eq!(history.last().map(String::as_str), Some("w24"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn fluency_editor_alias_is_registered() {
    let dir = std::env::temp_dir().join(format!("xime-fluency-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - speller\n    - fluency_editor\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b'a'), 0));
    assert!(api.process_key(id, 0x20, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "a");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_switches_reset_options_on_switch() {
    let dir = std::env::temp_dir().join(format!("xime-switches-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
switches:
  - name: simplification
    reset: 1
  - name: ascii_mode
    reset: 0
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.get_option("simplification"));
    api.set_option("ascii_mode", true);
    assert!(api.get_option("ascii_mode"));
    assert!(api.switch_schema(id, "xime"));
    // 重新切方案后回到 switches.reset 的默认值。
    assert!(!api.get_option("ascii_mode"));
    assert!(api.get_option("simplification"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn deploy_applies_default_custom_and_writes_build_dir() {
    let dir = std::env::temp_dir().join(format!("xime-deploy-build-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("default.yaml"), "menu:\n  page_size: 5\n").unwrap();
    std::fs::write(
        dir.join("default.custom.yaml"),
        "patch:\n  menu/page_size: 9\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  name: Xime\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert_eq!(api.deploy(&dir).unwrap(), 1);
    let default_built = config::Config::load_from_file(dir.join("build/default.yaml")).unwrap();
    assert_eq!(default_built.get_int("menu/page_size"), Some(9));
    assert!(dir.join("build/xime.schema.yaml").is_file());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn disable_user_dict_for_patterns_skips_user_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-disable-userdict-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n  disable_user_dict_for_patterns:\n    - \"^ni$\"\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    api.user_dict("test").add_raw("ni \t泥", "c=9 d=0.9 t=0");
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.contains(&"你".to_string()), "{candidates:?}");
    assert!(!candidates.contains(&"泥".to_string()), "{candidates:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn punctuator_alternates_consecutive_presses() {
    let dir = std::env::temp_dir().join(format!("xime-punct-alt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 标点候选由分段 + 翻译流程产出：列表定义的第 N 次按键只移动选中项
    // （参考实现 `AlternatePunct`），候选顺序不变。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - punctuator\n    - selector\n    - express_editor\n  segmentors:\n    - punct_segmentor\n  translators:\n    - punct_translator\npunctuator:\n  half_shape:\n    \",\": [\"，\", \"、\"]\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b','), 0));
    let context = api.get_context(id).unwrap();
    assert!(context.has_menu);
    assert_eq!(context.candidates, vec!["，".to_string(), "、".to_string()]);
    assert_eq!(context.composition, ",");
    // 再按一次同键：选中项前进一个，候选顺序不变。
    assert!(api.process_key(id, u32::from(b','), 0));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates, vec!["，".to_string(), "、".to_string()]);
    assert_eq!(context.highlighted_candidate, 1);
    // 空格确认选中的那个符号。
    assert!(api.process_key(id, u32::from(b' '), 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "、");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn shifted_symbol_shows_punct_composition_and_commits_selection() {
    let dir = std::env::temp_dir().join(format!("xime-punct-shift-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Shift+`.` 送进来的是符号键码 `>`：候选列表要进组合区，应用里才有组合串
    // 与候选窗；再按一次换选中项，空格上屏选中的符号。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - punctuator\n    - selector\n    - express_editor\n  segmentors:\n    - punct_segmentor\n  translators:\n    - punct_translator\npunctuator:\n  half_shape:\n    \">\": [\"》\", \"〉\"]\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    const SHIFT: i32 = 1;
    assert!(api.process_key(id, u32::from(b'>'), SHIFT));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.composition, ">");
    assert_eq!(context.preedit, "》");
    assert!(context.has_menu);
    assert_eq!(context.candidates, vec!["》".to_string(), "〉".to_string()]);
    // 再按一次：选中项前进，候选顺序不变。
    assert!(api.process_key(id, u32::from(b'>'), SHIFT));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.highlighted_candidate, 1);
    assert_eq!(context.preedit, "〉");
    // 空格上屏选中的那个。
    assert!(api.process_key(id, u32::from(b' '), 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "〉");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn punct_candidates_carry_full_shape_comment_and_preedit() {
    let dir = std::env::temp_dir().join(format!("xime-punct-meta-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 单段标点：全角标点带 `〔全角〕` 提示，preedit 为候选本身（单键段），
    // 不是空串。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - punctuator\n    - selector\n    - express_editor\n  segmentors:\n    - punct_segmentor\n  translators:\n    - punct_translator\npunctuator:\n  half_shape:\n    \",\": [\"，\", \"、\"]\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b','), 0));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates, vec!["，".to_string(), "、".to_string()]);
    assert_eq!(context.candidate_comments, vec!["〔全角〕", "〔全角〕"]);
    assert_eq!(context.candidate_preedits, vec!["，", "、"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn punct_segment_after_phrase_keeps_selected_word_in_preedit() {
    let dir = std::env::temp_dir().join(format!("xime-punct-preedit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - speller\n    - punctuator\n    - selector\n    - express_editor\n  segmentors:\n    - ascii_segmentor\n    - matcher\n    - abc_segmentor\n    - punct_segmentor\n    - fallback_segmentor\n  translators:\n    - punct_translator\n    - script_translator\n  filters:\n    - uniquifier\nspeller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \" '\"\ntranslator:\n  dictionary: test\n  enable_sentence: true\npunctuator:\n  half_shape:\n    \".\": [\"。\", \"．\"]\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n你\tni\t100\n你好\tnihao\t80\n诺\tno\t80\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    // `ni` 选首候选 `你`，再输入 `.`：末段 punct 的候选进菜单，而非末段
    // 的段菜单要持久保留 `你`，preedit 才是 `你。`（不是 `ni。`）。
    assert!(api.process_key(id, u32::from(b'n'), 0));
    assert!(api.process_key(id, u32::from(b'i'), 0));
    assert!(api.process_key(id, u32::from(b'.'), 0));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.preedit, "你。");
    assert_eq!(context.candidates, vec!["。".to_string(), "．".to_string()]);
    assert_eq!(context.candidate_comments, vec!["〔全角〕", "〔全角〕"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn punctuator_commits_mapped_symbol() {
    let dir = std::env::temp_dir().join(format!("xime-punct-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - punctuator\n    - selector\n    - express_editor\n  segmentors:\n    - punct_segmentor\n  translators:\n    - punct_translator\npunctuator:\n  half_shape:\n    \",\": {commit: \"，\"}",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, u32::from(b','), 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "，");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn matcher_tags_recognized_segments() {
    let dir = std::env::temp_dir().join(format!("xime-matcher-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - matcher\n    - abc_segmentor\nrecognizer:\n  patterns:\n    url: \"^https?://.*$\"\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "https://example.com");
    let segments = api.segmentation(id).unwrap();
    assert!(
        segments
            .iter()
            .any(|(_, _, tags)| tags.iter().any(|tag| tag == "url")),
        "{segments:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn matcher_tag_prevents_script_translation() {
    let dir = std::env::temp_dir().join(format!("xime-matcher-filter-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - matcher\n    - abc_segmentor\nrecognizer:\n  patterns:\n    url: \"^https?://.*$\"\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "https://example.com");
    assert!(api.get_context(id).unwrap().candidates.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn selecting_partial_candidate_keeps_remaining_input() {
    let dir = std::env::temp_dir().join(format!("xime-partial-select-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t9\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "nihao");
    let index = api
        .get_context(id)
        .unwrap()
        .candidates
        .iter()
        .position(|text| text == "你")
        .expect("partial candidate");
    assert!(api.select_candidate(id, index));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.committed_text, "你");
    assert_eq!(context.composition, "hao");
    assert!(context.candidates.contains(&"好".to_string()));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn selector_number_key_uses_current_page_offset() {
    let dir = std::env::temp_dir().join(format!("xime-selector-page-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - selector
    - express_editor
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.set_page_size(id, 5));
    for index in 0..10 {
        assert!(api.add_candidate(id, &format!("c{index}")));
    }
    assert!(api.page_down(id));
    assert!(api.process_key(id, '1' as u32, 0));
    // 第二页的 1 应选中全局第 6 个候选，而不是第 1 个。
    assert_eq!(api.get_context(id).unwrap().committed_text, "c5");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn streaming_chord_solo_tap_commits_native_key() {
    let dir = std::env::temp_dir().join(format!("xime-streaming-chord-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - chord_composer
streaming_chord:
  chord_duration_ms: 60
  chord_timeout_ms: 120
  key_map:
    semicolon: Y
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, ';' as u32, 0));
    assert_eq!(api.get_context(id).unwrap().composition, "");
    assert!(api.process_key(id, ';' as u32, 1 << 30));
    // 单击分号必须真正上屏，而不是只写内部 commit_history。
    assert_eq!(api.get_context(id).unwrap().committed_text, ";");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unhandled_backspace_reverts_last_learned_entry() {
    let dir = std::env::temp_dir().join(format!("xime-unhandled-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n  enable_user_dict: true\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let user_dict = dict::user_dictionary::UserDictionary::new();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.session(id)
        .unwrap()
        .attach_user_dict_with_path(user_dict.shared_clone(), dir.join("userdb"));
    api.set_input(id, "ni");
    let index = api
        .get_context(id)
        .unwrap()
        .candidates
        .iter()
        .position(|text| text == "你")
        .unwrap();
    assert!(api.select_candidate(id, index));
    assert!(!user_dict.lookup_words("ni", false).is_empty());
    // 无输入时 BackSpace 不被 editor 消费，触发 unhandled_key_notifier。
    assert!(!api.process_key(id, 0xff08, 0));
    assert!(user_dict.lookup_words("ni", false).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn chord_composer_is_registered_and_commits() {
    let dir = std::env::temp_dir().join(format!("xime-chord-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - chord_composer
    - express_editor
chord_composer:
  alphabet: "asdf"
  finish_chord_on_first_key_release: true
  output_format:
    - "xlit/abcdefghijklmnopqrstuvwxyz/ABCDEFGHIJKLMNOPQRSTUVWXYZ/"
"#,
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(api.process_key(id, 'a' as u32, 0));
    assert!(api.process_key(id, 's' as u32, 0));
    assert!(api.process_key(id, 'a' as u32, 1 << 30));
    assert_eq!(api.get_context(id).unwrap().committed_text, "AS");
    // 合成键不应污染 raw sequence。
    assert!(!api.process_key(id, 0xff0d, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "AS");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn contextual_rerank_orders_group_by_grammar() {
    struct FakeGrammar;
    impl engine::poet::Grammar for FakeGrammar {
        fn query(&self, _context: &str, word: &str, _is_rear: bool) -> f64 {
            if word == "乙" { 10.0 } else { 1.0 }
        }
    }
    let candidates: Vec<engine::candidate::CandidatePtr> = vec![
        std::sync::Arc::new(engine::candidate::SimpleCandidate::new("table", 0, 2, "甲")),
        std::sync::Arc::new(engine::candidate::SimpleCandidate::new("table", 0, 2, "乙")),
    ];
    let reordered = api::rerank_contextual(candidates, &FakeGrammar, "上文", 2);
    assert_eq!(reordered[0].text(), "乙");
    assert_eq!(reordered[1].text(), "甲");
}

#[test]
fn contextual_rerank_gates_nongroup_and_marks_rear() {
    use engine::candidate::PhraseEntry;
    struct RearGrammar {
        seen: std::cell::RefCell<Vec<(String, bool)>>,
    }
    impl engine::poet::Grammar for RearGrammar {
        fn query(&self, _context: &str, word: &str, is_rear: bool) -> f64 {
            self.seen.borrow_mut().push((word.to_string(), is_rear));
            0.0
        }
    }
    let phrase = |text: &str, weight: f64| -> engine::candidate::CandidatePtr {
        std::sync::Arc::new(engine::candidate::PhraseCandidate::new(
            "phrase",
            0,
            2,
            PhraseEntry {
                text: text.to_string(),
                weight,
                ..Default::default()
            },
        ))
    };
    let grammar = RearGrammar {
        seen: std::cell::RefCell::new(Vec::new()),
    };
    // sentence 非组类型直通；甲(weight 1)/乙(weight 2)同组按新权重重排。
    let reordered = api::rerank_contextual(
        vec![
            std::sync::Arc::new(engine::candidate::SimpleCandidate::new(
                "sentence", 0, 2, "句",
            )),
            phrase("甲", 1.0),
            phrase("乙", 2.0),
        ],
        &grammar,
        "上文",
        2,
    );
    let texts: Vec<&str> = reordered.iter().map(|c| c.text()).collect();
    assert_eq!(texts, ["句", "乙", "甲"]);
    // 输入长度 2：甲/乙 end==2 → is_rear；句直通不评分。
    assert_eq!(
        *grammar.seen.borrow(),
        vec![("甲".to_string(), true), ("乙".to_string(), true)]
    );
}

#[test]
fn shift_toggles_ascii_mode_with_default_preset_fallback() {
    let dir = std::env::temp_dir().join(format!("xime-shift-ascii-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 方案本身不声明 ascii_composer，切换键只写在 default.custom.yaml 里。
    std::fs::write(
        dir.join("default.yaml"),
        "ascii_composer:\n  switch_key:\n    Control_L: noop\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("default.custom.yaml"),
        "patch:\n  \"ascii_composer/switch_key\":\n    Shift_L: commit_code\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(!api.get_option("ascii_mode"), "初始应为中文态");

    const XK_SHIFT_L: u32 = 0xffe1;
    const SHIFT_MASK: i32 = 1 << 0;
    const RELEASE_MASK: i32 = 1 << 30;
    // 修饰键本身不算被消费（返回 false），但内部要记住按下/抬起并完成切换。
    api.process_key(id, XK_SHIFT_L, SHIFT_MASK);
    api.process_key(id, XK_SHIFT_L, SHIFT_MASK | RELEASE_MASK);
    assert!(api.get_option("ascii_mode"), "单击 Shift 应切到西文");

    api.process_key(id, XK_SHIFT_L, SHIFT_MASK);
    api.process_key(id, XK_SHIFT_L, SHIFT_MASK | RELEASE_MASK);
    assert!(!api.get_option("ascii_mode"), "再按一次 Shift 应切回中文");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn editor_bindings_override_default_action() {
    let dir = std::env::temp_dir().join(format!("xime-editor-bindings-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 空格默认是「确认候选」，这里改成直接上屏原始输入。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\neditor:\n  bindings:\n    space: commit_raw_input\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.process_key(id, u32::from(b' '), 0));
    assert_eq!(api.committed_text(id).as_deref(), Some("ni"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn editor_default_space_confirms_first_candidate() {
    let dir = std::env::temp_dir().join(format!("xime-editor-space-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.process_key(id, u32::from(b' '), 0));
    assert_eq!(api.committed_text(id).as_deref(), Some("你"));
    let _ = std::fs::remove_dir_all(dir);
}

fn write_simple_dictionary(dir: &std::path::Path, name: &str, entries: &[(&str, &str)]) {
    let dict_yaml = dir.join(format!("{name}.dict.yaml"));
    let mut body = format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n");
    for (text, code) in entries {
        body.push_str(&format!("{text}\t{code}\t10\n"));
    }
    std::fs::write(&dict_yaml, body).unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join(format!("{name}.table.bin")),
        &dir.join(format!("{name}.prism.bin")),
    )
    .unwrap();
}

#[test]
fn key_binder_send_sequence_feeds_input() {
    let dir = std::env::temp_dir().join(format!("xime-send-seq-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nkey_binder:\n  bindings:\n    - { accept: \"Control+j\", send_sequence: \"ni\", when: always }\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    // Control+j 应把 "ni" 当作按键序列喂进来。
    assert!(api.process_key(id, u32::from(b'j'), 4));
    assert_eq!(api.get_input(id).as_deref(), Some("ni"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn key_binder_select_switches_schema() {
    let dir = std::env::temp_dir().join(format!("xime-select-schema-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (id, dict) in [("xime", "test"), ("xime2", "test2")] {
        std::fs::write(
            dir.join(format!("{id}.schema.yaml")),
            format!(
                "schema:\n  schema_id: {id}\nkey_binder:\n  bindings:\n    - {{ accept: \"Control+o\", select: \"{}\", when: always }}\ntranslator:\n  dictionary: {dict}\n",
                if id == "xime" { "xime2" } else { "xime" }
            ),
        )
        .unwrap();
    }
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);
    write_simple_dictionary(&dir, "test2", &[("好", "hao")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert_eq!(api.get_current_schema(id).as_deref(), Some("xime"));
    assert!(api.process_key(id, u32::from(b'o'), 4));
    assert_eq!(api.get_current_schema(id).as_deref(), Some("xime2"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn translator_applies_preedit_and_comment_format() {
    let dir = std::env::temp_dir().join(format!("xime-format-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n  always_show_comments: true\n  spelling_hints: 1\n  preedit_format:\n    - \"xform/^([a-z]+)$/<$1>/\"\n  comment_format:\n    - \"xform/^([a-z]+)$/[code:$1]/\"\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    assert_eq!(
        context.candidate_preedits.first().map(String::as_str),
        Some("<ni>")
    );
    assert_eq!(
        context.candidate_comments.first().map(String::as_str),
        Some("[code:ni]")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn reverse_lookup_filter_overwrite_and_append_comment() {
    fn build(dir: &std::path::Path, filter_extra: &str) {
        std::fs::write(
            dir.join("xime.schema.yaml"),
            format!(
                "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\n  translators:\n    - table_translator\n  filters:\n    - reverse_lookup_filter@rev\nrev:\n  tags: [abc]\n{filter_extra}translator:\n  dictionary: test\n  always_show_comments: true\n"
            ),
        )
        .unwrap();
        let dict_yaml = dir.join("test.dict.yaml");
        std::fs::write(
            &dict_yaml,
            "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
        )
        .unwrap();
        dict::dictionary::DictCompiler::compile(
            &[&dict_yaml],
            &dir.join("test.table.bin"),
            &dir.join("test.prism.bin"),
        )
        .unwrap();
        let api = api::XimeApi::new();
        assert!(api.compile_reverse_dictionary("test", dir).unwrap());
    }

    // 已有注释 + overwrite_comment：注释被反查编码替换。
    let dir = std::env::temp_dir().join(format!("xime-rev-filter-a-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    build(
        &dir,
        "  overwrite_comment: true\n  comment_format:\n    - \"xform/$/〕/\"\n",
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    // 输入 `n`：你 是补全候选，自带合成注释 `~i`。
    api.set_input(id, "n");
    let context = api.get_context(id).unwrap();
    assert_eq!(
        context.candidate_comments.first().map(String::as_str),
        Some("ni〕")
    );
    let _ = std::fs::remove_dir_all(&dir);

    // 已有注释且未开启 overwrite/append：保持原注释。
    let dir = std::env::temp_dir().join(format!("xime-rev-filter-b-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    build(&dir, "  comment_format:\n    - \"xform/$/〕/\"\n");
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "n");
    let context = api.get_context(id).unwrap();
    assert_eq!(
        context.candidate_comments.first().map(String::as_str),
        Some("~i")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cjk_minifier_filters_extended_charset_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-cjk-min-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - cjk_minifier\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    // 你（基本区）+ 㐀（扩展 A 区）
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n㐀\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    assert!(
        context.candidates.iter().all(|text| text != "㐀"),
        "默认应过滤扩展区字符：{:?}",
        context.candidates
    );

    api.set_option("extended_charset", true);
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    assert!(
        context.candidates.iter().any(|text| text == "㐀"),
        "开启 extended_charset 后应保留：{:?}",
        context.candidates
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn db_class_tabledb_persists_user_dict_as_text() {
    let dir = std::env::temp_dir().join(format!("xime-tabledb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n  db_class: tabledb\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.select_candidate(id, 0));
    assert!(api.flush_user_dict(id));

    let text_path = dir.join("test.userdb.txt");
    let text = std::fs::read_to_string(&text_path).expect("tabledb 文件应存在");
    assert!(text.contains("你"), "{text}");
    assert!(!dir.join("test.userdb").exists(), "不应生成 LevelDB 目录");

    // 重新打开应能读回文本用户词典。
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let context = api.get_context(id).unwrap();
    assert!(context.candidates.iter().any(|text| text == "你"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn fluid_editor_return_commits_composition() {
    let dir = std::env::temp_dir().join(format!("xime-fluid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // fluid_editor：回车按句上屏（选首候选），express_editor 是上屏原始编码。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - speller\n    - selector\n    - fluid_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert!(api.process_key(id, 0xff0d, 0));
    assert_eq!(api.committed_text(id).as_deref(), Some("你"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn fluid_editor_two_spaces_commit_confirmed_composition() {
    // 参考实现 `Editor::Confirm`：`ConfirmCurrentSelection() || Commit()`。
    // fluid 下首次空格确认候选并 forward 出空尾段；再次空格对空尾段确认失败，
    // 应提交整个 composition（「你好」）并学习用户词，而不是把原始编码上屏。
    // schema 与词典取自合成差分夹具 minimal_fluid，保证与 oracle 同口径。
    let dir = std::env::temp_dir().join(format!("xime-fluid-two-space-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let schema = r#"# Rime schema
schema:
  schema_id: xime
  name: 句式流编辑器方案
  version: "1"
switches:
  - name: ascii_mode
    reset: 0
    states: [中文, 英文]
  - name: full_shape
    states: [半角, 全角]
  - name: ascii_punct
    reset: 0
    states: [中文标点, 英文标点]
engine:
  processors:
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - fluid_editor
  segmentors:
    - ascii_segmentor
    - matcher
    - abc_segmentor
    - punct_segmentor
    - fallback_segmentor
  translators:
    - punct_translator
    - script_translator
  filters:
    - uniquifier

speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: test
  enable_user_dict: true
  enable_sentence: true
menu:
  page_size: 5
punctuator:
  half_shape:
    ".": ["。", "．"]
    ",": ["，", "、"]
    "!": ["！"]
    "?": ["？"]
key_binder:
  bindings:
    - {when: has_menu, accept: minus, send: Page_Up}
    - {when: has_menu, accept: equal, send: Page_Down}
    - {when: composing, accept: Tab, send: Right}
    - {when: composing, accept: ISO_Left_Tab, send: Left}
recognizer:
  patterns:
    url: "^https?://[a-z0-9./?=&_-]+$"
    email: "^[a-z0-9._%+-]+@[a-z0-9.-]+\\.[a-z]{2,}$"
"#;
    std::fs::write(dir.join("xime.schema.yaml"), schema).unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        r#"---
name: test
version: "1"
sort: by_weight
...
你	ni	100
好	hao	90
你好	nihao	80
吗	ma	70
百	bai	50
度	du	50
百度	baidu	80
死	si	60
了	le	80
吧	ba	70
世	shi	60
界	jie	60
世界	shijie	80
哈	ha	50
㓎	ha	50
㓎哈	ha ha	60
十	shi	50
是	shi	80
中	zhong	50
国	guo	50
中国	zhongguo	80
人	ren	70
民	min	60
人民	renmin	80
我	wo	90
爱	ai	70
北	bei	50
京	jing	50
北京	beijing	70
诺	no	80
把	ba	80
"#,
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    for ch in *b"nihao" {
        assert!(api.process_key(id, u32::from(ch), 0));
    }
    // 首次空格：确认候选，「你好」覆盖整串，fluid 下 forward 出空尾段。
    assert!(api.process_key(id, 0x20, 0));
    // 再次空格：对空尾段 ConfirmCurrentSelection 失败 → Commit 整个 composition。
    assert!(api.process_key(id, 0x20, 0));
    assert_eq!(api.committed_text(id).as_deref(), Some("你好"));
    let history = api.session(id).unwrap().commit_history();
    assert_eq!(history.len(), 2, "{history:?}");
    assert_eq!(history[0].text, "你好");
    assert_eq!(history[0].commit_type, "phrase");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn fluid_editor_return_after_confirm_commits_composition() {
    // 参考实现 `Editor::CommitComposition`：`ConfirmCurrentSelection() || Commit()`。
    // fluid 下空格确认候选并 forward 出空尾段；Return 时无菜单可确认，
    // 应提交整个 composition（含已确认段并触发学习），而不是把整串编码
    // 当 raw 上屏。`Editor::Confirm` 的等价路径由 two_spaces 测试覆盖，这里
    // 固化 Return（CommitComposition）分支。
    let dir = std::env::temp_dir().join(format!("xime-fluid-return-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let schema = r#"# Rime schema
schema:
  schema_id: xime
  name: 句式流编辑器方案
  version: "1"
switches:
  - name: ascii_mode
    reset: 0
    states: [中文, 英文]
  - name: full_shape
    states: [半角, 全角]
  - name: ascii_punct
    reset: 0
    states: [中文标点, 英文标点]
engine:
  processors:
    - ascii_composer
    - recognizer
    - key_binder
    - speller
    - punctuator
    - selector
    - navigator
    - fluid_editor
  segmentors:
    - ascii_segmentor
    - matcher
    - abc_segmentor
    - punct_segmentor
    - fallback_segmentor
  translators:
    - punct_translator
    - script_translator
  filters:
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba
  delimiter: " '"
translator:
  dictionary: test
  enable_user_dict: true
  enable_sentence: true
menu:
  page_size: 5
"#;
    std::fs::write(dir.join("xime.schema.yaml"), schema).unwrap();
    let dict_yaml = dir.join("test.dict.yaml");
    std::fs::write(
        &dict_yaml,
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n你\tni\t100\n好\thao\t90\n你好\tnihao\t80\n吗\tma\t70\n百\tbai\t50\n度\tdu\t50\n百度\tbaidu\t80\n死\tsi\t60\n了\tle\t80\n吧\tba\t70\n世\tshi\t60\n界\tjie\t60\n世界\tshijie\t80\n哈\tha\t50\n㓎\tha\t50\n㓎哈\tha ha\t60\n十\tshi\t50\n是\tshi\t80\n中\tzhong\t50\n国\tguo\t50\n中国\tzhongguo\t80\n人\tren\t70\n民\tmin\t60\n人民\trenmin\t80\n我\two\t90\n爱\tai\t70\n北\tbei\t50\n京\tjing\t50\n北京\tbeijing\t70\n诺\tno\t80\n把\tba\t80\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    for ch in *b"nihao" {
        assert!(api.process_key(id, u32::from(ch), 0));
    }
    // 空格：确认候选「你好」，forward 出空尾段。
    assert!(api.process_key(id, 0x20, 0));
    // Return：无菜单可确认 → Commit 整个 composition。
    assert!(api.process_key(id, 0xff0d, 0));
    assert_eq!(api.committed_text(id).as_deref(), Some("你好"));
    let history = api.session(id).unwrap().commit_history();
    assert_eq!(history.len(), 2, "{history:?}");
    assert_eq!(history[0].text, "你好");
    assert_eq!(history[0].commit_type, "phrase");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn punct_segmentor_and_translator_produce_candidates() {
    let dir = std::env::temp_dir().join(format!("xime-punct-seg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 标点走分段 + 翻译流程：`(` 映射两个候选。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - punct_segmentor\n  translators:\n    - punct_translator\ntranslator:\n  dictionary: test\npunctuator:\n  half_shape:\n    \"(\": [\"〔\", \"［\"]\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "(");
    let context = api.get_context(id).unwrap();
    assert!(
        context.candidates.iter().any(|text| text == "〔"),
        "标点段应产出候选：{:?}",
        context.candidates
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn affix_segmentor_shows_tips_and_closing_tips() {
    let dir = std::env::temp_dir().join(format!("xime-affix-tips-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  segmentors:\n    - abc_segmentor\n    - affix_segmentor@pinyin\npinyin:\n  tag: abc\n  prefix: \"p\"\n  suffix: \"e\"\n  tips: \"【汉拼】\"\n  closing_tips: \"【结束】\"\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));

    // 只输入前缀：显示 tips。
    api.set_input(id, "p");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.preedit, "p【汉拼】");

    // 输入后缀：显示 closing_tips。
    api.set_input(id, "pnie");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.preedit, "ni【结束】");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn commit_serial_increments_for_repeated_commits() {
    let dir = std::env::temp_dir().join(format!("xime-commit-serial-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));

    for ch in "ni".chars() {
        api.process_key(id, ch as u32, 0);
    }
    assert!(api.process_key(id, 0x20, 0));
    let first = api.commit_serial(id).unwrap();
    assert_eq!(api.committed_text(id).as_deref(), Some("你"));

    // 连着上屏同一个词，序号必须继续递增（不能按文本去重）。
    for ch in "ni".chars() {
        api.process_key(id, ch as u32, 0);
    }
    assert!(api.process_key(id, 0x20, 0));
    let second = api.commit_serial(id).unwrap();
    assert!(second > first, "{first} -> {second}");
    assert_eq!(api.committed_text(id).as_deref(), Some("你"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn space_selection_keeps_first_candidate_on_next_input() {
    // 场景固定：空格选第一候选上屏后，再输入同一编码，候选不能变。
    let dir = std::env::temp_dir().join(format!("xime-space-keep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  translators:\n    - table_translator\n  processors:\n    - key_binder\n    - speller\n    - selector\n    - express_editor\nkey_binder:\n  bindings:\n    - { when: has_menu, accept: space, send: 1 }\nspeller:\n  alphabet: \"abcdefghijklmnopqrstuvwxyz\"\n  max_code_length: 4\ntranslator:\n  dictionary: test\n  enable_user_dict: true\n  enable_completion: true\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n你\tni\t20\n尼\tni\t10\n呢\tni\t5\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));

    let type_code = |api: &mut api::XimeApi| {
        api.set_input(id, "");
        for ch in "ni".chars() {
            api.process_key(id, ch as u32, 0);
        }
    };
    type_code(&mut api);
    let before: Vec<String> = api
        .get_context(id)
        .unwrap()
        .candidates
        .into_iter()
        .take(3)
        .collect();
    assert_eq!(before.first().map(String::as_str), Some("你"), "{before:?}");

    assert!(api.process_key(id, 0x20, 0), "空格没有被处理");
    assert_eq!(
        api.get_context(id).unwrap().committed_text,
        "你",
        "空格没有上屏第一候选"
    );

    type_code(&mut api);
    let after: Vec<String> = api
        .get_context(id)
        .unwrap()
        .candidates
        .into_iter()
        .take(3)
        .collect();
    assert_eq!(
        after, before,
        "上屏第一候选后，再输入同一编码候选变了：before={before:?} after={after:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// 翻页要真的换一页候选，并且高亮在页内保持同一相对位置；
/// 空格确认的是高亮项，不是永远第一条。
#[test]
fn page_down_advances_page_and_confirm_uses_highlight() {
    let dir = std::env::temp_dir().join(format!("xime-paging-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nmenu:\n  page_size: 2\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    // 同码四条、权重递减，顺序稳定：一 > 二 > 三 > 四。
    let body = "---\nname: test\nversion: \"1\"\nsort: original\n...\n一\tni\t40\n二\tni\t30\n三\tni\t20\n四\tni\t10\n";
    std::fs::write(dir.join("test.dict.yaml"), body).unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");

    let first = api.get_context(id).unwrap();
    assert_eq!(first.candidates, vec!["一".to_string(), "二".to_string()]);

    // 页内高亮移到第 2 个，再翻页：下一页的页内高亮仍应停在第 2 个。
    assert!(api.highlight_candidate(id, 1));
    assert!(api.page_down(id), "page_down 失败");
    let second = api.get_context(id).unwrap();
    assert_eq!(
        second.candidates,
        vec!["三".to_string(), "四".to_string()],
        "翻页后候选没有换页"
    );
    assert_eq!(second.highlighted_candidate, 1, "高亮没有跟随翻页");

    // 往回翻页回到第一页，高亮也回到页内同一位置。
    assert!(api.page_up(id), "page_up 失败");
    let back = api.get_context(id).unwrap();
    assert_eq!(back.candidates, vec!["一".to_string(), "二".to_string()]);
    assert_eq!(back.highlighted_candidate, 1, "回翻后高亮没有跟随");

    // 再翻过去，空格确认高亮项（四），而不是第一条（三）。
    assert!(api.page_down(id), "再次 page_down 失败");
    assert!(api.process_key(id, 0x20, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "四");

    // 上一次输入的选中序号不能带到下一次输入：高亮到第 2 个，重新输入后
    // 首次候选必须回到第一个。
    api.set_input(id, "ni");
    assert!(api.highlight_candidate(id, 1));
    assert_eq!(api.get_context(id).unwrap().highlighted_candidate, 1);
    assert!(api.process_key(id, b'i' as u32, 0));
    assert_eq!(
        api.get_context(id).unwrap().highlighted_candidate,
        0,
        "下一次输入没有把选中序号重置到第一个"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn raw_commit_emits_no_select_but_candidate_selection_does() {
    let dir = std::env::temp_dir().join(format!("xime-select-notify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - ascii_composer\n    - speller\n    - selector\n    - express_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t40\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));

    let events = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    {
        let session = api.session(id).unwrap();
        let ctx = session.engine_mut().context_mut();
        for (name, kind) in [("commit", 0), ("update", 1), ("select", 2)] {
            let sink = events.clone();
            match kind {
                0 => ctx.connect_commit(move |_| sink.lock().unwrap().push(name.to_string())),
                1 => ctx.connect_update(move |_| sink.lock().unwrap().push(name.to_string())),
                _ => ctx.connect_select(move |_| sink.lock().unwrap().push(name.to_string())),
            };
        }
    }

    // 空格确认候选：确认当前选择 → select 通知。
    assert!(api.process_key(id, u32::from(b'n'), 0));
    assert!(api.process_key(id, u32::from(b'i'), 0));
    events.lock().unwrap().clear();
    assert!(api.process_key(id, 0x20, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "你");
    let selected = events.lock().unwrap().clone();
    assert!(
        selected.iter().any(|name| name == "select"),
        "选择候选必须发 select：{selected:?}"
    );
    assert_eq!(selected.first().map(String::as_str), Some("commit"));
    assert_eq!(selected.last().map(String::as_str), Some("select"));

    // Return 原始上屏：只有 commit + update，不发 select。
    assert!(api.process_key(id, u32::from(b'n'), 0));
    assert!(api.process_key(id, u32::from(b'i'), 0));
    events.lock().unwrap().clear();
    assert!(api.process_key(id, 0xff0d, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "ni");
    let raw = events.lock().unwrap().clone();
    assert!(
        !raw.iter().any(|name| name == "select"),
        "原始上屏不该发 select：{raw:?}"
    );
    assert_eq!(raw, vec!["commit", "update"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn unhandled_keys_enter_commit_history_as_thru() {
    let dir = std::env::temp_dir().join(format!("xime-thru-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - ascii_composer\n    - speller\n    - express_editor\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("ascii_mode", true);

    // 未处理的普通 ASCII → 记 thru；带修饰键的不记。
    assert!(!api.process_key(id, u32::from(b'n'), 0));
    assert!(!api.process_key(id, u32::from(b'i'), 0));
    assert!(!api.process_key(id, u32::from(b'x'), 1 << 2));
    let history: Vec<(String, String)> = api
        .session(id)
        .unwrap()
        .commit_history()
        .iter()
        .map(|record| (record.commit_type.clone(), record.text.clone()))
        .collect();
    assert_eq!(
        history,
        vec![
            ("thru".to_string(), "n".to_string()),
            ("thru".to_string(), "i".to_string())
        ]
    );

    // 未处理的 BackSpace / Return 清空历史。
    api.set_option("ascii_mode", false);
    api.set_option("ascii_mode", true);
    assert!(!api.process_key(id, 0xff08, 0));
    assert!(api.commit_history(id).unwrap().is_empty());
    assert!(!api.process_key(id, u32::from(b'n'), 0));
    assert_eq!(api.commit_history(id).unwrap(), vec!["n".to_string()]);
    assert!(!api.process_key(id, 0xff0d, 0));
    assert!(api.commit_history(id).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn speller_find_earlier_match_recurses_on_remaining_input() {
    // FindEarlierMatch：`nih` 的前次候选是 completion「你哈」，追加 z 后无菜单；
    // 缩到 `ni` 命中 table「你」提交，余串 `hz` 仍无菜单，但 `h` 命中「哈」，
    // 递归再提交一次——一次按键产出两段提交，commit 文本累积为「你哈」。
    let dir =
        std::env::temp_dir().join(format!("xime-find-earlier-recurse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nspeller:\n  auto_select: true\ndelimiter: \" '\"\nengine:\n  processors:\n    - speller\n    - selector\n    - express_editor\n  segmentors:\n    - abc_segmentor\n    - fallback_segmentor\n  translators:\n    - table_translator\ntranslator:\n  dictionary: test\n  enable_sentence: false\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t20\n你哈\tniha\t5\n哈\th\t10\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    for &key in b"nih" {
        assert!(api.process_key(id, u32::from(key), 0));
    }
    assert_eq!(api.get_context(id).unwrap().composition, "nih");
    // 追加 z：一次按键递归提交「你」+「哈」。
    assert!(api.process_key(id, u32::from(b'z'), 0));
    assert_eq!(api.get_commit(id).as_deref(), Some("你哈"));
    assert_eq!(
        api.commit_history(id).unwrap(),
        vec!["你".to_string(), "哈".to_string()]
    );
    assert_eq!(api.get_context(id).unwrap().composition, "z");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn navigator_before_delimiter_jumps_before_delimiter_and_recomposes() {
    // `navigator/syllable_jump_position: before_delimiter`：Ctrl+Left 从
    // `ni'hao` 末尾落到分隔符之前（2 而非默认 3），重组活动输入为 `ni`、
    // 首候选 preedit `ni`；Ctrl+Right 走 JumpRight 回到末尾并整串重译。
    let dir = std::env::temp_dir().join(format!("xime-nav-before-delim-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nspeller:\n  alphabet: zyxwvutsrqponmlkjihgfedcba\n  delimiter: \" '\"\nnavigator:\n  syllable_jump_position: before_delimiter\nengine:\n  processors:\n    - speller\n    - selector\n    - navigator\n    - express_editor\n  segmentors:\n    - abc_segmentor\n    - fallback_segmentor\n  translators:\n    - script_translator\n  filters:\n    - uniquifier\ntranslator:\n  dictionary: test\n  enable_user_dict: true\n  enable_sentence: true\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n你\tni\t100\n好\thao\t90\n你好\tnihao\t80\n",
    )
    .unwrap();
    let api = api::XimeApi::new();
    assert!(
        api.deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    for &key in b"ni'hao" {
        assert!(api.process_key(id, u32::from(key), 0));
    }
    assert_eq!(api.get_context(id).unwrap().caret_pos, 6);
    assert!(api.process_key(id, 0xff51, engine::key_table::CONTROL_MASK));
    let ctx = api.get_context(id).unwrap();
    assert_eq!(ctx.caret_pos, 2);
    assert_eq!(ctx.composition, "ni'hao");
    assert_eq!(
        ctx.candidate_preedits.first().map(String::as_str),
        Some("ni")
    );
    assert!(api.process_key(id, 0xff53, engine::key_table::CONTROL_MASK));
    let ctx = api.get_context(id).unwrap();
    assert_eq!(ctx.caret_pos, 6);
    assert_eq!(ctx.candidates.first().map(String::as_str), Some("你好"));
    assert_eq!(
        ctx.candidate_preedits.first().map(String::as_str),
        Some("ni'hao")
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lua_config_writes_back_to_engine_schema() {
    let dir =
        std::env::temp_dir().join(format!("xime-lua-config-writeback-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/write_filter.lua"),
        r#"
local M = {}
function M.func(input, env)
  local config = env.engine.schema.config
  local seen = config:get_string("test/written") or "none"
  config:set_string("test/written", "yes")
  config:set_int("test/counter", (config:get_int("test/counter") or 0) + 1)
  yield(Candidate("probe", 0, #env.engine.context.input, seen, ""))
  for cand in input:iter() do yield(cand) end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*write_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    let config = api.session(id).unwrap().engine().schema().config().clone();
    assert_eq!(config.get_string("test/written").as_deref(), Some("yes"));
    assert_eq!(config.get_int("test/counter"), Some(1));
    // 下一轮 Lua 看到上一轮的写入（同一个 schema.config 对象）。
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.iter().any(|text| text == "none"));
    api.set_input(id, "ni");
    let candidates = api.get_context(id).unwrap().candidates;
    assert!(candidates.iter().any(|text| text == "yes"));
    let config = api.session(id).unwrap().engine().schema().config().clone();
    assert_eq!(config.get_int("test/counter"), Some(2));
    let _ = std::fs::remove_dir_all(dir);
}

// W3.8：Lua 通知器直连真实 Engine Context，状态同步 + 选项/属性/菜单/选中项。
#[test]
fn lua_notifiers_sync_real_context_state_and_writes() {
    let dir = std::env::temp_dir().join(format!("xime-lua-w38-notify-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/state_filter.lua"),
        r#"
local function append(item)
  __log = __log or {}
  __log[#__log + 1] = item
end
local M = {}
function M.init(env)
  local ctx = env.engine.context
  ctx.option_update_notifier:connect(function(c, name)
    append("option:" .. tostring(name) .. "=" .. tostring(c:get_option(name))
      .. "," .. tostring(c.options[name]))
  end)
  ctx.property_update_notifier:connect(function(c, name)
    append("property:" .. tostring(name) .. "=" .. tostring(c:get_property(name)))
  end)
  ctx.update_notifier:connect(function(c)
    local cand = c:get_selected_candidate()
    append("update:" .. tostring(c.input) .. "|" .. tostring(c:has_menu())
      .. "|" .. tostring(c.menu and c.menu:candidate_count() or -1)
      .. "|" .. tostring(cand and cand.text or "nil"))
    if c.input == "ni" and not c:get_option("from_notifier") then
      c:set_option("from_notifier", true)
    end
  end)
  ctx.select_notifier:connect(function(c)
    local cand = c:get_selected_candidate()
    append("select:" .. tostring(c.input) .. "|" .. tostring(cand and cand.text or "nil"))
  end)
  ctx.commit_notifier:connect(function(c)
    append("commit:" .. tostring(c.input) .. "|" .. c:get_commit_text())
  end)
  ctx.delete_notifier:connect(function(c)
    append("delete:" .. tostring(c.input))
  end)
end
function M.func(input, env)
  local ctx = env.engine.context
  if ctx:get_option("probe") and not ctx:get_option("from_filter") then
    ctx:set_option("from_filter", true)
    ctx:set_property("filter_prop", "v" .. tostring(ctx:get_option("probe")))
  end
  if ctx.input == "ni" then
    ctx:set_property("notify_log", table.concat(__log or {}, ";"))
  end
  for cand in input:iter() do
    yield(cand)
  end
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  filters:\n    - lua_filter@*state_filter\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("probe", true);
    assert!(api.get_option("probe"));
    api.set_property(id, "api_prop", "hello");
    assert!(api.get_property(id, "api_prop").as_deref() == Some("hello"));
    api.set_input(id, "ni");
    assert!(api.get_option("from_filter"));
    assert!(api.get_option("from_notifier"));
    assert_eq!(
        api.get_property(id, "filter_prop").as_deref(),
        Some("vtrue")
    );
    assert!(api.select_candidate(id, 0));
    assert_eq!(api.get_context(id).unwrap().committed_text, "你");
    // 再输入触发 filter 把上一轮记录写入属性，验证通知链与状态同步。
    api.set_input(id, "ni");
    let log = api.get_property(id, "notify_log").unwrap_or_default();
    assert!(log.contains("option:probe=true,true"), "{log}");
    assert!(log.contains("property:api_prop=hello"), "{log}");
    assert!(log.contains("update:ni|true|1|你"), "{log}");
    assert!(log.contains("commit:ni|你"), "{log}");
    assert!(log.contains("select:ni|你"), "{log}");
    let _ = std::fs::remove_dir_all(dir);
}

// W3.8：processor 内选项/属性写回真实 Context、super 位与上下文选项读取。
#[test]
fn lua_processor_context_writes_and_super_bit() {
    let dir = std::env::temp_dir().join(format!("xime-lua-w38-proc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("lua")).unwrap();
    std::fs::write(
        dir.join("lua/writer.lua"),
        r#"
local M = {}
function M.func(key, env)
  if key:super() and key.keycode == 49 then
    local ctx = env.engine.context
    local initial = ctx:get_option("probe")
    ctx:set_option("from_lua", true)
    ctx:set_property("lua_prop", "pv")
    env.engine:commit_text(initial and "yes" or "no")
    ctx:clear()
    return 1
  end
  return 2
end
return M
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - lua_processor@*writer\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_option("probe", true);
    let super_modifier = 1 << 26;
    assert!(api.process_key(id, 49, super_modifier));
    assert!(api.get_option("from_lua"));
    assert_eq!(api.get_property(id, "lua_prop").as_deref(), Some("pv"));
    assert_eq!(api.get_context(id).unwrap().committed_text, "yes");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn t9_query_rime_candidate_uses_candidate_end_and_derived_spelling() {
    let dir = std::env::temp_dir().join(format!("xime-t9-rime-query-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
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
  filters:
    - t9_filter
    - uniquifier
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba9876543210
  initials: zyxwvutsrqponmlkjihgfedcba9876543210
  delimiter: " '"
  algebra:
    - abbrev/^([a-z]).+$/$1/
    - abbrev/^([zcs]h).+$/$1/
    - derive/[abc]/2/
    - derive/[def]/3/
    - derive/[hgi]/4/
    - derive/[jkl]/5/
    - derive/[omn]/6/
    - derive/[pqrs]/7/
    - derive/[tuv]/8/
    - derive/[wxyz]/9/
translator:
  dictionary: test
  spelling_hints: 100
  always_show_comments: true
menu:
  page_size: 5
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n你好\tni hao\t100\n你号\tni hao\t90\n",
    )
    .unwrap();
    let probe = api::XimeApi::new();
    assert!(
        probe
            .deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));

    api.set_input(id, "64426");
    let context = api.get_context(id).unwrap();
    let index = context
        .candidates
        .iter()
        .position(|text| text == "你好")
        .expect("应有候选 你好");
    let comment = context.candidate_comments[index].clone();
    let info = api
        .t9_query_rime_candidate(id, &comment, "你好")
        .expect("应匹配真实候选");
    assert_eq!(info.consumed_digits, 5, "comment={comment:?}");
    assert_eq!(info.text, "你好");
    assert!(!info.is_t9_user);
    let toned = api
        .t9_query_rime_candidate(id, "nì hào", "你好")
        .expect("声调归一化后应匹配");
    assert_eq!(toned.consumed_digits, 5);
    assert!(api.t9_query_rime_candidate(id, &comment, "你号").is_some());

    api.set_input(id, "64'426");
    let context = api.get_context(id).unwrap();
    let index = context
        .candidates
        .iter()
        .position(|text| text == "你好")
        .expect("分隔输入也应有候选 你好");
    let comment = context.candidate_comments[index].clone();
    let info = api
        .t9_query_rime_candidate(id, &comment, "你好")
        .expect("应匹配分隔输入下的候选");
    assert_eq!(info.consumed_digits, 5, "comment={comment:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn t9_date_translator_idx_controls_insert_position() {
    for (idx, history_first) in [(1usize, false), (2usize, true)] {
        let dir =
            std::env::temp_dir().join(format!("xime-t9-date-idx-{idx}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xime.schema.yaml"),
            format!(
                r#"
schema:
  schema_id: xime
engine:
  processors:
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
    - t9_date_translator
    - history_translator
history:
  input: rq
  size: 3
t9:
  date_translator:
    idx: {idx}
"#
            ),
        )
        .unwrap();
        let mut api = api::XimeApi::new();
        api.set_data_dir(&dir);
        let id = api.create_session();
        assert!(api.switch_schema(id, "xime"));
        api.commit_text(id, "历史候选");
        assert!(api.process_key(id, u32::from(b'r'), 0));
        assert!(api.process_key(id, u32::from(b'q'), 0));
        let context = api.get_context(id).unwrap();
        assert!(context.candidates.len() >= 2, "{:?}", context.candidates);
        if history_first {
            assert_eq!(context.candidates[0], "历史候选");
            assert!(
                context.candidates[1]
                    .as_bytes()
                    .iter()
                    .filter(|byte| **byte == b'-')
                    .count()
                    == 2
            );
        } else {
            assert_ne!(context.candidates[0], "历史候选");
            assert_eq!(
                context.candidates.last().map(String::as_str),
                Some("历史候选")
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn t9_memorize_prefers_rime_userdb_and_forgets() {
    let dir = std::env::temp_dir().join(format!("xime-t9-userdb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        r#"
schema:
  schema_id: xime
engine:
  processors:
    - speller
    - selector
    - express_editor
  segmentors:
    - abc_segmentor
  translators:
    - script_translator
  filters:
    - t9_filter
speller:
  alphabet: zyxwvutsrqponmlkjihgfedcba9876543210
  initials: zyxwvutsrqponmlkjihgfedcba9876543210
  delimiter: " '"
  algebra:
    - derive/[abc]/2/
    - derive/[def]/3/
    - derive/[hgi]/4/
    - derive/[jkl]/5/
    - derive/[omn]/6/
    - derive/[pqrs]/7/
    - derive/[tuv]/8/
    - derive/[wxyz]/9/
translator:
  dictionary: test
  spelling_hints: 100
  always_show_comments: true
menu:
  page_size: 5
"#,
    )
    .unwrap();
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: by_weight\n...\n你好\tni hao\t100\n",
    )
    .unwrap();
    let probe = api::XimeApi::new();
    assert!(
        probe
            .deploy_schema(dir.join("xime.schema.yaml"), &dir)
            .unwrap()
    );
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "64426");
    let context = api.get_context(id).unwrap();
    let index = context
        .candidates
        .iter()
        .position(|text| text == "你好")
        .expect("应有候选 你好");
    let comment = context.candidate_comments[index].clone();
    let info = api
        .t9_query_rime_candidate(id, &comment, "你好")
        .expect("候选查询");
    assert!(info.code.as_deref().is_some_and(|code| !code.is_empty()));
    assert!(api.t9_memorize(id, "你号", "ni hao"));
    // 无音节可解析的拼音交由数字词库回退。
    assert!(!api.t9_memorize(id, "符号", "xyzq"));
    assert!(api.flush_user_dict(id));
    // 重新加载同一用户数据，学到的词可被下一轮召回。
    let mut restarted = api::XimeApi::new();
    restarted.set_data_dir(&dir);
    let new_id = restarted.create_session();
    assert!(restarted.switch_schema(new_id, "xime"));
    restarted.set_input(new_id, "64426");
    assert!(
        restarted
            .get_context(new_id)
            .unwrap()
            .candidates
            .iter()
            .any(|text| text == "你号"),
        "重启后应召回已学习用户词"
    );
    assert!(restarted.t9_forget(new_id, "你号", "ni hao"));
    let _ = std::fs::remove_dir_all(dir);
}
