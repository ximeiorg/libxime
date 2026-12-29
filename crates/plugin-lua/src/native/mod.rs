//! 暴露给 Lua 的原生库。
//!
//! 每个文件负责一类 API：注册表与它的 `native_*` 绑定放在一起，
//! 便于对照上游的 Lua 接口逐条核对。

pub(crate) mod api;
pub(crate) mod config;
pub(crate) mod dict;
pub(crate) mod key;
pub(crate) mod menu;
pub(crate) mod opencc;
pub(crate) mod paths;
pub(crate) mod projection;
pub(crate) mod regex;
pub(crate) mod resources;
pub(crate) mod schema;
pub(crate) mod userdb;

use luna_core::vm::Vm;

pub(crate) use api::*;
pub(crate) use config::*;
pub(crate) use dict::*;
pub(crate) use key::*;
pub(crate) use menu::*;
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
    let dict_lookup = vm.native(native_dict_lookup);
    let named_dict_entries = vm.native(native_named_dict_entries);
    let user_lookup = vm.native(native_user_lookup);
    let user_update = vm.native(native_user_update);
    let user_transaction = vm.native(native_user_transaction);
    let dict_info = vm.native(native_dict_info);
    let user_info = vm.native(native_user_info);
    let dict_decode = vm.native(native_dict_decode);
    let reverse_lookup_new = vm.native(native_reverse_lookup_new);
    let reverse_db_new = vm.native(native_reverse_db_new);
    let reverse_lookup_db = vm.native(native_reverse_lookup_db);
    let schema_source = vm.native(native_schema_source);
    let userdb_new = vm.native(native_userdb_new);
    let userdb_open = vm.native(native_userdb_open);
    let userdb_open_read_only = vm.native(native_userdb_open_read_only);
    let userdb_close = vm.native(native_userdb_close);
    let userdb_fetch = vm.native(native_userdb_fetch);
    let userdb_update = vm.native(native_userdb_update);
    let userdb_erase = vm.native(native_userdb_erase);
    let userdb_loaded = vm.native(native_userdb_loaded);
    let userdb_disable = vm.native(native_userdb_disable);
    let userdb_enable = vm.native(native_userdb_enable);
    let userdb_info = vm.native(native_userdb_info);
    let userdb_query = vm.native(native_userdb_query);
    let userdb_accessor_reset = vm.native(native_userdb_accessor_reset);
    let userdb_accessor_jump = vm.native(native_userdb_accessor_jump);
    let userdb_accessor_next = vm.native(native_userdb_accessor_next);
    let opencc_new = vm.native(native_opencc_new);
    let opencc_convert = vm.native(native_opencc_convert);
    let opencc_random_convert_text = vm.native(native_opencc_random_convert_text);
    let opencc_convert_word = vm.native(native_opencc_convert_word);
    let regex_new = vm.native(native_regex_new);
    let regex_find = vm.native(native_regex_find);
    let regex_match = vm.native(native_regex_match);
    let api_rime_version = vm.native(native_api_rime_version);
    let api_monotonic_ms = vm.native(native_api_monotonic_ms);
    let api_log = vm.native(native_api_log);
    let api_regex_match = vm.native(native_api_regex_match);
    let api_regex_search = vm.native(native_api_regex_search);
    let api_regex_replace = vm.native(native_api_regex_replace);
    let key_from_repr = vm.native(native_key_from_repr);
    let key_repr = vm.native(native_key_repr);
    let keyseq_from_repr = vm.native(native_keyseq_from_repr);
    let keyseq_repr = vm.native(native_keyseq_repr);
    let config_call = vm.native(native_config_call);
    let menu_candidate = vm.native(native_lua_menu_candidate);
    let _ = vm.set_global("__xime_lua_menu_candidate", menu_candidate);
    let _ = vm.set_global("__xime_projection_new", new);
    let _ = vm.set_global("__xime_projection_load", load);
    let _ = vm.set_global("__xime_projection_apply", apply);
    let _ = vm.set_global("__xime_dict_entries", dict_entries);
    let _ = vm.set_global("__xime_dict_lookup", dict_lookup);
    let _ = vm.set_global("__xime_named_dict_entries", named_dict_entries);
    let _ = vm.set_global("__xime_user_lookup", user_lookup);
    let _ = vm.set_global("__xime_user_update", user_update);
    let _ = vm.set_global("__xime_user_transaction", user_transaction);
    let _ = vm.set_global("__xime_dict_info", dict_info);
    let _ = vm.set_global("__xime_user_info", user_info);
    let _ = vm.set_global("__xime_dict_decode", dict_decode);
    let _ = vm.set_global("__xime_reverse_lookup_new", reverse_lookup_new);
    let _ = vm.set_global("__xime_reverse_db_new", reverse_db_new);
    let _ = vm.set_global("__xime_reverse_lookup_db", reverse_lookup_db);
    let _ = vm.set_global("__xime_schema_source", schema_source);
    let _ = vm.set_global("__xime_userdb_new", userdb_new);
    let _ = vm.set_global("__xime_userdb_open", userdb_open);
    let _ = vm.set_global("__xime_userdb_open_read_only", userdb_open_read_only);
    let _ = vm.set_global("__xime_userdb_close", userdb_close);
    let _ = vm.set_global("__xime_userdb_fetch", userdb_fetch);
    let _ = vm.set_global("__xime_userdb_update", userdb_update);
    let _ = vm.set_global("__xime_userdb_erase", userdb_erase);
    let _ = vm.set_global("__xime_userdb_loaded", userdb_loaded);
    let _ = vm.set_global("__xime_userdb_disable", userdb_disable);
    let _ = vm.set_global("__xime_userdb_enable", userdb_enable);
    let _ = vm.set_global("__xime_userdb_info", userdb_info);
    let _ = vm.set_global("__xime_userdb_query", userdb_query);
    let _ = vm.set_global("__xime_userdb_accessor_reset", userdb_accessor_reset);
    let _ = vm.set_global("__xime_userdb_accessor_jump", userdb_accessor_jump);
    let _ = vm.set_global("__xime_userdb_accessor_next", userdb_accessor_next);
    let _ = vm.set_global("__xime_opencc_new", opencc_new);
    let _ = vm.set_global("__xime_opencc_convert", opencc_convert);
    let _ = vm.set_global(
        "__xime_opencc_random_convert_text",
        opencc_random_convert_text,
    );
    let _ = vm.set_global("__xime_opencc_convert_word", opencc_convert_word);
    let _ = vm.set_global("__xime_regex_new", regex_new);
    let _ = vm.set_global("__xime_regex_find", regex_find);
    let _ = vm.set_global("__xime_regex_match", regex_match);
    let _ = vm.set_global("__xime_api_rime_version", api_rime_version);
    let _ = vm.set_global("__xime_api_monotonic_ms", api_monotonic_ms);
    let _ = vm.set_global("__xime_api_log", api_log);
    let _ = vm.set_global("__xime_api_regex_match", api_regex_match);
    let _ = vm.set_global("__xime_api_regex_search", api_regex_search);
    let _ = vm.set_global("__xime_api_regex_replace", api_regex_replace);
    let _ = vm.set_global("__xime_key_from_repr", key_from_repr);
    let _ = vm.set_global("__xime_key_repr", key_repr);
    let _ = vm.set_global("__xime_keyseq_from_repr", keyseq_from_repr);
    let _ = vm.set_global("__xime_keyseq_repr", keyseq_repr);
    let _ = vm.set_global("__xime_config_call", config_call);
}

/// A Lua VM plus the standard libraries used by Rime Lua scripts.
pub(crate) fn component_module(module: &str) -> &str {
    module
}
