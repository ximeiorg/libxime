use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use dict::dictionary::Dictionary;
use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::schema::*;

pub(crate) struct DictionaryState {
    pub(crate) dict: Arc<Dictionary>,
    pub(crate) dict_name: String,
    pub(crate) user: Option<dict::user_dictionary::UserDictionary>,
    pub(crate) user_name: String,
    pub(crate) named: HashMap<String, Arc<Dictionary>>,
}

pub(crate) fn dictionaries() -> &'static Mutex<HashMap<u64, Arc<Mutex<DictionaryState>>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, Arc<Mutex<DictionaryState>>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn dictionary_handle(id: u64) -> Option<Arc<Mutex<DictionaryState>>> {
    dictionaries()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(&id)
        .cloned()
}

pub(crate) fn remove_dictionaries(ids: &[u64]) {
    if ids.is_empty() {
        return;
    }
    if let Ok(mut registry) = dictionaries().lock() {
        for id in ids {
            registry.remove(id);
        }
    }
}

fn lua_bool(value: &Value) -> bool {
    !matches!(value, Value::Nil | Value::Bool(false))
}

fn push_token(out: &mut String, value: &str) {
    out.push_str(&value.len().to_string());
    out.push(':');
    out.push_str(value);
}

fn str_value(vm: &mut Vm, text: &str) -> Value {
    Value::Str(vm.heap.intern(text.as_bytes()))
}

/// 词条 wire（与 `convert::push_entry_tokens` 同序）：text/comment/preedit/
/// weight/quality_len/commit_count/custom_code/remaining_code_length/
/// matching_code_size/code ids。
pub(crate) fn encode_entries(entries: &[dict::user_dictionary::DictEntry]) -> String {
    let mut out = String::new();
    for entry in entries {
        push_token(&mut out, &entry.text);
        push_token(&mut out, &entry.comment);
        push_token(&mut out, &entry.preedit);
        push_token(&mut out, &format_f64(entry.weight));
        push_token(&mut out, &format_f64(entry.quality_len));
        push_token(&mut out, &entry.commit_count.to_string());
        push_token(&mut out, &entry.custom_code);
        push_token(&mut out, &entry.remaining_code_length.to_string());
        push_token(&mut out, &entry.matching_code_size.to_string());
        let code = entry
            .code
            .iter()
            .map(|value| value.to_string())
            .collect::<Vec<_>>()
            .join(",");
        push_token(&mut out, &code);
    }
    out
}

fn parse_code_csv(text: &str) -> Vec<i32> {
    text.split(',')
        .filter(|part| !part.is_empty())
        .filter_map(|part| part.trim().parse::<i32>().ok())
        .collect()
}

fn byte_string(value: &Value) -> String {
    lua_bytes(value).unwrap_or_default()
}

/// `__xime_dict_lookup(id, code, predictive, limit)` → `(keys_count, entries_blob)`。
///
/// 对齐 C++ `Dictionary::LookupWords`：`limit` 是 `ExpandSearch` 上限
/// （0 表示不限），返回 prism 命中键数与按迭代器顺序排列的词条。
pub(crate) fn native_dict_lookup(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => {
            let empty = str_value(vm, "");
            return Ok(vm.nat_return(fs, &[Value::Int(0), empty]));
        }
    };
    let code = byte_string(&vm.nat_arg(fs, nargs, 1));
    let predictive = lua_bool(&vm.nat_arg(fs, nargs, 2));
    let limit = match vm.nat_arg(fs, nargs, 3) {
        Value::Int(limit) if limit > 0 => limit as usize,
        _ => 0,
    };
    let (count, entries) = match dictionary_handle(id) {
        Some(handle) => {
            let state = handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.dict.lookup_words_iter(&code, predictive, limit)
        }
        None => (0, Vec::new()),
    };
    let encoded = encode_entries(&entries);
    let blob = str_value(vm, &encoded);
    Ok(vm.nat_return(fs, &[Value::Int(count as i64), blob]))
}

/// 兼容旧 `Component.Translator` 影子 `query` 的词条查询。
pub(crate) fn native_dict_entries(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let code = byte_string(&vm.nat_arg(fs, nargs, 1));
    let predictive = lua_bool(&vm.nat_arg(fs, nargs, 2));
    let limit = match vm.nat_arg(fs, nargs, 3) {
        Value::Int(limit) if limit > 0 => limit as usize,
        _ => 0,
    };
    let entries = match dictionary_handle(id) {
        Some(handle) => {
            let state = handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.dict.lookup_words_iter(&code, predictive, limit).1
        }
        None => Vec::new(),
    };
    let encoded = encode_entries(&entries);
    let blob = str_value(vm, &encoded);
    Ok(vm.nat_return(fs, &[blob]))
}

pub(crate) fn native_named_dict_entries(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let namespace = byte_string(&vm.nat_arg(fs, nargs, 1));
    let code = byte_string(&vm.nat_arg(fs, nargs, 2));
    let predictive = lua_bool(&vm.nat_arg(fs, nargs, 3));
    let limit = match vm.nat_arg(fs, nargs, 4) {
        Value::Int(limit) if limit > 0 => limit as usize,
        _ => 0,
    };
    let Some(handle) = dictionary_handle(id) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let mut state = handle
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let entries = if namespace.is_empty() {
        state.dict.lookup_words_iter(&code, predictive, limit).1
    } else {
        if !state.named.contains_key(&namespace) {
            let data_dir = data_dirs()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get(&id)
                .cloned();
            if let Some(dir) = data_dir {
                let table = dir.join(format!("{namespace}.table.bin"));
                let prism = dir.join(format!("{namespace}.prism.bin"));
                match Dictionary::open(&table, &prism) {
                    Ok(dict) => {
                        state.named.insert(namespace.clone(), Arc::new(dict));
                    }
                    Err(error) => {
                        eprintln!(
                            "lua named dictionary {namespace} {}: {error}",
                            table.display()
                        );
                    }
                }
            }
        }
        let Some(dict) = state.named.get(&namespace) else {
            return Ok(vm.nat_return(fs, &[Value::Nil]));
        };
        dict.lookup_words_iter(&code, predictive, limit).1
    };
    let encoded = encode_entries(&entries);
    let blob = str_value(vm, &encoded);
    Ok(vm.nat_return(fs, &[blob]))
}

/// `__xime_user_lookup(id, code, predictive, limit)` → 词条 blob。
///
/// 对齐 C++ `UserDictionary::LookupWords`（含 DB 键前缀语义与排序）。
pub(crate) fn native_user_lookup(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => {
            let empty = str_value(vm, "");
            return Ok(vm.nat_return(fs, &[empty]));
        }
    };
    let code = byte_string(&vm.nat_arg(fs, nargs, 1));
    let predictive = lua_bool(&vm.nat_arg(fs, nargs, 2));
    let limit = match vm.nat_arg(fs, nargs, 3) {
        Value::Int(limit) if limit > 0 => limit as usize,
        _ => 0,
    };
    let entries = match dictionary_handle(id) {
        Some(handle) => {
            let state = handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state
                .user
                .as_ref()
                .map(|user| user.lookup_words_cpp(&code, predictive, limit))
                .unwrap_or_default()
        }
        None => Vec::new(),
    };
    let encoded = encode_entries(&entries);
    let blob = str_value(vm, &encoded);
    Ok(vm.nat_return(fs, &[blob]))
}

/// `__xime_user_update(id, text, custom_code, code_csv, commits, prefix)` → bool。
///
/// 词条字段来自 Lua 侧 `DictEntry` 视图；`code_csv` 为空时由
/// `UserDictionary` 用音节表翻译 `code` ids。
pub(crate) fn native_user_update(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let text = byte_string(&vm.nat_arg(fs, nargs, 1));
    let custom_code = byte_string(&vm.nat_arg(fs, nargs, 2));
    let code = parse_code_csv(&byte_string(&vm.nat_arg(fs, nargs, 3)));
    let commits = match vm.nat_arg(fs, nargs, 4) {
        Value::Int(commits) => commits as i32,
        Value::Float(commits) => commits as i32,
        _ => 0,
    };
    let prefix = byte_string(&vm.nat_arg(fs, nargs, 5));
    let entry = dict::user_dictionary::DictEntry {
        text,
        custom_code,
        code,
        ..dict::user_dictionary::DictEntry::default()
    };
    let updated = match dictionary_handle(id) {
        Some(handle) => {
            let mut state = handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state
                .user
                .as_mut()
                .is_some_and(|user| user.update_entry_with_prefix(&entry, commits, &prefix))
        }
        None => false,
    };
    Ok(vm.nat_return(fs, &[Value::Bool(updated)]))
}

/// `__xime_user_transaction(id, op)`：`start` / `finish` / `discard`。
pub(crate) fn native_user_transaction(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let op = byte_string(&vm.nat_arg(fs, nargs, 1));
    let result = match dictionary_handle(id) {
        Some(handle) => {
            let mut state = handle
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let Some(user) = state.user.as_mut() else {
                return Ok(vm.nat_return(fs, &[Value::Bool(false)]));
            };
            match op.as_str() {
                "start" => user.new_transaction(),
                "finish" => user.commit_pending_transaction(),
                "discard" => user.revert_recent_transaction(),
                _ => false,
            }
        }
        None => false,
    };
    Ok(vm.nat_return(fs, &[Value::Bool(result)]))
}

/// `__xime_dict_info(id)` → `(present, name, loaded)`。
pub(crate) fn native_dict_info(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => {
            let empty = str_value(vm, "");
            return Ok(vm.nat_return(fs, &[Value::Bool(false), empty, Value::Bool(false)]));
        }
    };
    let info = dictionary_handle(id).map(|handle| {
        let state = handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (state.dict_name.clone(), state.dict.loaded())
    });
    match info {
        Some((name, loaded)) => {
            let name = str_value(vm, &name);
            Ok(vm.nat_return(fs, &[Value::Bool(true), name, Value::Bool(loaded)]))
        }
        None => {
            let empty = str_value(vm, "");
            Ok(vm.nat_return(fs, &[Value::Bool(false), empty, Value::Bool(false)]))
        }
    }
}

/// `__xime_user_info(id)` → `(present, name, loaded, tick)`。
pub(crate) fn native_user_info(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => {
            let empty = str_value(vm, "");
            return Ok(vm.nat_return(
                fs,
                &[Value::Bool(false), empty, Value::Bool(false), Value::Int(0)],
            ));
        }
    };
    let info = dictionary_handle(id).and_then(|handle| {
        let state = handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        state
            .user
            .as_ref()
            .map(|user| (state.user_name.clone(), user.loaded(), user.tick() as i64))
    });
    match info {
        Some((name, loaded, tick)) => {
            let name = str_value(vm, &name);
            Ok(vm.nat_return(
                fs,
                &[
                    Value::Bool(true),
                    name,
                    Value::Bool(loaded),
                    Value::Int(tick),
                ],
            ))
        }
        None => {
            let empty = str_value(vm, "");
            Ok(vm.nat_return(
                fs,
                &[Value::Bool(false), empty, Value::Bool(false), Value::Int(0)],
            ))
        }
    }
}

/// `__xime_dict_decode(id, code_csv)` → token 串（字符串数组）。
///
/// 对齐 C++ `Dictionary::Decode`：逐音节取拼写，遇空串返回已累积的前缀。
pub(crate) fn native_dict_decode(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) if id > 0 => id as u64,
        _ => {
            let empty = str_value(vm, "");
            return Ok(vm.nat_return(fs, &[empty]));
        }
    };
    let code = parse_code_csv(&byte_string(&vm.nat_arg(fs, nargs, 1)));
    let mut out = String::new();
    if let Some(handle) = dictionary_handle(id) {
        let state = handle
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for syllable_id in code {
            let syllable = state.dict.table().get_syllable_by_id(syllable_id);
            if syllable.is_empty() {
                break;
            }
            push_token(&mut out, &syllable);
        }
    }
    let blob = str_value(vm, &out);
    Ok(vm.nat_return(fs, &[blob]))
}
