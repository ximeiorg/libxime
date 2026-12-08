use std::sync::Arc;

use crate::runtime::LuaRuntime;

/// A `lua_segmentor@*module` component.
pub struct LuaSegmentor {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
}

impl LuaSegmentor {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        if let Ok(runtime) = runtime.lock() {
            runtime.init_component(&module);
        }
        Self { runtime, module }
    }
}

impl engine::segmentor::Segmentor for LuaSegmentor {
    fn proceed(
        &mut self,
        segmentation: &mut engine::segmentation::Segmentation,
        _context: &engine::context::Context,
    ) -> bool {
        let input = segmentation.input().to_string();
        let Ok(runtime) = self.runtime.lock() else {
            return true;
        };
        let Some((accepted, segments)) = runtime.run_segmentor(&self.module, &input) else {
            return true;
        };
        if !accepted {
            return false;
        }
        for (start, end, tags) in segments {
            let mut segment = engine::segmentation::Segment::new(start, end);
            for tag in tags {
                segment.tags.insert(tag);
            }
            segmentation.add_segment(segment);
            segmentation.forward();
        }
        segmentation.trim();
        true
    }
}
