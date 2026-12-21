//! W0.3 差分执行器（Rust 侧）。
//!
//! 用同一份 cases.json 与方案目录驱动 libxime，采集与 `rime_oracle`
//! 相同口径的 trace，逐步对比并输出差异报告。
//!
//! 用法：
//!   oracle-diff --cases <cases.json> --dir <shared_dir> --trace <oracle.jsonl>
//!               [--ledger <known-diffs.json>] [--tol <f64>] [--only <case>]
//!               [--json] [--no-deploy]
//!
//! 退出码：0 = 无未解释差异；1 = 有差异；2 = 参数/输入错误。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

// ---------------------------------------------------------------- 参数 --

struct Args {
    cases: PathBuf,
    dir: PathBuf,
    trace: PathBuf,
    ledger: Option<PathBuf>,
    tol: f64,
    only: Option<String>,
    json_out: bool,
    no_deploy: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut cases = None;
    let mut dir = None;
    let mut trace = None;
    let mut ledger = None;
    let mut tol = 1e-6f64;
    let mut only = None;
    let mut json_out = false;
    let mut no_deploy = false;
    let mut argv = std::env::args().skip(1);
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--cases" => cases = Some(PathBuf::from(argv.next().ok_or("--cases 缺值")?)),
            "--dir" => dir = Some(PathBuf::from(argv.next().ok_or("--dir 缺值")?)),
            "--trace" => trace = Some(PathBuf::from(argv.next().ok_or("--trace 缺值")?)),
            "--ledger" => ledger = Some(PathBuf::from(argv.next().ok_or("--ledger 缺值")?)),
            "--tol" => {
                tol = argv
                    .next()
                    .ok_or("--tol 缺值")?
                    .parse()
                    .map_err(|_| "--tol 不是数字")?
            }
            "--only" => only = Some(argv.next().ok_or("--only 缺值")?),
            "--json" => json_out = true,
            "--no-deploy" => no_deploy = true,
            _ => return Err(format!("未知参数: {arg}")),
        }
    }
    Ok(Args {
        cases: cases.ok_or("--cases 必填")?,
        dir: dir.ok_or("--dir 必填")?,
        trace: trace.ok_or("--trace 必填")?,
        ledger,
        tol,
        only,
        json_out,
        no_deploy,
    })
}

// ---------------------------------------------------------------- 差异 --

#[derive(Debug)]
struct Diff {
    case: String,
    step: Option<usize>,
    field: String,
    cpp: String,
    rust: String,
}

impl Diff {
    fn new(case: &str, step: Option<usize>, field: &str, cpp: Value, rust: Value) -> Self {
        Self {
            case: case.to_string(),
            step,
            field: field.to_string(),
            cpp: render(&cpp),
            rust: render(&rust),
        }
    }
}

fn render(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// 已知差异账本条目：复现输入、两端输出、关联工作项缺一不可。
struct KnownDiff {
    id: String,
    work_item: String,
    case: String,
    step: Option<usize>,
    field: String,
    schema: String,
    keys: Vec<String>,
    cpp: String,
    rust: String,
    reason: String,
    used: std::cell::Cell<bool>,
}

impl KnownDiff {
    fn matches(&self, diff: &Diff) -> bool {
        self.case == diff.case
            && self.step == diff.step
            && self.field == diff.field
            && self.cpp == diff.cpp
            && self.rust == diff.rust
    }
}

fn parse_ledger_entry(item: &Value) -> Result<KnownDiff, String> {
    let text = |key: &str| -> Result<String, String> {
        item.get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| format!("ledger 条目缺字段 {key}"))
    };
    let keys = item
        .get("input")
        .and_then(|input| input.get("keys"))
        .and_then(Value::as_array)
        .ok_or_else(|| "ledger 条目缺 input.keys".to_string())?
        .iter()
        .map(|key| {
            key.as_str()
                .map(str::to_string)
                .ok_or_else(|| "ledger input.keys 必须是字符串".to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let work_item = text("work_item")?;
    if work_item.is_empty() {
        return Err("ledger work_item 不能为空".to_string());
    }
    Ok(KnownDiff {
        id: text("id")?,
        work_item,
        case: text("case")?,
        step: item.get("step").and_then(Value::as_u64).map(|s| s as usize),
        field: text("field")?,
        schema: item
            .get("input")
            .and_then(|input| input.get("schema"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        keys,
        cpp: text("cpp")?,
        rust: text("rust")?,
        reason: text("reason")?,
        used: std::cell::Cell::new(false),
    })
}

fn load_ledger(path: Option<&Path>) -> Vec<KnownDiff> {
    let Some(path) = path else {
        return Vec::new();
    };
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("ledger 读取失败 {}: {error}", path.display());
            std::process::exit(2);
        }
    };
    let value: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("ledger 解析失败 {}: {error}", path.display());
            std::process::exit(2);
        }
    };
    let Some(items) = value.get("entries").and_then(Value::as_array) else {
        eprintln!("ledger 缺少 entries 数组: {}", path.display());
        std::process::exit(2);
    };
    let mut entries = Vec::new();
    for item in items {
        match parse_ledger_entry(item) {
            Ok(entry) => entries.push(entry),
            Err(error) => {
                eprintln!("ledger 条目无效: {error}");
                std::process::exit(2);
            }
        }
    }
    entries
}

/// 账本条目必须与当前用例的 schema/按键一致，避免错误归档掩盖回归。
fn ledger_for_case<'a>(entries: &'a [KnownDiff], case: &Value) -> Vec<&'a KnownDiff> {
    let name = case.get("name").and_then(Value::as_str).unwrap_or("");
    let schema = case.get("schema").and_then(Value::as_str).unwrap_or("");
    let keys: Vec<&str> = case
        .get("keys")
        .and_then(Value::as_array)
        .map(|keys| keys.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    entries
        .iter()
        .filter(|entry| {
            entry.case == name
                && entry.schema == schema
                && entry
                    .keys
                    .iter()
                    .map(String::as_str)
                    .eq(keys.iter().copied())
        })
        .collect()
}

// ---------------------------------------------------------------- 比较 --

fn quality_close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * a.abs().max(1.0)
}

fn cmp_value(
    out: &mut Vec<Diff>,
    case: &str,
    step: Option<usize>,
    field: &str,
    a: &Value,
    b: &Value,
) {
    if a != b {
        out.push(Diff::new(case, step, field, a.clone(), b.clone()));
    }
}

/// quality 专用比较（浮点容差）。
fn cmp_quality(
    out: &mut Vec<Diff>,
    case: &str,
    step: Option<usize>,
    field: &str,
    a: &Value,
    b: &Value,
    tol: f64,
) {
    let (Some(x), Some(y)) = (a.as_f64(), b.as_f64()) else {
        cmp_value(out, case, step, field, a, b);
        return;
    };
    if !quality_close(x, y, tol) {
        out.push(Diff::new(case, step, field, a.clone(), b.clone()));
    }
}

/// 把 options map（name→bool）归一为「显式开启的名字列表」。
fn normalize_cpp_options(value: &Value) -> Vec<String> {
    let Some(obj) = value.as_object() else {
        return Vec::new();
    };
    let mut names: Vec<String> = obj
        .iter()
        .filter(|(_, v)| v.as_bool().unwrap_or(false))
        .map(|(k, _)| k.clone())
        .collect();
    names.sort();
    names
}

fn normalize_rust_options(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|arr| {
            let mut names: Vec<String> = arr
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            names.sort();
            names
        })
        .unwrap_or_default()
}

fn sorted_str_list(value: &Value) -> Vec<String> {
    let mut items: Vec<String> = value
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    items.sort();
    items
}

fn compare_case(out: &mut Vec<Diff>, case: &str, expected: &Value, actual: &Value, tol: f64) {
    // final_commit
    cmp_value(
        out,
        case,
        None,
        "final_commit",
        &expected["final_commit"],
        &actual["final_commit"],
    );
    // 写文件差异：用户词库键值条目
    cmp_value(
        out,
        case,
        None,
        "files",
        &expected["files"],
        &actual["files"],
    );

    let exp_steps = expected["steps"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let act_steps = actual["steps"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    if exp_steps.len() != act_steps.len() {
        out.push(Diff::new(
            case,
            None,
            "steps.len",
            json!(exp_steps.len()),
            json!(act_steps.len()),
        ));
    }

    for (i, (e, a)) in exp_steps.iter().zip(act_steps.iter()).enumerate() {
        let step = Some(i);
        // 基础字段
        for field in ["input", "preedit", "commit", "caret_pos"] {
            cmp_value(out, case, step, field, &e[field], &a[field]);
        }
        // status 子集
        cmp_value(
            out,
            case,
            step,
            "status.is_composing",
            &e["status"]["is_composing"],
            &a["status"]["is_composing"],
        );
        cmp_value(
            out,
            case,
            step,
            "status.schema_id",
            &e["status"]["schema_id"],
            &a["status"]["schema_id"],
        );
        // properties
        cmp_value(
            out,
            case,
            step,
            "properties",
            &e["properties"],
            &a["properties"],
        );
        // options
        cmp_value(
            out,
            case,
            step,
            "options",
            &json!(normalize_cpp_options(&e["options"])),
            &json!(normalize_rust_options(&a["options"])),
        );
        // segments（{count, items}）
        let es = e["segments"]["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let as_ = a["segments"]["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        cmp_value(
            out,
            case,
            step,
            "segments.count",
            &e["segments"]["count"],
            &a["segments"]["count"],
        );
        for (j, (eseg, aseg)) in es.iter().zip(as_.iter()).enumerate() {
            let f = format!("segments[{j}]");
            for field in ["start", "end", "status", "selected_index", "prompt", "menu"] {
                cmp_value(
                    out,
                    case,
                    step,
                    &format!("{f}.{field}"),
                    &eseg[field],
                    &aseg[field],
                );
            }
            cmp_value(
                out,
                case,
                step,
                &format!("{f}.tags"),
                &json!(sorted_str_list(&eseg["tags"])),
                &json!(sorted_str_list(&aseg["tags"])),
            );
        }
        // menu candidates
        let ec = e["menu"]["candidates"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let ac = a["menu"]["candidates"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if ec.len() != ac.len() {
            out.push(Diff::new(
                case,
                step,
                "menu.count",
                json!(ec.len()),
                json!(ac.len()),
            ));
        }
        for (j, (ecand, acand)) in ec.iter().zip(ac.iter()).enumerate() {
            let f = format!("menu.candidates[{j}]");
            for field in ["text", "comment", "preedit", "type", "start", "end"] {
                cmp_value(
                    out,
                    case,
                    step,
                    &format!("{f}.{field}"),
                    &ecand[field],
                    &acand[field],
                );
            }
            cmp_quality(
                out,
                case,
                step,
                &format!("{f}.quality"),
                &ecand["quality"],
                &acand["quality"],
                tol,
            );
            // genuine（任一侧有解包差异即比较）
            let eg = ecand.get("genuine_text");
            let ag = acand.get("genuine_text");
            let egt = ecand.get("genuine_type");
            let agt = acand.get("genuine_type");
            if eg.is_some() || ag.is_some() {
                cmp_value(
                    out,
                    case,
                    step,
                    &format!("{f}.genuine_text"),
                    eg.unwrap_or(&Value::Null),
                    ag.unwrap_or(&Value::Null),
                );
                cmp_value(
                    out,
                    case,
                    step,
                    &format!("{f}.genuine_type"),
                    egt.unwrap_or(&Value::Null),
                    agt.unwrap_or(&Value::Null),
                );
            }
        }
        // commit history
        let eh = e["commit_history"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let ah = a["commit_history"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        if eh.len() != ah.len() {
            out.push(Diff::new(
                case,
                step,
                "commit_history.len",
                json!(eh.len()),
                json!(ah.len()),
            ));
        }
        for (j, (erec, arec)) in eh.iter().zip(ah.iter()).enumerate() {
            cmp_value(
                out,
                case,
                step,
                &format!("commit_history[{j}].type"),
                &erec["type"],
                &arec["type"],
            );
            cmp_value(
                out,
                case,
                step,
                &format!("commit_history[{j}].text"),
                &erec["text"],
                &arec["text"],
            );
        }
        // notifications
        cmp_value(
            out,
            case,
            step,
            "notifications",
            &e["notifications"],
            &a["notifications"],
        );
    }
}

// ---------------------------------------------------------------- Rust 采集 --

struct NotifSink {
    inner: Arc<Mutex<Vec<String>>>,
}

impl NotifSink {
    fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Vec::new())),
        }
    }
    fn take(&self) -> Vec<String> {
        match self.inner.lock() {
            Ok(mut v) => std::mem::take(&mut *v),
            Err(_) => Vec::new(),
        }
    }
}

/// 与 oracle trace 同口径采集一个 step（不含 key/notifications，由调用方追加）。
fn capture_step(session: &mut api::Session, status: &api::XimeStatus, commit: &str) -> Value {
    if std::env::var_os("XIME_DIFF_DEBUG").is_some() {
        let ctx = session.active_context();
        eprintln!(
            "[capture] input={:?} segments={} has_menu={} menu_candidates={} session_history={} ctx_history={}",
            ctx.input(),
            ctx.composition().segments().len(),
            ctx.has_menu(),
            ctx.menu().map(|m| m.candidate_count()).unwrap_or(0),
            session.commit_history().len(),
            ctx.commit_history().len(),
        );
    }
    let xctx = session.get_context();

    let mut step = json!({
        "input": xctx.composition,
        "preedit": xctx.preedit,
        "commit": commit,
        "caret_pos": xctx.caret_pos,
        "status": {
            "schema_id": status.schema_id,
            "is_composing": status.is_composing,
        },
    });

    // options（显式设置的名称）
    let options: Vec<String> = session
        .active_context()
        .option_names()
        .iter()
        .cloned()
        .collect();
    step["options"] = json!(options);

    // properties
    let mut properties = serde_json::Map::new();
    for (name, value) in session.active_context().properties() {
        properties.insert(name.clone(), json!(value));
    }
    step["properties"] = Value::Object(properties);

    // segments
    let segs = session.active_context().composition().segments();
    let mut segments = Vec::new();
    for seg in segs {
        let status_name = match seg.status {
            engine::segmentation::SegmentStatus::Void => "void",
            engine::segmentation::SegmentStatus::Guess => "guess",
            engine::segmentation::SegmentStatus::Selected => "selected",
            engine::segmentation::SegmentStatus::Confirmed => "confirmed",
        };
        segments.push(json!({
            "start": seg.start,
            "end": seg.end,
            "status": status_name,
            "selected_index": seg.selected_index,
            "prompt": seg.prompt,
            "tags": seg.tags.iter().cloned().collect::<Vec<_>>(),
            "menu": seg.menu.is_some(),
        }));
    }
    step["segments"] = json!({ "count": segments.len(), "items": segments });

    // menu 候选全字段：普通会话沿用页面快照；Switcher 方案菜单与 C++
    // `menu->candidate_count()` 原始菜单同口径（Selector NextPage 会 Prepare 更大页）。
    let mut candidates = Vec::new();
    let mut push_candidate = |cand: &engine::candidate::CandidatePtr| {
        let mut c = json!({
            "text": cand.text(),
            "comment": cand.comment(),
            "preedit": cand.preedit(),
            "type": cand.candidate_type(),
            "quality": cand.quality(),
            "start": cand.start(),
            "end": cand.end(),
        });
        if let Some(genuine) = cand.genuine()
            && !Arc::ptr_eq(&genuine, cand)
        {
            c["genuine_text"] = json!(genuine.text());
            c["genuine_type"] = json!(genuine.genuine_type());
        }
        candidates.push(c);
    };
    if status.schema_id == ".default" {
        if let Some(menu) = session.active_context_mut().menu_mut() {
            let count = menu.candidate_count();
            for index in 0..count {
                if let Some(cand) = menu.get_candidate_at(index) {
                    push_candidate(&cand);
                }
            }
        }
    } else {
        // C++ `RimeGetContext` 先按 schema `menu/page_size` 预取
        // （`CreatePage(page_size, 0)`），oracle.cpp 随后再 `CreatePage(5, 0)`；
        // 候选列表取 `menu->candidate_count()` 的已备全量。
        let page_size = session.page_size().max(1);
        if let Some(menu) = session.active_context_mut().menu_mut() {
            let _ = menu.create_page(page_size, 0);
            let _ = menu.create_page(5, 0);
            let count = menu.candidate_count();
            for index in 0..count {
                if let Some(cand) = menu.get_candidate_at(index) {
                    push_candidate(&cand);
                }
            }
        }
    }
    step["menu"] = json!({ "count": candidates.len(), "candidates": candidates });

    // commit history
    let history: Vec<Value> = session
        .commit_history()
        .iter()
        .map(|r| json!({ "type": r.commit_type, "text": r.text }))
        .collect();
    step["commit_history"] = json!(history);

    step
}

// ---------------------------------------------------------------- 用例执行 --

fn reset_user_data(dir: &Path, schema: &str) {
    let _ = schema;
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.contains(".userdb") || name == "installation.yaml" || name == "user.yaml" {
            let path = entry.path();
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(&path);
            } else {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

/// 当前 schema 是否挂了 t9 processor（决定每键是否要 flush）。
fn session_has_t9(api: &mut api::XimeApi, sid: u64) -> bool {
    api.session(sid).is_some_and(|session| {
        session
            .engine()
            .schema()
            .config()
            .get_list("engine/processors")
            .is_some_and(|list| {
                list.iter().any(|item| {
                    item.as_value()
                        .and_then(|v| v.as_str())
                        .is_some_and(|s| s.contains("t9"))
                })
            })
    })
}

/// T9 flush：无 t9 组件时走 process_key 的 T9 路径（Rust 侧 t9 在 gears/engine 内）。
fn t9_flush(api: &api::XimeApi, sid: u64) {
    let _ = api;
    let _ = sid;
}

/// 用户词库语义快照；与 oracle.cpp 同口径。
fn snapshot_userdbs(dir: &Path) -> Value {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.path().is_dir())
                .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
                .filter(|name| name.ends_with(".userdb"))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let mut map = serde_json::Map::new();
    for name in names {
        let mut db = dict::user_db::LevelDbUserDb::new(dir.join(&name))
            .with_name(name.trim_end_matches(".userdb"));
        let entries = if db.open() {
            db.query_all()
                .into_iter()
                .filter(|(key, _)| {
                    !key.is_empty() && !key.starts_with('\u{1}') && !key.starts_with('/')
                })
                .map(|(key, value)| json!({ "key": key, "value": value }))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        if !entries.is_empty() {
            map.insert(name, json!(entries));
        }
    }
    Value::Object(map)
}

fn run_case(api: &mut api::XimeApi, dir: &Path, case: &Value) -> Value {
    let name = case
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let schema = case
        .get("schema")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let keys: Vec<String> = case
        .get("keys")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    if case
        .get("reset_user")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        reset_user_data(dir, &schema);
        // 参考实现每个用例独立进程，磁盘清空即等于用户词典为空；
        // 这里同进程连跑，必须一并清掉常驻内存缓存，否则前面用例学到的
        // 用户词会泄漏到后面的用例里。
        api.reset_user_dict_cache();
    }

    if let Some(user_yaml) = case.get("user_yaml").and_then(Value::as_str) {
        let _ = std::fs::write(dir.join("user.yaml"), user_yaml);
    }

    let sid = api.create_session();
    // facade 的 switch_schema 会注册 segmentor/translator 组件（Session 裸切不注册）。
    if !schema.is_empty() {
        api.switch_schema(sid, &schema);
    }
    if let Some(session) = api.session(sid) {
        // 初始选项
        if let Some(opts) = case.get("options").and_then(Value::as_object) {
            for (k, v) in opts {
                session
                    .engine_mut()
                    .context_mut()
                    .set_option(k, v.as_bool().unwrap_or(false));
            }
        }
    }
    if let Some(taps) = case.get("correction_taps").and_then(Value::as_array) {
        let taps: Vec<plugin_correction::scoring::TapInfo> = taps
            .iter()
            .filter_map(|tap| {
                let letter = tap.get("letter")?.as_str()?.chars().next()?;
                let has_offset = tap
                    .get("has_offset")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let off_x = tap.get("off_x").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                let off_y = tap.get("off_y").and_then(Value::as_f64).unwrap_or(0.0) as f32;
                Some(plugin_correction::scoring::TapInfo {
                    letter,
                    off_x,
                    off_y,
                    has_offset,
                })
            })
            .collect();
        api.set_correction_taps(sid, taps);
        // 宿主侧信道开关（C++ oracle 同口径 `correction_set_enabled(1)`）。
        api.set_correction_enabled(sid, true);
    }

    // 通知器（回调持有 sink 的 Arc，与后续借用无关）
    let sink = NotifSink::new();
    if let Some(session) = api.session(sid) {
        let ctx = session.engine_mut().context_mut();
        let s = sink.inner.clone();
        ctx.connect_update(move |_| {
            s.lock().unwrap().push("update".to_string());
        });
        let s = sink.inner.clone();
        ctx.connect_select(move |_| {
            s.lock().unwrap().push("select".to_string());
        });
        let s = sink.inner.clone();
        ctx.connect_commit(move |_| {
            s.lock().unwrap().push("commit".to_string());
        });
        let s = sink.inner.clone();
        ctx.connect_delete(move |_| {
            s.lock().unwrap().push("delete".to_string());
        });
        let s = sink.inner.clone();
        ctx.connect_abort(move |_| {
            s.lock().unwrap().push("abort".to_string());
        });
        let s = sink.inner.clone();
        ctx.connect_option(move |_, option| {
            s.lock().unwrap().push(format!("option:{option}"));
        });
        let s = sink.inner.clone();
        ctx.connect_property(move |_, property| {
            s.lock().unwrap().push(format!("property:{property}"));
        });
        let s = sink.inner.clone();
        ctx.connect_unhandled_key(move |_, key| {
            s.lock()
                .unwrap()
                .push(format!("unhandled_key:{}", key.repr()));
        });
    }

    // T9：每键后 flush（同宿主 JNI 口径；无 t9 组件时是 no-op）
    let has_t9 = session_has_t9(api, sid);

    let mut steps = Vec::new();
    for key in &keys {
        let mut ke = engine::key_event::KeyEvent::new(0, 0);
        if !ke.parse(key) {
            eprintln!("case {name}: key parse 失败: {key}");
        }
        api.process_key(sid, ke.keycode(), ke.modifier());
        if has_t9 {
            t9_flush(api, sid);
        }
        // commit：读即清，每步无条件取一次。
        let commit = api.get_commit(sid).unwrap_or_default();
        let status = api.get_status(sid).unwrap_or_default();
        let mut step = if let Some(session) = api.session(sid) {
            capture_step(session, &status, &commit)
        } else {
            json!({})
        };
        step["key"] = json!(key);
        step["notifications"] = json!(sink.take());
        steps.push(step);
    }

    // 收尾：clear_composition + get_commit（只读缓冲，不主动提交）
    if has_t9 {
        t9_flush(api, sid);
    }
    let final_commit = api.get_commit(sid).unwrap_or_default();
    api.destroy_session(sid);
    json!({
        "name": name,
        "schema": schema,
        "steps": steps,
        "final_commit": final_commit,
        "files": snapshot_userdbs(dir),
    })
}

// ---------------------------------------------------------------- main --

fn main() {
    let args = match parse_args() {
        Ok(args) => args,
        Err(err) => {
            eprintln!("{err}");
            eprintln!(
                "用法: oracle-diff --cases <cases.json> --dir <shared_dir> --trace <oracle.jsonl> [--ledger <json>] [--tol <f64>] [--only <case>] [--json] [--no-deploy]"
            );
            std::process::exit(2);
        }
    };

    let cases_text = std::fs::read_to_string(&args.cases).unwrap_or_else(|e| {
        eprintln!("cases 读取失败: {e}");
        std::process::exit(2);
    });
    let cases: Vec<Value> = serde_json::from_str(&cases_text).unwrap_or_else(|e| {
        eprintln!("cases 解析失败: {e}");
        std::process::exit(2);
    });

    let trace_text = std::fs::read_to_string(&args.trace).unwrap_or_else(|e| {
        eprintln!("trace 读取失败: {e}");
        std::process::exit(2);
    });
    let traces: Vec<Value> = trace_text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect();

    let ledger = load_ledger(args.ledger.as_deref());

    let mut api = api::XimeApi::new();
    // 对齐 C++ oracle driver 的 `traits.distribution_name = "oracle"`。
    api.set_distribution_identity(api::DistributionIdentity {
        distribution_name: "oracle".to_string(),
        ..Default::default()
    });
    api.set_data_dir(&args.dir);
    if !args.no_deploy {
        match api.deploy(&args.dir) {
            Ok(count) => eprintln!("deploy: {count} schemas"),
            Err(e) => {
                eprintln!("deploy 失败: {e}");
                std::process::exit(2);
            }
        }
    }

    let mut diffs = Vec::new();
    let mut explained = 0usize;
    let mut matched = 0usize;

    for (idx, case) in cases.iter().enumerate() {
        let name = case
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        if let Some(only) = &args.only
            && &name != only
        {
            continue;
        }
        let Some(expected) = traces.get(idx) else {
            eprintln!("case {name}: 缺少 oracle trace");
            continue;
        };
        let expected_name = expected.get("name").and_then(Value::as_str);
        if expected_name != Some(name.as_str()) {
            eprintln!(
                "case {name}: trace 顺序不匹配（oracle 第 {idx} 条是 {}）",
                expected_name.unwrap_or("?")
            );
            continue;
        }
        matched += 1;
        let actual = run_case(&mut api, &args.dir, case);
        if let Some(path) = std::env::var_os("XIME_DIFF_DUMP") {
            let path = std::path::PathBuf::from(path);
            std::fs::write(
                path.join(format!("{name}.rust.json")),
                serde_json::to_string_pretty(&actual).unwrap(),
            )
            .ok();
        }
        let mut case_diffs = Vec::new();
        compare_case(&mut case_diffs, &name, expected, &actual, args.tol);
        let case_ledger = ledger_for_case(&ledger, case);
        for diff in case_diffs {
            let matched = case_ledger.iter().find(|entry| entry.matches(&diff));
            if let Some(entry) = matched {
                entry.used.set(true);
                explained += 1;
                if args.json_out || args.only.is_some() {
                    eprintln!(
                        "  [known {} / {}] {} {} — {}",
                        entry.id, entry.work_item, diff.case, diff.field, entry.reason
                    );
                }
            } else {
                diffs.push(diff);
            }
        }
    }

    // 全量运行时，登记项若不再出现说明差异已修好，必须从账本删除。
    let stale: Vec<&KnownDiff> = if args.only.is_none() {
        ledger.iter().filter(|entry| !entry.used.get()).collect()
    } else {
        Vec::new()
    };

    if args.json_out {
        let out: Vec<Value> = diffs
            .iter()
            .map(|d| {
                json!({
                    "case": d.case,
                    "step": d.step,
                    "field": d.field,
                    "cpp": d.cpp,
                    "rust": d.rust,
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&out).unwrap());
    } else {
        for diff in &diffs {
            let step = diff
                .step
                .map(|s| format!("step {s}"))
                .unwrap_or_else(|| "case".to_string());
            println!(
                "{} | {} | {}\n    cpp:  {}\n    rust: {}",
                diff.case, step, diff.field, diff.cpp, diff.rust
            );
        }
    }

    for entry in &stale {
        eprintln!(
            "stale ledger entry {} ({}): {} {} 已不再出现，请删除",
            entry.id, entry.work_item, entry.case, entry.field
        );
    }
    let stale_count = if args.only.is_some() {
        0
    } else {
        ledger.len() - explained
    };
    println!(
        "== {} cases，{} 条差异（{} 条已登记，{} 条过期登记）==",
        matched,
        diffs.len(),
        explained,
        stale_count
    );
    if !diffs.is_empty() || stale_count > 0 {
        std::process::exit(1);
    }
}
