//! 移植自上游同名测试 的 session 部分。

use api::XimeApi;

#[test]
fn get_context() {
    let mut api = XimeApi::new();
    let session = api.create_session();
    assert_ne!(session, 0);
    let context = api.get_context(session).expect("context");
    assert!(context.candidates.is_empty());
    let status = api.get_status(session).expect("status");
    assert!(!status.is_composing);
    assert!(api.destroy_session(session));
}

#[repr(C)]
struct TestModule {
    data_size: i32,
    module_name: *const std::ffi::c_char,
    initialize: Option<unsafe extern "C" fn()>,
    finalize: Option<unsafe extern "C" fn()>,
    get_api: Option<unsafe extern "C" fn() -> *mut std::ffi::c_void>,
}

#[test]
fn module_registry_roundtrip() {
    let table = unsafe { &*api::c_api_table::xime_get_api() };
    let name = c"xime_test_module";
    let mut module = TestModule {
        data_size: std::mem::size_of::<TestModule>() as i32,
        module_name: name.as_ptr(),
        initialize: None,
        finalize: None,
        get_api: None,
    };
    let register = table.register_module.expect("register_module");
    let find = table.find_module.expect("find_module");
    let pointer = (&mut module as *mut TestModule).cast::<std::ffi::c_void>();
    assert_eq!(unsafe { register(pointer) }, 1);
    let found = unsafe { find(name.as_ptr()) };
    assert_eq!(found, pointer);
    assert!(unsafe { find(c"missing_module".as_ptr()) }.is_null());
}

#[test]
fn run_task_cleanup_trash() {
    let dir = std::env::temp_dir().join(format!("xime-run-task-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("trash")).unwrap();
    std::fs::write(dir.join("trash/old.txt"), "x").unwrap();
    std::fs::write(dir.join("old.bin"), "garbage").unwrap();
    std::fs::write(dir.join("keep.txt"), "valid").unwrap();
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    assert!(api.run_task("cleanup_trash"));
    assert!(dir.join("trash/old.txt").is_file());
    assert!(dir.join("trash/old.bin").is_file());
    assert!(!dir.join("old.bin").exists());
    assert!(dir.join("keep.txt").is_file());
    assert!(!api.run_task("unknown_task"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn config_update_signature_writes_metadata() {
    let table = unsafe { &*api::c_api_table::xime_get_api() };
    let mut config = api::c_api_table::XimeConfig {
        ptr: std::ptr::null_mut(),
    };
    let init = table.config_init.expect("config_init");
    assert_eq!(unsafe { init(&mut config) }, 1);
    let load = table.config_load_string.expect("config_load_string");
    assert_eq!(unsafe { load(&mut config, c"key: value".as_ptr()) }, 1);
    let sign = table
        .config_update_signature
        .expect("config_update_signature");
    assert_eq!(unsafe { sign(&mut config, c"signature".as_ptr()) }, 1);
    let get = table.config_get_string.expect("config_get_string");
    let mut buffer = [0i8; 64];
    assert_eq!(
        unsafe {
            get(
                &mut config,
                c"signature/generator".as_ptr(),
                buffer.as_mut_ptr(),
                64,
            )
        },
        1
    );
    let value = unsafe { std::ffi::CStr::from_ptr(buffer.as_ptr()) }
        .to_str()
        .unwrap();
    assert_eq!(value, "signature");
    let mut version_buffer = [0i8; 64];
    assert_eq!(
        unsafe {
            get(
                &mut config,
                c"signature/rime_version".as_ptr(),
                version_buffer.as_mut_ptr(),
                64,
            )
        },
        1
    );
    let version = unsafe { std::ffi::CStr::from_ptr(version_buffer.as_ptr()) }
        .to_str()
        .unwrap();
    assert_eq!(version, "1.18.0");
    let close = table.config_close.expect("config_close");
    assert_eq!(unsafe { close(&mut config) }, 1);
}

#[test]
fn user_dict_recovery_imports_backup() {
    let dir = std::env::temp_dir().join(format!("xime-userdict-recovery-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("test.userdb")).unwrap();
    std::fs::write(dir.join("test.userdb/CURRENT"), "MANIFEST-missing").unwrap();
    std::fs::create_dir_all(dir.join("sync/user_dict")).unwrap();
    std::fs::write(dir.join("sync/user_dict/test.userdb.txt"), "你\tni\t1\n").unwrap();
    let mut api = XimeApi::new();
    api.set_data_dir(&dir);
    assert!(api.run_task("user_dict_recovery"));
    let mut db = dict::user_db::LevelDbUserDb::new(dir.join("test.userdb")).with_name("test");
    assert!(db.open(), "recovered db opens");
    let records = db.query_all();
    assert!(
        records.iter().any(|(key, _)| key.contains('你')),
        "{records:?}"
    );
    let _ = std::fs::remove_dir_all(dir);
}
