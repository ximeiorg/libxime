fn main() {
    let path = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let codes = dict::dictionary::collect_char_codes(&[path]).unwrap();
    eprintln!("chars={}", codes.len());
    for ch in ["〇", "一", "八", "的", "我", "你"] {
        eprintln!("{ch}: {:?}", codes.get(ch));
    }
}
