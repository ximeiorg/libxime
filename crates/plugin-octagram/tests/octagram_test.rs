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
    let octagram = Octagram::new(Default::default(), Some(std::sync::Arc::new(db)));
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
    let octagram = Octagram::new(Default::default(), Some(std::sync::Arc::new(db)));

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
fn shared_open_reuses_until_released() {
    let dir = std::env::temp_dir().join(format!("xime-gram-share-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("zh.gram");
    plugin_octagram::GramDbBuilder::save(&path, &[("你好世界".to_string(), 2.0)]).unwrap();
    let first = GramDb::open_shared(&path).unwrap();
    let second = GramDb::open_shared(&path).unwrap();
    assert!(std::sync::Arc::ptr_eq(&first, &second));
    let weak = std::sync::Arc::downgrade(&first);
    drop(first);
    drop(second);
    // 缓存只持有弱引用：最后一个会话释放后模型即可回收。
    assert!(weak.upgrade().is_none());
    let reopened = GramDb::open_shared(&path).unwrap();
    assert!(reopened.is_loaded());
    // 文件变化（大小/时间）后不命中旧缓存。
    plugin_octagram::GramDbBuilder::save(
        &path,
        &[("你好世界".to_string(), 2.0), ("你好中国".to_string(), 3.0)],
    )
    .unwrap();
    let changed = GramDb::open_shared(&path).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&reopened, &changed));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn encoding_matches_reference_vectors() {
    // 参考 fork 编码向量（D-003）：CJK 主区走两字节分支，其余多字节字符
    // 第二个循环漏移位，重复输出同一个 7 位组。
    assert_eq!(encode("你"), vec![0x8f, 0x60]);
    assert_eq!(
        encode("你好世界"),
        vec![0x8f, 0x60, 0x99, 0x7d, 0x8e, 0x16, 0xb5, 0x4c]
    );
    assert_eq!(encode("A"), vec![0x41]);
    assert_eq!(encode("\0"), vec![0xe0]);
    assert_eq!(encode("あ"), vec![0xe3, 0x86, 0x86, 0x86]);
    assert_eq!(encode("カ"), vec![0xe3, 0x86, 0x86, 0x86]);
    assert_eq!(encode("한"), vec![0xe3, 0x9a, 0x9a, 0x9a]);
    assert_eq!(
        encode("Привет"),
        vec![
            0xe2, 0xc1, 0xc1, 0xe2, 0xc4, 0xc4, 0xe2, 0xc3, 0xc3, 0xe2, 0xc3, 0xc3, 0xe2, 0xc3,
            0xc3, 0xe2, 0xc4, 0xc4
        ]
    );
    assert_eq!(encode("😀"), vec![0xe3, 0xbe, 0xbe, 0xbe]);
    assert_eq!(encode("，"), vec![0xe3, 0x9f, 0x9f, 0x9f]);
    assert_eq!(encode("𠀀"), vec![0xe3, 0xc0, 0xc0, 0xc0]);
    // 碰撞是参考实现的既有行为：不同字符可产生相同编码。
    assert_eq!(encode("あ"), encode("い"));
    assert_eq!(encode("𠀀"), encode("𠀁"));
    assert_eq!(encode("😀"), encode("😁"));
    for sample in ["你好世界", "あいう", "Привет", "😀", "𠀀", "，。abc"] {
        let encoded = encode(sample);
        let scalars = sample.chars().count();
        assert_eq!(unicode_length(&encoded, encoded.len()), scalars);
        let mut pos = 0;
        let mut count = 0;
        while pos < encoded.len() {
            pos = next_unicode(&encoded, pos);
            count += 1;
        }
        assert_eq!(count, scalars);
    }
}
