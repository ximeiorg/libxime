//! T9 消费计算与 C++ 参考实现的实时差分（需要本地 oracle，缺失时跳过）。

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use plugin_t9::buffer::SyllableOption;
use plugin_t9::right_commit_utils::{
    ConsumedResultStatus, compute_consumed_digits_from_pinyin, is_all_selected_consumed,
    is_full_commit_by_jianpin_alignment, parse_syllables, should_full_commit_in_selection,
};

fn oracle_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("XIME_ORACLE_BIN") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle/build/rime_oracle");
    path.is_file().then_some(path)
}

fn parse_history(encoded: &str) -> Vec<SyllableOption> {
    if encoded.is_empty() {
        return Vec::new();
    }
    encoded
        .split('|')
        .filter(|item| !item.is_empty())
        .map(|item| match item.rsplit_once(':') {
            Some((pinyin, length)) => {
                SyllableOption::new(pinyin, length.parse().expect("digit length"))
            }
            None => SyllableOption::new(item, 0),
        })
        .collect()
}

fn status_name(status: ConsumedResultStatus) -> &'static str {
    match status {
        ConsumedResultStatus::FullMatch => "full",
        ConsumedResultStatus::PartialMatch => "partial",
        ConsumedResultStatus::NoMatch => "nomatch",
    }
}

fn eval_line(line: &str) -> String {
    let fields: Vec<&str> = line.split('\t').collect();
    match fields.first().copied() {
        Some("parse") => format!(
            "parse\t{}\t{}",
            fields[1],
            parse_syllables(fields[1]).join("|")
        ),
        Some("consumed") => {
            let candidate = (fields[2] == "1").then_some(fields[3]);
            let result = compute_consumed_digits_from_pinyin(fields[1], candidate);
            format!(
                "consumed\t{}\t{}\t{}\t{}\t{}",
                fields[1],
                fields[2],
                fields[3],
                result.consumed_digits,
                status_name(result.status)
            )
        }
        Some("jianpin") => {
            let syllables = parse_syllables(fields[2]);
            let matched = is_full_commit_by_jianpin_alignment(fields[1], &syllables);
            format!(
                "jianpin\t{}\t{}\t{}",
                fields[1],
                fields[2],
                usize::from(matched)
            )
        }
        Some("allselected") => {
            let syllables = parse_syllables(fields[2]);
            let history = parse_history(fields[3]);
            let matched = is_all_selected_consumed(fields[1], &syllables, &history);
            format!(
                "allselected\t{}\t{}\t{}\t{}",
                fields[1],
                fields[2],
                fields[3],
                usize::from(matched)
            )
        }
        Some("shouldfull") => {
            let consumed: i32 = fields[1].parse().expect("consumed");
            let non_selected: i32 = fields[2].parse().expect("non_selected");
            let candidate = (fields[4] == "1").then_some(fields[5]);
            let matched = should_full_commit_in_selection(
                consumed,
                non_selected,
                fields[3],
                candidate,
                fields[6],
            );
            format!(
                "shouldfull\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                fields[1],
                fields[2],
                fields[3],
                fields[4],
                fields[5],
                fields[6],
                usize::from(matched)
            )
        }
        other => panic!("未知输入行: {other:?} / {line:?}"),
    }
}

fn build_inputs() -> Vec<String> {
    let mut inputs = Vec::new();
    for comment in [
        "",
        "ji",
        "ji hua",
        "  zhe   li  ",
        "pi'h",
        "ji 123 hua",
        "ji'hua'le",
        "  ",
        "123",
        "ji\u{3000}hua",
        "jì huà",
        "ji,hua",
        "a'b'c",
        "ji  hua",
        "'",
        "123a",
        "a123",
        "zh'ang",
        "ji hua 123",
        "jì",
        "JĪ HUÀ",
        "j’i",
        " ji",
        "ji ",
        "ji''hua",
        "   '  ji  ' ",
    ] {
        inputs.push(format!("parse\t{comment}"));
    }
    let segments = [
        "", "0", "1", "2", "5", "54", "54482", "9435", "94356", "96636", "23744", "542", "482",
        "222", "abc", "54あ", "５４",
    ];
    let candidates = [
        None,
        Some(""),
        Some("ji"),
        Some("ji hua"),
        Some("j"),
        Some("zhe li"),
        Some("yong dong"),
        Some("lì huà"),
        Some("ji'hua"),
        Some("j@i"),
        Some("a b c"),
        Some("bo ji"),
        Some("bo"),
        Some("你好"),
        Some("  ji  hua "),
        Some("b"),
        Some("z"),
        Some("k1e"),
        Some("ji 123"),
        Some("jì"),
        Some("JĪ HUÀ"),
        Some("j’i"),
    ];
    for segment in segments {
        for candidate in candidates {
            match candidate {
                Some(candidate) => {
                    inputs.push(format!("consumed\t{segment}\t1\t{candidate}"));
                }
                None => inputs.push(format!("consumed\t{segment}\t0\t")),
            }
        }
    }
    for selected in ["khe", "k1e", "ji", "j", "lì", "", "b"] {
        for comment in [
            "ka ha er",
            "ka ha",
            "ba ha er",
            "",
            "ka",
            "ha er",
            "ka ha er ji",
        ] {
            inputs.push(format!("jianpin\t{selected}\t{comment}"));
        }
    }
    for buffer in ["pih", "pi", "pihua", ""] {
        for comment in ["pi", "pi h", "ji h", "pih", "pi hua"] {
            for history in ["", "pi:2|h:1", "pi:2", "ji:2|h:1", "pi:2|h:1|a:1", "pi:1"] {
                inputs.push(format!("allselected\t{buffer}\t{comment}\t{history}"));
            }
        }
    }
    for consumed in [0, 2, 4] {
        for non_selected in [0, 4] {
            for remaining in ["", "6"] {
                for candidate in [
                    None,
                    Some(""),
                    Some("li gu b"),
                    Some("li gu da"),
                    Some("a b"),
                    Some("lì gù b"),
                ] {
                    for selected in ["b", "ba", "pi", ""] {
                        match candidate {
                            Some(candidate) => inputs.push(format!(
                                "shouldfull\t{consumed}\t{non_selected}\t{remaining}\t1\t{candidate}\t{selected}"
                            )),
                            None => inputs.push(format!(
                                "shouldfull\t{consumed}\t{non_selected}\t{remaining}\t0\t\t{selected}"
                            )),
                        }
                    }
                }
            }
        }
    }
    inputs
}

fn run_oracle(oracle: &Path, input: &str) -> String {
    let mut child = Command::new(oracle)
        .arg("probe-right-commit-utils")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn rime_oracle");
    let mut stdin = child.stdin.take().expect("stdin");
    let input = input.to_string();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let output = child.wait_with_output().expect("wait oracle");
    writer.join().expect("join stdin writer");
    assert!(
        output.status.success(),
        "probe-right-commit-utils failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("oracle stdout utf-8")
}

#[test]
fn right_commit_utils_match_cpp_reference() {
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
