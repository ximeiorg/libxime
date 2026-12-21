use std::sync::Arc;

use engine::candidate::SimpleCandidate;
use engine::translation::{FifoTranslation, Translation};
use engine::translator::Translator;

use crate::runtime::LuaRuntime;

/// A `lua_translator@*module` component.
pub struct LuaTranslator {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
}

impl LuaTranslator {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        if let Ok(runtime) = runtime.lock() {
            runtime.init_component(&module);
        }
        Self { runtime, module }
    }
}

impl Translator for LuaTranslator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &engine::segmentation::Segmentation,
    ) -> Option<Box<dyn Translation>> {
        let full_input = segmentation.input().to_string();
        let output = {
            let runtime = self.runtime.lock().ok()?;
            // C++ 的 ctx 是活指针：translator 随时看到当前真实组合（含段
            // status）。Rust 影子在调用前刷新，避免拿到上一轮分段。
            runtime.set_engine_composition(segmentation);
            runtime.run_translator_with_input(&self.module, input, &full_input)?
        };
        let mut result = FifoTranslation::new();
        for item in output {
            let candidate = SimpleCandidate::new(
                if item.kind.is_empty() {
                    "Simple"
                } else {
                    &item.kind
                },
                item.start.max(0) as usize,
                item.end.max(0) as usize,
                item.text,
            )
            .with_comment(item.comment)
            .with_quality(item.quality);
            result.append(Arc::new(candidate));
        }
        if result.size() == 0 {
            None
        } else {
            Some(Box::new(result))
        }
    }
}
