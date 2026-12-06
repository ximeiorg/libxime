//! 用 Table/Prism + Syllabifier 做一次脚本翻译，验证真实词典的输入查询链路。
//! 用法：cargo run -p dict --example type_dict -- <table> <prism> <input>

use algo::syllabifier::Syllabifier;
use dict::dictionary::Dictionary;
use engine::syllable::SyllableGraph;
use storage::prism::Prism;

fn main() {
    let table = std::env::args().nth(1).expect("table");
    let prism_path = std::env::args().nth(2).expect("prism");
    let input = std::env::args().nth(3).expect("input");
    let dictionary =
        Dictionary::open(table.as_ref(), prism_path.as_ref()).expect("open dictionary");
    let prism_bytes = std::fs::read(&prism_path).expect("read prism");
    let prism = Prism::from_bytes(&prism_bytes).expect("parse prism");
    let mut syllabifier = Syllabifier::new("");
    let mut graph = SyllableGraph::default();
    let interpreted = syllabifier.build_syllable_graph(&input, &prism, &mut graph);
    println!("input={input} interpreted={interpreted}");
    let Some(result) = dictionary.lookup(&graph, 0, None) else {
        println!("no candidates");
        return;
    };
    let mut printed = 0;
    let mut groups: Vec<_> = result.into_iter().collect();
    groups.sort_by_key(|(end, _)| std::cmp::Reverse(*end));
    for (end, entries) in groups {
        for entry in entries {
            println!(
                "end={end} {} weight={} code={}",
                entry.text,
                entry.weight,
                dictionary.decode(&entry.code).join(" ")
            );
            printed += 1;
            if printed >= 20 {
                return;
            }
        }
    }
}
