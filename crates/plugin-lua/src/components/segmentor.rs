use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::runtime::LuaRuntime;

fn next_env_key(module: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("{module}#{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// A `lua_segmentor@*module` component.
pub struct LuaSegmentor {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
    env_key: String,
}

impl Drop for LuaSegmentor {
    fn drop(&mut self) {
        if let Ok(runtime) = self.runtime.lock()
            && let Some(error) = runtime.fini_component_keyed(&self.module, &self.env_key)
        {
            eprintln!(
                "LuaSegmentor::~LuaSegmentor of {} error(2): {error}",
                self.module.trim_start_matches('*')
            );
        }
    }
}

impl LuaSegmentor {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        let env_key = next_env_key(&module);
        if let Ok(runtime) = runtime.lock() {
            runtime.init_component_keyed(&module, &env_key);
        }
        Self {
            runtime,
            module,
            env_key,
        }
    }

    /// 使用已预先 `init_component_keyed` 的 env（schema 装配路径）。
    pub fn bound(
        runtime: Arc<std::sync::Mutex<LuaRuntime>>,
        module: impl Into<String>,
        env_key: impl Into<String>,
    ) -> Self {
        Self {
            runtime,
            module: module.into(),
            env_key: env_key.into(),
        }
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
        runtime.sync_context(_context);
        let Some((accepted, segments)) =
            runtime.run_segmentor_keyed(&self.module, &self.env_key, &input)
        else {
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
