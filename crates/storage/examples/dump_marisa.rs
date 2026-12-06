use storage::StringTableBuilder;

fn main() {
    let path = std::env::args().nth(1).expect("output path");
    let mut builder = StringTableBuilder::new();
    for key in ["alpha", "beta", "中文"] {
        builder.add(key, 1.0);
    }
    builder.build();
    std::fs::write(path, builder.dump()).expect("write image");
}
