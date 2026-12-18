//! W1.8 回归：空闲 Backspace 透传、ASCII 模式切换、方案切换（异步化 + 清空）。
//!
//! 口径对齐参考实现（librime 1.18.0）：
//! - `Editor::ProcessKeyEvent` 只在 `ctx->IsComposing()` 时处理键绑定，空闲
//!   Backspace 不会被编辑器消费，落到 `unhandled_key` 通路；
//! - `AsciiComposer::LoadConfig` 从方案配置读 `ascii_composer/switch_key`，
//!   方案没配时回落到 `default.yaml` 预设；两处都没有时
//!   `caps_lock_switch_style_` 保持 `Noop`，CapsLock 不被输入法消费；
//! - `AsciiComposer::ProcessCapsLock` 的新模式取 `!key_event.caps()`（宿主送
//!   的是切换前的 CapsLock 状态），不是简单翻转；
//! - `Engine::ApplySchema` 先 `context_->Clear()`（清输入与组合）再
//!   `ClearTransientOptions()`（只清 `_` 前缀），最后按 `switches[].reset`
//!   回写选项。

use std::sync::{Arc, Mutex};

const XK_CAPS_LOCK: u32 = 0xffe5;
const XK_BACKSPACE: u32 = 0xff08;
/// `crates/engine/src/key_table.rs` 的 `LOCK_MASK`（CapsLock 修饰位）。
const LOCK_MASK: i32 = 1 << 1;
/// `crates/engine/src/key_table.rs` 的 `CONTROL_MASK`。
const CONTROL_MASK: i32 = 1 << 2;

fn write_simple_dictionary(dir: &std::path::Path, name: &str, entries: &[(&str, &str)]) {
    let dict_yaml = dir.join(format!("{name}.dict.yaml"));
    let mut body = format!("---\nname: {name}\nversion: \"1\"\nsort: original\n...\n");
    for (text, code) in entries {
        body.push_str(&format!("{text}\t{code}\t10\n"));
    }
    std::fs::write(&dict_yaml, body).unwrap();
    dict::dictionary::DictCompiler::compile(
        &[&dict_yaml],
        &dir.join(format!("{name}.table.bin")),
        &dir.join(format!("{name}.prism.bin")),
    )
    .unwrap();
}

/// 收集会话里「未被处理」的按键（同 C++ `unhandled_key_notifier`）。
fn collect_unhandled_keys(api: &mut api::XimeApi, id: u64) -> Arc<Mutex<Vec<u32>>> {
    let seen: Arc<Mutex<Vec<u32>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&seen);
    let session = api.session(id).expect("session");
    session
        .engine_mut()
        .context_mut()
        .connect_unhandled_key(move |_ctx, key| {
            sink.lock().unwrap().push(key.keycode());
        });
    seen
}

// ---------------------------------------------------------------- 空闲 Backspace

#[test]
fn idle_backspace_is_not_consumed_and_reaches_unhandled_key() {
    let dir = std::env::temp_dir().join(format!("xime-w18-idle-bs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let seen = collect_unhandled_keys(&mut api, id);

    // 空闲时按 Backspace：编辑器不消费（同 C++ 只在 IsComposing 时处理绑定）。
    assert!(!api.process_key(id, XK_BACKSPACE, 0));
    assert_eq!(seen.lock().unwrap().as_slice(), [XK_BACKSPACE]);
    assert_eq!(api.get_input(id).as_deref(), Some(""));

    // 组合中按 Backspace：由编辑器消费（回退到上一个输入），不再进未处理通路。
    api.set_input(id, "ni");
    seen.lock().unwrap().clear();
    api.process_key(id, XK_BACKSPACE, 0);
    assert!(
        seen.lock().unwrap().is_empty(),
        "{:?}",
        seen.lock().unwrap()
    );

    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------- ASCII 模式切换

#[test]
fn caps_lock_switch_key_switches_to_ascii_mode() {
    let dir = std::env::temp_dir().join(format!("xime-w18-caps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 方案自己声明 `ascii_composer/switch_key`（宿主场景写在 default.yaml，
    // 由 `apply_default_preset_fallback` 回落到方案配置）。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nascii_composer:\n  switch_key:\n    Caps_Lock: clear\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    assert!(!api.get_option("ascii_mode"));

    // CapsLock 按下：新模式取 `!caps`（事件里 caps 位没置）→ 西文态。
    assert!(api.process_key(id, XK_CAPS_LOCK, 0));
    assert!(api.get_option("ascii_mode"));

    // 宿主送的是「切换前」的 CapsLock 状态：caps 位置 1 表示灯刚灭，
    // 此时回到中文态。
    api.process_key(id, XK_CAPS_LOCK, LOCK_MASK);
    assert!(!api.get_option("ascii_mode"));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn caps_lock_without_switch_key_leaves_ascii_mode_untouched() {
    let dir = std::env::temp_dir().join(format!("xime-w18-nocaps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // 方案与预设都没配 `ascii_composer/switch_key`。
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let seen = collect_unhandled_keys(&mut api, id);

    // 同 C++：没有绑定时 `caps_lock_switch_style_ == Noop`，CapsLock 不被
    // 输入法消费，落到未处理通路（系统自己切 CapsLock 灯）。
    assert!(!api.process_key(id, XK_CAPS_LOCK, 0));
    assert!(!api.get_option("ascii_mode"));
    assert_eq!(seen.lock().unwrap().as_slice(), [XK_CAPS_LOCK]);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn good_old_caps_lock_switches_mode_but_passes_key_through() {
    let dir = std::env::temp_dir().join(format!("xime-w18-oldcaps-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("xime.schema.yaml"),
        "schema:\n  schema_id: xime\nascii_composer:\n  good_old_caps_lock: true\n  switch_key:\n    Caps_Lock: clear\ntranslator:\n  dictionary: test\n",
    )
    .unwrap();
    write_simple_dictionary(&dir, "test", &[("你", "ni")]);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let seen = collect_unhandled_keys(&mut api, id);

    // `good_old_caps_lock` 下按键透传给系统（物理 CapsLock 灯照常亮），
    // 但模式切换照样发生（同 C++ `ProcessCapsLock` 末尾返回 kRejected）。
    assert!(!api.process_key(id, XK_CAPS_LOCK, 0));
    assert!(api.get_option("ascii_mode"));
    assert_eq!(seen.lock().unwrap().as_slice(), [XK_CAPS_LOCK]);

    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------- 方案切换

fn write_switch_pair(dir: &std::path::Path) {
    for (id, dict, peer) in [("xime", "test", "xime2"), ("xime2", "test2", "xime")] {
        std::fs::write(
            dir.join(format!("{id}.schema.yaml")),
            format!(
                "schema:\n  schema_id: {id}\nkey_binder:\n  bindings:\n    - {{ accept: \"Control+o\", select: \"{peer}\", when: always }}\nswitches:\n  - name: ascii_mode\n    reset: 0\n    states: [中文, 英文]\ntranslator:\n  dictionary: {dict}\n"
            ),
        )
        .unwrap();
    }
    write_simple_dictionary(dir, "test", &[("你", "ni")]);
    write_simple_dictionary(dir, "test2", &[("好", "hao")]);
}

#[test]
fn switching_schema_clears_input_and_composition() {
    let dir = std::env::temp_dir().join(format!("xime-w18-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_switch_pair(&dir);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    api.set_input(id, "ni");
    assert_eq!(api.get_input(id).as_deref(), Some("ni"));
    assert!(!api.get_context(id).unwrap().candidates.is_empty());

    // 切方案：同 C++ `Engine::ApplySchema` 的 `context_->Clear()`，
    // 输入与组合一起清掉。
    api.process_key(id, u32::from(b'o'), CONTROL_MASK);
    assert_eq!(api.get_current_schema(id).as_deref(), Some("xime2"));
    assert_eq!(api.get_input(id).as_deref(), Some(""));
    let context = api.get_context(id).unwrap();
    assert!(context.candidates.is_empty(), "{:?}", context.candidates);
    assert!(
        !api.get_status(id).unwrap().is_composing,
        "切方案后不应还在组合中"
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn switching_schema_keeps_regular_options_and_drops_transient_ones() {
    let dir = std::env::temp_dir().join(format!("xime-w18-switch-opt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_switch_pair(&dir);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));

    // 普通选项跨方案保留；`_` 前缀的临时选项被清掉
    // （同 C++ `ClearTransientOptions` 只清 `_` 开头的）。
    // 注意 `switches[].reset` 声明的选项会在切方案时被回写（`InitializeOptions`），
    //  ascii_mode 不适合拿来做「保留」断言。
    api.set_option("simplification", true);
    api.set_option("_chord_typing", true);
    assert!(api.get_option("simplification"));
    assert!(api.get_option("_chord_typing"));

    api.process_key(id, u32::from(b'o'), CONTROL_MASK);
    assert_eq!(api.get_current_schema(id).as_deref(), Some("xime2"));
    assert!(api.get_option("simplification"), "普通选项应跨方案保留");
    assert!(!api.get_option("_chord_typing"), "临时选项应被清掉");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn schema_select_binding_takes_effect_after_key_handling() {
    let dir = std::env::temp_dir().join(format!("xime-w18-switch-async-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_switch_pair(&dir);

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));

    // `select:` 绑定只登记请求，真正的切方案在按键处理收尾执行
    // （Rust 侧 `Context::request_schema_select` + facade 收尾切换）。
    api.process_key(id, u32::from(b'o'), CONTROL_MASK);
    assert_eq!(api.get_current_schema(id).as_deref(), Some("xime2"));

    // 切换后的输入走新方案的词典。
    api.set_input(id, "hao");
    let context = api.get_context(id).unwrap();
    assert_eq!(context.candidates.first().map(String::as_str), Some("好"));

    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------- ascii_composer/bindings

const XK_SLASH: u32 = 0x2f;
/// `crates/engine/src/key_table.rs` 的 `ALT_MASK`。
const ALT_MASK: i32 = 1 << 3;

/// 收集会话的 commit / update 通知次数（C++ notifier 口径）。
fn collect_commit_update_counts(api: &mut api::XimeApi, id: u64) -> Arc<Mutex<(usize, usize)>> {
    let counts: Arc<Mutex<(usize, usize)>> = Arc::default();
    let commit_sink = Arc::clone(&counts);
    let update_sink = Arc::clone(&counts);
    let session = api.session(id).expect("session");
    session.engine_mut().context_mut().connect_commit(move |_| {
        commit_sink.lock().unwrap().0 += 1;
    });
    session.engine_mut().context_mut().connect_update(move |_| {
        update_sink.lock().unwrap().1 += 1;
    });
    counts
}

fn write_bindings_schema(dir: &std::path::Path, bindings: &str) {
    std::fs::write(
        dir.join("xime.schema.yaml"),
        format!(
            "schema:\n  schema_id: xime\nascii_composer:\n  bindings:\n{bindings}translator:\n  dictionary: test\n"
        ),
    )
    .unwrap();
    write_simple_dictionary(dir, "test", &[("你", "ni"), ("好", "hao")]);
}

#[test]
fn ascii_composer_bindings_commit_raw_input() {
    let dir = std::env::temp_dir().join(format!("xime-w18-bind-raw-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_bindings_schema(
        &dir,
        "    Control+slash: commit_raw_input\n    Alt+g: commit_raw_input_with_space\n",
    );

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let counts = collect_commit_update_counts(&mut api, id);

    for ch in "nihao".chars() {
        api.process_key(id, ch as u32, 0);
    }
    assert_eq!(api.get_input(id).as_deref(), Some("nihao"));
    counts.lock().unwrap().0 = 0;

    // C++ `AsciiComposer::CommitRawInput`：物理账本上屏，`Engine::CommitText`
    // 直接落历史 + sink，不发 commit 通知（只有 `Clear()` 的 update）。
    assert!(api.process_key(id, XK_SLASH, CONTROL_MASK));
    assert_eq!(api.committed_text(id).as_deref(), Some("nihao"));
    assert_eq!(api.get_input(id).as_deref(), Some(""));
    let (commits, updates) = *counts.lock().unwrap();
    assert_eq!(commits, 0, "静默口径不应发 commit 通知");
    assert!(updates >= 1);
    let history = api.session(id).unwrap().commit_history();
    assert!(
        history
            .iter()
            .any(|record| record.commit_type == "raw" && record.text == "nihao"),
        "{history:?}"
    );

    // `commit_raw_input_with_space`：账本 + 空格上屏。
    for ch in "nih".chars() {
        api.process_key(id, ch as u32, 0);
    }
    assert!(api.process_key(id, u32::from(b'g'), ALT_MASK));
    assert_eq!(api.committed_text(id).as_deref(), Some("nih "));

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ascii_composer_bindings_idle_binding_falls_through() {
    let dir = std::env::temp_dir().join(format!("xime-w18-bind-idle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_bindings_schema(&dir, "    Control+slash: commit_raw_input\n");

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let seen = collect_unhandled_keys(&mut api, id);

    // 账本空且不在组合中：动作返回 false，绑定不消费，按键继续下落
    // （C++ `CommitRawInput` 的 false 分支）。
    assert!(!api.process_key(id, XK_SLASH, CONTROL_MASK));
    assert_eq!(api.get_input(id).as_deref(), Some(""));
    assert_eq!(seen.lock().unwrap().as_slice(), [XK_SLASH]);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn ascii_composer_bindings_noop_unbinds_key() {
    let dir = std::env::temp_dir().join(format!("xime-w18-bind-noop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_bindings_schema(&dir, "    Control+slash: noop\n");

    let mut api = api::XimeApi::new();
    api.set_data_dir(&dir);
    let id = api.create_session();
    assert!(api.switch_schema(id, "xime"));
    let seen = collect_unhandled_keys(&mut api, id);

    // `noop` 绑定解除既有绑定（C++ `Keymap::Bind` 的 erase 分支）。
    for ch in "nihao".chars() {
        api.process_key(id, ch as u32, 0);
    }
    assert!(!api.process_key(id, XK_SLASH, CONTROL_MASK));
    assert_eq!(api.committed_text(id), None);
    assert_eq!(api.get_input(id).as_deref(), Some("nihao"));
    assert_eq!(seen.lock().unwrap().as_slice(), [XK_SLASH]);

    let _ = std::fs::remove_dir_all(dir);
}
