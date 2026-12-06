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

/// 差异预算（类别 → 允许的最大条数）。
///
/// 抽样 1000 条编码逐条比对，差异按类别归类（上屏 / 次序 / 候选集合）；
/// 每类都有预算，超了判失败。这份预算只允许**调小**。
const DIFF_BUDGET: &str = include_str!("data/known-diffs.json");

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
        } else {
            // 全量复制：除了 build/ 与隐藏文件，方案包里的东西一样都不能少。
            // 尤其是 `lua/`（lua_translator 的模块）与 `opencc/`（简繁转换表）——
            // 之前只拷 yaml/txt/json，Lua 模块缺失导致满屏 “module 'uuid' not found”，
            // 而测试却照样绿。
            std::fs::copy(&src, &dest).expect("copy fixture");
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

    let budget: BTreeMap<String, usize> =
        serde_json::from_str(DIFF_BUDGET).expect("known-diffs.json");
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut samples: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    let mut compared = 0usize;

    for entry in &golden.entries {
        api.set_input(session, "");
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
        compared += 1;

        let same_set = {
            let mut left = candidates.clone();
            let mut right = entry.candidates.clone();
            left.sort();
            right.sort();
            left == right
        };
        let category = if commit != entry.commit {
            Some("commit")
        } else if candidates == entry.candidates {
            None
        } else if same_set {
            Some("order")
        } else {
            Some("candidate-set")
        };

        let Some(category) = category else { continue };
        *counts.entry(category).or_default() += 1;
        let bucket = samples.entry(category).or_default();
        if bucket.len() < 3 {
            bucket.push(format!(
                "{}: 得到 {:?}（上屏 {:?}），librime 是 {:?}（上屏 {:?}）",
                entry.code, candidates, commit, entry.candidates, entry.commit
            ));
        }
    }

    let _ = std::fs::remove_dir_all(&user);

    let total: usize = counts.values().sum();
    eprintln!(
        "对齐结果：共 {compared} 条编码，{} 条完全一致，{total} 条有差异",
        compared - total
    );
    let mut over_budget: Vec<String> = Vec::new();
    for (category, count) in &counts {
        let allowed = budget.get(*category).copied().unwrap_or(0);
        eprintln!("  {category}: {count} 条（预算 {allowed}）");
        for example in samples.get(category).into_iter().flatten() {
            eprintln!("    - {example}");
        }
        if *count > allowed {
            over_budget.push(format!("{category}: {count} 条，超过预算 {allowed}"));
        }
    }
    assert!(
        over_budget.is_empty(),
        "与 librime 的差异超出预算：\n{}",
        over_budget.join("\n")
    );
}
