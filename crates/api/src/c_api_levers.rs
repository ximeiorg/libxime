//! `XimeLeversApi` C ABI。

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::{Path, PathBuf};

use config::{Config, ConfigItem, ConfigList, ConfigMap, ConfigValue};

use crate::c_api::with_api;
use crate::c_api_table::{
    XimeConfig, XimeSchemaList, XimeSchemaListItem, boxed_config, clone_config, drop_config,
};

#[repr(C)]
pub struct XimeCustomSettings {
    config: Config,
    custom_config: Config,
    config_id: String,
    generator_id: String,
    path: PathBuf,
    modified: bool,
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
pub struct XimeSwitcherSettings {
    /// 与 `RimeSwitcherSettings : RimeCustomSettings` 一致，首字段保证指针互转。
    custom: XimeCustomSettings,
    available: Vec<XimeSchemaInfo>,
    selection: Vec<String>,
    hotkeys: String,
    selected_strings: Vec<CString>,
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

fn user_dir() -> Option<PathBuf> {
    with_api(|api| api.user_data_path().map(Path::to_path_buf))
}

fn custom_file_name(config_id: &str) -> String {
    let stem = config_id.strip_suffix(".schema").unwrap_or(config_id);
    format!("{stem}.custom.yaml")
}

fn load_base_config(config_id: &str) -> Config {
    let (staging, prebuilt) = with_api(|api| (api.staging_data_path(), api.prebuilt_data_path()));
    let file_name = format!("{config_id}.yaml");
    let staged = staging.join(&file_name);
    if staged.is_file()
        && let Ok(config) = Config::load_from_file(&staged)
    {
        return config;
    }
    let prebuilt = prebuilt.join(&file_name);
    if prebuilt.is_file()
        && let Ok(config) = Config::load_from_file(&prebuilt)
    {
        return config;
    }
    Config::new()
}

fn sign_config(config: &mut Config, generator: &str, key: &str) {
    let now = chrono::Local::now()
        .format("%a %b %e %H:%M:%S %Y")
        .to_string();
    let (dist_code, dist_version) = with_api(|api| {
        (
            api.identity.distribution_code_name.clone(),
            api.identity.distribution_version.clone(),
        )
    });
    config.set_string(&format!("{key}/generator"), generator);
    config.set_string(&format!("{key}/modified_time"), &now);
    config.set_string(&format!("{key}/distribution_code_name"), &dist_code);
    config.set_string(&format!("{key}/distribution_version"), &dist_version);
    config.set_string(&format!("{key}/rime_version"), "1.18.0");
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
    let Some(dir) = user_dir() else {
        return std::ptr::null_mut();
    };
    let path = dir.join(custom_file_name(&config_id));
    Box::into_raw(Box::new(XimeCustomSettings {
        config: Config::new(),
        custom_config: Config::new(),
        config_id,
        generator_id,
        path,
        modified: false,
    }))
}

unsafe extern "C" fn custom_settings_destroy(settings: *mut XimeCustomSettings) {
    if !settings.is_null() {
        drop(unsafe { Box::from_raw(settings) });
    }
}

unsafe fn load_custom_settings(settings: &mut XimeCustomSettings) -> c_int {
    settings.config = load_base_config(&settings.config_id);
    settings.modified = false;
    let loaded = Config::load_from_file(&settings.path);
    settings.custom_config = loaded.unwrap_or_default();
    settings.path.is_file() as c_int
}

unsafe extern "C" fn load_settings(settings: *mut XimeCustomSettings) -> c_int {
    if settings.is_null() {
        return 0;
    }
    let settings_ref = unsafe { &mut *settings };
    if settings_ref.generator_id == "Rime::SwitcherSettings" && settings_ref.config_id == "default"
    {
        let switcher = unsafe { &mut *(settings as *mut XimeSwitcherSettings) };
        return load_switcher(switcher) as c_int;
    }
    unsafe { load_custom_settings(settings_ref) }
}

unsafe extern "C" fn save_settings(settings: *mut XimeCustomSettings) -> c_int {
    if settings.is_null() {
        return 0;
    }
    let settings = unsafe { &mut *settings };
    if !settings.modified {
        return 0;
    }
    sign_config(
        &mut settings.custom_config,
        &settings.generator_id,
        "customization",
    );
    // C++ `CustomSettings::Save` 忽略写盘返回值，签名后即返回 true。
    let _ = settings.custom_config.save_to_file(&settings.path);
    settings.modified = false;
    1
}

fn customize_patch(settings: &mut XimeCustomSettings, key: &str, item: ConfigItem) -> bool {
    let mut patch = settings
        .custom_config
        .get_map("patch")
        .cloned()
        .unwrap_or_else(ConfigMap::new);
    patch.insert(key, item);
    let ok = settings
        .custom_config
        .set_item("patch", ConfigItem::Map(patch));
    if ok {
        settings.modified = true;
    }
    ok
}

unsafe extern "C" fn customize_bool(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (Some(settings), Some(key)) = (unsafe { settings.as_mut() }, unsafe { text(key) }) else {
        return 0;
    };
    let item = ConfigItem::Value(ConfigValue::String(if value != 0 {
        "true".to_string()
    } else {
        "false".to_string()
    }));
    customize_patch(settings, &key, item) as c_int
}

unsafe extern "C" fn customize_int(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: c_int,
) -> c_int {
    let (Some(settings), Some(key)) = (unsafe { settings.as_mut() }, unsafe { text(key) }) else {
        return 0;
    };
    let item = ConfigItem::Value(ConfigValue::String(value.to_string()));
    customize_patch(settings, &key, item) as c_int
}

unsafe extern "C" fn customize_double(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: c_double,
) -> c_int {
    let (Some(settings), Some(key)) = (unsafe { settings.as_mut() }, unsafe { text(key) }) else {
        return 0;
    };
    let item = ConfigItem::Value(ConfigValue::String(format!("{value:.6}")));
    customize_patch(settings, &key, item) as c_int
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
    customize_patch(
        settings,
        &key,
        ConfigItem::Value(ConfigValue::String(value)),
    ) as c_int
}

unsafe extern "C" fn is_first_run(settings: *mut XimeCustomSettings) -> c_int {
    let Some(settings) = (unsafe { settings.as_ref() }) else {
        return 1;
    };
    let Ok(config) = Config::load_from_file(&settings.path) else {
        return 1;
    };
    config.get_map("customization").is_none() as c_int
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

fn schema_author_string(config: &Config) -> String {
    let mut author = String::new();
    let Some(list) = config.get_list("schema/author") else {
        if let Some(value) = config.get_string("schema/author") {
            author = value;
        }
        return author;
    };
    for item in list.iter() {
        if let Some(value) = item
            .as_value()
            .map(ConfigValue::to_string_value)
            .filter(|value| !value.is_empty())
        {
            if !author.is_empty() {
                author.push('\n');
            }
            author.push_str(&value);
        }
    }
    author
}

fn collect_available_schemas() -> Vec<XimeSchemaInfo> {
    let (shared, user) = with_api(|api| {
        (
            api.shared_data_path(),
            api.user_data_path().map(Path::to_path_buf),
        )
    });
    let mut dirs = vec![shared];
    if let Some(user) = user
        && !dirs.iter().any(|dir| dir == &user)
    {
        dirs.push(user);
    }
    let mut items: Vec<XimeSchemaInfo> = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.ends_with(".schema.yaml"))
            })
            .collect();
        paths.sort();
        for path in paths {
            let Ok(config) = Config::load_from_file(&path) else {
                continue;
            };
            let (Some(id), Some(name)) = (
                config.get_string("schema/schema_id"),
                config.get_string("schema/name"),
            ) else {
                continue;
            };
            if items
                .iter()
                .any(|item| item.id.to_str().ok() == Some(id.as_str()))
            {
                continue;
            }
            items.push(XimeSchemaInfo {
                id: CString::new(id).unwrap_or_default(),
                name: CString::new(name).unwrap_or_default(),
                version: CString::new(config.get_string("schema/version").unwrap_or_default())
                    .unwrap_or_default(),
                author: CString::new(schema_author_string(&config)).unwrap_or_default(),
                description: CString::new(
                    config.get_string("schema/description").unwrap_or_default(),
                )
                .unwrap_or_default(),
                path: CString::new(path.to_string_lossy().as_ref()).unwrap_or_default(),
            });
        }
    }
    items
}

fn parse_selection(config: &Config) -> Vec<String> {
    config
        .get_list("schema_list")
        .map(|list| {
            list.iter()
                .filter_map(|item| {
                    item.as_map()
                        .and_then(|map| map.get_value("schema"))
                        .map(ConfigValue::to_string_value)
                        .filter(|value| !value.is_empty())
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_hotkeys(config: &Config) -> String {
    config
        .get_list("switcher/hotkeys")
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_value().map(ConfigValue::to_string_value))
                .filter(|hotkey| !hotkey.is_empty())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

fn load_switcher(settings: &mut XimeSwitcherSettings) -> bool {
    settings.custom.config = load_base_config("default");
    let loaded = Config::load_from_file(&settings.custom.path);
    settings.custom.custom_config = loaded.unwrap_or_default();
    settings.available = collect_available_schemas();
    settings.selection = parse_selection(&settings.custom.config);
    settings.hotkeys = parse_hotkeys(&settings.custom.config);
    settings.custom.modified = false;
    settings.custom.path.is_file()
}

unsafe extern "C" fn switcher_settings_init() -> *mut XimeSwitcherSettings {
    let Some(dir) = user_dir() else {
        return std::ptr::null_mut();
    };
    let path = dir.join(custom_file_name("default"));
    let settings = XimeSwitcherSettings {
        custom: XimeCustomSettings {
            config: Config::new(),
            custom_config: Config::new(),
            config_id: "default".to_string(),
            generator_id: "Rime::SwitcherSettings".to_string(),
            path,
            modified: false,
        },
        available: Vec::new(),
        selection: Vec::new(),
        hotkeys: String::new(),
        selected_strings: Vec::new(),
    };
    // C++ `SwitcherSettings` 构造只保存 Deployer 指针，不自动 Load。
    Box::into_raw(Box::new(settings))
}

fn schema_info_to_item(pointer: *mut XimeSchemaInfo) -> XimeSchemaListItem {
    unsafe {
        XimeSchemaListItem {
            schema_id: (*pointer).id.as_ptr() as *mut c_char,
            name: (*pointer).name.as_ptr() as *mut c_char,
            reserved: pointer.cast::<c_void>(),
        }
    }
}

unsafe fn fill_schema_list(list: *mut XimeSchemaList, items: Vec<XimeSchemaListItem>) -> c_int {
    if list.is_null() {
        return 0;
    }
    if items.is_empty() {
        unsafe {
            (*list).size = 0;
            (*list).list = std::ptr::null_mut();
        }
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
    let Some(settings) = (unsafe { settings.as_mut() }) else {
        return 0;
    };
    if settings.available.is_empty() {
        return unsafe { fill_schema_list(list, Vec::new()) };
    }
    let mut pointers: Vec<*mut XimeSchemaInfo> = Vec::with_capacity(settings.available.len());
    for info in &mut settings.available {
        pointers.push(info as *mut XimeSchemaInfo);
    }
    let items = pointers.into_iter().map(schema_info_to_item).collect();
    unsafe { fill_schema_list(list, items) }
}

unsafe extern "C" fn get_selected_schema_list(
    settings: *mut XimeSwitcherSettings,
    list: *mut XimeSchemaList,
) -> c_int {
    let Some(settings) = (unsafe { settings.as_mut() }) else {
        return 0;
    };
    if settings.selection.is_empty() {
        return unsafe { fill_schema_list(list, Vec::new()) };
    }
    settings.selected_strings = settings
        .selection
        .iter()
        .map(|id| CString::new(id.as_str()).unwrap_or_default())
        .collect();
    let items = settings
        .selected_strings
        .iter()
        .map(|id| XimeSchemaListItem {
            schema_id: id.as_ptr() as *mut c_char,
            name: std::ptr::null_mut(),
            reserved: std::ptr::null_mut(),
        })
        .collect();
    unsafe { fill_schema_list(list, items) }
}

unsafe extern "C" fn schema_list_destroy(list: *mut XimeSchemaList) {
    if list.is_null() {
        return;
    }
    let list = unsafe { &mut *list };
    if !list.list.is_null() {
        // `reserved`/字符串指针归 settings 所有（参考实现同样只释放数组）。
        let _ = unsafe { Vec::from_raw_parts(list.list, list.size, list.size) };
    }
    list.list = std::ptr::null_mut();
    list.size = 0;
}

unsafe fn schema_field(
    info: *mut XimeSchemaInfo,
    field: fn(&XimeSchemaInfo) -> &CString,
) -> *const c_char {
    unsafe { info.as_ref() }
        .map(field)
        .filter(|value| !value.as_bytes().is_empty())
        .map_or(std::ptr::null(), |value| value.as_ptr())
}

unsafe extern "C" fn get_schema_id(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { schema_field(info, |info| &info.id) }
}

unsafe extern "C" fn get_schema_name(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { schema_field(info, |info| &info.name) }
}

unsafe extern "C" fn get_schema_version(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { schema_field(info, |info| &info.version) }
}

unsafe extern "C" fn get_schema_author(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { schema_field(info, |info| &info.author) }
}

unsafe extern "C" fn get_schema_description(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { schema_field(info, |info| &info.description) }
}

unsafe extern "C" fn get_schema_file_path(info: *mut XimeSchemaInfo) -> *const c_char {
    unsafe { schema_field(info, |info| &info.path) }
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
    let mut selection = Vec::new();
    for index in 0..count as usize {
        let pointer = unsafe { *schema_ids.add(index) };
        let Some(schema) = (unsafe { text(pointer) }) else {
            continue;
        };
        let mut map = ConfigMap::new();
        map.insert(
            "schema",
            ConfigItem::Value(ConfigValue::String(schema.clone())),
        );
        list.push(ConfigItem::Map(map));
        selection.push(schema);
    }
    settings.selection = selection;
    customize_patch(&mut settings.custom, "schema_list", ConfigItem::List(list)) as c_int
}

unsafe extern "C" fn get_hotkeys(settings: *mut XimeSwitcherSettings) -> *const c_char {
    let Some(settings) = (unsafe { settings.as_ref() }) else {
        return std::ptr::null();
    };
    if settings.hotkeys.is_empty() {
        return std::ptr::null();
    }
    thread_local! {
        static HOTKEYS: std::cell::RefCell<CString> = std::cell::RefCell::new(CString::default());
    }
    HOTKEYS.with(|hotkeys| {
        *hotkeys.borrow_mut() = CString::new(settings.hotkeys.as_str()).unwrap_or_default();
        hotkeys.borrow().as_ptr()
    })
}

unsafe extern "C" fn set_hotkeys(
    _settings: *mut XimeSwitcherSettings,
    _hotkeys: *const c_char,
) -> c_int {
    // 上游 SetHotkeys 未实现（TODO: validation required），按参考恒返回 false。
    0
}

unsafe extern "C" fn user_dict_iterator_init(iter: *mut XimeUserDictIterator) -> c_int {
    if iter.is_null() {
        return 0;
    }
    let Some(dir) = user_dir() else {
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
    names.sort();
    if names.is_empty() {
        unsafe {
            (*iter).names = std::ptr::null_mut();
            (*iter).index = 0;
        }
        return 0;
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
    unsafe { (*iter).index = 0 };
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
    let Some(dir) = user_dir() else {
        return -1;
    };
    let db_path = dir.join(format!("{name}.userdb"));
    if !db_path.exists() {
        return -1;
    }
    let user_id = with_api(|api| api.deployer_user_id().to_string());
    let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
        .with_name(name)
        .with_user_id(user_id);
    if !db.open_read_only() {
        return -1;
    }
    if db.meta_fetch("/db_type").as_deref() != Some("userdb") {
        db.close();
        return -1;
    }
    let mut user_dict = dict::user_dictionary::UserDictionary::new();
    user_dict.load_from_leveldb(&mut db);
    db.close();
    let text = user_dict.export_tsv(name);
    let count = text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .count() as c_int;
    if std::fs::write(path, text).is_ok() {
        count
    } else {
        -1
    }
}

unsafe extern "C" fn backup_user_dict(dict_name: *const c_char) -> c_int {
    let Some(name) = (unsafe { text(dict_name) }) else {
        return 0;
    };
    with_api(|api| {
        let Some(dir) = api.user_data_path().map(Path::to_path_buf) else {
            return 0;
        };
        let backup_dir = api.user_data_sync_path();
        if std::fs::create_dir_all(&backup_dir).is_err() {
            return 0;
        }
        let snapshot = backup_dir.join(format!("{name}.userdb.txt"));
        let db_path = dir.join(format!("{name}.userdb"));
        let user_id = api.deployer_user_id().to_string();
        let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
            .with_name(&name)
            .with_user_id(user_id.clone());
        if !db.open_read_only() {
            return 0;
        }
        if db.meta_fetch("/user_id").as_deref() != Some(user_id.as_str())
            && (!db.close() || !db.open() || !db.create_metadata())
        {
            return 0;
        }
        let ok = db.uniform_backup(&snapshot);
        db.close();
        ok as c_int
    })
}

unsafe extern "C" fn restore_user_dict(snapshot_file: *const c_char) -> c_int {
    let Some(path) = (unsafe { text(snapshot_file) }) else {
        return 0;
    };
    // 参考 `UserDictManager::Restore`：快照必须是 userdb（`/db_type=userdb`）
    // 且含 `/db_name`，缺失直接失败，不按文件名猜测。
    let Some(name) = std::fs::read_to_string(&path).ok().and_then(|text| {
        let (metadata, _) = dict::user_db::parse_plain_userdb_text(&text);
        if metadata.get("/db_type").map(String::as_str) != Some("userdb") {
            return None;
        }
        metadata
            .get("/db_name")
            .filter(|name| !name.is_empty())
            .cloned()
    }) else {
        return 0;
    };
    let Some(dir) = user_dir() else {
        return 0;
    };
    with_api(|api| {
        api.set_data_dir(&dir);
        api.reset_user_dict_cache();
        let restored = api.restore_user_dict_file(&name, &path).is_ok();
        api.reset_user_dict_cache();
        restored as c_int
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
        user_dir(),
    ) else {
        return -1;
    };
    let db_path = dir.join(format!("{name}.userdb"));
    with_api(|api| {
        api.set_data_dir(&dir);
        api.reset_user_dict_cache();
        if db_path.is_dir() || db_path.is_file() {
            let _ = api.load_user_dict_from_leveldb(&name, &db_path);
        }
        let count = match api.import_user_dict_file(&name, &path) {
            Ok(count) => count,
            Err(_) => return -1,
        };
        api.sync_user_dict_to_leveldb(&name, &db_path);
        api.reset_user_dict_cache();
        count as c_int
    })
}

unsafe extern "C" fn customize_item(
    settings: *mut XimeCustomSettings,
    key: *const c_char,
    value: *mut XimeConfig,
) -> c_int {
    let (Some(settings), Some(key)) = (unsafe { settings.as_mut() }, unsafe { text(key) }) else {
        return 0;
    };
    let item = if value.is_null() {
        ConfigItem::Null
    } else {
        clone_config(unsafe { (*value).ptr })
            .map(|config| config.root().clone())
            .unwrap_or(ConfigItem::Null)
    };
    customize_patch(settings, &key, item) as c_int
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
