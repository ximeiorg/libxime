//! 候选对齐测试（rime-wubi 方案包）。
//!
//! 基准文件 `tests/data/rime-wubi-2.2.2.baseline.json` 由基准生成器产出：
//!
//! ```text
//! tools/baseline-oracle/build.sh                      # 编译基准生成器
//! tools/align/update-baseline.sh <rime-wubi-2.2.2 目录> # 重新生成基准
//! ```
//!
//! 方案包来自 <https://github.com/kingzcheung/rime-wubi/releases>；测试用环境变量
//! `RIME_WUBI_DIR` 指向解压后的目录（未设置时跳过，便于本地无包环境跑全量测试）。
//!
//! 比较内容：同一串编码下，**上屏文本**与**当前页前 5 条候选**都要一致。
//!
//! 已知差异逐条登记在 `tests/data/known-diffs.json`，不再用总数预算：
//!
//! * 出现没登记的差异 → 失败（新回归）；
//! * 登记的差异消失了 → 也失败（该把登记删掉，防止清单烂掉）。
//!
//! 部署产物在 `build/` 子目录时（rime 的目录布局）必须能正常加载，另有一条用例
//! 专门跑这个布局。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use api::XimeApi;
use serde::Deserialize;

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

/// 一条编码的比对结果；`category` 为空表示和基准一致。
struct Outcome {
    code: String,
    category: Option<&'static str>,
    /// 出现差异时记录的样例，便于直接看现象。
    detail: String,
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
            // 全量复制：缺了 lua/ 或 opencc/，方案里的翻译器会静默失效。
            std::fs::copy(&src, &dest).expect("copy fixture");
        }
    }
}

/// 把部署产物挪进 `build/`，还原 rime 的目录布局。
fn move_artifacts_into_build(dir: &Path) {
    let build = dir.join("build");
    std::fs::create_dir_all(&build).expect("mkdir build");
    for entry in std::fs::read_dir(dir).expect("read user dir").flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.ends_with(".table.bin")
            || name.ends_with(".prism.bin")
            || name.ends_with(".reverse.bin")
        {
            std::fs::rename(&path, build.join(name)).expect("move artifact");
        }
    }
}

fn load_golden() -> Golden {
    serde_json::from_str(include_str!("data/rime-wubi-2.2.2.baseline.json")).expect("golden json")
}

fn require_package() -> Option<PathBuf> {
    let Ok(pkg) = std::env::var("RIME_WUBI_DIR") else {
        eprintln!("跳过：未设置 RIME_WUBI_DIR（指向解压后的 rime-wubi 方案包目录）");
        return None;
    };
    let pkg = PathBuf::from(pkg);
    assert!(pkg.is_dir(), "RIME_WUBI_DIR 不是目录: {}", pkg.display());
    Some(pkg)
}

fn run_suite(user: &Path, golden: &Golden) -> Vec<Outcome> {
    let mut api = XimeApi::new();
    api.set_data_dir(user);
    let session = api.create_session();
    assert!(
        api.switch_schema(session, &golden.schema),
        "切换方案 {} 失败",
        golden.schema
    );

    let mut outcomes = Vec::new();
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
        outcomes.push(Outcome {
            code: entry.code.clone(),
            category,
            detail: format!(
                "{}: 得到 {:?}（上屏 {:?}），基准是 {:?}（上屏 {:?}）",
                entry.code, candidates, commit, entry.candidates, entry.commit
            ),
        });
    }
    outcomes
}

/// 比对结果与登记清单：多出来的差异、以及已经消失的登记都会失败。
fn check(user: &Path, layout: &str, outcomes: &[Outcome]) {
    let known: BTreeMap<String, Vec<String>> =
        serde_json::from_str(KNOWN_DIFFS).expect("known-diffs.json");

    if std::env::var("XIME_ALIGN_WRITE_DIFFS").is_ok() {
        let mut generated: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for outcome in outcomes {
            if let Some(category) = outcome.category {
                generated.entry(category).or_default().push(&outcome.code);
            }
        }
        for codes in generated.values_mut() {
            codes.sort_unstable();
        }
        let text = serde_json::to_string_pretty(&generated).expect("serialize diffs");
        std::fs::write(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/known-diffs.json"),
            format!("{text}\n"),
        )
        .expect("write known-diffs.json");
        eprintln!("已按当前结果重写 known-diffs.json");
    }

    let mut missing: Vec<String> = Vec::new();
    let mut fixed: Vec<String> = Vec::new();
    let mut details: BTreeMap<&str, Vec<&Outcome>> = BTreeMap::new();
    for outcome in outcomes {
        let Some(category) = outcome.category else {
            continue;
        };
        details.entry(category).or_default().push(outcome);
        let listed = known
            .get(category)
            .is_some_and(|codes| codes.iter().any(|code| code == &outcome.code));
        if !listed {
            missing.push(outcome.detail.clone());
        }
    }
    for (category, codes) in &known {
        for code in codes {
            let still = outcomes
                .iter()
                .any(|outcome| outcome.code == *code && outcome.category.is_some());
            if !still {
                fixed.push(format!("{category}: {code}"));
            }
        }
    }

    let total: usize = details.values().map(Vec::len).sum();
    eprintln!(
        "[{layout}] 对齐结果：共 {} 条编码，{} 条一致，{total} 条已知差异",
        outcomes.len(),
        outcomes.len() - total
    );
    for (category, items) in &details {
        eprintln!("  {category}: {} 条", items.len());
    }
    let _ = user;

    assert!(
        missing.is_empty(),
        "出现未登记的候选差异（新回归，请先修好再跑）：\n  {}",
        missing.join("\n  ")
    );
    assert!(
        fixed.is_empty(),
        "这些差异已经修好，请从 tests/data/known-diffs.json 删除：\n  {}",
        fixed.join("\n  ")
    );
}

#[test]
fn candidates_align_with_baseline() {
    let Some(pkg) = require_package() else {
        return;
    };
    let golden = load_golden();
    let user = prepare_user_dir(&pkg);
    let mut api = XimeApi::new();
    api.set_data_dir(&user);
    api.deploy(&user).expect("deploy");
    drop(api);

    check(&user, "产物在数据目录", &run_suite(&user, &golden));
    let _ = std::fs::remove_dir_all(&user);
}

/// 产物只在 `build/` 子目录时也要能加载：真实用户目录常常是这个布局。
#[test]
fn candidates_align_with_build_subdir_artifacts() {
    let Some(pkg) = require_package() else {
        return;
    };
    let golden = load_golden();
    let user = prepare_user_dir(&pkg);
    let mut api = XimeApi::new();
    api.set_data_dir(&user);
    api.deploy(&user).expect("deploy");
    drop(api);
    move_artifacts_into_build(&user);
    assert!(!user.join(format!("{}.table.bin", golden.schema)).is_file());
    assert!(
        user.join("build")
            .join(format!("{}.table.bin", golden.schema))
            .is_file()
    );

    check(&user, "产物在 build/", &run_suite(&user, &golden));
    let _ = std::fs::remove_dir_all(&user);
}

// ---------------------------------------------------------------------------
// 多轮：连续上屏后候选不能变
// ---------------------------------------------------------------------------

const ROUNDS_BASELINE: &str = include_str!("data/rime-wubi-2.2.2.rounds.json");

#[derive(Debug, Deserialize)]
struct RoundGolden {
    schema: String,
    entries: Vec<RoundEntry>,
}

#[derive(Debug, Deserialize)]
struct RoundEntry {
    code: String,
    rounds: Vec<RoundStep>,
}

#[derive(Debug, Deserialize)]
struct RoundStep {
    commit: Option<String>,
    candidates: Vec<String>,
}

/// 连续输入同一编码并每次选第一候选上屏，逐轮比对。
///
/// 参考实现的不变量：连续上屏同一个词，候选列表三轮完全一致（用户词典学习
/// 不会改变可见候选）。目前 libxime 还有差异，先标 ignore；修好后去掉即可。
#[test]
#[ignore = "等 key_binder import_preset 与用户词合并修好"]
fn repeated_commits_keep_candidates_stable() {
    let Some(pkg) = require_package() else {
        return;
    };
    let golden: RoundGolden = serde_json::from_str(ROUNDS_BASELINE).expect("rounds baseline json");
    let user = prepare_user_dir(&pkg);
    let mut api = XimeApi::new();
    api.set_data_dir(&user);
    api.deploy(&user).expect("deploy");

    let session = api.create_session();
    assert!(api.switch_schema(session, &golden.schema), "切换方案失败");

    let mut diffs: Vec<String> = Vec::new();
    for entry in &golden.entries {
        for (round, step) in entry.rounds.iter().enumerate() {
            api.set_input(session, "");
            for ch in entry.code.chars() {
                api.process_key(session, ch as u32, 0);
            }
            let candidates: Vec<String> = api
                .page_candidate_pairs(session)
                .into_iter()
                .take(5)
                .map(|(text, _)| text)
                .collect();
            if candidates != step.candidates {
                diffs.push(format!(
                    "{} 第 {} 轮：得到 {:?}，基准是 {:?}",
                    entry.code,
                    round + 1,
                    candidates,
                    step.candidates
                ));
            }
            api.process_key(session, 0x20, 0);
            let committed = api.committed_text(session);
            if committed != step.commit {
                diffs.push(format!(
                    "{} 第 {} 轮上屏：得到 {:?}，基准是 {:?}",
                    entry.code,
                    round + 1,
                    committed,
                    step.commit
                ));
            }
        }
    }
    eprintln!(
        "多轮对齐：{} 条编码 × {} 轮，{} 处差异",
        golden.entries.len(),
        golden.entries.first().map_or(0, |entry| entry.rounds.len()),
        diffs.len()
    );
    for diff in diffs.iter().take(12) {
        eprintln!("  - {diff}");
    }
    let _ = std::fs::remove_dir_all(&user);
    assert!(
        diffs.is_empty(),
        "连续上屏后候选变了，共 {} 处",
        diffs.len()
    );
}
