//! 按 C++ `ReverseDb::Build` 的布局构造 fixture，验证只读反查。

use std::collections::HashMap;

use storage::{
    ReverseCodeEntry, ReverseDb, ReverseEntry, ShortEntry, StringTableBuilder, Vocabulary,
    VocabularyPage,
};

fn build_fixture() -> Vec<u8> {
    let entries = [("shared", "a b"), ("other", "b")];
    let stems = [("shared", "a z"), ("stem-only", "b")];

    let mut key_builder = StringTableBuilder::new();
    let mut key_texts = Vec::new();
    for (text, _) in entries {
        key_texts.push(text.to_string());
        key_builder.add(text, 0.0);
    }
    for (text, _) in stems {
        key_texts.push(format!("{text}\u{1f}stem"));
        key_builder.add(&format!("{text}\u{1f}stem"), 0.0);
    }
    let key_ids = key_builder.build();

    let mut value_builder = StringTableBuilder::new();
    let mut value_texts = Vec::new();
    for (_, syllables) in entries {
        value_texts.push(syllables.to_string());
        value_builder.add(syllables, 0.0);
    }
    for (_, syllables) in stems {
        value_texts.push(syllables.to_string());
        value_builder.add(syllables, 0.0);
    }
    let value_ids = value_builder.build();

    let key_by_text: HashMap<&str, u32> = key_texts
        .iter()
        .map(String::as_str)
        .zip(key_ids.iter().copied())
        .collect();
    let value_by_text: HashMap<&str, u32> = value_texts
        .iter()
        .map(String::as_str)
        .zip(value_ids.iter().copied())
        .collect();

    let index_len = key_ids.iter().copied().max().unwrap_or(0) as usize + 1;
    let mut index = vec![0u32; index_len];
    for (text, syllables) in entries {
        index[key_by_text[text] as usize] = value_by_text[syllables];
    }
    for (text, syllables) in stems {
        let key = format!("{text}\u{1f}stem");
        index[key_by_text[key.as_str()] as usize] = value_by_text[syllables];
    }

    let mut data = vec![0u8; 64];
    data[.."Rime::Reverse/3.1".len()].copy_from_slice(b"Rime::Reverse/3.1");
    data[32..36].copy_from_slice(&123u32.to_le_bytes());

    // index list
    data[40..44].copy_from_slice(&(index.len() as u32).to_le_bytes());
    let index_array = data.len();
    data[44..48].copy_from_slice(&((index_array - 44) as i32).to_le_bytes());
    for id in &index {
        data.extend_from_slice(&id.to_le_bytes());
    }

    // key trie image
    while !data.len().is_multiple_of(8) {
        data.push(0);
    }
    let key_pos = data.len();
    let key_image = key_builder.dump();
    data[48..52].copy_from_slice(&((key_pos - 48) as i32).to_le_bytes());
    data[52..56].copy_from_slice(&(key_image.len() as u32).to_le_bytes());
    data.extend_from_slice(&key_image);

    // value trie image
    while !data.len().is_multiple_of(8) {
        data.push(0);
    }
    let value_pos = data.len();
    let value_image = value_builder.dump();
    data[56..60].copy_from_slice(&((value_pos - 56) as i32).to_le_bytes());
    data[60..64].copy_from_slice(&(value_image.len() as u32).to_le_bytes());
    data.extend_from_slice(&value_image);

    data
}

#[test]
fn reverse_lookup_entries_and_stems() {
    let db = ReverseDb::from_bytes(&build_fixture()).unwrap();
    assert_eq!(db.dict_file_checksum(), 123);
    assert_eq!(db.lookup("shared").as_deref(), Some("a b"));
    assert_eq!(db.lookup("other").as_deref(), Some("b"));
    assert_eq!(db.lookup_stems("shared").as_deref(), Some("a z"));
    assert_eq!(db.lookup_stems("stem-only").as_deref(), Some("b"));
    assert!(db.lookup("stem-only").is_none());
    assert!(db.lookup_stems("other").is_none());
}

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn temp_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("xime-reverse-{}-{name}.bin", std::process::id()))
}

#[test]
fn builds_and_reloads_entries_and_stems() {
    let syllabary: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
    let mut vocabulary = Vocabulary::default();
    vocabulary.pages.insert(
        0,
        VocabularyPage {
            entries: vec![ShortEntry {
                text: "shared".into(),
                code: vec![0],
                weight: 0.0,
            }],
            next_level: None,
        },
    );
    vocabulary.pages.insert(
        1,
        VocabularyPage {
            entries: vec![
                ShortEntry {
                    text: "shared".into(),
                    code: vec![1],
                    weight: 0.0,
                },
                ShortEntry {
                    text: "other".into(),
                    code: vec![1],
                    weight: 0.0,
                },
            ],
            next_level: None,
        },
    );
    let mut stems = std::collections::BTreeMap::new();
    stems.insert(
        "shared".to_string(),
        BTreeSet::from(["z".into(), "a".into()]),
    );
    stems.insert("stem-only".to_string(), BTreeSet::from(["b".into()]));

    let path = temp_path("entries");
    let db = ReverseDb::build_vocabulary(&syllabary, &vocabulary, &stems, 123).unwrap();
    db.save(&path).unwrap();
    let db = ReverseDb::load(&path).unwrap();
    assert_eq!(db.dict_file_checksum(), 123);
    assert_eq!(db.lookup("shared").as_deref(), Some("a b"));
    assert_eq!(db.lookup("other").as_deref(), Some("b"));
    assert_eq!(db.lookup_stems("shared").as_deref(), Some("a z"));
    assert_eq!(db.lookup_stems("stem-only").as_deref(), Some("b"));
    assert!(db.lookup("stem-only").is_none());
    assert!(db.lookup_stems("other").is_none());
    let _ = std::fs::remove_file(path);
}

#[test]
fn builds_compact_entries_and_stems() {
    let syllabary: Vec<String> = ["a", "b"].iter().map(|s| s.to_string()).collect();
    let entries = vec![
        ReverseEntry::new("shared", 0, 1.0),
        ReverseEntry::new("shared", 1, 2.0),
        ReverseEntry::new("other", 1, 3.0),
    ];
    let mut stems = std::collections::BTreeMap::new();
    stems.insert("shared".to_string(), BTreeSet::from(["z".into()]));

    let path = temp_path("compact");
    let db = ReverseDb::build(&syllabary, &entries, &stems, 456).unwrap();
    db.save(&path).unwrap();
    let db = ReverseDb::load(&path).unwrap();
    assert_eq!(db.lookup("shared").as_deref(), Some("a b"));
    assert_eq!(db.lookup("other").as_deref(), Some("b"));
    assert_eq!(db.lookup_stems("shared").as_deref(), Some("z"));
    let _ = std::fs::remove_file(path);
}

#[test]
fn builds_multi_syllable_entries() {
    let syllabary: Vec<String> = ["ni", "hao"].iter().map(|s| s.to_string()).collect();
    let entries = vec![
        ReverseCodeEntry::new("你好", vec![0, 1], 1.0),
        ReverseCodeEntry::new("你", vec![0], 1.0),
    ];
    let db = ReverseDb::build_codes(&syllabary, &entries, &BTreeMap::new(), 789).unwrap();
    assert_eq!(db.lookup("你好").as_deref(), Some("ni hao"));
    assert_eq!(db.lookup("你").as_deref(), Some("ni"));
    assert_eq!(db.dict_file_checksum(), 789);
}
