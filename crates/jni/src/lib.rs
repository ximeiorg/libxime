//! Android JNI 薄适配层：把 `XimeApi` 暴露为 `com.kingzcheung.xime.rime.RimeEngine`
//! 的 native 方法。当前覆盖会话生命周期、按键、输入、候选与选择子集。

use std::sync::{Mutex, OnceLock};

use api::XimeApi;
use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JFloatArray, JObject, JString, JValue};
use jni::sys::{JNI_FALSE, JNI_TRUE, jboolean, jint, jstring};

fn api() -> &'static Mutex<XimeApi> {
    static API: OnceLock<Mutex<XimeApi>> = OnceLock::new();
    API.get_or_init(|| Mutex::new(XimeApi::new()))
}

fn t9_dict() -> &'static Mutex<plugin_t9::digit_userdict_core::T9DigitUserDictCore> {
    static DICT: OnceLock<Mutex<plugin_t9::digit_userdict_core::T9DigitUserDictCore>> =
        OnceLock::new();
    DICT.get_or_init(|| Mutex::new(plugin_t9::digit_userdict_core::T9DigitUserDictCore::new()))
}

fn undone_right_commit_count() -> &'static std::sync::atomic::AtomicI32 {
    static COUNT: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
    &COUNT
}

fn t9_storage_path() -> Option<std::path::PathBuf> {
    let dir = user_data_dir().lock().expect("user dir").clone();
    if dir.is_empty() {
        return None;
    }
    Some(std::path::Path::new(&dir).join("t9_userdict.txt"))
}

fn save_t9_dict() {
    let Some(path) = t9_storage_path() else {
        return;
    };
    let text = t9_dict().lock().expect("t9 dict").export_storage();
    let _ = std::fs::write(path, text);
}

fn t9_digits(pinyin: &str) -> String {
    plugin_t9::pinyin_map::pinyin_to_digit_code(pinyin).unwrap_or_else(|| pinyin.to_string())
}

fn user_data_dir() -> &'static Mutex<String> {
    static DIR: OnceLock<Mutex<String>> = OnceLock::new();
    DIR.get_or_init(|| Mutex::new(String::new()))
}

fn session() -> &'static Mutex<Option<u64>> {
    static SESSION: OnceLock<Mutex<Option<u64>>> = OnceLock::new();
    SESSION.get_or_init(|| Mutex::new(None))
}

fn current_session_id() -> Option<u64> {
    *session().lock().expect("session")
}

fn to_java_string(env: &mut JNIEnv<'_>, value: &str) -> jstring {
    env.new_string(value)
        .map(|string| string.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeInitialize(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    dir_arg: JString<'_>,
    _shared_data_dir: JString<'_>,
) {
    if let Ok(dir) = env.get_string(&dir_arg) {
        let dir: String = dir.into();
        *user_data_dir().lock().expect("user dir") = dir.clone();
        {
            let mut api = api().lock().expect("api");
            api.set_data_dir(&dir);
            let config_path = std::path::Path::new(&dir).join("xime_user_config.txt");
            if config_path.is_file() {
                let _ = api.load_user_config(config_path);
            }
        }
        let path = std::path::Path::new(&dir).join("t9_userdict.txt");
        if let Ok(text) = std::fs::read_to_string(path) {
            let _ = t9_dict().lock().expect("t9 dict").import_storage(&text);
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
    let id = api().lock().expect("api").create_session();
    *session().lock().expect("session") = Some(id);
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
        .expect("api")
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
    if api().lock().expect("api").set_input(id, &input) {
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
        return std::ptr::null_mut();
    };
    let Some(context) = api().lock().expect("api").get_context(id) else {
        return std::ptr::null_mut();
    };
    to_java_string(&mut env, &context.composition)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetCandidates<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jobjectArray {
    let Some(id) = current_session_id() else {
        return std::ptr::null_mut();
    };
    let candidates = api().lock().expect("api").page_candidates(id);
    let string_class = env.find_class("java/lang/String").expect("String class");
    let array = env
        .new_object_array(candidates.len() as i32, string_class, JObject::null())
        .expect("candidate array");
    for (index, candidate) in candidates.iter().enumerate() {
        let string = env.new_string(candidate).expect("candidate");
        env.set_object_array_element(&array, index as i32, string)
            .expect("array element");
    }
    array.into_raw()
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
    if api().lock().expect("api").page_down(id) {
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
    if api().lock().expect("api").page_up(id) {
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
        return std::ptr::null_mut();
    };
    let committed = api().lock().expect("api").commit(id);
    match committed {
        Some(text) => to_java_string(&mut env, &text),
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetCurrentSchema(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let Some(id) = current_session_id() else {
        return std::ptr::null_mut();
    };
    let Some(status) = api().lock().expect("api").get_status(id) else {
        return std::ptr::null_mut();
    };
    to_java_string(&mut env, &status.schema_id)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeIsMaintaining(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    JNI_FALSE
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
    let mut api = api().lock().expect("api");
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
    let mut api = api().lock().expect("api");
    let selected = if global {
        api.select_candidate(id, index as usize)
    } else {
        api.select_candidate_on_page(id, index as usize)
    };
    if selected { JNI_TRUE } else { JNI_FALSE }
}

fn candidate_rows(env: &mut JNIEnv<'_>, rows: &[Vec<String>]) -> jni::sys::jobjectArray {
    let string_class = env.find_class("java/lang/String").expect("String class");
    let array_class = env.find_class("[Ljava/lang/String;").expect("array class");
    let outer = env
        .new_object_array(rows.len() as i32, &array_class, JObject::null())
        .expect("outer array");
    for (row_index, row) in rows.iter().enumerate() {
        let inner = env
            .new_object_array(row.len() as i32, &string_class, JObject::null())
            .expect("inner array");
        for (column, value) in row.iter().enumerate() {
            let string = env.new_string(value).expect("value");
            env.set_object_array_element(&inner, column as i32, string)
                .expect("inner set");
        }
        env.set_object_array_element(&outer, row_index as i32, inner)
            .expect("outer set");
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
    let Some(id) = current_session_id() else {
        return std::ptr::null_mut();
    };
    let pairs = api().lock().expect("api").page_candidate_pairs(id);
    let rows: Vec<Vec<String>> = pairs
        .into_iter()
        .map(|(text, comment)| vec![text, comment])
        .collect();
    candidate_rows(&mut env, &rows)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetAllCandidates<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    max_count: jint,
) -> jni::sys::jobjectArray {
    let Some(id) = current_session_id() else {
        return std::ptr::null_mut();
    };
    let Some(context) = api().lock().expect("api").get_context(id) else {
        return std::ptr::null_mut();
    };
    let mut rows: Vec<Vec<String>> = context
        .candidates
        .iter()
        .enumerate()
        .map(|(index, text)| {
            vec![
                text.clone(),
                context
                    .candidate_comments
                    .get(index)
                    .cloned()
                    .unwrap_or_default(),
            ]
        })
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
        return std::ptr::null_mut();
    };
    let input: String = input.into();
    let Some(id) = current_session_id() else {
        return std::ptr::null_mut();
    };
    let mut texts = api().lock().expect("api").lookup(id, &input);
    if max_count > 0 {
        texts.truncate(max_count as usize);
    }
    let rows: Vec<Vec<String>> = texts
        .into_iter()
        .map(|text| vec![text, String::new()])
        .collect();
    candidate_rows(&mut env, &rows)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeGetCompositionCommitCode(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let Some(id) = current_session_id() else {
        return std::ptr::null_mut();
    };
    let committed = api()
        .lock()
        .expect("api")
        .get_context(id)
        .map(|context| context.committed_text);
    match committed {
        Some(text) => to_java_string(&mut env, &text),
        None => std::ptr::null_mut(),
    }
}

fn candidate_array<'local>(env: &mut JNIEnv<'local>, values: &[String]) -> JObject<'local> {
    let class = env
        .find_class("com/kingzcheung/xime/rime/RimeCandidate")
        .expect("RimeCandidate");
    let array = env
        .new_object_array(values.len() as i32, &class, JObject::null())
        .expect("candidate array");
    for (index, value) in values.iter().enumerate() {
        let text = JObject::from(env.new_string(value).expect("candidate text"));
        let comment = JObject::from(env.new_string("").expect("candidate comment"));
        let candidate = env
            .new_object(
                "com/kingzcheung/xime/rime/RimeCandidate",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&text), JValue::Object(&comment)],
            )
            .expect("RimeCandidate");
        env.set_object_array_element(&array, index as i32, candidate)
            .expect("candidate element");
    }
    array.into()
}

fn session_flags() -> (bool, bool, bool) {
    let Some(id) = current_session_id() else {
        return (false, false, false);
    };
    let mut api = api().lock().expect("api");
    let next = api.has_next_page(id);
    let prev = api.has_prev_page(id);
    let ascii = api.get_option("ascii_mode");
    (next, prev, ascii)
}

fn session_snapshot() -> (String, Vec<String>, String) {
    let Some(id) = current_session_id() else {
        return (String::new(), Vec::new(), String::new());
    };
    api().lock().expect("api").get_context(id).map_or(
        (String::new(), Vec::new(), String::new()),
        |context| {
            (
                context.composition,
                context.candidates,
                context.committed_text,
            )
        },
    )
}

fn new_rime_composition<'local>(env: &mut JNIEnv<'local>) -> JObject<'local> {
    let (text, values, committed_text) = session_snapshot();
    let input = JObject::from(env.new_string(&text).expect("input"));
    let preedit = JObject::from(env.new_string(&text).expect("preedit"));
    let committed = JObject::from(env.new_string(&committed_text).expect("committed"));
    let candidates = candidate_array(env, &values);
    let caret = text.chars().count() as i32;
    let preedit_cursor = text.len() as i32;
    let (has_next, has_prev, ascii) = session_flags();
    env.new_object(
        "com/kingzcheung/xime/rime/RimeComposition",
        "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;[Lcom/kingzcheung/xime/rime/RimeCandidate;ZZZII)V",
        &[
            JValue::Object(&input),
            JValue::Object(&preedit),
            JValue::Object(&committed),
            JValue::Object(&candidates),
            JValue::Bool(if has_next { JNI_TRUE } else { JNI_FALSE }),
            JValue::Bool(if has_prev { JNI_TRUE } else { JNI_FALSE }),
            JValue::Bool(if ascii { JNI_TRUE } else { JNI_FALSE }),
            JValue::Int(caret),
            JValue::Int(preedit_cursor),
        ],
    )
    .expect("RimeComposition")
}

fn new_rime_process_result<'local>(env: &mut JNIEnv<'local>, processed: bool) -> JObject<'local> {
    let (text, values, committed_text) = session_snapshot();
    let committed = JObject::from(env.new_string(&committed_text).expect("committed"));
    let input = JObject::from(env.new_string(&text).expect("input"));
    let preedit = JObject::from(env.new_string(&text).expect("preedit"));
    let candidates = candidate_array(env, &values);
    let caret = text.chars().count() as i32;
    let preedit_cursor = text.len() as i32;
    let (has_next, has_prev, ascii) = session_flags();
    let panel = JObject::from(env.new_string("").expect("panel"));
    let syllables = JObject::from(env.new_string("").expect("syllables"));
    env.new_object(
        "com/kingzcheung/xime/rime/RimeProcessResult",
        "(ZLjava/lang/String;Ljava/lang/String;Ljava/lang/String;[Lcom/kingzcheung/xime/rime/RimeCandidate;ZZZLjava/lang/String;Ljava/lang/String;II)V",
        &[
            JValue::Bool(if processed { JNI_TRUE } else { JNI_FALSE }),
            JValue::Object(&committed),
            JValue::Object(&input),
            JValue::Object(&preedit),
            JValue::Object(&candidates),
            JValue::Bool(if ascii { JNI_TRUE } else { JNI_FALSE }),
            JValue::Bool(if has_next { JNI_TRUE } else { JNI_FALSE }),
            JValue::Bool(if has_prev { JNI_TRUE } else { JNI_FALSE }),
            JValue::Object(&panel),
            JValue::Object(&syllables),
            JValue::Int(caret),
            JValue::Int(preedit_cursor),
        ],
    )
    .expect("RimeProcessResult")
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
    if api().lock().expect("api").has_next_page(id) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeHasPrevPage(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    if api().lock().expect("api").has_prev_page(id) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeClearComposition(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(id) = current_session_id() {
        let mut api = api().lock().expect("api");
        let _ = api.set_input(id, "");
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeToggleAsciiMode(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    JNI_FALSE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeIsAsciiMode(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    JNI_FALSE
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
    api().lock().expect("api").set_option(&option, value != 0);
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
    if api().lock().expect("api").get_option(&option) {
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
    if api().lock().expect("api").switch_schema(id, &schema_id) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeEnsureT9SchemaPatches(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _schema_id: JString<'_>,
) -> jboolean {
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSyncUserData(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jboolean {
    let dir = user_data_dir().lock().expect("user dir").clone();
    if dir.is_empty() {
        return JNI_FALSE;
    }
    let path = std::path::Path::new(&dir).join("xime_user_config.txt");
    if api().lock().expect("api").save_user_config(path).is_ok() {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeDeploy(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _full_check: jboolean,
) -> jboolean {
    let dir = user_data_dir().lock().expect("user dir").clone();
    if dir.is_empty() {
        return JNI_FALSE;
    }
    if api().lock().expect("api").deploy(&dir).is_ok() {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeLookupText(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
) -> jstring {
    let Ok(text) = env.get_string(&text) else {
        return std::ptr::null_mut();
    };
    let text: String = text.into();
    let Some(id) = current_session_id() else {
        return std::ptr::null_mut();
    };
    match api().lock().expect("api").lookup_text(id, &text) {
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
    let dir = user_data_dir().lock().expect("user dir").clone();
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
    let dir = user_data_dir().lock().expect("user dir").clone();
    let path = std::path::Path::new(&dir).join(format!("{schema_id}.schema.yaml"));
    let Ok(config) = api::XimeApi::load_schema_config(&path) else {
        return std::ptr::null_mut();
    };
    match config.get_string(&key) {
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
    let value = api()
        .lock()
        .expect("api")
        .get_user_config_string(&key)
        .map(ToString::to_string);
    match value {
        Some(value) => to_java_string(&mut env, &value),
        None => std::ptr::null_mut(),
    }
}

fn strings_array<'local>(env: &mut JNIEnv<'local>, values: &[String]) -> jni::sys::jobjectArray {
    let string_class = env.find_class("java/lang/String").expect("String class");
    let array = env
        .new_object_array(values.len() as i32, &string_class, JObject::null())
        .expect("string array");
    for (index, value) in values.iter().enumerate() {
        let string = env.new_string(value).expect("string");
        env.set_object_array_element(&array, index as i32, string)
            .expect("set");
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
            .expect("api")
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
    if api().lock().expect("api").validate_config_file(path) {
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
    let dir = user_data_dir().lock().expect("user dir").clone();
    let db_path = std::path::Path::new(&dir).join(format!("{name}.userdb"));
    let text = if db_path.exists() {
        let mut db = dict::user_db::LevelDbUserDb::new(&db_path);
        let mut user_dict = dict::user_dictionary::UserDictionary::new();
        user_dict.load_from_leveldb(&mut db);
        user_dict.export_text()
    } else {
        api().lock().expect("api").read_user_dict_text(&name)
    };
    to_java_string(&mut env, &text)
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
    let dir = user_data_dir().lock().expect("user dir").clone();
    let db_path = std::path::Path::new(&dir).join(format!("{name}.userdb"));
    let text = if db_path.exists() {
        let mut db = dict::user_db::LevelDbUserDb::new(&db_path);
        let mut user_dict = dict::user_dictionary::UserDictionary::new();
        user_dict.load_from_leveldb(&mut db);
        user_dict.export_text()
    } else {
        api().lock().expect("api").read_user_dict_text(&name)
    };
    match std::fs::write(&path, &text) {
        Ok(()) => text.lines().count() as jint,
        Err(_) => -1,
    }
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
    let imported = api()
        .lock()
        .expect("api")
        .import_user_dict_file(&name, path)
        .map_or(-1, |count| count as jint);
    if imported > 0 {
        let dir = user_data_dir().lock().expect("user dir").clone();
        let db_path = std::path::Path::new(&dir).join(format!("{name}.userdb"));
        let _ = api()
            .lock()
            .expect("api")
            .sync_user_dict_to_leveldb(&name, db_path);
    }
    imported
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
    if api()
        .lock()
        .expect("api")
        .restore_user_dict_file("user", path)
        .is_ok()
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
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
    let dir = user_data_dir().lock().expect("user dir").clone();
    let path = std::path::Path::new(&dir).join(format!("{schema_id}.schema.yaml"));
    let Ok(config) = api::XimeApi::load_schema_config(&path) else {
        return std::ptr::null_mut();
    };
    let values: Vec<String> = config
        .get_list(&key)
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_value().and_then(|value| value.as_str()))
                .map(ToString::to_string)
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
    if api()
        .lock()
        .expect("api")
        .get_user_config_bool(&key)
        .unwrap_or(false)
    {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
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
    match api().lock().expect("api").get_user_config_bool(&key) {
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
    if api()
        .lock()
        .expect("api")
        .set_user_config_string(&key, &value)
    {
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
    if api()
        .lock()
        .expect("api")
        .set_user_config_bool(&key, value != 0)
    {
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
        "t9" | "predict" | "correction" | "lua" | "octagram"
    );
    if registered { JNI_TRUE } else { JNI_FALSE }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeSetPageSize(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _schema_id: JString<'_>,
    page_size: jint,
) {
    if let Some(id) = current_session_id()
        && page_size > 0
    {
        let _ = api()
            .lock()
            .expect("api")
            .set_page_size(id, page_size as usize);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeDestroy(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(id) = current_session_id() {
        let _ = api().lock().expect("api").destroy_session(id);
        *session().lock().expect("session") = None;
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9SelectCandidate(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    pinyin: JString<'_>,
    text: JString<'_>,
    _text_length: jint,
) -> jboolean {
    let Ok(pinyin) = env.get_string(&pinyin) else {
        return JNI_FALSE;
    };
    let pinyin: String = pinyin.into();
    if text.is_null() {
        return JNI_FALSE;
    }
    let Ok(text) = env.get_string(&text) else {
        return JNI_FALSE;
    };
    let text: String = text.into();
    let digits = t9_digits(&pinyin);
    let _ = t9_dict()
        .lock()
        .expect("t9 dict")
        .memorize(&digits, &text, &pinyin);
    save_t9_dict();
    if let Some(id) = current_session_id() {
        let remaining = plugin_t9::processor::right_commit(&pinyin, text.chars().count())
            .and_then(|(_, remaining)| remaining);
        let _ = api().lock().expect("api").commit_text(id, &text);
        if let Some(remaining) = remaining {
            let _ = api().lock().expect("api").set_input(id, &remaining);
        }
    }
    undone_right_commit_count().fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9Memorize(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
    pinyin: JString<'_>,
) -> jboolean {
    let (Ok(text), Ok(pinyin)) = (env.get_string(&text), env.get_string(&pinyin)) else {
        return JNI_FALSE;
    };
    let text: String = text.into();
    let pinyin: String = pinyin.into();
    let digits = t9_digits(&pinyin);
    let _ = t9_dict()
        .lock()
        .expect("t9 dict")
        .memorize(&digits, &text, &pinyin);
    save_t9_dict();
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9Forget(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    text: JString<'_>,
    pinyin: JString<'_>,
) -> jboolean {
    let (Ok(text), Ok(pinyin)) = (env.get_string(&text), env.get_string(&pinyin)) else {
        return JNI_FALSE;
    };
    let text: String = text.into();
    let pinyin: String = pinyin.into();
    let digits = t9_digits(&pinyin);
    let _ = t9_dict()
        .lock()
        .expect("t9 dict")
        .memorize(&digits, &text, &pinyin);
    save_t9_dict();
    JNI_TRUE
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9SelectPinyinDirect(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
    pinyin: JString<'_>,
    digit_length: jint,
) -> jboolean {
    let Ok(pinyin) = env.get_string(&pinyin) else {
        return JNI_FALSE;
    };
    let pinyin: String = pinyin.into();
    let Some(id) = current_session_id() else {
        return JNI_FALSE;
    };
    let input = plugin_t9::processor::select_pinyin_direct(&pinyin, digit_length)
        .unwrap_or_else(|| pinyin.clone());
    if api().lock().expect("api").set_input(id, &input) {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9GetLeftPanelState(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let digits = current_session_id()
        .and_then(|id| api().lock().expect("api").get_context(id))
        .map_or_else(String::new, |context| {
            context
                .composition
                .chars()
                .filter(char::is_ascii_digit)
                .collect()
        });
    let buffer = plugin_t9::buffer::T9Buffer::new(digits);
    let machine = plugin_t9::state_machine::T9StateMachine::new();
    let context = plugin_t9::panel_state::T9PanelStateContext {
        input_buffer: &buffer,
        state_machine: &machine,
        left_column_locked: false,
        separator_consumed_digits: None,
    };
    let state = plugin_t9::processor::panel_state_string();
    let state = if state.starts_with("IDLE;") {
        plugin_t9::panel_state::get_left_panel_state_string(&context)
    } else {
        state
    };
    to_java_string(&mut env, &state)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9ClearComposition(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
    _mode: jint,
) {
    plugin_t9::processor::reset_shared_state();
    if let Some(id) = current_session_id() {
        let _ = api().lock().expect("api").set_input(id, "");
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9FlushRimeInput(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(id) = current_session_id() {
        let _ = api().lock().expect("api").commit(id);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9GetAndConsumeUndoneRightCommitCount(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jint {
    undone_right_commit_count().swap(0, std::sync::atomic::Ordering::SeqCst)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_rime_RimeEngine_nativeT9GetRemainingDigits(
    mut env: JNIEnv<'_>,
    _class: JClass<'_>,
) -> jstring {
    let Some(id) = current_session_id() else {
        return std::ptr::null_mut();
    };
    let input = api()
        .lock()
        .expect("api")
        .get_context(id)
        .map_or_else(String::new, |context| context.composition);
    let shared = plugin_t9::processor::remaining_digits();
    let digits: String = if shared.is_empty() {
        input.chars().filter(char::is_ascii_digit).collect()
    } else {
        shared
    };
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
        return std::ptr::null_mut();
    };
    let digits: String = digits.into();
    let limit = max_results.max(0) as usize;
    let options = plugin_t9::pinyin_map::first_syllable_options(&digits, limit);
    let text = options
        .iter()
        .map(|option| format!("{}|{}", option.pinyin, option.digit_length))
        .collect::<Vec<_>>()
        .join(",");
    to_java_string(&mut env, &text)
}

// ---- Correction plugin side channel (upstream-compatible C symbols) ----

/// C++ 约定：坐标数组里的 NaN 表示该键没有真实触点，不能参与几何打分。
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
    let _ = api().lock().expect("api").set_correction_taps(id, taps);
}

#[unsafe(no_mangle)]
pub extern "C" fn correction_set_enabled(enabled: std::ffi::c_int) {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .expect("api")
            .set_correction_enabled(id, enabled != 0);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn correction_clear_taps() {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .expect("api")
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
            .expect("api")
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
    let _ = api().lock().expect("api").set_correction_taps(id, taps);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_kingzcheung_xime_correction_CorrectionNative_nativeClearTaps(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    if let Some(id) = current_session_id() {
        let _ = api()
            .lock()
            .expect("api")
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
            .expect("api")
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
            .expect("api")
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
        .expect("api")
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
    use super::build_taps;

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
}
