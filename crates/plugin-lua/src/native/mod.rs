//! 暴露给 Lua 的原生库。
//!
//! 每个文件负责一类 API：注册表与它的 `native_*` 绑定放在一起，
//! 便于对照上游的 Lua 接口逐条核对。

pub(crate) mod dict;
pub(crate) mod opencc;
pub(crate) mod projection;
pub(crate) mod regex;
pub(crate) mod schema;
pub(crate) mod userdb;

use luna_core::vm::Vm;

pub(crate) use dict::*;
pub(crate) use opencc::*;
pub(crate) use projection::*;
pub(crate) use regex::*;
pub(crate) use schema::*;
pub(crate) use userdb::*;

pub(crate) fn install_native_libraries(vm: &mut Vm) {
    let new = vm.native(native_projection_new);
    let load = vm.native(native_projection_load);
    let apply = vm.native(native_projection_apply);
    let dict_entries = vm.native(native_dict_entries);
    let named_dict_entries = vm.native(native_named_dict_entries);
    let user_entries = vm.native(native_user_entries);
    let user_update = vm.native(native_user_update);
    let reverse_lookup = vm.native(native_reverse_lookup);
    let schema_source = vm.native(native_schema_source);
    let userdb_new = vm.native(native_userdb_new);
    let userdb_fetch = vm.native(native_userdb_fetch);
    let userdb_update = vm.native(native_userdb_update);
    let userdb_erase = vm.native(native_userdb_erase);
    let userdb_query = vm.native(native_userdb_query);
    let opencc_new = vm.native(native_opencc_new);
    let opencc_convert = vm.native(native_opencc_convert);
    let opencc_convert_word = vm.native(native_opencc_convert_word);
    let regex_new = vm.native(native_regex_new);
    let regex_find = vm.native(native_regex_find);
    let regex_match = vm.native(native_regex_match);
    let _ = vm.set_global("__xime_projection_new", new);
    let _ = vm.set_global("__xime_projection_load", load);
    let _ = vm.set_global("__xime_projection_apply", apply);
    let _ = vm.set_global("__xime_dict_entries", dict_entries);
    let _ = vm.set_global("__xime_named_dict_entries", named_dict_entries);
    let _ = vm.set_global("__xime_user_entries", user_entries);
    let _ = vm.set_global("__xime_user_update", user_update);
    let _ = vm.set_global("__xime_reverse_lookup", reverse_lookup);
    let _ = vm.set_global("__xime_schema_source", schema_source);
    let _ = vm.set_global("__xime_userdb_new", userdb_new);
    let _ = vm.set_global("__xime_userdb_fetch", userdb_fetch);
    let _ = vm.set_global("__xime_userdb_update", userdb_update);
    let _ = vm.set_global("__xime_userdb_erase", userdb_erase);
    let _ = vm.set_global("__xime_userdb_query", userdb_query);
    let _ = vm.set_global("__xime_opencc_new", opencc_new);
    let _ = vm.set_global("__xime_opencc_convert", opencc_convert);
    let _ = vm.set_global("__xime_opencc_convert_word", opencc_convert_word);
    let _ = vm.set_global("__xime_regex_new", regex_new);
    let _ = vm.set_global("__xime_regex_find", regex_find);
    let _ = vm.set_global("__xime_regex_match", regex_match);
}

/// A Lua VM plus the standard libraries used by Rime Lua scripts.
pub(crate) fn component_module(module: &str) -> &str {
    module.trim_start_matches('*')
}
