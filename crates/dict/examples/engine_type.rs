//! 用 Engine + ScriptTranslator 跑一次真实词典输入。
//! 用法：cargo run -p dict --example engine_type -- <table> <prism> <input>

use std::sync::Arc;

use dict::translator::ScriptTranslator;
use engine::engine::Engine;

fn main() {
    let table = std::env::args().nth(1).expect("table");
    let prism = std::env::args().nth(2).expect("prism");
    let input = std::env::args().nth(3).expect("input");
    let table = Arc::new(table);
    let prism = Arc::new(prism);
    let mut engine = Engine::create();
    let table_for_factory = Arc::clone(&table);
    let prism_for_factory = Arc::clone(&prism);
    engine.register_translator(
        "script",
        Arc::new(move || {
            Box::new(
                ScriptTranslator::open(
                    std::path::Path::new(table_for_factory.as_str()),
                    std::path::Path::new(prism_for_factory.as_str()),
                )
                .expect("translator"),
            )
        }),
    );
    engine
        .schema_mut()
        .config_mut()
        .set_string("engine/translators/@0", "script");
    engine.apply_schema();
    engine.set_input(&input);
    println!("input={input} has_menu={}", engine.context().has_menu());
    if let Some(menu) = engine.context_mut().menu_mut() {
        for index in 0..menu.candidate_count().min(10) {
            if let Some(candidate) = menu.get_candidate_at(index) {
                println!("{}", candidate.text());
            }
        }
    }
}
