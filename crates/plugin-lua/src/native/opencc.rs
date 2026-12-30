use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::paths::user_shared_dirs;
use crate::native::resources;

pub(crate) fn opencc_registry() -> &'static Mutex<HashMap<u64, Arc<gears::opencc::Opencc>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, Arc<gears::opencc::Opencc>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn next_handle() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// `Opencc(filename)`（C++ `OpenccReg::make`）：依次尝试
/// `user_data_dir/opencc/filename` 与 `shared_data_dir/opencc/filename`，
/// 加载失败返回 0（Lua nil）并记录日志；不做内置配置回退。
pub(crate) fn native_opencc_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let memory_id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => 0,
    };
    let filename = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let Some((user, shared)) = user_shared_dirs(vm, memory_id) else {
        eprintln!("lua Opencc error: data directory is not configured");
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let mut converter = None;
    for base in [&user, &shared] {
        let path = base.join("opencc").join(&filename);
        if !path.is_file() {
            continue;
        }
        if let Some(loaded) = gears::opencc::Opencc::from_file(&path) {
            converter = Some(loaded);
            break;
        }
    }
    let Some(converter) = converter else {
        eprintln!(
            "lua Opencc error: [{}|{}]/opencc/{}: File not found or InvalidFormat",
            user.display(),
            shared.display(),
            filename
        );
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let id = next_handle();
    opencc_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id, Arc::new(converter));
    let runtime_id = vm.host_id();
    resources::record(runtime_id, |resources| resources.opencc(id));
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

pub(crate) fn remove_handles(ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    if let Ok(mut registry) = opencc_registry().lock() {
        for id in ids {
            registry.remove(id);
        }
    }
}

/// C++ `Opencc::convert_text`：未发生转换时返回原文本（不是 nil）。
pub(crate) fn native_opencc_convert(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let opencc = opencc_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned();
    let result = opencc.map(|opencc| opencc.convert_text(&text).unwrap_or_else(|| text.clone()));
    match result {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

/// C++ `Opencc::random_convert_text`：随机选形式，未变化返回原文本。
pub(crate) fn native_opencc_random_convert_text(
    vm: &mut Vm,
    fs: u32,
    nargs: u32,
) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let opencc = opencc_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned();
    let result = opencc.map(|opencc| {
        opencc
            .random_convert_text(&text)
            .unwrap_or_else(|| text.clone())
    });
    match result {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

/// C++ `Opencc::convert_word`：返回 `vector<string>`（Lua 数组）；未命中返回 nil。
pub(crate) fn native_opencc_convert_word(
    vm: &mut Vm,
    fs: u32,
    nargs: u32,
) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let opencc = opencc_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned();
    let forms = opencc.and_then(|opencc| opencc.convert_word(&text));
    match forms {
        Some(forms) => {
            let mut builder = vm.new_table();
            for (index, form) in forms.iter().enumerate() {
                builder = builder.try_with(index as i64 + 1, form.as_str())?;
            }
            let table = builder.build();
            Ok(vm.nat_return(fs, &[Value::Table(table)]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}
