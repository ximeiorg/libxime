//! Versioned C API table (`XimeApi`).

use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::sync::{Mutex, OnceLock};

use crate::XimeApi;
use crate::c_api::{XimeSession, api, user_data_dir, with_api};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeTraits {
    pub data_size: c_int,
    pub shared_data_dir: *const c_char,
    pub user_data_dir: *const c_char,
    pub distribution_name: *const c_char,
    pub distribution_code_name: *const c_char,
    pub distribution_version: *const c_char,
    pub app_name: *const c_char,
    pub modules: *const *const c_char,
    pub min_log_level: c_int,
    pub log_dir: *const c_char,
    pub prebuilt_data_dir: *const c_char,
    pub staging_dir: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct XimeComposition {
    pub length: c_int,
    pub cursor_pos: c_int,
    pub sel_start: c_int,
    pub sel_end: c_int,
    pub preedit: *mut c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeCandidate {
    pub text: *mut c_char,
    pub comment: *mut c_char,
    pub reserved: *mut c_void,
}

impl Default for XimeCandidate {
    fn default() -> Self {
        Self {
            text: std::ptr::null_mut(),
            comment: std::ptr::null_mut(),
            reserved: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeMenu {
    pub page_size: c_int,
    pub page_no: c_int,
    pub is_last_page: c_int,
    pub highlighted_candidate_index: c_int,
    pub num_candidates: c_int,
    pub candidates: *mut XimeCandidate,
    pub select_keys: *mut c_char,
}

impl Default for XimeMenu {
    fn default() -> Self {
        Self {
            page_size: 0,
            page_no: 0,
            is_last_page: 0,
            highlighted_candidate_index: -1,
            num_candidates: 0,
            candidates: std::ptr::null_mut(),
            select_keys: std::ptr::null_mut(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeCommit {
    pub data_size: c_int,
    pub text: *mut c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeContext {
    pub data_size: c_int,
    pub composition: XimeComposition,
    pub menu: XimeMenu,
    pub commit_text_preview: *mut c_char,
    pub select_labels: *mut *mut c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeCandidatePreview {
    pub data_size: c_int,
    pub text_before_selection: *mut c_char,
    pub selected_text: *mut c_char,
    pub text_after_selection: *mut c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeStatus {
    pub data_size: c_int,
    pub schema_id: *mut c_char,
    pub schema_name: *mut c_char,
    pub is_disabled: c_int,
    pub is_composing: c_int,
    pub is_ascii_mode: c_int,
    pub is_full_shape: c_int,
    pub is_simplified: c_int,
    pub is_traditional: c_int,
    pub is_ascii_punct: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeCandidateListIterator {
    pub ptr: *mut c_void,
    pub index: c_int,
    pub candidate: XimeCandidate,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeConfig {
    pub ptr: *mut c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeConfigIterator {
    pub list: *mut c_void,
    pub map: *mut c_void,
    pub index: c_int,
    pub key: *const c_char,
    pub path: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeSchemaListItem {
    pub schema_id: *mut c_char,
    pub name: *mut c_char,
    pub reserved: *mut c_void,
}

#[repr(C)]
pub struct XimeSchemaList {
    pub size: usize,
    pub list: *mut XimeSchemaListItem,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct XimeStringSlice {
    pub str_: *const c_char,
    pub length: usize,
}

type NotificationHandler =
    Option<unsafe extern "C" fn(*mut c_void, usize, *const c_char, *const c_char)>;

#[repr(C)]
pub struct XimeApiTable {
    pub data_size: c_int,
    pub setup: Option<unsafe extern "C" fn(*mut XimeTraits)>,
    pub set_notification_handler: Option<unsafe extern "C" fn(NotificationHandler, *mut c_void)>,
    pub initialize: Option<unsafe extern "C" fn(*mut XimeTraits)>,
    pub finalize: Option<unsafe extern "C" fn()>,
    pub start_maintenance: Option<unsafe extern "C" fn(c_int) -> c_int>,
    pub is_maintenance_mode: Option<unsafe extern "C" fn() -> c_int>,
    pub join_maintenance_thread: Option<unsafe extern "C" fn()>,
    pub deployer_initialize: Option<unsafe extern "C" fn(*mut XimeTraits)>,
    pub prebuild: Option<unsafe extern "C" fn() -> c_int>,
    pub deploy: Option<unsafe extern "C" fn() -> c_int>,
    pub deploy_schema: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    pub deploy_config_file: Option<unsafe extern "C" fn(*const c_char, *const c_char) -> c_int>,
    pub sync_user_data: Option<unsafe extern "C" fn() -> c_int>,
    pub create_session: Option<unsafe extern "C" fn() -> usize>,
    pub find_session: Option<unsafe extern "C" fn(usize) -> c_int>,
    pub destroy_session: Option<unsafe extern "C" fn(usize) -> c_int>,
    pub cleanup_stale_sessions: Option<unsafe extern "C" fn()>,
    pub cleanup_all_sessions: Option<unsafe extern "C" fn()>,
    pub process_key: Option<unsafe extern "C" fn(usize, c_int, c_int) -> c_int>,
    pub commit_composition: Option<unsafe extern "C" fn(usize) -> c_int>,
    pub clear_composition: Option<unsafe extern "C" fn(usize)>,
    pub get_commit: Option<unsafe extern "C" fn(usize, *mut XimeCommit) -> c_int>,
    pub free_commit: Option<unsafe extern "C" fn(*mut XimeCommit) -> c_int>,
    pub get_context: Option<unsafe extern "C" fn(usize, *mut XimeContext) -> c_int>,
    pub free_context: Option<unsafe extern "C" fn(*mut XimeContext) -> c_int>,
    pub get_status: Option<unsafe extern "C" fn(usize, *mut XimeStatus) -> c_int>,
    pub free_status: Option<unsafe extern "C" fn(*mut XimeStatus) -> c_int>,
    pub set_option: Option<unsafe extern "C" fn(usize, *const c_char, c_int)>,
    pub get_option: Option<unsafe extern "C" fn(usize, *const c_char) -> c_int>,
    pub set_property: Option<unsafe extern "C" fn(usize, *const c_char, *const c_char)>,
    pub get_property:
        Option<unsafe extern "C" fn(usize, *const c_char, *mut c_char, usize) -> c_int>,
    pub get_schema_list: Option<unsafe extern "C" fn(*mut XimeSchemaList) -> c_int>,
    pub free_schema_list: Option<unsafe extern "C" fn(*mut XimeSchemaList)>,
    pub get_current_schema: Option<unsafe extern "C" fn(usize, *mut c_char, usize) -> c_int>,
    pub select_schema: Option<unsafe extern "C" fn(usize, *const c_char) -> c_int>,
    pub schema_open: Option<unsafe extern "C" fn(*const c_char, *mut XimeConfig) -> c_int>,
    pub config_open: Option<unsafe extern "C" fn(*const c_char, *mut XimeConfig) -> c_int>,
    pub config_close: Option<unsafe extern "C" fn(*mut XimeConfig) -> c_int>,
    pub config_get_bool:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, *mut c_int) -> c_int>,
    pub config_get_int:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, *mut c_int) -> c_int>,
    pub config_get_double:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, *mut c_double) -> c_int>,
    pub config_get_string:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, *mut c_char, usize) -> c_int>,
    pub config_get_cstring:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char) -> *const c_char>,
    pub config_update_signature:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char) -> c_int>,
    pub config_begin_map: Option<
        unsafe extern "C" fn(*mut XimeConfigIterator, *mut XimeConfig, *const c_char) -> c_int,
    >,
    pub config_next: Option<unsafe extern "C" fn(*mut XimeConfigIterator) -> c_int>,
    pub config_end: Option<unsafe extern "C" fn(*mut XimeConfigIterator)>,
    pub simulate_key_sequence: Option<unsafe extern "C" fn(usize, *const c_char) -> c_int>,
    pub register_module: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
    pub find_module: Option<unsafe extern "C" fn(*const c_char) -> *mut c_void>,
    pub run_task: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    pub get_shared_data_dir: Option<unsafe extern "C" fn() -> *const c_char>,
    pub get_user_data_dir: Option<unsafe extern "C" fn() -> *const c_char>,
    pub get_sync_dir: Option<unsafe extern "C" fn() -> *const c_char>,
    pub get_user_id: Option<unsafe extern "C" fn() -> *const c_char>,
    pub get_user_data_sync_dir: Option<unsafe extern "C" fn(*mut c_char, usize)>,
    pub config_init: Option<unsafe extern "C" fn(*mut XimeConfig) -> c_int>,
    pub config_load_string: Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char) -> c_int>,
    pub config_set_bool:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, c_int) -> c_int>,
    pub config_set_int:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, c_int) -> c_int>,
    pub config_set_double:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, c_double) -> c_int>,
    pub config_set_string:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, *const c_char) -> c_int>,
    pub config_get_item:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, *mut XimeConfig) -> c_int>,
    pub config_set_item:
        Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char, *mut XimeConfig) -> c_int>,
    pub config_clear: Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char) -> c_int>,
    pub config_create_list: Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char) -> c_int>,
    pub config_create_map: Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char) -> c_int>,
    pub config_list_size: Option<unsafe extern "C" fn(*mut XimeConfig, *const c_char) -> usize>,
    pub config_begin_list: Option<
        unsafe extern "C" fn(*mut XimeConfigIterator, *mut XimeConfig, *const c_char) -> c_int,
    >,
    pub get_input: Option<unsafe extern "C" fn(usize) -> *const c_char>,
    pub get_caret_pos: Option<unsafe extern "C" fn(usize) -> usize>,
    pub select_candidate: Option<unsafe extern "C" fn(usize, usize) -> c_int>,
    pub get_version: Option<unsafe extern "C" fn() -> *const c_char>,
    pub set_caret_pos: Option<unsafe extern "C" fn(usize, usize)>,
    pub select_candidate_on_current_page: Option<unsafe extern "C" fn(usize, usize) -> c_int>,
    pub candidate_list_begin:
        Option<unsafe extern "C" fn(usize, *mut XimeCandidateListIterator) -> c_int>,
    pub candidate_list_next: Option<unsafe extern "C" fn(*mut XimeCandidateListIterator) -> c_int>,
    pub candidate_list_end: Option<unsafe extern "C" fn(*mut XimeCandidateListIterator)>,
    pub user_config_open: Option<unsafe extern "C" fn(*const c_char, *mut XimeConfig) -> c_int>,
    pub candidate_list_from_index:
        Option<unsafe extern "C" fn(usize, *mut XimeCandidateListIterator, c_int) -> c_int>,
    pub get_prebuilt_data_dir: Option<unsafe extern "C" fn() -> *const c_char>,
    pub get_staging_dir: Option<unsafe extern "C" fn() -> *const c_char>,
    pub commit_proto: Option<unsafe extern "C" fn(usize, *mut c_void)>,
    pub context_proto: Option<unsafe extern "C" fn(usize, *mut c_void)>,
    pub status_proto: Option<unsafe extern "C" fn(usize, *mut c_void)>,
    pub get_state_label: Option<unsafe extern "C" fn(usize, *const c_char, c_int) -> *const c_char>,
    pub delete_candidate: Option<unsafe extern "C" fn(usize, usize) -> c_int>,
    pub delete_candidate_on_current_page: Option<unsafe extern "C" fn(usize, usize) -> c_int>,
    pub get_state_label_abbreviated:
        Option<unsafe extern "C" fn(usize, *const c_char, c_int, c_int) -> XimeStringSlice>,
    pub set_input: Option<unsafe extern "C" fn(usize, *const c_char) -> c_int>,
    pub get_shared_data_dir_s: Option<unsafe extern "C" fn(*mut c_char, usize)>,
    pub get_user_data_dir_s: Option<unsafe extern "C" fn(*mut c_char, usize)>,
    pub get_prebuilt_data_dir_s: Option<unsafe extern "C" fn(*mut c_char, usize)>,
    pub get_staging_dir_s: Option<unsafe extern "C" fn(*mut c_char, usize)>,
    pub get_sync_dir_s: Option<unsafe extern "C" fn(*mut c_char, usize)>,
    pub highlight_candidate: Option<unsafe extern "C" fn(usize, usize) -> c_int>,
    pub highlight_candidate_on_current_page: Option<unsafe extern "C" fn(usize, usize) -> c_int>,
    pub change_page: Option<unsafe extern "C" fn(usize, c_int) -> c_int>,
    pub get_candidate_preview:
        Option<unsafe extern "C" fn(usize, *mut XimeCandidatePreview) -> c_int>,
    pub free_candidate_preview: Option<unsafe extern "C" fn(*mut XimeCandidatePreview) -> c_int>,
}

struct CandidateIterState {
    items: Vec<(String, String)>,
    text: CString,
    comment: CString,
}

struct ConfigState {
    config: config::Config,
    last: CString,
}

pub(crate) fn boxed_config(config: config::Config) -> *mut c_void {
    Box::into_raw(Box::new(ConfigState {
        config,
        last: CString::new("").expect("cstring"),
    })) as *mut c_void
}

pub(crate) fn clone_config(ptr: *mut c_void) -> Option<config::Config> {
    if ptr.is_null() {
        return None;
    }
    Some(unsafe { (*(ptr as *mut ConfigState)).config.clone() })
}

pub(crate) fn drop_config(ptr: *mut c_void) {
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr as *mut ConfigState) });
    }
}

struct ConfigIterState {
    keys: Vec<String>,
    key: CString,
    path: CString,
}

#[derive(Default)]
struct RuntimeState {
    notification: Option<(NotificationHandler, usize)>,
    input_cache: HashMap<usize, CString>,
    last_commit: HashMap<usize, String>,
    label: CString,
    dir: CString,
}

#[repr(C)]
struct RimeModuleHeader {
    data_size: c_int,
    module_name: *const c_char,
    initialize: Option<unsafe extern "C" fn()>,
    finalize: Option<unsafe extern "C" fn()>,
    get_api: Option<unsafe extern "C" fn() -> *mut c_void>,
}

fn module_registry() -> &'static Mutex<HashMap<String, usize>> {
    static MODULES: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    MODULES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn runtime() -> &'static Mutex<RuntimeState> {
    static STATE: OnceLock<Mutex<RuntimeState>> = OnceLock::new();
    STATE.get_or_init(|| {
        Mutex::new(RuntimeState {
            dir: CString::new("").expect("cstring"),
            ..RuntimeState::default()
        })
    })
}

fn dir_string() -> String {
    user_data_dir().lock().expect("dir").clone()
}

unsafe fn text<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

fn to_c(text: &str) -> *mut c_char {
    CString::new(text)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

unsafe fn free_c(ptr: *mut c_char) {
    if !ptr.is_null() {
        drop(unsafe { CString::from_raw(ptr) });
    }
}

unsafe fn write_buffer(buffer: *mut c_char, size: usize, value: &str) {
    if buffer.is_null() || size == 0 {
        return;
    }
    let bytes = value.as_bytes();
    let count = bytes.len().min(size - 1);
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer.cast::<u8>(), count);
        *buffer.add(count) = 0;
    }
}

unsafe fn api_id(session_id: usize) -> Option<u64> {
    if session_id == 0 {
        return None;
    }
    let session = unsafe { &*(session_id as *mut XimeSession) };
    Some(session.id)
}

unsafe fn session_context(session_id: usize) -> Option<crate::XimeContext> {
    let id = unsafe { api_id(session_id) }?;
    with_api(|api| api.get_context(id))
}

unsafe fn set_cached_input(session_id: usize) {
    let Some(context) = (unsafe { session_context(session_id) }) else {
        return;
    };
    if let Ok(text) = CString::new(context.composition) {
        runtime()
            .lock()
            .expect("runtime")
            .input_cache
            .insert(session_id, text);
    }
}

unsafe extern "C" fn setup(traits: *mut XimeTraits) {
    unsafe { initialize(traits) };
}

unsafe extern "C" fn initialize(traits: *mut XimeTraits) {
    if traits.is_null() {
        return;
    }
    let traits = unsafe { &*traits };
    let user = unsafe { text(traits.user_data_dir) }.unwrap_or("");
    if user.is_empty() {
        return;
    }
    with_api(|api| {
        api.set_data_dir(user);
        // C++ `rime_start`：traits.distribution_* → `Deployer` 字段，
        // lua `rime_api.get_distribution_*` 经此读取。
        let dist_name = unsafe { text(traits.distribution_name) }.unwrap_or("");
        let dist_code = unsafe { text(traits.distribution_code_name) }.unwrap_or("");
        let dist_ver = unsafe { text(traits.distribution_version) }.unwrap_or("");
        api.set_distribution_identity(crate::DistributionIdentity {
            distribution_name: dist_name.to_string(),
            distribution_code_name: dist_code.to_string(),
            distribution_version: dist_ver.to_string(),
            user_id: String::new(),
        });
        let config_path = std::path::Path::new(user).join("xime_user_config.txt");
        if config_path.is_file() {
            let _ = api.load_user_config(config_path);
        }
    });
    *user_data_dir().lock().expect("dir") = user.to_string();
    if let Ok(dir) = CString::new(user) {
        runtime().lock().expect("runtime").dir = dir;
    }
}

unsafe extern "C" fn finalize() {}

unsafe extern "C" fn start_maintenance(_full_check: c_int) -> c_int {
    unsafe { deploy() }
}

unsafe extern "C" fn is_maintenance_mode() -> c_int {
    0
}

unsafe extern "C" fn join_maintenance_thread() {}

unsafe extern "C" fn deployer_initialize(traits: *mut XimeTraits) {
    unsafe { initialize(traits) };
}

unsafe extern "C" fn prebuild() -> c_int {
    unsafe { deploy() }
}

unsafe fn notify(session_id: usize, message_type: &str, message_value: &str) {
    let target = {
        let state = runtime().lock().expect("runtime");
        state.notification
    };
    let Some((Some(handler), context)) = target else {
        return;
    };
    let Ok(message_type) = CString::new(message_type) else {
        return;
    };
    let Ok(message_value) = CString::new(message_value) else {
        return;
    };
    unsafe {
        handler(
            context as *mut c_void,
            session_id,
            message_type.as_ptr(),
            message_value.as_ptr(),
        );
    }
}

unsafe extern "C" fn deploy() -> c_int {
    unsafe { notify(0, "deploy", "start") };
    let dir = dir_string();
    let ok = with_api(|api| api.deploy(&dir).is_ok());
    unsafe { notify(0, "deploy", if ok { "success" } else { "failure" }) };
    ok as c_int
}

unsafe extern "C" fn deploy_schema(schema_file: *const c_char) -> c_int {
    let Some(name) = (unsafe { text(schema_file) }) else {
        return 0;
    };
    let dir = dir_string();
    let path = std::path::Path::new(&dir).join(format!("{name}.schema.yaml"));
    with_api(|api| api.deploy_schema(path, &dir).unwrap_or(false)) as c_int
}

unsafe extern "C" fn deploy_config_file(
    file_name: *const c_char,
    _version_key: *const c_char,
) -> c_int {
    let Some(name) = (unsafe { text(file_name) }) else {
        return 0;
    };
    let dir = dir_string();
    let path = std::path::Path::new(&dir).join(name);
    with_api(|api| api.validate_config_file(&path)) as c_int
}

unsafe extern "C" fn sync_user_data() -> c_int {
    let dir = dir_string();
    let path = std::path::Path::new(&dir).join("xime_user_config.txt");
    with_api(|api| api.save_user_config(&path).is_ok()) as c_int
}

unsafe extern "C" fn create_session() -> usize {
    crate::c_api::xime_create_session() as usize
}

unsafe extern "C" fn find_session(session_id: usize) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    with_api(|api| api.get_status(id).is_some()) as c_int
}

unsafe extern "C" fn destroy_session(session_id: usize) -> c_int {
    (unsafe { crate::c_api::xime_destroy_session(session_id as *mut XimeSession) }) as c_int
}

unsafe extern "C" fn cleanup_all_sessions() {}

unsafe extern "C" fn cleanup_stale_sessions() {}

unsafe extern "C" fn process_key(session_id: usize, keycode: c_int, mask: c_int) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let handled = with_api(|api| api.process_key(id, keycode as u32, mask));
    unsafe { set_cached_input(session_id) };
    handled as c_int
}

unsafe extern "C" fn commit_composition(session_id: usize) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let committed = with_api(|api| api.commit(id));
    unsafe { set_cached_input(session_id) };
    if let Some(text) = committed {
        runtime()
            .lock()
            .expect("runtime")
            .last_commit
            .insert(session_id, text);
        1
    } else {
        0
    }
}

unsafe extern "C" fn clear_composition(session_id: usize) {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return;
    };
    with_api(|api| api.clear_composition(id));
    unsafe { set_cached_input(session_id) };
}

unsafe extern "C" fn get_commit(session_id: usize, commit: *mut XimeCommit) -> c_int {
    if commit.is_null() {
        return 0;
    }
    let Some(text) = runtime()
        .lock()
        .expect("runtime")
        .last_commit
        .remove(&session_id)
    else {
        return 0;
    };
    unsafe {
        (*commit).text = to_c(&text);
    }
    1
}

unsafe extern "C" fn free_commit(commit: *mut XimeCommit) -> c_int {
    if commit.is_null() {
        return 0;
    }
    unsafe {
        free_c((*commit).text);
        (*commit).text = std::ptr::null_mut();
    }
    1
}

unsafe extern "C" fn get_context(session_id: usize, out: *mut XimeContext) -> c_int {
    if out.is_null() {
        return 0;
    }
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let Some(context) = with_api(|api| api.get_context(id)) else {
        return 0;
    };
    let page_size = with_api(|api| api.page_size(id)).unwrap_or(0);
    let page_no = with_api(|api| api.page_no(id)).unwrap_or(0);
    let has_next = with_api(|api| api.has_next_page(id));
    let pairs = with_api(|api| api.page_candidate_pairs(id));
    let candidates: Vec<XimeCandidate> = pairs
        .iter()
        .map(|(text, comment)| XimeCandidate {
            text: to_c(text),
            comment: to_c(comment),
            reserved: std::ptr::null_mut(),
        })
        .collect();
    let num = candidates.len();
    let candidate_ptr = if candidates.is_empty() {
        std::ptr::null_mut()
    } else {
        Box::into_raw(candidates.into_boxed_slice()).cast::<XimeCandidate>()
    };
    let length = context.composition.chars().count() as c_int;
    unsafe {
        (*out).data_size =
            std::mem::size_of::<XimeContext>() as c_int - std::mem::size_of::<c_int>() as c_int;
        (*out).composition = XimeComposition {
            length,
            cursor_pos: context.caret_pos as c_int,
            sel_start: 0,
            sel_end: 0,
            preedit: to_c(&context.composition),
        };
        (*out).menu = XimeMenu {
            page_size: page_size as c_int,
            page_no: page_no as c_int,
            is_last_page: (!has_next) as c_int,
            highlighted_candidate_index: if num > 0 {
                (context.highlighted_candidate.min(num - 1)) as c_int
            } else {
                -1
            },
            num_candidates: num as c_int,
            candidates: candidate_ptr,
            select_keys: std::ptr::null_mut(),
        };
        (*out).commit_text_preview = to_c(&context.committed_text);
        (*out).select_labels = std::ptr::null_mut();
    }
    1
}

unsafe extern "C" fn free_context(context: *mut XimeContext) -> c_int {
    if context.is_null() {
        return 0;
    }
    unsafe {
        free_c((*context).composition.preedit);
        free_c((*context).commit_text_preview);
        let num = (*context).menu.num_candidates.max(0) as usize;
        if !(*context).menu.candidates.is_null() {
            let slice = std::slice::from_raw_parts_mut((*context).menu.candidates, num);
            for candidate in slice.iter_mut() {
                free_c(candidate.text);
                free_c(candidate.comment);
            }
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                (*context).menu.candidates,
                num,
            )));
        }
        (*context).menu.candidates = std::ptr::null_mut();
        (*context).menu.num_candidates = 0;
    }
    1
}

unsafe extern "C" fn get_status(session_id: usize, out: *mut XimeStatus) -> c_int {
    if out.is_null() {
        return 0;
    }
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let Some(status) = with_api(|api| api.get_status(id)) else {
        return 0;
    };
    let ascii = with_api(|api| api.get_option("ascii_mode"));
    let full_shape = with_api(|api| api.get_option("full_shape"));
    let simplified = with_api(|api| api.get_option("simplification"));
    let traditional = with_api(|api| api.get_option("traditional"));
    let ascii_punct = with_api(|api| api.get_option("ascii_punct"));
    unsafe {
        (*out).data_size =
            std::mem::size_of::<XimeStatus>() as c_int - std::mem::size_of::<c_int>() as c_int;
        (*out).schema_id = to_c(&status.schema_id);
        (*out).schema_name = to_c(&status.schema_name);
        (*out).is_disabled = 0;
        (*out).is_composing = status.is_composing as c_int;
        (*out).is_ascii_mode = ascii as c_int;
        (*out).is_full_shape = full_shape as c_int;
        (*out).is_simplified = simplified as c_int;
        (*out).is_traditional = traditional as c_int;
        (*out).is_ascii_punct = ascii_punct as c_int;
    }
    1
}

unsafe extern "C" fn free_status(status: *mut XimeStatus) -> c_int {
    if status.is_null() {
        return 0;
    }
    unsafe {
        free_c((*status).schema_id);
        free_c((*status).schema_name);
        (*status).schema_id = std::ptr::null_mut();
        (*status).schema_name = std::ptr::null_mut();
    }
    1
}

unsafe extern "C" fn set_option(_session_id: usize, option: *const c_char, value: c_int) {
    if let Some(name) = unsafe { text(option) } {
        with_api(|api| api.set_option(name, value != 0));
    }
}

unsafe extern "C" fn get_option(_session_id: usize, option: *const c_char) -> c_int {
    let Some(name) = (unsafe { text(option) }) else {
        return 0;
    };
    with_api(|api| api.get_option(name)) as c_int
}

unsafe extern "C" fn set_property(session_id: usize, prop: *const c_char, value: *const c_char) {
    if let (Some(prop), Some(value)) = (unsafe { text(prop) }, unsafe { text(value) }) {
        // 写会话 Context 并发 property 通知。
        with_api(|api| api.set_property(session_id as u64, prop, value));
    }
}

unsafe extern "C" fn get_property(
    session_id: usize,
    prop: *const c_char,
    value: *mut c_char,
    buffer_size: usize,
) -> c_int {
    let Some(prop) = (unsafe { text(prop) }) else {
        return 0;
    };
    let found = with_api(|api| api.get_property(session_id as u64, prop));
    let Some(found) = found else {
        return 0;
    };
    unsafe { write_buffer(value, buffer_size, &found) };
    1
}

unsafe extern "C" fn get_schema_list(list: *mut XimeSchemaList) -> c_int {
    if list.is_null() {
        return 0;
    }
    let dir = dir_string();
    let mut items = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some(id) = name.strip_suffix(".schema.yaml") else {
                continue;
            };
            let display = crate::XimeApi::load_schema_config(&path)
                .ok()
                .and_then(|config| config.get_string("schema/name"))
                .unwrap_or_else(|| id.to_string());
            items.push(XimeSchemaListItem {
                schema_id: to_c(id),
                name: to_c(&display),
                reserved: std::ptr::null_mut(),
            });
        }
    }
    items.sort_by(|a, b| {
        let left = unsafe { text(a.schema_id) }.unwrap_or("");
        let right = unsafe { text(b.schema_id) }.unwrap_or("");
        left.cmp(right)
    });
    let size = items.len();
    let ptr = if items.is_empty() {
        std::ptr::null_mut()
    } else {
        Box::into_raw(items.into_boxed_slice()).cast::<XimeSchemaListItem>()
    };
    unsafe {
        (*list).size = size;
        (*list).list = ptr;
    }
    1
}

unsafe extern "C" fn free_schema_list(list: *mut XimeSchemaList) {
    if list.is_null() {
        return;
    }
    unsafe {
        let size = (*list).size;
        if !(*list).list.is_null() {
            let slice = std::slice::from_raw_parts_mut((*list).list, size);
            for item in slice.iter_mut() {
                free_c(item.schema_id);
                free_c(item.name);
            }
            drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(
                (*list).list,
                size,
            )));
        }
        (*list).size = 0;
        (*list).list = std::ptr::null_mut();
    }
}

unsafe extern "C" fn get_current_schema(
    session_id: usize,
    schema_id: *mut c_char,
    buffer_size: usize,
) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let Some(status) = with_api(|api| api.get_status(id)) else {
        return 0;
    };
    unsafe { write_buffer(schema_id, buffer_size, &status.schema_id) };
    1
}

unsafe extern "C" fn select_schema(session_id: usize, schema_id: *const c_char) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let Some(name) = (unsafe { text(schema_id) }) else {
        return 0;
    };
    let ok = with_api(|api| api.switch_schema(id, name));
    if ok {
        let display = with_api(|api| api.get_status(id))
            .map(|status| format!("{}/{}", status.schema_id, status.schema_name))
            .unwrap_or_else(|| name.to_string());
        unsafe { notify(session_id, "schema", &display) };
    }
    ok as c_int
}

fn config_from_path(path: &std::path::Path) -> Option<config::Config> {
    config::Config::load_from_file(path).ok()
}

unsafe fn open_config(config: *mut XimeConfig, value: Option<config::Config>) -> c_int {
    if config.is_null() {
        return 0;
    }
    let Some(value) = value else {
        return 0;
    };
    let state = Box::new(ConfigState {
        config: value,
        last: CString::new("").expect("cstring"),
    });
    unsafe {
        (*config).ptr = Box::into_raw(state).cast();
    }
    1
}

unsafe extern "C" fn schema_open(schema_id: *const c_char, config: *mut XimeConfig) -> c_int {
    let Some(id) = (unsafe { text(schema_id) }) else {
        return 0;
    };
    let path = std::path::Path::new(&dir_string()).join(format!("{id}.schema.yaml"));
    let value = crate::XimeApi::load_schema_config(&path).ok();
    unsafe { open_config(config, value) }
}

unsafe extern "C" fn config_open(config_id: *const c_char, config: *mut XimeConfig) -> c_int {
    let Some(id) = (unsafe { text(config_id) }) else {
        return 0;
    };
    let path = std::path::Path::new(&dir_string()).join(format!("{id}.yaml"));
    let value = config_from_path(&path);
    unsafe { open_config(config, value) }
}

unsafe extern "C" fn user_config_open(config_id: *const c_char, config: *mut XimeConfig) -> c_int {
    unsafe { config_open(config_id, config) }
}

fn config_state<'a>(config: *mut XimeConfig) -> Option<&'a mut ConfigState> {
    if config.is_null() {
        return None;
    }
    let ptr = unsafe { (*config).ptr };
    if ptr.is_null() {
        return None;
    }
    Some(unsafe { &mut *ptr.cast::<ConfigState>() })
}

unsafe extern "C" fn config_close(config: *mut XimeConfig) -> c_int {
    if config.is_null() {
        return 0;
    }
    let ptr = unsafe { (*config).ptr };
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr.cast::<ConfigState>()) });
        unsafe { (*config).ptr = std::ptr::null_mut() };
    }
    1
}

unsafe extern "C" fn config_get_bool(
    config: *mut XimeConfig,
    key: *const c_char,
    value: *mut c_int,
) -> c_int {
    let (Some(state), Some(key), false) =
        (config_state(config), unsafe { text(key) }, value.is_null())
    else {
        return 0;
    };
    let Some(found) = state.config.get_bool(key) else {
        return 0;
    };
    unsafe { *value = found as c_int };
    1
}

unsafe extern "C" fn config_get_int(
    config: *mut XimeConfig,
    key: *const c_char,
    value: *mut c_int,
) -> c_int {
    let (Some(state), Some(key), false) =
        (config_state(config), unsafe { text(key) }, value.is_null())
    else {
        return 0;
    };
    let Some(found) = state.config.get_int(key) else {
        return 0;
    };
    unsafe { *value = found as c_int };
    1
}

unsafe extern "C" fn config_get_double(
    config: *mut XimeConfig,
    key: *const c_char,
    value: *mut c_double,
) -> c_int {
    let (Some(state), Some(key), false) =
        (config_state(config), unsafe { text(key) }, value.is_null())
    else {
        return 0;
    };
    let Some(found) = state.config.get_double(key) else {
        return 0;
    };
    unsafe { *value = found };
    1
}

unsafe extern "C" fn config_get_string(
    config: *mut XimeConfig,
    key: *const c_char,
    value: *mut c_char,
    buffer_size: usize,
) -> c_int {
    let Some(state) = config_state(config) else {
        return 0;
    };
    let Some(key) = (unsafe { text(key) }) else {
        return 0;
    };
    let Some(found) = state.config.get_string(key) else {
        return 0;
    };
    unsafe { write_buffer(value, buffer_size, &found) };
    1
}

unsafe extern "C" fn config_get_cstring(
    config: *mut XimeConfig,
    key: *const c_char,
) -> *const c_char {
    let Some(state) = config_state(config) else {
        return std::ptr::null();
    };
    let Some(key) = (unsafe { text(key) }) else {
        return std::ptr::null();
    };
    let Some(found) = state.config.get_string(key) else {
        return std::ptr::null();
    };
    match CString::new(found) {
        Ok(text) => {
            state.last = text;
            state.last.as_ptr()
        }
        Err(_) => std::ptr::null(),
    }
}

unsafe extern "C" fn config_update_signature(
    config: *mut XimeConfig,
    signer: *const c_char,
) -> c_int {
    let Some(signer) = (unsafe { text(signer) }) else {
        return 0;
    };
    let Some(state) = config_state(config) else {
        return 0;
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs());
    state
        .config
        .set_string(&format!("{signer}/generator"), "xime");
    state
        .config
        .set_string(&format!("{signer}/modified_time"), &now.to_string());
    state
        .config
        .set_string(&format!("{signer}/distribution_code_name"), "xime");
    state.config.set_string(
        &format!("{signer}/distribution_version"),
        env!("CARGO_PKG_VERSION"),
    );
    state
        .config
        .set_string(&format!("{signer}/xime_version"), env!("CARGO_PKG_VERSION"));
    1
}

unsafe extern "C" fn simulate_key_sequence(session_id: usize, sequence: *const c_char) -> c_int {
    let Some(sequence) = (unsafe { text(sequence) }) else {
        return 0;
    };
    for ch in sequence.chars() {
        let handled = unsafe { process_key(session_id, ch as c_int, 0) };
        if handled == 0 {
            return 0;
        }
    }
    1
}

unsafe extern "C" fn get_shared_data_dir() -> *const c_char {
    let mut state = runtime().lock().expect("runtime");
    if state.dir.as_bytes().is_empty() {
        state.dir = CString::new(dir_string()).unwrap_or_default();
    }
    state.dir.as_ptr()
}

unsafe extern "C" fn get_user_data_dir() -> *const c_char {
    unsafe { get_shared_data_dir() }
}

unsafe extern "C" fn get_sync_dir() -> *const c_char {
    unsafe { get_shared_data_dir() }
}

unsafe extern "C" fn get_user_id() -> *const c_char {
    static USER: OnceLock<CString> = OnceLock::new();
    USER.get_or_init(|| CString::new("xime").expect("user"))
        .as_ptr()
}

unsafe extern "C" fn get_user_data_sync_dir(dir: *mut c_char, size: usize) {
    unsafe { write_buffer(dir, size, &dir_string()) };
}

unsafe extern "C" fn config_init(config: *mut XimeConfig) -> c_int {
    unsafe { open_config(config, Some(config::Config::new())) }
}

unsafe extern "C" fn config_load_string(config: *mut XimeConfig, yaml: *const c_char) -> c_int {
    let Some(yaml) = (unsafe { text(yaml) }) else {
        return 0;
    };
    let value = config::Config::from_yaml_str(yaml).ok();
    unsafe { open_config(config, value) }
}

unsafe extern "C" fn config_set_bool(
    config: *mut XimeConfig,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    state.config.set_bool(key, value != 0) as c_int
}

unsafe extern "C" fn config_set_int(
    config: *mut XimeConfig,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    state.config.set_int(key, value as i64) as c_int
}

unsafe extern "C" fn config_set_double(
    config: *mut XimeConfig,
    key: *const c_char,
    value: c_double,
) -> c_int {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    state.config.set_item(
        key,
        config::ConfigItem::Value(config::ConfigValue::Double(value)),
    ) as c_int
}

unsafe extern "C" fn config_set_string(
    config: *mut XimeConfig,
    key: *const c_char,
    value: *const c_char,
) -> c_int {
    let (Some(state), Some(key), Some(value)) =
        (config_state(config), unsafe { text(key) }, unsafe {
            text(value)
        })
    else {
        return 0;
    };
    state.config.set_string(key, value) as c_int
}

unsafe extern "C" fn config_clear(config: *mut XimeConfig, key: *const c_char) -> c_int {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    state.config.set_item(key, config::ConfigItem::Null) as c_int
}

unsafe extern "C" fn config_create_list(config: *mut XimeConfig, key: *const c_char) -> c_int {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    state
        .config
        .set_item(key, config::ConfigItem::List(config::ConfigList::new())) as c_int
}

unsafe extern "C" fn config_create_map(config: *mut XimeConfig, key: *const c_char) -> c_int {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    state
        .config
        .set_item(key, config::ConfigItem::Map(Default::default())) as c_int
}

unsafe extern "C" fn config_list_size(config: *mut XimeConfig, key: *const c_char) -> usize {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    state.config.get_list_size(key)
}

unsafe extern "C" fn get_input(session_id: usize) -> *const c_char {
    let mut state = runtime().lock().expect("runtime");
    if !state.input_cache.contains_key(&session_id) {
        drop(state);
        unsafe { set_cached_input(session_id) };
        state = runtime().lock().expect("runtime");
    }
    state
        .input_cache
        .get(&session_id)
        .map_or(std::ptr::null(), |text| text.as_ptr())
}

unsafe extern "C" fn get_caret_pos(session_id: usize) -> usize {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    with_api(|api| api.caret_pos(id)).unwrap_or(0)
}

unsafe extern "C" fn select_candidate(session_id: usize, index: usize) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    with_api(|api| api.select_candidate(id, index)) as c_int
}

unsafe extern "C" fn get_version() -> *const c_char {
    crate::c_api::xime_get_version()
}

unsafe extern "C" fn set_caret_pos(session_id: usize, caret_pos: usize) {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return;
    };
    with_api(|api| api.set_caret_pos(id, caret_pos));
}

unsafe extern "C" fn select_candidate_on_current_page(session_id: usize, index: usize) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    with_api(|api| api.select_candidate_on_page(id, index)) as c_int
}

unsafe extern "C" fn candidate_list_begin(
    session_id: usize,
    iterator: *mut XimeCandidateListIterator,
) -> c_int {
    if iterator.is_null() {
        return 0;
    }
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let items = with_api(|api| api.page_candidate_pairs(id));
    let state = Box::new(CandidateIterState {
        items,
        text: CString::new("").expect("cstring"),
        comment: CString::new("").expect("cstring"),
    });
    unsafe {
        (*iterator).ptr = Box::into_raw(state).cast();
        (*iterator).index = -1;
        (*iterator).candidate = XimeCandidate::default();
    }
    1
}

unsafe extern "C" fn candidate_list_next(iterator: *mut XimeCandidateListIterator) -> c_int {
    if iterator.is_null() {
        return 0;
    }
    let ptr = unsafe { (*iterator).ptr };
    if ptr.is_null() {
        return 0;
    }
    let state = unsafe { &mut *ptr.cast::<CandidateIterState>() };
    let next = state.items.get((unsafe { (*iterator).index } + 1) as usize);
    let Some((text, comment)) = next else {
        return 0;
    };
    state.text = CString::new(text.as_str()).unwrap_or_default();
    state.comment = CString::new(comment.as_str()).unwrap_or_default();
    unsafe {
        (*iterator).index += 1;
        (*iterator).candidate = XimeCandidate {
            text: state.text.as_ptr().cast_mut(),
            comment: state.comment.as_ptr().cast_mut(),
            reserved: std::ptr::null_mut(),
        };
    }
    1
}

unsafe extern "C" fn candidate_list_end(iterator: *mut XimeCandidateListIterator) {
    if iterator.is_null() {
        return;
    }
    let ptr = unsafe { (*iterator).ptr };
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr.cast::<CandidateIterState>()) });
        unsafe { (*iterator).ptr = std::ptr::null_mut() };
    }
}

unsafe extern "C" fn candidate_list_from_index(
    session_id: usize,
    iterator: *mut XimeCandidateListIterator,
    index: c_int,
) -> c_int {
    if unsafe { candidate_list_begin(session_id, iterator) } == 0 {
        return 0;
    }
    for _ in 0..index {
        if unsafe { candidate_list_next(iterator) } == 0 {
            return 0;
        }
    }
    1
}

unsafe extern "C" fn get_prebuilt_data_dir() -> *const c_char {
    unsafe { get_shared_data_dir() }
}

unsafe extern "C" fn get_staging_dir() -> *const c_char {
    unsafe { get_shared_data_dir() }
}

unsafe extern "C" fn get_state_label(
    session_id: usize,
    option_name: *const c_char,
    state: c_int,
) -> *const c_char {
    let Some(name) = (unsafe { text(option_name) }) else {
        return std::ptr::null();
    };
    let label = (unsafe { api_id(session_id) })
        .and_then(|id| with_api(|api| api.state_label(id, name, state)))
        .unwrap_or_else(|| name.to_string());
    let mut runtime = runtime().lock().expect("runtime");
    runtime.label = CString::new(label).unwrap_or_default();
    runtime.label.as_ptr()
}

unsafe extern "C" fn delete_candidate(session_id: usize, index: usize) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    with_api(|api| api.delete_candidate(id, index)) as c_int
}

unsafe extern "C" fn delete_candidate_on_current_page(session_id: usize, index: usize) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    with_api(|api| api.delete_candidate_on_page(id, index)) as c_int
}

unsafe extern "C" fn get_state_label_abbreviated(
    session_id: usize,
    option_name: *const c_char,
    state_flag: c_int,
    _abbreviated: c_int,
) -> XimeStringSlice {
    let ptr = unsafe { get_state_label(session_id, option_name, state_flag) };
    XimeStringSlice {
        length: if ptr.is_null() {
            0
        } else {
            unsafe { CStr::from_ptr(ptr) }.to_bytes().len()
        },
        str_: ptr,
    }
}

unsafe extern "C" fn set_input(session_id: usize, input: *const c_char) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let Some(input) = (unsafe { text(input) }) else {
        return 0;
    };
    let ok = with_api(|api| api.set_input(id, input));
    unsafe { set_cached_input(session_id) };
    ok as c_int
}

unsafe extern "C" fn dir_to_buffer(dir: *mut c_char, size: usize) {
    unsafe { write_buffer(dir, size, &dir_string()) };
}

unsafe extern "C" fn get_staging_dir_s(dir: *mut c_char, size: usize) {
    unsafe { dir_to_buffer(dir, size) };
}

unsafe extern "C" fn highlight_candidate(session_id: usize, index: usize) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    with_api(|api| api.highlight_candidate(id, index)) as c_int
}

unsafe extern "C" fn highlight_candidate_on_current_page(session_id: usize, index: usize) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    let page = with_api(|api| api.page_no(id)).unwrap_or(0);
    let size = with_api(|api| api.page_size(id)).unwrap_or(5);
    with_api(|api| api.highlight_candidate(id, page.saturating_mul(size).saturating_add(index)))
        as c_int
}

unsafe extern "C" fn change_page(session_id: usize, backward: c_int) -> c_int {
    let Some(id) = (unsafe { api_id(session_id) }) else {
        return 0;
    };
    with_api(|api| {
        if backward != 0 {
            api.page_up(id)
        } else {
            api.page_down(id)
        }
    }) as c_int
}

unsafe extern "C" fn get_candidate_preview(
    session_id: usize,
    preview: *mut XimeCandidatePreview,
) -> c_int {
    if preview.is_null() {
        return 0;
    }
    let Some(context) = (unsafe { session_context(session_id) }) else {
        return 0;
    };
    unsafe {
        (*preview).data_size = std::mem::size_of::<XimeCandidatePreview>() as c_int
            - std::mem::size_of::<c_int>() as c_int;
        (*preview).text_before_selection = to_c(&context.composition);
        (*preview).selected_text = to_c(context.candidates.first().map_or("", String::as_str));
        (*preview).text_after_selection = to_c("");
    }
    1
}

unsafe extern "C" fn free_candidate_preview(preview: *mut XimeCandidatePreview) -> c_int {
    if preview.is_null() {
        return 0;
    }
    unsafe {
        free_c((*preview).text_before_selection);
        free_c((*preview).selected_text);
        free_c((*preview).text_after_selection);
        (*preview).text_before_selection = std::ptr::null_mut();
        (*preview).selected_text = std::ptr::null_mut();
        (*preview).text_after_selection = std::ptr::null_mut();
    }
    1
}

unsafe extern "C" fn set_notification_handler(
    handler: NotificationHandler,
    context_object: *mut c_void,
) {
    runtime().lock().expect("runtime").notification = Some((handler, context_object as usize));
}

unsafe extern "C" fn register_module(module: *mut c_void) -> c_int {
    if module.is_null() {
        return 0;
    }
    let header = unsafe { &*(module as *const RimeModuleHeader) };
    if header.module_name.is_null() {
        return 0;
    }
    let Ok(name) = (unsafe { CStr::from_ptr(header.module_name) }).to_str() else {
        return 0;
    };
    module_registry()
        .lock()
        .expect("module registry")
        .insert(name.to_string(), module as usize);
    1
}

unsafe extern "C" fn find_module(name: *const c_char) -> *mut c_void {
    let Some(name) = (unsafe { text(name) }) else {
        return std::ptr::null_mut();
    };
    module_registry()
        .lock()
        .expect("module registry")
        .get(name)
        .map_or(std::ptr::null_mut(), |pointer| *pointer as *mut c_void)
}

unsafe extern "C" fn run_task(name: *const c_char) -> c_int {
    let Some(name) = (unsafe { text(name) }) else {
        return 0;
    };
    with_api(|api| api.run_task(name)) as c_int
}

fn begin_config_iter(iterator: *mut XimeConfigIterator, keys: Vec<String>) -> c_int {
    if iterator.is_null() {
        return 0;
    }
    let state = Box::new(ConfigIterState {
        keys,
        key: CString::new("").expect("cstring"),
        path: CString::new("").expect("cstring"),
    });
    unsafe {
        (*iterator).list = Box::into_raw(state).cast();
        (*iterator).index = -1;
        (*iterator).key = std::ptr::null();
        (*iterator).path = std::ptr::null();
    }
    1
}

unsafe extern "C" fn config_begin_map(
    iterator: *mut XimeConfigIterator,
    config: *mut XimeConfig,
    key: *const c_char,
) -> c_int {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    let Some(map) = state.config.get_map(key) else {
        return 0;
    };
    let keys = map.iter().map(|(name, _)| name.clone()).collect();
    begin_config_iter(iterator, keys)
}

unsafe extern "C" fn config_begin_list(
    iterator: *mut XimeConfigIterator,
    config: *mut XimeConfig,
    key: *const c_char,
) -> c_int {
    let (Some(state), Some(key)) = (config_state(config), unsafe { text(key) }) else {
        return 0;
    };
    let Some(list) = state.config.get_list(key) else {
        return 0;
    };
    let keys = (0..list.size()).map(|index| index.to_string()).collect();
    begin_config_iter(iterator, keys)
}

unsafe extern "C" fn config_next(iterator: *mut XimeConfigIterator) -> c_int {
    if iterator.is_null() {
        return 0;
    }
    let ptr = unsafe { (*iterator).list };
    if ptr.is_null() {
        return 0;
    }
    let state = unsafe { &mut *ptr.cast::<ConfigIterState>() };
    let next = (unsafe { (*iterator).index } + 1) as usize;
    let Some(key) = state.keys.get(next) else {
        return 0;
    };
    state.key = CString::new(key.as_str()).unwrap_or_default();
    state.path = state.key.clone();
    unsafe {
        (*iterator).index = next as c_int;
        (*iterator).key = state.key.as_ptr();
        (*iterator).path = state.path.as_ptr();
    }
    1
}

unsafe extern "C" fn config_end(iterator: *mut XimeConfigIterator) {
    if iterator.is_null() {
        return;
    }
    let ptr = unsafe { (*iterator).list };
    if !ptr.is_null() {
        drop(unsafe { Box::from_raw(ptr.cast::<ConfigIterState>()) });
        unsafe { (*iterator).list = std::ptr::null_mut() };
    }
}

unsafe extern "C" fn config_get_item(
    config: *mut XimeConfig,
    key: *const c_char,
    value: *mut XimeConfig,
) -> c_int {
    let (Some(state), Some(key), false) =
        (config_state(config), unsafe { text(key) }, value.is_null())
    else {
        return 0;
    };
    let Some(item) = state.config.get_item(key).cloned() else {
        return 0;
    };
    let mut child = config::Config::new();
    child.set_item("", item);
    unsafe { open_config(value, Some(child)) }
}

unsafe extern "C" fn config_set_item(
    config: *mut XimeConfig,
    key: *const c_char,
    value: *mut XimeConfig,
) -> c_int {
    let (Some(state), Some(key), Some(child)) = (
        config_state(config),
        unsafe { text(key) },
        config_state(value),
    ) else {
        return 0;
    };
    let item = child.config.root().clone();
    state.config.set_item(key, item) as c_int
}

static API_TABLE: OnceLock<XimeApiTable> = OnceLock::new();

/// # Safety
/// Returns a process-global, immutable function table.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn xime_get_api() -> *mut XimeApiTable {
    API_TABLE.get_or_init(|| {
        let mut table: XimeApiTable = unsafe { std::mem::zeroed() };
        table.data_size =
            std::mem::size_of::<XimeApiTable>() as c_int - std::mem::size_of::<c_int>() as c_int;
        table.setup = Some(setup);
        table.set_notification_handler = Some(set_notification_handler);
        table.initialize = Some(initialize);
        table.finalize = Some(finalize);
        table.start_maintenance = Some(start_maintenance);
        table.is_maintenance_mode = Some(is_maintenance_mode);
        table.join_maintenance_thread = Some(join_maintenance_thread);
        table.deployer_initialize = Some(deployer_initialize);
        table.prebuild = Some(prebuild);
        table.deploy = Some(deploy);
        table.deploy_schema = Some(deploy_schema);
        table.deploy_config_file = Some(deploy_config_file);
        table.sync_user_data = Some(sync_user_data);
        table.create_session = Some(create_session);
        table.find_session = Some(find_session);
        table.destroy_session = Some(destroy_session);
        table.cleanup_stale_sessions = Some(cleanup_stale_sessions);
        table.cleanup_all_sessions = Some(cleanup_all_sessions);
        table.process_key = Some(process_key);
        table.commit_composition = Some(commit_composition);
        table.clear_composition = Some(clear_composition);
        table.get_commit = Some(get_commit);
        table.free_commit = Some(free_commit);
        table.get_context = Some(get_context);
        table.free_context = Some(free_context);
        table.get_status = Some(get_status);
        table.free_status = Some(free_status);
        table.set_option = Some(set_option);
        table.get_option = Some(get_option);
        table.set_property = Some(set_property);
        table.get_property = Some(get_property);
        table.get_schema_list = Some(get_schema_list);
        table.free_schema_list = Some(free_schema_list);
        table.get_current_schema = Some(get_current_schema);
        table.select_schema = Some(select_schema);
        table.schema_open = Some(schema_open);
        table.config_open = Some(config_open);
        table.config_close = Some(config_close);
        table.config_get_bool = Some(config_get_bool);
        table.config_get_int = Some(config_get_int);
        table.config_get_double = Some(config_get_double);
        table.config_get_string = Some(config_get_string);
        table.config_get_cstring = Some(config_get_cstring);
        table.config_update_signature = Some(config_update_signature);
        table.config_get_item = Some(config_get_item);
        table.config_set_item = Some(config_set_item);
        table.simulate_key_sequence = Some(simulate_key_sequence);
        table.register_module = Some(register_module);
        table.find_module = Some(find_module);
        table.run_task = Some(run_task);
        table.get_shared_data_dir = Some(get_shared_data_dir);
        table.get_user_data_dir = Some(get_user_data_dir);
        table.get_sync_dir = Some(get_sync_dir);
        table.get_user_id = Some(get_user_id);
        table.get_user_data_sync_dir = Some(get_user_data_sync_dir);
        table.config_init = Some(config_init);
        table.config_load_string = Some(config_load_string);
        table.config_set_bool = Some(config_set_bool);
        table.config_set_int = Some(config_set_int);
        table.config_set_double = Some(config_set_double);
        table.config_set_string = Some(config_set_string);
        table.config_clear = Some(config_clear);
        table.config_create_list = Some(config_create_list);
        table.config_create_map = Some(config_create_map);
        table.config_list_size = Some(config_list_size);
        table.config_begin_list = Some(config_begin_list);
        table.config_begin_map = Some(config_begin_map);
        table.config_next = Some(config_next);
        table.config_end = Some(config_end);
        table.get_input = Some(get_input);
        table.get_caret_pos = Some(get_caret_pos);
        table.select_candidate = Some(select_candidate);
        table.get_version = Some(get_version);
        table.set_caret_pos = Some(set_caret_pos);
        table.select_candidate_on_current_page = Some(select_candidate_on_current_page);
        table.candidate_list_begin = Some(candidate_list_begin);
        table.candidate_list_next = Some(candidate_list_next);
        table.candidate_list_end = Some(candidate_list_end);
        table.user_config_open = Some(user_config_open);
        table.candidate_list_from_index = Some(candidate_list_from_index);
        table.get_prebuilt_data_dir = Some(get_prebuilt_data_dir);
        table.get_staging_dir = Some(get_staging_dir);
        table.get_state_label = Some(get_state_label);
        table.delete_candidate = Some(delete_candidate);
        table.delete_candidate_on_current_page = Some(delete_candidate_on_current_page);
        table.get_state_label_abbreviated = Some(get_state_label_abbreviated);
        table.set_input = Some(set_input);
        table.get_shared_data_dir_s = Some(dir_to_buffer);
        table.get_user_data_dir_s = Some(dir_to_buffer);
        table.get_prebuilt_data_dir_s = Some(dir_to_buffer);
        table.get_staging_dir_s = Some(get_staging_dir_s);
        table.get_sync_dir_s = Some(dir_to_buffer);
        table.highlight_candidate = Some(highlight_candidate);
        table.highlight_candidate_on_current_page = Some(highlight_candidate_on_current_page);
        table.change_page = Some(change_page);
        table.get_candidate_preview = Some(get_candidate_preview);
        table.free_candidate_preview = Some(free_candidate_preview);
        table
    }) as *const XimeApiTable as *mut XimeApiTable
}

// Keep the import used; the table and flat ABI share the same singleton.
#[allow(dead_code)]
fn _same_api() -> &'static Mutex<XimeApi> {
    api()
}
