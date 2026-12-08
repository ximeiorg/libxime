use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;

pub(crate) fn data_dirs() -> &'static Mutex<HashMap<u64, std::path::PathBuf>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, std::path::PathBuf>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn reverses()
-> &'static Mutex<HashMap<u64, HashMap<String, storage::reverse::ReverseDb>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, HashMap<String, storage::reverse::ReverseDb>>>> =
        OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn native_schema_source(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let path = data_dirs()
        .lock()
        .expect("data dirs")
        .get(&id)
        .map(|dir| dir.join(format!("{name}.schema.yaml")));
    let Some(path) = path else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let Some(dir) = path.parent() else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let loader = |resource: &str| {
        let plain = dir.join(format!("{resource}.yaml"));
        if plain.is_file() {
            return std::fs::read_to_string(plain).ok();
        }
        std::fs::read_to_string(dir.join(format!("{resource}.schema.yaml"))).ok()
    };
    let mut compiler = config::ConfigCompiler::new(&loader);
    let Ok(config) = compiler.compile(&name) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let source = format!("return {}", lua_literal(config.root()));
    let value = Value::Str(vm.heap.intern(source.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

pub(crate) fn native_reverse_lookup(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let result = reverses()
        .lock()
        .expect("reverse registry")
        .get(&id)
        .and_then(|db| db.get(&name))
        .and_then(|db| db.lookup(&text));
    match result {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}
