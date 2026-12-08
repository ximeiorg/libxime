use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::schema::*;

pub(crate) fn opencc_registry() -> &'static Mutex<HashMap<u64, gears::opencc::Opencc>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, gears::opencc::Opencc>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn next_handle() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(crate) fn native_opencc_new(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let memory_id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => 0,
    };
    let config = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    if config.is_empty() {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    }
    let dir = data_dirs()
        .lock()
        .expect("data dirs")
        .get(&memory_id)
        .cloned()
        .unwrap_or_default();
    let mut converter = gears::opencc::Opencc::from_named(&config, &dir)
        .or_else(|| gears::opencc::Opencc::from_named(&config, dir.join("opencc")));
    if converter.is_none() {
        let fallback = if config.contains("s2tw") {
            Some("s2tw.json")
        } else if config.contains("s2hk") {
            Some("s2hk.json")
        } else if config.contains("s2t") {
            Some("s2t.json")
        } else if config.contains("t2s") {
            Some("t2s.json")
        } else {
            None
        };
        if let Some(fallback) = fallback {
            converter = gears::opencc::Opencc::from_named(fallback, &dir);
        }
    }
    let Some(converter) = converter else {
        return Ok(vm.nat_return(fs, &[Value::Int(0)]));
    };
    let id = next_handle();
    opencc_registry()
        .lock()
        .expect("opencc registry")
        .insert(id, converter);
    Ok(vm.nat_return(fs, &[Value::Int(id as i64)]))
}

pub(crate) fn native_opencc_convert(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let result = opencc_registry()
        .lock()
        .expect("opencc registry")
        .get_mut(&id)
        .and_then(|opencc| opencc.convert_text(&text));
    match result {
        Some(value) => {
            let value = Value::Str(vm.heap.intern(value.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}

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
    let result = opencc_registry()
        .lock()
        .expect("opencc registry")
        .get_mut(&id)
        .and_then(|opencc| opencc.convert_word(&text));
    match result {
        Some(forms) => {
            let encoded = forms.join("\u{1f}");
            let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
            Ok(vm.nat_return(fs, &[value]))
        }
        None => Ok(vm.nat_return(fs, &[Value::Nil])),
    }
}
