//! W2.7-S：Switcher（方案选单）与 `user.yaml` 持久化回归。

use std::path::Path;

fn press(api: &mut api::XimeApi, id: u64, repr: &str) -> bool {
    let mut key = engine::key_event::KeyEvent::new(0, 0);
    assert!(key.parse(repr), "按键解析失败: {repr}");
    api.process_key(id, key.keycode(), key.modifier())
}

fn write_schema(dir: &Path, id: &str, name: &str, switches: &str) {
    std::fs::write(
        dir.join(format!("{id}.schema.yaml")),
        format!("schema:\n  schema_id: {id}\n  name: {name}\nswitches:\n{switches}"),
    )
    .unwrap();
}

const DEFAULT_SWITCHES: &str = "  - name: ascii_mode\n    reset: 0\n    states: [中文, 英文]\n  - name: full_shape\n    states: [半角, 全角]\n";

fn write_fixture(dir: &Path, fix_order: bool, fold_options: bool) {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    write_schema(dir, "minimal", "最小方案", DEFAULT_SWITCHES);
    write_schema(dir, "alt", "备选方案", DEFAULT_SWITCHES);
    write_schema(dir, "third", "第三方案", DEFAULT_SWITCHES);
    let mut default = String::from(
        "config_version: '1'\nschema_list:\n  - schema: minimal\n  - schema: alt\n  - schema: third\nmenu:\n  page_size: 5\nswitcher:\n  caption: \"[方案選單]\"\n  hotkeys:\n    - F4\n  save_options:\n    - ascii_mode\n    - full_shape\n  option_list_separator: \" / \"\n",
    );
    default.push_str(&format!("  fold_options: {fold_options}\n"));
    if fix_order {
        default.push_str("  fix_schema_list_order: true\n");
    }
    std::fs::write(dir.join("default.yaml"), default).unwrap();
}

#[test]
fn switcher_opens_unfolds_and_toggles_option() {
    let dir = std::env::temp_dir().join(format!("xime-w27-sw-open-{}", std::process::id()));
    write_fixture(&dir, false, true);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "minimal"));

    // F4 唤出方案选单：默认 Schema、提示段、折叠摘要。
    assert!(press(&mut api, id, "F4"));
    let status = api.get_status(id).unwrap();
    assert_eq!(status.schema_id, ".default");
    assert!(status.is_composing);
    let context = api.get_context(id).unwrap();
    assert_eq!(context.preedit, "[方案選單]");
    assert_eq!(context.candidates[0], "最小方案");
    assert_eq!(context.candidates[1], "中文 / 半角");

    // 数字 2 选中折叠摘要：展开为各开关。
    assert!(press(&mut api, id, "2"));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates[0], "最小方案");
    assert_eq!(context.candidates[1], "中文");
    assert_eq!(context.candidate_comments[1], "→ 英文");
    assert_eq!(context.candidates[2], "半角");
    assert_eq!(context.candidate_comments[2], "→ 全角");
    assert_eq!(api.get_status(id).unwrap().schema_id, ".default");

    // 数字 3 选中「半角」：切换 full_shape 并退出选单。
    assert!(press(&mut api, id, "3"));
    assert_eq!(api.get_status(id).unwrap().schema_id, "minimal");
    let restored = api
        .session(id)
        .unwrap()
        .engine()
        .context()
        .get_option("full_shape");
    assert!(restored, "选中「半角」应把 full_shape 切到开");
    let user_yaml = std::fs::read_to_string(dir.join("user.yaml")).unwrap();
    assert!(
        user_yaml.contains("full_shape"),
        "save_options 中的开关应落盘 user.yaml: {user_yaml}"
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switcher_restores_saved_options_on_new_session() {
    let dir = std::env::temp_dir().join(format!("xime-w27-sw-restore-{}", std::process::id()));
    write_fixture(&dir, false, true);
    std::fs::write(
        dir.join("user.yaml"),
        "var:\n  option:\n    full_shape: true\n",
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "minimal"));
    // 引擎创建时 `RestoreSavedOptions` 把 `var/option/full_shape` 读回上下文。
    assert!(
        api.session(id)
            .unwrap()
            .engine()
            .context()
            .get_option("full_shape")
    );

    // 折叠摘要反映恢复后的状态。
    assert!(press(&mut api, id, "F4"));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates[1], "中文 / 全角");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switcher_recency_order_and_fix_schema_list_order() {
    let preseed = "var:\n  schema_access_time:\n    alt: 2000\n    third: 3000\n";

    // fix_schema_list_order 未开：其余方案按访问时间倒序（third 3000 → alt 2000）。
    let dir = std::env::temp_dir().join(format!("xime-w27-sw-recency-{}", std::process::id()));
    write_fixture(&dir, false, false);
    std::fs::write(dir.join("user.yaml"), preseed).unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "minimal"));
    assert!(press(&mut api, id, "F4"));
    let context = api.get_context(id).unwrap();
    // 折叠关闭：开关候选紧跟当前方案，之后才是按访问时间倒序的方案列表。
    assert_eq!(&context.candidates[1..3], ["中文", "半角"]);
    assert_eq!(&context.candidates[3..5], ["第三方案", "备选方案"]);
    let _ = std::fs::remove_dir_all(&dir);

    // fix_schema_list_order 打开：忽略访问时间，按 schema_list 原序。
    let dir = std::env::temp_dir().join(format!("xime-w27-sw-fix-{}", std::process::id()));
    write_fixture(&dir, true, false);
    std::fs::write(dir.join("user.yaml"), preseed).unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "minimal"));
    assert!(press(&mut api, id, "F4"));
    let context = api.get_context(id).unwrap();
    assert_eq!(&context.candidates[1..3], ["中文", "半角"]);
    assert_eq!(&context.candidates[3..5], ["备选方案", "第三方案"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn switcher_escape_closes_and_selecting_schema_switches() {
    let dir = std::env::temp_dir().join(format!("xime-w27-sw-select-{}", std::process::id()));
    write_fixture(&dir, false, false);
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "minimal"));

    assert!(press(&mut api, id, "F4"));
    assert!(press(&mut api, id, "Escape"));
    assert_eq!(api.get_status(id).unwrap().schema_id, "minimal");

    // 重新打开并选择「备选方案」（折叠关闭：下标 3 = 数字 4）：切换方案并写入 user.yaml。
    assert!(press(&mut api, id, "F4"));
    assert!(press(&mut api, id, "Down"));
    assert_eq!(api.get_context(id).unwrap().highlighted_candidate, 1);
    assert!(press(&mut api, id, "4"));
    assert_eq!(api.get_status(id).unwrap().schema_id, "alt");
    let user_yaml = std::fs::read_to_string(dir.join("user.yaml")).unwrap();
    assert!(user_yaml.contains("alt"), "应记录上次方案: {user_yaml}");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switcher_radio_group_normalizes_and_marks_selected() {
    let dir = std::env::temp_dir().join(format!("xime-w27-sw-radio-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_schema(
        &dir,
        "radio",
        "单选方案",
        "  - options: [zh, en]\n    states: [中文, 英文]\n    abbrev: [中, 英]\n",
    );
    std::fs::write(
        dir.join("default.yaml"),
        "config_version: '1'\nschema_list:\n  - schema: radio\nmenu:\n  page_size: 5\nswitcher:\n  caption: \"[方案選單]\"\n  hotkeys:\n    - F4\n",
    )
    .unwrap();

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "radio"));
    assert!(press(&mut api, id, "F4"));
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates[0], "单选方案");
    assert_eq!(context.candidates[1], "中文");
    assert_eq!(context.candidate_comments[1], " ✓");
    assert_eq!(context.candidates[2], "英文");
    assert!(api.session(id).unwrap().engine().context().get_option("zh"));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn default_schema_restores_previous_or_schema_list_first() {
    let dir = std::env::temp_dir().join(format!("xime-w27-default-{}", std::process::id()));
    write_fixture(&dir, false, true);
    std::fs::write(
        dir.join("user.yaml"),
        "var:\n  previously_selected_schema: alt\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, ".default"));
    assert_eq!(api.get_status(id).unwrap().schema_id, "alt");

    write_fixture(&dir, true, true);
    std::fs::write(
        dir.join("user.yaml"),
        "var:\n  previously_selected_schema: alt\n",
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, ".default"));
    assert_eq!(api.get_status(id).unwrap().schema_id, "minimal");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switcher_alternative_select_keys_replace_digits() {
    let dir = std::env::temp_dir().join(format!("xime-w27-alt-{}", std::process::id()));
    write_fixture(&dir, false, true);
    let default_path = dir.join("default.yaml");
    let default = std::fs::read_to_string(&default_path).unwrap();
    std::fs::write(
        &default_path,
        default.replace(
            "menu:\n  page_size: 5\n",
            "menu:\n  page_size: 5\n  alternative_select_keys: \"asdf\"\n",
        ),
    )
    .unwrap();
    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "minimal"));
    assert!(press(&mut api, id, "F4"));
    // alternative_select_keys 非空时数字不再作为选择键。
    assert!(press(&mut api, id, "2"));
    assert_eq!(api.get_status(id).unwrap().schema_id, ".default");
    // "asdf" 中 f 的下标为 3 → 折叠菜单第 4 项 "third"。
    assert!(press(&mut api, id, "f"));
    assert_eq!(api.get_status(id).unwrap().schema_id, "third");
    let _ = std::fs::remove_dir_all(dir);
}
