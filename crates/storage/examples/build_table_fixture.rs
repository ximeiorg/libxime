use storage::{ShortEntry, Table, Vocabulary, VocabularyPage};

fn main() {
    let path = std::env::args().nth(1).expect("output path");
    let syllabary: Vec<String> = ["0", "1", "2", "3", "4"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let entry = |text: &str, code: &[i32]| ShortEntry {
        text: text.to_string(),
        code: code.to_vec(),
        weight: 1.0,
    };
    let mut vocabulary = Vocabulary::default();
    let mut lv1 = Vocabulary::default();
    lv1.pages.insert(
        2,
        VocabularyPage {
            entries: Vec::new(),
            next_level: Some(Vocabulary::default()),
        },
    );
    let mut lv2 = Vocabulary::default();
    lv2.pages.insert(
        3,
        VocabularyPage {
            entries: vec![entry("yi-er-san", &[1, 2, 3])],
            next_level: Some(Vocabulary::default()),
        },
    );
    let mut tail = Vocabulary::default();
    tail.pages.insert(
        -1,
        VocabularyPage {
            entries: vec![
                entry("yi-er-san-si", &[1, 2, 3, 4]),
                entry("yi-er-san-er-yi", &[1, 2, 3, 2, 1]),
            ],
            next_level: None,
        },
    );
    lv2.pages.get_mut(&3).unwrap().next_level = Some(tail);
    lv1.pages.get_mut(&2).unwrap().next_level = Some(lv2);
    vocabulary.pages.insert(
        1,
        VocabularyPage {
            entries: vec![entry("yi", &[1])],
            next_level: Some(lv1),
        },
    );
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
    let table = Table::build(&syllabary, &vocabulary, 8, 17).expect("build");
    table.save(path).expect("save");
}
