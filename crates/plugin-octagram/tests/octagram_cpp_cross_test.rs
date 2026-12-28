//! W6.2：Octagram 编码向量与 `.gram` 二进制互操作交叉测试。
//!
//! 需要本地构建的参考 oracle 与 `build_grammar`（`tools/oracle/build`）；
//! 不存在时跳过。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use plugin_octagram::encoding::encode;
use plugin_octagram::{GramDb, GramDbBuilder, Octagram};

fn oracle_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("XIME_ORACLE_BIN") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tools/oracle/build/rime_oracle");
    path.is_file().then_some(path)
}

fn grammar_builder() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("XIME_BUILD_GRAMMAR") {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tools/oracle/build/librime/plugins/librime-octagram/bin/build_grammar");
    path.is_file().then_some(path)
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xime-w6-gram-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn parse_hex_line(line: &str) -> Vec<u8> {
    line.split_whitespace()
        .map(|part| u8::from_str_radix(part, 16).unwrap())
        .collect()
}

fn parse_lookup_output(text: &str) -> Vec<(usize, i32)> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let mut parts = line.split_whitespace();
            let length = parts.next().unwrap().parse().unwrap();
            let value = parts.next().unwrap().parse().unwrap();
            (length, value)
        })
        .collect()
}

fn probe_lookup(oracle: &Path, gram: &Path, context: &str, word: &str) -> Vec<(usize, i32)> {
    let output = Command::new(oracle)
        .arg("probe-gram-lookup")
        .arg(gram)
        .arg(context)
        .arg(word)
        .output()
        .expect("run oracle probe-gram-lookup");
    assert!(
        output.status.success(),
        "probe-gram-lookup failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    parse_lookup_output(&String::from_utf8_lossy(&output.stdout))
}

#[test]
fn cpp_encoding_vectors_match_reference() {
    let Some(oracle) = oracle_binary() else {
        eprintln!("skipped: C++ oracle not built");
        return;
    };
    let samples = [
        "你",
        "你好世界",
        "あ",
        "カ",
        "한",
        "Привет",
        "😀",
        "𠀀",
        "，。",
        "abc",
        "0~",
    ];
    let output = Command::new(&oracle)
        .arg("probe-encode")
        .args(samples)
        .output()
        .expect("run oracle probe-encode");
    assert!(
        output.status.success(),
        "probe-encode failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), samples.len());
    for (sample, line) in samples.iter().zip(lines) {
        assert_eq!(
            encode(sample),
            parse_hex_line(line),
            "编码向量与参考实现不一致: {sample:?}"
        );
    }
}

/// 覆盖 CJK、扩展区、假名、西里尔、emoji、标点与 Hangul 的互操作数据。
fn interop_pairs() -> Vec<(&'static str, &'static str, f64)> {
    vec![
        ("你好", "世界", 2.0),
        ("あ", "い", 3.5),
        ("한", "글", 4.25),
        ("Привет", "Мир", 5.0),
        ("😀", "😁", 6.0),
        ("𠀀", "𠀁", 7.5),
        ("，", "。", 8.0),
    ]
}

fn assert_interop_both_directions(oracle: &Path, builder: &Path, dir: &Path) {
    let pairs = interop_pairs();
    // 编码后的 key 必须互不碰撞，否则 darts 只保留其中一个。
    let mut unique_keys = BTreeMap::new();
    for (context, word, _) in &pairs {
        let key = format!("{context}{word}");
        let encoded = encode(&key);
        if let Some(previous) = unique_keys.insert(encoded, key.clone()) {
            panic!("测试数据编码碰撞: {previous} 与 {key}");
        }
    }

    // C++ build_grammar 产物 → Rust 读取。
    let cpp_dir = dir.join("cpp");
    std::fs::create_dir_all(&cpp_dir).unwrap();
    let mut input = String::new();
    for (context, word, weight) in &pairs {
        input.push_str(&format!("{context}{word} {weight}\n"));
    }
    let mut child = Command::new(builder)
        .arg("zh")
        .current_dir(&cpp_dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn build_grammar");
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().expect("wait build_grammar");
    assert!(
        output.status.success(),
        "build_grammar failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let cpp_gram = cpp_dir.join("zh.gram");
    assert!(
        cpp_gram.is_file(),
        "build_grammar 未生成 {}",
        cpp_gram.display()
    );
    let cpp_db = std::sync::Arc::new(GramDb::open(&cpp_gram).expect("Rust 读取 C++ .gram"));
    // 真实 C++ 产物直接驱动 Rust grammar 评分（区别于假 Grammar）。
    let grammar = Octagram::new(Default::default(), Some(cpp_db.clone()));
    assert!(grammar.query("你好", "世界", false) > -12.0);
    for (context, word, _) in &pairs {
        let rust_matches: Vec<(usize, i32)> = cpp_db
            .lookup(&encode(context), &encode(word))
            .into_iter()
            .map(|item| (item.length, item.value))
            .collect();
        let cpp_matches = probe_lookup(oracle, &cpp_gram, context, word);
        assert_eq!(
            rust_matches, cpp_matches,
            "Rust 读取 C++ .gram 查询不一致: {context}+{word}"
        );
        assert!(
            !rust_matches.is_empty(),
            "C++ .gram 应命中 {context}+{word}"
        );
    }

    // Rust GramDbBuilder 产物 → C++ 读取并查询。
    let rust_gram = dir.join("rust.gram");
    let mut data: Vec<(String, f64)> = pairs
        .iter()
        .map(|(context, word, weight)| (format!("{context}{word}"), *weight))
        .collect();
    // 额外填充 CJK 词条，接近真实小模型规模。
    for index in 0..1024u32 {
        let a = char::from_u32(0x4E00 + index % 1024).unwrap();
        let b = char::from_u32(0x4E00 + (index * 7 + 3) % 1024).unwrap();
        data.push((format!("{a}{b}世"), 1.0 + f64::from(index % 17)));
    }
    GramDbBuilder::save(&rust_gram, &data).expect("Rust 写 .gram");
    let rust_db = GramDb::open(&rust_gram).expect("重新打开 Rust .gram");
    let file_size = std::fs::metadata(&rust_gram).unwrap().len();
    assert!(file_size > 1024, "Rust .gram 过小: {file_size}");
    for (context, word, _) in &pairs {
        let rust_matches: Vec<(usize, i32)> = rust_db
            .lookup(&encode(context), &encode(word))
            .into_iter()
            .map(|item| (item.length, item.value))
            .collect();
        let cpp_matches = probe_lookup(oracle, &rust_gram, context, word);
        assert_eq!(
            cpp_matches, rust_matches,
            "C++ 读取 Rust .gram 查询不一致: {context}+{word}"
        );
        assert!(!rust_matches.is_empty());
    }
}

#[test]
fn gram_binary_interops_with_cpp() {
    let (Some(oracle), Some(builder)) = (oracle_binary(), grammar_builder()) else {
        eprintln!("skipped: C++ oracle or build_grammar not built");
        return;
    };
    let dir = temp_dir("interop");
    assert_interop_both_directions(&oracle, &builder, &dir);
    let _ = std::fs::remove_dir_all(dir);
}
