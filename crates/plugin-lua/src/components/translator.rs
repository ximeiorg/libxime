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
        _segmentation: &engine::segmentation::Segmentation,
    ) -> Option<Box<dyn Translation>> {
        let output = self
            .runtime
            .lock()
            .ok()?
            .run_translator(&self.module, input)?;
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
