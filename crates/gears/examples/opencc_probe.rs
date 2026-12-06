use ferrous_opencc::{OpenCC, config::BuiltinConfig};
fn main() {
    for (name, cfg) in [
        ("t2s", BuiltinConfig::T2s),
        ("s2t", BuiltinConfig::S2t),
        ("s2tw", BuiltinConfig::S2tw),
        ("s2twp", BuiltinConfig::S2twp),
        ("tw2sp", BuiltinConfig::Tw2sp),
    ] {
        let oc = OpenCC::from_config(cfg).unwrap();
        println!(
            "{name}: 裡->{} 里->{} 内存->{} 海内存知己->{} 電話號碼->{}",
            oc.convert("裡"),
            oc.convert("里"),
            oc.convert("内存"),
            oc.convert("海内存知己"),
            oc.convert("電話號碼")
        );
    }
}
