use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use dict::dictionary::Dictionary;
use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::*;
use crate::native::schema::*;

pub(crate) struct DictionaryState {
    pub(crate) dict: Arc<Dictionary>,
    pub(crate) user: Option<dict::user_dictionary::UserDictionary>,
    pub(crate) named: HashMap<String, Arc<Dictionary>>,
    pub(crate) user_db_path: Option<std::path::PathBuf>,
}

pub(crate) fn dictionaries() -> &'static Mutex<HashMap<u64, DictionaryState>> {
    static REGISTRY: OnceLock<Mutex<HashMap<u64, DictionaryState>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(crate) fn encode_entries(entries: &[dict::user_dictionary::DictEntry]) -> String {
    let mut out = String::new();
    for entry in entries {
        let text = entry.text.as_str();
        let weight = entry.weight.to_string();
        let code = entry.custom_code.as_str();
        out.push_str(&format!(
            "{}:{}{}:{}{}:{};",
            text.len(),
            text,
            weight.len(),
            weight,
            code.len(),
            code
        ));
    }
    out
}

pub(crate) fn native_dict_entries(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let code = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let predictive = matches!(vm.nat_arg(fs, nargs, 2), Value::Bool(true));
    let limit = match vm.nat_arg(fs, nargs, 3) {
        Value::Int(limit) if limit > 0 => limit as usize,
        _ => usize::MAX,
    };
    let entries = {
        let registry = dictionaries().lock().expect("dictionary registry");
        registry
            .get(&id)
            .map(|state| {
                let mut entries = state.dict.lookup_words(&code, predictive);
                entries.truncate(limit);
                entries
            })
            .unwrap_or_default()
    };
    let encoded = encode_entries(&entries);
    let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

pub(crate) fn native_named_dict_entries(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let namespace = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let code = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let predictive = matches!(vm.nat_arg(fs, nargs, 3), Value::Bool(true));
    let limit = match vm.nat_arg(fs, nargs, 4) {
        Value::Int(limit) if limit > 0 => limit as usize,
        _ => usize::MAX,
    };
    let entries = {
        let mut registry = dictionaries().lock().expect("dictionary registry");
        let Some(state) = registry.get_mut(&id) else {
            return Ok(vm.nat_return(fs, &[Value::Nil]));
        };
        if namespace.is_empty() {
            let mut entries = state.dict.lookup_words(&code, predictive);
            entries.truncate(limit);
            entries
        } else {
            if !state.named.contains_key(&namespace) {
                let data_dir = data_dirs().lock().expect("data dirs").get(&id).cloned();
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
            let mut entries = dict.lookup_words(&code, predictive);
            entries.truncate(limit);
            entries
        }
    };
    let encoded = encode_entries(&entries);
    let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

pub(crate) fn native_user_entries(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Nil])),
    };
    let code = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let predictive = matches!(vm.nat_arg(fs, nargs, 2), Value::Bool(true));
    let entries = {
        let mut registry = dictionaries().lock().expect("dictionary registry");
        registry
            .get_mut(&id)
            .and_then(|state| state.user.as_mut())
            .map(|user| user.lookup_words(&code, predictive))
            .unwrap_or_default()
    };
    let encoded = encode_entries(&entries);
    let value = Value::Str(vm.heap.intern(encoded.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

pub(crate) fn native_user_update(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let id = match vm.nat_arg(fs, nargs, 0) {
        Value::Int(id) => id as u64,
        _ => return Ok(vm.nat_return(fs, &[Value::Bool(false)])),
    };
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let code = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let commits = match vm.nat_arg(fs, nargs, 3) {
        Value::Int(commits) => commits as i32,
        _ => 1,
    };
    let updated = {
        let mut registry = dictionaries().lock().expect("dictionary registry");
        let Some(state) = registry.get_mut(&id) else {
            return Ok(vm.nat_return(fs, &[Value::Bool(false)]));
        };
        let entry = dict::user_dictionary::DictEntry {
            text,
            custom_code: code,
            ..dict::user_dictionary::DictEntry::default()
        };
        let updated = state
            .user
            .as_mut()
            .is_some_and(|user| user.update_entry(&entry, commits));
        if updated
            && let Some(path) = &state.user_db_path
            && let Some(user) = &mut state.user
        {
            let mut db = dict::user_db::LevelDbUserDb::new(path);
            user.sync_to_leveldb(&mut db);
        }
        updated
    };
    Ok(vm.nat_return(fs, &[Value::Bool(updated)]))
}
