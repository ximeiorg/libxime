//! Android JNI 薄适配层：把 `XimeApi` 暴露为 `com.kingzcheung.xime.rime.RimeEngine`
//! 的 native 方法。当前覆盖会话生命周期、按键、输入、候选与选择子集。

use std::sync::{Mutex, OnceLock};

use api::{DistributionIdentity, TraitsConfig, XimeApi};
use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JFloatArray, JObject, JString, JValue};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jstring};

fn api() -> &'static Mutex<XimeApi> {
    static API: OnceLock<Mutex<XimeApi>> = OnceLock::new();
    API.get_or_init(|| Mutex::new(XimeApi::new()))
}

fn t9_dict() -> &'static Mutex<plugin_t9::digit_userdict::T9DigitUserDict> {
    static DICT: OnceLock<Mutex<plugin_t9::digit_userdict::T9DigitUserDict>> = OnceLock::new();
    DICT.get_or_init(|| Mutex::new(plugin_t9::digit_userdict::T9DigitUserDict::new("")))
}

fn save_t9_dict() {
    t9_dict()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .compact();
}

fn t9_digits(pinyin: &str) -> String {
    plugin_t9::pinyin_map::pinyin_to_digit_code(pinyin).unwrap_or_else(|| pinyin.to_string())
}

fn user_data_dir() -> &'static Mutex<String> {
    static DIR: OnceLock<Mutex<String>> = OnceLock::new();
    DIR.get_or_init(|| Mutex::new(String::new()))
}

fn shared_data_dir() -> &'static Mutex<String> {
    static DIR: OnceLock<Mutex<String>> = OnceLock::new();
    DIR.get_or_init(|| Mutex::new(String::new()))
}

fn session() -> &'static Mutex<Option<u64>> {
    static SESSION: OnceLock<Mutex<Option<u64>>> = OnceLock::new();
    SESSION.get_or_init(|| Mutex::new(None))
}

fn current_session_id() -> Option<u64> {
    *session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn bypass_state() -> &'static Mutex<Option<(u64, String)>> {
    static BYPASS: OnceLock<Mutex<Option<(u64, String)>>> = OnceLock::new();
    BYPASS.get_or_init(|| Mutex::new(None))
}

fn to_java_string(env: &mut JNIEnv<'_>, value: &str) -> jstring {
    env.new_string(value)
        .map(|string| string.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

struct NativeSnapshot {
    committed: String,
    input: String,
    preedit: String,
    caret_pos: i32,
    preedit_cursor_pos: i32,
    candidates: Vec<(String, String)>,
    ascii: bool,
    has_next: bool,
    has_prev: bool,
    t9_panel: String,
    t9_options: String,
}

fn page_pairs(id: u64) -> Vec<(String, String)> {
    let mut api = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    api.menu_snapshot(id)
        .filter(|menu| menu.has_menu)
        .map(|menu| menu.candidates)
        .unwrap_or_default()
}

fn take_snapshot() -> NativeSnapshot {
    let Some(id) = current_session_id() else {
        return NativeSnapshot {
            committed: String::new(),
            input: String::new(),
            preedit: String::new(),
            caret_pos: 0,
            preedit_cursor_pos: 0,
            candidates: Vec::new(),
            ascii: false,
            has_next: false,
            has_prev: false,
            t9_panel: String::new(),
            t9_options: String::new(),
        };
    };
    let mut api = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let committed = api.get_commit(id).unwrap_or_default();
    let input = api.get_input(id).unwrap_or_default();
    let preedit_info = api.preedit_info(id);
    let (preedit, preedit_cursor_pos) = preedit_info
        .as_ref()
        .map(|info| (info.text.clone(), info.caret_pos as i32))
        .unwrap_or_default();
    let caret_pos = api.caret_pos(id).unwrap_or(0) as i32;
    let menu = api.menu_snapshot(id);
    let (candidates, has_next, has_prev) = match menu {
        Some(menu) if menu.has_menu => (menu.candidates, !menu.is_last_page, menu.page_no > 0),
        _ => (Vec::new(), true, false),
    };
    let ascii = api.session_option(id, "ascii_mode").unwrap_or(false);
    let t9_panel;
    let t9_options;
    if api.t9_active(id) {
        t9_panel = plugin_t9::processor::panel_state_string();
        let panel_digits = t9_panel.split(';').nth(4).unwrap_or("").to_string();
        let digits = if panel_digits.is_empty() {
            input
                .chars()
                .filter(char::is_ascii_digit)
                .collect::<String>()
        } else {
            panel_digits
        };
        let options = plugin_t9::pinyin_map::first_syllable_options(&digits, 20);
        t9_options = options
            .iter()
            .map(|option| format!("{}|{}", option.pinyin, option.digit_length))
            .collect::<Vec<_>>()
            .join(",");
    } else {
        t9_panel = String::new();
        t9_options = String::new();
    }
    NativeSnapshot {
        committed,
        input,
        preedit,
        caret_pos,
        preedit_cursor_pos,
        candidates,
        ascii,
        has_next,
        has_prev,
        t9_panel,
        t9_options,
    }
}

/// 关闭会话执行用户词库操作后再重建（避免 LevelDB 句柄冲突）。
fn with_session_closed<R>(op: impl FnOnce(&mut XimeApi) -> R) -> R {
    let old = session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    let schema_id = old.and_then(|id| {
        let mut api = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let schema = api.get_current_schema(id).unwrap_or_default();
        let _ = api.destroy_session(id);
        (!schema.is_empty()).then_some(schema)
    });
    let result = {
        let mut api = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        op(&mut api)
    };
    let new_id = {
        let mut api = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let id = api.create_session();
        if let Some(schema_id) = schema_id {
            let _ = api.switch_schema(id, &schema_id);
        }
        id
    };
    *session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(new_id);
    result
}

fn user_yaml_path() -> Option<std::path::PathBuf> {
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    (!dir.is_empty()).then(|| std::path::Path::new(&dir).join("user.yaml"))
}

fn user_yaml_read(_key: &str) -> Option<config::Config> {
    let path = user_yaml_path()?;
    if path.is_file() {
        config::Config::load_from_file(path).ok()
    } else {
        Some(config::Config::new())
    }
}

fn user_yaml_update(key: &str, item: config::ConfigItem) -> bool {
    let Some(path) = user_yaml_path() else {
        return false;
    };
    let mut config = if path.is_file() {
        config::Config::load_from_file(&path).unwrap_or_default()
    } else {
        config::Config::new()
    };
    let ok = config.set_item(key, item);
    ok && config.save_to_file(&path).is_ok()
}

fn cpp_bool_value(config: &config::Config, key: &str) -> Option<bool> {
    let value = config.get_value(key)?.to_string_value();
    if value.is_empty() {
        return None;
    }
    if value.eq_ignore_ascii_case("true") {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

fn schema_config_for_jni(schema_id: &str) -> Option<config::Config> {
    let api = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    api.load_deployed_schema_config(schema_id)
}

fn find_patch_value(text: &str, key: &str) -> String {
    let mut value = String::new();
    for line in text.split('\n') {
        let Some(k) = line.find(key) else {
            continue;
        };
        let rest = &line[k + key.len()..];
        let Some(colon) = rest.find(':') else {
            continue;
        };
        let mut candidate = rest[colon + 1..].to_string();
        if let Some(hash) = candidate.find('#') {
            candidate.truncate(hash);
        }
        let trimmed = candidate
            .trim_start_matches([' ', '\t', '"', '\''])
            .trim_end_matches([' ', '\t', '"', '\'']);
        if !trimmed.is_empty() {
            value = trimmed.to_string();
        }
    }
    value
}

fn strip_legacy_t9_lines(text: &str) -> String {
    const NEEDLES: [&str; 12] = [
        "engine/processors/@before 0",
        "engine/filters/@before 0",
        "t9/isDisplayOriginalPreedit",
        "engine/translators/@after 0",
        "engine/translators/@before 0",
        "t9/enable_date_translator",
        "\"translator/packs\"",
        "translator/packs:",
        "t9_user_translator",
        "derive/^([a-z])",
        "derive/^([zcs]h)",
        "enable_abbrev_recall",
    ];
    let mut out = String::new();
    let mut inside_block = false;
    for line in text.split_terminator('\n') {
        let trimmed = line.trim_start_matches([' ', '\t', '\r']);
        if !inside_block && trimmed.starts_with("# >>> xime") {
            inside_block = true;
        } else if inside_block && trimmed.starts_with("# <<< xime") {
            inside_block = false;
        }
        let drop = !inside_block && NEEDLES.iter().any(|needle| line.contains(needle));
        if !drop {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn ensure_t9_pack_dict_file(user_dir: &str, pack_name: &str) {
    if pack_name.is_empty() {
        return;
    }
    let path = std::path::Path::new(user_dir).join(format!("{pack_name}.dict.yaml"));
    if path.exists() {
        return;
    }
    let header = format!(
        "# Rime dict\n---\nname: {pack_name}\nversion: '1.0'\nsort: original\nuse_preset_vocabulary: false\n...\n"
    );
    let _ = std::fs::write(path, header);
}

fn t9_pack_table_bin_missing(user_dir: &str, pack_name: &str) -> bool {
    if pack_name.is_empty() {
        return false;
    }
    !std::path::Path::new(user_dir)
        .join("build")
        .join(format!("{pack_name}.table.bin"))
        .exists()
}

fn ensure_t9_schema_patches(schema_id: &str) -> bool {
    let user_dir = user_data_dir()
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let shared_dir = shared_data_dir()
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    ensure_t9_schema_patches_in(schema_id, &user_dir, &shared_dir)
}

fn ensure_t9_schema_patches_in(schema_id: &str, user_dir: &str, shared_dir: &str) -> bool {
    use plugin_t9::patch_utils::{
        PacksState, evaluate_packs_state, has_preedit_lua_filter, normalize_imported_dicts_block,
        read_managed_block, replace_managed_block, sanitize_pack_name,
    };
    let mut schema_content = String::new();
    'ext: for ext in [".schema.yaml", ".yaml"] {
        for dir in [user_dir, shared_dir] {
            if dir.is_empty() {
                continue;
            }
            let path = std::path::Path::new(dir).join(format!("{schema_id}{ext}"));
            if let Ok(text) = std::fs::read_to_string(&path) {
                schema_content = text;
                break 'ext;
            }
        }
    }
    let mut is_t9 = schema_id.to_ascii_lowercase().contains("t9");
    if !is_t9
        && !schema_content.is_empty()
        && let Some(pos) = schema_content.find("schema_id:")
    {
        let end = schema_content[pos..]
            .find('\n')
            .map_or(schema_content.len(), |offset| pos + offset);
        if schema_content[pos..end].to_ascii_lowercase().contains("t9") {
            is_t9 = true;
        }
    }
    if !is_t9 || schema_content.is_empty() || user_dir.is_empty() {
        return false;
    }
    let custom_path = std::path::Path::new(user_dir).join(format!("{schema_id}.custom.yaml"));
    let mut existing = std::fs::read_to_string(&custom_path).unwrap_or_default();
    let repaired = normalize_imported_dicts_block(&existing);
    if repaired != existing {
        let _ = std::fs::write(&custom_path, &repaired);
        existing = repaired;
    }
    const BEGIN: &str = "# >>> xime:t9";
    const END: &str = "# <<< xime:t9";
    let migrating = read_managed_block(&existing, BEGIN, END).is_none();
    let has_preedit = has_preedit_lua_filter(&schema_content) || has_preedit_lua_filter(&existing);
    let mut lines: Vec<String> = Vec::new();
    if !schema_content.contains("t9_processor") {
        lines.push("  \"engine/processors/@before 0\": t9_processor".to_string());
    }
    if !schema_content.contains("t9_filter") {
        lines.push("  \"engine/filters/@before 0\": t9_filter".to_string());
    }
    if !schema_content.contains("isDisplayOriginalPreedit") {
        let v = find_patch_value(&existing, "t9/isDisplayOriginalPreedit");
        let v = if v.is_empty() {
            if has_preedit { "true" } else { "false" }.to_string()
        } else {
            v
        };
        lines.push(format!("  \"t9/isDisplayOriginalPreedit\": {v}"));
    }
    if !schema_content.contains("t9_date_translator") {
        lines.push("  \"engine/translators/@after 0\": t9_date_translator".to_string());
    }
    if !schema_content.contains("enable_date_translator") {
        let v = find_patch_value(&existing, "t9/enable_date_translator");
        let v = if v.is_empty() { "true".to_string() } else { v };
        lines.push(format!("  \"t9/enable_date_translator\": {v}"));
    }
    let canonical_pack = format!("user_{}", sanitize_pack_name(schema_id));
    let mut need_packs_patch = false;
    let mut actual_pack_name = String::new();
    let mut out_name = None;
    match evaluate_packs_state(&existing, &mut out_name) {
        PacksState::Keep => {
            actual_pack_name = out_name.unwrap_or_default();
            lines.push(format!("  \"translator/packs\": [\"{actual_pack_name}\"]"));
        }
        PacksState::Repair => {
            actual_pack_name = canonical_pack;
            need_packs_patch = true;
            lines.push(format!("  \"translator/packs\": [\"{actual_pack_name}\"]"));
        }
        PacksState::Missing => {}
    }
    let body = lines.join("\n");
    let base = if migrating {
        strip_legacy_t9_lines(&existing)
    } else {
        existing.clone()
    };
    let next = replace_managed_block(&base, BEGIN, END, &body);
    if next != existing {
        if next.is_empty() {
            let _ = std::fs::remove_file(&custom_path);
        } else if std::fs::write(&custom_path, &next).is_err() {
            return false;
        }
    }
    if need_packs_patch {
        ensure_t9_pack_dict_file(user_dir, &actual_pack_name);
    }
    t9_pack_table_bin_missing(user_dir, &actual_pack_name)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeInitialize(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    dir_arg: JString<'_>,
    shared_data_dir_arg: JString<'_>,
) {
    let Ok(dir) = env.get_string(&dir_arg) else {
        return;
    };
    let dir: String = dir.into();
    let shared = env
        .get_string(&shared_data_dir_arg)
        .map(String::from)
        .unwrap_or_default();
    *user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = dir.clone();
    *shared_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = shared.clone();
    {
        let mut api = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        api.configure_traits(&TraitsConfig {
            shared_data_dir: (!shared.is_empty()).then(|| shared.clone()),
            user_data_dir: Some(dir.clone()),
            distribution_name: Some("Xime".to_string()),
            distribution_code_name: Some("kime".to_string()),
            distribution_version: Some("1.0.0".to_string()),
            app_name: Some("rime.kime".to_string()),
            prebuilt_data_dir: None,
            staging_dir: None,
        });
        api.set_distribution_identity(DistributionIdentity {
            distribution_name: "Xime".to_string(),
            distribution_code_name: "kime".to_string(),
            distribution_version: "1.0.0".to_string(),
            user_id: String::new(),
        });
        let config_path = std::path::Path::new(&dir).join("xime_user_config.txt");
        if config_path.is_file() {
            let _ = api.load_user_config(config_path);
        }
    }
    let path = std::path::Path::new(&dir).join("t9_digit.userdb");
    {
        let mut dict = t9_dict()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        dict.set_path(&path);
        let legacy = std::path::Path::new(&dir).join("t9_userdict.txt");
        if let Ok(text) = std::fs::read_to_string(&legacy) {
            dict.import_text(&text);
            let _ = std::fs::remove_file(legacy);
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeHasSession(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    if current_session_id().is_some() {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeCreateSession(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let id = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .create_session();
    *session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(id);
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeProcessKey(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _keycode: jint,
    _mask: jint,
) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    if api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .process_key(id, _keycode as u32, _mask)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSetInput(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    input: JString<'_>,
) -> jboolean {
    let Ok(input) = env.get_string(&input) else {
        return JNI_FALSE;
    };
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    let input: String = input.into();
    if api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_input(id, &input)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetInput(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let Some(id) = current_session_id() else {
        return to_java_string(&mut env, "");
    };
    let input = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_input(id)
        .unwrap_or_default();
    to_java_string(&mut env, &input)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetCandidates<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jobjectArray {
    let candidates: Vec<String> = current_session_id()
        .map(|id| page_pairs(id).into_iter().map(|(text, _)| text).collect())
        .unwrap_or_default();
    strings_array(&mut env, &candidates)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSelectCandidate(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    index: jint,
) -> jboolean {
    select_candidate(index, false)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativePageDown(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    if api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .process_key(id, 0xff56, 0)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativePageUp(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    if api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .process_key(id, 0xff55, 0)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeCommit(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let Some(id) = current_session_id() else {
        return to_java_string(&mut env, "");
    };
    let committed = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get_commit(id)
        .unwrap_or_default();
    to_java_string(&mut env, &committed)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetCurrentSchema(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let schema = current_session_id()
        .and_then(|id| {
            api()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .get_status(id)
        })
        .map(|status| status.schema_id)
        .unwrap_or_default();
    to_java_string(&mut env, &schema)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeIsMaintaining(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    if XimeApi::is_maintenance_mode() {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSetVerboseLogging(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _enabled: jboolean,
) {
}

fn delete_candidate(index: jint, global: bool) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    if index < 0 {
        return JNI_FALSE;
    }
    let mut api = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let deleted = if global {
        api.delete_candidate(id, index as usize)
    } else {
        api.delete_candidate_on_page(id, index as usize)
    };
    if deleted { JNI_TRUE } else { JNI_FALSE }
}

fn select_candidate(index: jint, global: bool) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    if index < 0 {
        return JNI_FALSE;
    }
    let mut api = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let selected = if global {
        api.select_candidate(id, index as usize)
    } else {
        api.select_candidate_on_page(id, index as usize)
    };
    if selected { JNI_TRUE } else { JNI_FALSE }
}

fn new_string_object<'local>(env: &mut JNIEnv<'local>, value: &str) -> JObject<'local> {
    match env.new_string(value) {
        Ok(string) => JObject::from(string),
        Err(_) => JObject::null(),
    }
}

fn candidate_rows(env: &mut JNIEnv<'_>, rows: &[Vec<String>]) -> jni::sys::jobjectArray {
    let Ok(string_class) = env.find_class("java/lang/String") else {
        return std::ptr::null_mut();
    };
    let Ok(array_class) = env.find_class("[Ljava/lang/String;") else {
        return std::ptr::null_mut();
    };
    let Ok(outer) = env.new_object_array(rows.len() as i32, &array_class, JObject::null()) else {
        return std::ptr::null_mut();
    };
    for (row_index, row) in rows.iter().enumerate() {
        let Ok(inner) = env.new_object_array(row.len() as i32, &string_class, JObject::null())
        else {
            continue;
        };
        for (column, value) in row.iter().enumerate() {
            let string = env.new_string(value);
            if let Ok(string) = string {
                let _ = env.set_object_array_element(&inner, column as i32, string);
            }
        }
        let _ = env.set_object_array_element(&outer, row_index as i32, inner);
    }
    outer.into_raw()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetCandidatesWithComments<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jobjectArray {
    let rows: Vec<Vec<String>> = current_session_id()
        .map(|id| {
            page_pairs(id)
                .into_iter()
                .map(|(text, comment)| vec![text, comment])
                .collect()
        })
        .unwrap_or_default();
    candidate_rows(&mut env, &rows)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetAllCandidates<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    max_count: jint,
) -> jni::sys::jobjectArray {
    let items = current_session_id()
        .and_then(|id| {
            api()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .all_menu_candidates(id)
        })
        .unwrap_or_default();
    let mut rows: Vec<Vec<String>> = items
        .into_iter()
        .map(|(text, comment)| vec![text, comment])
        .collect();
    if max_count > 0 {
        rows.truncate(max_count as usize);
    }
    candidate_rows(&mut env, &rows)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeBypassLookup<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    input: JString<'local>,
    max_count: jint,
) -> jni::sys::jobjectArray {
    let Ok(input) = env.get_string(&input) else {
        return candidate_rows(&mut env, &[]);
    };
    let input: String = input.into();
    let mut rows: Vec<Vec<String>> = Vec::new();
    if !input.is_empty() {
        let main_schema = current_session_id()
            .and_then(|id| {
                api()
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .get_status(id)
            })
            .map(|status| status.schema_id)
            .unwrap_or_default();
        let mut api = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut bypass = bypass_state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if bypass.is_none() {
            let id = api.create_session();
            if id != 0 {
                *bypass = Some((id, String::new()));
            }
        }
        if let Some((id, schema)) = bypass.as_mut() {
            if !main_schema.is_empty() && main_schema != *schema {
                api.switch_schema(*id, &main_schema);
                *schema = main_schema;
            }
            if api.set_input(*id, &input) {
                rows = api
                    .all_menu_candidates(*id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(text, comment)| vec![text, comment])
                    .collect();
            }
            api.clear_composition(*id);
        }
    }
    if max_count > 0 {
        rows.truncate(max_count as usize);
    }
    candidate_rows(&mut env, &rows)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetCompositionCommitCode(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let text = current_session_id()
        .and_then(|id| {
            api()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .composition_script_text(id)
        })
        .unwrap_or_default();
    to_java_string(&mut env, &text)
}

fn candidate_array<'local>(
    env: &mut JNIEnv<'local>,
    values: &[(String, String)],
) -> JObject<'local> {
    let Ok(class) = env.find_class("com/kingzcheung/xime/rime/RimeCandidate") else {
        return JObject::null();
    };
    let Ok(array) = env.new_object_array(values.len() as i32, &class, JObject::null()) else {
        return JObject::null();
    };
    for (index, (value, comment)) in values.iter().enumerate() {
        let text = new_string_object(env, value);
        let comment = new_string_object(env, comment);
        let Ok(candidate) = env.new_object(
            "com/kingzcheung/xime/rime/RimeCandidate",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&text), JValue::Object(&comment)],
        ) else {
            continue;
        };
        let _ = env.set_object_array_element(&array, index as i32, candidate);
    }
    array.into()
}

fn new_rime_composition<'local>(env: &mut JNIEnv<'local>) -> JObject<'local> {
    let snapshot = take_snapshot();
    let input = new_string_object(env, &snapshot.input);
    let preedit = new_string_object(env, &snapshot.preedit);
    let committed = new_string_object(env, &snapshot.committed);
    let candidates = candidate_array(env, &snapshot.candidates);
    env.new_object(
        "com/kingzcheung/xime/rime/RimeComposition",
        "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;[Lcom/kingzcheung/xime/rime/RimeCandidate;ZZZII)V",
        &[
            JValue::Object(&input),
            JValue::Object(&preedit),
            JValue::Object(&committed),
            JValue::Object(&candidates),
            JValue::Bool(if snapshot.has_next { JNI_TRUE } else { JNI_FALSE }),
            JValue::Bool(if snapshot.has_prev { JNI_TRUE } else { JNI_FALSE }),
            JValue::Bool(if snapshot.ascii { JNI_TRUE } else { JNI_FALSE }),
            JValue::Int(snapshot.caret_pos),
            JValue::Int(snapshot.preedit_cursor_pos),
        ],
    )
    .unwrap_or_else(|_| JObject::null())
}

fn new_rime_process_result<'local>(env: &mut JNIEnv<'local>, processed: bool) -> JObject<'local> {
    let snapshot = take_snapshot();
    let committed = new_string_object(env, &snapshot.committed);
    let input = new_string_object(env, &snapshot.input);
    let preedit = new_string_object(env, &snapshot.preedit);
    let candidates = candidate_array(env, &snapshot.candidates);
    let panel = new_string_object(env, &snapshot.t9_panel);
    let syllables = new_string_object(env, &snapshot.t9_options);
    env.new_object(
        "com/kingzcheung/xime/rime/RimeProcessResult",
        "(ZLjava/lang/String;Ljava/lang/String;Ljava/lang/String;[Lcom/kingzcheung/xime/rime/RimeCandidate;ZZZLjava/lang/String;Ljava/lang/String;II)V",
        &[
            JValue::Bool(if processed { JNI_TRUE } else { JNI_FALSE }),
            JValue::Object(&committed),
            JValue::Object(&input),
            JValue::Object(&preedit),
            JValue::Object(&candidates),
            JValue::Bool(if snapshot.ascii { JNI_TRUE } else { JNI_FALSE }),
            JValue::Bool(if snapshot.has_next { JNI_TRUE } else { JNI_FALSE }),
            JValue::Bool(if snapshot.has_prev { JNI_TRUE } else { JNI_FALSE }),
            JValue::Object(&panel),
            JValue::Object(&syllables),
            JValue::Int(snapshot.caret_pos),
            JValue::Int(snapshot.preedit_cursor_pos),
        ],
    )
    .unwrap_or_else(|_| JObject::null())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetComposition<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jobject {
    new_rime_composition(&mut env).into_raw()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSelectCandidateByGlobalIndex(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    index: jint,
) -> jboolean {
    select_candidate(index, true)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeDeleteCandidateOnCurrentPage(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    index: jint,
) -> jboolean {
    delete_candidate(index, false)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeDeleteCandidateByGlobalIndex(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    index: jint,
) -> jboolean {
    delete_candidate(index, true)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeHasNextPage(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    let has_next = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .menu_snapshot(id)
        .is_some_and(|menu| menu.has_menu && !menu.is_last_page);
    if has_next { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeHasPrevPage(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    let has_prev = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .menu_snapshot(id)
        .is_some_and(|menu| menu.has_menu && menu.page_no > 0);
    if has_prev { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeClearComposition(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(id) = current_session_id() {
        api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear_composition(id);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeToggleAsciiMode(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    let mut api = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let current = api.session_option(id, "ascii_mode").unwrap_or(false);
    let target = !current;
    let ok = api.set_session_option(id, "ascii_mode", target);
    let now = api.session_option(id, "ascii_mode").unwrap_or(false);
    if ok && now == target {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeIsAsciiMode(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    if api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .session_option(id, "ascii_mode")
        .unwrap_or(false)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSetOption(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    option: JString<'_>,
    value: jboolean,
) {
    let Ok(option) = env.get_string(&option) else {
        return;
    };
    let option: String = option.into();
    if let Some(id) = current_session_id() {
        api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_session_option(id, &option, value != 0);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetOption(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    option: JString<'_>,
) -> jboolean {
    let Ok(option) = env.get_string(&option) else {
        return JNI_FALSE;
    };
    let option: String = option.into();
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    if api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .session_option(id, &option)
        .unwrap_or(false)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSwitchSchema(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    schema_id: JString<'_>,
) -> jboolean {
    let (Ok(schema_id), Some(id)) = (env.get_string(&schema_id), current_session_id()) else {
        return JNI_FALSE;
    };
    let schema_id: String = schema_id.into();
    let mut api = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !api.switch_schema(id, &schema_id) {
        return JNI_FALSE;
    }
    let current = api
        .get_status(id)
        .map(|status| status.schema_id)
        .unwrap_or_default();
    if current == schema_id {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeEnsureT9SchemaPatches(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    schema_id: JString<'_>,
) -> jboolean {
    let Ok(schema_id) = env.get_string(&schema_id) else {
        return JNI_FALSE;
    };
    let schema_id: String = schema_id.into();
    if ensure_t9_schema_patches(&schema_id) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSyncUserData(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if dir.is_empty() {
        return JNI_FALSE;
    }
    if let Some(id) = session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
    {
        let _ = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .destroy_session(id);
    }
    t9_dict()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .compact();
    let started = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .start_sync_user_data();
    if !started {
        return JNI_FALSE;
    }
    while XimeApi::is_maintenance_mode() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    XimeApi::join_maintenance_thread();
    t9_dict()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .compact();
    let new_id = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .create_session();
    *session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(new_id);
    if new_id != 0 { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeDeploy(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    full_check: jboolean,
) -> jboolean {
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if dir.is_empty() {
        return JNI_FALSE;
    }
    if let Some(id) = session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
    {
        let _ = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .destroy_session(id);
    }
    XimeApi::join_maintenance_thread();
    let _ = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .start_maintenance(full_check != 0);
    while XimeApi::is_maintenance_mode() {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    XimeApi::join_maintenance_thread();
    let new_id = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .create_session();
    *session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(new_id);
    if new_id != 0 { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeLookupText(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
) -> jstring {
    let Ok(text) = env.get_string(&text) else {
        return to_java_string(&mut env, "");
    };
    let text: String = text.into();
    let Some(id) = current_session_id() else {
        return to_java_string(&mut env, "");
    };
    match api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .lookup_text(id, &text)
    {
        Some(result) => to_java_string(&mut env, &result),
        None => to_java_string(&mut env, ""),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetAvailableSchemas<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jobjectArray {
    let schemas: Vec<String> = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .schema_list_entries()
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    strings_array(&mut env, &schemas)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetSchemaString(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    schema_id: JString<'_>,
    key: JString<'_>,
) -> jstring {
    let (Ok(schema_id), Ok(key)) = (env.get_string(&schema_id), env.get_string(&key)) else {
        return std::ptr::null_mut();
    };
    let schema_id: String = schema_id.into();
    let key: String = key.into();
    let Some(config) = schema_config_for_jni(&schema_id) else {
        return std::ptr::null_mut();
    };
    match config.get_string(&key).filter(|value| !value.is_empty()) {
        Some(value) => to_java_string(&mut env, &value),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetUserConfigString(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    key: JString<'_>,
) -> jstring {
    let Ok(key) = env.get_string(&key) else {
        return std::ptr::null_mut();
    };
    let key: String = key.into();
    let value = user_yaml_read(&key)
        .and_then(|config| config.get_string(&key))
        .filter(|value| !value.is_empty());
    match value {
        Some(value) => to_java_string(&mut env, &value),
        None => std::ptr::null_mut(),
    }
}

fn strings_array<'local>(env: &mut JNIEnv<'local>, values: &[String]) -> jni::sys::jobjectArray {
    let Ok(string_class) = env.find_class("java/lang/String") else {
        return std::ptr::null_mut();
    };
    let Ok(array) = env.new_object_array(values.len() as i32, &string_class, JObject::null())
    else {
        return std::ptr::null_mut();
    };
    for (index, value) in values.iter().enumerate() {
        if let Ok(string) = env.new_string(value) {
            let _ = env.set_object_array_element(&array, index as i32, string);
        }
    }
    array.into_raw()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeInstallSignalHandler(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _user_data_dir: JString<'_>,
) {
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeProcessKeyAndGetResult<
    'local,
>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    keycode: jint,
    mask: jint,
) -> jni::sys::jobject {
    let processed = current_session_id().is_some_and(|id| {
        api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .process_key(id, keycode as u32, mask)
    });
    new_rime_process_result(&mut env, processed).into_raw()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetProcessResult<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    _processed: jboolean,
) -> jni::sys::jobject {
    new_rime_process_result(&mut env, _processed != 0).into_raw()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeValidateConfigFile(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
) -> jboolean {
    let Ok(path) = env.get_string(&path) else {
        return JNI_FALSE;
    };
    let path: String = path.into();
    if api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .validate_config_file(path)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeReadUserDictText(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    dict_name: JString<'_>,
) -> jstring {
    let Ok(name) = env.get_string(&dict_name) else {
        return std::ptr::null_mut();
    };
    let name: String = name.into();
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let text = with_session_closed(|_api| {
        let db_path = std::path::Path::new(&dir).join(format!("{name}.userdb"));
        if !db_path.exists() {
            return String::new();
        }
        let mut db = dict::user_db::LevelDbUserDb::new(&db_path).with_name(&name);
        let mut user_dict = dict::user_dictionary::UserDictionary::new();
        user_dict.load_from_leveldb(&mut db);
        db.close();
        user_dict
            .export_tsv(&name)
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect::<Vec<_>>()
            .join("\n")
    });
    if text.is_empty() {
        return std::ptr::null_mut();
    }
    let mut out = text;
    out.push('\n');
    to_java_string(&mut env, &out)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeExportUserDict(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    dict_name: JString<'_>,
    text_file_path: JString<'_>,
) -> jint {
    let (Ok(name), Ok(path)) = (env.get_string(&dict_name), env.get_string(&text_file_path)) else {
        return -1;
    };
    let name: String = name.into();
    let path: String = path.into();
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    with_session_closed(|_api| {
        let db_path = std::path::Path::new(&dir).join(format!("{name}.userdb"));
        if !db_path.exists() {
            return -1;
        }
        let mut db = dict::user_db::LevelDbUserDb::new(&db_path).with_name(&name);
        let mut user_dict = dict::user_dictionary::UserDictionary::new();
        user_dict.load_from_leveldb(&mut db);
        db.close();
        let text = user_dict.export_tsv(&name);
        let count = text
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .count() as jint;
        if std::fs::write(&path, text).is_ok() {
            count
        } else {
            -1
        }
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeImportUserDict(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    dict_name: JString<'_>,
    text_file_path: JString<'_>,
) -> jint {
    let (Ok(name), Ok(path)) = (env.get_string(&dict_name), env.get_string(&text_file_path)) else {
        return -1;
    };
    let name: String = name.into();
    let path: String = path.into();
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    with_session_closed(|api| {
        let db_path = std::path::Path::new(&dir).join(format!("{name}.userdb"));
        api.set_data_dir(&dir);
        api.reset_user_dict_cache();
        if db_path.exists() {
            let _ = api.load_user_dict_from_leveldb(&name, &db_path);
        }
        let count = api
            .import_user_dict_file(&name, &path)
            .map_or(-1, |count| count as jint);
        if count >= 0 {
            let _ = api.sync_user_dict_to_leveldb(&name, &db_path);
        }
        api.reset_user_dict_cache();
        count
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeRestoreUserDict(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    snapshot_path: JString<'_>,
) -> jboolean {
    let Ok(path) = env.get_string(&snapshot_path) else {
        return JNI_FALSE;
    };
    let path: String = path.into();
    let name = std::fs::read_to_string(&path).ok().and_then(|text| {
        dict::user_db::parse_plain_userdb_text(&text)
            .0
            .get("/db_name")
            .cloned()
    });
    let Some(name) = name.filter(|name| !name.is_empty()) else {
        return JNI_FALSE;
    };
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    with_session_closed(|api| {
        api.set_data_dir(&dir);
        api.restore_user_dict_file(&name, &path).is_ok()
    }) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetSchemaList<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    schema_id: JString<'local>,
    key: JString<'local>,
) -> jni::sys::jobjectArray {
    let (Ok(schema_id), Ok(key)) = (env.get_string(&schema_id), env.get_string(&key)) else {
        return std::ptr::null_mut();
    };
    let schema_id: String = schema_id.into();
    let key: String = key.into();
    let Some(config) = schema_config_for_jni(&schema_id) else {
        return strings_array(&mut env, &[]);
    };
    let values: Vec<String> = config
        .get_list(&key)
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_value().map(config::ConfigValue::to_string_value))
                .collect()
        })
        .unwrap_or_default();
    strings_array(&mut env, &values)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetUserConfigBool(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    key: JString<'_>,
) -> jboolean {
    let Ok(key) = env.get_string(&key) else {
        return JNI_FALSE;
    };
    let key: String = key.into();
    let value = user_yaml_read(&key)
        .and_then(|config| cpp_bool_value(&config, &key))
        .unwrap_or(false);
    if value { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetUserConfigBoolOrNull(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    key: JString<'_>,
) -> jint {
    let Ok(key) = env.get_string(&key) else {
        return -1;
    };
    let key: String = key.into();
    match user_yaml_read(&key).and_then(|config| cpp_bool_value(&config, &key)) {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSetUserConfigString(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    key: JString<'_>,
    value: JString<'_>,
) -> jboolean {
    let (Ok(key), Ok(value)) = (env.get_string(&key), env.get_string(&value)) else {
        return JNI_FALSE;
    };
    let key: String = key.into();
    let value: String = value.into();
    if user_yaml_update(
        &key,
        config::ConfigItem::Value(config::ConfigValue::String(value)),
    ) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSetUserConfigBool(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    key: JString<'_>,
    value: jboolean,
) -> jboolean {
    let Ok(key) = env.get_string(&key) else {
        return JNI_FALSE;
    };
    let key: String = key.into();
    let text = if value != 0 { "true" } else { "false" };
    if user_yaml_update(
        &key,
        config::ConfigItem::Value(config::ConfigValue::String(text.to_string())),
    ) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeIsModuleRegistered(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    module_name: JString<'_>,
) -> jboolean {
    let Ok(module_name) = env.get_string(&module_name) else {
        return JNI_FALSE;
    };
    let module_name: String = module_name.into();
    // 与 `xime-jni` 实际编译进静态库的模块保持一致。
    let registered = matches!(
        module_name.as_str(),
        "core"
            | "dict"
            | "gears"
            | "levers"
            | "deployer"
            | "t9"
            | "predict"
            | "correction"
            | "lua"
            | "octagram"
    );
    if registered { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSetPageSize(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    schema_id: JString<'_>,
    page_size: jint,
) {
    if page_size <= 0 {
        return;
    }
    let Ok(schema_id) = env.get_string(&schema_id) else {
        return;
    };
    let schema_id: String = schema_id.into();
    let _ = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_schema_page_size(&schema_id, page_size as usize);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeDestroy(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    t9_dict()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .compact();
    let mut api = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(id) = session()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
    {
        let _ = api.destroy_session(id);
    }
    if let Some((id, _)) = bypass_state()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take()
    {
        let _ = api.destroy_session(id);
    }
    api.finalize_service();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9SelectCandidate(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    pinyin: JString<'_>,
    text: JString<'_>,
    text_length: jint,
) -> jboolean {
    if !plugin_t9::processor::processor_active() {
        return JNI_FALSE;
    }
    let Ok(pinyin) = env.get_string(&pinyin) else {
        return JNI_FALSE;
    };
    let pinyin: String = pinyin.into();
    let text = if text.is_null() {
        String::new()
    } else {
        match env.get_string(&text) {
            Ok(text) => text.into(),
            Err(_) => return JNI_FALSE,
        }
    };
    let (rime_consumed, is_t9_user) = current_session_id().map_or((-1, false), |id| {
        api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .t9_query_rime_candidate(id, &pinyin, &text)
            .map_or((-1, false), |info| (info.consumed_digits, info.is_t9_user))
    });
    let fully = plugin_t9::processor::right_commit_with_user(
        &pinyin,
        text_length.max(0) as usize,
        rime_consumed,
        is_t9_user,
    )
    .is_none_or(|(fully, _)| fully);
    if fully { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9Memorize(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
    pinyin: JString<'_>,
) -> jboolean {
    if !plugin_t9::processor::processor_active() {
        return JNI_FALSE;
    }
    let Ok(text) = env.get_string(&text) else {
        return JNI_FALSE;
    };
    let pinyin = if pinyin.is_null() {
        String::new()
    } else {
        match env.get_string(&pinyin) {
            Ok(pinyin) => pinyin.into(),
            Err(_) => return JNI_FALSE,
        }
    };
    let text: String = text.into();
    let handled = current_session_id().is_some_and(|id| {
        api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .t9_memorize(id, &text, &pinyin)
    });
    if !handled {
        let digits = t9_digits(&pinyin);
        let _ = t9_dict()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .memorize(&digits, &text, &pinyin);
        save_t9_dict();
    }
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9Forget(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
    pinyin: JString<'_>,
) -> jboolean {
    if !plugin_t9::processor::processor_active() {
        return JNI_FALSE;
    }
    let Ok(text) = env.get_string(&text) else {
        return JNI_FALSE;
    };
    let pinyin = if pinyin.is_null() {
        String::new()
    } else {
        match env.get_string(&pinyin) {
            Ok(pinyin) => pinyin.into(),
            Err(_) => return JNI_FALSE,
        }
    };
    let text: String = text.into();
    let ok = current_session_id().is_some_and(|id| {
        api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .t9_forget(id, &text, &pinyin)
    });
    if ok { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9SelectPinyinDirect(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    pinyin: JString<'_>,
    digit_length: jint,
) -> jboolean {
    if !plugin_t9::processor::processor_active() {
        return JNI_FALSE;
    }
    let Ok(pinyin) = env.get_string(&pinyin) else {
        return JNI_FALSE;
    };
    let pinyin: String = pinyin.into();
    let _ = plugin_t9::processor::select_pinyin_direct(&pinyin, digit_length);
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9GetLeftPanelState(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let state = plugin_t9::processor::panel_state_string();
    to_java_string(&mut env, &state)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9ClearComposition(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    mode: jint,
) {
    if !plugin_t9::processor::processor_active() {
        return;
    }
    if mode != 0 {
        plugin_t9::processor::reset_shared_state();
    }
    if let Some(id) = current_session_id() {
        api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear_composition(id);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9FlushRimeInput(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(id) = current_session_id() {
        api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .t9_flush_rime_input(id);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9GetAndConsumeUndoneRightCommitCount(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    plugin_t9::processor::get_and_consume_undone_right_commit_count()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9GetRemainingDigits(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let digits = plugin_t9::processor::remaining_digits();
    to_java_string(&mut env, &digits)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9GetFirstSyllableOptions(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    digits: JString<'_>,
    max_results: jint,
) -> jstring {
    let Ok(digits) = env.get_string(&digits) else {
        return to_java_string(&mut env, "");
    };
    let digits: String = digits.into();
    let limit = max_results.max(0) as usize;
    let text = plugin_t9::processor::first_syllable_options(&digits, limit).join(",");
    to_java_string(&mut env, &text)
}

// ---- Correction plugin side channel (upstream-compatible C symbols) ----

/// 约定：坐标数组里的 NaN 表示该键没有真实触点，不能参与几何打分。
fn build_taps(
    letters: &str,
    off_x: Option<&[f32]>,
    off_y: Option<&[f32]>,
    n: usize,
) -> Vec<plugin_correction::scoring::TapInfo> {
    let mut taps = Vec::new();
    for (index, letter) in letters.chars().take(n).enumerate() {
        let raw = match (off_x, off_y) {
            (Some(xs), Some(ys)) => Some((xs[index], ys[index])),
            _ => None,
        };
        let has_offset = raw.is_some_and(|(x, y)| !x.is_nan() && !y.is_nan());
        let (off_x, off_y) = match raw {
            Some((x, y)) if has_offset => (x, y),
            _ => (0.0, 0.0),
        };
        taps.push(plugin_correction::scoring::TapInfo {
            letter,
            off_x,
            off_y,
            has_offset,
        });
    }
    taps
}

/// # Safety
/// `letters` must be a NUL-terminated ASCII string; `off_x`/`off_y` must
/// provide `n` floats when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn correction_set_taps(
    letters: *const std::ffi::c_char,
    off_x: *const f32,
    off_y: *const f32,
    n: std::ffi::c_int,
) {
    if letters.is_null() || n <= 0 {
        return;
    }
    let Ok(text) = unsafe { std::ffi::CStr::from_ptr(letters) }.to_str() else {
        return;
    };
    let Some(id) = current_session_id() else {
        return;
    };
    let xs = (!off_x.is_null()).then(|| unsafe { std::slice::from_raw_parts(off_x, n as usize) });
    let ys = (!off_y.is_null()).then(|| unsafe { std::slice::from_raw_parts(off_y, n as usize) });
    let taps = build_taps(text, xs, ys, n as usize);
    let _ = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_correction_taps(id, taps);
}

#[unsafe(no_mangle)]
pub extern "C" fn correction_set_enabled(enabled: std::ffi::c_int) {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_correction_enabled(id, enabled != 0);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn correction_clear_taps() {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_correction_taps(id, Vec::new());
    }
}

/// # Safety
/// `channel_path` / `code_table_path` may be NULL or NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn correction_set_model_paths(
    _channel_path: *const std::ffi::c_char,
    _code_table_path: *const std::ffi::c_char,
) {
}

#[unsafe(no_mangle)]
pub extern "C" fn correction_set_channel_params(sigma_x: f32, sigma_y: f32) {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_correction_channel_params(id, sigma_x, sigma_y);
    }
}

/// # Safety
/// `path` may be NULL or NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn correction_set_log_file(_path: *const std::ffi::c_char) {}

// ---- com.kingzcheung.xime.correction.CorrectionNative ----

fn correction_letter_array(env: &mut JNIEnv<'_>, letters: &JByteArray) -> Vec<char> {
    env.convert_byte_array(letters)
        .map(|bytes| bytes.into_iter().map(char::from).collect())
        .unwrap_or_default()
}

fn correction_float_array(env: &mut JNIEnv<'_>, values: &JFloatArray) -> Vec<f32> {
    let Ok(length) = env.get_array_length(values) else {
        return Vec::new();
    };
    let mut out = vec![0.0f32; length.max(0) as usize];
    if !out.is_empty() && env.get_float_array_region(values, 0, &mut out).is_err() {
        return Vec::new();
    }
    out
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_correction_CorrectionNative_nativeSetTaps(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    letters: JByteArray<'_>,
    off_x: JFloatArray<'_>,
    off_y: JFloatArray<'_>,
) {
    let letters = correction_letter_array(&mut env, &letters);
    let xs = correction_float_array(&mut env, &off_x);
    let ys = correction_float_array(&mut env, &off_y);
    let Some(id) = current_session_id() else {
        return;
    };
    let taps = letters
        .into_iter()
        .enumerate()
        .map(|(index, letter)| plugin_correction::scoring::TapInfo {
            letter,
            off_x: xs.get(index).copied().unwrap_or(0.0),
            off_y: ys.get(index).copied().unwrap_or(0.0),
            has_offset: !xs.is_empty() && !ys.is_empty(),
        })
        .collect();
    let _ = api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_correction_taps(id, taps);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_correction_CorrectionNative_nativeClearTaps(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_correction_taps(id, Vec::new());
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_correction_CorrectionNative_nativeSetEnabled(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    enabled: jboolean,
) {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_correction_enabled(id, enabled != JNI_FALSE);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_correction_CorrectionNative_nativeSetChannelParams(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    sigma_x: f32,
    sigma_y: f32,
) {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .set_correction_channel_params(id, sigma_x, sigma_y);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_correction_CorrectionNative_nativeSetModelPaths(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    channel_path: JString<'_>,
    freq_path: JString<'_>,
) {
    let channel = env
        .get_string(&channel_path)
        .ok()
        .map(|value| value.into())
        .filter(|value: &String| !value.is_empty())
        .map(std::path::PathBuf::from);
    let freq = env
        .get_string(&freq_path)
        .ok()
        .map(|value| value.into())
        .filter(|value: &String| !value.is_empty())
        .map(std::path::PathBuf::from);
    api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .set_correction_model_paths(freq, channel);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_correction_CorrectionNative_nativeSetLogFile(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    path: JString<'_>,
) {
    let _ = env.get_string(&path);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_correction_CorrectionNative_nativeEnsureCorrectedSchemaPatch(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    schema: JString<'_>,
    user_data_dir: JString<'_>,
) -> jboolean {
    let Ok(schema) = env.get_string(&schema) else {
        return JNI_FALSE;
    };
    let schema: String = schema.into();
    let Ok(data_dir) = env.get_string(&user_data_dir) else {
        return JNI_FALSE;
    };
    let data_dir: String = data_dir.into();
    if schema.is_empty() || data_dir.is_empty() {
        return JNI_FALSE;
    }
    let path = std::path::Path::new(&data_dir).join(format!("{schema}.custom.yaml"));
    if path.is_file() {
        return JNI_TRUE;
    }
    let text = "patch:\n  \"engine/translators/@before 0\": correction_translator\n  \"correction/enable\": true\n  \"correction/patch_version\": 2\n";
    if std::fs::write(&path, text).is_ok() {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[cfg(test)]
mod tests {
    use super::{build_taps, ensure_t9_schema_patches_in};
    use std::path::{Path, PathBuf};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xime-jni-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn write(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(path, content).expect("write file");
    }

    #[test]
    fn nan_taps_have_no_offset() {
        let xs = [f32::NAN, 0.5];
        let ys = [0.1, f32::NAN];
        let taps = build_taps("ab", Some(&xs), Some(&ys), 2);
        assert!(!taps[0].has_offset);
        assert_eq!(taps[0].off_x, 0.0);
        assert_eq!(taps[0].off_y, 0.0);
        assert!(!taps[1].has_offset);
    }

    #[test]
    fn valid_tap_keeps_offset() {
        let xs = [1.0];
        let ys = [2.0];
        let taps = build_taps("a", Some(&xs), Some(&ys), 1);
        assert!(taps[0].has_offset);
        assert_eq!(taps[0].off_x, 1.0);
        assert_eq!(taps[0].off_y, 2.0);
    }

    #[test]
    fn non_t9_schema_is_skipped() {
        let shared = temp_dir("patch-non-t9");
        let user = shared.join("user");
        std::fs::create_dir_all(&user).expect("user dir");
        write(&shared.join("pinyin.schema.yaml"), "schema_id: pinyin\n");
        assert!(!ensure_t9_schema_patches_in(
            "pinyin",
            user.to_str().unwrap_or_default(),
            shared.to_str().unwrap_or_default()
        ));
        assert!(!user.join("pinyin.custom.yaml").exists());
        let _ = std::fs::remove_dir_all(&shared);
    }

    #[test]
    fn t9_schema_injects_all_components_once() {
        let shared = temp_dir("patch-inject");
        let user = shared.join("user");
        std::fs::create_dir_all(&user).expect("user dir");
        write(
            &shared.join("t9_pinyin.schema.yaml"),
            "schema_id: t9_pinyin\nengine:\n  processors:\n    - uniquifier\n",
        );
        let user_s = user.to_str().unwrap_or_default();
        let shared_s = shared.to_str().unwrap_or_default();
        // 无个人词库行 → 无需部署
        assert!(!ensure_t9_schema_patches_in("t9_pinyin", user_s, shared_s));
        let custom = std::fs::read_to_string(user.join("t9_pinyin.custom.yaml")).expect("custom");
        assert!(custom.contains("  # >>> xime:t9\n"));
        assert!(custom.contains("  # <<< xime:t9\n"));
        assert!(custom.contains("\"engine/processors/@before 0\": t9_processor"));
        assert!(custom.contains("\"engine/filters/@before 0\": t9_filter"));
        assert!(custom.contains("\"t9/isDisplayOriginalPreedit\": false"));
        assert!(custom.contains("\"engine/translators/@after 0\": t9_date_translator"));
        assert!(custom.contains("\"t9/enable_date_translator\": true"));
        assert!(!custom.contains("translator/packs"));
        // 再次调用结果一致
        assert!(!ensure_t9_schema_patches_in("t9_pinyin", user_s, shared_s));
        let again = std::fs::read_to_string(user.join("t9_pinyin.custom.yaml")).expect("custom");
        assert_eq!(again, custom);
        let _ = std::fs::remove_dir_all(&shared);
    }

    #[test]
    fn schema_id_field_marks_t9_and_preedit_filter_sets_default_true() {
        let shared = temp_dir("patch-preedit");
        let user = shared.join("user");
        std::fs::create_dir_all(&user).expect("user dir");
        write(
            &shared.join("wanxiang.schema.yaml"),
            "schema_id: wanxiang_t9\nengine:\n  filters:\n    - lua_filter@*wanxiang.super_comment_preedit\n",
        );
        let user_s = user.to_str().unwrap_or_default();
        let shared_s = shared.to_str().unwrap_or_default();
        assert!(!ensure_t9_schema_patches_in("wanxiang", user_s, shared_s));
        let custom = std::fs::read_to_string(user.join("wanxiang.custom.yaml")).expect("custom");
        assert!(custom.contains("\"t9/isDisplayOriginalPreedit\": true"));
        let _ = std::fs::remove_dir_all(&shared);
    }

    #[test]
    fn malformed_packs_is_repaired_and_pack_dict_is_created() {
        let shared = temp_dir("patch-packs");
        let user = shared.join("user");
        std::fs::create_dir_all(&user).expect("user dir");
        write(
            &shared.join("t9_pinyin.schema.yaml"),
            "schema_id: t9_pinyin\n",
        );
        write(
            &user.join("t9_pinyin.custom.yaml"),
            "patch:\n  \"translator/packs\": [\"user_\"\"\"]\n",
        );
        let user_s = user.to_str().unwrap_or_default();
        let shared_s = shared.to_str().unwrap_or_default();
        // 表尚未编译 → 需要部署
        assert!(ensure_t9_schema_patches_in("t9_pinyin", user_s, shared_s));
        let custom = std::fs::read_to_string(user.join("t9_pinyin.custom.yaml")).expect("custom");
        assert!(!custom.contains("user_\"\""));
        assert!(custom.contains("\"translator/packs\": [\"user_t9_pinyin\"]"));
        let pack = user.join("user_t9_pinyin.dict.yaml");
        let pack_text = std::fs::read_to_string(&pack).expect("pack dict");
        assert!(pack_text.starts_with("# Rime dict\n---\nname: user_t9_pinyin\n"));
        // 编译后不再要求部署
        write(&user.join("build/user_t9_pinyin.table.bin"), "bin");
        assert!(!ensure_t9_schema_patches_in("t9_pinyin", user_s, shared_s));
        assert_eq!(
            std::fs::read_to_string(user.join("t9_pinyin.custom.yaml")).expect("custom"),
            custom
        );
        let _ = std::fs::remove_dir_all(&shared);
    }

    #[test]
    fn legacy_t9_lines_are_migrated_into_managed_block() {
        let shared = temp_dir("patch-legacy");
        let user = shared.join("user");
        std::fs::create_dir_all(&user).expect("user dir");
        write(
            &shared.join("t9_pinyin.schema.yaml"),
            "schema_id: t9_pinyin\n",
        );
        write(
            &user.join("t9_pinyin.custom.yaml"),
            "patch:\n  menu/page_size: 7\n  \"engine/processors/@before 0\": t9_processor\n  \"t9/isDisplayOriginalPreedit\": false\n",
        );
        let user_s = user.to_str().unwrap_or_default();
        let shared_s = shared.to_str().unwrap_or_default();
        assert!(!ensure_t9_schema_patches_in("t9_pinyin", user_s, shared_s));
        let custom = std::fs::read_to_string(user.join("t9_pinyin.custom.yaml")).expect("custom");
        assert!(custom.contains("menu/page_size: 7"));
        assert!(custom.contains("\"t9/isDisplayOriginalPreedit\": false"));
        assert_eq!(custom.matches("t9_processor").count(), 1);
        assert!(custom.contains("# >>> xime:t9"));
        let _ = std::fs::remove_dir_all(&shared);
    }

    #[test]
    fn broken_imported_dicts_block_is_repaired_on_disk() {
        let shared = temp_dir("patch-imported");
        let user = shared.join("user");
        std::fs::create_dir_all(&user).expect("user dir");
        write(
            &shared.join("t9_pinyin.schema.yaml"),
            "schema_id: t9_pinyin\n",
        );
        write(
            &user.join("t9_pinyin.custom.yaml"),
            "patch:\n  # >>> xime-imported-dicts\n    - xime_import_ab12cd34\n  # <<< xime-imported-dicts\n",
        );
        let user_s = user.to_str().unwrap_or_default();
        let shared_s = shared.to_str().unwrap_or_default();
        assert!(!ensure_t9_schema_patches_in("t9_pinyin", user_s, shared_s));
        let custom = std::fs::read_to_string(user.join("t9_pinyin.custom.yaml")).expect("custom");
        assert!(custom.contains("  \"translator/packs/+\":\n"));
        assert!(custom.contains("    - xime_import_ab12cd34\n"));
        let _ = std::fs::remove_dir_all(&shared);
    }
}
