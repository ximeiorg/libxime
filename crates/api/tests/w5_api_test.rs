//! W5 C API / 配置 / 维护 / Levers 行为回归。

use std::ffi::{CStr, CString, c_char};
use std::sync::Mutex;

use api::c_api_table::{
    XimeApiTable, XimeCandidateListIterator, XimeCandidatePreview, XimeCommit, XimeConfig,
    XimeConfigIterator, XimeContext, XimeStatus, XimeTraits, xime_get_api,
};

static LOCK: Mutex<()> = Mutex::new(());

fn table() -> &'static XimeApiTable {
    unsafe { &*xime_get_api() }
}

fn text(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().unwrap().to_string()
}

struct Fixture {
    root: std::path::PathBuf,
    user: std::path::PathBuf,
    shared: std::path::PathBuf,
    staging: std::path::PathBuf,
}

fn write_dict(dir: &std::path::Path, name: &str, entries: &str) {
    let dict_yaml = dir.join(format!("{name}.dict.yaml"));
    std::fs::write(
        &dict_yaml,
        format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n{entries}"),
    )
    .unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join(format!("{name}.table.bin")),
        &dir.join(format!("{name}.prism.bin")),
    )
    .unwrap();
}

fn apply_traits(dirs: &Fixture) {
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
        app_name: c"xime-test".as_ptr(),
        modules: std::ptr::null(),
        min_log_level: 0,
        log_dir: std::ptr::null(),
        prebuilt_data_dir: staging.as_ptr(),
        staging_dir: staging.as_ptr(),
    };
    unsafe {
        let t = table();
        (t.setup.unwrap())(&mut traits);
    }
}

fn fixture(tag: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("xime-w5-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dirs = Fixture {
        root: root.clone(),
        user: root.join("user"),
        shared: root.join("shared"),
        staging: root.join("build"),
    };
    for dir in [&dirs.user, &dirs.shared, &dirs.staging] {
        std::fs::create_dir_all(dir).unwrap();
    }
    apply_traits(&dirs);
    dirs
}

fn basic_schema(user: &std::path::Path, extra: &str) {
    std::fs::write(
        user.join("xime.schema.yaml"),
        format!(
            "schema:\n  schema_id: xime\n  name: Xime\ntranslator:\n  dictionary: test\n{extra}"
        ),
    )
    .unwrap();
}

fn create_session() -> usize {
    unsafe { (table().create_session.unwrap())() }
}

fn destroy_session(session: usize) -> bool {
    unsafe { (table().destroy_session.unwrap())(session) != 0 }
}

fn select_schema(session: usize, schema: &str) -> bool {
    let schema = CString::new(schema).unwrap();
    unsafe { (table().select_schema.unwrap())(session, schema.as_ptr()) != 0 }
}

fn set_input(session: usize, input: &str) -> bool {
    let input = CString::new(input).unwrap();
    unsafe { (table().set_input.unwrap())(session, input.as_ptr()) != 0 }
}

fn read_commit(session: usize) -> Option<String> {
    let mut commit: XimeCommit = unsafe { std::mem::zeroed() };
    commit.data_size = std::mem::size_of::<XimeCommit>() as i32 - std::mem::size_of::<i32>() as i32;
    let ok = unsafe { (table().get_commit.unwrap())(session, &mut commit) };
    if ok == 0 {
        return None;
    }
    let value = text(commit.text);
    unsafe {
        (table().free_commit.unwrap())(&mut commit);
    }
    Some(value)
}

#[test]
fn w5_1_session_state_isolation() {
    let _guard = LOCK.lock().unwrap();
    let dirs = fixture("w51");
    basic_schema(&dirs.user, "");
    write_dict(&dirs.user, "test", "你\tni\t10\n");
    let a = create_session();
    let b = create_session();
    assert_ne!(a, 0);
    assert_ne!(b, 0);
    assert_eq!(unsafe { (table().find_session.unwrap())(a) }, 1);
    assert_eq!(unsafe { (table().find_session.unwrap())(0) }, 0);
    assert!(select_schema(a, "xime"));
    assert!(select_schema(b, "xime"));
    assert!(set_input(a, "ni"));

    let input_a = unsafe { (table().get_input.unwrap())(a) };
    assert_eq!(text(input_a), "ni");
    let input_b = unsafe { (table().get_input.unwrap())(b) };
    assert_eq!(text(input_b), "");
    let input_a_live = unsafe { (table().get_input.unwrap())(a) };
    assert_eq!(text(input_a_live), "ni");

    let ascii = CString::new("ascii_mode").unwrap();
    unsafe { (table().set_option.unwrap())(a, ascii.as_ptr(), 1) };
    assert_eq!(
        unsafe { (table().get_option.unwrap())(a, ascii.as_ptr()) },
        1
    );
    assert_eq!(
        unsafe { (table().get_option.unwrap())(b, ascii.as_ptr()) },
        0
    );
    let mut status_a: XimeStatus = unsafe { std::mem::zeroed() };
    status_a.data_size =
        std::mem::size_of::<XimeStatus>() as i32 - std::mem::size_of::<i32>() as i32;
    let mut status_b: XimeStatus = unsafe { std::mem::zeroed() };
    status_b.data_size =
        std::mem::size_of::<XimeStatus>() as i32 - std::mem::size_of::<i32>() as i32;
    assert_eq!(
        unsafe { (table().get_status.unwrap())(a, &mut status_a) },
        1
    );
    assert_eq!(
        unsafe { (table().get_status.unwrap())(b, &mut status_b) },
        1
    );
    assert_eq!(status_a.is_ascii_mode, 1);
    assert_eq!(status_a.is_composing, 1);
    assert_eq!(status_b.is_ascii_mode, 0);
    assert_eq!(status_b.is_composing, 0);
    unsafe {
        (table().free_status.unwrap())(&mut status_a);
        (table().free_status.unwrap())(&mut status_b);
    }

    let prop = CString::new("working").unwrap();
    let value = CString::new("a-only").unwrap();
    unsafe { (table().set_property.unwrap())(a, prop.as_ptr(), value.as_ptr()) };
    let mut buffer = [0i8; 32];
    assert_eq!(
        unsafe {
            (table().get_property.unwrap())(a, prop.as_ptr(), buffer.as_mut_ptr(), buffer.len())
        },
        1
    );
    assert_eq!(text(buffer.as_ptr()), "a-only");
    assert_eq!(
        unsafe {
            (table().get_property.unwrap())(b, prop.as_ptr(), buffer.as_mut_ptr(), buffer.len())
        },
        0
    );

    // 选项写回只影响目标会话。
    unsafe { (table().set_option.unwrap())(a, ascii.as_ptr(), 0) };
    unsafe { (table().set_option.unwrap())(b, ascii.as_ptr(), 1) };
    assert_eq!(
        unsafe { (table().get_option.unwrap())(a, ascii.as_ptr()) },
        0
    );
    assert_eq!(
        unsafe { (table().get_option.unwrap())(b, ascii.as_ptr()) },
        1
    );

    // 会话级页大小合并（Rust API 路径）。
    let mut direct = api::XimeApi::new();
    direct.set_data_dir(&dirs.user);
    let s1 = direct.create_session();
    let s2 = direct.create_session();
    assert!(direct.switch_schema(s1, "xime"));
    assert!(direct.switch_schema(s2, "xime"));
    direct.set_page_size(s1, 9);
    assert_eq!(direct.page_size(s1), Some(9));
    assert_eq!(direct.page_size(s2), Some(5));

    unsafe { (table().cleanup_all_sessions.unwrap())() };
    assert_eq!(unsafe { (table().find_session.unwrap())(a) }, 0);
    assert_eq!(unsafe { (table().find_session.unwrap())(b) }, 0);
    let _ = std::fs::remove_dir_all(&dirs.root);
}

#[test]
fn w5_2_commit_queue_and_semantics() {
    let _guard = LOCK.lock().unwrap();
    let dirs = fixture("w52");
    basic_schema(&dirs.user, "");
    write_dict(&dirs.user, "test", "你\tni\t10\n尼\tni\t1\n");
    let session = create_session();
    assert!(select_schema(session, "xime"));
    assert!(set_input(session, "ni"));
    assert_eq!(
        unsafe { (table().select_candidate.unwrap())(session, 0) },
        1
    );
    assert_eq!(read_commit(session).as_deref(), Some("你"));
    assert_eq!(read_commit(session), None);

    // 多次上屏累积，读取即清。
    assert!(set_input(session, "ni"));
    assert_eq!(
        unsafe { (table().select_candidate.unwrap())(session, 0) },
        1
    );
    assert!(set_input(session, "ni"));
    assert_eq!(
        unsafe { (table().select_candidate.unwrap())(session, 0) },
        1
    );
    assert_eq!(read_commit(session).as_deref(), Some("你你"));
    assert_eq!(read_commit(session), None);

    // 按键路径的提交也进入队列。
    assert!(set_input(session, "ni"));
    let return_key = 0xff0d;
    assert_eq!(
        unsafe { (table().process_key.unwrap())(session, return_key, 0) },
        1
    );
    assert_eq!(read_commit(session).as_deref(), Some("ni"));

    // commit_composition 走 raw 组合提交，并由 get_commit 取走。
    assert!(set_input(session, "ni"));
    assert_eq!(unsafe { (table().commit_composition.unwrap())(session) }, 1);
    assert_eq!(read_commit(session).as_deref(), Some("ni"));
    assert_eq!(read_commit(session), None);

    // simulate_key_sequence 经按键管线产生候选并提交。
    assert_eq!(
        unsafe { (table().simulate_key_sequence.unwrap())(session, c"ni ".as_ptr()) },
        1
    );
    assert_eq!(read_commit(session).as_deref(), Some("你"));
    assert_eq!(
        unsafe { (table().simulate_key_sequence.unwrap())(session, c"{bad-key}".as_ptr()) },
        0
    );

    assert!(destroy_session(session));
    let _ = std::fs::remove_dir_all(&dirs.root);
}

#[test]
fn w5_3_context_candidates_and_keys() {
    let _guard = LOCK.lock().unwrap();
    let dirs = fixture("w53");
    std::fs::write(
        dirs.user.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  name: Xime\ntranslator:\n  dictionary: test\nmenu:\n  page_size: 3\n  alternative_select_keys: asdf\n  alternative_select_labels: [甲, 乙, 丙]\n",
    )
    .unwrap();
    write_dict(
        &dirs.user,
        "test",
        "你\tni\t100\n尼\tni\t90\n呢\tni\t80\n泥\tni\t70\n拟\tni\t60\n逆\tni\t50\n腻\tni\t40\n",
    );
    let session = create_session();
    assert!(select_schema(session, "xime"));
    assert!(set_input(session, "ni"));

    let mut context: XimeContext = unsafe { std::mem::zeroed() };
    context.data_size =
        std::mem::size_of::<XimeContext>() as i32 - std::mem::size_of::<i32>() as i32;
    assert_eq!(
        unsafe { (table().get_context.unwrap())(session, &mut context) },
        1
    );
    let preedit = text(context.composition.preedit);
    assert_eq!(preedit, "ni");
    assert_eq!(context.composition.length, preedit.len() as i32);
    assert_eq!(context.composition.cursor_pos, 2);
    assert_eq!(text(context.commit_text_preview), "ni");
    assert_eq!(context.menu.page_size, 3);
    assert_eq!(context.menu.page_no, 0);
    assert_eq!(context.menu.num_candidates, 3);
    assert!(!context.menu.select_keys.is_null());
    assert_eq!(text(context.menu.select_keys), "asdf");
    assert!(!context.select_labels.is_null());
    let labels = unsafe { std::slice::from_raw_parts(context.select_labels, 3) };
    assert_eq!(text(labels[0]), "甲");
    assert_eq!(text(labels[1]), "乙");
    assert_eq!(text(labels[2]), "丙");
    unsafe { (table().free_context.unwrap())(&mut context) };

    // 整条候选列表跨页迭代。
    let mut iter: XimeCandidateListIterator = unsafe { std::mem::zeroed() };
    assert_eq!(
        unsafe { (table().candidate_list_begin.unwrap())(session, &mut iter) },
        1
    );
    let mut all = Vec::new();
    while unsafe { (table().candidate_list_next.unwrap())(&mut iter) } == 1 {
        all.push(text(iter.candidate.text));
        assert!(iter.candidate.comment.is_null());
    }
    unsafe { (table().candidate_list_end.unwrap())(&mut iter) };
    assert_eq!(all.len(), 7);
    assert_eq!(all[0], "你");
    assert_eq!(all[6], "腻");

    let mut iter2: XimeCandidateListIterator = unsafe { std::mem::zeroed() };
    assert_eq!(
        unsafe { (table().candidate_list_from_index.unwrap())(session, &mut iter2, 2) },
        1
    );
    assert_eq!(
        unsafe { (table().candidate_list_next.unwrap())(&mut iter2) },
        1
    );
    assert_eq!(text(iter2.candidate.text), all[2]);
    unsafe { (table().candidate_list_end.unwrap())(&mut iter2) };

    // 候选预览（未选候选时选中段为原输入）。
    let mut preview: XimeCandidatePreview = unsafe { std::mem::zeroed() };
    preview.data_size =
        std::mem::size_of::<XimeCandidatePreview>() as i32 - std::mem::size_of::<i32>() as i32;
    assert_eq!(
        unsafe { (table().get_candidate_preview.unwrap())(session, &mut preview) },
        1
    );
    assert_eq!(text(preview.selected_text), "ni");
    unsafe { (table().free_candidate_preview.unwrap())(&mut preview) };

    // 空输入时没有候选列表/预览。
    assert!(set_input(session, ""));
    let mut empty_iter: XimeCandidateListIterator = unsafe { std::mem::zeroed() };
    assert_eq!(
        unsafe { (table().candidate_list_begin.unwrap())(session, &mut empty_iter) },
        0
    );
    let mut empty_preview: XimeCandidatePreview = unsafe { std::mem::zeroed() };
    empty_preview.data_size =
        std::mem::size_of::<XimeCandidatePreview>() as i32 - std::mem::size_of::<i32>() as i32;
    assert_eq!(
        unsafe { (table().get_candidate_preview.unwrap())(session, &mut empty_preview) },
        0
    );

    // state label 与 abbreviated。
    let mut direct = api::XimeApi::new();
    direct.set_data_dir(&dirs.user);
    let sid = direct.create_session();
    let schema = dirs.user.join("label.schema.yaml");
    std::fs::write(
        &schema,
        "schema:\n  schema_id: label\nswitches:\n  - name: ascii_mode\n    states: [中文, 英文]\n    abbrev: [中, 英]\n  - options: [simplification, traditional]\n    states: [简, 繁]\n",
    )
    .unwrap();
    assert!(direct.switch_schema(sid, "label"));
    assert_eq!(
        direct.state_label(sid, "ascii_mode", 1).as_deref(),
        Some("英文")
    );
    assert_eq!(
        direct
            .state_label_abbreviated(sid, "ascii_mode", 1, true)
            .as_deref(),
        Some("英")
    );
    assert_eq!(
        direct.state_label(sid, "traditional", 1).as_deref(),
        Some("繁")
    );
    assert_eq!(direct.state_label(sid, "traditional", 0), None);
    assert_eq!(direct.state_label(sid, "missing", 1), None);

    assert!(destroy_session(session));
    let _ = std::fs::remove_dir_all(&dirs.root);
}

#[test]
fn w5_4_maintenance_and_tasks() {
    let _guard = LOCK.lock().unwrap();
    let dirs = fixture("w54");
    basic_schema(&dirs.user, "");
    write_dict(&dirs.user, "test", "你\tni\t10\n");
    std::fs::write(
        dirs.user.join("default.yaml"),
        "config_version: '1'\nschema_list:\n  - schema: xime\n",
    )
    .unwrap();

    // 旧日志清理：只移除旧日志，保留当天文件。
    let log_dir = dirs.user.join("logs");
    std::fs::create_dir_all(&log_dir).unwrap();
    std::fs::write(log_dir.join("xime-test.old.log"), "old").unwrap();
    let today = chrono::Local::now().format("%Y%m%d").to_string();
    let today_log = log_dir.join(format!("xime-test.{today}.log"));
    std::fs::write(&today_log, "today").unwrap();
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"clean_old_log_files".as_ptr()) },
        1
    );
    assert!(!log_dir.join("xime-test.old.log").exists());
    assert!(today_log.is_file());

    // 空任务名/需参数任务不再恒 true。
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"schema_update".as_ptr()) },
        0
    );
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"config_file_update".as_ptr()) },
        0
    );
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"unknown_task".as_ptr()) },
        0
    );

    // 异步维护：启动后最终生成产物与 installation.yaml。
    assert_eq!(unsafe { (table().start_maintenance.unwrap())(1) }, 1);
    while unsafe { (table().is_maintenance_mode.unwrap())() } != 0 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    unsafe { (table().join_maintenance_thread.unwrap())() };
    assert_eq!(unsafe { (table().is_maintenance_mode.unwrap())() }, 0);
    assert!(dirs.user.join("installation.yaml").is_file());
    assert!(dirs.user.join("user.yaml").is_file());
    let installation = config::Config::load_from_file(dirs.user.join("installation.yaml")).unwrap();
    let installation_id = installation
        .get_string("installation_id")
        .expect("installation_id");
    assert!(!installation_id.is_empty());
    assert_eq!(
        installation.get_string("sync_dir").as_deref(),
        Some(dirs.user.join("sync").to_string_lossy().as_ref())
    );
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"detect_modifications".as_ptr()) },
        0
    );
    // 更新顶层 yaml 时间戳后 detect_modifications 应返回 true。
    std::thread::sleep(std::time::Duration::from_secs(1));
    std::fs::write(
        dirs.user.join("default.yaml"),
        "config_version: '2'\nschema_list:\n  - schema: xime\n",
    )
    .unwrap();
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"detect_modifications".as_ptr()) },
        1
    );

    // cleanup_trash 只移动旧垃圾，不删除有效数据与已有垃圾。
    std::fs::write(dirs.user.join("legacy.userdb.kct.old"), "x").unwrap();
    std::fs::write(dirs.user.join("keep.txt"), "keep").unwrap();
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"cleanup_trash".as_ptr()) },
        1
    );
    assert!(dirs.user.join("trash/legacy.userdb.kct.old").is_file());
    assert!(dirs.user.join("keep.txt").is_file());
    let _ = std::fs::remove_dir_all(&dirs.root);
}

#[test]
fn w5_5_config_abi_and_user_config() {
    let _guard = LOCK.lock().unwrap();
    let dirs = fixture("w55");
    let t = table();

    // 搜索回退：staging 优先，缺失时回退 prebuilt。
    std::fs::write(dirs.staging.join("base.yaml"), "name: staged\nlist: [a, b]\nmap:\n  x: 1\n  y: true\nhex: \"0x10\"\nloose: \"12abc\"\nfloat: \"3.14xyz\"\nempty: \"\"\n")
        .unwrap();
    std::fs::create_dir_all(dirs.shared.join("build")).unwrap();
    std::fs::write(
        dirs.shared.join("build").join("build.yaml"),
        "generated: prebuilt\n",
    )
    .unwrap();
    std::fs::write(dirs.staging.join("fallback.yaml"), "generated: staged\n").unwrap();
    // prebuilt=staging in fixture; use traits with distinct prebuilt below.
    let user = CString::new(dirs.user.to_string_lossy().as_ref()).unwrap();
    let shared = CString::new(dirs.shared.to_string_lossy().as_ref()).unwrap();
    let staging = CString::new(dirs.staging.to_string_lossy().as_ref()).unwrap();
    let prebuilt = CString::new(dirs.shared.join("build").to_string_lossy().as_ref()).unwrap();
    let mut traits = XimeTraits {
        data_size: std::mem::size_of::<XimeTraits>() as i32,
        shared_data_dir: shared.as_ptr(),
        user_data_dir: user.as_ptr(),
        distribution_name: c"Dist".as_ptr(),
        distribution_code_name: c"dist-code".as_ptr(),
        distribution_version: c"9.9".as_ptr(),
        app_name: c"xime-test".as_ptr(),
        modules: std::ptr::null(),
        min_log_level: 0,
        log_dir: std::ptr::null(),
        prebuilt_data_dir: prebuilt.as_ptr(),
        staging_dir: staging.as_ptr(),
    };
    unsafe { t.setup.unwrap()(&mut traits) };

    let mut config = XimeConfig {
        ptr: std::ptr::null_mut(),
    };
    assert_eq!(unsafe { t.config_init.unwrap()(&mut config) }, 1);
    assert_eq!(unsafe { t.config_init.unwrap()(&mut config) }, 0);
    assert_eq!(
        unsafe { t.config_open.unwrap()(c"base".as_ptr(), &mut config) },
        1
    );
    assert_eq!(unsafe { t.config_close.unwrap()(&mut config) }, 1);
    assert_eq!(unsafe { t.config_init.unwrap()(&mut config) }, 1);
    assert_eq!(
        unsafe { t.config_open.unwrap()(c"build".as_ptr(), &mut config) },
        1
    );
    let generated = unsafe { t.config_get_cstring.unwrap()(&mut config, c"generated".as_ptr()) };
    assert_eq!(text(generated), "prebuilt");
    assert_eq!(unsafe { t.config_close.unwrap()(&mut config) }, 1);

    // 严格标量转换与迭代器路径。
    assert_eq!(unsafe { t.config_init.unwrap()(&mut config) }, 1);
    assert_eq!(
        unsafe {
            t.config_load_string.unwrap()(
                &mut config,
                c"flag: \"true\"\nnum: \"42\"\nhex: \"0x10\"\nloose: \"12abc\"\nfloat: \"3.14xyz\"\nempty: \"\"\nlist: [a, b]\nmap:\n  key: value\n".as_ptr(),
            )
        },
        1
    );
    let mut flag = 0;
    assert_eq!(
        unsafe { t.config_get_bool.unwrap()(&mut config, c"flag".as_ptr(), &mut flag) },
        1
    );
    assert_eq!(flag, 1);
    assert_eq!(
        unsafe { t.config_get_bool.unwrap()(&mut config, c"num".as_ptr(), &mut flag) },
        0
    );
    let mut number = 0;
    assert_eq!(
        unsafe { t.config_get_int.unwrap()(&mut config, c"num".as_ptr(), &mut number) },
        1
    );
    assert_eq!(number, 42);
    assert_eq!(
        unsafe { t.config_get_int.unwrap()(&mut config, c"hex".as_ptr(), &mut number) },
        1
    );
    assert_eq!(number, 16);
    assert_eq!(
        unsafe { t.config_get_int.unwrap()(&mut config, c"loose".as_ptr(), &mut number) },
        1
    );
    assert_eq!(number, 12);
    assert_eq!(
        unsafe { t.config_get_int.unwrap()(&mut config, c"empty".as_ptr(), &mut number) },
        0
    );
    let mut float = 0.0;
    assert_eq!(
        unsafe { t.config_get_double.unwrap()(&mut config, c"float".as_ptr(), &mut float) },
        1
    );
    assert!((float - 314.0_f64 / 100.0).abs() < 1e-9);
    assert_eq!(
        unsafe { t.config_get_double.unwrap()(&mut config, c"empty".as_ptr(), &mut float) },
        0
    );

    // get_cstring 保持指针有效（多次查询互不覆盖）。
    let p1 = unsafe { t.config_get_cstring.unwrap()(&mut config, c"loose".as_ptr()) };
    let p2 = unsafe { t.config_get_cstring.unwrap()(&mut config, c"float".as_ptr()) };
    assert_eq!(text(p1), "12abc");
    assert_eq!(text(p2), "3.14xyz");
    assert_eq!(text(p1), "12abc");

    let mut iter: XimeConfigIterator = unsafe { std::mem::zeroed() };
    assert_eq!(
        unsafe { t.config_begin_list.unwrap()(&mut iter, &mut config, c"list".as_ptr()) },
        1
    );
    assert_eq!(unsafe { t.config_next.unwrap()(&mut iter) }, 1);
    assert_eq!(text(iter.key), "@0");
    assert_eq!(text(iter.path), "list/@0");
    assert_eq!(unsafe { t.config_next.unwrap()(&mut iter) }, 1);
    assert_eq!(text(iter.key), "@1");
    assert_eq!(text(iter.path), "list/@1");
    assert_eq!(unsafe { t.config_next.unwrap()(&mut iter) }, 0);
    unsafe { t.config_end.unwrap()(&mut iter) };

    assert_eq!(
        unsafe { t.config_begin_map.unwrap()(&mut iter, &mut config, c"map".as_ptr()) },
        1
    );
    assert_eq!(unsafe { t.config_next.unwrap()(&mut iter) }, 1);
    assert_eq!(text(iter.key), "key");
    assert_eq!(text(iter.path), "map/key");
    assert_eq!(unsafe { t.config_next.unwrap()(&mut iter) }, 0);
    unsafe { t.config_end.unwrap()(&mut iter) };

    // get_item 缺失返回 true 且子对象为 null；set_item(NULL) 清除。
    let mut child = XimeConfig {
        ptr: std::ptr::null_mut(),
    };
    assert_eq!(
        unsafe { t.config_get_item.unwrap()(&mut config, c"missing".as_ptr(), &mut child) },
        1
    );
    let mut value = [0i8; 16];
    assert_eq!(
        unsafe { t.config_get_string.unwrap()(&mut child, c"".as_ptr(), value.as_mut_ptr(), 16) },
        0
    );
    assert_eq!(
        unsafe {
            t.config_set_item.unwrap()(&mut config, c"nullkey".as_ptr(), std::ptr::null_mut())
        },
        1
    );
    assert_eq!(
        unsafe { t.config_get_item.unwrap()(&mut config, c"map".as_ptr(), &mut child) },
        1
    );
    let mut map_copy = XimeConfig {
        ptr: std::ptr::null_mut(),
    };
    assert_eq!(
        unsafe { t.config_get_item.unwrap()(&mut config, c"map".as_ptr(), &mut map_copy) },
        1
    );
    assert_eq!(
        unsafe { t.config_set_item.unwrap()(&mut config, c"copied".as_ptr(), &mut map_copy) },
        1
    );
    let copied = unsafe { t.config_get_cstring.unwrap()(&mut config, c"copied/key".as_ptr()) };
    assert_eq!(text(copied), "value");
    assert_eq!(unsafe { t.config_close.unwrap()(&mut child) }, 1);
    assert_eq!(unsafe { t.config_close.unwrap()(&mut map_copy) }, 1);
    assert_eq!(unsafe { t.config_close.unwrap()(&mut config) }, 1);

    // 签名格式使用部署器身份与 C ctime 风格时间。
    assert_eq!(unsafe { t.config_init.unwrap()(&mut config) }, 1);
    assert_eq!(
        unsafe { t.config_update_signature.unwrap()(&mut config, c"xime".as_ptr()) },
        1
    );
    let generator =
        unsafe { t.config_get_cstring.unwrap()(&mut config, c"signature/generator".as_ptr()) };
    assert_eq!(text(generator), "xime");
    let modified =
        unsafe { t.config_get_cstring.unwrap()(&mut config, c"signature/modified_time".as_ptr()) };
    assert!(text(modified).len() >= 24, "{}", text(modified));
    let code = unsafe {
        t.config_get_cstring.unwrap()(&mut config, c"signature/distribution_code_name".as_ptr())
    };
    assert_eq!(text(code), "dist-code");
    let version = unsafe {
        t.config_get_cstring.unwrap()(&mut config, c"signature/distribution_version".as_ptr())
    };
    assert_eq!(text(version), "9.9");
    let rime =
        unsafe { t.config_get_cstring.unwrap()(&mut config, c"signature/rime_version".as_ptr()) };
    assert_eq!(text(rime), "1.18.0");
    assert_eq!(unsafe { t.config_close.unwrap()(&mut config) }, 1);
    assert_eq!(unsafe { t.config_close.unwrap()(&mut config) }, 0);

    // user_config_open 自动保存 user.yaml（对象类型/嵌套路径）。
    assert_eq!(
        unsafe { t.user_config_open.unwrap()(c"user".as_ptr(), &mut config) },
        1
    );
    assert_eq!(
        unsafe { t.config_set_bool.unwrap()(&mut config, c"var/option/full_shape".as_ptr(), 1) },
        1
    );
    assert_eq!(
        unsafe {
            t.config_set_string.unwrap()(&mut config, c"var/mode".as_ptr(), c"fast".as_ptr())
        },
        1
    );
    assert_eq!(unsafe { t.config_close.unwrap()(&mut config) }, 1);
    let saved = config::Config::load_from_file(dirs.user.join("user.yaml")).unwrap();
    assert_eq!(saved.get_bool("var/option/full_shape"), Some(true));
    assert_eq!(saved.get_string("var/mode").as_deref(), Some("fast"));
    let _ = std::fs::remove_dir_all(&dirs.root);
}

#[test]
fn w5_7_deploy_tasks_and_user_dict_sync() {
    let _guard = LOCK.lock().unwrap();
    let dirs = fixture("w57");
    std::fs::write(
        dirs.shared.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\n  name: Xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    std::fs::write(
        dirs.shared.join("test.dict.yaml"),
        "---\nname: test\nversion: \"1\"\nsort: original\n...\n你\tni\t10\n",
    )
    .unwrap();
    std::fs::write(
        dirs.shared.join("default.yaml"),
        "config_version: '1'\nschema_list:\n  - schema: xime\n",
    )
    .unwrap();
    std::fs::write(
        dirs.user.join("default.custom.yaml"),
        "patch:\n  menu/page_size: 7\n",
    )
    .unwrap();

    // config_file_update 编译 default.yaml 到 staging（含 custom patch）。
    assert_eq!(
        unsafe {
            (table().deploy_config_file.unwrap())(
                c"default.yaml".as_ptr(),
                c"config_version".as_ptr(),
            )
        },
        1
    );
    let compiled_default =
        config::Config::load_from_file(dirs.staging.join("default.yaml")).unwrap();
    assert_eq!(compiled_default.get_int("menu/page_size"), Some(7));

    // schema_update 传入完整路径。
    let schema_path = CString::new(
        dirs.shared
            .join("xime.schema.yaml")
            .to_string_lossy()
            .as_ref(),
    )
    .unwrap();
    assert_eq!(
        unsafe { (table().deploy_schema.unwrap())(schema_path.as_ptr()) },
        1
    );
    assert!(dirs.user.join("test.table.bin").is_file());
    assert!(dirs.user.join("test.prism.bin").is_file());

    // prebuild 扫描 shared 下全部方案。
    assert_eq!(unsafe { (table().prebuild.unwrap())() }, 1);

    // backup_config_files 写到 sync/<user_id> 并包含 yaml/txt。
    std::fs::write(dirs.user.join("note.txt"), "backup").unwrap();
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"installation_update".as_ptr()) },
        1
    );
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"backup_config_files".as_ptr()) },
        1
    );
    let installation = config::Config::load_from_file(dirs.user.join("installation.yaml")).unwrap();
    let user_id = installation.get_string("installation_id").unwrap();
    let backup_dir = dirs.user.join("sync").join(&user_id);
    assert!(backup_dir.join("note.txt").is_file());
    assert!(backup_dir.join("default.custom.yaml").is_file());

    // user_dict_sync：合并其他设备快照并导出本机快照。
    let db_path = dirs.user.join("test.userdb");
    let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
        .with_name("test")
        .with_user_id(user_id.clone());
    assert!(db.open());
    let mut local = dict::user_dictionary::UserDictionary::new();
    local.import_text("ni \t你\tc=1 d=1 t=1\n");
    assert!(local.sync_to_leveldb(&mut db));
    db.close();

    let other_dir = dirs.user.join("sync").join("other-device");
    std::fs::create_dir_all(&other_dir).unwrap();
    std::fs::write(
        other_dir.join("test.userdb.txt"),
        "# Rime user dictionary\n#@/db_name\ttest\n#@/tick\t4\nni\t你\tc=2 d=2 t=2\nhao\t好\tc=1 d=1 t=1\n",
    )
    .unwrap();
    assert_eq!(
        unsafe { (table().run_task.unwrap())(c"user_dict_sync".as_ptr()) },
        1
    );
    let mut db = dict::user_db::LevelDbUserDb::new(&db_path)
        .with_name("test")
        .with_user_id(user_id.clone());
    assert!(db.open());
    let mut merged = dict::user_dictionary::UserDictionary::new();
    merged.load_from_leveldb(&mut db);
    db.close();
    let words = merged.lookup_words("ni", false);
    assert_eq!(words.first().map(|entry| entry.text.as_str()), Some("你"));
    assert_eq!(words.first().map(|entry| entry.commit_count), Some(2));
    assert!(
        merged
            .lookup_words("hao", false)
            .iter()
            .any(|e| e.text == "好")
    );
    let snapshot = std::fs::read_to_string(backup_dir.join("test.userdb.txt")).unwrap();
    assert!(snapshot.contains("#@/db_name\ttest"), "{snapshot}");
    assert!(snapshot.contains("hao \t好"), "{snapshot}");

    unsafe { (table().finalize.unwrap())() };
    let _ = std::fs::remove_dir_all(&dirs.root);
}
