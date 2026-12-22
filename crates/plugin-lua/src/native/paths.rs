//! Lua 侧数据目录解析。
//!
//! C++ 的 `OpenccReg`/`ReverseLookupDictionaryReg`/`DbComponentBase` 都从
//! `Deployer` 取 `user_data_dir`/`shared_data_dir`（`types.cc` 的
//! `COMPAT<Deployer>` 与 `service.cc: CreateDeployedResourceResolver`）。
//! Rust 运行时把两个目录写进 Lua 全局 `__xime_user_dir`/`__xime_shared_dir`
//! （`LuaRuntime::configure_search_paths`）；未配置时回退到注入字典时
//! `set_data_dir` 记录的目录。

use std::path::PathBuf;

use luna_core::runtime::value::Value;
use luna_core::vm::Vm;

use crate::convert::lua_bytes;
use crate::native::schema::data_dirs;

pub(crate) fn global_string(vm: &mut Vm, name: &str) -> String {
    let key = Value::Str(vm.heap.intern(name.as_bytes()));
    let value = vm.globals().get(key);
    lua_bytes(&value).unwrap_or_default()
}

/// `(user_data_dir, shared_data_dir)`；未配置任何目录返回 `None`。
pub(crate) fn user_shared_dirs(vm: &mut Vm, memory_id: u64) -> Option<(PathBuf, PathBuf)> {
    let user_global = global_string(vm, "__xime_user_dir");
    let shared_global = global_string(vm, "__xime_shared_dir");
    let fallback = if memory_id != 0 {
        data_dirs()
            .lock()
            .ok()
            .and_then(|dirs| dirs.get(&memory_id).cloned())
    } else {
        None
    };
    let user = if user_global.is_empty() {
        fallback
    } else {
        Some(PathBuf::from(user_global))
    }?;
    let shared = if shared_global.is_empty() {
        user.clone()
    } else {
        PathBuf::from(shared_global)
    };
    Some((user, shared))
}

/// C++ `std::filesystem::absolute`：相对路径按当前工作目录展开（不要求存在）。
pub(crate) fn absolute(path: PathBuf) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(&path))
            .unwrap_or(path)
    }
}
