use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::config::{import_config, new_detached_config};
use crate::native::paths::user_shared_dirs;
use crate::native::resources;

pub(crate) fn data_dirs() -> &'static Mutex<HashMap<u64, std::path::PathBuf>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, std::path::PathBuf>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

type ReverseMap = HashMap<String, Arc<storage::reverse::ReverseDb>>;

pub(crate) fn reverses() -> &'static Mutex<HashMap<u64, ReverseMap>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, ReverseMap>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// `ReverseLookup` / `ReverseDb` 返回给 Lua 的句柄。
///
/// `ReverseDb(file)` 即使文件不存在也返回对象（C++ `ReverseDbReg::make`
/// 只构造 `ReverseDb` 并调用 `Load()`，忽略失败），此时 `db` 为 `None`，
/// `lookup` 恒返回空串；`ReverseLookup` 加载失败则构造阶段返回 nil。
pub(crate) struct ReverseHandle {
    pub(crate) db: Option<Arc<storage::reverse::ReverseDb>>,
}

pub(crate) fn reverse_handles() -> &'static Mutex<HashMap<u64, ReverseHandle>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, ReverseHandle>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn next_reverse_handle() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// `Schema(schema_id)` 的配置源：按 `ConfigCompiler`（含 `__include`/`__patch`）
/// 编译 schema 配置，导入 arena 后返回 Config 对象 id（编译失败返回空 Config，
/// 对齐 C++ `Schema::Schema` 拿到的空配置对象）。
pub(crate) fn native_schema_source(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => {
            return Ok(vm.nat_return(fs, &[Value::Int(new_detached_config(vm.host_id()) as i64)]));
        }
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let path = data_dirs()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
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
        Some(config) => import_config(vm.host_id(), &config, false),
        None => new_detached_config(vm.host_id()),
    };
    Ok(vm.nat_return(fs, &[Value::Int(config_id as i64)]))
}

/// `ReverseLookup(dict_name)`（C++ `ReverseLookupDictionaryReg::make`）：
/// 先查已注册反查库，否则按部署目录加载 `{dict_name}.reverse.bin`
/// （user 优先、shared 回退）。加载失败返回 0（Lua nil）。
pub(crate) fn native_reverse_lookup_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let memory_id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => 0,
    };
    let name = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let registered = reverses()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&memory_id)
        .and_then(|dbs| dbs.get(&name))
        .cloned();
    let db = if let Some(db) = registered {
        db
    } else {
        let Some((user, shared)) = user_shared_dirs(vm, memory_id) else {
            eprintln!("lua ReverseLookup error: data directory is not configured");
            return Ok(vm.nat_return(fs, &[Value::Int(0)]));
        };
        let file = format!("{name}.reverse.bin");
        let user_path = storage::artifact_path(&user, &file);
        let shared_path = storage::artifact_path(&shared, &file);
        let target = if user_path.is_file() {
            user_path
        } else if shared_path.is_file() {
            shared_path
        } else {
            user_path
        };
        match storage::reverse::ReverseDb::load(&target) {
            Ok(loaded) => {
                let loaded = Arc::new(loaded);
                if memory_id != 0 {
                    reverses()
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .entry(memory_id)
                        .or_default()
                        .insert(name.clone(), loaded.clone());
                }
                loaded
            }
            Err(error) => {
                eprintln!("lua ReverseLookup error: {}: {}", target.display(), error);
                return Ok(vm.nat_return(fs, &[Value::Int(0)]));
            }
        }
    };
    let id = next_reverse_handle();
    reverse_handles()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id, ReverseHandle { db: Some(db) });
    let runtime_id = vm.host_id();
    resources::record(runtime_id, |resources| resources.reverse_handle(id));
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

/// `ReverseDb(file)`（C++ `ReverseDbReg::make`）：按 `user_data_dir/file`
/// 找，不存在时若 `shared_data_dir/file` 存在则用它；构造总是成功（文件
/// 缺失或损坏时 `lookup` 返回空串）。
pub(crate) fn native_reverse_db_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let memory_id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => 0,
    };
    let file = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let db = user_shared_dirs(vm, memory_id).and_then(|(user, shared)| {
        let mut target = user.join(&file);
        let shared_path = shared.join(&file);
        if !target.exists() && shared_path.exists() {
            target = shared_path;
        }
        storage::reverse::ReverseDb::load(&target)
            .ok()
            .map(Arc::new)
    });
    let id = next_reverse_handle();
    reverse_handles()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id, ReverseHandle { db });
    let runtime_id = vm.host_id();
    resources::record(runtime_id, |resources| resources.reverse_handle(id));
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

pub(crate) fn remove_reverse_handles(ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    if let Ok(mut handles) = reverse_handles().lock() {
        for id in ids {
            handles.remove(id);
        }
    }
}

/// 移除某个 runtime 注入的 `data_dirs` 与 `reverses` 缓存（键为词典 memory id）。
pub(crate) fn remove_memory_entries(ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    if let Ok(mut dirs) = data_dirs().lock() {
        for id in ids {
            dirs.remove(id);
        }
    }
    if let Ok(mut reverses) = reverses().lock() {
        for id in ids {
            reverses.remove(id);
        }
    }
}

/// 反查查询：`stems=true` 查 `text + "\x1fstem"`（`LookupStems`）。
/// 无论未命中还是对话柄无效都返回空串（C++ 绑定返回 `std::string`）。
pub(crate) fn native_reverse_lookup_db(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => 0,
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let stems = !matches!(vm.nat_arg(fs, nargs, 2), Value::Nil | Value::Bool(false));
    let db = reverse_handles()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .and_then(|handle| handle.db.clone());
    let result = db.and_then(|db| {
        if stems {
            db.lookup_stems(&text)
        } else {
            db.lookup(&text)
        }
    });
    let value = result.unwrap_or_default();
    let value = Value::Str(vm.heap.intern(value.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}
