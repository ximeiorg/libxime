use plugin_octagram::encoding::{encode, next_unicode, unicode_length};
use plugin_octagram::{GramDb, Octagram};

#[test]
fn encoding_round_trips_length() {
    let encoded = encode("你好");
    assert_eq!(unicode_length(&encoded, encoded.len()), 2);
    let mut pos = 0;
    let mut count = 0;
    while pos < encoded.len() {
        pos = next_unicode(&encoded, pos);
        count += 1;
    }
    assert_eq!(count, 2);
}

#[test]
fn loads_synthetic_gram_db() {
    let dir = std::env::temp_dir().join(format!("xime-gram-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let key = encode("你好世界");
    let image = storage::darts::DartsBuilder::build(&[(key.clone(), 10000)]).unwrap();
    let mut bytes = vec![0u8; 64];
    bytes[.."Rime::Grammar/1.0".len()].copy_from_slice(b"Rime::Grammar/1.0");
    let units = image.len() / 4;
    bytes[36..40].copy_from_slice(&(units as u32).to_le_bytes());
    let offset = 64i32 - 40i32;
    bytes[40..44].copy_from_slice(&offset.to_le_bytes());
    bytes.extend_from_slice(&image);
    let path = dir.join("zh.gram");
    std::fs::write(&path, &bytes).unwrap();
    let db = GramDb::open(&path).unwrap();
    assert!(db.is_loaded());
    eprintln!(
        "lookup len={} exact={:?}",
        db.lookup(&encode("你好"), &encode("世界")).len(),
        storage::darts::Darts::from_bytes(&bytes[64..])
            .ok()
            .and_then(|d| d.exact_match(&key))
    );
    let octagram = Octagram::new(Default::default(), Some(db));
    assert!(octagram.query("你好", "世界", false) > -12.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn grammar_guides_poet_sentence_choice() {
    use engine::poet::{Poet, PoetEntry, WordGraph};

    let dir = std::env::temp_dir().join(format!("xime-gram-poet-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let key = encode("你好世界");
    let image = storage::darts::DartsBuilder::build(&[(key, 10000)]).unwrap();
    let mut bytes = vec![0u8; 64];
    bytes[.."Rime::Grammar/1.0".len()].copy_from_slice(b"Rime::Grammar/1.0");
    bytes[36..40].copy_from_slice(&((image.len() / 4) as u32).to_le_bytes());
    bytes[40..44].copy_from_slice(&(64i32 - 40i32).to_le_bytes());
    bytes.extend_from_slice(&image);
    let path = dir.join("zh.gram");
    std::fs::write(&path, &bytes).unwrap();
    let db = GramDb::open(&path).unwrap();
    let octagram = Octagram::new(Default::default(), Some(db));

    let mut graph = WordGraph::new();
    let mut entries = std::collections::BTreeMap::new();
    entries.insert(
        2,
        vec![
            PoetEntry {
                text: "世界".into(),
                weight: 1.0,
                ..Default::default()
            },
            PoetEntry {
                text: "你好".into(),
                weight: 1.0,
                ..Default::default()
            },
        ],
    );
    graph.insert(0, entries);
    let poet = Poet::new();
    let sentence = poet
        .make_sentence_with_grammar(&graph, 2, Some(&octagram))
        .unwrap();
    assert_eq!(sentence.text, "世界");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn grammar_builder_roundtrip() {
    let dir = std::env::temp_dir().join(format!("xime-gram-build-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("zh.gram");
    plugin_octagram::GramDbBuilder::save(
        &path,
        &[("你好世界".to_string(), 2.0), ("你好中国".to_string(), 4.0)],
    )
    .unwrap();
    let db = plugin_octagram::GramDb::open(&path).unwrap();
    let context = plugin_octagram::encoding::encode("你好");
    let word = plugin_octagram::encoding::encode("世界");
    let matches = db.lookup(&context, &word);
    assert_eq!(matches.len(), 1);
    assert!((plugin_octagram::scale_value(matches[0].value) - 2.0f64.ln()).abs() < 0.001);
    let other = db.lookup(&context, &plugin_octagram::encoding::encode("中国"));
    assert_eq!(other.len(), 1);
    assert!((plugin_octagram::scale_value(other[0].value) - 4.0f64.ln()).abs() < 0.001);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn multibyte_encoding_advances_payload_bits() {
    let encoded = encode("각");
    assert_eq!(encoded[0] & 0xE0, 0xE0);
    let payload_len = usize::from(encoded[0] & 0x0F);
    assert_eq!(payload_len + 1, encoded.len());
    assert!(payload_len >= 2);
    // 每个后续字节应来自不同的 7 位段；fork 的漏移位会写出相同字节。
    assert_ne!(encoded[1], encoded[2]);
}
