//! 移植自上游同名测试 的增量/全量等价性测试。
#![allow(clippy::needless_range_loop)]

use std::collections::BTreeMap;

use engine::poet::{Poet, PoetEntry, WordGraph};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        self.0
    }
    fn range(&mut self, low: i32, high: i32) -> i32 {
        low + (self.next() % (high - low + 1) as u64) as i32
    }
}

fn run_scenario(seed: u64, max_len: usize) {
    let mut buckets: Vec<std::collections::BTreeMap<(i32, i32), Vec<PoetEntry>>> =
        (0..=max_len).map(|_| Default::default()).collect();
    for len in 2..=max_len {
        let mut rng = Lcg(seed.wrapping_add(len as u64));
        for start in 0..=len.saturating_sub(2) {
            let count = rng.range(1, 3);
            let mut entries = Vec::new();
            for index in 0..count {
                entries.push(PoetEntry {
                    text: format!("w{start}_{len}_{index}"),
                    weight: -(rng.range(1, 800) as f64) / 100.0,
                    ..Default::default()
                });
            }
            buckets[len].insert((start as i32, len as i32), entries);
        }
    }

    let mut incremental = WordGraph::new();
    let mut full = WordGraph::new();
    for len in 2..=max_len {
        for (key, entries) in &buckets[len] {
            incremental
                .entry(key.0)
                .or_default()
                .insert(key.1, entries.clone());
            full.entry(key.0)
                .or_default()
                .insert(key.1, entries.clone());
        }
        let poet = Poet::new();
        let incremental_sentence = poet.make_sentence_incremental(&incremental, len);
        let full_sentence = poet.make_sentence(&full, len);
        assert_eq!(incremental_sentence, full_sentence, "seed={seed} len={len}");
    }
}

#[test]
fn dynamic_programming_incremental_matches_full_run() {
    for seed in 1..=50 {
        run_scenario(seed, 14);
    }
}

#[test]
fn beam_search_incremental_matches_full_run() {
    for seed in 1..=50 {
        run_scenario(seed, 14);
    }
}

#[test]
fn long_input_incremental_matches_full_run() {
    for seed in 100..=105 {
        run_scenario(seed, 26);
    }
}

#[test]
fn incremental_reuses_prefix_and_matches_full() {
    let mut graph = WordGraph::new();
    graph.insert(
        0,
        BTreeMap::from([(
            2,
            vec![PoetEntry {
                text: "你好".to_string(),
                weight: 1.0,
                ..Default::default()
            }],
        )]),
    );
    graph.insert(
        2,
        BTreeMap::from([(
            3,
            vec![PoetEntry {
                text: "吗".to_string(),
                weight: 2.0,
                ..Default::default()
            }],
        )]),
    );
    let poet = Poet::new();
    let prefix = poet.make_sentence_incremental(&graph, 2).expect("prefix");
    assert_eq!(prefix.text, "你好");
    let incremental = poet.make_sentence_incremental(&graph, 3).expect("full");
    let full = poet.make_sentence(&graph, 3).expect("full");
    assert_eq!(incremental, full);
    assert_eq!(incremental.text, "你好吗");
}

#[test]
fn grammar_can_change_best_sentence() {
    use engine::poet::{Grammar, Poet, PoetEntry, WordGraph};

    struct PenalizeFirst;
    impl Grammar for PenalizeFirst {
        fn query(&self, _context: &str, word: &str, _is_rear: bool) -> f64 {
            if word == "甲" { -10.0 } else { 0.0 }
        }
    }
    let mut graph = WordGraph::new();
    let mut entries = std::collections::BTreeMap::new();
    entries.insert(
        1,
        vec![PoetEntry {
            text: "甲".into(),
            weight: 0.0,
            ..Default::default()
        }],
    );
    graph.insert(0, entries);
    let mut entries = std::collections::BTreeMap::new();
    entries.insert(
        1,
        vec![PoetEntry {
            text: "乙".into(),
            weight: 0.0,
            ..Default::default()
        }],
    );
    graph.insert(0, entries);
    let poet = Poet::new();
    let sentence = poet
        .make_sentence_with_grammar(&graph, 1, Some(&PenalizeFirst))
        .unwrap();
    assert_eq!(sentence.text, "乙");
}

fn entry(text: &str, weight: f64) -> PoetEntry {
    PoetEntry {
        text: text.to_string(),
        weight,
        ..Default::default()
    }
}

fn two_by_two_graph() -> WordGraph {
    let mut graph = WordGraph::new();
    graph.insert(
        0,
        BTreeMap::from([(2, vec![entry("甲", 3.0), entry("乙", 2.0)])]),
    );
    graph.insert(
        2,
        BTreeMap::from([(4, vec![entry("丙", 3.0), entry("丁", 1.0)])]),
    );
    graph
}

#[test]
fn make_sentences_orders_by_weight_and_applies_cutoff() {
    use engine::poet::Poet;

    let graph = two_by_two_graph();
    let poet = Poet::new();
    let all = poet.make_sentences_with_grammar(&graph, 4, "", 4, 100.0, None);
    let texts: Vec<&str> = all.iter().map(|sentence| sentence.text.as_str()).collect();
    assert_eq!(texts, ["甲丙", "乙丙", "甲丁", "乙丁"]);
    assert_eq!(all[0].word_lengths, [2, 2]);

    let cutoff = poet.make_sentences_with_grammar(&graph, 4, "", 4, 0.05, None);
    let texts: Vec<&str> = cutoff
        .iter()
        .map(|sentence| sentence.text.as_str())
        .collect();
    assert_eq!(texts, ["甲丙", "乙丙"]);
}

#[test]
fn make_sentences_feeds_preceding_then_last_two_words_to_grammar() {
    use engine::poet::{Grammar, Poet};
    use std::cell::RefCell;

    struct RecordContexts(RefCell<Vec<String>>);
    impl Grammar for RecordContexts {
        fn query(&self, context: &str, _word: &str, _is_rear: bool) -> f64 {
            self.0.borrow_mut().push(context.to_string());
            0.0
        }
    }

    let mut graph = WordGraph::new();
    graph.insert(0, BTreeMap::from([(1, vec![entry("a", 0.0)])]));
    graph.insert(1, BTreeMap::from([(2, vec![entry("b", 0.0)])]));
    graph.insert(2, BTreeMap::from([(3, vec![entry("c", 0.0)])]));
    let recorder = RecordContexts(RefCell::new(Vec::new()));
    let poet = Poet::new();
    let sentences = poet.make_sentences_with_grammar(&graph, 3, "前文", 2, 100.0, Some(&recorder));
    assert_eq!(sentences.len(), 1);
    assert_eq!(sentences[0].text, "abc");
    assert_eq!(*recorder.0.borrow(), ["前文", "a", "ab"]);
}

#[test]
fn single_beam_sentence_uses_preceding_and_last_two_word_context() {
    use engine::poet::{Grammar, Poet};
    use std::cell::RefCell;

    struct LastTwoContext(RefCell<Vec<String>>);
    impl Grammar for LastTwoContext {
        fn query(&self, context: &str, word: &str, _is_rear: bool) -> f64 {
            self.0.borrow_mut().push(format!("{context}|{word}"));
            // 「丁」只在最近两词上下文「乙丙」下受偏爱；旧实现用整句
            // 「甲乙丙」会误判。
            if word == "丁" && context == "乙丙" {
                10.0
            } else if word == "丁" {
                -10.0
            } else {
                0.0
            }
        }
    }

    let mut graph = WordGraph::new();
    graph.insert(0, BTreeMap::from([(1, vec![entry("甲", 0.0)])]));
    graph.insert(1, BTreeMap::from([(2, vec![entry("乙", 0.0)])]));
    graph.insert(2, BTreeMap::from([(3, vec![entry("丙", 0.0)])]));
    graph.insert(
        3,
        BTreeMap::from([(4, vec![entry("丁", 0.0), entry("戊", 0.0)])]),
    );
    let recorder = LastTwoContext(RefCell::new(Vec::new()));
    let poet = Poet::new();
    let sentence = poet
        .make_sentence_with_context(&graph, 4, "前文", Some(&recorder), true)
        .expect("sentence");
    assert_eq!(sentence.text, "甲乙丙丁");
    let queried = recorder.0.borrow();
    let seen: Vec<&str> = queried.iter().map(String::as_str).collect();
    assert!(seen.contains(&"前文|甲"), "{seen:?}");
    assert!(seen.contains(&"甲|乙"), "{seen:?}");
    assert!(seen.contains(&"甲乙|丙"), "{seen:?}");
    assert!(seen.contains(&"乙丙|丁"), "{seen:?}");
    assert!(
        !seen.iter().any(|item| item.starts_with("甲乙丙|")),
        "{seen:?}"
    );
}

#[test]
fn left_associate_prefers_larger_word_lengths_on_equal_weight() {
    use engine::poet::{CompareStyle, Poet};

    let mut graph = WordGraph::new();
    graph.insert(
        0,
        BTreeMap::from([(1, vec![entry("丙", 0.0)]), (2, vec![entry("甲", 0.0)])]),
    );
    graph.insert(1, BTreeMap::from([(3, vec![entry("丁", 0.0)])]));
    graph.insert(2, BTreeMap::from([(3, vec![entry("乙", 0.0)])]));
    let poet = Poet::new();
    // 等权两种切分：脚本 CompareWeight 保留先插入的 [1,2]；码表
    // LeftAssociateCompare 认为 [1,2] < [2,1]，替换为 [2,1]。
    let weighted = poet
        .make_sentence_with_context_and_compare(&graph, 3, "", None, true, CompareStyle::Weight)
        .expect("weighted");
    assert_eq!(weighted.text, "丙丁");
    let left = poet
        .make_sentence_with_context_and_compare(
            &graph,
            3,
            "",
            None,
            true,
            CompareStyle::LeftAssociate,
        )
        .expect("left");
    assert_eq!(left.text, "甲乙");
    assert_eq!(left.word_lengths, [2, 1]);
}

#[test]
fn left_associate_prefers_fewer_words_on_equal_weight() {
    use engine::poet::{CompareStyle, Poet};

    // 三词路径先到达终点；两词路径后用更大词条权重抵消少一次的固定惩罚。
    let two_word_weight = engine::poet::GRAMMAR_PENALTY / 2.0;
    let mut graph = WordGraph::new();
    graph.insert(0, BTreeMap::from([(1, vec![entry("甲", 0.0)])]));
    graph.insert(1, BTreeMap::from([(2, vec![entry("乙", 0.0)])]));
    graph.insert(2, BTreeMap::from([(4, vec![entry("丙", 0.0)])]));
    let edges = graph.get_mut(&0).expect("edges");
    edges.insert(3, vec![entry("丁", two_word_weight)]);
    graph.insert(3, BTreeMap::from([(4, vec![entry("戊", two_word_weight)])]));
    let poet = Poet::new();
    let weighted = poet
        .make_sentence_with_context_and_compare(&graph, 4, "", None, true, CompareStyle::Weight)
        .expect("weighted");
    assert_eq!(weighted.text, "甲乙丙");
    let left = poet
        .make_sentence_with_context_and_compare(
            &graph,
            4,
            "",
            None,
            true,
            CompareStyle::LeftAssociate,
        )
        .expect("left");
    assert_eq!(left.text, "丁戊");
    assert_eq!(left.word_lengths, [3, 1]);
}

#[test]
fn incremental_grammar_matches_full_and_tracks_preceding_and_grammar_object() {
    use engine::poet::{Grammar, Poet};
    use std::cell::RefCell;

    struct PreferProbe {
        preferred: &'static str,
        contexts: RefCell<Vec<(String, String)>>,
    }
    impl Grammar for PreferProbe {
        fn query(&self, context: &str, word: &str, _is_rear: bool) -> f64 {
            self.contexts
                .borrow_mut()
                .push((context.to_string(), word.to_string()));
            if word == self.preferred { 1.0 } else { 0.0 }
        }
    }

    let mut graph = WordGraph::new();
    graph.insert(0, BTreeMap::from([(1, vec![entry("甲", 0.0)])]));
    graph.insert(1, BTreeMap::from([(2, vec![entry("乙", 0.0)])]));
    graph.insert(
        2,
        BTreeMap::from([(3, vec![entry("丙", 0.0), entry("丁", 0.0)])]),
    );
    let poet = Poet::new();
    let first = PreferProbe {
        preferred: "丙",
        contexts: RefCell::new(Vec::new()),
    };
    let prefix = poet
        .make_sentence_incremental_with_context_and_grammar(&graph, 2, "前文", Some(&first))
        .expect("prefix");
    assert_eq!(prefix.text, "甲乙");
    let incremental = poet
        .make_sentence_incremental_with_context_and_grammar(&graph, 3, "前文", Some(&first))
        .expect("incremental");
    assert_eq!(incremental.text, "甲乙丙");
    let full = poet
        .make_sentence_with_context_and_compare(
            &graph,
            3,
            "前文",
            Some(&first),
            true,
            engine::poet::CompareStyle::Weight,
        )
        .expect("full");
    assert_eq!(incremental, full);
    assert!(
        first
            .contexts
            .borrow()
            .iter()
            .any(|(context, _)| context == "前文")
    );

    let second = PreferProbe {
        preferred: "丁",
        contexts: RefCell::new(Vec::new()),
    };
    let changed = poet
        .make_sentence_incremental_with_context_and_grammar(&graph, 3, "另文", Some(&second))
        .expect("changed grammar");
    assert_eq!(changed.text, "甲乙丁");
    let changed_full = poet
        .make_sentence_with_context_and_compare(
            &graph,
            3,
            "另文",
            Some(&second),
            true,
            engine::poet::CompareStyle::Weight,
        )
        .expect("changed full");
    assert_eq!(changed, changed_full);
    assert!(
        second
            .contexts
            .borrow()
            .iter()
            .any(|(context, _)| context == "另文")
    );
}

#[test]
fn incremental_grammar_lattice_reuse_matches_full_across_growth() {
    use engine::poet::{CompareStyle, Grammar, Poet};

    struct WeightedGrammar;
    impl Grammar for WeightedGrammar {
        fn query(&self, context: &str, word: &str, is_rear: bool) -> f64 {
            let context_score = context.bytes().map(u64::from).sum::<u64>() as f64 * 0.01;
            let word_score = word.bytes().map(u64::from).sum::<u64>() as f64 * 0.02;
            let rear_bonus = if is_rear { 0.5 } else { 0.0 };
            context_score + word_score + rear_bonus
        }
    }

    let grammar = WeightedGrammar;
    for compare in [CompareStyle::Weight, CompareStyle::LeftAssociate] {
        let mut rng = Lcg(99);
        for max_len in [3usize, 6, 12, 20] {
            let poet = Poet::new();
            let mut graph = WordGraph::new();
            for end in 1..=max_len {
                for start in 0..end {
                    if rng.next().is_multiple_of(3) {
                        continue;
                    }
                    let count = if end == 1 {
                        1
                    } else {
                        rng.range(1, 3) as usize
                    };
                    let entries: Vec<PoetEntry> = (0..count)
                        .map(|index| {
                            let weight = -(rng.range(1, 900) as f64) / 100.0;
                            entry(&format!("{start}_{end}_{index}"), weight)
                        })
                        .collect();
                    graph
                        .entry(start as i32)
                        .or_default()
                        .insert(end as i32, entries);
                }
                if end < 2 {
                    continue;
                }
                let incremental = poet.make_sentence_incremental_with_context_and_compare(
                    &graph,
                    end,
                    "前文",
                    Some(&grammar),
                    compare,
                );
                let full = Poet::new().make_sentence_with_context_and_compare(
                    &graph,
                    end,
                    "前文",
                    Some(&grammar),
                    true,
                    compare,
                );
                assert_eq!(
                    incremental, full,
                    "compare={compare:?} max_len={max_len} end={end}"
                );
            }
        }
    }
}
