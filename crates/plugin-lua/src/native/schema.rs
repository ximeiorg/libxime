use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::config::{import_config, new_detached_config};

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

/// `Schema(schema_id)` 的配置源：按 `ConfigCompiler`（含 `__include`/`__patch`）
/// 编译 schema 配置，导入 arena 后返回 Config 对象 id（编译失败返回空 Config，
/// 对齐 C++ `Schema::Schema` 拿到的空配置对象）。
pub(crate) fn native_schema_source(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Int(new_detached_config() as i64)])),
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let path = data_dirs()
        .lock()
        .expect("data dirs")
        .get(&id)
        .map(|dir| dir.join(format!("{name}.schema.yaml")));
    let compiled = path.filter(|path| path.is_file()).and_then(|path| {
        let dir = path.parent()?.to_path_buf();
        let loader = |resource: &str| {
            let plain = dir.join(format!("{resource}.yaml"));
            if plain.is_file() {
                return std::fs::read_to_string(plain).ok();
            }
            std::fs::read_to_string(dir.join(format!("{resource}.schema.yaml"))).ok()
        };
        let mut compiler = config::ConfigCompiler::new(&loader);
        compiler.compile(&name).ok()
    });
    let config_id = match compiled {
        Some(config) => import_config(&config, false),
        None => new_detached_config(),
    };
    Ok(vm.nat_return(fs, &[Value::Int(config_id as i64)]))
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
