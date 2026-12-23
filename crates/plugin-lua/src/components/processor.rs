use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::runtime::LuaRuntime;

fn next_env_key(module: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("{module}#{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// A `lua_processor@*module` component.
pub struct LuaProcessor {
    runtime: Arc<std::sync::Mutex<LuaRuntime>>,
    module: String,
    env_key: String,
}

impl Drop for LuaProcessor {
    fn drop(&mut self) {
        if let Ok(runtime) = self.runtime.lock()
            && let Some(error) = runtime.fini_component_keyed(&self.module, &self.env_key)
        {
            eprintln!(
                "LuaProcessor::~LuaProcessor of {} error(2): {error}",
                self.module.trim_start_matches('*')
            );
        }
    }
}

impl LuaProcessor {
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

    /// 已执行过 `init_component` 的实例；供 Engine 工厂按键复用。
    pub fn initialized(
        runtime: Arc<std::sync::Mutex<LuaRuntime>>,
        module: impl Into<String>,
    ) -> Self {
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

    pub fn sync_context(&self, context: &engine::context::Context) {
        if let Ok(runtime) = self.runtime.lock() {
            runtime.sync_context(context);
        }
    }

    pub fn process(
        &self,
        keycode: u32,
        modifier: i32,
        input: &str,
        candidates: &[engine::candidate::CandidatePtr],
        selected: usize,
    ) -> (i32, Option<String>, Option<String>) {
        self.runtime
            .lock()
            .map(|runtime| {
                runtime.run_processor_with_candidates_keyed(
                    &self.module,
                    &self.env_key,
                    keycode,
                    modifier,
                    input,
                    candidates,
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

    pub fn suppress_notifiers(&self, suppressed: bool) {
        if let Ok(runtime) = self.runtime.lock() {
            runtime.suppress_notifiers(suppressed);
        }
    }

    pub fn take_context_ops(&self) -> Vec<(String, String, String)> {
        self.runtime
            .lock()
            .map(|runtime| runtime.take_context_ops())
            .unwrap_or_default()
    }
}
