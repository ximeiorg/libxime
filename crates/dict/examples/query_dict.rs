//! 查询已编译的 Table/Prism。
//! 用法：cargo run -p dict --example query_dict -- <table> <prism> <code> [predictive]

use dict::dictionary::Dictionary;

fn main() {
    let table = std::env::args().nth(1).expect("table");
    let prism = std::env::args().nth(2).expect("prism");
    let code = std::env::args().nth(3).expect("code");
    let predictive = std::env::args().nth(4).as_deref() == Some("1");
    let dictionary = Dictionary::open(table.as_ref(), prism.as_ref()).expect("open");
    let mut entries = dictionary.lookup_words(&code, predictive);
    println!(
        "code={code} predictive={predictive} entries={}",
        entries.len()
    );
    entries.truncate(20);
    for entry in entries {
        println!(
            "{} weight={} code={}",
            entry.text,
            entry.weight,
            dictionary.decode(&entry.code).join(" ")
        );
    }
}
