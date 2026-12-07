use std::path::{Path, PathBuf};

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else if let Err(error) = std::fs::copy(entry.path(), &dest) {
            println!("[W] 复制失败 {}: {error}", entry.path().display());
        }
    }
}

fn prepare(src: &Path, user: &Path) {
    let _ = std::fs::remove_dir_all(user);
    std::fs::create_dir_all(user).unwrap();
    for entry in std::fs::read_dir(src).unwrap().flatten() {
        let name = entry.file_name();
        if name.to_string_lossy() == "build" {
            continue;
        }
        let dest = user.join(&name);
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else if let Err(error) = std::fs::copy(entry.path(), &dest) {
            println!("[W] 复制失败 {}: {error}", entry.path().display());
        }
    }
    println!(
        "[W] 夹具 lua 模块数={}",
        std::fs::read_dir(user.join("lua/wanxiang"))
            .map(|entries| entries.count())
            .unwrap_or(0)
    );
}

fn probe(api: &mut api::XimeApi, label: &str, code: &str) {
    let id = api.create_session();
    assert!(api.switch_schema(id, "wanxiang"));
    for ch in code.chars() {
        api.process_key(id, ch as u32, 0);
    }
    let ctx = api.get_context(id).unwrap();
    println!(
        "[L] {label:<14} {code:<8} composition={:?} cands={:?}",
        ctx.composition,
        ctx.candidates.iter().take(4).collect::<Vec<_>>()
    );
}

/// 真实方案包（万象拼音）的端到端探针：
///
/// ```text
/// WANXIANG_DIR=<解压后的 rime-wanxiang-base> \
///   cargo test -p api --test wanxiang_package -- --ignored --nocapture
/// ```
///
/// 未设置环境变量时跳过，避免给常规测试拖进 3 分钟部署。
#[test]
#[ignore]
fn wanxiang_probe() {
    let Ok(pkg) = std::env::var("WANXIANG_DIR") else {
        eprintln!("跳过：未设置 WANXIANG_DIR");
        return;
    };
    let pkg = PathBuf::from(pkg);
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/wx-fixture");
    prepare(&pkg, &fixture);

    // lua 模块能不能 require
    let lua = plugin_lua::LuaRuntime::new();
    lua.configure_search_paths(&fixture, &fixture);
    for module in ["wanxiang.unicode_conversion", "wanxiang.super_symbols"] {
        let script = format!(
            "local ok, m = pcall(require, '{module}')\nif ok then return 'OK' else return 'ERR ' .. tostring(m) end"
        );
        println!(
            "[R] require {module}: {}",
            lua.eval_text(&script).unwrap_or_else(|e| e.to_string())
        );
    }

    let mut api = api::XimeApi::new();
    api.set_data_dir(&fixture);
    let started = std::time::Instant::now();
    match api.deploy(&fixture) {
        Ok(n) => println!("[W] deploy ok, {n} 个方案，耗时 {:?}", started.elapsed()),
        Err(e) => println!("[W] deploy 失败: {e}"),
    }
    if let Ok(text) = std::fs::read_to_string(fixture.join("xime_deploy_errors.txt")) {
        println!("[W] 部署错误:\n{}", text.trim());
    }

    let id = api.create_session();
    assert!(api.switch_schema(id, "wanxiang"));
    for code in ["ni", "nihao", "wo"] {
        api.set_input(id, "");
        for ch in code.chars() {
            api.process_key(id, ch as u32, 0);
        }
        println!(
            "[W] {code}: {:?}",
            api.get_context(id)
                .unwrap()
                .candidates
                .iter()
                .take(5)
                .collect::<Vec<_>>()
        );
    }

    probe(&mut api, "unicode", "U4E00");
    probe(&mut api, "数字金额", "R123");
    probe(&mut api, "计算器", "V1+1");
    probe(&mut api, "符号 /fh", "/fh");
    probe(&mut api, "emoji", "/emoji");
    probe(&mut api, "日期 /rq", "/rq");
    probe(&mut api, "笔画反查", "`h");
}
