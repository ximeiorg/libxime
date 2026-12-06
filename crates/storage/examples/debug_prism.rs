use storage::prism::Prism;
fn main() {
    let p = std::fs::read("target/fixtures/wanxiang/build/jichu.dict.prism.bin").unwrap();
    let prism = Prism::from_bytes(&p).unwrap();
    println!(
        "syllables={} spellings={} alphabet_len={}",
        prism.num_syllables(),
        prism.num_spellings(),
        prism.alphabet().len()
    );
    for key in ["ā", "a", "nǐ", "阿"] {
        println!("{key:?}: {:?}", prism.get_value(key.as_bytes()));
    }
    let matches = prism.expand_search("a".as_bytes(), 5);
    println!("expand a: {:?}", matches);
}
