//! 重新生成 `tools/oracle-fixtures/zh.gram`（W2.6 上下文建议差分夹具）。
//!
//! 四条搭配，各对应一个用例口径（值为语法权重，入库取 `ln`）：
//! - `你好世`：提交历史 preceding（`contextual-nihao-shijie`），组内抬升「世」；
//! - `把世`：fluid `GetTextBefore` preceding；权重压低到「是/世」权重差之下，
//!   配合 `是$` 暴露 `is_rear` 的段切片口径；
//! - `你世`：码表 contextual（table 类型组）；
//! - `是$`：rear 查询条目（is_rear 候选的尾随加分）。
//!
//! 运行：`cargo run -p plugin-octagram --example gen_fixture_gram`

use plugin_octagram::{GramDb, GramDbBuilder, GrammarConfig, Octagram};

fn main() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/oracle-fixtures/zh.gram");
    let data = vec![
        ("你好世".to_string(), 1e8_f64),
        ("把世".to_string(), 12_f64.exp()),
        ("你世".to_string(), 1e8_f64),
        ("是$".to_string(), 20_f64.exp()),
    ];
    GramDbBuilder::save(&path, &data).expect("write zh.gram");
    // 自检：重开并验证搭配/rear 条目可命中（默认 penalty 配置）。
    let grammar = Octagram::new(
        GrammarConfig::default(),
        Some(std::sync::Arc::new(
            GramDb::open(&path).expect("reopen zh.gram"),
        )),
    );
    println!("wrote {}", path.display());
    println!("你好+世 = {}", grammar.query("你好", "世", false));
    println!("你好+是 rear = {}", grammar.query("你好", "是", true));
}
