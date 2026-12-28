//! W8.1 性能基准：用 oracle 场景驱动 libxime，采集延迟、CPU、内存与会话增长。
//!
//! 用法：
//!   oracle-bench --cases <cases.json> --dir <shared_dir> [--iterations N]
//!               [--warmup N] [--sessions N] [--budget <budget.json>]
//!               [--json <report.json>] [--no-deploy]
//!
//! 退出码：0 = 达到预算；1 = 超出预算；2 = 参数/输入错误。

use std::hint::black_box;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};

struct Args {
    cases: PathBuf,
    dir: PathBuf,
    iterations: usize,
    warmup: usize,
    sessions: usize,
    budget: PathBuf,
    json_out: Option<PathBuf>,
    only: Option<String>,
    no_deploy: bool,
}

fn parse_usize(argv: &mut std::iter::Skip<std::env::Args>, flag: &str) -> Result<usize, String> {
    let value = argv.next().ok_or_else(|| format!("{flag} 缺值"))?;
    value
        .parse()
        .map_err(|_| format!("{flag} 不是非负整数: {value}"))
}

fn parse_args() -> Result<Args, String> {
    let mut cases = None;
    let mut dir = None;
    let mut iterations = 3;
    let mut warmup = 1;
    let mut sessions = 64;
    let mut budget = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/budget.json"));
    let mut json_out = None;
    let mut only = None;
    let mut no_deploy = false;
    let mut argv = std::env::args().skip(1);
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--cases" => cases = Some(PathBuf::from(argv.next().ok_or("--cases 缺值")?)),
            "--dir" => dir = Some(PathBuf::from(argv.next().ok_or("--dir 缺值")?)),
            "--iterations" => iterations = parse_usize(&mut argv, "--iterations")?,
            "--warmup" => warmup = parse_usize(&mut argv, "--warmup")?,
            "--sessions" => sessions = parse_usize(&mut argv, "--sessions")?,
            "--budget" => budget = PathBuf::from(argv.next().ok_or("--budget 缺值")?),
            "--json" => json_out = Some(PathBuf::from(argv.next().ok_or("--json 缺值")?)),
            "--only" => only = Some(argv.next().ok_or("--only 缺值")?),
            "--no-deploy" => no_deploy = true,
            _ => return Err(format!("未知参数: {arg}")),
        }
    }
    Ok(Args {
        cases: cases.ok_or("--cases 必填")?,
        dir: dir.ok_or("--dir 必填")?,
        iterations,
        warmup,
        sessions,
        budget,
        json_out,
        only,
        no_deploy,
    })
}

// ---------------------------------------------------------------- 资源采样 --

#[cfg(target_os = "macos")]
#[allow(deprecated)]
fn mach_basic_info() -> Option<libc::mach_task_basic_info> {
    let mut info: libc::mach_task_basic_info = unsafe { std::mem::zeroed() };
    let mut count = libc::MACH_TASK_BASIC_INFO_COUNT;
    let ret = unsafe {
        libc::task_info(
            libc::mach_task_self(),
            libc::MACH_TASK_BASIC_INFO,
            &mut info as *mut libc::mach_task_basic_info as libc::task_info_t,
            &mut count,
        )
    };
    (ret == libc::KERN_SUCCESS).then_some(info)
}

fn rss_bytes() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        mach_basic_info().map(|info| info.resident_size)
    }
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/self/statm").ok()?;
        let pages: u64 = text.split_whitespace().nth(1)?.parse().ok()?;
        let page_size = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if page_size <= 0 {
            return None;
        }
        Some(pages.saturating_mul(page_size as u64))
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

fn peak_rss_bytes() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        mach_basic_info().map(|info| info.resident_size_max)
    }
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/self/status").ok()?;
        for line in text.lines() {
            if let Some(value) = line.strip_prefix("VmHWM:") {
                let kb: u64 = value.split_whitespace().next()?.parse().ok()?;
                return Some(kb.saturating_mul(1024));
            }
        }
        None
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        None
    }
}

fn cpu_seconds() -> Option<f64> {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
        return None;
    }
    let user = usage.ru_utime;
    let sys = usage.ru_stime;
    Some(
        user.tv_sec as f64
            + user.tv_usec as f64 / 1e6
            + sys.tv_sec as f64
            + sys.tv_usec as f64 / 1e6,
    )
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[rank.min(sorted.len() - 1)]
}

fn median(values: &[u64]) -> u64 {
    percentile(values, 0.5)
}

// ---------------------------------------------------------------- 场景执行 --

fn reset_user_data(dir: &Path) {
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

fn parse_keys(case: &Value) -> Vec<String> {
    case.get("keys")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn setup_case(api: &mut api::XimeApi, dir: &Path, case: &Value) -> Result<u64, String> {
    if case
        .get("reset_user")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        reset_user_data(dir);
        api.reset_user_dict_cache();
    }
    if let Some(user_yaml) = case.get("user_yaml").and_then(Value::as_str) {
        std::fs::write(dir.join("user.yaml"), user_yaml)
            .map_err(|e| format!("写 user.yaml 失败: {e}"))?;
    }
    let sid = api.create_session();
    if let Some(schema) = case.get("schema").and_then(Value::as_str)
        && !schema.is_empty()
    {
        api.switch_schema(sid, schema);
    }
    if let Some(options) = case.get("options").and_then(Value::as_object)
        && let Some(session) = api.session(sid)
    {
        for (k, v) in options {
            session
                .engine_mut()
                .context_mut()
                .set_option(k, v.as_bool().unwrap_or(false));
        }
    }
    if let Some(taps) = case.get("correction_taps").and_then(Value::as_array) {
        let taps: Vec<plugin_correction::scoring::TapInfo> = taps
            .iter()
            .filter_map(|tap| {
                let letter = tap.get("letter")?.as_str()?.chars().next()?;
                Some(plugin_correction::scoring::TapInfo {
                    letter,
                    off_x: tap.get("off_x").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    off_y: tap.get("off_y").and_then(Value::as_f64).unwrap_or(0.0) as f32,
                    has_offset: tap
                        .get("has_offset")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                })
            })
            .collect();
        api.set_correction_taps(sid, taps);
        api.set_correction_enabled(sid, true);
    }
    Ok(sid)
}

#[derive(Default)]
struct CpuBreakdown {
    setup_s: f64,
    cold_keys_s: f64,
    hot_keys_s: f64,
}

#[derive(Default)]
struct Samples {
    all: Vec<u64>,
    cold: Vec<u64>,
    hot: Vec<u64>,
    rss: Vec<u64>,
}

impl Samples {
    fn record(&mut self, elapsed: u64, first_key: bool) {
        self.all.push(elapsed);
        if first_key {
            self.cold.push(elapsed);
        } else {
            self.hot.push(elapsed);
        }
    }
}

fn cpu_delta(start: Option<f64>) -> f64 {
    start
        .zip(cpu_seconds())
        .map(|(a, b)| (b - a).max(0.0))
        .unwrap_or(0.0)
}

fn run_case(
    api: &mut api::XimeApi,
    dir: &Path,
    case: &Value,
    samples: &mut Samples,
    cpu: &mut CpuBreakdown,
) -> Result<(), String> {
    let setup_start = cpu_seconds();
    let sid = setup_case(api, dir, case)?;
    cpu.setup_s += cpu_delta(setup_start);
    let keys = parse_keys(case);
    for (idx, key) in keys.iter().enumerate() {
        let mut ke = engine::key_event::KeyEvent::new(0, 0);
        if !ke.parse(key) {
            return Err(format!("按键解析失败: {key}"));
        }
        let key_cpu = cpu_seconds();
        let start = Instant::now();
        api.process_key(sid, ke.keycode(), ke.modifier());
        // 首屏候选可见：宿主在 process_key 后立即读取当前菜单与 preedit。
        let ctx = api.get_context(sid);
        let commit = api.get_commit(sid);
        let elapsed = start.elapsed().as_micros().min(u64::MAX as u128) as u64;
        let delta = cpu_delta(key_cpu);
        black_box((ctx, commit));
        samples.record(elapsed, idx == 0);
        if idx == 0 {
            cpu.cold_keys_s += delta;
        } else {
            cpu.hot_keys_s += delta;
        }
        if idx % 50 == 0
            && let Some(rss) = rss_bytes()
        {
            samples.rss.push(rss);
        }
    }
    api.destroy_session(sid);
    Ok(())
}

fn run_suite(
    api: &mut api::XimeApi,
    dir: &Path,
    cases: &[Value],
    rounds: usize,
    samples: &mut Samples,
    cpu: &mut CpuBreakdown,
) -> Result<(), String> {
    for _ in 0..rounds {
        for case in cases {
            run_case(api, dir, case, samples, cpu)?;
        }
    }
    Ok(())
}

fn session_growth(
    api: &mut api::XimeApi,
    cases: &[Value],
    count: usize,
    samples: &mut Samples,
) -> Result<Value, String> {
    let Some(case) = cases
        .iter()
        .find(|c| parse_keys(c).len() >= 4 && c.get("schema").is_some_and(Value::is_string))
    else {
        return Err("会话增长基准缺少可用 case".to_string());
    };
    let schema = case
        .get("schema")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let keys = parse_keys(case);

    let baseline = rss_bytes();
    let mut first = None;
    let mut last = None;
    let mut checkpoints = Vec::new();
    let mut sids = Vec::with_capacity(count);
    let cpu_start = cpu_seconds();
    for i in 0..count {
        let sid = api.create_session();
        if !schema.is_empty() {
            api.switch_schema(sid, schema);
        }
        sids.push(sid);
        for (key_idx, key) in keys.iter().enumerate() {
            let mut ke = engine::key_event::KeyEvent::new(0, 0);
            if !ke.parse(key) {
                return Err(format!("按键解析失败: {key}"));
            }
            let start = Instant::now();
            api.process_key(sid, ke.keycode(), ke.modifier());
            black_box(api.get_context(sid));
            let elapsed = start.elapsed().as_micros().min(u64::MAX as u128) as u64;
            black_box(api.get_commit(sid));
            samples.record(elapsed, key_idx == 0);
        }
        if i == 0 {
            first = rss_bytes();
        }
        if (i == count - 1 || (i + 1) % 8 == 0)
            && let Some(rss) = rss_bytes()
        {
            checkpoints.push(json!({ "sessions": i + 1, "rss_mb": mb(rss) }));
        }
        last = rss_bytes();
    }
    let growth_cpu_s = cpu_delta(cpu_start);
    let growth_mb = first.zip(last).map(|(f, l)| mb(l.saturating_sub(f)));
    for sid in sids {
        api.destroy_session(sid);
    }
    let after_destroy_rss = rss_bytes();
    Ok(json!({
        "sessions": count,
        "schema": schema,
        "keys_per_session": keys.len(),
        "baseline_rss_mb": baseline.map(mb),
        "first_session_rss_mb": first.map(mb),
        "last_session_rss_mb": last.map(mb),
        "growth_mb": growth_mb,
        "after_destroy_rss_mb": after_destroy_rss.map(mb),
        "cpu_s": growth_cpu_s,
        "checkpoints": checkpoints,
    }))
}

// ---------------------------------------------------------------- 预算判定 --

fn latency_fields(prefix: &str, values: &mut [u64], out: &mut serde_json::Map<String, Value>) {
    values.sort_unstable();
    out.insert(format!("{prefix}p50_us"), json!(percentile(values, 0.50)));
    out.insert(format!("{prefix}p95_us"), json!(percentile(values, 0.95)));
    out.insert(format!("{prefix}p99_us"), json!(percentile(values, 0.99)));
    out.insert(
        format!("{prefix}max_us"),
        json!(values.last().copied().unwrap_or(0)),
    );
}

fn check_budget(report: &Value, budget: &Value) -> Vec<String> {
    let checks = [
        ("hot_p95_us", "hot_p95_us"),
        ("hot_p99_us", "hot_p99_us"),
        ("cold_p95_us", "cold_p95_us"),
        ("cpu_per_hot_key_us", "cpu_per_hot_key_us"),
        ("peak_rss_mb", "peak_rss_mb"),
        ("steady_rss_mb", "steady_rss_mb"),
        (
            "session_growth_mb_per_session",
            "session_growth_mb_per_session",
        ),
    ];
    let mut violations = Vec::new();
    for (limit_key, actual_key) in checks {
        let Some(limit) = budget.get(limit_key).and_then(Value::as_f64) else {
            continue;
        };
        let Some(actual) = report.get(actual_key).and_then(Value::as_f64) else {
            continue;
        };
        if actual > limit {
            violations.push(format!(
                "{actual_key}: 实测 {actual:.2} 超出预算 {limit:.2}"
            ));
        }
    }
    violations
}

fn main() -> Result<(), String> {
    let args = parse_args()?;
    let cases_text =
        std::fs::read_to_string(&args.cases).map_err(|e| format!("cases 读取失败: {e}"))?;
    let cases: Vec<Value> =
        serde_json::from_str(&cases_text).map_err(|e| format!("cases 解析失败: {e}"))?;
    let cases: Vec<Value> = match args.only {
        Some(ref name) => cases
            .into_iter()
            .filter(|c| c.get("name").and_then(Value::as_str) == Some(name.as_str()))
            .collect(),
        None => cases,
    };
    if cases.is_empty() {
        return Err("cases 为空".to_string());
    }
    let budget_text =
        std::fs::read_to_string(&args.budget).map_err(|e| format!("budget 读取失败: {e}"))?;
    let budget: Value =
        serde_json::from_str(&budget_text).map_err(|e| format!("budget 解析失败: {e}"))?;
    let dir = std::fs::canonicalize(&args.dir).map_err(|e| format!("dir 无效: {e}"))?;

    let mut api = api::XimeApi::new();
    api.set_distribution_identity(api::DistributionIdentity {
        distribution_name: "oracle".to_string(),
        ..Default::default()
    });
    api.set_data_dir(&dir);
    let deploy_start = Instant::now();
    if !args.no_deploy {
        api.deploy(&dir).map_err(|e| format!("deploy 失败: {e}"))?;
    }
    let deploy_ms = deploy_start.elapsed().as_millis();
    let rss_after_deploy = rss_bytes();

    let process_cpu_start = cpu_seconds();
    run_suite(
        &mut api,
        &dir,
        &cases,
        args.warmup,
        &mut Samples::default(),
        &mut CpuBreakdown::default(),
    )?;
    let mut samples = Samples::default();
    let mut cpu = CpuBreakdown::default();
    run_suite(
        &mut api,
        &dir,
        &cases,
        args.iterations,
        &mut samples,
        &mut cpu,
    )?;
    let steady_rss = median(&samples.rss);
    let peak_rss = peak_rss_bytes().max(rss_bytes());

    let mut session_samples = Samples::default();
    let growth = if args.sessions > 0 {
        session_growth(&mut api, &cases, args.sessions, &mut session_samples)?
    } else {
        json!({ "sessions": 0 })
    };

    let mut all = samples.all.clone();
    all.extend(session_samples.all);
    let mut cold = samples.cold.clone();
    cold.extend(session_samples.cold);
    let mut hot = samples.hot.clone();
    hot.extend(session_samples.hot);
    let mut fields = serde_json::Map::new();
    latency_fields("", &mut all, &mut fields);
    latency_fields("cold_", &mut cold, &mut fields);
    latency_fields("hot_", &mut hot, &mut fields);

    let total_cpu = cpu_delta(process_cpu_start);
    let cpu_keys_s = cpu.cold_keys_s + cpu.hot_keys_s;
    let cpu_per_key_us = if samples.all.is_empty() {
        0.0
    } else {
        cpu_keys_s * 1e6 / samples.all.len() as f64
    };
    let cpu_per_hot_key_us = if samples.hot.is_empty() {
        0.0
    } else {
        cpu.hot_keys_s * 1e6 / samples.hot.len() as f64
    };
    let cpu_per_cold_key_us = if samples.cold.is_empty() {
        0.0
    } else {
        cpu.cold_keys_s * 1e6 / samples.cold.len() as f64
    };
    let growth_mb = growth.get("growth_mb").and_then(Value::as_f64);
    let growth_per_session = growth_mb
        .zip((args.sessions > 0).then_some(args.sessions as f64))
        .map(|(total, count)| total / count);

    let mut report = serde_json::Map::new();
    report.insert("cases".to_string(), json!(cases.len()));
    report.insert("iterations".to_string(), json!(args.iterations));
    report.insert("warmup".to_string(), json!(args.warmup));
    report.insert("keys".to_string(), json!(all.len()));
    report.insert("deploy_ms".to_string(), json!(deploy_ms));
    for (k, v) in fields {
        report.insert(k, v);
    }
    report.insert("cpu_total_s".to_string(), json!(total_cpu));
    report.insert("setup_cpu_s".to_string(), json!(cpu.setup_s));
    report.insert("cold_key_cpu_s".to_string(), json!(cpu.cold_keys_s));
    report.insert("hot_key_cpu_s".to_string(), json!(cpu.hot_keys_s));
    report.insert("cpu_per_key_us".to_string(), json!(cpu_per_key_us));
    report.insert("cpu_per_hot_key_us".to_string(), json!(cpu_per_hot_key_us));
    report.insert(
        "cpu_per_cold_key_us".to_string(),
        json!(cpu_per_cold_key_us),
    );
    report.insert(
        "rss_after_deploy_mb".to_string(),
        json!(rss_after_deploy.map(mb)),
    );
    report.insert(
        "steady_rss_mb".to_string(),
        json!((steady_rss > 0).then(|| mb(steady_rss))),
    );
    report.insert("peak_rss_mb".to_string(), json!(peak_rss.map(mb)));
    report.insert("session_growth".to_string(), growth);
    report.insert("session_growth_mb".to_string(), json!(growth_mb));
    report.insert(
        "session_growth_mb_per_session".to_string(),
        json!(growth_per_session),
    );
    let report = Value::Object(report);

    if let Some(path) = &args.json_out {
        let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("写入报告失败: {e}"))?;
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
    );

    let violations = check_budget(&report, &budget);
    if violations.is_empty() {
        println!("== 达到预算 ==");
        Ok(())
    } else {
        for item in &violations {
            eprintln!("超预算: {item}");
        }
        println!("== 未达到预算（{} 项）==", violations.len());
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentile_and_median_handle_boundaries() {
        assert_eq!(percentile(&[], 0.95), 0);
        assert_eq!(percentile(&[42], 0.95), 42);
        assert_eq!(percentile(&[10, 20, 30, 40], 0.5), 30);
        assert_eq!(median(&[10, 20, 30, 40]), 30);
        assert_eq!(percentile(&[10, 20, 30, 40], 0.95), 40);
    }

    #[test]
    fn latency_fields_cover_cold_hot_and_all() {
        let mut fields = serde_json::Map::new();
        latency_fields("", &mut [10, 20, 30], &mut fields);
        latency_fields("hot_", &mut [5, 15], &mut fields);
        assert_eq!(fields["p50_us"], json!(20));
        assert_eq!(fields["p95_us"], json!(30));
        assert_eq!(fields["hot_p95_us"], json!(15));
        assert_eq!(fields["hot_max_us"], json!(15));
    }

    #[test]
    fn check_budget_reports_only_violations() {
        let report = json!({ "hot_p95_us": 1200.0, "peak_rss_mb": 600.0 });
        let budget = json!({
            "hot_p95_us": 2000.0,
            "peak_rss_mb": 512.0,
            "session_growth_mb_per_session": 1.0
        });
        let violations = check_budget(&report, &budget);
        assert_eq!(violations.len(), 1);
        assert!(violations[0].contains("peak_rss_mb"));
    }
}
