use std::ffi::{CStr, CString};
use std::sync::Mutex;

static INIT_LOCK: Mutex<()> = Mutex::new(());
/// ascii_mode 是进程级选项；串行化相关用例，避免并行测试互相翻转。
static OPTION_LOCK: Mutex<()> = Mutex::new(());

use api::c_api::{
    xime_commit, xime_create_session, xime_delete_candidate, xime_deploy, xime_deploy_schema,
    xime_destroy_session, xime_free_string, xime_get_available_schemas, xime_get_candidate,
    xime_get_candidate_count, xime_get_committed_text, xime_get_has_menu, xime_get_input,
    xime_get_option, xime_get_page_candidate, xime_get_page_candidate_count, xime_get_schema_id,
    xime_get_schema_list, xime_get_schema_name, xime_get_schema_string, xime_get_user_config_bool,
    xime_get_user_config_string, xime_get_version, xime_import_user_dict, xime_initialize,
    xime_load_user_dict, xime_lookup_bulk, xime_page_down, xime_page_up, xime_process_key,
    xime_read_user_dict_text, xime_select_candidate, xime_set_input, xime_set_option,
    xime_set_page_size, xime_set_user_config_string, xime_switch_schema, xime_sync_user_data,
    xime_sync_user_dict,
};

#[test]
fn version_is_exposed() {
    let version = unsafe { CStr::from_ptr(xime_get_version()) };
    assert_eq!(version.to_str().unwrap(), "0.1.0");
}

#[test]
fn session_lifecycle_and_input() {
    let session = xime_create_session();
    assert!(!session.is_null());
    assert_eq!(unsafe { xime_get_candidate_count(session) }, 0);
    let input = CString::new("nihao").unwrap();
    assert!(unsafe { xime_set_input(session, input.as_ptr()) });
    assert_eq!(unsafe { xime_get_candidate_count(session) }, 0);
    let text = unsafe { xime_get_candidate(session, 0) };
    assert!(text.is_null());
    unsafe { xime_free_string(text) };
    assert!(unsafe { xime_destroy_session(session) });
    assert!(!unsafe { xime_destroy_session(std::ptr::null_mut()) });
}

#[test]
fn null_inputs_are_rejected() {
    assert!(!unsafe { xime_destroy_session(std::ptr::null_mut()) });
    assert!(!unsafe { xime_set_input(std::ptr::null_mut(), std::ptr::null()) });
    assert_eq!(unsafe { xime_get_candidate_count(std::ptr::null_mut()) }, 0);
    assert!(unsafe { xime_get_candidate(std::ptr::null_mut(), 0) }.is_null());
}

#[test]
fn session_is_usable_across_threads() {
    let session = xime_create_session();
    assert!(!session.is_null());
    let address = session as usize;
    let handle = std::thread::spawn(move || {
        let session = address as *mut api::c_api::XimeSession;
        let input = CString::new("ni").unwrap();
        assert!(unsafe { xime_set_input(session, input.as_ptr()) });
        assert_eq!(unsafe { xime_get_candidate_count(session) }, 0);
        session as usize
    });
    let address = handle.join().unwrap();
    let session = address as *mut api::c_api::XimeSession;
    assert!(unsafe { xime_destroy_session(session) });
}

#[test]
fn input_process_and_commit_roundtrip() {
    let _guard = OPTION_LOCK.lock().unwrap();
    unsafe {
        let option = CString::new("ascii_mode").unwrap();
        xime_set_option(option.as_ptr(), false);
        let session = xime_create_session();
        assert!(!session.is_null());
        assert!(xime_process_key(session, u32::from(b'n'), 0));
        assert!(xime_process_key(session, u32::from(b'i'), 0));
        let input = xime_get_input(session);
        assert_eq!(std::ffi::CStr::from_ptr(input).to_str().unwrap(), "ni");
        xime_free_string(input);
        let committed = xime_commit(session);
        assert_eq!(std::ffi::CStr::from_ptr(committed).to_str().unwrap(), "ni");
        xime_free_string(committed);
        assert!(!xime_get_has_menu(session));
        assert!(xime_destroy_session(session));
    }
}

#[test]
fn schema_and_paging_entrypoints() {
    unsafe {
        let session = xime_create_session();
        assert!(xime_set_page_size(session, 5));
        assert!(!xime_page_up(session));
        assert!(!xime_page_down(session));
        let schema = xime_get_schema_id(session);
        assert_eq!(std::ffi::CStr::from_ptr(schema).to_str().unwrap(), "");
        xime_free_string(schema);
        assert!(xime_destroy_session(session));
    }
}

#[test]
fn options_roundtrip_through_c_abi() {
    let _guard = OPTION_LOCK.lock().unwrap();
    unsafe {
        let name = CString::new("ascii_mode").unwrap();
        assert!(!xime_get_option(name.as_ptr()));
        xime_set_option(name.as_ptr(), true);
        assert!(xime_get_option(name.as_ptr()));
        let session = xime_create_session();
        let schema = xime_get_schema_name(session);
        assert_eq!(CStr::from_ptr(schema).to_str().unwrap(), "");
        xime_free_string(schema);
        assert!(xime_destroy_session(session));
        // 恢复默认，避免污染后续用例。
        xime_set_option(name.as_ptr(), false);
    }
}

#[test]
fn select_candidate_on_empty_menu_returns_false() {
    unsafe {
        let session = xime_create_session();
        assert!(!xime_select_candidate(session, 0));
        assert!(xime_destroy_session(session));
    }
}

#[test]
fn page_and_committed_text_entrypoints() {
    let _guard = OPTION_LOCK.lock().unwrap();
    unsafe {
        // 前序测试可能打开了全局 ascii_mode；本用例要求中文组合。
        let option = CString::new("ascii_mode").unwrap();
        xime_set_option(option.as_ptr(), false);
        let session = xime_create_session();
        assert_eq!(xime_get_page_candidate_count(session), 0);
        assert!(xime_get_page_candidate(session, 0).is_null());
        assert!(xime_process_key(session, u32::from(b'a'), 0));
        let committed = xime_commit(session);
        assert!(!committed.is_null());
        assert_eq!(CStr::from_ptr(committed).to_str().unwrap(), "a");
        xime_free_string(committed);
        let text = xime_get_committed_text(session);
        assert!(!text.is_null());
        assert_eq!(CStr::from_ptr(text).to_str().unwrap(), "a");
        xime_free_string(text);
        assert!(xime_destroy_session(session));
    }
}

#[test]
fn initialize_and_user_config_entrypoints() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-init-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        assert!(xime_initialize(dir_text.as_ptr(), dir_text.as_ptr()));
        assert!(xime_deploy());
        let key = CString::new("smoke").unwrap();
        let value = CString::new("ok").unwrap();
        assert!(xime_set_user_config_string(key.as_ptr(), value.as_ptr()));
        let stored = xime_get_user_config_string(key.as_ptr());
        assert_eq!(CStr::from_ptr(stored).to_str().unwrap(), "ok");
        xime_free_string(stored);
        assert_eq!(xime_get_user_config_bool(key.as_ptr()), -1);
        assert!(xime_sync_user_data());
        assert!(dir.join("xime_user_config.txt").is_file());
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn user_dict_and_schema_string_entrypoints() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-schema-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xime.schema.yaml"),
            "schema:\n  schema_id: xime\n  name: Xime\n",
        )
        .unwrap();
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        assert!(xime_initialize(dir_text.as_ptr(), dir_text.as_ptr()));
        let schema_id = CString::new("xime").unwrap();
        let key = CString::new("schema/name").unwrap();
        let value = xime_get_schema_string(schema_id.as_ptr(), key.as_ptr());
        assert_eq!(CStr::from_ptr(value).to_str().unwrap(), "Xime");
        xime_free_string(value);
        let dict_name = CString::new("smoke").unwrap();
        let text = xime_read_user_dict_text(dict_name.as_ptr());
        assert_eq!(CStr::from_ptr(text).to_str().unwrap(), "");
        xime_free_string(text);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn available_schemas_are_reported() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-schemas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("xime.schema.yaml"), "schema:\n  schema_id: xime\n").unwrap();
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        assert!(xime_initialize(dir_text.as_ptr(), dir_text.as_ptr()));
        let schemas = xime_get_available_schemas();
        assert_eq!(CStr::from_ptr(schemas).to_str().unwrap(), "xime");
        xime_free_string(schemas);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn c_abi_deploys_switches_and_queries_candidates() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xime.schema.yaml"),
            "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("test.dict.yaml"),
            "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
        )
        .unwrap();
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        assert!(xime_initialize(dir_text.as_ptr(), dir_text.as_ptr()));
        assert!(xime_deploy());
        let session = xime_create_session();
        let schema = CString::new("xime").unwrap();
        assert!(xime_switch_schema(session, schema.as_ptr()));
        let input = CString::new("ni").unwrap();
        assert!(xime_set_input(session, input.as_ptr()));
        assert_eq!(xime_get_candidate_count(session), 1);
        let candidate = xime_get_candidate(session, 0);
        assert_eq!(CStr::from_ptr(candidate).to_str().unwrap(), "你");
        xime_free_string(candidate);
        assert!(xime_delete_candidate(session, 0));
        assert_eq!(xime_get_candidate_count(session), 0);
        assert!(xime_destroy_session(session));
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn schema_list_is_newline_joined() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-schema-list-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xime.schema.yaml"),
            "schema:\n  schema_id: xime\n  dependencies:\n    - base\n    - extra\n",
        )
        .unwrap();
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        assert!(xime_initialize(dir_text.as_ptr(), dir_text.as_ptr()));
        let schema = CString::new("xime").unwrap();
        let key = CString::new("schema/dependencies").unwrap();
        let list = xime_get_schema_list(schema.as_ptr(), key.as_ptr());
        assert_eq!(CStr::from_ptr(list).to_str().unwrap(), "base\nextra");
        xime_free_string(list);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn user_dict_leveldb_c_abi_roundtrip() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-userdb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = dir.join("user.txt");
        std::fs::write(&text, "ni \t你\tc=1 d=1 t=1\n").unwrap();
        let name = CString::new("test").unwrap();
        let text_path = CString::new(text.to_str().unwrap()).unwrap();
        assert_eq!(xime_import_user_dict(name.as_ptr(), text_path.as_ptr()), 1);
        let db_path = CString::new(dir.join("test.userdb").to_str().unwrap()).unwrap();
        assert!(xime_sync_user_dict(name.as_ptr(), db_path.as_ptr()));
        assert_eq!(xime_load_user_dict(name.as_ptr(), db_path.as_ptr()), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn schema_string_applies_custom_patch() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-patch-schema-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xime.schema.yaml"),
            "schema:\n  schema_id: xime\n  name: Base\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("xime.custom.yaml"),
            "patch:\n  schema/name: Patched\n",
        )
        .unwrap();
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        assert!(xime_initialize(dir_text.as_ptr(), dir_text.as_ptr()));
        let schema = CString::new("xime").unwrap();
        let key = CString::new("schema/name").unwrap();
        let value = xime_get_schema_string(schema.as_ptr(), key.as_ptr());
        assert_eq!(CStr::from_ptr(value).to_str().unwrap(), "Patched");
        xime_free_string(value);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn lookup_bulk_returns_candidates_without_composition() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-lookup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xime.schema.yaml"),
            "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("test.dict.yaml"),
            "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
        )
        .unwrap();
        dict::dictionary::DictCompiler::compile(
            &[&dir.join("test.dict.yaml")],
            &dir.join("test.table.bin"),
            &dir.join("test.prism.bin"),
        )
        .unwrap();
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        assert!(xime_initialize(dir_text.as_ptr(), dir_text.as_ptr()));
        let session = xime_create_session();
        let schema = CString::new("xime").unwrap();
        assert!(xime_switch_schema(session, schema.as_ptr()));
        let input = CString::new("ni").unwrap();
        let bulk = xime_lookup_bulk(session, input.as_ptr());
        assert_eq!(CStr::from_ptr(bulk).to_str().unwrap(), "你");
        xime_free_string(bulk);
        assert_eq!(
            CStr::from_ptr(xime_get_input(session)).to_str().unwrap(),
            ""
        );
        assert!(xime_destroy_session(session));
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn deploys_single_schema() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-c-deploy-one-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xime.schema.yaml"),
            "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("test.dict.yaml"),
            "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
        )
        .unwrap();
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        assert!(xime_initialize(dir_text.as_ptr(), dir_text.as_ptr()));
        let schema = CString::new("xime").unwrap();
        assert!(xime_deploy_schema(schema.as_ptr()));
        assert!(dir.join("test.table.bin").is_file());
        assert!(dir.join("test.prism.bin").is_file());
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn versioned_api_table_end_to_end() {
    let _guard = INIT_LOCK.lock().unwrap();
    unsafe {
        let dir = std::env::temp_dir().join(format!("xime-table-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("xime.schema.yaml"),
            "schema:\n  schema_id: xime\n  name: Xime\nengine:\n  filters:\n    - uniquifier\ntranslator:\n  dictionary: test\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("test.dict.yaml"),
            "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
        )
        .unwrap();
        std::fs::write(dir.join("default.yaml"), "schema_list:\n  - schema: xime\n").unwrap();

        let table = &*api::c_api_table::xime_get_api();
        assert!(table.data_size > 0);
        let dir_text = CString::new(dir.to_str().unwrap()).unwrap();
        let mut traits: api::c_api_table::XimeTraits = std::mem::zeroed();
        traits.data_size = std::mem::size_of::<api::c_api_table::XimeTraits>() as i32
            - std::mem::size_of::<i32>() as i32;
        traits.user_data_dir = dir_text.as_ptr();
        traits.shared_data_dir = dir_text.as_ptr();
        (table.initialize.unwrap())(&mut traits);
        assert_eq!((table.deploy.unwrap())(), 1);

        let session = (table.create_session.unwrap())();
        assert_ne!(session, 0);
        assert_eq!((table.find_session.unwrap())(session), 1);
        let schema = CString::new("xime").unwrap();
        assert_eq!((table.select_schema.unwrap())(session, schema.as_ptr()), 1);

        let input = CString::new("ni").unwrap();
        assert_eq!((table.set_input.unwrap())(session, input.as_ptr()), 1);
        let mut context: api::c_api_table::XimeContext = std::mem::zeroed();
        context.data_size = std::mem::size_of::<api::c_api_table::XimeContext>() as i32
            - std::mem::size_of::<i32>() as i32;
        assert_eq!((table.get_context.unwrap())(session, &mut context), 1);
        assert_eq!(context.menu.num_candidates, 1);
        let candidate = CStr::from_ptr((*context.menu.candidates).text)
            .to_str()
            .unwrap();
        assert_eq!(candidate, "你");
        (table.free_context.unwrap())(&mut context);

        let mut status: api::c_api_table::XimeStatus = std::mem::zeroed();
        status.data_size = std::mem::size_of::<api::c_api_table::XimeStatus>() as i32
            - std::mem::size_of::<i32>() as i32;
        assert_eq!((table.get_status.unwrap())(session, &mut status), 1);
        assert_eq!(CStr::from_ptr(status.schema_id).to_str().unwrap(), "xime");
        (table.free_status.unwrap())(&mut status);

        // schema_open 修改进入共享 ConfigData，后续切方案重建可见。
        let mut schema_config: api::c_api_table::XimeConfig = std::mem::zeroed();
        let schema_id = CString::new("xime").unwrap();
        assert_eq!(
            (table.schema_open.unwrap())(schema_id.as_ptr(), &mut schema_config),
            1
        );
        assert_eq!(
            (table.config_set_int.unwrap())(&mut schema_config, c"menu/page_size".as_ptr(), 7,),
            1
        );
        assert_eq!((table.config_close.unwrap())(&mut schema_config), 1);
        assert_eq!(
            (table.select_schema.unwrap())(session, schema_id.as_ptr()),
            1
        );
        let mut context2: api::c_api_table::XimeContext = std::mem::zeroed();
        context2.data_size = std::mem::size_of::<api::c_api_table::XimeContext>() as i32
            - std::mem::size_of::<i32>() as i32;
        let input2 = CString::new("ni").unwrap();
        assert_eq!((table.set_input.unwrap())(session, input2.as_ptr()), 1);
        assert_eq!((table.get_context.unwrap())(session, &mut context2), 1);
        assert_eq!(context2.menu.page_size, 7);
        (table.free_context.unwrap())(&mut context2);

        assert_eq!((table.commit_composition.unwrap())(session), 1);
        let mut commit: api::c_api_table::XimeCommit = std::mem::zeroed();
        commit.data_size = std::mem::size_of::<api::c_api_table::XimeCommit>() as i32
            - std::mem::size_of::<i32>() as i32;
        assert_eq!((table.get_commit.unwrap())(session, &mut commit), 1);
        assert_eq!(CStr::from_ptr(commit.text).to_str().unwrap(), "ni");
        (table.free_commit.unwrap())(&mut commit);
        assert_eq!((table.destroy_session.unwrap())(session), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn versioned_api_config_iterators_and_items() {
    unsafe {
        let table = &*api::c_api_table::xime_get_api();
        let mut config: api::c_api_table::XimeConfig = std::mem::zeroed();
        assert_eq!((table.config_init.unwrap())(&mut config), 1);
        let schema = CString::new("schema").unwrap();
        assert_eq!(
            (table.config_create_map.unwrap())(&mut config, schema.as_ptr()),
            1
        );
        let name_key = CString::new("schema/name").unwrap();
        let name = CString::new("Xime").unwrap();
        assert_eq!(
            (table.config_set_string.unwrap())(&mut config, name_key.as_ptr(), name.as_ptr()),
            1
        );
        let found = (table.config_get_cstring.unwrap())(&mut config, name_key.as_ptr());
        assert_eq!(CStr::from_ptr(found).to_str().unwrap(), "Xime");

        let mut iterator: api::c_api_table::XimeConfigIterator = std::mem::zeroed();
        assert_eq!(
            (table.config_begin_map.unwrap())(&mut iterator, &mut config, schema.as_ptr()),
            1
        );
        assert_eq!((table.config_next.unwrap())(&mut iterator), 1);
        assert_eq!(CStr::from_ptr(iterator.key).to_str().unwrap(), "name");
        assert_eq!((table.config_next.unwrap())(&mut iterator), 0);
        (table.config_end.unwrap())(&mut iterator);

        let mut child: api::c_api_table::XimeConfig = std::mem::zeroed();
        assert_eq!(
            (table.config_get_item.unwrap())(&mut config, name_key.as_ptr(), &mut child),
            1
        );
        let child_key = CString::new("").unwrap();
        let value = (table.config_get_cstring.unwrap())(&mut child, child_key.as_ptr());
        assert_eq!(CStr::from_ptr(value).to_str().unwrap(), "Xime");
        assert_eq!((table.config_close.unwrap())(&mut child), 1);
        assert_eq!((table.config_close.unwrap())(&mut config), 1);
    }
}
