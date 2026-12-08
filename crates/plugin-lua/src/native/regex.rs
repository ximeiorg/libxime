use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::opencc::*;

pub(crate) fn regex_registry() -> &'static Mutex<HashMap<u64, regex::Regex>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, regex::Regex>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn native_regex_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let pattern = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let Ok(regex) = regex::Regex::new(&pattern) else {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let id = next_handle();
    regex_registry()
        .lock()
        .expect("regex registry")
        .insert(id, regex);
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

pub(crate) fn native_regex_find(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let found = regex_registry()
        .lock()
        .expect("regex registry")
        .get(&id)
        .and_then(|regex| regex.find(&text))
        .map(|matched| matched.as_str().to_string());
    match found {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

pub(crate) fn native_regex_match(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let matched = regex_registry()
        .lock()
        .expect("regex registry")
        .get(&id)
        .is_some_and(|regex| regex.is_match(&text));
    Ok(vm.nat_return(fs, &[Value::Bool(matched)]))
}
