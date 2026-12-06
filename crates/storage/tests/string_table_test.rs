//! 移植自 `librime/test/string_table_test.cc` 的 1/2（AlignedImage、
//! LegacyUnalignedImageOwnsItsData）。

use storage::{INVALID_STRING_ID, StringTable, StringTableBuilder};

fn make_image() -> Vec<u8> {
    let mut builder = StringTableBuilder::new();
    builder.add("alpha", 1.0);
    builder.add("beta", 1.0);
    builder.build();
    builder.dump()
}

#[test]
fn aligned_image() {
    let image = make_image();
    let table = StringTable::from_image(&image).unwrap();
    assert!(table.has_key("alpha"));
    assert!(table.has_key("beta"));
    assert_eq!(table.get_string(table.lookup("alpha")).unwrap(), "alpha");
    assert_eq!(table.lookup("missing"), INVALID_STRING_ID);
}

#[test]
fn legacy_unaligned_image_owns_its_data() {
    let image = make_image();
    let mut storage = vec![0u8; image.len() + 8];
    storage[4..4 + image.len()].copy_from_slice(&image);
    let table = StringTable::from_image(&storage[4..4 + image.len()]).unwrap();
    // 源数据清零后仍可查询，说明镜像已被复制而非借用。
    storage.fill(0);
    assert!(table.has_key("alpha"));
    assert!(table.has_key("beta"));
    assert_eq!(table.get_string(table.lookup("beta")).unwrap(), "beta");
}

#[test]
fn reads_cpp_marisa_image() {
    // 由 C++ marisa 0.3.1 生成：alpha/beta/中文。
    let image = include_bytes!("data/marisa_cpp.bin");
    let table = StringTable::from_image(image).expect("C++ MARISA image");
    assert!(table.has_key("alpha"));
    assert!(table.has_key("beta"));
    assert!(table.has_key("中文"));
    assert_eq!(table.get_string(table.lookup("alpha")).unwrap(), "alpha");
    assert_eq!(table.get_string(table.lookup("beta")).unwrap(), "beta");
    assert_eq!(table.get_string(table.lookup("中文")).unwrap(), "中文");
}

#[test]
fn new_table_image_is_aligned() {
    use storage::{ShortEntry, TableBuilder, Vocabulary, VocabularyPage};
    let syllabary = vec!["alpha".to_string()];
    let mut vocabulary = Vocabulary::default();
    vocabulary.pages.insert(
        0,
        VocabularyPage {
            entries: vec![ShortEntry {
                text: "alpha".into(),
                code: vec![0],
                weight: 1.0,
            }],
            next_level: None,
        },
    );
    let mut builder = TableBuilder::new(&syllabary, 1, 0);
    builder.build(&vocabulary).unwrap();
    let table = builder.table().unwrap();
    let bytes = table.bytes();
    let relative = i32::from_le_bytes(bytes[60..64].try_into().unwrap());
    let image_pos = 60i64 + i64::from(relative);
    assert_eq!(image_pos % 8, 0);
    assert_eq!(table.get_syllable_by_id(0), "alpha");
}

#[test]
fn new_reverse_images_are_aligned() {
    use std::collections::BTreeMap;

    use storage::{ReverseDb, ReverseEntry};
    let syllabary = vec!["alpha".to_string()];
    let entries = vec![ReverseEntry::new("alpha", 0, 1.0)];
    let db = ReverseDb::build(&syllabary, &entries, &BTreeMap::new(), 0).unwrap();
    let path = std::env::temp_dir().join(format!(
        "xime-string-table-reverse-{}.bin",
        std::process::id()
    ));
    db.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    let key_pos = 48i64 + i64::from(i32::from_le_bytes(bytes[48..52].try_into().unwrap()));
    let value_pos = 56i64 + i64::from(i32::from_le_bytes(bytes[56..60].try_into().unwrap()));
    assert_eq!(key_pos % 8, 0);
    assert_eq!(value_pos % 8, 0);
    assert_eq!(db.lookup("alpha").as_deref(), Some("alpha"));
}

#[test]
fn allocate_bytes_at_eight_byte_boundary() {
    use storage::ByteAllocator;
    let mut allocator = ByteAllocator::new(4096);
    for prefix in 1..=8 {
        assert!(allocator.allocate::<u8>().is_some());
        assert!(allocator.allocate_aligned_bytes(prefix, 1).is_some());
        let offset = allocator.allocate_aligned_bytes(17, 8).unwrap();
        assert_eq!(offset % 8, 0);
    }
}
