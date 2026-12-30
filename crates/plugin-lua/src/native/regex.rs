use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::opencc::next_handle;
use crate::native::resources;

pub(crate) fn regex_registry() -> &'static Mutex<HashMap<u64, regex::Regex>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, regex::Regex>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 旧影子 `Regex(pattern)`：非法 pattern 记录错误并抛出（对齐 `rime_api`
/// 正则函数对 `boost::regex` 构造失败的可见性，不静默返回 nil）。
pub(crate) fn native_regex_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let pattern = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let regex = match regex::Regex::new(&pattern) {
        Ok(regex) => regex,
        Err(error) => {
            eprintln!("lua Regex error: {error}");
            let message = format!("invalid regex pattern: {error}");
            let value = Value::Str(vm.heap.intern(message.as_bytes()));
            return Err(LuaError::new(value));
        }
    };
    let id = next_handle();
    regex_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .insert(id, regex);
    let runtime_id = vm.host_id();
    resources::record(runtime_id, |resources| resources.regex(id));
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

pub(crate) fn remove_handles(ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    if let Ok(mut registry) = regex_registry().lock() {
        for id in ids {
            registry.remove(id);
        }
    }
}

/// `Regex:find(text)`/`match(text)`：`boost::regex_search` 的第一个匹配文本。
pub(crate) fn native_regex_find(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let regex = regex_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned();
    let found = regex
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

/// `Regex:is_match(text)`：`boost::regex_match` 整串匹配语义（与
/// `rime_api.regex_match` 一致，不是 Rust `is_match` 的子串匹配）。
pub(crate) fn native_regex_match(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let regex = regex_registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned();
    let matched = regex.is_some_and(|regex| {
        regex.captures(&text).is_some_and(|caps| {
            caps.get(0)
                .is_some_and(|m| m.start() == 0 && m.end() == text.len())
        })
    });
    Ok(vm.nat_return(fs, &[bool_value(matched)]))
}

fn bool_value(value: bool) -> Value {
    Value::Bool(value)
}
