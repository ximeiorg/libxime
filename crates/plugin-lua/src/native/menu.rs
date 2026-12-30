//! Lua 侧惰性菜单的候选快照与按需取候选绑定。
//!
//! `sync_context` 只保存候选指针快照并同步菜单规模，Lua 脚本真正访问
//! `menu:get_candidate_at(i)` 时才按需编码单个候选，避免每键全量序列化。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use engine::candidate::CandidatePtr;
use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::encode_candidate_blob;

pub(crate) type MenuSlots = HashMap<u64, Vec<CandidatePtr>>;
pub(crate) type MenuSnapshots = HashMap<u64, MenuSlots>;

/// runtime_id → (slot → 候选列表)。每次 `sync_context` 覆盖该 runtime 的
/// 整份快照，旧快照随替换释放，不会永久累积。
pub(crate) fn menu_snapshots() -> &'static Mutex<MenuSnapshots> {
    static REGISTRY: OnceLock<Mutex<MenuSnapshots>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn release_runtime(runtime_id: u64) {
    if let Ok(mut registry) = menu_snapshots().lock() {
        registry.remove(&runtime_id);
    }
}

pub(crate) fn native_lua_menu_candidate(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let as_u64 = |index: u32| match vm.nat_arg(fs, nargs, index) {
        Value::Int(value) if value >= 0 => Some(value as u64),
        _ => None,
    };
    let (Some(runtime_id), Some(slot), Some(index)) = (as_u64(0), as_u64(1), as_u64(2)) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let registry = menu_snapshots();
    let Ok(guard) = registry.lock() else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let candidate = guard
        .get(&runtime_id)
        .and_then(|slots| slots.get(&slot))
        .and_then(|candidates| candidates.get(index as usize))
        .cloned();
    drop(guard);
    let blob = candidate
        .map(|candidate| encode_candidate_blob(&candidate))
        .unwrap_or_default();
    let value = Value::Str(vm.heap.intern(blob.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}
