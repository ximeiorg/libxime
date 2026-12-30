//! 按 `LuaRuntime` 记录其分配的原生句柄，运行时释放时统一回收。
//!
//! 原生注册表为了被 Lua 侧按整数 id 引用而放在进程级静态表里；若不在
//! 运行时析构时清理，每个会话创建过的正则/配置/用户库/词典句柄都会
//! 永久留在进程内。这里只记录句柄归哪个 runtime 所有，`clear_runtime`
//! 在 `LuaRuntime` drop 时逐表移除。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

#[derive(Default)]
pub(crate) struct RuntimeResources {
    regex: Vec<u64>,
    opencc: Vec<u64>,
    reverse_handles: Vec<u64>,
    user_dbs: Vec<u64>,
    accessors: Vec<u64>,
    projections: Vec<u64>,
    dictionaries: Vec<u64>,
}

impl RuntimeResources {
    pub(crate) fn regex(&mut self, id: u64) {
        self.regex.push(id);
    }

    pub(crate) fn opencc(&mut self, id: u64) {
        self.opencc.push(id);
    }

    pub(crate) fn reverse_handle(&mut self, id: u64) {
        self.reverse_handles.push(id);
    }

    pub(crate) fn user_db(&mut self, id: u64) {
        self.user_dbs.push(id);
    }

    pub(crate) fn accessor(&mut self, id: u64) {
        self.accessors.push(id);
    }

    pub(crate) fn projection(&mut self, id: u64) {
        self.projections.push(id);
    }

    pub(crate) fn dictionary(&mut self, id: u64) {
        self.dictionaries.push(id);
    }
}

fn resources() -> &'static Mutex<HashMap<u64, RuntimeResources>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, RuntimeResources>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn record(runtime_id: u64, update: impl FnOnce(&mut RuntimeResources)) {
    if runtime_id == 0 {
        return;
    }
    if let Ok(mut guard) = resources().lock() {
        update(guard.entry(runtime_id).or_default());
    }
}

/// 释放某个 runtime 分配的全部原生资源；重复调用安全。
pub(crate) fn clear_runtime(runtime_id: u64) {
    if runtime_id == 0 {
        return;
    }
    let removed = resources()
        .lock()
        .ok()
        .and_then(|mut guard| guard.remove(&runtime_id));
    let Some(resources) = removed else {
        return;
    };
    crate::native::regex::remove_handles(&resources.regex);
    crate::native::opencc::remove_handles(&resources.opencc);
    crate::native::schema::remove_reverse_handles(&resources.reverse_handles);
    crate::native::schema::remove_memory_entries(&resources.dictionaries);
    crate::native::userdb::remove_entries(&resources.user_dbs, &resources.accessors);
    crate::native::projection::remove_handles(&resources.projections);
    crate::native::dict::remove_dictionaries(&resources.dictionaries);
    crate::native::config::release_runtime(runtime_id);
    crate::native::menu::release_runtime(runtime_id);
}

#[cfg(test)]
mod tests {
    fn counts() -> (usize, usize, usize, usize, usize) {
        let regex = crate::native::regex::regex_registry()
            .lock()
            .map(|guard| guard.len())
            .unwrap_or(0);
        let reverse_handles = crate::native::schema::reverse_handles()
            .lock()
            .map(|guard| guard.len())
            .unwrap_or(0);
        let projections = crate::native::projection::handle_count();
        let configs = crate::native::config::runtime_store_count();
        let menus = crate::native::menu::menu_snapshots()
            .lock()
            .map(|guard| guard.len())
            .unwrap_or(0);
        (regex, reverse_handles, projections, configs, menus)
    }

    #[test]
    fn runtime_drop_releases_native_registries() {
        let before = counts();
        {
            let runtime = crate::runtime::LuaRuntime::new();
            runtime
                .eval(
                    "for i = 1, 3 do Regex('a') end\n\
                     for i = 1, 3 do Config() end\n\
                     Projection()\n\
                     ReverseDb('missing.bin')\n\
                     return __xime_update_context",
                )
                .unwrap();
            let during = counts();
            assert!(during.0 >= before.0 + 3, "regex: {during:?}");
            assert!(during.1 > before.1, "reverse: {during:?}");
            assert!(during.2 > before.2, "projection: {during:?}");
            assert!(during.3 > before.3, "config: {during:?}");
        }
        assert_eq!(counts(), before);
    }
}
