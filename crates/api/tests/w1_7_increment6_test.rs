//! W1.7 increment 6 回归：选项以 Context 为唯一状态源，提交历史不再影子
//! 维护。

const CONTROL_MASK: i32 = 1 << 2;
const XK_BACKSPACE: u32 = 0xff08;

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
fn option_toggled_by_key_binder_reaches_prediction() {
    let dir = std::env::temp_dir().join(format!("xime-w17-opt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nengine:\n  processors:\n    - predictor\n    - ascii_composer\n    - recognizer\n    - key_binder\n    - speller\n    - punctuator\n    - selector\n    - navigator\n    - express_editor\n  translators:\n    - predict_translator\nkey_binder:\n  bindings:\n    - { when: always, accept: Control+p, toggle: prediction }\ntranslator:\n  dictionary: test\n",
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
    // key_binder 直接改 Context 选项；Session 不再维护会落后的镜像。
    assert!(api.process_key(id, u32::from(b'p'), CONTROL_MASK));
    assert!(api.get_option("prediction"));
    api.commit_text(id, "你");
    let context = api.get_context(id).unwrap();
    assert!(
        context.candidates.contains(&"世界".to_string()),
        "{:?}",
        context.candidates
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn commit_history_lives_in_context_only() {
    let dir = std::env::temp_dir().join(format!("xime-w17-history-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n  enable_user_dict: true\n",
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
    let index = api
        .get_context(id)
        .unwrap()
        .candidates
        .iter()
        .position(|text| text == "你")
        .unwrap();
    assert!(api.select_candidate(id, index));

    {
        let session = api.session(id).unwrap();
        let session_history = session.commit_history();
        let context_history = session.engine().context().commit_history();
        assert_eq!(session_history, context_history);
        assert!(
            session_history
                .iter()
                .any(|record| record.text == "你" && record.commit_type == "phrase")
        );
    }

    // 未处理 BackSpace 清空历史：两侧仍是同一份数据。
    assert!(!api.process_key(id, XK_BACKSPACE, 0));
    let session = api.session(id).unwrap();
    assert!(session.commit_history().is_empty());
    assert!(session.engine().context().commit_history().is_empty());
    assert!(api.commit_history(id).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(dir);
}
