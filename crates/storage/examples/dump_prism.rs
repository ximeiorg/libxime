use storage::prism::PrismBuilder;

fn main() {
    let path = std::env::args().nth(1).expect("output path");
    let keys: Vec<String> = [
        "google",
        "good",
        "goodbye",
        "microsoft",
        "macrosoft",
        "adobe",
        "yahoo",
        "baidu",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    std::fs::write(path, PrismBuilder::build(&keys, 123, 456)).expect("write");
}
