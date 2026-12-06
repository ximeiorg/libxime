use std::ffi::{CStr, CString};

use api::c_api_table::{XimeConfig, XimeSchemaList, XimeTraits, xime_get_api};

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn setup_dir(dir: &std::path::Path) {
    let user = CString::new(dir.to_string_lossy().as_ref()).unwrap();
    let shared = CString::new("").unwrap();
    let mut traits = XimeTraits {
        data_size: std::mem::size_of::<XimeTraits>() as i32,
        shared_data_dir: shared.as_ptr(),
        user_data_dir: user.as_ptr(),
        distribution_name: std::ptr::null(),
        distribution_code_name: std::ptr::null(),
        distribution_version: std::ptr::null(),
        app_name: std::ptr::null(),
        modules: std::ptr::null(),
        min_log_level: 0,
        log_dir: std::ptr::null(),
        prebuilt_data_dir: std::ptr::null(),
        staging_dir: std::ptr::null(),
    };
    let table = unsafe { &*xime_get_api() };
    unsafe { table.setup.unwrap()(&mut traits) };
}

#[test]
fn custom_settings_roundtrip() {
    let _guard = LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("xime-levers-custom-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    setup_dir(&dir);
    let levers = unsafe { &*api::c_api_levers::xime_get_levers_api() };
    let settings =
        unsafe { levers.custom_settings_init.unwrap()(c"default".as_ptr(), c"test".as_ptr()) };
    assert!(!settings.is_null());
    assert_eq!(unsafe { levers.is_first_run.unwrap()(settings) }, 1);
    assert_eq!(
        unsafe { levers.customize_bool.unwrap()(settings, c"ascii_mode".as_ptr(), 1) },
        1
    );
    assert_eq!(
        unsafe { levers.customize_string.unwrap()(settings, c"name".as_ptr(), c"xime".as_ptr()) },
        1
    );
    assert_eq!(unsafe { levers.settings_is_modified.unwrap()(settings) }, 1);
    assert_eq!(unsafe { levers.save_settings.unwrap()(settings) }, 1);
    assert_eq!(unsafe { levers.load_settings.unwrap()(settings) }, 1);
    let mut config = XimeConfig {
        ptr: std::ptr::null_mut(),
    };
    assert_eq!(
        unsafe { levers.settings_get_config.unwrap()(settings, &mut config) },
        1
    );
    let table = unsafe { &*xime_get_api() };
    let mut buffer = [0i8; 32];
    assert_eq!(
        unsafe {
            table.config_get_string.unwrap()(
                &mut config,
                c"ascii_mode".as_ptr(),
                buffer.as_mut_ptr(),
                32,
            )
        },
        1
    );
    let value = unsafe { CStr::from_ptr(buffer.as_ptr()) }.to_str().unwrap();
    assert!(value == "true" || value == "1", "{value}");
    unsafe { table.config_close.unwrap()(&mut config) };
    unsafe { levers.custom_settings_destroy.unwrap()(settings) };
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switcher_schema_list_and_hotkeys() {
    let _guard = LOCK.lock().unwrap();
    let dir = std::env::temp_dir().join(format!("xime-levers-switcher-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  name: Xime\n  version: \"1\"\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("test.userdb")).unwrap();
    setup_dir(&dir);

    let levers = unsafe { &*api::c_api_levers::xime_get_levers_api() };
    let settings = unsafe { levers.switcher_settings_init.unwrap()() };
    assert!(!settings.is_null());
    let mut list = XimeSchemaList {
        size: 0,
        list: std::ptr::null_mut(),
    };
    assert_eq!(
        unsafe { levers.get_available_schema_list.unwrap()(settings, &mut list) },
        1
    );
    assert_eq!(list.size, 1);
    let item = unsafe { *list.list };
    let info = item.reserved as *mut api::c_api_levers::XimeSchemaInfo;
    let id = unsafe { CStr::from_ptr(levers.get_schema_id.unwrap()(info)) };
    assert_eq!(id.to_str().unwrap(), "xime");
    let name = unsafe { CStr::from_ptr(levers.get_schema_name.unwrap()(info)) };
    assert_eq!(name.to_str().unwrap(), "Xime");
    unsafe { levers.schema_list_destroy.unwrap()(&mut list) };

    assert_eq!(
        unsafe { levers.set_hotkeys.unwrap()(settings, c"F3 Control+grave".as_ptr()) },
        1
    );
    let hotkeys = unsafe { CStr::from_ptr(levers.get_hotkeys.unwrap()(settings)) }
        .to_str()
        .unwrap()
        .to_string();
    assert_eq!(hotkeys, "F3 Control+grave");

    let mut iter = api::c_api_levers::XimeUserDictIterator {
        names: std::ptr::null_mut(),
        index: 0,
    };
    assert_eq!(
        unsafe { levers.user_dict_iterator_init.unwrap()(&mut iter) },
        1
    );
    let first = unsafe { levers.next_user_dict.unwrap()(&mut iter) };
    assert!(!first.is_null());
    assert_eq!(unsafe { CStr::from_ptr(first) }.to_str().unwrap(), "test");
    assert!(unsafe { levers.next_user_dict.unwrap()(&mut iter) }.is_null());
    unsafe { levers.user_dict_iterator_destroy.unwrap()(&mut iter) };
    let _ = std::fs::remove_dir_all(dir);
}
