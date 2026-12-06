use algo::syllabifier::Syllabifier;
use dict::dictionary::Dictionary;

fn main() {
    let table = std::env::args().nth(1).expect("table");
    let prism = std::env::args().nth(2).expect("prism");
    let code = std::env::args().nth(3).expect("code");
    let dictionary = Dictionary::open(table.as_ref(), prism.as_ref()).unwrap();
    let mut syllabifier = Syllabifier::new("");
    let mut graph = engine::syllable::SyllableGraph::default();
    syllabifier.build_syllable_graph(&code, dictionary.prism(), &mut graph);
    eprintln!("indices={:?}", graph.indices);
    let result = dictionary.lookup(&graph, 0, None);
    if let Some(result) = result {
        for (end, entries) in result {
            eprintln!("end {end}: {}", entries.len());
            for entry in entries.iter().take(40) {
                eprintln!("  {} {:?}", entry.text, entry.weight);
            }
        }
    }
}
