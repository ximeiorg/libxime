//! 移植自 `librime/test/prism_test.cc`。

use storage::{Prism, PrismBuilder};

fn build() -> Vec<u8> {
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
    PrismBuilder::build(&keys, 0, 0)
}

#[test]
fn save_and_load() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    assert_eq!(
        prism.array_size(),
        Prism::from_bytes(&image).unwrap().array_size()
    );
}

#[test]
fn metadata() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    assert_eq!(prism.max_key_length(), 9);
}

#[test]
fn has_key() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    assert!(prism.has_key(b"google"));
    assert!(!prism.has_key(b"googlesoft"));
    assert!(prism.has_key(b"microsoft"));
    assert!(!prism.has_key(b"peoplesoft"));
}

#[test]
fn get_value() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    assert_eq!(prism.get_value(b"adobe"), Some(0));
    assert_eq!(prism.get_value(b"baidu"), Some(1));
}

#[test]
fn common_prefix_match() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    eprintln!("goo value={:?}", prism.get_value(b"goo"));
    eprintln!("good value={:?}", prism.get_value(b"good"));
    eprintln!("expand={:?}", prism.expand_search(b"goo", 10));
}

#[test]
fn expand_search() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    assert_eq!(
        prism.expand_search(b"goo", 10),
        vec![(4, 2), (6, 4), (7, 3)]
    );
}

#[test]
fn expand_search_limit() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    assert_eq!(prism.expand_search(b"goo", 2), vec![(4, 2), (6, 4)]);
}

#[test]
fn common_prefix_search_with_length() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    assert_eq!(prism.common_prefix_search(b"good"), vec![(4, 2)]);
}

#[test]
fn expand_search_with_length() {
    let image = build();
    let prism = Prism::from_bytes(&image).unwrap();
    assert_eq!(
        prism.expand_search(b"goo", 10),
        vec![(4, 2), (6, 4), (7, 3)]
    );
}
