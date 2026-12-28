//! `build_grammar` CLI：从 stdin 或文件读取 `key value` 词条并生成 `.gram`。
//!
//! 默认行为对齐参考工具：位置参数为语言（缺省 `zh-hant`），输出到当前目录的
//! `<language>.gram`，输入为空白分隔的 `key value` 对。

use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use plugin_octagram::GramDbBuilder;

const DEFAULT_LANGUAGE: &str = "zh-hant";

const USAGE: &str = "\
用法: build_grammar [选项] [LANGUAGE]

构建 Octagram 的 `<LANGUAGE>.gram`（缺省语言 zh-hant）。

输入为空白分隔的 `key value` 对，默认从 stdin 读取；value 为有限正数，
入库时按 `ln(value) * 10000` 转成整数分值。

选项:
  -i, --input <FILE>   从文件读取词条
  -o, --output <FILE>  写入指定路径（默认 `<LANGUAGE>.gram`）
  -h, --help           显示本帮助
";

enum CliError {
    Usage(String),
    Runtime(String),
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) | Self::Runtime(message) => f.write_str(message),
        }
    }
}

struct Options {
    language: String,
    input: Option<PathBuf>,
    output: Option<PathBuf>,
}

fn parse_args() -> Result<Option<Options>, CliError> {
    let mut options = Options {
        language: DEFAULT_LANGUAGE.to_string(),
        input: None,
        output: None,
    };
    let mut language_set = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "-i" | "--input" => {
                let value = args
                    .next()
                    .ok_or_else(|| CliError::Usage("--input 需要文件路径".to_string()))?;
                options.input = Some(PathBuf::from(value));
            }
            "-o" | "--output" => {
                let value = args
                    .next()
                    .ok_or_else(|| CliError::Usage("--output 需要文件路径".to_string()))?;
                options.output = Some(PathBuf::from(value));
            }
            _ if arg.starts_with("--input=") => {
                let value = &arg["--input=".len()..];
                if value.is_empty() {
                    return Err(CliError::Usage("--input 需要文件路径".to_string()));
                }
                options.input = Some(PathBuf::from(value));
            }
            _ if arg.starts_with("--output=") => {
                let value = &arg["--output=".len()..];
                if value.is_empty() {
                    return Err(CliError::Usage("--output 需要文件路径".to_string()));
                }
                options.output = Some(PathBuf::from(value));
            }
            _ if arg.starts_with('-') => {
                return Err(CliError::Usage(format!("未知选项: {arg}")));
            }
            _ => {
                if language_set {
                    return Err(CliError::Usage(format!("多余的位置参数: {arg}")));
                }
                options.language = arg;
                language_set = true;
            }
        }
    }
    Ok(Some(options))
}

fn read_input(path: Option<&Path>) -> Result<String, CliError> {
    match path {
        Some(path) => {
            let bytes = fs::read(path).map_err(|error| {
                CliError::Runtime(format!("读取 {} 失败: {error}", path.display()))
            })?;
            String::from_utf8(bytes)
                .map_err(|_| CliError::Runtime(format!("{} 不是合法 UTF-8", path.display())))
        }
        None => {
            let mut text = String::new();
            io::stdin()
                .read_to_string(&mut text)
                .map_err(|error| CliError::Runtime(format!("读取 stdin 失败: {error}")))?;
            Ok(text)
        }
    }
}

fn parse_pairs(text: &str) -> Result<Vec<(String, f64)>, CliError> {
    let mut tokens = text.split_whitespace();
    let mut data = Vec::new();
    while let Some(key) = tokens.next() {
        let Some(raw) = tokens.next() else {
            return Err(CliError::Runtime(format!("词条缺少权重: {key}")));
        };
        let weight: f64 = raw
            .parse()
            .map_err(|_| CliError::Runtime(format!("无效权重: {raw}")))?;
        if !weight.is_finite() || weight <= 0.0 {
            return Err(CliError::Runtime(format!("权重必须为有限正数: {raw}")));
        }
        data.push((key.to_string(), weight));
    }
    Ok(data)
}

fn run() -> Result<(), CliError> {
    let Some(options) = parse_args()? else {
        print!("{USAGE}");
        return Ok(());
    };
    let text = read_input(options.input.as_deref())?;
    let data = parse_pairs(&text)?;
    let image = GramDbBuilder::build_text(&data)
        .map_err(|error| CliError::Runtime(format!("构建 .gram 失败: {error}")))?;
    let output = options
        .output
        .unwrap_or_else(|| PathBuf::from(format!("{}.gram", options.language)));
    fs::write(&output, image)
        .map_err(|error| CliError::Runtime(format!("写入 {} 失败: {error}", output.display())))?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(CliError::Usage(message)) => {
            eprintln!("build_grammar: {message}");
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
        Err(CliError::Runtime(message)) => {
            eprintln!("build_grammar: {message}");
            ExitCode::from(1)
        }
    }
}
