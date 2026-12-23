//! `XimeLeversApi` C ABI。

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::PathBuf;

use config::{Config, ConfigItem, ConfigList};

use crate::c_api::{user_data_dir, with_api};
use crate::c_api_table::{
    XimeConfig, XimeSchemaList, XimeSchemaListItem, boxed_config, clone_config, drop_config,
};

#[repr(C)]
pub struct XimeCustomSettings {
    config: Config,
    config_id: String,
    generator_id: String,
    path: PathBuf,
    modified: bool,
    first_run: bool,
}

#[repr(C)]
pub struct XimeSwitcherSettings {
    config: Config,
    path: PathBuf,
}

#[repr(C)]
pub struct XimeSchemaInfo {
    id: CString,
    name: CString,
    version: CString,
    author: CString,
    description: CString,
    path: CString,
}

#[repr(C)]
pub struct XimeUserDictIterator {
    pub names: *mut Vec<CString>,
    pub index: usize,
}

#[repr(C)]
pub struct XimeLeversApi {
    pub data_size: c_int,
    pub custom_settings_init:
        Option<unsafe extern "C" fn(*const c_char, *const c_char) -> *mut XimeCustomSettings>,
    pub custom_settings_destroy: Option<unsafe extern "C" fn(*mut XimeCustomSettings)>,
    pub load_settings: Option<unsafe extern "C" fn(*mut XimeCustomSettings) -> c_int>,
    pub save_settings: Option<unsafe extern "C" fn(*mut XimeCustomSettings) -> c_int>,
    pub customize_bool:
        Option<unsafe extern "C" fn(*mut XimeCustomSettings, *const c_char, c_int) -> c_int>,
    pub customize_int:
        Option<unsafe extern "C" fn(*mut XimeCustomSettings, *const c_char, c_int) -> c_int>,
    pub customize_double:
        Option<unsafe extern "C" fn(*mut XimeCustomSettings, *const c_char, c_double) -> c_int>,
    pub customize_string: Option<
        unsafe extern "C" fn(*mut XimeCustomSettings, *const c_char, *const c_char) -> c_int,
    >,
    pub is_first_run: Option<unsafe extern "C" fn(*mut XimeCustomSettings) -> c_int>,
    pub settings_is_modified: Option<unsafe extern "C" fn(*mut XimeCustomSettings) -> c_int>,
    pub settings_get_config:
        Option<unsafe extern "C" fn(*mut XimeCustomSettings, *mut XimeConfig) -> c_int>,
    pub switcher_settings_init: Option<unsafe extern "C" fn() -> *mut XimeSwitcherSettings>,
    pub get_available_schema_list:
        Option<unsafe extern "C" fn(*mut XimeSwitcherSettings, *mut XimeSchemaList) -> c_int>,
    pub get_selected_schema_list:
        Option<unsafe extern "C" fn(*mut XimeSwitcherSettings, *mut XimeSchemaList) -> c_int>,
    pub schema_list_destroy: Option<unsafe extern "C" fn(*mut XimeSchemaList)>,
    pub get_schema_id: Option<unsafe extern "C" fn(*mut XimeSchemaInfo) -> *const c_char>,
    pub get_schema_name: Option<unsafe extern "C" fn(*mut XimeSchemaInfo) -> *const c_char>,
    pub get_schema_version: Option<unsafe extern "C" fn(*mut XimeSchemaInfo) -> *const c_char>,
    pub get_schema_author: Option<unsafe extern "C" fn(*mut XimeSchemaInfo) -> *const c_char>,
    pub get_schema_description: Option<unsafe extern "C" fn(*mut XimeSchemaInfo) -> *const c_char>,
    pub get_schema_file_path: Option<unsafe extern "C" fn(*mut XimeSchemaInfo) -> *const c_char>,
    pub select_schemas: Option<
        unsafe extern "C" fn(*mut XimeSwitcherSettings, *const *const c_char, c_int) -> c_int,
    >,
    pub get_hotkeys: Option<unsafe extern "C" fn(*mut XimeSwitcherSettings) -> *const c_char>,
    pub set_hotkeys:
        Option<unsafe extern "C" fn(*mut XimeSwitcherSettings, *const c_char) -> c_int>,
    pub user_dict_iterator_init: Option<unsafe extern "C" fn(*mut XimeUserDictIterator) -> c_int>,
    pub user_dict_iterator_destroy: Option<unsafe extern "C" fn(*mut XimeUserDictIterator)>,
    pub next_user_dict: Option<unsafe extern "C" fn(*mut XimeUserDictIterator) -> *const c_char>,
    pub backup_user_dict: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    pub restore_user_dict: Option<unsafe extern "C" fn(*const c_char) -> c_int>,
    pub export_user_dict: Option<unsafe extern "C" fn(*const c_char, *const c_char) -> c_int>,
    pub import_user_dict: Option<unsafe extern "C" fn(*const c_char, *const c_char) -> c_int>,
    pub customize_item: Option<
        unsafe extern "C" fn(*mut XimeCustomSettings, *const c_char, *mut XimeConfig) -> c_int,
    >,
}

fn config_dir() -> Option<PathBuf> {
    let dir = user_data_dir().lock().ok()?.clone();
    (!dir.is_empty()).then(|| PathBuf::from(dir))
}

fn config_path(name: &str) -> Option<PathBuf> {
    Some(config_dir()?.join(format!("{name}.custom.yaml")))
}

unsafe fn text(pointer: *const c_char) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(pointer) }
        .to_str()
        .ok()
        .map(str::to_string)
}

unsafe extern "C" fn custom_settings_init(
    config_id: *const c_char,
    generator_id: *const c_char,
) -> *mut XimeCustomSettings {
    let Some(config_id) = (unsafe { text(config_id) }) else {
        return std::ptr::null_mut();
    };
    let generator_id = unsafe { text(generator_id) }.unwrap_or_default();
    let Some(path) = config_path(&config_id) else {
        return std::ptr::null_mut();
    };
    let first_run = !path.is_file();
    let mut config = Config::load_from_file(&path).unwrap_or_default();
    if first_run {
        config.set_string("config_version", "1");
    }
    if !generator_id.is_empty() {
        config.set_string("generator", &generator_id);
    }
    Box::into_raw(Box::new(XimeCustomSettings {
        config,
        config_id,
        generator_id,
        path,
        modified: false,
        first_run,
    }))
}

unsafe extern "C" fn custom_settings_destroy(settings: *mut XimeCustomSettings) {
    if !settings.is_null() {
        drop(unsafe { Box::from_raw(settings) });
    }
}

unsafe extern "C" fn load_settings(settings: *mut XimeCustomSettings) -> c_int {
    if settings.is_null() {
        return 0;
    }
    let settings = unsafe { &mut *settings };
    let Ok(config) = Config::load_from_file(&settings.path) else {
        return 0;
    };
    settings.config = config;
    settings.modified = false;
    1
}

unsafe extern "C" fn save_settings(settings: *mut XimeCustomSettings) -> c_int {
    if settings.is_null() {
        return 0;
    }
    let settings = unsafe { &mut *settings };
    let saved = settings.config.save_to_file(&settings.path).is_ok();
    if saved {
        settings.modified = false;
    }
    saved as c_int
}

unsafe extern "C" fn customize_bool(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (Some(settings), Some(key)) = (unsafe { settings.as_mut() }, unsafe { text(key) }) else {
        return 0;
    };
    let ok = settings.config.set_bool(&key, value != 0);
    settings.modified |= ok;
    ok as c_int
}

unsafe extern "C" fn customize_int(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (Some(settings), Some(key)) = (unsafe { settings.as_mut() }, unsafe { text(key) }) else {
        return 0;
    };
    let ok = settings.config.set_int(&key, value as i64);
    settings.modified |= ok;
    ok as c_int
}

unsafe extern "C" fn customize_double(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: c_double,
) -> c_int {
    let (Some(settings), Some(key)) = (unsafe { settings.as_mut() }, unsafe { text(key) }) else {
        return 0;
    };
    let ok = settings.config.set_string(&key, &value.to_string());
    settings.modified |= ok;
    ok as c_int
}

unsafe extern "C" fn customize_string(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: *const c_char,
) -> c_int {
    let (Some(settings), Some(key), Some(value)) =
        (unsafe { settings.as_mut() }, unsafe { text(key) }, unsafe {
            text(value)
        })
    else {
        return 0;
    };
    let ok = settings.config.set_string(&key, &value);
    settings.modified |= ok;
    ok as c_int
}

unsafe extern "C" fn is_first_run(settings: *mut XimeCustomSettings) -> c_int {
    unsafe { settings.as_ref() }.is_some_and(|settings| settings.first_run) as c_int
}

unsafe extern "C" fn settings_is_modified(settings: *mut XimeCustomSettings) -> c_int {
    unsafe { settings.as_ref() }.is_some_and(|settings| settings.modified) as c_int
}

unsafe extern "C" fn settings_get_config(
    settings: *mut XimeCustomSettings,
    config: *mut XimeConfig,
) -> c_int {
    let (Some(settings), Some(config)) = (unsafe { settings.as_ref() }, unsafe { config.as_mut() })
    else {
        return 0;
    };
    if !config.ptr.is_null() {
        drop_config(config.ptr);
    }
    config.ptr = boxed_config(settings.config.clone());
    1
}

unsafe extern "C" fn switcher_settings_init() -> *mut XimeSwitcherSettings {
    let Some(path) = config_path("default") else {
        return std::ptr::null_mut();
    };
    let config = Config::load_from_file(&path).unwrap_or_default();
    Box::into_raw(Box::new(XimeSwitcherSettings { config, path }))
}

fn collect_schemas(
    selected_only: bool,
    switcher: Option<&XimeSwitcherSettings>,
) -> Vec<XimeSchemaListItem> {
    let Some(dir) = config_dir() else {
        return Vec::new();
    };
    let selected: Vec<String> = if selected_only {
        switcher
            .and_then(|settings| settings.config.get_list("schema_list"))
            .map(|list| {
                list.iter()
                    .filter_map(|item| {
                        item.as_map()
                            .and_then(|map| map.get_value("schema"))
                            .map(|value| value.to_string_value())
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("yaml") {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Some(schema_id) = name.strip_suffix(".schema.yaml") else {
            continue;
        };
        if selected_only && !selected.is_empty() && !selected.iter().any(|item| item == schema_id) {
            continue;
        }
        let Ok(config) = Config::load_from_file(&path) else {
            continue;
        };
        let id = config
            .get_string("schema/schema_id")
            .unwrap_or_else(|| schema_id.to_string());
        let display_name = config
            .get_string("schema/name")
            .unwrap_or_else(|| id.clone());
        let info = Box::new(XimeSchemaInfo {
            id: CString::new(id).unwrap_or_default(),
            name: CString::new(display_name).unwrap_or_default(),
            version: CString::new(config.get_string("schema/version").unwrap_or_default())
                .unwrap_or_default(),
            author: CString::new(config.get_string("schema/author").unwrap_or_default())
                .unwrap_or_default(),
            description: CString::new(config.get_string("schema/description").unwrap_or_default())
                .unwrap_or_default(),
            path: CString::new(path.to_string_lossy().as_ref()).unwrap_or_default(),
        });
        let pointer = Box::into_raw(info);
        items.push(XimeSchemaListItem {
            schema_id: unsafe { (*pointer).id.as_ptr() as *mut c_char },
            name: unsafe { (*pointer).name.as_ptr() as *mut c_char },
            reserved: pointer.cast::<c_void>(),
        });
    }
    items
}

unsafe fn fill_schema_list(list: *mut XimeSchemaList, items: Vec<XimeSchemaListItem>) -> c_int {
    if list.is_null() {
        return 0;
    }
    let mut items = items.into_boxed_slice();
    let size = items.len();
    let pointer = items.as_mut_ptr();
    std::mem::forget(items);
    unsafe {
        (*list).size = size;
        (*list).list = pointer;
    }
    1
}

unsafe extern "C" fn get_available_schema_list(
    settings: *mut XimeSwitcherSettings,
    list: *mut XimeSchemaList,
) -> c_int {
    let switcher = unsafe { settings.as_ref() };
    unsafe { fill_schema_list(list, collect_schemas(false, switcher)) }
}

unsafe extern "C" fn get_selected_schema_list(
    settings: *mut XimeSwitcherSettings,
    list: *mut XimeSchemaList,
) -> c_int {
    let switcher = unsafe { settings.as_ref() };
    unsafe { fill_schema_list(list, collect_schemas(true, switcher)) }
}

unsafe extern "C" fn schema_list_destroy(list: *mut XimeSchemaList) {
    if list.is_null() {
        return;
    }
    let list = unsafe { &mut *list };
    if !list.list.is_null() {
        let items = unsafe { Vec::from_raw_parts(list.list, list.size, list.size) };
        for item in items {
            if !item.reserved.is_null() {
                drop(unsafe { Box::from_raw(item.reserved as *mut XimeSchemaInfo) });
            }
        }
    }
    list.list = std::ptr::null_mut();
    list.size = 0;
}

unsafe extern "C" fn get_schema_id(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { info.as_ref() }.map_or(std::ptr::null(), |info| info.id.as_ptr())
}

unsafe extern "C" fn get_schema_name(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { info.as_ref() }.map_or(std::ptr::null(), |info| info.name.as_ptr())
}

unsafe extern "C" fn get_schema_version(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { info.as_ref() }.map_or(std::ptr::null(), |info| info.version.as_ptr())
}

unsafe extern "C" fn get_schema_author(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { info.as_ref() }.map_or(std::ptr::null(), |info| info.author.as_ptr())
}

unsafe extern "C" fn get_schema_description(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { info.as_ref() }.map_or(std::ptr::null(), |info| info.description.as_ptr())
}

unsafe extern "C" fn get_schema_file_path(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { info.as_ref() }.map_or(std::ptr::null(), |info| info.path.as_ptr())
}

unsafe extern "C" fn select_schemas(
    settings: *mut XimeSwitcherSettings,
    schema_ids: *const *const c_char,
    count: c_int,
) -> c_int {
    let Some(settings) = (unsafe { settings.as_mut() }) else {
        return 0;
    };
    if schema_ids.is_null() || count < 0 {
        return 0;
    }
    let mut list = ConfigList::new();
    for index in 0..count as usize {
        let pointer = unsafe { *schema_ids.add(index) };
        let Some(schema) = (unsafe { text(pointer) }) else {
            continue;
        };
        let mut map = config::ConfigMap::new();
        map.insert("schema".to_string(), ConfigItem::Value(schema.into()));
        list.push(ConfigItem::Map(map));
    }
    settings
        .config
        .set_item("schema_list", ConfigItem::List(list));
    settings.config.save_to_file(&settings.path).is_ok() as c_int
}

unsafe extern "C" fn get_hotkeys(settings: *mut XimeSwitcherSettings) -> *const c_char {
    let Some(settings) = (unsafe { settings.as_ref() }) else {
        return std::ptr::null();
    };
    thread_local! {
        static HOTKEYS: std::cell::RefCell<CString> = std::cell::RefCell::new(CString::new("F4").expect("cstring"));
    }
    let value = settings
        .config
        .get_list("switcher/hotkeys")
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_value().map(|value| value.to_string_value()))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_else(|| "F4".to_string());
    HOTKEYS.with(|hotkeys| {
        *hotkeys.borrow_mut() = CString::new(value).unwrap_or_default();
        hotkeys.borrow().as_ptr()
    })
}

unsafe extern "C" fn set_hotkeys(
    settings: *mut XimeSwitcherSettings,
    hotkeys: *const c_char,
) -> c_int {
    let (Some(settings), Some(hotkeys)) = (unsafe { settings.as_mut() }, unsafe { text(hotkeys) })
    else {
        return 0;
    };
    let list: Vec<String> = hotkeys.split_whitespace().map(str::to_string).collect();
    let mut items = ConfigList::new();
    for key in list {
        items.push(ConfigItem::Value(key.into()));
    }
    let ok = settings
        .config
        .set_item("switcher/hotkeys", ConfigItem::List(items));
    (ok && settings.config.save_to_file(&settings.path).is_ok()) as c_int
}

unsafe extern "C" fn user_dict_iterator_init(iter: *mut XimeUserDictIterator) -> c_int {
    if iter.is_null() {
        return 0;
    }
    let Some(dir) = config_dir() else {
        return 0;
    };
    let mut names = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) == Some("userdb")
                && let Some(name) = path.file_stem().and_then(|name| name.to_str())
            {
                names.push(CString::new(name).unwrap_or_default());
            }
        }
    }
    let names = Box::into_raw(Box::new(names));
    unsafe {
        (*iter).names = names;
        (*iter).index = 0;
    }
    1
}

unsafe extern "C" fn user_dict_iterator_destroy(iter: *mut XimeUserDictIterator) {
    if iter.is_null() {
        return;
    }
    let names = unsafe { (*iter).names };
    if !names.is_null() {
        drop(unsafe { Box::from_raw(names) });
        unsafe { (*iter).names = std::ptr::null_mut() };
    }
}

unsafe extern "C" fn next_user_dict(iter: *mut XimeUserDictIterator) -> *const c_char {
    let Some(iter) = (unsafe { iter.as_mut() }) else {
        return std::ptr::null();
    };
    if iter.names.is_null() {
        return std::ptr::null();
    }
    let names = unsafe { &*iter.names };
    let Some(name) = names.get(iter.index) else {
        return std::ptr::null();
    };
    iter.index += 1;
    name.as_ptr()
}

fn export_user_dict(name: &str, path: &str) -> c_int {
    let Some(dir) = config_dir() else {
        return -1;
    };
    with_api(|api| {
        api.set_data_dir(&dir);
        api.export_user_dict(name, path)
            .map_or(-1, |count| count as c_int)
    })
}

unsafe extern "C" fn backup_user_dict(dict_name: *const c_char) -> c_int {
    let (Some(name), Some(dir)) = (unsafe { text(dict_name) }, config_dir()) else {
        return 0;
    };
    let backup = dir.join("sync").join("user_dict");
    if std::fs::create_dir_all(&backup).is_err() {
        return 0;
    }
    let path = backup.join(format!("{name}.userdb.txt"));
    let mut db =
        dict::user_db::LevelDbUserDb::new(dir.join(format!("{name}.userdb"))).with_name(&name);
    if !db.open_read_only() {
        return 0;
    }
    let ok = db.uniform_backup(&path);
    db.close();
    ok as c_int
}

unsafe extern "C" fn restore_user_dict(snapshot_file: *const c_char) -> c_int {
    let (Some(path), Some(dir)) = (unsafe { text(snapshot_file) }, config_dir()) else {
        return 0;
    };
    let name = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| {
            dict::user_db::parse_plain_userdb_text(&text)
                .0
                .get("/db_name")
                .cloned()
        })
        .or_else(|| {
            std::path::Path::new(&path)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .map(|stem| stem.trim_end_matches(".userdb").to_string())
        });
    let Some(name) = name.map(|name| {
        let name = name.trim_end_matches(".userdb");
        name.to_string()
    }) else {
        return 0;
    };
    with_api(|api| {
        api.set_data_dir(&dir);
        api.restore_user_dict_file(&name, &path).is_ok() as c_int
    })
}

unsafe extern "C" fn export_user_dict_c(
    dict_name: *const c_char,
    text_file: *const c_char,
) -> c_int {
    let (Some(name), Some(path)) = (unsafe { text(dict_name) }, unsafe { text(text_file) }) else {
        return -1;
    };
    export_user_dict(&name, &path)
}

unsafe extern "C" fn import_user_dict_c(
    dict_name: *const c_char,
    text_file: *const c_char,
) -> c_int {
    let (Some(name), Some(path), Some(dir)) = (
        unsafe { text(dict_name) },
        unsafe { text(text_file) },
        config_dir(),
    ) else {
        return -1;
    };
    with_api(|api| {
        api.set_data_dir(&dir);
        api.import_user_dict_file(&name, &path)
            .map_or(-1, |count| count as c_int)
    })
}

unsafe extern "C" fn customize_item(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: *mut XimeConfig,
) -> c_int {
    let (Some(settings), Some(key), Some(value)) =
        (unsafe { settings.as_mut() }, unsafe { text(key) }, unsafe {
            value.as_ref()
        })
    else {
        return 0;
    };
    let Some(config) = clone_config(value.ptr) else {
        return 0;
    };
    let root = config.root().clone();
    let ok = settings.config.set_item(&key, root);
    settings.modified |= ok;
    ok as c_int
}

static mut API: XimeLeversApi = XimeLeversApi {
    data_size: std::mem::size_of::<XimeLeversApi>() as c_int,
    custom_settings_init: Some(custom_settings_init),
    custom_settings_destroy: Some(custom_settings_destroy),
    load_settings: Some(load_settings),
    save_settings: Some(save_settings),
    customize_bool: Some(customize_bool),
    customize_int: Some(customize_int),
    customize_double: Some(customize_double),
    customize_string: Some(customize_string),
    is_first_run: Some(is_first_run),
    settings_is_modified: Some(settings_is_modified),
    settings_get_config: Some(settings_get_config),
    switcher_settings_init: Some(switcher_settings_init),
    get_available_schema_list: Some(get_available_schema_list),
    get_selected_schema_list: Some(get_selected_schema_list),
    schema_list_destroy: Some(schema_list_destroy),
    get_schema_id: Some(get_schema_id),
    get_schema_name: Some(get_schema_name),
    get_schema_version: Some(get_schema_version),
    get_schema_author: Some(get_schema_author),
    get_schema_description: Some(get_schema_description),
    get_schema_file_path: Some(get_schema_file_path),
    select_schemas: Some(select_schemas),
    get_hotkeys: Some(get_hotkeys),
    set_hotkeys: Some(set_hotkeys),
    user_dict_iterator_init: Some(user_dict_iterator_init),
    user_dict_iterator_destroy: Some(user_dict_iterator_destroy),
    next_user_dict: Some(next_user_dict),
    backup_user_dict: Some(backup_user_dict),
    restore_user_dict: Some(restore_user_dict),
    export_user_dict: Some(export_user_dict_c),
    import_user_dict: Some(import_user_dict_c),
    customize_item: Some(customize_item),
};

#[unsafe(no_mangle)]
pub extern "C" fn xime_get_levers_api() -> *mut XimeLeversApi {
    std::ptr::addr_of_mut!(API)
}
