//! 句候选与码表前缀词条的先后顺序。

#[test]
fn sentence_precedes_prefix_dictionary_candidates() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("xime-sentence-order-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )?;
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n",
    )?;
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )?;
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "nihao");
    let context = api.get_context(id).ok_or("get_context returned None")?;
    assert_eq!(context.candidates.first().map(String::as_str), Some("你好"));
    assert_eq!(
        api.candidate_types(id)
            .ok_or("candidate_types returned None")?
            .first()
            .map(String::as_str),
        Some("sentence")
    );
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn exact_dictionary_phrase_suppresses_sentence_candidate() -> Result<(), Box<dyn std::error::Error>>
{
    let dir = std::env::temp_dir().join(format!("xime-no-sentence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )?;
    std::fs::write(
        dir.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n好\thao\t10\n尼好\tnihao\t100\n",
    )?;
    dict::dictionary::DictCompiler::compile(
        &[&dir.join("test.dict.yaml")],
        &dir.join("test.table.bin"),
        &dir.join("test.prism.bin"),
    )?;
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "nihao");
    let context = api.get_context(id).ok_or("get_context returned None")?;
    assert_eq!(context.candidates.first().map(String::as_str), Some("尼好"));
    let types = api
        .candidate_types(id)
        .ok_or("candidate_types returned None")?;
    assert_eq!(types.first().map(String::as_str), Some("phrase"));
    assert!(!types.iter().any(|kind| kind == "sentence"), "{types:?}");
    let _ = std::fs::remove_dir_all(&dir);
    Ok(())
}
