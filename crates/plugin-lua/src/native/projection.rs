use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::resources;

pub(crate) struct ProjectionRegistry {
    next: u64,
    items: HashMap<u64, algo::algebra::Projection>,
}

pub(crate) fn projections() -> &'static Mutex<ProjectionRegistry> {
    static REGISTRY: OnceLock<Mutex<ProjectionRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        Mutex::new(ProjectionRegistry {
            next: 1,
            items: HashMap::new(),
        })
    })
}

pub(crate) fn native_projection_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let _ = nargs;
    let id = {
        let mut registry = projections().lock().expect("projection registry");
        let id = registry.next;
        registry.next += 1;
        registry.items.insert(id, algo::algebra::Projection::new());
        id
    };
    let runtime_id = vm.host_id();
    resources::record(runtime_id, |resources| resources.projection(id));
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

pub(crate) fn remove_handles(ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    if let Ok(mut registry) = projections().lock() {
        for id in ids {
            registry.items.remove(id);
        }
    }
}

pub(crate) fn native_projection_load(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let rules = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let formulae = algo::algebra::formulae(rules.lines().filter(|line| !line.is_empty()));
    let loaded = projections()
        .lock()
        .expect("projection registry")
        .items
        .get_mut(&id)
        .is_some_and(|projection| projection.load(&formulae));
    Ok(vm.nat_return(fs, &[Value::Bool(loaded)]))
}

pub(crate) fn native_projection_apply(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let Some(mut text) = lua_bytes(&vm.nat_arg(fs, nargs, 1)) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let keep_original = !matches!(vm.nat_arg(fs, nargs, 2), Value::Nil | Value::Bool(false));
    let original = text.clone();
    let modified = projections()
        .lock()
        .expect("projection registry")
        .items
        .get_mut(&id)
        .is_some_and(|projection| projection.apply_str(&mut text));
    let value = if modified {
        text
    } else if keep_original {
        original
    } else {
        String::new()
    };
    let value = Value::Str(vm.heap.intern(value.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

#[cfg(test)]
pub(crate) fn handle_count() -> usize {
    projections()
        .lock()
        .map(|registry| registry.items.len())
        .unwrap_or(0)
}
