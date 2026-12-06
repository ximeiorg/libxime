use storage::table::Table;
fn main() {
    let table = Table::load("target/fixtures/wanxiang/build/jichu.dict.table.bin").unwrap();
    println!(
        "syllables={} entries={}",
        table.num_syllables(),
        table.num_entries()
    );
    for id in [0, 764, 1403] {
        let mut a = table.query_words(id);
        println!(
            "id={id} syllable={:?} entry={:?}",
            table.get_syllable_by_id(id),
            a.entry().map(|e| table.get_entry_text(e))
        );
        let mut count = 0;
        while a.entry().is_some() {
            count += 1;
            if !a.next() {
                break;
            }
        }
        println!(" count={count}");
    }
}
