use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use engine::candidate::CandidatePtr;
use engine::translation::Translation;
use engine::translator::Translator;

use crate::runtime::LuaRuntime;

fn next_env_key(module: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    format!("{module}#{}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// A `lua_translator@*module` component.
pub struct LuaTranslator {
    runtime: Arc<Mutex<LuaRuntime>>,
    module: String,
    env_key: String,
}

impl LuaTranslator {
    pub fn new(runtime: Arc<Mutex<LuaRuntime>>, module: impl Into<String>) -> Self {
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
        runtime: Arc<Mutex<LuaRuntime>>,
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

impl Drop for LuaTranslator {
    fn drop(&mut self) {
        if let Ok(runtime) = self.runtime.lock() {
            runtime.fini_component_keyed(&self.module, &self.env_key);
        }
    }
}

impl Translator for LuaTranslator {
    fn translate(
        &mut self,
        input: &str,
        segmentation: &engine::segmentation::Segmentation,
    ) -> Option<Box<dyn Translation>> {
        self.translate_with_context(input, segmentation, None)
    }

    fn translate_in(
        &mut self,
        input: &str,
        segmentation: &engine::segmentation::Segmentation,
        context: &engine::context::Context,
    ) -> Option<Box<dyn Translation>> {
        self.translate_with_context(input, segmentation, Some(context))
    }
}

impl LuaTranslator {
    fn translate_with_context(
        &mut self,
        input: &str,
        segmentation: &engine::segmentation::Segmentation,
        context: Option<&engine::context::Context>,
    ) -> Option<Box<dyn Translation>> {
        let full_input = segmentation.input().to_string();
        let runtime = self.runtime.clone();
        let start = {
            let runtime = self.runtime.lock().ok()?;
            if let Some(context) = context {
                runtime.sync_context(context);
            }
            // C++ 的 ctx 是活指针：translator 随时看到当前真实组合（含段
            // status）。Rust 影子在调用前刷新，避免拿到上一轮分段。
            runtime.set_engine_composition(segmentation);
            runtime.translator_begin_keyed(&self.module, &self.env_key, input, &full_input)
        };
        if let Some((status, message)) = start.error
            && !message.is_empty()
        {
            eprintln!("LuaTranslation::Next error({status}): {message}");
        }
        if start.candidate.is_none() {
            if start.id > 0
                && let Ok(runtime) = runtime.lock()
            {
                runtime.translator_release(start.id);
                runtime.gc_tick();
            }
            return None;
        }
        Some(Box::new(LuaTranslatorTranslation {
            runtime,
            id: start.id,
            current: start.candidate,
            exhausted: false,
        }))
    }
}

struct LuaTranslatorTranslation {
    runtime: Arc<Mutex<LuaRuntime>>,
    id: i64,
    current: Option<CandidatePtr>,
    exhausted: bool,
}

impl Translation for LuaTranslatorTranslation {
    fn next(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        self.current = None;
        let Ok(runtime) = self.runtime.lock() else {
            self.exhausted = true;
            return false;
        };
        let step = runtime.translator_step(self.id);
        if let Some((status, message)) = step.error
            && !message.is_empty()
        {
            eprintln!("LuaTranslation::Next error({status}): {message}");
        }
        if step.candidate.is_some() {
            self.current = step.candidate;
            self.exhausted = false;
        } else {
            self.exhausted = true;
        }
        true
    }

    fn peek(&mut self) -> Option<CandidatePtr> {
        if self.exhausted {
            None
        } else {
            self.current.clone()
        }
    }

    fn exhausted(&self) -> bool {
        self.exhausted
    }

    fn set_exhausted(&mut self, exhausted: bool) {
        if exhausted {
            self.exhausted = true;
            self.current = None;
        }
    }
}

impl Drop for LuaTranslatorTranslation {
    fn drop(&mut self) {
        if let Ok(runtime) = self.runtime.try_lock() {
            runtime.translator_release(self.id);
            runtime.gc_tick();
        }
    }
}
