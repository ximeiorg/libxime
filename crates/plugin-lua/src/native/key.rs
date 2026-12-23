//! `KeyEvent` / `KeySequence` 的查表桥。
//!
//! 对齐 C++ `types.cc` 的 `KeyEventReg`/`KeySequenceReg`：构造与 repr
//! 需要 X11 keysym 全表（`engine::key_table`），走 native；谓词
//! （shift/ctrl/alt/caps/super/release）与 eq/lt 是纯位运算，留在 Lua。

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use engine::key_event::{KeyEvent, KeySequence};

use crate::convert::*;

/// `KeyEvent(repr)`：解析失败时 (0, 0)，对齐 C++ 构造器。
pub(crate) fn native_key_from_repr(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let repr = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let event = KeyEvent::from(repr.as_str());
    Ok(vm.nat_return(
        fs,
        &[
            Value::Int(event.keycode() as i64),
            Value::Int(event.modifier() as i64),
        ],
    ))
}

/// `KeyEvent:repr()`：修饰键名 + 预定义键名，hex fallback，`(unknown)`。
pub(crate) fn native_key_repr(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let code = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(code) => code as u32,
        _ => 0,
    };
    let modifier = match vm.nat_arg(fs, nargs, 1) {
        Value::Int(modifier) => modifier as i32,
        _ => 0,
    };
    let text = KeyEvent::new(code, modifier).repr();
    let value = Value::Str(vm.heap.intern(text.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

/// `KeySequence(repr)`：`{keycode, modifier}` 数组；失败时为空，对齐
/// C++ 构造器 `clear()`。
pub(crate) fn native_keyseq_from_repr(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let repr = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let sequence = KeySequence::from(repr.as_str());
    let items: Vec<luna_core::runtime::heap::Gc<luna_core::runtime::table::Table>> = sequence
        .iter()
        .map(|event| {
            vm.table_of([
                ("keycode", Value::Int(event.keycode() as i64)),
                ("modifier", Value::Int(event.modifier() as i64)),
            ])
        })
        .collect();
    let mut builder = vm.new_table();
    for (index, table) in items.into_iter().enumerate() {
        builder = builder.try_with(index as i64 + 1, Value::Table(table))?;
    }
    let table = builder.build();
    Ok(vm.nat_return(fs, &[Value::Table(table)]))
}

/// `KeySequence:repr()`：可打印字符直出、组合键 `{...}` 包裹。
pub(crate) fn native_keyseq_repr(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let Value::Table(table) = vm.nat_arg(fs, nargs, 0) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let keycode_key = vm.heap.intern(b"keycode");
    let modifier_key = vm.heap.intern(b"modifier");
    let mut sequence = KeySequence::new();
    let mut index = 1i64;
    loop {
        let item = table.get(Value::Int(index));
        let Value::Table(item) = item else {
            break;
        };
        let Value::Int(code) = item.get(Value::Str(keycode_key)) else {
            break;
        };
        let Value::Int(modifier) = item.get(Value::Str(modifier_key)) else {
            break;
        };
        sequence.push(KeyEvent::new(code as u32, modifier as i32));
        index += 1;
    }
    let text = sequence.repr();
    let value = Value::Str(vm.heap.intern(text.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}
