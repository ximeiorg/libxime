//! PinyinMap 与 C++ 参考实现的实时差分（需要本地 oracle，缺失时跳过）。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use plugin_t9::buffer::SyllableOption;
use plugin_t9::pinyin_map::{first_syllable_options, greedy_split, pinyin_to_digit_code};
use plugin_t9::preedit::normalize_pinyin_comment;

fn oracle_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("XIME_ORACLE_BIN") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle/build/rime_oracle");
    path.is_file().then_some(path)
}

fn format_options(options: &[SyllableOption]) -> String {
    options
        .iter()
        .map(|option| format!("{}:{}", option.pinyin, option.digit_length))
        .collect::<Vec<_>>()
        .join(",")
}

fn eval_line(line: &str) -> String {
    let fields: Vec<&str> = line.split('\t').collect();
    match fields.first().copied() {
        Some("options") => {
            let limit: usize = fields[2].parse().expect("max_results");
            format!(
                "options\t{}\t{}\t{}",
                fields[1],
                fields[2],
                format_options(&first_syllable_options(fields[1], limit))
            )
        }
        Some("greedy") => format!(
            "greedy\t{}\t{}",
            fields[1],
            format_options(&greedy_split(fields[1]))
        ),
        Some("code") => {
            let code = pinyin_to_digit_code(fields[1]).unwrap_or_else(|| "-".to_string());
            format!("code\t{}\t{}", fields[1], code)
        }
        Some("normalize") => format!(
            "normalize\t{}\t{}",
            fields[1],
            normalize_pinyin_comment(fields[1])
        ),
        other => panic!("未知输入行: {other:?} / {line:?}"),
    }
}

fn all_digit_strings(prefix: &str, remaining: usize, out: &mut Vec<String>) {
    if remaining == 0 {
        out.push(prefix.to_string());
        return;
    }
    for digit in "23456789".chars() {
        let mut next = prefix.to_string();
        next.push(digit);
        all_digit_strings(&next, remaining - 1, out);
    }
}

fn build_inputs() -> Vec<String> {
    let mut inputs = Vec::new();
    // 穷举 1..4 位数字：覆盖长度、顺序、首键回退与贪婪分割。
    for length in 1..=4 {
        let mut digits = Vec::new();
        all_digit_strings("", length, &mut digits);
        for value in digits {
            inputs.push(format!("options\t{value}\t12"));
            inputs.push(format!("greedy\t{value}"));
        }
    }
    for digits in [
        "54482", "544824", "242642", "9426494", "5448244", "9999999", "777777", "248264",
        "5448248", "4824824", "2222222", "1", "0", "1a", "abc", "５４", "²", "54#", " 54", "54 ",
    ] {
        inputs.push(format!("options\t{digits}\t12"));
        inputs.push(format!("greedy\t{digits}"));
    }
    for digits in [
        "", "54", "5", "2", "482", "543", "abc", "7", "777", "54482", "1",
    ] {
        for limit in [0usize, 1, 2, 3, 4, 5, 6, 12, 100] {
            inputs.push(format!("options\t{digits}\t{limit}"));
        }
    }
    for text in [
        "",
        "lì",
        "LÌ",
        "lì hù",
        "jì huà",
        "ji hua",
        "JĪ HUÀ",
        " JI ",
        "j@i",
        "zh'ang",
        "nǐ3",
        "〔jì〕",
        "@#$",
        "ü",
        "Ü",
        "ǖ",
        "ǘ",
        "ǚ",
        "ǜ",
        "ń",
        "ň",
        "ǹ",
        "ḿ",
        "Ń",
        "Ň",
        "Ǹ",
        "Ḿ",
        "İ",
        "中文abc",
        "a1b2",
        "v",
        "V",
        "āáǎà",
        "ēéěè",
        "īíǐì",
        "ōóǒò",
        "ūúǔù",
        "ǕǗǙǛ",
        "jì huà!",
        "ji( hua )",
        "你",
        "a\u{3000}b",
    ] {
        inputs.push(format!("code\t{text}"));
        inputs.push(format!("normalize\t{text}"));
    }
    inputs
}

fn run_oracle(oracle: &Path, input: &str) -> String {
    let mut child = Command::new(oracle)
        .arg("probe-pinyin-map")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn rime_oracle");
    let mut stdin = child.stdin.take().expect("stdin");
    let input = input.to_string();
    // 输入较大时需与 stdout 读取并行，避免管道写满互相阻塞。
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let output = child.wait_with_output().expect("wait oracle");
    writer.join().expect("join stdin writer");
    assert!(
        output.status.success(),
        "probe-pinyin-map failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("oracle stdout utf-8")
}

#[test]
fn pinyin_map_matches_cpp_reference() {
    let Some(oracle) = oracle_binary() else {
        eprintln!("skipped: C++ oracle not built");
        return;
    };
    let inputs = build_inputs();
    let input_text = format!("{}\n", inputs.join("\n"));
    let expected = inputs
        .iter()
        .map(|line| eval_line(line))
        .collect::<Vec<_>>()
        .join("\n");
    let actual = run_oracle(&oracle, &input_text);
    let actual = actual.strip_suffix('\n').unwrap_or(&actual);
    if actual != expected {
        for (index, (expected_line, actual_line)) in
            expected.lines().zip(actual.lines()).enumerate()
        {
            if expected_line != actual_line {
                panic!(
                    "第 {index} 行不一致（输入 {:?}）:\n  Rust:   {expected_line:?}\n  C++:    {actual_line:?}",
                    inputs[index]
                );
            }
        }
        panic!(
            "输出行数不一致: Rust {}, C++ {}",
            expected.lines().count(),
            actual.lines().count()
        );
    }
}
