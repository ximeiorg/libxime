//! 与 librime 的候选对齐测试（rime-wubi 方案包）。
//!
//! 基准文件 `tests/data/rime-wubi-2.2.2.librime.json` 由 C++ 版 librime 生成：
//!
//! ```text
//! tools/librime-oracle/build.sh                      # 编译基准生成器
//! tools/align/update-golden.sh <rime-wubi-2.2.2 目录> # 重新生成基准
//! ```
//!
//! 方案包来自 <https://github.com/kingzcheung/rime-wubi/releases>；测试用环境变量
//! `RIME_WUBI_DIR` 指向解压后的目录（未设置时跳过，便于本地无包环境跑全量测试）。
//!
//! 比较内容：同一串编码下，**上屏文本**与**当前页前 5 条候选**都要和 librime 一致。

use std::path::{Path, PathBuf};

use serde::Deserialize;
use std::collections::BTreeMap;

use api::XimeApi;

/// 已记录的差异（code → 原因）。它们会被打印但不判失败，其余任何差异一律失败。
///
/// 这份清单只允许缩小：修好一条就删一条。
const KNOWN_DIFFS: &str = include_str!("data/known-diffs.json");

#[derive(Debug, Deserialize)]
struct Golden {
    schema: String,
    entries: Vec<GoldenEntry>,
}

#[derive(Debug, Deserialize)]
struct GoldenEntry {
    code: String,
    commit: Option<String>,
    candidates: Vec<String>,
}

/// 包目录 → 可写的临时用户目录（部署会写大量产物，别污染原始包）。
fn prepare_user_dir(pkg: &Path) -> PathBuf {
    let user = std::env::temp_dir().join(format!(
        "libxime-align-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let _ = std::fs::remove_dir_all(&user);
    std::fs::create_dir_all(&user).expect("create user dir");
    copy_tree(pkg, &user);
    user
}

fn copy_tree(from: &Path, to: &Path) {
    let entries =
        std::fs::read_dir(from).unwrap_or_else(|e| panic!("read {}: {e}", from.display()));
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        // 只复制方案素材；不带部署产物与用户定制。
        if name_str == "build" || name_str.starts_with('.') {
            continue;
        }
        let src = entry.path();
        let dest = to.join(&name);
        if src.is_dir() {
            std::fs::create_dir_all(&dest).expect("mkdir");
            copy_tree(&src, &dest);
        } else if name_str.ends_with(".yaml")
            || name_str.ends_with(".txt")
            || name_str.ends_with(".json")
        {
            let _ = std::fs::copy(&src, &dest);
        }
    }
}

#[test]
fn candidates_align_with_librime() {
    let Ok(pkg) = std::env::var("RIME_WUBI_DIR") else {
        eprintln!("跳过：未设置 RIME_WUBI_DIR（指向解压后的 rime-wubi 方案包目录）");
        return;
    };
    let pkg = PathBuf::from(pkg);
    assert!(pkg.is_dir(), "RIME_WUBI_DIR 不是目录: {}", pkg.display());

    let golden: Golden = serde_json::from_str(include_str!("data/rime-wubi-2.2.2.librime.json"))
        .expect("golden json");

    let user = prepare_user_dir(&pkg);
    let mut api = XimeApi::new();
    api.set_data_dir(&user);
    api.deploy(&user).expect("deploy");
    let session = api.create_session();
    assert!(
        api.switch_schema(session, &golden.schema),
        "切换方案 {} 失败",
        golden.schema
    );

    let known: BTreeMap<String, String> =
        serde_json::from_str(KNOWN_DIFFS).expect("known-diffs.json");
    let mut diffs: Vec<String> = Vec::new();
    let mut known_hits: Vec<String> = Vec::new();
    for entry in &golden.entries {
        api.set_input(session, "");
        // 上屏文本是会话内“最近一次”，要先记下旧值，否则上一轮的提交会串到这一轮。
        let before_commit = api.committed_text(session);
        for ch in entry.code.chars() {
            api.process_key(session, ch as u32, 0);
        }
        let after_commit = api.committed_text(session);
        let commit = if after_commit != before_commit {
            after_commit.filter(|text| !text.is_empty())
        } else {
            None
        };
        let candidates: Vec<String> = api
            .page_candidate_pairs(session)
            .into_iter()
            .take(5)
            .map(|(text, _)| text)
            .collect();

        let mut local: Vec<String> = Vec::new();
        if commit != entry.commit {
            local.push(format!(
                "{}: 上屏 {:?}，librime 是 {:?}",
                entry.code, commit, entry.commit
            ));
        }
        if candidates != entry.candidates {
            local.push(format!(
                "{}: 候选 {:?}，librime 是 {:?}",
                entry.code, candidates, entry.candidates
            ));
        }
        if local.is_empty() {
            continue;
        }
        match known.get(&entry.code) {
            Some(reason) => known_hits.push(format!(
                "{}：{reason}
    {}",
                entry.code,
                local.join("\n    ")
            )),
            None => diffs.extend(local),
        }
    }

    let _ = std::fs::remove_dir_all(&user);
    if !known_hits.is_empty() {
        eprintln!(
            "已知差异 {} 处（已在 known-diffs.json 记录，不判失败）：\n  {}",
            known_hits.len(),
            known_hits.join("\n  ")
        );
    }
    assert!(
        diffs.is_empty(),
        "与 librime 不一致（共 {} 处）：\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
