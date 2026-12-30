use std::ffi::{CStr, CString, c_char};

use api::c_api_table::{XimeConfig, XimeSchemaList, XimeTraits, xime_get_api};

static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

struct Dirs {
    user: std::path::PathBuf,
    shared: std::path::PathBuf,
    staging: std::path::PathBuf,
}

fn copy_text(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_string()
}

fn setup_dirs(dirs: &Dirs) {
    let table = unsafe { &*xime_get_api() };
    let user = CString::new(dirs.user.to_string_lossy().as_ref()).unwrap();
    let shared = CString::new(dirs.shared.to_string_lossy().as_ref()).unwrap();
    let staging = CString::new(dirs.staging.to_string_lossy().as_ref()).unwrap();
    let mut traits = XimeTraits {
        data_size: std::mem::size_of::<XimeTraits>() as i32,
        shared_data_dir: shared.as_ptr(),
        user_data_dir: user.as_ptr(),
        distribution_name: c"Xime".as_ptr(),
        distribution_code_name: c"kime".as_ptr(),
        distribution_version: c"1.0.0".as_ptr(),
        app_name: c"rime.kime".as_ptr(),
        modules: std::ptr::null(),
        min_log_level: 0,
        log_dir: std::ptr::null(),
        prebuilt_data_dir: staging.as_ptr(),
        staging_dir: staging.as_ptr(),
    };
    unsafe { table.setup.unwrap()(&mut traits) };
}

fn prepare_dirs(tag: &str) -> Dirs {
    let root = std::env::temp_dir().join(format!("xime-levers-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dirs = Dirs {
        user: root.join("user"),
        shared: root.join("shared"),
        staging: root.join("build"),
    };
    for dir in [&dirs.user, &dirs.shared, &dirs.staging] {
        std::fs::create_dir_all(dir).unwrap();
    }
    dirs
}

#[test]
fn custom_settings_patch_and_signature() {
    let _guard = LOCK.lock().unwrap();
    let dirs = prepare_dirs("custom-");
    std::fs::write(
        dirs.staging.join("default.yaml"),
        "name: base\nflag: false\n",
    )
    .unwrap();
    setup_dirs(&dirs);
    let levers = unsafe { &*api::c_api_levers::xime_get_levers_api() };
    let settings =
        unsafe { levers.custom_settings_init.unwrap()(c"default".as_ptr(), c"xime-test".as_ptr()) };
    assert!(!settings.is_null());
    assert_eq!(unsafe { levers.is_first_run.unwrap()(settings) }, 1);
    assert_eq!(unsafe { levers.load_settings.unwrap()(settings) }, 0);
    assert_eq!(unsafe { levers.save_settings.unwrap()(settings) }, 0);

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
            table.config_get_string.unwrap()(&mut config, c"name".as_ptr(), buffer.as_mut_ptr(), 32)
        },
        1
    );
    assert_eq!(copy_text(buffer.as_ptr()), "base");
    unsafe { table.config_close.unwrap()(&mut config) };

    assert_eq!(
        unsafe { levers.customize_bool.unwrap()(settings, c"flag".as_ptr(), 1) },
        1
    );
    assert_eq!(
        unsafe { levers.customize_string.unwrap()(settings, c"name".as_ptr(), c"xime".as_ptr()) },
        1
    );
    assert_eq!(
        unsafe { levers.customize_int.unwrap()(settings, c"count".as_ptr(), 3) },
        1
    );
    assert_eq!(
        unsafe { levers.customize_double.unwrap()(settings, c"ratio".as_ptr(), 1.5) },
        1
    );
    assert_eq!(unsafe { levers.settings_is_modified.unwrap()(settings) }, 1);
    assert_eq!(unsafe { levers.save_settings.unwrap()(settings) }, 1);
    assert_eq!(unsafe { levers.settings_is_modified.unwrap()(settings) }, 0);
    assert_eq!(unsafe { levers.is_first_run.unwrap()(settings) }, 0);
    assert_eq!(unsafe { levers.load_settings.unwrap()(settings) }, 1);

    let custom_path = dirs.user.join("default.custom.yaml");
    let text = std::fs::read_to_string(&custom_path).unwrap();
    assert!(text.contains("patch:"), "{text}");
    assert!(text.contains("flag:"), "{text}");
    assert!(text.contains("xime"), "{text}");
    assert!(text.contains("count:"), "{text}");
    assert!(text.contains("1.500000"), "{text}");
    assert!(text.contains("customization:"), "{text}");
    assert!(text.contains("generator: xime-test"), "{text}");
    assert!(
        text.contains("rime_version:") && text.contains("1.18.0"),
        "{text}"
    );
    let signed = config::Config::load_from_file(&custom_path).unwrap();
    assert_eq!(
        signed
            .get_string("customization/distribution_code_name")
            .as_deref(),
        Some("kime")
    );
    assert_eq!(
        signed
            .get_string("customization/distribution_version")
            .as_deref(),
        Some("1.0.0")
    );

    // customize_item 写入 patch
    let mut item_config = XimeConfig {
        ptr: std::ptr::null_mut(),
    };
    assert_eq!(unsafe { table.config_init.unwrap()(&mut item_config) }, 1);
    assert_eq!(
        unsafe { table.config_load_string.unwrap()(&mut item_config, c"key: value\n".as_ptr()) },
        1
    );
    assert_eq!(
        unsafe { levers.customize_item.unwrap()(settings, c"nested".as_ptr(), &mut item_config) },
        1
    );
    unsafe { table.config_close.unwrap()(&mut item_config) };
    assert_eq!(unsafe { levers.save_settings.unwrap()(settings) }, 1);
    let text = std::fs::read_to_string(&custom_path).unwrap();
    assert!(text.contains("nested:"), "{text}");
    unsafe { levers.custom_settings_destroy.unwrap()(settings) };
    let _ = std::fs::remove_dir_all(dirs.user.parent().unwrap());
}

#[test]
fn switcher_schema_lists_patch_and_hotkeys() {
    let _guard = LOCK.lock().unwrap();
    let dirs = prepare_dirs("switcher-");
    std::fs::write(
        dirs.shared.join("s1.schema.yaml"),
        "schema:\n  schema_id: s1\n  name: Shared One\n  version: \"1.0\"\n  author:\n    - A\n    - B\n  description: Desc\n",
    )
    .unwrap();
    std::fs::write(
        dirs.user.join("s1.schema.yaml"),
        "schema:\n  schema_id: s1\n  name: Duplicate\n",
    )
    .unwrap();
    std::fs::write(
        dirs.user.join("s2.schema.yaml"),
        "schema:\n  schema_id: s2\n  name: User Two\n",
    )
    .unwrap();
    std::fs::write(
        dirs.user.join("bad.schema.yaml"),
        "schema:\n  name: No Id\n",
    )
    .unwrap();
    std::fs::write(
        dirs.staging.join("default.yaml"),
        "schema_list:\n  - schema: s1\n  - schema: s2\nswitcher:\n  hotkeys:\n    - F4\n    - Control+grave\n",
    )
    .unwrap();
    setup_dirs(&dirs);

    let levers = unsafe { &*api::c_api_levers::xime_get_levers_api() };
    let settings = unsafe { levers.switcher_settings_init.unwrap()() };
    assert!(!settings.is_null());
    // init 只构造；列表与配置在 load_settings 后可用。
    assert_eq!(
        unsafe {
            levers.load_settings.unwrap()(settings as *mut api::c_api_levers::XimeCustomSettings)
        },
        0
    );
    let mut list = XimeSchemaList {
        size: 0,
        list: std::ptr::null_mut(),
    };
    assert_eq!(
        unsafe { levers.get_available_schema_list.unwrap()(settings, &mut list) },
        1
    );
    assert_eq!(list.size, 2);
    let items = unsafe { std::slice::from_raw_parts(list.list, list.size) };
    let first = items[0].reserved as *mut api::c_api_levers::XimeSchemaInfo;
    assert_eq!(
        copy_text(unsafe { levers.get_schema_id.unwrap()(first) }),
        "s1"
    );
    assert_eq!(
        copy_text(unsafe { levers.get_schema_name.unwrap()(first) }),
        "Shared One"
    );
    assert_eq!(
        copy_text(unsafe { levers.get_schema_version.unwrap()(first) }),
        "1.0"
    );
    assert_eq!(
        copy_text(unsafe { levers.get_schema_author.unwrap()(first) }),
        "A\nB"
    );
    assert_eq!(
        copy_text(unsafe { levers.get_schema_description.unwrap()(first) }),
        "Desc"
    );
    assert!(
        copy_text(unsafe { levers.get_schema_file_path.unwrap()(first) })
            .ends_with("s1.schema.yaml")
    );
    let second = items[1].reserved as *mut api::c_api_levers::XimeSchemaInfo;
    assert_eq!(
        copy_text(unsafe { levers.get_schema_id.unwrap()(second) }),
        "s2"
    );
    assert!(unsafe { levers.get_schema_version.unwrap()(second) }.is_null());
    unsafe { levers.schema_list_destroy.unwrap()(&mut list) };

    let mut selected = XimeSchemaList {
        size: 0,
        list: std::ptr::null_mut(),
    };
    assert_eq!(
        unsafe { levers.get_selected_schema_list.unwrap()(settings, &mut selected) },
        1
    );
    assert_eq!(selected.size, 2);
    let selected_items = unsafe { std::slice::from_raw_parts(selected.list, selected.size) };
    assert_eq!(copy_text(selected_items[0].schema_id), "s1");
    assert!(selected_items[0].name.is_null());
    assert!(selected_items[0].reserved.is_null());
    assert_eq!(copy_text(selected_items[1].schema_id), "s2");
    unsafe { levers.schema_list_destroy.unwrap()(&mut selected) };

    let hotkeys = copy_text(unsafe { levers.get_hotkeys.unwrap()(settings) });
    assert_eq!(hotkeys, "F4, Control+grave");
    assert_eq!(
        unsafe { levers.set_hotkeys.unwrap()(settings, c"F3".as_ptr()) },
        0
    );

    let ids = [c"s2".as_ptr(), c"s1".as_ptr()];
    assert_eq!(
        unsafe { levers.select_schemas.unwrap()(settings, ids.as_ptr(), 2) },
        1
    );
    // SwitcherSettings 首字段与 CustomSettings 对齐，可直接 save_settings。
    assert_eq!(
        unsafe {
            levers.save_settings.unwrap()(settings as *mut api::c_api_levers::XimeCustomSettings)
        },
        1
    );
    let text = std::fs::read_to_string(dirs.user.join("default.custom.yaml")).unwrap();
    assert!(text.contains("schema_list:"), "{text}");
    assert!(text.contains("s2"), "{text}");
    assert!(text.contains("generator: Rime::SwitcherSettings"), "{text}");

    // 无 hotkeys 定义时返回 NULL。
    std::fs::write(dirs.staging.join("default.yaml"), "schema_list: []\n").unwrap();
    let settings2 = unsafe { levers.switcher_settings_init.unwrap()() };
    assert_eq!(
        unsafe {
            levers.load_settings.unwrap()(settings2 as *mut api::c_api_levers::XimeCustomSettings)
        },
        1
    );
    assert!(unsafe { levers.get_hotkeys.unwrap()(settings2) }.is_null());
    let mut empty_list = XimeSchemaList {
        size: 0,
        list: std::ptr::null_mut(),
    };
    assert_eq!(
        unsafe { levers.get_selected_schema_list.unwrap()(settings2, &mut empty_list) },
        0
    );
    unsafe {
        levers.custom_settings_destroy.unwrap()(
            settings2 as *mut api::c_api_levers::XimeCustomSettings,
        )
    };
    unsafe {
        levers.custom_settings_destroy.unwrap()(
            settings as *mut api::c_api_levers::XimeCustomSettings,
        )
    };

    // user_dict_iterator：存在 .userdb 返回列表，空目录返回 false。
    let mut iter = api::c_api_levers::XimeUserDictIterator {
        names: std::ptr::null_mut(),
        index: 0,
    };
    assert_eq!(
        unsafe { levers.user_dict_iterator_init.unwrap()(&mut iter) },
        0
    );
    std::fs::create_dir_all(dirs.user.join("test.userdb")).unwrap();
    assert_eq!(
        unsafe { levers.user_dict_iterator_init.unwrap()(&mut iter) },
        1
    );
    let first = unsafe { levers.next_user_dict.unwrap()(&mut iter) };
    assert_eq!(copy_text(first), "test");
    assert!(unsafe { levers.next_user_dict.unwrap()(&mut iter) }.is_null());
    unsafe { levers.user_dict_iterator_destroy.unwrap()(&mut iter) };
    let _ = std::fs::remove_dir_all(dirs.user.parent().unwrap());
}

#[test]
fn user_dict_export_import_backup_restore() {
    let _guard = LOCK.lock().unwrap();
    let dirs = prepare_dirs("userdict-");
    setup_dirs(&dirs);
    let table = unsafe { &*xime_get_api() };
    assert_eq!(
        unsafe { table.run_task.unwrap()(c"installation_update".as_ptr()) },
        1
    );
    let installation = config::Config::load_from_file(dirs.user.join("installation.yaml")).unwrap();
    let user_id = installation.get_string("installation_id").unwrap();

    let db_path = dirs.user.join("test.userdb");
    let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
        .with_name("test")
        .with_user_id(user_id.clone());
    assert!(db.open());
    let mut local = dict::user_dictionary::UserDictionary::new();
    local.import_text("ni \t你\tc=2 d=2 t=1\n");
    assert!(local.sync_to_leveldb(&mut db));
    db.close();

    let levers = unsafe { &*api::c_api_levers::xime_get_levers_api() };
    assert_eq!(
        unsafe { levers.backup_user_dict.unwrap()(c"test".as_ptr()) },
        1
    );
    let snapshot = dirs
        .user
        .join("sync")
        .join(&user_id)
        .join("test.userdb.txt");
    let snapshot_text = std::fs::read_to_string(&snapshot).unwrap();
    assert!(snapshot_text.starts_with("# Rime user dictionary\n"));
    assert!(
        snapshot_text.contains("#@/db_type\tuserdb"),
        "{snapshot_text}"
    );
    assert!(snapshot_text.contains("ni \t你"), "{snapshot_text}");

    let export_path = dirs.root_export_file();
    let export_c = CString::new(export_path.to_string_lossy().as_ref()).unwrap();
    assert_eq!(
        unsafe { levers.export_user_dict.unwrap()(c"test".as_ptr(), export_c.as_ptr()) },
        1
    );
    let exported = std::fs::read_to_string(&export_path).unwrap();
    assert!(exported.starts_with("# Rime user dictionary export\n"));
    assert!(exported.contains("你\tni\t2"), "{exported}");

    let import_path = dirs.user.join("import.tsv");
    std::fs::write(
        &import_path,
        "# Rime user dictionary export\n好\thao\t1\n你\tni\t5\n",
    )
    .unwrap();
    let import_c = CString::new(import_path.to_string_lossy().as_ref()).unwrap();
    assert_eq!(
        unsafe { levers.import_user_dict.unwrap()(c"test".as_ptr(), import_c.as_ptr()) },
        2
    );
    let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
        .with_name("test")
        .with_user_id(user_id.clone());
    assert!(db.open());
    let mut loaded = dict::user_dictionary::UserDictionary::new();
    loaded.load_from_leveldb(&mut db);
    db.close();
    let ni = loaded.lookup_words("ni", false);
    assert_eq!(ni.first().map(|entry| entry.text.as_str()), Some("你"));
    assert_eq!(ni.first().map(|entry| entry.commit_count), Some(5));
    assert_eq!(
        loaded
            .lookup_words("hao", false)
            .first()
            .map(|entry| entry.text.as_str()),
        Some("好")
    );

    let restore_path = dirs.user.join("restore.userdb.txt");
    std::fs::write(
        &restore_path,
        "# Rime user dictionary\n#@/db_name\ttest\n#@/db_type\tuserdb\n#@/tick\t4\nhao\t好\tc=3 d=3 t=2\n",
    )
    .unwrap();
    let restore_c = CString::new(restore_path.to_string_lossy().as_ref()).unwrap();
    assert_eq!(
        unsafe { levers.restore_user_dict.unwrap()(restore_c.as_ptr()) },
        1
    );
    let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
        .with_name("test")
        .with_user_id(user_id.clone());
    assert!(db.open());
    let mut merged = dict::user_dictionary::UserDictionary::new();
    merged.load_from_leveldb(&mut db);
    db.close();
    assert_eq!(
        merged
            .lookup_words("hao", false)
            .first()
            .map(|entry| entry.commit_count),
        Some(3)
    );

    let invalid_path = dirs.user.join("invalid.userdb.txt");
    std::fs::write(
        &invalid_path,
        "# Rime user dictionary\n#@/db_name\tbad\nni \t你\tc=1 d=1 t=1\n",
    )
    .unwrap();
    let invalid_c = CString::new(invalid_path.to_string_lossy().as_ref()).unwrap();
    assert_eq!(
        unsafe { levers.restore_user_dict.unwrap()(invalid_c.as_ptr()) },
        0
    );
    let _ = std::fs::remove_dir_all(dirs.user.parent().unwrap());
}

impl Dirs {
    fn root_export_file(&self) -> std::path::PathBuf {
        self.user.join("export.tsv")
    }
}
