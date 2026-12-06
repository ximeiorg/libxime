use storage::prism::Prism;
use storage::table::Table;
fn main() {
    let p = std::fs::read("target/fixtures/full_compiled/build/rime_ice.prism.bin").unwrap();
    let prism = Prism::from_bytes(&p).unwrap();
    for key in ["ni", "a", "zhong"] {
        println!(
            "{key}: value={:?} has={}",
            prism.get_value(key.as_bytes()),
            prism.has_key(key.as_bytes())
        );
        if let Some(id) = prism.get_value(key.as_bytes()) {
            let table =
                Table::load("target/fixtures/full_compiled/build/rime_ice.table.bin").unwrap();
            let mut accessor = table.query_words(id);
            println!(
                "  id={id} entry={:?} syllable={:?}",
                accessor.entry().map(|e| table.get_entry_text(e)),
                table.get_syllable_by_id(id)
            );
            let mut count = 0;
            while accessor.entry().is_some() {
                count += 1;
                if !accessor.next() {
                    break;
                }
            }
            println!("  count={count}");
        }
    }
}
