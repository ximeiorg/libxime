//! `rime_api` 与 `log` 全局的宿主面。
//!
//! 对齐 C++ 参考 `plugins/lua/src/types.cc` 的 `RimeApiReg`（读
//! `Service::deployer()` 字段与 boost::regex）与 `LogReg`（glog 宏）。

#[cfg(not(unix))]
use std::sync::OnceLock;
#[cfg(not(unix))]
use std::time::Instant;

use luna_core::runtime::value::Value;
use luna_core::vm::{LuaError, Vm};

use crate::convert::lua_bytes;

/// 参考实现版本：librime `CMakeLists.txt` `set(rime_version 1.18.0)`，
/// `RimeApiReg::get_rime_version` 返回 `rime_get_api()->get_version()`。
const RIME_VERSION: &str = "1.18.0";

/// `get_time_ms` 的单调钟起点（非 Unix 平台回退）。
#[cfg(not(unix))]
static STEADY_EPOCH: OnceLock<Instant> = OnceLock::new();

/// 与 C++ `std::chrono::steady_clock::now().time_since_epoch()` 对齐的毫秒数。
#[cfg(unix)]
fn steady_monotonic_millis() -> i64 {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // libc++ 在 macOS 使用 CLOCK_MONOTONIC_RAW 实现 steady_clock；
    // libstdc++/Linux 使用 CLOCK_MONOTONIC。
    #[cfg(target_os = "macos")]
    let clock = libc::CLOCK_MONOTONIC_RAW;
    #[cfg(not(target_os = "macos"))]
    let clock = libc::CLOCK_MONOTONIC;
    // SAFETY: `ts` 是指向有效 timespec 的可写指针。
    if unsafe { libc::clock_gettime(clock, &mut ts) } != 0 {
        return 0;
    }
    (i128::from(ts.tv_sec) * 1000 + i128::from(ts.tv_nsec) / 1_000_000) as i64
}

#[cfg(not(unix))]
fn steady_monotonic_millis() -> i64 {
    let start = STEADY_EPOCH.get_or_init(Instant::now);
    start.elapsed().as_millis() as i64
}

pub(crate) fn native_api_rime_version(vm: &mut Vm, fs: u32, _nargs: u32) -> Result<u32, LuaError> {
    let value = Value::Str(vm.heap.intern(RIME_VERSION.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}

pub(crate) fn native_api_monotonic_ms(vm: &mut Vm, fs: u32, _nargs: u32) -> Result<u32, LuaError> {
    Ok(vm.nat_return(fs, &[Value::Int(steady_monotonic_millis())]))
}

/// C++ `LogReg`：`log.info/warning/error` → glog 宏。这里落到 stderr
/// （与 prelude/组件错误输出一致；oracle 差分不采集 stderr）。
pub(crate) fn native_api_log(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let level = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    eprintln!("lua log.{level}: {text}");
    Ok(vm.nat_return(fs, &[]))
}

fn compile_pattern(pattern: &str) -> Result<regex::Regex, LuaError> {
    // 非法 pattern 时输出原因到 stderr 便于排查，并转 lua error，
    // 与 C++ `boost::regex` 构造失败抛错的可见行为一致。
    regex::Regex::new(pattern).map_err(|error| {
        eprintln!("lua rime_api regex error: {error}");
        LuaError::new(Value::Nil)
    })
}

/// C++ `regex_match`：`boost::regex_match` 要求整个目标串命中。
pub(crate) fn native_api_regex_match(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let pattern = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let re = compile_pattern(&pattern)?;
    let whole = re.captures(&text).is_some_and(|caps| {
        let m = caps.get(0).expect("capture group 0");
        m.start() == 0 && m.end() == text.len()
    });
    Ok(vm.nat_return(fs, &[Value::Bool(whole)]))
}

/// C++ `regex_search`：成功返回全部捕获组（含整组）的字符串数组，
/// 未参与匹配的组为空串；失败返回 nil（boost 返回空 optional）。
pub(crate) fn native_api_regex_search(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let pattern = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let re = compile_pattern(&pattern)?;
    let Some(caps) = re.captures(&text) else {
        return Ok(vm.nat_return(fs, &[Value::Nil]));
    };
    let groups: Vec<String> = (0..caps.len())
        .map(|i| {
            caps.get(i)
                .map_or(String::new(), |m| m.as_str().to_string())
        })
        .collect();
    let mut builder = vm.new_table();
    for (index, group) in groups.iter().enumerate() {
        builder = builder.try_with(index as i64 + 1, group.as_str())?;
    }
    let table = builder.build();
    Ok(vm.nat_return(fs, &[Value::Table(table)]))
}

/// boost `format_all` 的替换格式串：`$&`（整个匹配）、`$N`、`` $` ``（前缀）、
/// `$'`（后缀）、`$$`（字面 `$`）；其余字符原样。
fn boost_format(fmt: &str, caps: &regex::Captures, text: &str) -> String {
    let mut out = String::new();
    let mut chars = fmt.chars().peekable();
    let whole_start = caps.get(0).map_or(0, |m| m.start());
    let whole_end = caps.get(0).map_or(0, |m| m.end());
    while let Some(ch) = chars.next() {
        match ch {
            '$' => match chars.peek().copied() {
                Some('$') => {
                    chars.next();
                    out.push('$');
                }
                Some('&') => {
                    chars.next();
                    out.push_str(&text[whole_start..whole_end]);
                }
                Some('`') => {
                    chars.next();
                    out.push_str(&text[..whole_start]);
                }
                Some('\'') => {
                    chars.next();
                    out.push_str(&text[whole_end..]);
                }
                Some(d) if d.is_ascii_digit() => {
                    let mut num = String::new();
                    while let Some(d) = chars.peek().copied() {
                        if d.is_ascii_digit() {
                            num.push(d);
                            chars.next();
                        } else {
                            break;
                        }
                    }
                    let index: usize = num.parse().unwrap_or(0);
                    if let Some(m) = caps.get(index) {
                        out.push_str(m.as_str());
                    }
                }
                _ => out.push('$'),
            },
            _ => out.push(ch),
        }
    }
    out
}

/// C++ `regex_replace`：`boost::regex_replace` 默认替换全部匹配。
pub(crate) fn native_api_regex_replace(vm: &mut Vm, fs: u32, nargs: u32) -> Result<u32, LuaError> {
    let text = lua_bytes(&vm.nat_arg(fs, nargs, 0)).unwrap_or_default();
    let pattern = lua_bytes(&vm.nat_arg(fs, nargs, 1)).unwrap_or_default();
    let fmt = lua_bytes(&vm.nat_arg(fs, nargs, 2)).unwrap_or_default();
    let re = compile_pattern(&pattern)?;
    let replaced = re.replace_all(&text, |caps: &regex::Captures| {
        boost_format(&fmt, caps, &text)
    });
    let value = Value::Str(vm.heap.intern(replaced.as_bytes()));
    Ok(vm.nat_return(fs, &[value]))
}
