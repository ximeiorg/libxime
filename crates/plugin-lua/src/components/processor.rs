use std::sync::Arc;

use crate::runtime::LuaRuntime;

/// A `lua_processor@*module` component.
pub struct LuaProcessor {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
}

impl LuaProcessor {
    pub fn new(runtime: Arc<std::sync::Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
        let module = module.into();
        if let Ok(runtime) = runtime.lock() {
            runtime.init_component(&module);
        }
        Self { runtime, module }
    }

    /// 已执行过 `init_component` 的实例；供 Engine 工厂按键复用。
    pub fn initialized(
        runtime: Arc<std::sync::Mutex<LuaRuntime>>,
        module: impl Into<String>,
    ) -> Self {
        Self {
            runtime,
            module: module.into(),
        }
    }

    pub fn process(
        &self,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[String],
        types: &[String],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        self.runtime
            .lock()
            .map(|runtime| {
                runtime.run_processor_with_types(
                    &self.module,
                    keycode,
                    modifier,
                    input,
                    candidates,
                    types,
                    selected,
                )
            })
            .unwrap_or((2, None, None))
    }

    pub fn take_actions(&self) -> Vec<(String, String)> {
        self.runtime
            .lock()
            .map(|runtime| runtime.take_actions())
            .unwrap_or_default()
    }
}
