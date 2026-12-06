//! 加载第三方 schema YAML，验证配置模型可读。
//! 用法：cargo run -p config --example load_schema -- <schema.yaml>...

use config::Config;

fn main() {
    let mut failed = 0;
    for path in std::env::args().skip(1) {
        match Config::load_from_file(&path) {
            Ok(config) => {
                let name = config
                    .get_string("schema/schema_id")
                    .or_else(|| config.get_string("schema_id"));
                let keys = config
                    .get_item("")
                    .map(|item| match item {
                        config::ConfigItem::Map(map) => map.len(),
                        _ => 0,
                    })
                    .unwrap_or(0);
                println!("OK   {path}: keys={keys} schema_id={name:?}");
            }
            Err(error) => {
                failed += 1;
                println!("FAIL {path}: {error}");
            }
        }
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
