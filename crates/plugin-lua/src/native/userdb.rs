use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::schema::*;

pub(crate) fn user_dbs() -> &'static Mutex<HashMap<u64, dict::user_db::LevelDbUserDb>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, dict::user_db::LevelDbUserDb>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn native_userdb_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let memory_id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => 0,
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    if name.is_empty() {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    }
    let dir = data_dirs()
        .lock()
        .expect("data dirs")
        .get(&memory_id)
        .cloned();
    let Some(dir) = dir else {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let path = dir.join(format!("{name}.userdb"));
    if let Some(id) = userdb_paths()
        .lock()
        .expect("userdb paths")
        .get(&path)
        .copied()
    {
        return Ok(vm.nat_return(fs, &[Value::Int(id as i64)]));
    }
    let mut db = dict::user_db::LevelDbUserDb::new(&path);
    if !db.open() {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    }
    let id = next_userdb_id();
    user_dbs().lock().expect("userdb registry").insert(id, db);
    userdb_paths()
        .lock()
        .expect("userdb paths")
        .insert(path, id);
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

pub(crate) fn userdb_paths() -> &'static Mutex<HashMap<std::path::PathBuf, u64>> {
    static REGISTRY: OnceLock<Mutex<HashMap<std::path::PathBuf, u64>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn next_userdb_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn native_userdb_fetch(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let key = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let value = user_dbs()
        .lock()
        .expect("userdb registry")
        .get_mut(&id)
        .and_then(|db| db.fetch(&key));
    match value {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

pub(crate) fn native_userdb_update(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let key = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let value = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let updated = user_dbs()
        .lock()
        .expect("userdb registry")
        .get_mut(&id)
        .is_some_and(|db| db.update(&key, &value));
    Ok(vm.nat_return(fs, &[Value::Bool(updated)]))
}

pub(crate) fn native_userdb_erase(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let key = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let erased = user_dbs()
        .lock()
        .expect("userdb registry")
        .get_mut(&id)
        .is_some_and(|db| db.erase(&key));
    Ok(vm.nat_return(fs, &[Value::Bool(erased)]))
}

pub(crate) fn native_userdb_query(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => {
            let empty = Value::Str(vm.heap.intern(b""));
            return Ok(vm.nat_return(fs, &[empty]));
        }
    };
    let prefix = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let rows = user_dbs()
        .lock()
        .expect("userdb registry")
        .get_mut(&id)
        .map(|db| {
            db.query_all()
                .into_iter()
                .filter(|(key, _)| key.starts_with(&prefix))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let encoded = rows
        .iter()
        .map(|(key, value)| format!("{}:{}:{}{}", key.len(), value.len(), key, value))
        .collect::<String>();
    let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}
