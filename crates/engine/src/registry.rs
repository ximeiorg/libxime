//! 全局组件注册表。

use std::any::Any;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

type Erased = Arc<dyn Any + Send + Sync>;

/// 组件注册表；`Registry::instance()` 是进程级单例。
#[derive(Default)]
pub struct Registry {
    components: Mutex<HashMap<String, Erased>>,
}

impl Registry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn instance() -> &'static Registry {
        static INSTANCE: OnceLock<Registry> = OnceLock::new();
        INSTANCE.get_or_init(Registry::new)
    }

    /// 注册一个具体工厂类型；同名覆盖旧值。
    pub fn register<C>(&self, name: &str, component: Arc<C>)
    where
        C: Any + Send + Sync,
    {
        let mut components = self
            .components
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        components.insert(name.to_string(), component);
    }

    /// 按名字查找具体工厂类型。
    pub fn find<C>(&self, name: &str) -> Option<Arc<C>>
    where
        C: Any + Send + Sync,
    {
        let components = self
            .components
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        components
            .get(name)
            .cloned()
            .and_then(|component| component.downcast::<C>().ok())
    }

    pub fn unregister(&self, name: &str) {
        let mut components = self
            .components
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        components.remove(name);
    }

    pub fn contains(&self, name: &str) -> bool {
        let components = self
            .components
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        components.contains_key(name)
    }
}
