//! W2：高亮候选无 preedit 时组合区显示原输入（历史回填候选）。

#[test]
fn history_candidate_without_preedit_shows_raw_input() {
    let dir = std::env::temp_dir().join(format!("xime-w2-history-preedit-{}", std::process::id()));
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
    assert_eq!(
        context.candidate_preedits.first().map(String::as_str),
        Some("")
    );
    assert_eq!(context.preedit, "hist");
    let _ = std::fs::remove_dir_all(dir);
}
