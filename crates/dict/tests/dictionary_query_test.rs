//! W4.6 查询接口对齐：多起点 `lookup_all`、`min_end_pos`、`predict_word`、
//! `initial_credibility` 与跨 pack 单一 chunk 优先队列。

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use algo::syllabifier::Syllabifier;
use dict::dictionary::{DictCompiler, Dictionary};
use dict::user_dictionary::UserDictionary;
use engine::syllable::SyllableGraph;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xime-dict-query-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_dict(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(format!("{name}.dict.yaml"));
    std::fs::write(
        &path,
        format!("---\nname: {name}\nversion: \"1\"\n...\n{body}"),
    )
    .unwrap();
    path
}

fn compile(dict: &Path, table: &Path, prism: &Path) -> Dictionary {
    DictCompiler::compile(&[dict], table, prism).unwrap();
    Dictionary::open(table, prism).unwrap()
}

fn graph_for(dictionary: &Dictionary, input: &str) -> SyllableGraph {
    let mut syllabifier = Syllabifier::new("");
    let mut graph = SyllableGraph::default();
    syllabifier.build_syllable_graph(input, dictionary.prism(), &mut graph);
    graph
}

#[test]
fn lookup_all_groups_by_start_and_respects_min_end_pos() {
    let dir = temp_dir("lookup-all");
    let dict = write_dict(
        &dir,
        "query_all",
        "甲\ta\t10\n乙\tb\t10\n甲乙\ta b\t20\n丙\tc\t10\n丙丁\tb c\t20\n",
    );
    let table = dir.join("query_all.table.bin");
    let prism = dir.join("query_all.prism.bin");
    let dictionary = compile(&dict, &table, &prism);
    let graph = graph_for(&dictionary, "abc");

    let all = dictionary.lookup_all(&graph, &[0, 1, 2], None, false, 0);
    let texts = |start: i32, end: i32| -> Vec<String> {
        all.get(&start)
            .and_then(|buckets| buckets.get(&end))
            .map(|entries| entries.iter().map(|entry| entry.text.clone()).collect())
            .unwrap_or_default()
    };
    assert_eq!(texts(0, 1), vec!["甲"]);
    assert_eq!(texts(0, 2), vec!["甲乙"]);
    assert_eq!(texts(1, 2), vec!["乙"]);
    assert_eq!(texts(1, 3), vec!["丙丁"]);
    assert_eq!(texts(2, 3), vec!["丙"]);

    let filtered = dictionary.lookup_all(&graph, &[0, 1, 2], None, false, 2);
    for start in 0..3usize {
        let single = dictionary
            .lookup_full(&graph, start, None, false, 0.0, 2)
            .unwrap_or_default();
        let multi = filtered.get(&(start as i32)).cloned().unwrap_or_default();
        for (end, entries) in &single {
            let other = multi.get(end).expect("same bucket");
            assert_eq!(
                entries.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(),
                other.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(),
            );
        }
    }
    assert!(
        filtered
            .get(&0)
            .is_none_or(|buckets| !buckets.contains_key(&1)),
        "min_end_pos 应裁掉旧桶"
    );
    assert!(
        dictionary
            .lookup_all(&graph, &[], None, false, 0)
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lookup_full_predict_word_initial_credibility_and_min_end_pos() {
    let dir = temp_dir("lookup-full");
    let dict = write_dict(&dir, "query_full", "单\ta\t10\n五字\ta b c d e\t5\n");
    let table = dir.join("query_full.table.bin");
    let prism = dir.join("query_full.prism.bin");
    let dictionary = compile(&dict, &table, &prism);
    let graph = graph_for(&dictionary, "abcd");

    assert!(
        dictionary
            .lookup(&graph, 0, None)
            .is_none_or(|buckets| !buckets.contains_key(&4)),
        "关闭 predict_word 不应产生长码预测桶"
    );
    let predicted = dictionary
        .lookup_full(&graph, 0, None, true, 0.0, 0)
        .expect("predict lookup");
    let bucket = predicted.get(&4).expect("end pos 4");
    let entry = bucket
        .iter()
        .find(|entry| entry.text == "五字")
        .expect("五字");
    assert_eq!(entry.matching_code_size, 4);
    assert_eq!(entry.code.len(), 5);
    assert!(entry.is_predictive_match());

    let boosted = dictionary
        .lookup_full(&graph, 0, None, true, 2.0, 0)
        .expect("boosted lookup");
    let boosted_weight = boosted[&4]
        .iter()
        .find(|entry| entry.text == "五字")
        .expect("五字 boosted")
        .weight;
    assert!((boosted_weight - entry.weight - 2.0).abs() < 1e-9);

    let from_two = dictionary
        .lookup_full(&graph, 0, None, true, 0.0, 2)
        .expect("min_end_pos=2");
    assert!(!from_two.contains_key(&1));
    assert!(from_two.contains_key(&4));
    assert!(
        dictionary
            .lookup_full(&graph, 0, None, true, 0.0, 5)
            .is_none()
    );

    let mut blacklist = BTreeSet::new();
    blacklist.insert("单".to_string());
    let filtered = dictionary.lookup_full(&graph, 0, Some(&blacklist), false, 0.0, 0);
    assert!(filtered.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn lookup_uses_single_priority_queue_across_packs() {
    let dir = temp_dir("multi-pack-queue");
    let primary = write_dict(&dir, "query_primary", "高\ta\t10\n低\ta\t1\n");
    let pack = write_dict(&dir, "query_pack", "中\ta\t5\n");
    let primary_table = dir.join("query_primary.table.bin");
    let primary_prism = dir.join("query_primary.prism.bin");
    let dictionary = compile(&primary, &primary_table, &primary_prism);

    let syllabary: Vec<String> = (0..dictionary.table().num_syllables())
        .map(|id| dictionary.table().get_syllable_by_id(id as i32))
        .collect();
    let pack_table = dir.join("query_pack.table.bin");
    DictCompiler::compile_pack(&[pack.as_path()], &pack_table, &syllabary).unwrap();

    let dictionary = Dictionary::open_with_packs(
        &primary_table,
        &primary_prism,
        std::slice::from_ref(&pack_table),
    )
    .unwrap();
    let graph = graph_for(&dictionary, "a");
    let buckets = dictionary.lookup(&graph, 0, None).expect("lookup");
    let texts: Vec<&str> = buckets[&1].iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, vec!["高", "中", "低"]);

    // LookupWords：首个 chunk 先出头一条，随后剩余 chunk 一并按堆序弹出
    // （对齐 C++ DictEntryIterator::FindNextEntry 首次 Next 后的 Sort）。
    let words: Vec<String> = dictionary
        .lookup_words("a", false)
        .into_iter()
        .map(|entry| entry.text)
        .collect();
    assert_eq!(words, vec!["高", "中", "低"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn user_dictionary_lookup_options_filter_by_min_end_and_add_credibility() {
    let dir = temp_dir("user-options");
    let dict = write_dict(&dir, "user_query", "你\tni\t10\n");
    let table = dir.join("user_query.table.bin");
    let prism = dir.join("user_query.prism.bin");
    let dictionary = compile(&dict, &table, &prism);
    let graph = graph_for(&dictionary, "ni");
    let syllabary: Vec<String> = (0..dictionary.table().num_syllables())
        .map(|id| dictionary.table().get_syllable_by_id(id as i32))
        .collect();

    let mut user = UserDictionary::new();
    user.set_syllabary(syllabary);
    assert!(user.add_raw("ni \t你", "c=1 d=0.5 t=1"));
    let base = user.lookup_phrases_with_options(&graph, "ni", 0, 0, 0, 0.0, 0, "");
    let entry = base.get(&2).expect("end 2").first().expect("entry");
    assert_eq!(entry.text, "你");

    let boosted = user.lookup_phrases_with_options(&graph, "ni", 0, 0, 0, 5.0, 0, "");
    let boosted_weight = boosted[&2][0].weight;
    assert!((boosted_weight - entry.weight - 5.0).abs() < 1e-9);

    assert!(
        user.lookup_phrases_with_options(&graph, "ni", 0, 0, 0, 0.0, 3, "")
            .is_empty()
    );
    assert!(
        !user
            .lookup_phrases_with_options(&graph, "ni", 0, 0, 0, 0.0, 2, "")
            .is_empty()
    );
    assert!(
        user.lookup_phrases_with_options(&graph, "ni", 2, 0, 0, 0.0, 0, "")
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(dir);
}
