use plugin_predict::PredictEngine;

#[test]
fn reads_synthetic_predict_db() {
    let dir = std::env::temp_dir().join(format!("xime-predict-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut strings = storage::string_table::StringTableBuilder::new();
    strings.add("世界", 1.0);
    let ids = strings.build();
    let value_image = strings.dump();
    let candidates_offset = 72i32; // metadata + header + one entry
    let trie = storage::darts::DartsBuilder::build(&[(b"ni".to_vec(), candidates_offset)]).unwrap();
    let key_offset = 64usize;
    let value_offset = key_offset + trie.len();

    let mut bytes = vec![0u8; 64];
    bytes[.."Rime::Predict/1.0".len()].copy_from_slice(b"Rime::Predict/1.0");
    bytes[36..40].copy_from_slice(&((key_offset as i32 - 36) as u32).to_le_bytes());
    bytes[40..44].copy_from_slice(&((trie.len() / 4) as u32).to_le_bytes());
    bytes[44..48].copy_from_slice(&((value_offset as i32 - 44) as u32).to_le_bytes());
    bytes[48..52].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&trie);
    bytes.extend_from_slice(&value_image);
    let entry_offset = bytes.len();
    let candidates_offset = entry_offset;
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(&ids[0].to_le_bytes());
    bytes.extend_from_slice(&1.0f32.to_le_bytes());
    // patch trie value after knowing final offset: rebuild with absolute offset
    let trie =
        storage::darts::DartsBuilder::build(&[(b"ni".to_vec(), candidates_offset as i32)]).unwrap();
    let key_offset = 64usize;
    let value_offset = key_offset + trie.len();
    bytes[36..40].copy_from_slice(&((key_offset as i32 - 36) as u32).to_le_bytes());
    bytes[40..44].copy_from_slice(&((trie.len() / 4) as u32).to_le_bytes());
    bytes[44..48].copy_from_slice(&((value_offset as i32 - 44) as u32).to_le_bytes());
    bytes[48..52].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
    bytes[64..64 + trie.len()].copy_from_slice(&trie);
    let path = dir.join("predict.db");
    std::fs::write(&path, &bytes).unwrap();
    let mut engine = PredictEngine::from_path(&path, 0, 0).unwrap();
    assert!(engine.predict("ni"));
    assert_eq!(engine.candidates()[0].text, "世界");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn builder_roundtrip() {
    use std::collections::BTreeMap;
    let mut data = BTreeMap::new();
    data.insert(
        "你".to_string(),
        vec![
            plugin_predict::PredictedCandidate {
                text: "世界".to_string(),
                weight: 100.0,
            },
            plugin_predict::PredictedCandidate {
                text: "好".to_string(),
                weight: 50.0,
            },
        ],
    );
    let dir = std::env::temp_dir().join(format!("xime-predict-build-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("predict.db");
    plugin_predict::PredictBuilder::save(&path, &data).unwrap();
    let db = plugin_predict::PredictDb::open(&path).unwrap();
    let candidates = db.lookup("你");
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].text, "世界");
    assert!((candidates[0].weight - 100.0).abs() < 1e-6);
    assert_eq!(candidates[1].text, "好");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn builder_multiple_keys_with_odd_groups() {
    use std::collections::BTreeMap;
    let mut data = BTreeMap::new();
    for (key, text) in [("a", "一"), ("b", "二"), ("c", "三")] {
        data.insert(
            key.to_string(),
            vec![plugin_predict::PredictedCandidate {
                text: text.to_string(),
                weight: 1.0,
            }],
        );
    }
    let dir = std::env::temp_dir().join(format!("xime-predict-odd-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("predict.db");
    plugin_predict::PredictBuilder::save(&path, &data).unwrap();
    let db = plugin_predict::PredictDb::open(&path).unwrap();
    for (key, text) in [("a", "一"), ("b", "二"), ("c", "三")] {
        let candidates = db.lookup(key);
        assert_eq!(candidates.len(), 1, "key={key}");
        assert_eq!(candidates[0].text, text, "key={key}");
    }
    let _ = std::fs::remove_dir_all(dir);
}
