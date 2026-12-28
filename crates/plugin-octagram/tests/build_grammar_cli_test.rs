//! `build_grammar` CLI 契约：stdin/文件输入、金文件、错误码与空输入。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use plugin_octagram::encoding::encode;
use plugin_octagram::{GramDb, Match};

const BIN: &str = env!("CARGO_BIN_EXE_build_grammar");

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xime-w6-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn run_cli(args: &[&str], cwd: &Path, stdin: &str) -> std::process::Output {
    let mut child = Command::new(BIN)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn build_grammar");
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(stdin.as_bytes());
    }
    child.wait_with_output().expect("wait build_grammar")
}

fn score(weight: f64) -> i32 {
    (weight.ln() * GramDb::VALUE_SCALE) as i32
}

#[test]
fn cli_matches_golden_from_stdin_and_file() {
    let dir = temp_dir("golden");
    let input_path = data_dir().join("build_grammar_input.txt");
    let golden = std::fs::read(data_dir().join("build_grammar.golden")).unwrap();
    let input = std::fs::read_to_string(&input_path).unwrap();

    let output = run_cli(&["zh"], &dir, &input);
    assert!(
        output.status.success(),
        "stdin 构建失败: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let from_stdin = std::fs::read(dir.join("zh.gram")).unwrap();
    assert_eq!(from_stdin, golden, "stdin 产物与金文件不一致");

    let output_path = dir.join("custom.gram");
    let output = run_cli(
        &[
            "-i",
            input_path.to_str().unwrap(),
            "-o",
            output_path.to_str().unwrap(),
            "other",
        ],
        &dir,
        "",
    );
    assert!(
        output.status.success(),
        "文件构建失败: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(std::fs::read(&output_path).unwrap(), golden);

    let output = run_cli(&[], &dir, &input);
    assert!(output.status.success());
    assert_eq!(
        std::fs::read(dir.join("zh-hant.gram")).unwrap(),
        golden,
        "缺省语言应为 zh-hant"
    );

    let db = GramDb::open(dir.join("zh.gram")).expect("打开金文件产物");
    assert_eq!(
        db.lookup(&encode("你"), &encode("好")),
        vec![Match {
            length: encode("好").len(),
            value: score(2.0),
        }]
    );
    assert_eq!(
        db.lookup(&encode("世"), &encode("界")),
        vec![Match {
            length: encode("界").len(),
            value: score(3.0),
        }]
    );
    assert_eq!(
        db.lookup(&encode("あ"), &encode("い")),
        vec![Match {
            length: encode("い").len(),
            value: score(4.0),
        }]
    );
    assert_eq!(
        db.lookup(&encode("你好"), &encode("世界")),
        vec![Match {
            length: encode("世界").len(),
            value: score(5.0),
        }]
    );
    assert!(db.lookup(&encode("你"), &encode("界")).is_empty());

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn cli_reports_errors_and_handles_empty_input() {
    let dir = temp_dir("errors");

    let cases = [
        ("你好\n", 1, "权重"),
        ("你好 abc\n", 1, "无效权重"),
        ("你好 0\n", 1, "有限正数"),
        ("你好 inf\n", 1, "有限正数"),
    ];
    for (input, code, message) in cases {
        let output = run_cli(&["zh"], &dir, input);
        assert_eq!(output.status.code(), Some(code), "输入: {input:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(message),
            "stderr 缺少 {message:?}: {stderr}"
        );
        assert!(
            !dir.join("zh.gram").exists(),
            "输入失败时不应写出文件: {input:?}"
        );
    }

    let missing = dir.join("no-such-input.txt");
    let output = run_cli(&["-i", missing.to_str().unwrap(), "zh"], &dir, "");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("读取"));

    for args in [vec!["--no-such-option"], vec!["--input"], vec!["zh", "en"]] {
        let output = run_cli(&args, &dir, "");
        assert_eq!(output.status.code(), Some(2), "参数: {args:?}");
    }

    let output = run_cli(&["--help"], &dir, "");
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("用法"));

    let output = run_cli(&["zh"], &dir, "  \n");
    assert!(output.status.success());
    let db = GramDb::open(dir.join("zh.gram")).expect("空输入产物应可打开");
    assert!(db.lookup(&encode("你"), &encode("好")).is_empty());

    let _ = std::fs::remove_dir_all(dir);
}
