//! 按 `Table::Build` 的布局手工构造 `table_test.bin`，验证只读查询。

use std::collections::{BTreeMap, HashMap};

use engine::{SpellingProperties, SpellingType, SyllableGraph};
use storage::{StringTableBuilder, Table};

struct Blob {
    data: Vec<u8>,
}

impl Blob {
    fn new() -> Self {
        Self {
            data: vec![0u8; 68],
        }
    }

    fn pos(&self) -> usize {
        self.data.len()
    }

    fn put_u32(&mut self, value: u32) {
        self.data.extend_from_slice(&value.to_le_bytes());
    }

    fn put_i32(&mut self, value: i32) {
        self.data.extend_from_slice(&value.to_le_bytes());
    }

    fn patch_u32(&mut self, pos: usize, value: u32) {
        self.data[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn patch_i32(&mut self, pos: usize, value: i32) {
        self.data[pos..pos + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn patch_rel(&mut self, field: usize, target: usize) {
        let rel = target as i64 - field as i64;
        self.patch_i32(field, rel as i32);
    }

    fn align(&mut self, alignment: usize) {
        while !self.data.len().is_multiple_of(alignment) {
            self.data.push(0);
        }
    }
}

fn entry(text: u32, weight: f32) -> [u8; 8] {
    let mut bytes = [0u8; 8];
    bytes[..4].copy_from_slice(&text.to_le_bytes());
    bytes[4..].copy_from_slice(&weight.to_le_bytes());
    bytes
}

fn write_entry_list(blob: &mut Blob, field: usize, entries: &[(u32, f32)]) {
    blob.patch_u32(field, entries.len() as u32);
    if entries.is_empty() {
        blob.patch_i32(field + 4, 0);
        return;
    }
    let start = blob.pos();
    for (text, weight) in entries {
        blob.data.extend_from_slice(&entry(*text, *weight));
    }
    blob.patch_rel(field + 4, start);
}

fn write_code(blob: &mut Blob, field: usize, code: &[i32]) {
    blob.patch_u32(field, code.len() as u32);
    if code.is_empty() {
        blob.patch_i32(field + 4, 0);
        return;
    }
    let start = blob.pos();
    for syllable in code {
        blob.put_i32(*syllable);
    }
    blob.patch_rel(field + 4, start);
}

fn build_fixture() -> Vec<u8> {
    let texts = [
        "0",
        "1",
        "2",
        "3",
        "4",
        "yi",
        "er",
        "liang",
        "lia",
        "san",
        "sa",
        "yi-er-san",
        "yi-er-san-si",
        "yi-er-san-er-yi",
    ];
    let mut strings = StringTableBuilder::new();
    for text in texts {
        strings.add(text, 1.0);
    }
    let string_ids = strings.build();
    let ids: HashMap<&str, u32> = texts.iter().copied().zip(string_ids).collect();

    let mut blob = Blob::new();
    // format[32] + checksum + counts + offsets + reserved/string table
    blob.data[.."Rime::Table/4.0".len()].copy_from_slice(b"Rime::Table/4.0");
    blob.patch_u32(36, 5); // num_syllables
    blob.patch_u32(40, 8); // num_entries

    // Syllabary: 0..4
    let syllabary = blob.pos();
    blob.patch_rel(44, syllabary);
    blob.put_u32(5);
    for id in 0..5 {
        let key = id.to_string();
        blob.put_u32(ids[key.as_str()]);
    }

    // HeadIndex
    let head = blob.pos();
    blob.patch_rel(48, head);
    blob.put_u32(5);
    let nodes = blob.pos();
    blob.data.resize(nodes + 5 * 12, 0);

    write_entry_list(&mut blob, nodes + 12, &[(ids["yi"], 1.0)]);
    write_entry_list(
        &mut blob,
        nodes + 24,
        &[(ids["er"], 1.0), (ids["liang"], 2.0), (ids["lia"], 3.0)],
    );
    write_entry_list(
        &mut blob,
        nodes + 36,
        &[(ids["san"], 1.0), (ids["sa"], 2.0)],
    );

    // trunk level 1: key 2 -> level 2
    let trunk1 = blob.pos();
    blob.patch_rel(nodes + 12 + 8, trunk1);
    blob.put_u32(1);
    let trunk1_node = blob.pos();
    blob.put_i32(2);
    blob.put_u32(0); // entries.size
    blob.put_u32(0); // entries.at
    let trunk1_next = trunk1_node + 12;
    blob.put_u32(0); // next_level placeholder

    // trunk level 2: key 3 -> tail
    let trunk2 = blob.pos();
    blob.patch_rel(trunk1_next, trunk2);
    blob.put_u32(1);
    let trunk2_node = blob.pos();
    blob.put_i32(3);
    blob.put_u32(0); // entries.size
    blob.put_u32(0); // entries.at
    let trunk2_next = trunk2_node + 12;
    blob.put_u32(0); // next_level placeholder
    write_entry_list(&mut blob, trunk2_node + 4, &[(ids["yi-er-san"], 1.0)]);

    // tail: two long entries
    let tail = blob.pos();
    blob.patch_rel(trunk2_next, tail);
    blob.put_u32(2);
    let tail_entries = blob.pos();
    blob.data.resize(tail_entries + 32, 0);
    for (i, (text, code)) in [("yi-er-san-si", &[4][..]), ("yi-er-san-er-yi", &[2, 1][..])]
        .into_iter()
        .enumerate()
    {
        let long_entry = tail_entries + i * 16;
        write_code(&mut blob, long_entry, code);
        blob.patch_u32(long_entry + 8, ids[text]);
        blob.data[long_entry + 12..long_entry + 16].copy_from_slice(&1.0f32.to_le_bytes());
    }

    // string table image
    blob.align(8);
    let image = strings.dump();
    let image_pos = blob.pos();
    blob.patch_rel(60, image_pos);
    blob.patch_u32(64, image.len() as u32);
    blob.data.extend_from_slice(&image);
    blob.data
}

#[test]
fn integrity_test() {
    let table = Table::from_bytes(build_fixture()).unwrap();
    assert!(!table.bytes().is_empty());
    assert_eq!(table.num_syllables(), 5);
}

#[test]
fn simple_query() {
    let table = Table::from_bytes(build_fixture()).unwrap();
    assert_eq!(table.get_syllable_by_id(0), "0");
    assert_eq!(table.get_syllable_by_id(3), "3");
    assert_eq!(table.get_syllable_by_id(4), "4");
    assert_eq!(table.num_syllables(), 5);
    assert_eq!(table.num_entries(), 8);

    let mut words = table.query_words(1);
    assert!(!words.exhausted());
    assert_eq!(words.remaining(), 1);
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "yi");
    assert_eq!(words.entry().unwrap().weight, 1.0);
    assert!(!words.next());

    let mut words = table.query_words(2);
    assert_eq!(words.remaining(), 3);
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "er");
    assert!(words.next());
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "liang");
    assert!(words.next());
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "lia");

    let mut words = table.query_words(3);
    assert_eq!(words.remaining(), 2);
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "san");
    assert!(words.next());
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "sa");

    let mut phrases = table.query_phrases(&[1, 2, 3]);
    assert!(!phrases.exhausted());
    assert_eq!(phrases.remaining(), 1);
    assert_eq!(table.get_entry_text(phrases.entry().unwrap()), "yi-er-san");
    assert!(phrases.extra_code().is_none());
    assert!(!phrases.next());

    let mut phrases = table.query_phrases(&[1, 2, 3, 4]);
    assert!(!phrases.exhausted());
    assert_eq!(phrases.remaining(), 2);
    assert_eq!(
        table.get_entry_text(phrases.entry().unwrap()),
        "yi-er-san-si"
    );
    assert_eq!(phrases.extra_code().unwrap(), &[4]);
    assert!(phrases.next());
    assert_eq!(
        table.get_entry_text(phrases.entry().unwrap()),
        "yi-er-san-er-yi"
    );
    assert_eq!(phrases.extra_code().unwrap(), &[2, 1]);
}

#[test]
fn query_with_syllable_graph() {
    let table = Table::from_bytes(build_fixture()).unwrap();
    let mut graph = SyllableGraph {
        input_length: 9,
        interpreted_length: 9,
        ..SyllableGraph::default()
    };
    for (start, end, syllable) in [(0, 2, 1), (2, 4, 2), (4, 7, 3), (7, 9, 4)] {
        graph.vertices.insert(start, SpellingType::NormalSpelling);
        graph.indices.insert(
            start,
            BTreeMap::from([(
                syllable,
                vec![SpellingProperties {
                    spelling_type: SpellingType::NormalSpelling,
                    end_pos: end,
                    credibility: 0.1,
                    ..SpellingProperties::default()
                }],
            )]),
        );
    }

    let result = table.query(&graph, 0).expect("query result");
    assert_eq!(result.len(), 2);
    assert_eq!(result[&2].len(), 1);
    assert_eq!(table.get_entry_text(result[&2][0].entry().unwrap()), "yi");
    assert_eq!(result[&7].len(), 2);
    assert_eq!(
        table.get_entry_text(result[&7][0].entry().unwrap()),
        "yi-er-san"
    );
    assert_eq!(
        table.get_entry_text(result[&7][1].entry().unwrap()),
        "yi-er-san-si"
    );
    assert_eq!(result[&7][1].extra_code().unwrap(), &[4]);
    assert!((result[&7][1].credibility() - 0.3).abs() < 1e-9);
    assert!((result[&7][1].quality_len() - 7.0).abs() < 1e-9);
    assert!(!result.contains_key(&6));

    let result = table.query(&graph, 2).expect("query result");
    assert_eq!(result.len(), 1);
    let accessor = &result[&4][0];
    assert_eq!(table.get_entry_text(accessor.entry().unwrap()), "er");
    let mut accessor = accessor.clone();
    assert!(accessor.next());
    assert_eq!(table.get_entry_text(accessor.entry().unwrap()), "liang");
    assert!(accessor.next());
    assert_eq!(table.get_entry_text(accessor.entry().unwrap()), "lia");
    assert!(!accessor.next());
}

#[test]
fn reads_cpp_built_table() {
    // 由 `Table::Build`生成。
    let table =
        Table::from_bytes(include_bytes!("data/table_cpp.bin").to_vec()).expect("table fixture");
    assert_eq!(table.get_syllable_by_id(0), "0");
    assert_eq!(table.get_syllable_by_id(4), "4");
    assert_eq!(table.num_syllables(), 5);
    assert_eq!(table.num_entries(), 8);

    let mut words = table.query_words(2);
    assert_eq!(words.remaining(), 3);
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "er");
    assert!(words.next());
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "liang");
    assert!(words.next());
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "lia");

    let phrases = table.query_phrases(&[1, 2, 3]);
    assert_eq!(phrases.remaining(), 1);
    assert_eq!(table.get_entry_text(phrases.entry().unwrap()), "yi-er-san");

    let phrases = table.query_phrases(&[1, 2, 3, 4]);
    assert_eq!(phrases.remaining(), 2);
    assert_eq!(
        table.get_entry_text(phrases.entry().unwrap()),
        "yi-er-san-si"
    );
    assert_eq!(phrases.extra_code().unwrap(), &[4]);
}

fn sample_vocabulary() -> storage::Vocabulary {
    use storage::{ShortEntry, Vocabulary, VocabularyPage};
    let entry = |text: &str, code: &[i32]| ShortEntry {
        text: text.to_string(),
        code: code.to_vec(),
        weight: 1.0,
    };
    let mut vocabulary = Vocabulary::default();
    vocabulary.pages.insert(
        1,
        VocabularyPage {
            entries: vec![entry("yi", &[1])],
            next_level: Some(Vocabulary::default()),
        },
    );
    let mut lv2 = Vocabulary::default();
    lv2.pages.insert(
        2,
        VocabularyPage {
            entries: Vec::new(),
            next_level: Some(Vocabulary::default()),
        },
    );
    let mut lv3 = Vocabulary::default();
    lv3.pages.insert(
        3,
        VocabularyPage {
            entries: vec![entry("yi-er-san", &[1, 2, 3])],
            next_level: Some(Vocabulary::default()),
        },
    );
    let mut lv4 = Vocabulary::default();
    lv4.pages.insert(
        -1,
        VocabularyPage {
            entries: vec![
                entry("yi-er-san-si", &[1, 2, 3, 4]),
                entry("yi-er-san-er-yi", &[1, 2, 3, 2, 1]),
            ],
            next_level: None,
        },
    );
    lv3.pages.get_mut(&3).unwrap().next_level = Some(lv4);
    lv2.pages.get_mut(&2).unwrap().next_level = Some(lv3);
    vocabulary.pages.get_mut(&1).unwrap().next_level = Some(lv2);
    vocabulary.pages.insert(
        2,
        VocabularyPage {
            entries: vec![entry("er", &[2]), entry("liang", &[2]), entry("lia", &[2])],
            next_level: None,
        },
    );
    vocabulary.pages.insert(
        3,
        VocabularyPage {
            entries: vec![entry("san", &[3]), entry("sa", &[3])],
            next_level: None,
        },
    );
    vocabulary
}

#[test]
fn build_and_reload_semantics() {
    let syllabary: Vec<String> = ["0", "1", "2", "3", "4"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let table = Table::build(&syllabary, &sample_vocabulary(), 8, 17).unwrap();
    assert_eq!(table.dict_file_checksum(), 17);
    assert_eq!(table.get_syllable_by_id(2), "2");
    let words = table.query_words(2);
    assert_eq!(words.remaining(), 3);
    assert_eq!(table.get_entry_text(words.entry().unwrap()), "er");
    let phrases = table.query_phrases(&[1, 2, 3, 4]);
    assert_eq!(phrases.remaining(), 2);
    assert_eq!(
        table.get_entry_text(phrases.entry().unwrap()),
        "yi-er-san-si"
    );

    // 缺少 tail page -1 时构建失败（对应 BuilderReleasedAfterSuccessfulRetry 的失败路径）。
    let mut broken = sample_vocabulary();
    let mut lv1 = broken.pages.remove(&1).unwrap();
    let mut lv2 = lv1.next_level.take().unwrap();
    let mut lv3 = lv2.pages.get_mut(&2).unwrap().next_level.take().unwrap();
    lv3.pages.get_mut(&3).unwrap().next_level = Some(storage::Vocabulary::default());
    lv2.pages.get_mut(&2).unwrap().next_level = Some(lv3);
    lv1.next_level = Some(lv2);
    broken.pages.insert(1, lv1);
    assert!(Table::build(&syllabary, &broken, 8, 17).is_err());
}

#[test]
fn compact_single_syllable_output_matches_vocabulary() {
    use storage::{
        CompactDictEntryList, CompactEntry, ShortEntry, TableBuilder, Vocabulary, VocabularyPage,
    };
    let syllabary: Vec<String> = ["a", "b", "c"].iter().map(|s| s.to_string()).collect();
    let mut vocabulary = Vocabulary::default();
    vocabulary.pages.insert(
        0,
        VocabularyPage {
            entries: vec![
                ShortEntry {
                    text: "first".into(),
                    code: vec![0],
                    weight: 1.0,
                },
                ShortEntry {
                    text: "second".into(),
                    code: vec![0],
                    weight: 2.0,
                },
            ],
            next_level: None,
        },
    );
    vocabulary.pages.insert(
        1,
        VocabularyPage {
            entries: vec![ShortEntry {
                text: "third".into(),
                code: vec![1],
                weight: 3.0,
            }],
            next_level: None,
        },
    );

    let mut from_vocabulary = TableBuilder::new(&syllabary, 3, 17);
    from_vocabulary.build(&vocabulary).unwrap();
    let vocabulary_bytes = from_vocabulary.table().unwrap().bytes().to_vec();

    let compact = CompactDictEntryList {
        text: "firstsecondthird".to_string(),
        entries: vec![
            CompactEntry {
                text_offset: 0,
                text_len: 5,
                syllable_id: 0,
                weight: 1.0,
            },
            CompactEntry {
                text_offset: 5,
                text_len: 6,
                syllable_id: 0,
                weight: 2.0,
            },
            CompactEntry {
                text_offset: 11,
                text_len: 5,
                syllable_id: 1,
                weight: 3.0,
            },
        ],
        page_offsets: vec![0, 2, 3, 3],
    };
    let mut from_compact = TableBuilder::new(&syllabary, 3, 17);
    from_compact.build_compact(&compact).unwrap();
    assert_eq!(from_compact.table().unwrap().bytes(), vocabulary_bytes);
}

#[test]
fn builder_released_after_successful_retry() {
    let syllabary: Vec<String> = ["0", "1", "2", "3", "4"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let mut builder = storage::TableBuilder::new(&syllabary, 8, 0);
    let mut vocabulary = sample_vocabulary();
    let mut lv1 = vocabulary.pages.remove(&1).unwrap();
    let mut lv2 = lv1.next_level.take().unwrap();
    let mut lv3 = lv2.pages.get_mut(&2).unwrap().next_level.take().unwrap();
    let full_lv4 = lv3.pages.get_mut(&3).unwrap().next_level.take().unwrap();
    lv3.pages.get_mut(&3).unwrap().next_level = Some(storage::Vocabulary::default());
    lv2.pages.get_mut(&2).unwrap().next_level = Some(lv3);
    lv1.next_level = Some(lv2);
    vocabulary.pages.insert(1, lv1);

    assert!(builder.build(&vocabulary).is_err());
    assert!(builder.has_builder());

    let mut lv1 = vocabulary.pages.remove(&1).unwrap();
    let mut lv2 = lv1.next_level.take().unwrap();
    let mut lv3 = lv2.pages.get_mut(&2).unwrap().next_level.take().unwrap();
    lv3.pages.get_mut(&3).unwrap().next_level = Some(full_lv4);
    lv2.pages.get_mut(&2).unwrap().next_level = Some(lv3);
    lv1.next_level = Some(lv2);
    vocabulary.pages.insert(1, lv1);

    assert!(builder.build(&vocabulary).is_ok());
    assert!(!builder.has_builder());
    let words = builder.table().unwrap().query_words(2);
    assert_eq!(words.remaining(), 3);
}
