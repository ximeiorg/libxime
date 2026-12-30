//! 最小 C ABI：供后续 JNI / 薄适配层调用。
//!
//! 这是 Xime 自有 ABI，不声称与上游 结构体二进制兼容；
//! 完整 `data_size` 函数表在后续里程碑补齐。

use std::ffi::{CStr, CString, c_char};
use std::sync::{Mutex, OnceLock};

use crate::XimeApi;

pub(crate) fn api() -> &'static Mutex<XimeApi> {
    static API: OnceLock<Mutex<XimeApi>> = OnceLock::new();
    API.get_or_init(|| Mutex::new(XimeApi::new()))
}

pub(crate) fn with_api<R>(f: impl FnOnce(&mut XimeApi) -> R) -> R {
    f(&mut api()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()))
}

#[repr(C)]
pub struct XimeSession {
    pub(crate) id: u64,
}

#[unsafe(no_mangle)]
pub extern "C" fn xime_get_version() -> *const c_char {
    static VERSION: OnceLock<CString> = OnceLock::new();
    VERSION
        .get_or_init(|| CString::new("0.1.0").unwrap_or_default())
        .as_ptr()
}

#[unsafe(no_mangle)]
pub extern "C" fn xime_create_session() -> *mut XimeSession {
    let id = with_api(XimeApi::create_session);
    Box::into_raw(Box::new(XimeSession { id }))
}

/// # Safety
/// `session` must be null or a pointer returned by `xime_create_session`;
/// ownership is consumed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_destroy_session(session: *mut XimeSession) -> bool {
    if session.is_null() {
        return false;
    }
    let session = unsafe { Box::from_raw(session) };
    with_api(|api| api.destroy_session(session.id))
}

/// # Safety
/// `session` must be valid; `input` must be a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_set_input(session: *mut XimeSession, input: *const c_char) -> bool {
    if session.is_null() || input.is_null() {
        return false;
    }
    let Ok(input) = unsafe { CStr::from_ptr(input) }.to_str() else {
        return false;
    };
    let id = unsafe { &*session }.id;
    with_api(|api| api.set_input(id, input))
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_candidate_count(session: *mut XimeSession) -> usize {
    if session.is_null() {
        return 0;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.page_candidates(id).len())
}

/// # Safety
/// `session` must be valid; returned string must be freed with
/// `xime_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_candidate(
    session: *mut XimeSession,
    index: usize,
) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    let candidate = with_api(|api| api.page_candidates(id).get(index).cloned());
    match candidate.and_then(|text| CString::new(text).ok()) {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `text` must be null or a pointer returned by `xime_get_candidate` that has
/// not been freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_free_string(text: *mut c_char) {
    if !text.is_null() {
        unsafe {
            drop(CString::from_raw(text));
        }
    }
}

/// # Safety
/// `session` must be valid; returned string must be freed with `xime_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_input(session: *mut XimeSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    let input = with_api(|api| api.get_context(id).map(|context| context.composition));
    match input.and_then(|text| CString::new(text).ok()) {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_process_key(
    session: *mut XimeSession,
    keycode: u32,
    modifier: i32,
) -> bool {
    if session.is_null() {
        return false;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.process_key(id, keycode, modifier))
}

/// # Safety
/// `session` must be valid; returned string must be freed with `xime_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_commit(session: *mut XimeSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    match with_api(|api| api.commit(id)).and_then(|text| CString::new(text).ok()) {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_has_menu(session: *mut XimeSession) -> bool {
    if session.is_null() {
        return false;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.get_context(id).is_some_and(|context| context.has_menu))
}

/// # Safety
/// `session` must be valid; returned string must be freed with `xime_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_schema_id(session: *mut XimeSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    match with_api(|api| api.get_status(id).map(|status| status.schema_id))
        .and_then(|text| CString::new(text).ok())
    {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_page_down(session: *mut XimeSession) -> bool {
    if session.is_null() {
        return false;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.page_down(id))
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_page_up(session: *mut XimeSession) -> bool {
    if session.is_null() {
        return false;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.page_up(id))
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_set_page_size(session: *mut XimeSession, page_size: usize) -> bool {
    if session.is_null() || page_size == 0 {
        return false;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.set_page_size(id, page_size))
}

/// # Safety
/// `path` must be a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_validate_config_file(path: *const c_char) -> bool {
    if path.is_null() {
        return false;
    }
    let Ok(path) = unsafe { CStr::from_ptr(path) }.to_str() else {
        return false;
    };
    with_api(|api| api.validate_config_file(path))
}

/// # Safety
/// `name` must be a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_set_option(name: *const c_char, value: bool) {
    if name.is_null() {
        return;
    }
    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return;
    };
    with_api(|api| api.set_option(name, value));
}

/// # Safety
/// `name` must be a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_option(name: *const c_char) -> bool {
    if name.is_null() {
        return false;
    }
    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return false;
    };
    with_api(|api| api.get_option(name))
}

/// # Safety
/// `session` must be valid; returned string must be freed with `xime_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_schema_name(session: *mut XimeSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    match with_api(|api| api.get_status(id).map(|status| status.schema_name))
        .and_then(|text| CString::new(text).ok())
    {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_select_candidate(session: *mut XimeSession, index: usize) -> bool {
    if session.is_null() {
        return false;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.select_candidate(id, index))
}

/// # Safety
/// `session` must be valid; returned string must be freed with `xime_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_candidate_comment(
    session: *mut XimeSession,
    index: usize,
) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    let comment = with_api(|api| {
        api.page_candidate_pairs(id)
            .get(index)
            .map(|(_, comment)| comment.clone())
    });
    match comment.and_then(|text| CString::new(text).ok()) {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `session` must be valid; returned string must be freed with `xime_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_committed_text(session: *mut XimeSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    match with_api(|api| api.get_context(id).map(|context| context.committed_text))
        .and_then(|text| CString::new(text).ok())
    {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_segmentation(session: *mut XimeSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    let text = with_api(|api| {
        api.segmentation(id).map(|segments| {
            segments
                .into_iter()
                .map(|(start, end, tags)| format!("{start}:{end}:{}", tags.join(",")))
                .collect::<Vec<_>>()
                .join(";")
        })
    })
    .unwrap_or_default();
    CString::new(text)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `session` must be valid; `letters` must be NUL-terminated and the float
/// arrays must provide `n` elements when non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_set_correction_taps(
    session: *mut XimeSession,
    letters: *const c_char,
    off_x: *const f32,
    off_y: *const f32,
    n: i32,
) -> bool {
    if session.is_null() || letters.is_null() || n <= 0 {
        return false;
    }
    let Ok(text) = unsafe { std::ffi::CStr::from_ptr(letters) }.to_str() else {
        return false;
    };
    let id = unsafe { &*session }.id;
    let mut taps = Vec::new();
    for (index, ch) in text.chars().take(n as usize).enumerate() {
        let (x, y) = unsafe {
            if off_x.is_null() || off_y.is_null() {
                (0.0, 0.0)
            } else {
                (*off_x.add(index), *off_y.add(index))
            }
        };
        taps.push(plugin_correction::scoring::TapInfo {
            letter: ch,
            off_x: x,
            off_y: y,
            has_offset: !off_x.is_null() && !off_y.is_null(),
        });
    }
    with_api(|api| api.set_correction_taps(id, taps))
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_candidate_types(session: *mut XimeSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    let text = with_api(|api| api.candidate_types(id))
        .map(|types| types.join("\n"))
        .unwrap_or_default();
    CString::new(text)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_commit_history(session: *mut XimeSession) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    let text = with_api(|api| api.commit_history(id))
        .map(|history| history.join("\n"))
        .unwrap_or_default();
    CString::new(text)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_page_candidate_count(session: *mut XimeSession) -> usize {
    if session.is_null() {
        return 0;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.page_candidates(id).len())
}

/// # Safety
/// `session` must be valid; returned string must be freed with `xime_free_string`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_page_candidate(
    session: *mut XimeSession,
    index: usize,
) -> *mut c_char {
    if session.is_null() {
        return std::ptr::null_mut();
    }
    let id = unsafe { &*session }.id;
    let candidate = with_api(|api| api.page_candidates(id).get(index).cloned());
    match candidate.and_then(|text| CString::new(text).ok()) {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

pub(crate) fn user_data_dir() -> &'static Mutex<String> {
    static DIR: OnceLock<Mutex<String>> = OnceLock::new();
    DIR.get_or_init(|| Mutex::new(String::new()))
}

/// # Safety
/// `user_data_dir` / `shared_data_dir` must be NUL-terminated UTF-8 strings.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_initialize(
    user_dir: *const c_char,
    _shared_dir: *const c_char,
) -> bool {
    if user_dir.is_null() {
        return false;
    }
    let Ok(user_dir) = unsafe { CStr::from_ptr(user_dir) }.to_str() else {
        return false;
    };
    *user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = user_dir.to_string();
    with_api(|api| {
        api.set_data_dir(user_dir);
        let config_path = std::path::Path::new(user_dir).join("xime_user_config.txt");
        if config_path.is_file() {
            let _ = api.load_user_config(config_path);
        }
    });
    true
}

#[unsafe(no_mangle)]
pub extern "C" fn xime_deploy() -> bool {
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if dir.is_empty() {
        return false;
    }
    with_api(|api| api.deploy(dir).is_ok())
}

/// # Safety
/// `key` must be a NUL-terminated UTF-8 string; returned string must be freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_user_config_string(key: *const c_char) -> *mut c_char {
    if key.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(key) = unsafe { CStr::from_ptr(key) }.to_str() else {
        return std::ptr::null_mut();
    };
    let value = with_api(|api| api.get_user_config_string(key).map(ToString::to_string));
    match value.and_then(|text| CString::new(text).ok()) {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

/// # Safety
/// `key` must be a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_set_user_config_string(
    key: *const c_char,
    value: *const c_char,
) -> bool {
    if key.is_null() || value.is_null() {
        return false;
    }
    let (Ok(key), Ok(value)) = (
        unsafe { CStr::from_ptr(key) }.to_str(),
        unsafe { CStr::from_ptr(value) }.to_str(),
    ) else {
        return false;
    };
    with_api(|api| api.set_user_config_string(key, value))
}

/// # Safety
/// `key` must be a NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_user_config_bool(key: *const c_char) -> i32 {
    if key.is_null() {
        return -1;
    }
    let Ok(key) = unsafe { CStr::from_ptr(key) }.to_str() else {
        return -1;
    };
    match with_api(|api| api.get_user_config_bool(key)) {
        Some(true) => 1,
        Some(false) => 0,
        None => -1,
    }
}

/// # Safety
/// Strings must be NUL-terminated UTF-8; returned string must be freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_read_user_dict_text(name: *const c_char) -> *mut c_char {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(name) = unsafe { CStr::from_ptr(name) }.to_str() else {
        return std::ptr::null_mut();
    };
    let text = with_api(|api| api.read_user_dict_text(name));
    match CString::new(text) {
        Ok(text) => text.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// # Safety
/// Strings must be NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_export_user_dict(name: *const c_char, path: *const c_char) -> i32 {
    if name.is_null() || path.is_null() {
        return -1;
    }
    let (Ok(name), Ok(path)) = (
        unsafe { CStr::from_ptr(name) }.to_str(),
        unsafe { CStr::from_ptr(path) }.to_str(),
    ) else {
        return -1;
    };
    with_api(|api| api.export_user_dict(name, path)).map_or(-1, |count| count as i32)
}

/// # Safety
/// Strings must be NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_import_user_dict(name: *const c_char, path: *const c_char) -> i32 {
    if name.is_null() || path.is_null() {
        return -1;
    }
    let (Ok(name), Ok(path)) = (
        unsafe { CStr::from_ptr(name) }.to_str(),
        unsafe { CStr::from_ptr(path) }.to_str(),
    ) else {
        return -1;
    };
    with_api(|api| api.import_user_dict_file(name, path)).map_or(-1, |count| count as i32)
}

/// # Safety
/// Strings must be NUL-terminated UTF-8; returned string must be freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_schema_string(
    schema_id: *const c_char,
    key: *const c_char,
) -> *mut c_char {
    if schema_id.is_null() || key.is_null() {
        return std::ptr::null_mut();
    }
    let (Ok(schema_id), Ok(key)) = (
        unsafe { CStr::from_ptr(schema_id) }.to_str(),
        unsafe { CStr::from_ptr(key) }.to_str(),
    ) else {
        return std::ptr::null_mut();
    };
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let path = std::path::Path::new(&dir).join(format!("{schema_id}.schema.yaml"));
    let Ok(config) = XimeApi::load_schema_config(&path) else {
        return std::ptr::null_mut();
    };
    match config
        .get_string(key)
        .and_then(|text| CString::new(text).ok())
    {
        Some(text) => text.into_raw(),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn xime_sync_user_data() -> bool {
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    if dir.is_empty() {
        return false;
    }
    let path = std::path::Path::new(&dir).join("xime_user_config.txt");
    with_api(|api| api.save_user_config(path).is_ok())
}

/// 返回 userDataDir 下的 schema id，换行分隔（Xime 扩展接口）。
#[unsafe(no_mangle)]
pub extern "C" fn xime_get_available_schemas() -> *mut c_char {
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let mut schemas = Vec::new();
    if !dir.is_empty()
        && let Ok(entries) = std::fs::read_dir(&dir)
    {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if let Some(id) = name.strip_suffix(".schema.yaml") {
                schemas.push(id.to_string());
            }
        }
    }
    schemas.sort();
    match CString::new(schemas.join("\n")) {
        Ok(text) => text.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// # Safety
/// `session` must be valid; `schema_id` must be NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_switch_schema(
    session: *mut XimeSession,
    schema_id: *const c_char,
) -> bool {
    if session.is_null() || schema_id.is_null() {
        return false;
    }
    let Ok(schema_id) = unsafe { CStr::from_ptr(schema_id) }.to_str() else {
        return false;
    };
    let id = unsafe { &*session }.id;
    with_api(|api| api.switch_schema(id, schema_id))
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_delete_candidate(session: *mut XimeSession, index: usize) -> bool {
    if session.is_null() {
        return false;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.delete_candidate(id, index))
}

/// # Safety
/// `session` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_delete_page_candidate(
    session: *mut XimeSession,
    index: usize,
) -> bool {
    if session.is_null() {
        return false;
    }
    let id = unsafe { &*session }.id;
    with_api(|api| api.delete_candidate_on_page(id, index))
}

/// # Safety
/// Strings must be NUL-terminated; returned string must be freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_schema_list(
    schema_id: *const c_char,
    key: *const c_char,
) -> *mut c_char {
    if schema_id.is_null() || key.is_null() {
        return std::ptr::null_mut();
    }
    let (Ok(schema_id), Ok(key)) = (
        unsafe { CStr::from_ptr(schema_id) }.to_str(),
        unsafe { CStr::from_ptr(key) }.to_str(),
    ) else {
        return std::ptr::null_mut();
    };
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let path = std::path::Path::new(&dir).join(format!("{schema_id}.schema.yaml"));
    let Ok(config) = XimeApi::load_schema_config(&path) else {
        return std::ptr::null_mut();
    };
    let values: Vec<String> = config
        .get_list(key)
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_value().and_then(|value| value.as_str()))
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default();
    match CString::new(values.join("\n")) {
        Ok(text) => text.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// # Safety
/// Strings must be NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_sync_user_dict(name: *const c_char, path: *const c_char) -> bool {
    if name.is_null() || path.is_null() {
        return false;
    }
    let (Ok(name), Ok(path)) = (
        unsafe { CStr::from_ptr(name) }.to_str(),
        unsafe { CStr::from_ptr(path) }.to_str(),
    ) else {
        return false;
    };
    with_api(|api| api.sync_user_dict_to_leveldb(name, path))
}

/// # Safety
/// Strings must be NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_load_user_dict(name: *const c_char, path: *const c_char) -> usize {
    if name.is_null() || path.is_null() {
        return 0;
    }
    let (Ok(name), Ok(path)) = (
        unsafe { CStr::from_ptr(name) }.to_str(),
        unsafe { CStr::from_ptr(path) }.to_str(),
    ) else {
        return 0;
    };
    with_api(|api| api.load_user_dict_from_leveldb(name, path))
}

/// # Safety
/// Strings must be NUL-terminated; returned string must be freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_lookup_bulk(
    session: *mut XimeSession,
    input: *const c_char,
) -> *mut c_char {
    if session.is_null() || input.is_null() {
        return std::ptr::null_mut();
    }
    let Ok(input) = unsafe { CStr::from_ptr(input) }.to_str() else {
        return std::ptr::null_mut();
    };
    let id = unsafe { &*session }.id;
    let values = with_api(|api| api.lookup(id, input));
    match CString::new(values.join("\n")) {
        Ok(text) => text.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// # Safety
/// `schema_id` must be NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_deploy_schema(schema_id: *const c_char) -> bool {
    if schema_id.is_null() {
        return false;
    }
    let Ok(schema_id) = unsafe { CStr::from_ptr(schema_id) }.to_str() else {
        return false;
    };
    let dir = user_data_dir()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let path = std::path::Path::new(&dir).join(format!("{schema_id}.schema.yaml"));
    with_api(|api| api.deploy_schema(path, &dir).unwrap_or(false))
}
