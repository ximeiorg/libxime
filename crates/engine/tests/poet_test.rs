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
